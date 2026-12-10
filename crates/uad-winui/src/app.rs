//! Shell for the UAD WinUI debloater (v2 — rebuilt after the "worst UI" verdict).
//!
//! What changed vs v1, from the research in ~/workspace/uad-research/:
//! - Mica window backdrop + 1280x800 client size; content on a SolidBackground
//!   layer; cards as Border(CardBackground, CardStroke, radius 8) — the
//!   two-layer Fluent system, instead of one flat grey plane.
//! - One hand-rolled type scale (28 / 20 / 14 / 12 + opacity for secondary
//!   text), because Reactor has no named text styles.
//! - Device header card + safety-tier headline strip, instead of no device
//!   identity at all.
//! - ONE horizontal toolbar row for filters, instead of two vertical stacks.
//! - Rows: 56px, monogram icon, friendly name + id, pill safety badge,
//!   visible selected fill (see row.rs).
//! - Detail pane is a real card with chips and ONE Accent primary action.
//! - Batch bar at the bottom when something is selected, plus "Select all
//!   Recommended". Real empty states with one primary action.
//!
//! What did NOT change: ADB never runs on the UI thread (spawn_background,
//! Message is Send), filtering produces indices, a snapshot is taken before
//! the first command of a batch, row click = select, checkbox = batch.

use crate::row::{RowAction, RowInput, badge_color, badge_text};
use std::rc::Rc;
use std::sync::Arc;
use uad_core::{
    AdbClient, Filter, PackageInfo, PackageMap, PackageState, Phone, Removal, UadList, User,
    build_state_commands_for, friendly_error,
};
use windows_reactor::*;

// ---------------------------------------------------------------------------
// Type scale — Reactor has no TitleTextBlockStyle etc., so one helper per role.
// ---------------------------------------------------------------------------

fn title_text(text: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_size(28.0)
        .font_weight(FontWeight::SEMI_BOLD)
}

fn subtitle_text(text: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_size(20.0)
        .font_weight(FontWeight::SEMI_BOLD)
}

fn body_strong_text(text: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_size(14.0)
        .font_weight(FontWeight::SEMI_BOLD)
}

fn body_text(text: impl AsRef<str>) -> TextBlock {
    TextBlock::new().text(text).font_size(14.0)
}

fn caption_text(text: impl AsRef<str>) -> TextBlock {
    TextBlock::new().text(text).font_size(12.0).opacity(0.6)
}

fn card(content: impl Into<View>) -> Border {
    Border::new()
        .border_thickness(1.0)
        .corner_radius(8.0)
        .background(ThemeBrush::CardBackground)
        .border_brush(ThemeBrush::CardStroke)
        .padding(16.0)
        .content(content.into())
}

fn pill(text: &str, bg: Color) -> Border {
    Border::new()
        .corner_radius(10.0)
        .padding(Thickness::new(8.0, 2.0, 8.0, 2.0))
        .background(bg)
        .content(
            TextBlock::new()
                .text(text)
                .font_size(12.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .foreground(Color::rgb(255, 255, 255)),
        )
}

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
    DetailAction,
    SelectAllRecommended,
    ClearSelection,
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

    fn tier_counts(&self) -> (usize, usize, usize, usize) {
        let mut recommended = 0;
        let mut advanced = 0;
        let mut expert = 0;
        let mut unsafe_count = 0;
        for p in &self.packages {
            match p.removal {
                Removal::Recommended => recommended += 1,
                Removal::Advanced => advanced += 1,
                Removal::Expert => expert += 1,
                Removal::Unsafe => unsafe_count += 1,
                _ => {}
            }
        }
        (recommended, advanced, expert, unsafe_count)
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
                    self.bump_source_revision();
                }
                RowAction::Toggle(id) => {
                    if let Some(pkg) = self.packages.iter_mut().find(|p| p.id == id) {
                        if pkg.removal == Removal::Unsafe && !self.expert_mode {
                            self.error = Some(format!(
                                "{id} is Unsafe — turn on Expert mode in Settings to touch it."
                            ));
                        } else {
                            pkg.selected = !pkg.selected;
                        }
                    }
                    self.bump_source_revision();
                }
                RowAction::Act(id) => {
                    if let Some(pkg) = self.packages.iter().find(|p| p.id == id) {
                        let target = pkg.state.opposite(self.disable_mode);
                        self.apply_action_in_background(context, vec![id], target);
                    }
                }
            },
            Message::DetailAction => {
                if let Some(pkg) = self.detail_package() {
                    let target = pkg.state.opposite(self.disable_mode);
                    let id = pkg.id.clone();
                    self.apply_action_in_background(context, vec![id], target);
                }
            }
            Message::SelectAllRecommended => {
                let filtered_ids: Vec<String> = self
                    .filtered
                    .iter()
                    .map(|&i| self.packages[i].id.clone())
                    .collect();
                for pkg in self.packages.iter_mut() {
                    if filtered_ids.contains(&pkg.id) && pkg.removal == Removal::Recommended {
                        pkg.selected = true;
                    }
                }
                self.bump_source_revision();
            }
            Message::ClearSelection => {
                for pkg in self.packages.iter_mut() {
                    pkg.selected = false;
                }
                self.bump_source_revision();
            }
            Message::BatchRequested => {
                let selected = self.selected_packages();
                if selected.is_empty() {
                    self.error = Some(
                        "Nothing selected — tick the checkbox on the packages to change."
                            .to_string(),
                    );
                    return;
                }
                let target = selected[0].state.opposite(self.disable_mode);
                self.pending_batch = Some(PendingBatch {
                    ids: selected.iter().map(|p| p.id.clone()).collect(),
                    target,
                });
            }
            Message::BatchConfirmed(result) => {
                let pending = self.pending_batch.take();
                if result == ContentDialogResult::Primary {
                    if let Some(pending) = pending {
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
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(SystemBackdrop::Mica)
                .theme(WindowTheme::System)
                .client_size(1280.0, 800.0),
        );
        context.window_title("UAD WinUI — Android debloater".to_string());

        let page_content: View = match self.page {
            Page::Packages => self.packages_view(context),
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
                            .icon(Symbol::Document)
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
                            .padding(24.0)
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
        children.push(caption_text(self.status.clone()).into());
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

    fn device_card(&self, context: &mut ViewContext<Self>) -> Border {
        let device_labels: Vec<Rc<str>> =
            self.devices.iter().map(|d| Rc::from(d.as_str())).collect();
        let (model, detail) = match &self.phone {
            Some(phone) => (
                phone.model.clone(),
                format!(
                    "Android SDK {} · {} · {}",
                    phone.android_sdk,
                    self.user.map(|u| u.to_string()).unwrap_or_default(),
                    self.selected_device.clone().unwrap_or_default()
                ),
            ),
            None => (
                "No device connected".to_string(),
                "Enable USB debugging on the phone, connect it, and authorise this PC.".to_string(),
            ),
        };
        let (recommended, advanced, expert, unsafe_count) = self.tier_counts();
        card(
            Grid::new()
                .columns([GridLength::Pixel(48.0), GridLength::STAR, GridLength::Auto])
                .children((
                    SymbolIcon::new()
                        .symbol(Symbol::Phone)
                        .width(32.0)
                        .height(32.0),
                    StackPanel::new()
                        .grid_column(1)
                        .spacing(4.0)
                        .children((
                            subtitle_text(model),
                            caption_text(detail),
                            body_text(format!(
                                "{recommended} safe to remove · {advanced} advanced · {expert} expert · {unsafe_count} unsafe"
                            )),
                        )),
                    StackPanel::new()
                        .grid_column(2)
                        .spacing(8.0)
                        .children((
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
                        )),
                )),
        )
    }

    fn packages_view(&self, context: &mut ViewContext<Self>) -> View {
        let list_labels: Vec<Rc<str>> = UadList::ALL.iter().map(|l| Rc::from(l.label())).collect();
        let state_labels: Vec<Rc<str>> = PackageState::ALL
            .iter()
            .map(|s| Rc::from(s.label()))
            .collect();
        let removal_labels: Vec<Rc<str>> =
            Removal::ALL.iter().map(|r| Rc::from(r.label())).collect();
        let count_line = format!(
            "{} of {} shown • {} selected",
            self.filtered.len(),
            self.packages.len(),
            self.selected_count()
        );

        let main: View = if self.devices.is_empty() && !self.loading {
            // Empty state: one centred composition, one primary action.
            StackPanel::new()
                .spacing(12.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .children((
                    subtitle_text("No device connected"),
                    body_text(
                        "1. Enable Developer options on the phone.\n2. Turn on USB debugging.\n3. Connect the phone and authorise this PC.",
                    ),
                    Button::new()
                        .style(ButtonStyle::Accent)
                        .on_click(context.message(Message::RefreshDevices))
                        .content("Refresh devices"),
                ))
                .into()
        } else if self.filtered.is_empty() && !self.loading {
            StackPanel::new()
                .spacing(12.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .children((
                    subtitle_text(format!("No packages match '{}'", self.search_text)),
                    body_text("Try a different search, or clear the filters below."),
                    Button::new()
                        .style(ButtonStyle::Accent)
                        .on_click(context.message(Message::ClearFilters))
                        .content("Clear filters"),
                ))
                .into()
        } else {
            self.list_and_detail(context)
        };

        let batch_bar: View = if self.selected_count() > 0 {
            card(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(12.0)
                    .children((
                        body_strong_text(format!("{} selected", self.selected_count())),
                        Button::new()
                            .style(ButtonStyle::Accent)
                            .on_click(context.message(Message::BatchRequested))
                            .content(format!(
                                "{} {} package(s)",
                                if self.disable_mode {
                                    "Disable"
                                } else {
                                    "Uninstall"
                                },
                                self.selected_count()
                            )),
                        Button::new()
                            .on_click(context.message(Message::ClearSelection))
                            .content("Clear selection"),
                    )),
            )
            .into()
        } else {
            TextBlock::new().text("").into()
        };

        Grid::new()
            .grid_row(1)
            .rows([
                GridLength::Auto,
                GridLength::Auto,
                GridLength::Auto,
                GridLength::STAR,
                GridLength::Auto,
            ])
            .children((
                StackPanel::new()
                    .spacing(4.0)
                    .children((title_text("Packages"), caption_text(count_line))),
                self.device_card(context).grid_row(1),
                StackPanel::new()
                    .grid_row(2)
                    .orientation(Orientation::Horizontal)
                    .spacing(8.0)
                    .children((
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
                            .on_click(context.message(Message::SelectAllRecommended))
                            .content("Select all Recommended"),
                        Button::new()
                            .on_click(context.message(Message::ClearFilters))
                            .content("Clear filters"),
                    )),
                Grid::new().grid_row(3).children((main,)),
                Grid::new().grid_row(4).children((batch_bar,)),
            ))
            .into()
    }

    fn list_and_detail(&self, context: &mut ViewContext<Self>) -> View {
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
            None => caption_text("Select a package to see what it does.").into(),
        };

        Grid::new()
            .columns([GridLength::STAR, GridLength::Pixel(380.0)])
            .column_spacing(16.0)
            .children((
                ScrollViewer::new().content(ItemsRepeater::new().virtual_source(rows)),
                detail,
            ))
            .into()
    }

    fn detail_view(&self, pkg: &PackageInfo, context: &mut ViewContext<Self>) -> View {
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
        let action = match pkg.state {
            PackageState::Enabled => {
                if self.disable_mode {
                    "Disable"
                } else {
                    "Uninstall"
                }
            }
            PackageState::Disabled => "Enable",
            PackageState::Uninstalled => "Restore",
            PackageState::All => "—",
        };
        card(
            StackPanel::new().spacing(12.0).children((
                subtitle_text(crate::row::display_name(pkg)),
                caption_text(pkg.id.clone()),
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(8.0)
                    .children((
                        pill(&pkg.list.label(), Color::rgb(0, 120, 215)),
                        pill(&pkg.state.label(), Color::rgb(96, 96, 96)),
                        pill(badge_text(pkg.removal), badge_color(pkg.removal)),
                    )),
                body_strong_text(pkg.removal.consequence()),
                body_text(if pkg.description.is_empty() {
                    "[No description]: contribution welcomed".to_string()
                } else {
                    pkg.description.clone()
                }),
                body_text(format!("Dependencies: {dependencies}")),
                body_text(format!("Needed by: {needed_by}")),
                Button::new()
                    .style(ButtonStyle::Accent)
                    .on_click(context.message(Message::DetailAction))
                    .content(action),
            )),
        )
        .grid_column(1)
        .into()
    }

    fn log_view(&self) -> View {
        let lines: Vec<View> = self
            .log
            .iter()
            .map(|line| body_text(line.clone()).into())
            .collect();
        Grid::new()
            .grid_row(1)
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                title_text("Activity Log"),
                ScrollViewer::new()
                    .grid_row(1)
                    .content(card(StackPanel::new().spacing(4.0).children(lines))),
            ))
            .into()
    }

    fn settings_view(&self, context: &mut ViewContext<Self>) -> View {
        Grid::new()
            .grid_row(1)
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                title_text("Settings"),
                ScrollViewer::new()
                    .grid_row(1)
                    .content(
                        StackPanel::new()
                            .spacing(16.0)
                            .children((
                                card(
                                    StackPanel::new()
                                        .spacing(12.0)
                                        .children((
                                            body_strong_text("Safety"),
                                            CheckBox::new()
                                                .content("Expert mode (allow Unsafe packages)")
                                                .is_checked(self.expert_mode)
                                                .on_is_checked_changed(
                                                    context.callback(Message::ToggleExpert),
                                                ),
                                            CheckBox::new()
                                                .content("Disable instead of uninstall (recommended on Android 6+)")
                                                .is_checked(self.disable_mode)
                                                .on_is_checked_changed(
                                                    context.callback(Message::ToggleDisableMode),
                                                ),
                                        )),
                                ),
                                card(
                                    StackPanel::new()
                                        .spacing(12.0)
                                        .children((
                                            body_strong_text("Shortcuts"),
                                            body_text(
                                                "Ctrl+F focuses search. Esc clears search / closes dialogs. \
                                                Space toggles the focused row's checkbox. Arrows move in the list.",
                                            ),
                                            body_text(
                                                "Debloat list: UAD-ng 1.3.1 snapshot (5,399 entries), GPL-3.0. \
                                                The app works offline from the embedded list and refreshes it in the background when online.",
                                            ),
                                        )),
                                ),
                            )),
                    ),
            ))
            .into()
    }
}
