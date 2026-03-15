use zbus::{Connection, proxy};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Mode
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceMode {
    System, // /etc/systemd/system  — requires root
    User,   // ~/.config/systemd/user — no root needed
}

impl ServiceMode {
    pub fn unit_dir(&self) -> PathBuf {
        match self {
            ServiceMode::System => PathBuf::from("/etc/systemd/system"),
            ServiceMode::User => {
                let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
                PathBuf::from(home).join(".config/systemd/user")
            }
        }
    }

    pub fn label(&self) -> &str {
        match self {
            ServiceMode::System => "System",
            ServiceMode::User => "User",
        }
    }
}

// ---------------------------------------------------------------------------
// D-Bus structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitInfo {
    pub name: String,
    pub description: String,
    pub load_state: String,
    pub active_state: String,
    pub sub_state: String,
    pub unit_file_state: String,
}

#[derive(Debug, Clone)]
pub struct ServiceDetail {
    pub name: String,
    pub description: String,
    pub load_state: String,
    pub active_state: String,
    pub sub_state: String,
    pub unit_file_state: String,
    pub exec_start: String,
    pub pid: u32,
    pub memory_current: u64,
    pub unit_file_path: String,
    #[allow(dead_code)]
    pub log_output: Vec<String>,
}

// ---------------------------------------------------------------------------
// D-Bus proxies
// ---------------------------------------------------------------------------

#[proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait SystemdManager {
    fn list_units(&self) -> zbus::Result<Vec<(String, String, String, String, String, String, zbus::zvariant::OwnedObjectPath, u32, String, zbus::zvariant::OwnedObjectPath)>>;
    fn start_unit(&self, name: &str, mode: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
    fn stop_unit(&self, name: &str, mode: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
    fn restart_unit(&self, name: &str, mode: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
    fn enable_unit_files(&self, files: &[&str], runtime: bool, force: bool) -> zbus::Result<(bool, Vec<(String, String, String)>)>;
    fn disable_unit_files(&self, files: &[&str], runtime: bool) -> zbus::Result<Vec<(String, String, String)>>;
    fn reload(&self) -> zbus::Result<()>;
    fn load_unit(&self, name: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
    fn get_unit(&self, name: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
    #[allow(dead_code)]
    fn reload_or_restart_unit(&self, name: &str, mode: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
}

#[proxy(
    interface = "org.freedesktop.systemd1.Unit",
    default_service = "org.freedesktop.systemd1"
)]
trait SystemdUnit {
    #[zbus(property)]
    fn description(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn load_state(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn active_state(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn sub_state(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn unit_file_state(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn fragment_path(&self) -> zbus::Result<String>;
}

#[proxy(
    interface = "org.freedesktop.systemd1.Service",
    default_service = "org.freedesktop.systemd1"
)]
trait SystemdService {
    #[zbus(property)]
    fn exec_start(&self) -> zbus::Result<Vec<(String, Vec<String>, bool)>>;
    #[zbus(property, name = "MainPID")]
    fn main_pid(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn memory_current(&self) -> zbus::Result<u64>;
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct SystemdClient {
    conn: Connection,
    pub mode: ServiceMode,
}

impl SystemdClient {
    pub async fn new(mode: ServiceMode) -> anyhow::Result<Self> {
        let conn = match mode {
            ServiceMode::System => Connection::system().await?,
            ServiceMode::User => Connection::session().await?,
        };
        Ok(Self { conn, mode })
    }

    fn unit_dir(&self) -> PathBuf {
        self.mode.unit_dir()
    }

    pub async fn list_services(&self) -> anyhow::Result<Vec<UnitInfo>> {
        // Step 1: discover all madman-*.service files on disk
        let unit_dir = self.unit_dir();
        let mut disk_names: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&unit_dir) {
            for entry in rd.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.starts_with("madman-") && fname.ends_with(".service") {
                    disk_names.push(fname);
                }
            }
        }
        disk_names.sort();

        if disk_names.is_empty() {
            return Ok(vec![]);
        }

        // Step 2: get live state for all loaded units
        let manager = SystemdManagerProxy::new(&self.conn).await?;
        let loaded: std::collections::HashMap<String, (String, String, String, String, String)> =
            manager.list_units().await?
                .into_iter()
                .filter(|(name, ..)| name.starts_with("madman-") && name.ends_with(".service"))
                .map(|(name, desc, load, active, sub, ufs, ..)| {
                    (name, (desc, load, active, sub, ufs))
                })
                .collect();

        // Step 3: merge — disk files are authoritative for existence; live state from D-Bus
        let services = disk_names
            .into_iter()
            .map(|name| {
                if let Some((description, load_state, active_state, sub_state, unit_file_state)) =
                    loaded.get(&name)
                {
                    UnitInfo {
                        name,
                        description: description.clone(),
                        load_state: load_state.clone(),
                        active_state: active_state.clone(),
                        sub_state: sub_state.clone(),
                        unit_file_state: unit_file_state.clone(),
                    }
                } else {
                    // File exists on disk but systemd hasn't loaded it yet
                    UnitInfo {
                        name,
                        description: String::new(),
                        load_state: "not-loaded".to_string(),
                        active_state: "inactive".to_string(),
                        sub_state: "dead".to_string(),
                        unit_file_state: "disabled".to_string(),
                    }
                }
            })
            .collect();

        Ok(services)
    }

    pub async fn get_service_detail(&self, name: &str) -> anyhow::Result<ServiceDetail> {
        let manager = SystemdManagerProxy::new(&self.conn).await?;

        let unit_path = match manager.get_unit(name).await {
            Ok(p) => p,
            Err(_) => manager.load_unit(name).await?,
        };

        let unit_proxy = SystemdUnitProxy::builder(&self.conn)
            .path(unit_path.as_str())?
            .build()
            .await?;

        let description = unit_proxy.description().await.unwrap_or_default();
        let load_state = unit_proxy.load_state().await.unwrap_or_default();
        let active_state = unit_proxy.active_state().await.unwrap_or_default();
        let sub_state = unit_proxy.sub_state().await.unwrap_or_default();
        let unit_file_state = unit_proxy.unit_file_state().await.unwrap_or_default();
        let fragment_path = unit_proxy.fragment_path().await.unwrap_or_default();

        let service_proxy = SystemdServiceProxy::builder(&self.conn)
            .path(unit_path.as_str())?
            .build()
            .await?;

        let exec_start = service_proxy
            .exec_start()
            .await
            .ok()
            .and_then(|v| v.first().map(|(cmd, ..)| cmd.clone()))
            .unwrap_or_default();

        let pid = service_proxy.main_pid().await.unwrap_or(0);
        let memory_current = service_proxy.memory_current().await.unwrap_or(0);

        Ok(ServiceDetail {
            name: name.to_string(),
            description,
            load_state,
            active_state,
            sub_state,
            unit_file_state,
            exec_start,
            pid,
            memory_current,
            unit_file_path: fragment_path,
            log_output: vec![],
        })
    }

    pub async fn start_service(&self, name: &str) -> anyhow::Result<()> {
        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.start_unit(name, "replace").await?;
        Ok(())
    }

    pub async fn stop_service(&self, name: &str) -> anyhow::Result<()> {
        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.stop_unit(name, "replace").await?;
        Ok(())
    }

    pub async fn restart_service(&self, name: &str) -> anyhow::Result<()> {
        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.restart_unit(name, "replace").await?;
        Ok(())
    }

    pub async fn enable_service(&self, name: &str) -> anyhow::Result<()> {
        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.enable_unit_files(&[name], false, false).await?;
        manager.reload().await?;
        Ok(())
    }

    pub async fn disable_service(&self, name: &str) -> anyhow::Result<()> {
        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.disable_unit_files(&[name], false).await?;
        manager.reload().await?;
        Ok(())
    }

    pub async fn create_service(&self, name: &str, unit_content: &str) -> anyhow::Result<()> {
        let service_name = madman_service_name(name);

        let dir = self.unit_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(&service_name), unit_content)?;

        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.reload().await?;
        Ok(())
    }

    pub async fn update_service(&self, name: &str, unit_content: &str) -> anyhow::Result<()> {
        let service_name = madman_service_name(name);

        let path = self.unit_dir().join(&service_name);
        if !path.exists() {
            return Err(anyhow::anyhow!("Service file not found: {}", path.display()));
        }
        std::fs::write(&path, unit_content)?;

        let manager = SystemdManagerProxy::new(&self.conn).await?;
        manager.reload().await?;
        Ok(())
    }

    pub async fn delete_service(&self, name: &str) -> anyhow::Result<()> {
        let service_name = madman_service_name(name);

        let manager = SystemdManagerProxy::new(&self.conn).await?;
        let _ = manager.stop_unit(&service_name, "replace").await;
        let _ = manager.disable_unit_files(&[service_name.as_str()], false).await;

        let path = self.unit_dir().join(&service_name);
        if path.exists() {
            std::fs::remove_file(&path)?;
        }

        manager.reload().await?;
        Ok(())
    }

    pub async fn read_unit_file(&self, path: &str) -> anyhow::Result<String> {
        if path.is_empty() {
            return Ok(String::new());
        }
        Ok(std::fs::read_to_string(path)?)
    }
}

/// Ensure a service name has the `madman-` prefix and `.service` suffix.
/// Input can be bare ("myapp"), prefixed ("madman-myapp"), or full ("madman-myapp.service").
pub fn madman_service_name(name: &str) -> String {
    // Strip .service suffix first, work on the stem
    let stem = name.trim_end_matches(".service");
    // Ensure madman- prefix
    let stem = if stem.starts_with("madman-") {
        stem.to_string()
    } else {
        format!("madman-{}", stem)
    };
    format!("{}.service", stem)
}

/// Strip the `madman-` prefix and `.service` suffix for display in the UI.
pub fn display_name(service_name: &str) -> &str {
    let s = service_name.trim_end_matches(".service");
    s.strip_prefix("madman-").unwrap_or(s)
}
