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
use crate::settings::{
    AppSettings, ThemeChoice, default_backup_folder, load_settings, save_settings,
};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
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
    TextBlock::new()
        .text(text)
        .font_size(14.0)
        .text_wrapping(TextWrapping::Wrap)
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
    Home,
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
    ToggleExpert(bool),
    ToggleDisableMode(bool),
    ToggleAskBeforeBatch(bool),
    ToggleIncludeUninstalled(bool),
    ToggleShowUnsafe(bool),
    ToggleSnapshot(bool),
    ToggleConfirmSingle(bool),
    ToggleAutoRefresh(bool),
    ThemeChanged(Option<usize>),
    AdbPathChanged(String),
    TestAdb,
    AdbTested(Result<String, String>),
    BackupFolderChanged(String),
    SettingsSearchChanged(String),
    StatCard(usize),
    BrowseAllPackages,
    ResetSettings,
    ResetConfirmed(ContentDialogResult),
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
    settings: AppSettings,
    last_scan: Option<SystemTime>,
    adb_ok: Option<bool>,
    reset_pending: bool,
    adb_test: Option<String>,
    settings_search: String,
    on_row: Callback<RowAction>,
}

impl Shell {
    fn bump_source_revision(&mut self) {
        self.source_revision = self.source_revision.checked_add(1).unwrap();
    }

    fn refilter(&mut self) {
        self.filtered = self.filter.apply(&self.packages);
        if !self.settings.show_unsafe && self.filter.removal != Removal::Unsafe {
            self.filtered
                .retain(|&i| self.packages[i].removal != Removal::Unsafe);
        }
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

    /// Write a pre-batch snapshot to the backup folder (real file, not
    /// just a log line). Returns the path written, for the log.
    fn write_snapshot(&self, ids: &[String]) -> Option<String> {
        let folder = if self.settings.backup_folder.trim().is_empty() {
            default_backup_folder()
        } else {
            PathBuf::from(self.settings.backup_folder.trim())
        };
        let _ = std::fs::create_dir_all(&folder);
        let device = self
            .selected_device
            .clone()
            .unwrap_or_else(|| "device".to_string());
        let secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let file = folder.join(format!("{device}_{secs}.json"));
        let user_id = self.user.map(|u| u.id).unwrap_or(0);
        let packages: Vec<uad_core::CorePackage> = self
            .packages
            .iter()
            .filter(|pkg| ids.contains(&pkg.id))
            .map(|pkg| uad_core::CorePackage {
                name: pkg.id.clone(),
                description: pkg.description.clone(),
                removal: pkg.removal,
                state: pkg.state,
                list: pkg.list,
            })
            .collect();
        let backup = uad_core::PhoneBackup {
            device_id: device,
            users: vec![uad_core::UserBackup {
                id: user_id,
                packages,
            }],
        };
        serde_json::to_string_pretty(&backup)
            .ok()
            .and_then(|text| std::fs::write(&file, text).ok())
            .map(|_| file.to_string_lossy().to_string())
    }

    /// Run a batch now: snapshot first (when enabled), then apply.
    fn apply_batch_now(
        &mut self,
        context: &ComponentContext<Self>,
        ids: Vec<String>,
        target: PackageState,
    ) {
        if self.settings.snapshot_before_batch {
            match self.write_snapshot(&ids) {
                Some(path) => self.log.push(format!(
                    "Batch snapshot written: {path} ({} packages)",
                    ids.len()
                )),
                None => self.log.push(format!(
                    "Batch snapshot FAILED to write ({} packages)",
                    ids.len()
                )),
            }
        }
        self.status = format!("Applying batch to {} package(s)…", ids.len());
        self.apply_action_in_background(context, ids, target);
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
        let settings = load_settings();
        let adb = if settings.adb_path.trim().is_empty() {
            AdbClient::new()
        } else {
            AdbClient::with_path(PathBuf::from(settings.adb_path.trim()))
        };
        let mut shell = Self {
            adb,
            disable_mode: settings.default_disable,
            expert_mode: settings.expert_mode,
            page: Page::Home,
            settings,
            last_scan: None,
            adb_ok: None,
            reset_pending: false,
            adb_test: None,
            settings_search: String::new(),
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
            pending_batch: None,
            last_batch: Vec::new(),
            on_row: context.callback(Message::Row),
        };
        if shell.settings.auto_refresh_devices {
            shell.update(Message::RefreshDevices, context);
        }
        shell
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
                        self.adb_ok = Some(true);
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
                        self.adb_ok = Some(false);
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
                        self.last_scan = Some(SystemTime::now());
                        self.disable_mode = scan.phone.default_disable_mode();
                        self.phone = Some(scan.phone);
                        self.user = scan.user;
                        self.packages = scan.packages;
                        if !self.settings.include_uninstalled {
                            self.packages
                                .retain(|pkg| pkg.state != PackageState::Uninstalled);
                        }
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
                        if self.settings.confirm_single_actions {
                            self.pending_batch = Some(PendingBatch {
                                ids: vec![id],
                                target,
                            });
                        } else {
                            self.apply_action_in_background(context, vec![id], target);
                        }
                    }
                }
            },
            Message::DetailAction => {
                if let Some(pkg) = self.detail_package() {
                    let target = pkg.state.opposite(self.disable_mode);
                    let id = pkg.id.clone();
                    if self.settings.confirm_single_actions {
                        self.pending_batch = Some(PendingBatch {
                            ids: vec![id],
                            target,
                        });
                    } else {
                        self.apply_action_in_background(context, vec![id], target);
                    }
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
                let ids: Vec<String> = selected.iter().map(|p| p.id.clone()).collect();
                if self.settings.ask_before_batch {
                    self.pending_batch = Some(PendingBatch { ids, target });
                } else {
                    self.apply_batch_now(context, ids, target);
                }
            }
            Message::BatchConfirmed(result) => {
                let pending = self.pending_batch.take();
                if result == ContentDialogResult::Primary {
                    if let Some(pending) = pending {
                        self.apply_batch_now(context, pending.ids, pending.target);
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
                self.expert_mode = value;
                self.settings.expert_mode = value;
                save_settings(&self.settings);
            }
            Message::ToggleDisableMode(value) => {
                self.disable_mode = value;
                self.settings.default_disable = value;
                save_settings(&self.settings);
            }
            Message::ToggleAskBeforeBatch(value) => {
                self.settings.ask_before_batch = value;
                save_settings(&self.settings);
            }
            Message::ToggleIncludeUninstalled(value) => {
                self.settings.include_uninstalled = value;
                save_settings(&self.settings);
                if let Some(serial) = self.selected_device.clone() {
                    self.start_scan(context, serial);
                }
            }
            Message::ToggleShowUnsafe(value) => {
                self.settings.show_unsafe = value;
                save_settings(&self.settings);
                self.refilter();
            }
            Message::ToggleSnapshot(value) => {
                self.settings.snapshot_before_batch = value;
                save_settings(&self.settings);
            }
            Message::ToggleConfirmSingle(value) => {
                self.settings.confirm_single_actions = value;
                save_settings(&self.settings);
            }
            Message::ToggleAutoRefresh(value) => {
                self.settings.auto_refresh_devices = value;
                save_settings(&self.settings);
            }
            Message::ThemeChanged(index) => {
                self.settings.theme = ThemeChoice::from_index(index.unwrap_or(0));
                save_settings(&self.settings);
            }
            Message::AdbPathChanged(text) => {
                self.settings.adb_path = text.trim().to_string();
                self.adb = if self.settings.adb_path.is_empty() {
                    AdbClient::new()
                } else {
                    AdbClient::with_path(PathBuf::from(&self.settings.adb_path))
                };
                save_settings(&self.settings);
            }
            Message::TestAdb => {
                let adb = self.adb.clone();
                self.load_task = Some(context.spawn_background(move |_| {
                    let result = adb.run(&["version"]).map_err(|e| e.to_string());
                    Message::AdbTested(result)
                }));
            }
            Message::AdbTested(result) => {
                match &result {
                    Ok(out) => {
                        self.adb_ok = Some(true);
                        self.adb_test = Some(out.lines().next().unwrap_or("adb works").to_string());
                    }
                    Err(e) => {
                        self.adb_ok = Some(false);
                        self.adb_test = Some(format!("adb failed: {e}"));
                    }
                }
                self.log.push(format!(
                    "ADB test: {}",
                    self.adb_test.clone().unwrap_or_default()
                ));
            }
            Message::BackupFolderChanged(text) => {
                self.settings.backup_folder = text.trim().to_string();
                save_settings(&self.settings);
            }
            Message::SettingsSearchChanged(text) => {
                self.settings_search = text;
            }
            Message::StatCard(index) => {
                self.filter = Filter::new();
                match index {
                    0 => self.filter.removal = Removal::Recommended,
                    1 => self.filter.state = PackageState::Disabled,
                    2 => self.filter.state = PackageState::Uninstalled,
                    3 => self.filter.removal = Removal::Unsafe,
                    _ => {}
                }
                self.page = Page::Packages;
                self.refilter();
            }
            Message::BrowseAllPackages => {
                self.filter = Filter::new();
                self.page = Page::Packages;
                self.refilter();
            }
            Message::ResetSettings => {
                self.reset_pending = true;
            }
            Message::ResetConfirmed(result) => {
                self.reset_pending = false;
                if result == ContentDialogResult::Primary {
                    self.settings = AppSettings::default();
                    self.disable_mode = self.settings.default_disable;
                    self.expert_mode = self.settings.expert_mode;
                    self.adb = AdbClient::new();
                    save_settings(&self.settings);
                    self.log.push("Settings reset to defaults.".to_string());
                }
            }
            Message::Navigate(tag) => {
                self.page = match tag.as_deref() {
                    Some("home") => Page::Home,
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
        let theme = match self.settings.theme {
            ThemeChoice::System => WindowTheme::System,
            ThemeChoice::Light => WindowTheme::Light,
            ThemeChoice::Dark => WindowTheme::Dark,
        };
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(SystemBackdrop::Mica)
                .theme(theme)
                .client_size(1280.0, 800.0),
        );
        context.window_title("UAD WinUI — Android debloater".to_string());

        let page_content: View = match self.page {
            Page::Home => self.home_view(context),
            Page::Packages => self.packages_view(context),
            Page::Log => self.log_view(),
            Page::Settings => self.settings_view(context),
        };

        let (dialog, dialog_open, dialog_callback): (
            ContentDialog,
            bool,
            Callback<ContentDialogResult>,
        ) = if let Some(pending) = &self.pending_batch {
            let verb = match pending.target {
                PackageState::Uninstalled => "Uninstall",
                PackageState::Disabled => "Disable",
                PackageState::Enabled => "Restore",
                PackageState::All => "Change",
            };
            (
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
                    .primary_button_text(format!("{} {} package(s)", verb, pending.ids.len())),
                true,
                context.callback(Message::BatchConfirmed),
            )
        } else if self.reset_pending {
            (
                ContentDialog::new()
                    .title("Reset all settings?")
                    .content(
                        "Every setting returns to its default: theme, ADB path, backup                         folder, default action, confirmations, expert mode and the rest.                         Your snapshots and backups are not deleted.",
                    )
                    .primary_button_text("Reset settings"),
                true,
                context.callback(Message::ResetConfirmed),
            )
        } else {
            (
                ContentDialog::new(),
                false,
                context.callback(Message::BatchConfirmed),
            )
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
                            .tag("home")
                            .icon(Symbol::Home)
                            .content("Home")
                            .is_selected(self.page == Page::Home),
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
                    .is_open(dialog_open)
                    .on_closed(dialog_callback),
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
                        .children((subtitle_text(model), caption_text(detail))),
                    StackPanel::new().grid_column(2).spacing(8.0).children((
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

    // ------------------------------------------------------------------
    // Settings page (v3) — Windows Settings pattern, hand-built in Reactor:
    // one scrollable column, sections in frequency order, each setting a
    // 68px card (icon | title + description | control right-aligned).
    // Every change applies immediately and is saved at once. No Save button.
    // ------------------------------------------------------------------

    fn setting_card(icon: Symbol, title: &str, description: &str, control: View) -> Border {
        Border::new()
            .border_thickness(1.0)
            .corner_radius(4.0)
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .padding(16.0)
            .content(
                Grid::new()
                    .columns([GridLength::Pixel(36.0), GridLength::STAR, GridLength::Auto])
                    .children((
                        SymbolIcon::new().symbol(icon).width(20.0).height(20.0),
                        StackPanel::new()
                            .grid_column(1)
                            .spacing(2.0)
                            .children((body_strong_text(title), caption_text(description))),
                        Grid::new().grid_column(2).children((control,)),
                    )),
            )
    }

    fn section_header(title: &str) -> TextBlock {
        body_strong_text(title)
    }

    fn settings_view(&self, context: &mut ViewContext<Self>) -> View {
        let query = self.settings_search.trim().to_lowercase();
        let matches = |text: &str| query.is_empty() || text.to_lowercase().contains(&query);
        let theme_labels: Vec<Rc<str>> = vec![
            Rc::from("Use system setting"),
            Rc::from("Light"),
            Rc::from("Dark"),
        ];
        let action_labels: Vec<Rc<str>> =
            vec![Rc::from("Disable (recommended)"), Rc::from("Uninstall")];

        let mut sections: Vec<View> = Vec::new();

        if matches("appearance theme dark light") {
            sections.push(
                StackPanel::new()
                    .spacing(4.0)
                    .children((
                        Self::section_header("Appearance"),
                        Self::setting_card(
                            Symbol::Setting,
                            "Theme",
                            "The app follows Windows by default. Changing this applies immediately.",
                            ComboBox::new()
                                .items_source(theme_labels)
                                .selected_index(Some(self.settings.theme.index()))
                                .on_selection_changed(context.callback(Message::ThemeChanged))
                                .into(),
                        ),
                    ))
                    .into(),
            );
        }

        if matches("device adb path test connection refresh") {
            let adb_status = self
                .adb_test
                .clone()
                .unwrap_or_else(|| "Not tested yet.".to_string());
            sections.push(
                StackPanel::new()
                    .spacing(4.0)
                    .children((
                        Self::section_header("Device & ADB"),
                        Self::setting_card(
                            Symbol::Phone,
                            "ADB path",
                            "Leave empty to use adb from PATH. Changing it takes effect on the next scan.",
                            StackPanel::new()
                                .orientation(Orientation::Horizontal)
                                .spacing(8.0)
                                .children((
                                    TextBox::new()
                                        .width(320.0)
                                        .placeholder_text("adb")
                                        .text(self.settings.adb_path.clone())
                                        .on_text_changed(context.callback(|text: Rc<str>| {
                                            Message::AdbPathChanged(text.to_string())
                                        })),
                                    Button::new()
                                        .on_click(context.message(Message::TestAdb))
                                        .content("Test"),
                                ))
                                .into(),
                        ),
                        Self::setting_card(
                            Symbol::Sync,
                            "ADB status",
                            &adb_status,
                            TextBlock::new().text("").into(),
                        ),
                        Self::setting_card(
                            Symbol::Refresh,
                            "Refresh devices on launch",
                            "Look for connected phones automatically when the app starts.",
                            ToggleSwitch::new()
                                .is_on(self.settings.auto_refresh_devices)
                                .on_toggled(context.callback(Message::ToggleAutoRefresh))
                                .into(),
                        ),
                    ))
                    .into(),
            );
        }

        if matches("debloat behaviour default action ask batch uninstalled unsafe") {
            sections.push(
                StackPanel::new()
                    .spacing(4.0)
                    .children((
                        Self::section_header("Debloat behaviour"),
                        Self::setting_card(
                            Symbol::Delete,
                            "Default action",
                            "Disable keeps the app installed but inactive (recommended on Android 6+). Uninstall removes it for this user.",
                            ComboBox::new()
                                .items_source(action_labels)
                                .selected_index(Some(if self.settings.default_disable {
                                    0
                                } else {
                                    1
                                }))
                                .on_selection_changed(context.callback(|index: Option<usize>| {
                                    Message::ToggleDisableMode(index == Some(0))
                                }))
                                .into(),
                        ),
                        Self::setting_card(
                            Symbol::Important,
                            "Ask before a batch",
                            "Show a confirmation dialog naming the device and the consequence before changing several packages at once.",
                            ToggleSwitch::new()
                                .is_on(self.settings.ask_before_batch)
                                .on_toggled(context.callback(Message::ToggleAskBeforeBatch))
                                .into(),
                        ),
                        Self::setting_card(
                            Symbol::List,
                            "Include uninstalled packages",
                            "List packages that are already uninstalled, so they can be restored from here. Changing this re-scans the device.",
                            ToggleSwitch::new()
                                .is_on(self.settings.include_uninstalled)
                                .on_toggled(context.callback(Message::ToggleIncludeUninstalled))
                                .into(),
                        ),
                        Self::setting_card(
                            Symbol::Globe,
                            "Show Unsafe packages",
                            "Unsafe packages can break the phone. Hiding them removes them from the list; it does not delete anything.",
                            ToggleSwitch::new()
                                .is_on(self.settings.show_unsafe)
                                .on_toggled(context.callback(Message::ToggleShowUnsafe))
                                .into(),
                        ),
                    ))
                    .into(),
            );
        }

        if matches("safety expert snapshot confirm single actions") {
            sections.push(
                StackPanel::new()
                    .spacing(4.0)
                    .children((
                        Self::section_header("Safety"),
                        Self::setting_card(
                            Symbol::ProtectedDocument,
                            "Expert mode",
                            "Allow Unsafe packages to be selected and changed. Off by default — Unsafe packages can break core phone functions.",
                            ToggleSwitch::new()
                                .is_on(self.settings.expert_mode)
                                .on_toggled(context.callback(Message::ToggleExpert))
                                .into(),
                        ),
                        Self::setting_card(
                            Symbol::Save,
                            "Snapshot before every batch",
                            "Write a backup file of the affected packages before the first command, so a batch can be restored. On by default.",
                            ToggleSwitch::new()
                                .is_on(self.settings.snapshot_before_batch)
                                .on_toggled(context.callback(Message::ToggleSnapshot))
                                .into(),
                        ),
                        Self::setting_card(
                            Symbol::Accept,
                            "Confirm single actions",
                            "Ask before changing one package from its row or detail pane, not just before batches.",
                            ToggleSwitch::new()
                                .is_on(self.settings.confirm_single_actions)
                                .on_toggled(context.callback(Message::ToggleConfirmSingle))
                                .into(),
                        ),
                    ))
                    .into(),
            );
        }

        if matches("backup folder snapshots") {
            sections.push(
                StackPanel::new()
                    .spacing(4.0)
                    .children((
                        Self::section_header("Backups"),
                        Self::setting_card(
                            Symbol::Folder,
                            "Backup folder",
                            "Where batch snapshots are written. Leave empty for the default folder under your app data.",
                            TextBox::new()
                                .width(320.0)
                                .placeholder_text(
                                    default_backup_folder().to_string_lossy().to_string(),
                                )
                                .text(self.settings.backup_folder.clone())
                                .on_text_changed(context.callback(|text: Rc<str>| {
                                    Message::BackupFolderChanged(text.to_string())
                                }))
                                .into(),
                        ),
                    ))
                    .into(),
            );
        }

        // About — always last, an Expander.
        if matches("about version list reset") {
            sections.push(
                Expander::new()
                    .header(body_strong_text("About UAD WinUI"))
                    .content(
                        StackPanel::new()
                            .spacing(12.0)
                            .children((
                                body_text("UAD WinUI 0.1.0 — Android debloater for Windows."),
                                body_text(format!(
                                    "Debloat list: UAD-ng 1.3.1 snapshot, {} entries, embedded. The app works offline from the embedded list.",
                                    self.lists.len()
                                )),
                                body_text(
                                    "Built with windows-reactor (Rust) and the Windows App SDK. GPL-3.0 — a derivative of UAD-ng; see LICENSE and the repository for attribution.",
                                ),
                                body_text(
                                    "Shortcuts: Ctrl+F focuses search. Esc clears search / closes dialogs. Space toggles the focused row's checkbox. Arrows move in the list.",
                                ),
                                Button::new()
                                    .on_click(context.message(Message::ResetSettings))
                                    .content("Reset all settings"),
                            )),
                    )
                    .into(),
            );
        }

        if sections.is_empty() {
            sections.push(
                StackPanel::new()
                    .spacing(12.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .children((
                        subtitle_text(format!("No settings match '{}'", self.settings_search)),
                        Button::new()
                            .style(ButtonStyle::Accent)
                            .on_click(
                                context.message(Message::SettingsSearchChanged(String::new())),
                            )
                            .content("Clear search"),
                    ))
                    .into(),
            );
        }

        Grid::new()
            .grid_row(1)
            .rows([GridLength::Auto, GridLength::Auto, GridLength::STAR])
            .children((
                title_text("Settings"),
                TextBox::new()
                    .grid_row(1)
                    .width(360.0)
                    .placeholder_text("Find a setting")
                    .text(self.settings_search.clone())
                    .on_text_changed(context.callback(|text: Rc<str>| {
                        Message::SettingsSearchChanged(text.to_string())
                    })),
                ScrollViewer::new()
                    .grid_row(2)
                    .content(StackPanel::new().spacing(16.0).children(sections)),
            ))
            .into()
    }

    // ------------------------------------------------------------------
    // Home page (v3) — the dashboard. Identity -> live status -> stat
    // cards -> quick actions -> recent activity + list info. The package
    // list is no longer the first thing a user sees.
    // ------------------------------------------------------------------

    fn last_scan_text(&self) -> String {
        match self.last_scan {
            Some(t) => match SystemTime::now().duration_since(t) {
                Ok(d) => {
                    if d < Duration::from_secs(60) {
                        "Last scanned just now".to_string()
                    } else if d < Duration::from_secs(3600) {
                        format!("Last scanned {} min ago", d.as_secs() / 60)
                    } else {
                        format!("Last scanned {} h ago", d.as_secs() / 3600)
                    }
                }
                Err(_) => "Last scanned just now".to_string(),
            },
            None => "Not scanned yet".to_string(),
        }
    }

    // ------------------------------------------------------------------
    // Home page (v4) — two real states, because the v3 dashboard of
    // dimmed "—" cards and disabled buttons read as a broken page when no
    // device was connected (the user: "the Home page is worst").
    //
    // No device  -> onboarding hero: big phone icon, a real checklist with
    //               check circles, ONE big primary button. No stat cards,
    //               no disabled buttons, no "Browse all 0 packages".
    // Device      -> dashboard: device hero + status pill, stat cards with
    //               coloured numbers, a segmented safety bar, quick actions,
    //               recent activity with outcome icons, list info.
    // Both scroll — nothing clips on a short window.
    // ------------------------------------------------------------------

    fn checklist_row(done: bool, failed: bool, number: &str, text: &str) -> Grid {
        let (mark, bg) = if done {
            ("✓", Color::rgb(16, 124, 16))
        } else if failed {
            ("✕", Color::rgb(196, 43, 28))
        } else {
            (number, Color::rgb(96, 96, 96))
        };
        Grid::new()
            .columns([GridLength::Pixel(32.0), GridLength::STAR])
            .children((
                Border::new()
                    .width(28.0)
                    .height(28.0)
                    .corner_radius(14.0)
                    .background(bg)
                    .content(
                        TextBlock::new()
                            .text(mark)
                            .font_size(14.0)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Color::rgb(255, 255, 255))
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    ),
                body_text(text).grid_column(1),
            ))
    }

    fn stat_card(&self, context: &mut ViewContext<Self>, index: usize) -> View {
        let (recommended, _advanced, _expert, unsafe_count) = self.tier_counts();
        let disabled = self
            .packages
            .iter()
            .filter(|p| p.state == PackageState::Disabled)
            .count();
        let uninstalled = self
            .packages
            .iter()
            .filter(|p| p.state == PackageState::Uninstalled)
            .count();
        let (number, label, icon, colour) = match index {
            0 => (
                recommended.to_string(),
                "Safe to remove",
                "✓",
                Color::rgb(16, 124, 16),
            ),
            1 => (
                disabled.to_string(),
                "Disabled",
                "⊘",
                Color::rgb(157, 93, 0),
            ),
            2 => (
                uninstalled.to_string(),
                "Uninstalled",
                "↺",
                Color::rgb(0, 120, 215),
            ),
            3 => (
                unsafe_count.to_string(),
                "Needs care",
                "✕",
                Color::rgb(196, 43, 28),
            ),
            _ => ("—".to_string(), "", "", Color::rgb(96, 96, 96)),
        };
        card(
            Button::new()
                .style(ButtonStyle::Subtle)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .vertical_alignment(VerticalAlignment::Stretch)
                .on_click(context.message(Message::StatCard(index)))
                .content(
                    StackPanel::new().spacing(2.0).children((
                        TextBlock::new()
                            .text(format!("{icon}  {number}"))
                            .font_size(28.0)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(colour),
                        caption_text(label),
                    )),
                ),
        )
        .grid_column(i32::try_from(index).unwrap_or(0))
        .into()
    }

    fn safety_bar(&self) -> View {
        let (recommended, advanced, expert, unsafe_count) = self.tier_counts();
        let total = (recommended + advanced + expert + unsafe_count).max(1) as f64;
        Grid::new()
            .columns([
                GridLength::Star((recommended.max(1) as f64) / total * 4.0),
                GridLength::Star((advanced.max(1) as f64) / total * 4.0),
                GridLength::Star((expert.max(1) as f64) / total * 4.0),
                GridLength::Star((unsafe_count.max(1) as f64) / total * 4.0),
            ])
            .column_spacing(4.0)
            .children((
                Border::new()
                    .height(10.0)
                    .corner_radius(5.0)
                    .background(Color::rgb(16, 124, 16)),
                Border::new()
                    .grid_column(1)
                    .height(10.0)
                    .corner_radius(5.0)
                    .background(Color::rgb(157, 93, 0)),
                Border::new()
                    .grid_column(2)
                    .height(10.0)
                    .corner_radius(5.0)
                    .background(Color::rgb(196, 80, 0)),
                Border::new()
                    .grid_column(3)
                    .height(10.0)
                    .corner_radius(5.0)
                    .background(Color::rgb(196, 43, 28)),
            ))
            .into()
    }

    fn home_view(&self, context: &mut ViewContext<Self>) -> View {
        let header_caption = format!(
            "{} · List: UAD-ng 1.3.1, {} entries",
            self.last_scan_text(),
            self.lists.len()
        );

        // ---- No device: onboarding, not a dashboard of empty cards. ----
        if self.phone.is_none() {
            let device_done = !self.devices.is_empty();
            let adb_failed = self.adb_ok == Some(false);
            return ScrollViewer::new()
                .grid_row(1)
                .content(
                    StackPanel::new()
                        .spacing(16.0)
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .children((
                            SymbolIcon::new()
                                .symbol(Symbol::Phone)
                                .width(64.0)
                                .height(64.0),
                            subtitle_text("Connect your phone to start debloating"),
                            body_text(
                                "UAD WinUI finds the bloatware on your Android phone and \
                                removes or disables it safely — per user, reversibly, with \
                                a backup before every batch.",
                            ),
                            card(
                                StackPanel::new()
                                    .spacing(12.0)
                                    .children((
                                        body_strong_text("Set up your phone once"),
                                        Self::checklist_row(
                                            false,
                                            false,
                                            "1",
                                            "Enable Developer options (tap Build number 7 times)",
                                        ),
                                        Self::checklist_row(
                                            false,
                                            false,
                                            "2",
                                            "Turn on USB debugging in Developer options",
                                        ),
                                        Self::checklist_row(
                                            device_done,
                                            false,
                                            "3",
                                            "Connect the phone by USB",
                                        ),
                                        Self::checklist_row(
                                            device_done,
                                            adb_failed,
                                            "4",
                                            "Authorise this PC on the phone — and make sure adb is installed",
                                        ),
                                    )),
                            ),
                            Button::new()
                                .style(ButtonStyle::Accent)
                                .on_click(context.message(Message::RefreshDevices))
                                .content("Refresh devices"),
                            caption_text(
                                "Debloat list: UAD-ng 1.3.1, 5,399 entries, embedded — works offline.",
                            ),
                        )),
                )
                .into();
        }

        // ---- Device connected: the dashboard. ----
        let (recommended, advanced, expert, unsafe_count) = self.tier_counts();
        let recent: Vec<View> = self
            .log
            .iter()
            .rev()
            .take(5)
            .map(|line| {
                let (icon, colour) = if line.contains("FAILED") {
                    ("✕", Color::rgb(196, 43, 28))
                } else if line.contains("ok") || line.contains("Scanned") {
                    ("✓", Color::rgb(16, 124, 16))
                } else {
                    ("•", Color::rgb(96, 96, 96))
                };
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(8.0)
                    .children((
                        TextBlock::new()
                            .text(icon)
                            .font_size(14.0)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(colour),
                        body_text(line.clone()),
                    ))
                    .into()
            })
            .collect();

        ScrollViewer::new()
            .grid_row(1)
            .content(
                Grid::new()
                    .rows([
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::STAR,
                    ])
                    .children((
                        StackPanel::new()
                            .spacing(4.0)
                            .children((
                                title_text("Home"),
                                caption_text(header_caption),
                            )),
                        Grid::new().grid_row(1).children((
                            self.device_card(context),
                        )),
                        Grid::new()
                            .grid_row(2)
                            .columns([
                                GridLength::STAR,
                                GridLength::STAR,
                                GridLength::STAR,
                                GridLength::STAR,
                            ])
                            .column_spacing(12.0)
                            .children((
                                self.stat_card(context, 0),
                                self.stat_card(context, 1),
                                self.stat_card(context, 2),
                                self.stat_card(context, 3),
                            )),
                        StackPanel::new()
                            .grid_row(3)
                            .spacing(4.0)
                            .children((
                                self.safety_bar(),
                                caption_text(format!(
                                    "{recommended} safe · {advanced} advanced · {expert} expert · {unsafe_count} unsafe"
                                )),
                            )),
                        StackPanel::new()
                            .grid_row(4)
                            .orientation(Orientation::Horizontal)
                            .spacing(8.0)
                            .children((
                                Button::new()
                                    .style(ButtonStyle::Accent)
                                    .is_enabled(recommended > 0)
                                    .on_click(context.message(Message::SelectAllRecommended))
                                    .content("Select all Recommended"),
                                Button::new()
                                    .is_enabled(!self.last_batch.is_empty())
                                    .on_click(context.message(Message::RestoreAll))
                                    .content("Restore all"),
                                Button::new()
                                    .on_click(context.message(Message::BrowseAllPackages))
                                    .content(format!(
                                        "Browse all {} packages →",
                                        self.packages.len()
                                    )),
                            )),
                        Grid::new()
                            .grid_row(5)
                            .columns([GridLength::Star(2.0), GridLength::STAR])
                            .column_spacing(16.0)
                            .children((
                                card(
                                    StackPanel::new()
                                        .spacing(8.0)
                                        .children((
                                            body_strong_text("Recent activity"),
                                            StackPanel::new().spacing(4.0).children(recent),
                                            Button::new()
                                                .on_click(context.message(Message::Navigate(Some(
                                                    "log".to_string(),
                                                ))))
                                                .content("View full log →"),
                                        )),
                                ),
                                card(
                                    StackPanel::new()
                                        .spacing(8.0)
                                        .children((
                                            body_strong_text("About this list"),
                                            body_text(format!(
                                                "UAD-ng 1.3.1 snapshot · {} entries · embedded, works offline",
                                                self.lists.len()
                                            )),
                                            body_text(
                                                "Uninstalls are per user and reversible; a factory reset restores everything.",
                                            ),
                                        )),
                                )
                                .grid_column(1),
                            )),
                    )),
            )
            .into()
    }
}
