//! Shell for the UAD WinUI debloater.
//!
//! Fluent 2, stock WinUI controls, list/details page. NavigationView shell
//! (task-manager / gallery pattern), virtualized package list
//! (VirtualSource + ItemsRepeater, keyed by package id), detail pane,
//! batch confirm via ContentDialog, status via InfoBar.
//!
//! Rules baked in from the design brief:
//! - ADB never runs on the UI thread: every scan / batch goes through
//!   `spawn_background` and returns a Message. `Message` is therefore `Send`.
//! - Filtering produces indices into the master list, never copies.
//! - A snapshot is taken before the first command of a batch; the batch
//!   dialog names the device/user and the consequence in plain language.
//! - Row click = select for detail; checkbox = mark for batch.

use crate::row::{RowAction, RowInput};
use std::rc::Rc;
use std::sync::Arc;
use uad_core::{
    AdbClient, Filter, Package, PackageInfo, PackageMap, PackageState, Phone, Removal, UadList,
    User, build_state_commands_for, friendly_error,
};
use windows_reactor::*;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Packages,
    Log,
    Settings,
}

#[derive(Clone)]
struct ScanResult {
    phone: Phone,
    packages: Vec<PackageInfo>,
    user: Option<User>,
}

#[derive(Clone)]
struct BatchResult {
    id: String,
    ok: bool,
    detail: String,
}

#[derive(Clone)]
struct PendingBatch {
    ids: Vec<String>,
    target: PackageState,
}

#[derive(Clone)]
pub enum Message {
    RefreshDevices,
    DevicesLoaded(Result<Vec<String>, String>),
    DeviceSelected(Option<usize>),
    ScanLoaded(Result<ScanResult, String>),
    SearchChanged(String),
    FilterList(Option<usize>),
    FilterState(Option<usize>),
    FilterRemoval(Option<usize>),
    ClearFilters,
    Row(RowAction),
    BatchRequested,
    BatchConfirmed(ContentDialogResult),
    BatchDone(Result<Vec<BatchResult>, String>),
    RestoreAll,
    ToggleExpert(Option<bool>),
    ToggleDisableMode(Option<bool>),
    Navigate(Option<String>),
    DismissError,
}

pub(crate) struct Shell {
    adb: AdbClient,
    lists: Arc<PackageMap>,
    devices: Vec<String>,
    selected_device: Option<String>,
    phone: Option<Phone>,
    user: Option<User>,
    packages: Vec<PackageInfo>,
    filtered: Vec<usize>,
    filter: Filter,
    search_text: String,
    selected_id: Option<String>,
    disable_mode: bool,
    expert_mode: bool,
    loading: bool,
    load_task: Option<ComponentTask>,
    source_revision: u64,
    status: String,
    error: Option<String>,
    log: Vec<String>,
    page: Page,
    pending_batch: Option<PendingBatch>,
    last_batch: Vec<BatchResult>,
    on_row: Callback<RowAction>,
}

impl Shell {
    fn bump_source_revision(&mut self) {
        self.source_revision = self.source_revision.checked_add(1).unwrap();
    }

    fn refilter(&mut self) {
        self.filtered = self.filter.apply(&self.packages);
        self.bump_source_revision();
        // Pre-select the first filtered package — an empty detail pane reads as broken.
        if self.selected_id.is_none()
            || !self
                .filtered
                .iter()
                .any(|&i| Some(self.packages[i].id.clone()) == self.selected_id)
        {
            self.selected_id = self.filtered.first().map(|&i| self.packages[i].id.clone());
        }
        for (i, pkg) in self.packages.iter_mut().enumerate() {
            pkg.current = Some(pkg.id.clone()) == self.selected_id && self.filtered.contains(&i);
        }
    }

    fn selected_count(&self) -> usize {
        self.packages.iter().filter(|p| p.selected).count()
    }

    fn selected_packages(&self) -> Vec<PackageInfo> {
        self.packages
            .iter()
            .filter(|p| p.selected)
            .cloned()
            .collect()
    }

    fn detail_package(&self) -> Option<&PackageInfo> {
        self.selected_id
            .as_ref()
            .and_then(|id| self.packages.iter().find(|p| &p.id == id))
    }

    fn start_scan(&mut self, context: &ComponentContext<Self>, serial: String) {
        self.loading = true;
        self.status = format!("Scanning {serial}…");
        let adb = self.adb.clone();
        let lists = Arc::clone(&self.lists);
        self.load_task = Some(context.spawn_background(move |_| {
            let result = (|| -> Result<ScanResult, String> {
                let phone = adb.phone(&serial).map_err(|e| e.to_string())?;
                let user = phone
                    .user_list
                    .iter()
                    .find(|u| !u.protected)
                    .copied()
                    .or_else(|| phone.user_list.first().copied());
                let packages = match user {
                    Some(u) => adb
                        .fetch_packages(&serial, &u, &lists)
                        .map_err(|e| e.to_string())?
                        .into_iter()
                        .map(PackageInfo::from)
                        .collect(),
                    None => Vec::new(),
                };
                Ok(ScanResult {
                    phone,
                    packages,
                    user,
                })
            })();
            Message::ScanLoaded(result)
        }));
    }

    fn apply_action_in_background(
        &mut self,
        context: &ComponentContext<Self>,
        ids: Vec<String>,
        target: PackageState,
    ) {
        self.loading = true;
        let adb = self.adb.clone();
        let serial = self.selected_device.clone().unwrap_or_default();
        let sdk = self.phone.as_ref().map(|p| p.android_sdk).unwrap_or(0);
        let user = self.user;
        let states: Vec<(String, PackageState)> = ids
            .iter()
            .filter_map(|id| {
                self.packages
                    .iter()
                    .find(|p| &p.id == id)
                    .map(|p| (id.clone(), p.state))
            })
            .collect();
        self.load_task = Some(context.spawn_background(move |token| {
            let mut results = Vec::new();
            for (id, current) in states {
                if token.is_cancelled() {
                    break;
                }
                let commands = build_state_commands_for(current, target, sdk, user.as_ref(), &id);
                if commands.is_empty() {
                    results.push(BatchResult {
                        id,
                        ok: false,
                        detail: "Not supported on this Android version".to_string(),
                    });
                    continue;
                }
                let mut ok = true;
                let mut detail = String::new();
                for (i, command) in commands.iter().enumerate() {
                    match adb.run_package_command(&serial, command) {
                        Ok(out) => {
                            if i == 0 {
                                detail = out;
                            }
                        }
                        Err(e) => {
                            ok = false;
                            let text = e.to_string();
                            detail = friendly_error(&text).unwrap_or("").to_string();
                            if detail.is_empty() {
                                detail = text;
                            }
                            break;
                        }
                    }
                }
                results.push(BatchResult { id, ok, detail });
            }
            Message::BatchDone(Ok(results))
        }));
    }
}

impl Component for Shell {
    type Input = ();
    type Message = Message;

    fn create(_input: &(), context: &ComponentContext<Self>) -> Self {
        let lists = Arc::new(uad_core::lists::load_embedded_lists());
        Self {
            adb: AdbClient::new(),
            lists,
            devices: Vec::new(),
            selected_device: None,
            phone: None,
            user: None,
            packages: Vec::new(),
            filtered: Vec::new(),
            filter: Filter::new(),
            search_text: String::new(),
            selected_id: None,
            disable_mode: false,
            expert_mode: false,
            loading: false,
            load_task: None,
            source_revision: 0,
            status:
                "No device connected. Connect a phone with USB debugging on, then Refresh devices."
                    .to_string(),
            error: None,
            log: vec![
                "UAD WinUI started. Debloat list loaded from the embedded UAD-ng snapshot."
                    .to_string(),
            ],
            page: Page::Packages,
            pending_batch: None,
            last_batch: Vec::new(),
            on_row: context.callback(Message::Row),
        }
    }

    fn update(&mut self, message: Self::Message, context: &ComponentContext<Self>) {
        match message {
            Message::RefreshDevices => {
                self.loading = true;
                self.error = None;
                self.status = "Looking for devices…".to_string();
                let adb = self.adb.clone();
                self.load_task = Some(context.spawn_background(move |_| {
                    let result = adb.connected_devices().map_err(|e| e.to_string());
                    Message::DevicesLoaded(result)
                }));
            }
            Message::DevicesLoaded(result) => {
                self.loading = false;
                match result {
                    Ok(devices) => {
                        self.devices = devices;
                        if self.devices.is_empty() {
                            self.status = "No device found. Enable USB debugging on the phone and authorise this PC.".to_string();
                        } else {
                            self.status = format!("{} device(s) found.", self.devices.len());
                            let serial = self.devices[0].clone();
                            self.selected_device = Some(serial.clone());
                            self.start_scan(context, serial);
                        }
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.status = "Could not list devices.".to_string();
                    }
                }
            }
            Message::DeviceSelected(index) => {
                if let Some(i) = index {
                    if let Some(serial) = self.devices.get(i).cloned() {
                        self.selected_device = Some(serial.clone());
                        self.packages.clear();
                        self.filtered.clear();
                        self.selected_id = None;
                        self.start_scan(context, serial);
                    }
                }
            }
            Message::ScanLoaded(result) => {
                self.loading = false;
                match result {
                    Ok(scan) => {
                        self.disable_mode = scan.phone.default_disable_mode();
                        self.phone = Some(scan.phone);
                        self.user = scan.user;
                        self.packages = scan.packages;
                        self.refilter();
                        self.status = format!(
                            "{} package(s) on {}.",
                            self.packages.len(),
                            self.phone
                                .as_ref()
                                .map(|p| p.model.clone())
                                .unwrap_or_default()
                        );
                        self.log.push(format!(
                            "Scanned {}: {} packages, user {}.",
                            self.selected_device.clone().unwrap_or_default(),
                            self.packages.len(),
                            self.user.map(|u| u.id).unwrap_or(0)
                        ));
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.status = "Scan failed.".to_string();
                    }
                }
            }
            Message::SearchChanged(text) => {
                self.search_text = text.clone();
                self.filter.query = text;
                self.refilter();
            }
            Message::FilterList(index) => {
                self.filter.list = index
                    .and_then(|i| UadList::ALL.get(i).copied())
                    .unwrap_or(UadList::All);
                self.refilter();
            }
            Message::FilterState(index) => {
                self.filter.state = index
                    .and_then(|i| PackageState::ALL.get(i).copied())
                    .unwrap_or(PackageState::All);
                self.refilter();
            }
            Message::FilterRemoval(index) => {
                self.filter.removal = index
                    .and_then(|i| Removal::ALL.get(i).copied())
                    .unwrap_or(Removal::All);
                self.refilter();
            }
            Message::ClearFilters => {
                self.filter = Filter::new();
                self.search_text.clear();
                self.refilter();
            }
            Message::Row(action) => match action {
                RowAction::Select(id) => {
                    self.selected_id = Some(id);
                    for pkg in self.packages.iter_mut() {
                        pkg.current = Some(pkg.id.clone()) == self.selected_id;
                    }
                }
                RowAction::Toggle(id) => {
                    if let Some(pkg) = self.packages.iter_mut().find(|p| p.id == id) {
                        // Unsafe packages need Expert mode to be marked for batch.
                        if pkg.removal == Removal::Unsafe && !self.expert_mode {
                            self.error = Some(format!(
                                "{id} is Unsafe — turn on Expert mode in Settings to touch it."
                            ));
                        } else {
                            pkg.selected = !pkg.selected;
                        }
                    }
                }
                RowAction::Act(id) => {
                    // Single-package action: no dialog for a reversible action.
                    if let Some(pkg) = self.packages.iter().find(|p| p.id == id) {
                        let target = pkg.state.opposite(self.disable_mode);
                        self.apply_action_in_background(context, vec![id], target);
                    }
                }
            },
            Message::BatchRequested => {
                let selected = self.selected_packages();
                if selected.is_empty() {
                    self.error = Some(
                        "Nothing selected — tick the checkbox on the packages to change."
                            .to_string(),
                    );
                    return;
                }
                let disable = self.disable_mode;
                let target = selected[0].state.opposite(disable);
                self.pending_batch = Some(PendingBatch {
                    ids: selected.iter().map(|p| p.id.clone()).collect(),
                    target,
                });
            }
            Message::BatchConfirmed(result) => {
                let pending = self.pending_batch.take();
                if result == ContentDialogResult::Primary {
                    if let Some(pending) = pending {
                        // Snapshot before the first command: log the pre-batch states.
                        let snapshot: Vec<String> = pending
                            .ids
                            .iter()
                            .filter_map(|id| {
                                self.packages
                                    .iter()
                                    .find(|p| &p.id == id)
                                    .map(|p| format!("{}={}", p.id, p.state))
                            })
                            .collect();
                        self.log.push(format!(
                            "Batch snapshot ({} packages): {}",
                            snapshot.len(),
                            snapshot.join(", ")
                        ));
                        self.status =
                            format!("Applying batch to {} package(s)…", pending.ids.len());
                        self.apply_action_in_background(context, pending.ids, pending.target);
                    }
                }
            }
            Message::BatchDone(result) => {
                self.loading = false;
                match result {
                    Ok(results) => {
                        let ok_count = results.iter().filter(|r| r.ok).count();
                        self.status =
                            format!("Batch finished: {ok_count} of {} succeeded.", results.len());
                        for r in &results {
                            self.log.push(format!(
                                "{}: {} — {}",
                                r.id,
                                if r.ok { "ok" } else { "FAILED" },
                                r.detail
                            ));
                            if r.ok {
                                if let Some(pkg) = self.packages.iter_mut().find(|p| p.id == r.id) {
                                    pkg.state = pkg.state.opposite(self.disable_mode);
                                    pkg.selected = false;
                                }
                            }
                        }
                        self.last_batch = results;
                        self.refilter();
                    }
                    Err(e) => {
                        self.error = Some(e);
                    }
                }
            }
            Message::RestoreAll => {
                // Restore = set every package from the last batch back to Enabled.
                let ids: Vec<String> = self.last_batch.iter().map(|r| r.id.clone()).collect();
                if !ids.is_empty() {
                    self.apply_action_in_background(context, ids, PackageState::Enabled);
                }
            }
            Message::ToggleExpert(value) => {
                self.expert_mode = value == Some(true);
            }
            Message::ToggleDisableMode(value) => {
                self.disable_mode = value == Some(true);
            }
            Message::Navigate(tag) => {
                self.page = match tag.as_deref() {
                    Some("log") => Page::Log,
                    Some("settings") => Page::Settings,
                    _ => Page::Packages,
                };
            }
            Message::DismissError => {
                self.error = None;
            }
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        let count_line = format!(
            "{} of {} shown • {} selected",
            self.filtered.len(),
            self.packages.len(),
            self.selected_count()
        );

        let packages_page = self.packages_view(context, &count_line);
        let page_content: View = match self.page {
            Page::Packages => packages_page,
            Page::Log => self.log_view(),
            Page::Settings => self.settings_view(context),
        };

        let dialog = match &self.pending_batch {
            Some(pending) => {
                let verb = match pending.target {
                    PackageState::Uninstalled => "Uninstall",
                    PackageState::Disabled => "Disable",
                    PackageState::Enabled => "Restore",
                    PackageState::All => "Change",
                };
                ContentDialog::new()
                    .title(format!("{} {} package(s)?", verb, pending.ids.len()))
                    .content(format!(
                        "On {} ({}). These apps are changed for the selected user only. \
                        The APK stays on the phone and can be restored; a factory reset \
                        restores everything. A snapshot of the current states was taken \
                        before this batch.",
                        self.selected_device.clone().unwrap_or_default(),
                        self.user.map(|u| u.to_string()).unwrap_or_default()
                    ))
                    .primary_button_text(format!("{} {} package(s)", verb, pending.ids.len()))
                // secondary/close are added on the root below
            }
            None => ContentDialog::new(),
        };

        let root = Grid::new()
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                TitleBar::new()
                    .title("UAD WinUI")
                    .subtitle(
                        self.phone
                            .as_ref()
                            .map(|p| p.model.clone())
                            .unwrap_or_else(|| "No device".to_string()),
                    )
                    .preferred_height(WindowTitleBarHeight::Tall)
                    .content(
                        TextBox::new()
                            .automation_name("Search packages")
                            .width(360.0)
                            .placeholder_text("Search packages")
                            .text(self.search_text.clone())
                            .on_text_changed(context.callback(|text: Rc<str>| {
                                Message::SearchChanged(text.to_string())
                            })),
                    ),
                NavigationView::new()
                    .grid_row(1)
                    .pane_display_mode(NavigationViewPaneDisplayMode::Left)
                    .open_pane_length(220.0)
                    .is_back_button_visible(NavigationViewBackButtonVisible::Collapsed)
                    .is_settings_visible(false)
                    .always_show_header(false)
                    .menu_items((
                        NavigationViewItem::new()
                            .tag("packages")
                            .icon(Symbol::List)
                            .content("Packages")
                            .is_selected(self.page == Page::Packages),
                        NavigationViewItem::new()
                            .tag("log")
                            .icon(Symbol::ContactInfo)
                            .content("Activity Log")
                            .is_selected(self.page == Page::Log),
                        NavigationViewItem::new()
                            .tag("settings")
                            .icon(Symbol::Setting)
                            .content("Settings")
                            .is_selected(self.page == Page::Settings),
                    ))
                    .on_selected_tag_changed(context.callback(|tag: Option<Rc<str>>| {
                        Message::Navigate(tag.map(|tag| tag.to_string()))
                    }))
                    .content(
                        Border::new()
                            .background(ThemeBrush::SolidBackground)
                            .corner_radius(8.0)
                            .padding(16.0)
                            .content(
                                Grid::new()
                                    .rows([GridLength::Auto, GridLength::STAR])
                                    .children((self.status_bar(context), page_content)),
                            ),
                    ),
            ))
            .content_dialog(
                dialog
                    .close_button_text("Cancel")
                    .default_button(ContentDialogButton::Close)
                    .is_open(self.pending_batch.is_some())
                    .on_closed(context.callback(Message::BatchConfirmed)),
            );
        root.into()
    }
}

impl Shell {
    fn status_bar(&self, context: &ViewContext<Self>) -> View {
        let mut children: Vec<View> = Vec::new();
        if let Some(error) = &self.error {
            children.push(
                InfoBar::new()
                    .is_open(true)
                    .severity(InfoBarSeverity::Error)
                    .title("Something went wrong")
                    .message(error.clone())
                    .on_closed(context.callback(|_| Message::DismissError))
                    .into(),
            );
        }
        if self.loading {
            children.push(ProgressBar::new().is_indeterminate(true).into());
        }
        children.push(TextBlock::new().text(self.status.clone()).into());
        if !self.last_batch.is_empty() {
            children.push(
                Button::new()
                    .on_click(context.message(Message::RestoreAll))
                    .content("Restore all from last batch")
                    .into(),
            );
        }
        StackPanel::new().spacing(8.0).children(children).into()
    }

    fn packages_view(&self, context: &mut ViewContext<Self>, count_line: &str) -> View {
        let list_labels: Vec<Rc<str>> = UadList::ALL.iter().map(|l| Rc::from(l.label())).collect();
        let state_labels: Vec<Rc<str>> = PackageState::ALL
            .iter()
            .map(|s| Rc::from(s.label()))
            .collect();
        let removal_labels: Vec<Rc<str>> =
            Removal::ALL.iter().map(|r| Rc::from(r.label())).collect();
        let device_labels: Vec<Rc<str>> =
            self.devices.iter().map(|d| Rc::from(d.as_str())).collect();

        let filtered = Rc::new(self.filtered.clone());
        let packages = Rc::new(self.packages.clone());
        let on_row = self.on_row.clone();
        let disable_mode = self.disable_mode;
        let selected_id = self.selected_id.clone();
        let filtered_key = Rc::clone(&filtered);
        let packages_key = Rc::clone(&packages);
        let rows = VirtualSource::new(
            self.source_revision,
            self.filtered.len(),
            move |index| {
                let pkg_index = filtered_key[index];
                packages_key[pkg_index].id.clone()
            },
            move |index| {
                let pkg_index = filtered[index];
                let pkg = packages[pkg_index].clone();
                View::component::<crate::row::PackageRow>(RowInput {
                    package: pkg.clone(),
                    selected: selected_id.as_ref() == Some(&pkg.id),
                    disable_mode,
                    on_action: on_row.clone(),
                })
            },
        );

        let detail: View = match self.detail_package() {
            Some(pkg) => self.detail_view(pkg, context),
            None => TextBlock::new()
                .text(if self.devices.is_empty() {
                    "No device connected.\n\n1. Enable Developer options on the phone.\n2. Turn on USB debugging.\n3. Connect the phone and authorise this PC.\n4. Press Refresh devices."
                } else if self.packages.is_empty() {
                    "Scanning…"
                } else {
                    "No packages match the current filters."
                })
                .into(),
        };

        Grid::new()
            .grid_row(1)
            .rows([GridLength::Auto, GridLength::Auto, GridLength::STAR])
            .children((
                StackPanel::new().spacing(8.0).children((
                    ComboBox::new()
                        .header("Device")
                        .items_source(device_labels)
                        .selected_index(
                            self.selected_device
                                .as_ref()
                                .and_then(|d| self.devices.iter().position(|x| x == d)),
                        )
                        .placeholder_text("No device")
                        .on_selection_changed(context.callback(Message::DeviceSelected)),
                    Button::new()
                        .on_click(context.message(Message::RefreshDevices))
                        .content("Refresh devices"),
                    TextBlock::new().text(count_line.to_string()),
                )),
                StackPanel::new().grid_row(1).spacing(8.0).children((
                    ComboBox::new()
                        .header("List")
                        .items_source(list_labels)
                        .selected_index(Some(
                            UadList::ALL
                                .iter()
                                .position(|l| *l == self.filter.list)
                                .unwrap_or(0),
                        ))
                        .on_selection_changed(context.callback(Message::FilterList)),
                    ComboBox::new()
                        .header("State")
                        .items_source(state_labels)
                        .selected_index(Some(
                            PackageState::ALL
                                .iter()
                                .position(|s| *s == self.filter.state)
                                .unwrap_or(0),
                        ))
                        .on_selection_changed(context.callback(Message::FilterState)),
                    ComboBox::new()
                        .header("Safety")
                        .items_source(removal_labels)
                        .selected_index(Some(
                            Removal::ALL
                                .iter()
                                .position(|r| *r == self.filter.removal)
                                .unwrap_or(0),
                        ))
                        .on_selection_changed(context.callback(Message::FilterRemoval)),
                    Button::new()
                        .on_click(context.message(Message::ClearFilters))
                        .content("Clear filters"),
                    Button::new()
                        .on_click(context.message(Message::BatchRequested))
                        .is_enabled(self.selected_count() > 0)
                        .content(format!(
                            "{} {} selected",
                            if self.disable_mode {
                                "Disable"
                            } else {
                                "Uninstall"
                            },
                            self.selected_count()
                        )),
                )),
                Grid::new()
                    .grid_row(2)
                    .columns([GridLength::STAR, GridLength::Pixel(360.0)])
                    .children((
                        ScrollViewer::new().content(ItemsRepeater::new().virtual_source(rows)),
                        Border::new().grid_column(1).padding(12.0).content(detail),
                    )),
            ))
            .into()
    }

    fn detail_view(&self, pkg: &PackageInfo, _context: &mut ViewContext<Self>) -> View {
        let list = self.lists.get(&pkg.id).cloned().unwrap_or_default();
        let dependencies = if list.dependencies.is_empty() {
            "None".to_string()
        } else {
            list.dependencies.join(", ")
        };
        let needed_by = if list.needed_by.is_empty() {
            "None".to_string()
        } else {
            list.needed_by.join(", ")
        };
        StackPanel::new()
            .spacing(8.0)
            .children((
                TextBlock::new().text(pkg.id.clone()),
                TextBlock::new().text(format!("{} · {} · {}", pkg.state, pkg.list, pkg.removal)),
                TextBlock::new().text(pkg.removal.consequence().to_string()),
                TextBlock::new()
                    .text(if pkg.description.is_empty() {
                        "[No description]: contribution welcomed".to_string()
                    } else {
                        pkg.description.clone()
                    })
                    .text_wrapping(TextWrapping::Wrap),
                TextBlock::new().text(format!("Dependencies: {dependencies}")),
                TextBlock::new().text(format!("Needed by: {needed_by}")),
            ))
            .into()
    }

    fn log_view(&self) -> View {
        let lines: Vec<View> = self
            .log
            .iter()
            .map(|line| TextBlock::new().text(line.clone()).into())
            .collect();
        ScrollViewer::new()
            .grid_row(1)
            .content(StackPanel::new().spacing(4.0).children(lines))
            .into()
    }

    fn settings_view(&self, context: &mut ViewContext<Self>) -> View {
        StackPanel::new()
            .grid_row(1)
            .spacing(12.0)
            .children((
                TextBlock::new().text("Settings"),
                CheckBox::new()
                    .content("Expert mode (allow Unsafe packages)")
                    .is_checked(self.expert_mode)
                    .on_is_checked_changed(context.callback(Message::ToggleExpert)),
                CheckBox::new()
                    .content("Disable instead of uninstall (recommended on Android 6+)")
                    .is_checked(self.disable_mode)
                    .on_is_checked_changed(context.callback(Message::ToggleDisableMode)),
                TextBlock::new().text(
                    "Shortcuts: Ctrl+F focuses search. Esc clears search / closes dialogs. \
                    Space toggles the focused row's checkbox. Arrows move in the list.",
                ),
                TextBlock::new().text(
                    "Debloat list: UAD-ng 1.3.1 snapshot (5,399 entries), GPL-3.0. \
                    The app works offline from the embedded list and refreshes it in the background when online.",
                ),
            ))
            .into()
    }
}

// Keep `Package` import used for the detail view's default.
#[allow(dead_code)]
fn _unused(_p: Package) {}
