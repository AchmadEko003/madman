use crate::systemd::{ServiceDetail, ServiceMode, SystemdClient, UnitInfo, display_name};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

// ---------------------------------------------------------------------------
// Restart options — value + short description shown in the dropdown
// ---------------------------------------------------------------------------

pub struct RestartOption {
    pub value: &'static str,
    pub description: &'static str,
}

pub const RESTART_OPTIONS: &[RestartOption] = &[
    RestartOption { value: "no",          description: "Never restart (default)" },
    RestartOption { value: "always",      description: "Always restart regardless of exit reason" },
    RestartOption { value: "on-failure",  description: "Restart only on non-zero exit code or crash" },
    RestartOption { value: "on-abnormal", description: "Restart on crash, timeout, or watchdog failure" },
    RestartOption { value: "on-success",  description: "Restart only on clean exit code 0 (rarely used)" },
    RestartOption { value: "on-abort",    description: "Restart on unhandled signal termination" },
    RestartOption { value: "on-watchdog", description: "Restart only on watchdog timeout" },
];

// ---------------------------------------------------------------------------
// ProtectHome options
// ---------------------------------------------------------------------------

pub struct BoolOption {
    pub value: &'static str,
    pub description: &'static str,
}

pub const PROTECT_HOME_OPTIONS: &[BoolOption] = &[
    BoolOption { value: "false", description: "No restriction — service can access home directories" },
    BoolOption { value: "true",  description: "Home directories are inaccessible to the service" },
    BoolOption { value: "read-only", description: "Home directories are visible but read-only" },
    BoolOption { value: "tmpfs", description: "Home directories are replaced with empty tmpfs" },
];

pub fn protect_home_index_of(value: &str) -> usize {
    PROTECT_HOME_OPTIONS
        .iter()
        .position(|o| o.value == value)
        .unwrap_or(0) // default false
}

pub fn restart_index_of(value: &str) -> usize {
    RESTART_OPTIONS
        .iter()
        .position(|o| o.value == value)
        .unwrap_or(2) // default to on-failure
}

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    ModeSelect,
    List,
    Detail,
    Create,
    Update,
    Delete,
    Message,
    FilePicker,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormField {
    Name,
    Description,
    ExecStart,
    User,
    WorkingDirectory,
    Environment,
    EnvironmentFile,
    Port,
    Restart,
    RestartSec,
    StartLimitBurst,
    StartLimitIntervalSec,
    CpuQuota,
    MemoryMax,
    ProtectHome,
    WantedBy,
}

impl FormField {
    pub fn all() -> Vec<FormField> {
        vec![
            FormField::Name,
            FormField::Description,
            FormField::ExecStart,
            FormField::User,
            FormField::WorkingDirectory,
            FormField::Environment,
            FormField::EnvironmentFile,
            FormField::Port,
            FormField::Restart,
            FormField::RestartSec,
            FormField::StartLimitBurst,
            FormField::StartLimitIntervalSec,
            FormField::CpuQuota,
            FormField::MemoryMax,
            FormField::ProtectHome,
            FormField::WantedBy,
        ]
    }

    pub fn label(&self) -> &str {
        match self {
            FormField::Name => "Service Name",
            FormField::Description => "Description",
            FormField::ExecStart => "ExecStart  (Tab: browse)",
            FormField::User => "User",
            FormField::WorkingDirectory => "WorkingDirectory  (Tab: browse)",
            FormField::Environment => "Environment",
            FormField::EnvironmentFile => "EnvironmentFile  (Tab: browse)",
            FormField::Port => "Port",
            FormField::Restart => "Restart  (Enter: open/close)",
            FormField::RestartSec => "RestartSec",
            FormField::StartLimitBurst => "StartLimitBurst",
            FormField::StartLimitIntervalSec => "StartLimitIntervalSec",
            FormField::CpuQuota => "CPUQuota",
            FormField::MemoryMax => "MemoryMax",
            FormField::ProtectHome => "ProtectHome  (Enter: open/close)",
            FormField::WantedBy => "WantedBy",
        }
    }

    /// Returns true for fields that support the file picker
    pub fn supports_picker(&self) -> bool {
        matches!(self, FormField::ExecStart | FormField::WorkingDirectory | FormField::EnvironmentFile)
    }

    /// Returns true for fields that are select dropdowns (not free text)
    #[allow(dead_code)]
    pub fn is_select(&self) -> bool {
        matches!(self, FormField::Restart | FormField::ProtectHome)
    }

    /// Optional warning shown in yellow in the hint panel.
    pub fn warning(&self) -> Option<&str> {
        match self {
            FormField::MemoryMax =>
                Some("⚠ Exceeding this limit kills the process immediately (OOM). Set with care."),
            FormField::CpuQuota =>
                Some("⚠ Setting this too low may make the service unresponsive under load."),
            FormField::Restart =>
                Some("⚠ 'always' restarts even on clean exit — use 'on-failure' for most services."),
            FormField::ProtectHome =>
                Some("⚠ Enabling this may break services that need to read user home directories."),
            FormField::Environment =>
                Some("⚠ Secrets visible in unit file. Use EnvironmentFile for sensitive values."),
            _ => None,
        }
    }

    /// Returns true for numeric-only fields
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            FormField::RestartSec | FormField::StartLimitBurst | FormField::StartLimitIntervalSec
                | FormField::Port
        )
    }

    /// Multi-line contextual help shown in the right panel when this field is focused.
    /// For Restart the per-option description is rendered separately via RESTART_OPTIONS.
    pub fn hint(&self) -> &str {
        match self {
            FormField::Name =>
                "The name of the systemd service.\n\n\
                 Do not include the prefix or suffix — the file will be saved as:\n\
                 <name>.service\n\n\
                 Example: myapp  →  myapp.service",

            FormField::Description =>
                "A short human-readable description of what this service does.\n\n\
                 Shown in `systemctl status` and journal output.\n\n\
                 Example: My Application Server",

            FormField::ExecStart =>
                "The full command to run when the service starts.\n\n\
                 Must be an absolute path. Arguments are space-separated.\n\n\
                 Press Tab to browse the filesystem and pick a binary.\n\n\
                 Example: /usr/bin/python3 /opt/myapp/server.py",

            FormField::User =>
                "The Unix user account the service process runs as.\n\n\
                 Pre-filled with the current user. Leave empty to run as root.\n\n\
                 Example: www-data",

            FormField::WorkingDirectory =>
                "The working directory set before the process starts.\n\n\
                 Must be an absolute path. Leave empty to use the default (/).\n\n\
                 Press Tab to browse and select a directory.\n\n\
                 Example: /opt/myapp",

            FormField::Environment =>
                "Inline environment variables passed to the service process.\n\n\
                 Format: KEY=value  (space-separated for multiple)\n\n\
                 Example: NODE_ENV=production LOG_LEVEL=info\n\n\
                 For sensitive values use EnvironmentFile instead.",

            FormField::EnvironmentFile =>
                "Path to a file containing environment variables.\n\n\
                 Each line in the file should be KEY=value.\n\
                 Lines starting with # are comments.\n\n\
                 Press Tab to browse the filesystem and pick a file.\n\n\
                 Example: /etc/myapp/env",

            FormField::Port =>
                "The network port your application listens on.\n\n\
                 This is informational only — it does not open firewall rules.\n\
                 It sets the Environment variable PORT for the process.\n\n\
                 Leave empty if your service does not use a fixed port.\n\n\
                 Example: 8080",

            FormField::Restart =>
                "Controls when systemd automatically restarts the service.\n\n\
                 Press Enter to open the selector, then ↑/↓ to choose,\n\
                 Enter or Space to confirm, Esc to cancel.\n\n\
                 See the right panel for descriptions of each option.",

            FormField::RestartSec =>
                "Number of seconds systemd waits before restarting the service\n\
                 after it exits.\n\n\
                 Adds a cooldown between restart attempts to avoid rapid crash loops.\n\n\
                 Default: 3\n\
                 Accepts: positive integers only",

            FormField::StartLimitBurst =>
                "Maximum number of times the service may be restarted within\n\
                 the StartLimitIntervalSec window.\n\n\
                 If this limit is exceeded, systemd stops trying to restart\n\
                 and marks the unit as failed.\n\n\
                 Default: 5\n\
                 Accepts: positive integers only",

            FormField::StartLimitIntervalSec =>
                "The time window in seconds over which StartLimitBurst is counted.\n\n\
                 Set to 0 to disable the rate limit entirely.\n\n\
                 Default: 60\n\
                 Accepts: positive integers only",

            FormField::CpuQuota =>
                "Limits the CPU time the service may use, as a percentage.\n\n\
                 100% means one full CPU core. Values above 100% allow use\n\
                 of multiple cores (e.g. 200% = 2 cores).\n\n\
                 Leave empty to impose no CPU limit.\n\n\
                 Examples: 50%   150%   25%\n\n\
                 See the hint panel for your server's core count.",

            FormField::MemoryMax =>
                "Hard limit on memory the service may use.\n\n\
                 If the limit is exceeded the kernel OOM-killer terminates\n\
                 the service.\n\n\
                 Leave empty to impose no memory limit.\n\n\
                 Suffixes: K (kilobytes), M (megabytes), G (gigabytes)\n\
                 Examples: 256M   1G   512M\n\n\
                 Must include a unit suffix (K / M / G).\n\
                 A bare number (e.g. 512) is interpreted as bytes.",

            FormField::ProtectHome =>
                "Restricts service access to user home directories (/home, /root, /run/user).\n\n\
                 Press Enter to open the selector.\n\n\
                 false      — no restriction (default)\n\
                 true       — directories are inaccessible\n\
                 read-only  — directories are visible but read-only\n\
                 tmpfs      — replaced with an empty tmpfs mount",

            FormField::WantedBy =>
                "Defines which target this service is pulled into when enabled.\n\n\
                 `multi-user.target` is the standard for most server daemons\n\
                 (equivalent to runlevel 3 — multi-user, non-graphical).\n\n\
                 Example: multi-user.target",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServiceForm {
    pub name: String,
    pub description: String,
    pub exec_start: String,
    pub user: String,
    pub working_directory: String,
    pub environment: String,
    pub environment_file: String,
    pub port: String,
    /// The raw value written to the unit file
    pub restart: String,
    /// Index into RESTART_OPTIONS — drives the dropdown
    pub restart_selected: usize,
    pub restart_sec: String,
    pub start_limit_burst: String,
    pub start_limit_interval_sec: String,
    pub cpu_quota: String,
    pub memory_max: String,
    pub protect_home: String,
    pub protect_home_selected: usize,
    pub protect_home_open: bool,
    pub wanted_by: String,
    pub active_field: usize,
    /// Whether the Restart dropdown is open (expanded)
    pub restart_open: bool,
}

impl ServiceForm {
    pub fn new() -> Self {
        let user = std::env::var("SUDO_USER")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default();
        let restart_selected = restart_index_of("on-failure");
        let protect_home_selected = protect_home_index_of("false");
        Self {
            name: String::new(),
            description: String::new(),
            exec_start: String::new(),
            user,
            working_directory: String::new(),
            environment: String::new(),
            environment_file: String::new(),
            port: String::new(),
            restart: RESTART_OPTIONS[restart_selected].value.to_string(),
            restart_selected,
            restart_sec: "3".to_string(),
            start_limit_burst: "5".to_string(),
            start_limit_interval_sec: "60".to_string(),
            cpu_quota: String::new(),
            memory_max: String::new(),
            protect_home: PROTECT_HOME_OPTIONS[protect_home_selected].value.to_string(),
            protect_home_selected,
            protect_home_open: false,
            wanted_by: "multi-user.target".to_string(),
            active_field: 0,
            restart_open: false,
        }
    }

    /// Call after changing restart_selected to sync the string value
    pub fn sync_restart(&mut self) {
        self.restart = RESTART_OPTIONS[self.restart_selected].value.to_string();
    }

    /// Call after changing protect_home_selected to sync the string value
    pub fn sync_protect_home(&mut self) {
        self.protect_home = PROTECT_HOME_OPTIONS[self.protect_home_selected].value.to_string();
    }

    pub fn get_field(&self, field: &FormField) -> &str {
        match field {
            FormField::Name => &self.name,
            FormField::Description => &self.description,
            FormField::ExecStart => &self.exec_start,
            FormField::User => &self.user,
            FormField::WorkingDirectory => &self.working_directory,
            FormField::Environment => &self.environment,
            FormField::EnvironmentFile => &self.environment_file,
            FormField::Port => &self.port,
            FormField::Restart => &self.restart,
            FormField::RestartSec => &self.restart_sec,
            FormField::StartLimitBurst => &self.start_limit_burst,
            FormField::StartLimitIntervalSec => &self.start_limit_interval_sec,
            FormField::CpuQuota => &self.cpu_quota,
            FormField::MemoryMax => &self.memory_max,
            FormField::ProtectHome => &self.protect_home,
            FormField::WantedBy => &self.wanted_by,
        }
    }

    pub fn get_field_mut(&mut self, idx: usize) -> &mut String {
        match idx {
            0  => &mut self.name,
            1  => &mut self.description,
            2  => &mut self.exec_start,
            3  => &mut self.user,
            4  => &mut self.working_directory,
            5  => &mut self.environment,
            6  => &mut self.environment_file,
            7  => &mut self.port,
            8  => &mut self.restart,
            9  => &mut self.restart_sec,
            10 => &mut self.start_limit_burst,
            11 => &mut self.start_limit_interval_sec,
            12 => &mut self.cpu_quota,
            13 => &mut self.memory_max,
            14 => &mut self.protect_home,
            15 => &mut self.wanted_by,
            _  => &mut self.name,
        }
    }

    pub fn set_field_by_idx(&mut self, idx: usize, value: String) {
        match idx {
            0  => self.name = value,
            1  => self.description = value,
            2  => self.exec_start = value,
            3  => self.user = value,
            4  => self.working_directory = value,
            5  => self.environment = value,
            6  => self.environment_file = value,
            7  => self.port = value,
            8  => self.restart = value,
            9  => self.restart_sec = value,
            10 => self.start_limit_burst = value,
            11 => self.start_limit_interval_sec = value,
            12 => self.cpu_quota = value,
            13 => self.memory_max = value,
            14 => self.protect_home = value,
            15 => self.wanted_by = value,
            _ => {}
        }
    }

    pub fn to_unit_file(&self) -> String {
        let mut content = String::new();

        // [Unit]
        content.push_str("[Unit]\n");
        if !self.description.is_empty() {
            content.push_str(&format!("Description={}\n", self.description));
        }
        content.push_str("After=network.target\n");
        // Journal error handling — always included
        content.push_str("OnFailure=journalctl@%n.service\n");
        content.push('\n');

        // [Service]
        content.push_str("[Service]\n");
        if !self.exec_start.is_empty() {
            content.push_str(&format!("ExecStart={}\n", self.exec_start));
        }
        if !self.user.is_empty() {
            content.push_str(&format!("User={}\n", self.user));
        }
        if !self.working_directory.is_empty() {
            content.push_str(&format!("WorkingDirectory={}\n", self.working_directory));
        }
        // Port as an env variable so the app can read $PORT
        if !self.port.is_empty() {
            content.push_str(&format!("Environment=PORT={}\n", self.port));
        }
        // Inline environment variables
        if !self.environment.is_empty() {
            content.push_str(&format!("Environment={}\n", self.environment));
        }
        // Environment file
        if !self.environment_file.is_empty() {
            content.push_str(&format!("EnvironmentFile={}\n", self.environment_file));
        }
        if !self.restart.is_empty() {
            content.push_str(&format!("Restart={}\n", self.restart));
        }
        if !self.restart_sec.is_empty() {
            content.push_str(&format!("RestartSec={}\n", self.restart_sec));
        }
        if !self.start_limit_burst.is_empty() {
            content.push_str(&format!("StartLimitBurst={}\n", self.start_limit_burst));
        }
        if !self.start_limit_interval_sec.is_empty() {
            content.push_str(&format!("StartLimitIntervalSec={}\n", self.start_limit_interval_sec));
        }
        if !self.cpu_quota.is_empty() {
            content.push_str(&format!("CPUQuota={}\n", self.cpu_quota));
        }
        if !self.memory_max.is_empty() {
            content.push_str(&format!("MemoryMax={}\n", self.memory_max));
        }
        // ProtectHome — only write if not default (false)
        if self.protect_home != "false" && !self.protect_home.is_empty() {
            content.push_str(&format!("ProtectHome={}\n", self.protect_home));
        }
        // Standard output/error to journal
        content.push_str("StandardOutput=journal\n");
        content.push_str("StandardError=journal\n");

        content.push_str("\n[Install]\n");
        if !self.wanted_by.is_empty() {
            content.push_str(&format!("WantedBy={}\n", self.wanted_by));
        }

        content
    }
}

// ---------------------------------------------------------------------------
// File picker state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct FilePicker {
    /// The field index in the form that will receive the picked path
    pub target_field: usize,
    /// Current directory being browsed
    pub current_dir: PathBuf,
    /// Entries in the current directory (dirs first, then files)
    pub entries: Vec<DirEntry>,
    /// Selected entry index
    pub selected: usize,
    /// Vertical scroll offset
    pub scroll: usize,
    /// Whether we are picking a file (ExecStart) or a directory (WorkingDirectory)
    pub pick_file: bool,
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub full_path: PathBuf,
}

impl FilePicker {
    pub fn new(target_field: usize, pick_file: bool, start_path: Option<PathBuf>) -> Self {
        let current_dir = start_path
            .and_then(|p| {
                if p.is_dir() {
                    Some(p)
                } else {
                    p.parent().map(|pp| pp.to_path_buf())
                }
            })
            .unwrap_or_else(|| PathBuf::from("/"));

        let mut picker = Self {
            target_field,
            current_dir,
            entries: vec![],
            selected: 0,
            scroll: 0,
            pick_file,
        };
        picker.refresh();
        picker
    }

    pub fn refresh(&mut self) {
        self.entries = read_dir_entries(&self.current_dir, self.pick_file);
        self.selected = 0;
        self.scroll = 0;
    }

    pub fn enter_selected(&mut self) -> Option<PathBuf> {
        if let Some(entry) = self.entries.get(self.selected) {
            if entry.is_dir {
                self.current_dir = entry.full_path.clone();
                self.refresh();
                None
            } else if self.pick_file {
                Some(entry.full_path.clone())
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Confirm current directory as picked path (for WorkingDirectory)
    pub fn confirm_dir(&self) -> PathBuf {
        if let Some(entry) = self.entries.get(self.selected) {
            if entry.is_dir {
                return entry.full_path.clone();
            }
        }
        self.current_dir.clone()
    }

    pub fn go_up(&mut self) {
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.refresh();
        }
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
            if self.selected < self.scroll {
                self.scroll = self.selected;
            }
        }
    }

    pub fn move_down(&mut self, visible_height: usize) {
        if self.selected + 1 < self.entries.len() {
            self.selected += 1;
            if self.selected >= self.scroll + visible_height {
                self.scroll = self.selected + 1 - visible_height;
            }
        }
    }
}

fn read_dir_entries(dir: &PathBuf, include_files: bool) -> Vec<DirEntry> {
    let mut dirs = vec![];
    let mut files = vec![];

    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue; // skip hidden
            }
            let is_dir = path.is_dir();
            if is_dir {
                dirs.push(DirEntry { name, is_dir: true, full_path: path });
            } else if include_files {
                files.push(DirEntry { name, is_dir: false, full_path: path });
            }
        }
    }

    dirs.sort_by(|a, b| a.name.cmp(&b.name));
    files.sort_by(|a, b| a.name.cmp(&b.name));
    dirs.extend(files);
    dirs
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct App {
    pub screen: Screen,
    pub mode: ServiceMode,
    /// Screen to return to when file picker closes
    pub prev_screen: Screen,
    pub services: Vec<UnitInfo>,
    pub selected_index: usize,
    #[allow(dead_code)]
    pub list_scroll: usize,
    pub detail: Option<ServiceDetail>,
    pub form: ServiceForm,
    pub file_picker: Option<FilePicker>,
    pub is_loading: bool,
    pub message: String,
    pub message_is_error: bool,
    pub filter: String,
    pub filter_mode: bool,
    pub show_all: bool,
    #[allow(dead_code)]
    pub delete_confirm: bool,
    pub client: Arc<Mutex<SystemdClient>>,
}

impl App {
    /// Create app with no client yet — mode selection happens on ModeSelect screen.
    /// `init_with_mode` must be called once the user picks a mode.
    pub async fn new() -> anyhow::Result<Self> {
        // Bootstrap with System mode; will be replaced after mode selection
        let client = SystemdClient::new(ServiceMode::System).await?;
        Ok(Self {
            screen: Screen::ModeSelect,
            mode: ServiceMode::System,
            prev_screen: Screen::ModeSelect,
            services: vec![],
            selected_index: 0,
            list_scroll: 0,
            detail: None,
            form: ServiceForm::new(),
            file_picker: None,
            is_loading: false,
            message: String::new(),
            message_is_error: false,
            filter: String::new(),
            filter_mode: false,
            show_all: false,
            delete_confirm: false,
            client: Arc::new(Mutex::new(client)),
        })
    }

    /// Reinitialise the D-Bus client for the chosen mode, then load services.
    pub async fn set_mode(&mut self, mode: ServiceMode) {
        self.mode = mode;
        match SystemdClient::new(mode).await {
            Ok(client) => {
                *self.client.lock().await = client;
                self.screen = Screen::List;
                self.load_services().await;
            }
            Err(e) => {
                self.show_message(format!("Failed to connect ({}): {}", mode.label(), e), true);
            }
        }
    }

    pub fn open_file_picker(&mut self, target_field: usize, pick_file: bool) {
        // Seed the picker with whatever's already in the field
        let existing: PathBuf = self.form.get_field_mut(target_field).clone().into();
        let picker = FilePicker::new(target_field, pick_file, Some(existing));
        self.file_picker = Some(picker);
        self.prev_screen = self.screen.clone();
        self.screen = Screen::FilePicker;
    }

    pub fn close_file_picker(&mut self, picked: Option<PathBuf>) {
        if let Some(path) = picked {
            if let Some(fp) = &self.file_picker {
                let idx = fp.target_field;
                self.form.set_field_by_idx(idx, path.to_string_lossy().to_string());
            }
        }
        self.file_picker = None;
        self.screen = self.prev_screen.clone();
    }

    pub fn filtered_services(&self) -> Vec<&UnitInfo> {
        let filter = self.filter.to_lowercase();
        self.services
            .iter()
            .filter(|s| {
                if !self.show_all && s.load_state == "not-found" {
                    return false;
                }
                if filter.is_empty() {
                    true
                } else {
                    s.name.to_lowercase().contains(&filter)
                        || s.description.to_lowercase().contains(&filter)
                }
            })
            .collect()
    }

    pub fn clamp_selected(&mut self) {
        let len = self.filtered_services().len();
        if len == 0 {
            self.selected_index = 0;
        } else if self.selected_index >= len {
            self.selected_index = len - 1;
        }
    }

    pub fn selected_service(&self) -> Option<&UnitInfo> {
        self.filtered_services().get(self.selected_index).copied()
    }

    pub fn show_message(&mut self, msg: impl Into<String>, is_error: bool) {
        self.message = msg.into();
        self.message_is_error = is_error;
        self.screen = Screen::Message;
    }

    pub async fn load_services(&mut self) {
        self.is_loading = true;
        let result = {
            let client = self.client.lock().await;
            client.list_services().await
        };
        match result {
            Ok(services) => {
                self.services = services;
                self.services.sort_by(|a, b| a.name.cmp(&b.name));
                self.clamp_selected();
            }
            Err(e) => {
                self.message = format!("Failed to load services: {}", e);
                self.message_is_error = true;
            }
        }
        self.is_loading = false;
    }

    pub async fn load_detail(&mut self, name: &str) {
        self.is_loading = true;
        let client = self.client.lock().await;
        match client.get_service_detail(name).await {
            Ok(detail) => {
                self.detail = Some(detail);
                self.screen = Screen::Detail;
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to load detail: {}", e), true);
            }
        }
        self.is_loading = false;
    }

    pub async fn start_service(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.start_service(name).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Started {}", name), false);
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to start: {}", e), true);
            }
        }
    }

    pub async fn stop_service(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.stop_service(name).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Stopped {}", name), false);
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to stop: {}", e), true);
            }
        }
    }

    pub async fn restart_service(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.restart_service(name).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Restarted {}", name), false);
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to restart: {}", e), true);
            }
        }
    }

    pub async fn enable_service(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.enable_service(name).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Enabled {}", name), false);
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to enable: {}", e), true);
            }
        }
    }

    pub async fn disable_service(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.disable_service(name).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Disabled {}", name), false);
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to disable: {}", e), true);
            }
        }
    }

    pub async fn create_service_from_form(&mut self) {
        let name = self.form.name.clone();
        let content = self.form.to_unit_file();
        let client = self.client.lock().await;
        match client.create_service(&name, &content).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Created service {}.service", name), false);
                self.form = ServiceForm::new();
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to create: {}", e), true);
            }
        }
    }

    pub async fn update_service_from_form(&mut self, original_name: String) {
        let content = self.form.to_unit_file();
        let client = self.client.lock().await;
        match client.update_service(&original_name, &content).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Updated {}", original_name), false);
                self.form = ServiceForm::new();
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to update: {}", e), true);
            }
        }
    }

    pub async fn delete_service(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.delete_service(name).await {
            Ok(_) => {
                drop(client);
                self.show_message(format!("Deleted {}", name), false);
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to delete: {}", e), true);
            }
        }
    }

    pub async fn load_service_into_form_for_update(&mut self, name: &str) {
        let client = self.client.lock().await;
        match client.get_service_detail(name).await {
            Ok(detail) => {
                let file_content = if !detail.unit_file_path.is_empty() {
                    client.read_unit_file(&detail.unit_file_path).await.unwrap_or_default()
                } else {
                    String::new()
                };
                drop(client);

                let current_user = std::env::var("SUDO_USER")
                    .or_else(|_| std::env::var("USER"))
                    .unwrap_or_default();
                let user_from_file = extract_field(&file_content, "User");

                let restart_val = extract_field_or(&file_content, "Restart", "on-failure");
                let restart_selected = restart_index_of(&restart_val);
                let protect_home_val = extract_field_or(&file_content, "ProtectHome", "false");
                let protect_home_selected = protect_home_index_of(&protect_home_val);

                // Extract PORT from Environment= lines
                let port = extract_env_var(&file_content, "PORT");
                // Extract remaining Environment= lines (excluding PORT=)
                let environment = extract_environment_without_port(&file_content);

                self.form = ServiceForm {
                    name: display_name(&detail.name).to_string(),
                    description: detail.description.clone(),
                    exec_start: detail.exec_start.clone(),
                    user: if user_from_file.is_empty() { current_user } else { user_from_file },
                    working_directory: extract_field(&file_content, "WorkingDirectory"),
                    environment,
                    environment_file: extract_field(&file_content, "EnvironmentFile"),
                    port,
                    restart: restart_val,
                    restart_selected,
                    restart_sec: extract_field_or(&file_content, "RestartSec", "3"),
                    start_limit_burst: extract_field_or(&file_content, "StartLimitBurst", "5"),
                    start_limit_interval_sec: extract_field_or(&file_content, "StartLimitIntervalSec", "60"),
                    cpu_quota: extract_field(&file_content, "CPUQuota"),
                    memory_max: extract_field(&file_content, "MemoryMax"),
                    protect_home: protect_home_val,
                    protect_home_selected,
                    protect_home_open: false,
                    wanted_by: extract_field_or(&file_content, "WantedBy", "multi-user.target"),
                    active_field: 0,
                    restart_open: false,
                };
                self.screen = Screen::Update;
            }
            Err(e) => {
                drop(client);
                self.show_message(format!("Failed to load service for edit: {}", e), true);
            }
        }
    }
}

fn extract_field(content: &str, key: &str) -> String {
    for line in content.lines() {
        if let Some(val) = line.strip_prefix(&format!("{}=", key)) {
            return val.trim().to_string();
        }
    }
    String::new()
}

fn extract_field_or(content: &str, key: &str, default: &str) -> String {
    let v = extract_field(content, key);
    if v.is_empty() {
        default.to_string()
    } else {
        v
    }
}

/// Extract a specific variable from `Environment=KEY=value` lines.
fn extract_env_var(content: &str, var: &str) -> String {
    let prefix = format!("{}=", var);
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Environment=") {
            if let Some(val) = rest.strip_prefix(&prefix) {
                return val.trim().to_string();
            }
        }
    }
    String::new()
}

/// Collect all `Environment=` values except those that start with `PORT=`.
/// Returns the number of logical CPU cores available on this system.
pub fn num_cpus() -> usize {
    // Read from /sys/devices/system/cpu/online or fall back to /proc/cpuinfo
    if let Ok(s) = std::fs::read_to_string("/sys/devices/system/cpu/online") {
        if let Some(n) = parse_cpu_list(s.trim()) {
            return n;
        }
    }
    // Fallback: count processor entries in /proc/cpuinfo
    if let Ok(s) = std::fs::read_to_string("/proc/cpuinfo") {
        let count = s.lines().filter(|l| l.starts_with("processor")).count();
        if count > 0 {
            return count;
        }
    }
    1
}

/// Parse a Linux CPU list like "0-11" or "0,2,4-7" and return the count.
fn parse_cpu_list(s: &str) -> Option<usize> {
    let mut count = 0usize;
    for part in s.split(',') {
        let part = part.trim();
        if let Some((a, b)) = part.split_once('-') {
            let lo: usize = a.trim().parse().ok()?;
            let hi: usize = b.trim().parse().ok()?;
            count += hi.saturating_sub(lo) + 1;
        } else {
            let _: usize = part.parse().ok()?;
            count += 1;
        }
    }
    Some(count)
}

fn extract_environment_without_port(content: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Environment=") {
            if !rest.starts_with("PORT=") {
                parts.push(rest.trim().to_string());
            }
        }
    }
    parts.join(" ")
}
