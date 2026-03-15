# madman
madman is a process manager built on top of systemd that will help manage your application.

![Rust](https://img.shields.io/badge/rust-2024_edition-orange)
![License](https://img.shields.io/badge/license-MIT-blue)

---

## Features

- **Mode selection** — choose System mode (`/etc/systemd/system`, requires sudo) or User mode (`~/.config/systemd/user`, no sudo) at startup; switch anytime with `m`
- **CRUD for systemd services** — create, read, update, and delete unit files through a guided form; `daemon-reload` is called automatically after every change
- **Journal integration** — every generated unit file includes `StandardOutput=journal`, `StandardError=journal`, and `OnFailure=journalctl@%n.service` so output and errors always go to the journal
- **Context-sensitive help** — the right panel explains the focused field in plain language; yellow warning boxes appear for dangerous settings (OOM kill, CPU starvation, secret exposure)

---

## Usage

### Mode selection screen

Shown on startup. Press:

| Key | Action |
|-----|--------|
| `1` | System mode — manages `/etc/systemd/system/` |
| `2` | User mode — manages `~/.config/systemd/user/` |
| `q` | Quit |

### Service list

| Key | Action |
|-----|--------|
| `↑` / `↓` | Navigate |
| `Enter` | View service detail |
| `c` | Create new service |
| `u` | Update selected service |
| `d` | Delete selected service |
| `/` | Filter by name or description |
| `m` | Switch mode |
| `r` | Refresh list |
| `q` | Quit |

### Detail view

| Key | Action |
|-----|--------|
| `s` | Start |
| `S` | Stop |
| `r` | Restart |
| `e` | Enable |
| `E` | Disable |
| `u` | Edit in form |
| `d` | Delete |
| `Esc` / `q` | Back to list |

### Create / Update form

| Key | Action |
|-----|--------|
| `↑` / `↓` | Move between fields |
| `Tab` | Open file/directory browser (on path fields) |
| `Enter` | Open dropdown (on select fields) / Submit form |
| `Esc` | Cancel |

#### Inside a dropdown (Restart, ProtectHome)

| Key | Action |
|-----|--------|
| `↑` / `↓` | Move between options |
| `Enter` / `Space` | Confirm selection |
| `Esc` | Cancel |

#### Inside the file browser

| Key | Action |
|-----|--------|
| `↑` / `↓` | Navigate entries |
| `Enter` | Open directory / select file |
| `Space` | Select current directory (WorkingDirectory mode) |
| `Backspace` | Go up one level |
| `Esc` | Cancel |

---

## Form fields

| Field | Directive | Notes |
|-------|-----------|-------|
| Service Name | *(filename)* | Saved as `madman-<name>.service` |
| Description | `Description=` | Shown in `systemctl status` |
| ExecStart | `ExecStart=` | Full path to binary + args. Tab to browse |
| User | `User=` | Auto-filled with current user |
| WorkingDirectory | `WorkingDirectory=` | Tab to browse |
| Environment | `Environment=` | `KEY=value` pairs, space-separated |
| EnvironmentFile | `EnvironmentFile=` | Path to env file. Tab to browse |
| Port | `Environment=PORT=` | Sets `$PORT` for the process |
| Restart | `Restart=` | Dropdown: no / always / on-failure / … |
| RestartSec | `RestartSec=` | Seconds to wait before restart (default 3) |
| StartLimitBurst | `StartLimitBurst=` | Max restarts per interval (default 5) |
| StartLimitIntervalSec | `StartLimitIntervalSec=` | Interval in seconds (default 60) |
| CPUQuota | `CPUQuota=` | e.g. `50%`. Empty = unlimited |
| MemoryMax | `MemoryMax=` | e.g. `512M`, `2G`. Empty = unlimited |
| ProtectHome | `ProtectHome=` | Dropdown: false / true / read-only / tmpfs |
| WantedBy | `WantedBy=` | Default: `multi-user.target` |

---

## Generated unit file example

```ini
[Unit]
Description=My App
After=network.target
OnFailure=journalctl@%n.service

[Service]
ExecStart=/usr/bin/node /opt/myapp/index.js
User=myuser
WorkingDirectory=/opt/myapp
Environment=PORT=3000
Environment=NODE_ENV=production
Restart=on-failure
RestartSec=3
StartLimitBurst=5
StartLimitIntervalSec=60
MemoryMax=512M
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
```

---

## License

MIT
