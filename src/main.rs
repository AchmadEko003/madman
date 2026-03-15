mod app;
mod error;
mod systemd;
mod ui;

use app::{App, FormField, Screen, RESTART_OPTIONS, PROTECT_HOME_OPTIONS};
use systemd::ServiceMode;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::io;
use std::time::Duration;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = match App::new().await {
        Ok(a) => a,
        Err(e) => {
            disable_raw_mode()?;
            execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
            eprintln!("Failed to connect to D-Bus: {}", e);
            eprintln!("Make sure you are running on a Linux system with systemd.");
            std::process::exit(1);
        }
    };

    // Services are loaded after mode is selected (ModeSelect screen)

    let result = run_app(&mut terminal, &mut app).await;

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = result {
        eprintln!("Error: {}", err);
    }

    Ok(())
}

async fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
) -> anyhow::Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, app))?;

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    return Ok(());
                }

                match app.screen.clone() {
                    Screen::ModeSelect => handle_mode_select_input(app, key.code).await,
                    Screen::List => handle_list_input(app, key.code, key.modifiers).await,
                    Screen::Detail => handle_detail_input(app, key.code).await,
                    Screen::Create => handle_form_input(app, key.code, false).await,
                    Screen::Update => handle_form_input(app, key.code, true).await,
                    Screen::Delete => handle_delete_input(app, key.code).await,
                    Screen::FilePicker => handle_file_picker_input(app, key.code).await,
                    Screen::Message => {
                        app.screen = Screen::List;
                        app.load_services().await;
                    }
                }
            }
        }
    }
}

async fn handle_mode_select_input(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Char('1') => app.set_mode(ServiceMode::System).await,
        KeyCode::Char('2') => app.set_mode(ServiceMode::User).await,
        KeyCode::Char('q') | KeyCode::Esc => std::process::exit(0),
        _ => {}
    }
}

async fn handle_list_input(app: &mut App, key: KeyCode, _mods: KeyModifiers) {
    if app.filter_mode {
        match key {
            KeyCode::Esc => {
                app.filter_mode = false;
                app.filter.clear();
                app.clamp_selected();
            }
            KeyCode::Enter => {
                app.filter_mode = false;
                app.clamp_selected();
            }
            KeyCode::Backspace => {
                app.filter.pop();
                app.clamp_selected();
            }
            KeyCode::Char(c) => {
                app.filter.push(c);
                app.selected_index = 0;
            }
            _ => {}
        }
        return;
    }

    match key {
        KeyCode::Char('q') | KeyCode::Esc => {
            std::process::exit(0);
        }
        KeyCode::Down => {
            let len = app.filtered_services().len();
            if len > 0 && app.selected_index < len - 1 {
                app.selected_index += 1;
            }
        }
        KeyCode::Up => {
            if app.selected_index > 0 {
                app.selected_index -= 1;
            }
        }
        KeyCode::Enter => {
            if let Some(svc) = app.selected_service() {
                let name = svc.name.clone();
                app.load_detail(&name).await;
            }
        }
        KeyCode::Char('c') => {
            app.form = crate::app::ServiceForm::new();
            app.screen = Screen::Create;
        }
        KeyCode::Char('u') => {
            if let Some(svc) = app.selected_service() {
                let name = svc.name.clone();
                app.load_service_into_form_for_update(&name).await;
            }
        }
        KeyCode::Char('d') => {
            if app.selected_service().is_some() {
                app.screen = Screen::Delete;
            }
        }
        KeyCode::Char('/') => {
            app.filter_mode = true;
        }
        KeyCode::Char('a') => {
            app.show_all = !app.show_all;
            app.clamp_selected();
        }
        KeyCode::Char('r') => {
            app.load_services().await;
        }
        KeyCode::Char('m') => {
            app.screen = Screen::ModeSelect;
        }
        _ => {}
    }
}

async fn handle_detail_input(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.screen = Screen::List;
            app.detail = None;
        }
        KeyCode::Char('s') => {
            if let Some(detail) = app.detail.clone() {
                let name = detail.name.clone();
                app.start_service(&name).await;
            }
        }
        KeyCode::Char('S') => {
            if let Some(detail) = app.detail.clone() {
                let name = detail.name.clone();
                app.stop_service(&name).await;
            }
        }
        KeyCode::Char('r') => {
            if let Some(detail) = app.detail.clone() {
                let name = detail.name.clone();
                app.restart_service(&name).await;
            }
        }
        KeyCode::Char('e') => {
            if let Some(detail) = app.detail.clone() {
                let name = detail.name.clone();
                app.enable_service(&name).await;
            }
        }
        KeyCode::Char('E') => {
            if let Some(detail) = app.detail.clone() {
                let name = detail.name.clone();
                app.disable_service(&name).await;
            }
        }
        KeyCode::Char('u') => {
            if let Some(detail) = app.detail.clone() {
                let name = detail.name.clone();
                app.detail = None;
                app.load_service_into_form_for_update(&name).await;
            }
        }
        KeyCode::Char('d') => {
            if app.detail.is_some() {
                app.screen = Screen::Delete;
            }
        }
        _ => {}
    }
}

async fn handle_form_input(app: &mut App, key: KeyCode, is_update: bool) {
    let total_fields = FormField::all().len();
    let fields = FormField::all();
    let current_field = fields.get(app.form.active_field).cloned();
    let on_restart = current_field == Some(FormField::Restart);
    let on_protect_home = current_field == Some(FormField::ProtectHome);
    let on_select = on_restart || on_protect_home;

    // ── When the Restart dropdown is open ────────────────────────────────────
    if app.form.restart_open && on_restart {
        match key {
            KeyCode::Esc => { app.form.restart_open = false; }
            KeyCode::Enter | KeyCode::Char(' ') => {
                app.form.sync_restart();
                app.form.restart_open = false;
            }
            KeyCode::Up => {
                if app.form.restart_selected > 0 {
                    app.form.restart_selected -= 1;
                    app.form.sync_restart();
                }
            }
            KeyCode::Down => {
                if app.form.restart_selected + 1 < RESTART_OPTIONS.len() {
                    app.form.restart_selected += 1;
                    app.form.sync_restart();
                }
            }
            _ => {}
        }
        return;
    }

    // ── When the ProtectHome dropdown is open ─────────────────────────────────
    if app.form.protect_home_open && on_protect_home {
        match key {
            KeyCode::Esc => { app.form.protect_home_open = false; }
            KeyCode::Enter | KeyCode::Char(' ') => {
                app.form.sync_protect_home();
                app.form.protect_home_open = false;
            }
            KeyCode::Up => {
                if app.form.protect_home_selected > 0 {
                    app.form.protect_home_selected -= 1;
                    app.form.sync_protect_home();
                }
            }
            KeyCode::Down => {
                if app.form.protect_home_selected + 1 < PROTECT_HOME_OPTIONS.len() {
                    app.form.protect_home_selected += 1;
                    app.form.sync_protect_home();
                }
            }
            _ => {}
        }
        return;
    }

    // ── Tab on path/picker fields opens the file picker ───────────────────────
    if key == KeyCode::Tab {
        if let Some(ref field) = current_field {
            if field.supports_picker() {
                // ExecStart picks a file, WorkingDirectory picks a dir,
                // EnvironmentFile picks a file
                let pick_file = matches!(field, FormField::ExecStart | FormField::EnvironmentFile);
                let idx = app.form.active_field;
                app.open_file_picker(idx, pick_file);
                return;
            }
        }
        app.form.active_field = (app.form.active_field + 1) % total_fields;
        return;
    }

    match key {
        KeyCode::Esc => {
            app.form.restart_open = false;
            app.form.protect_home_open = false;
            app.screen = Screen::List;
            app.form = crate::app::ServiceForm::new();
        }
        KeyCode::Down => {
            app.form.active_field = (app.form.active_field + 1) % total_fields;
        }
        KeyCode::Up => {
            if app.form.active_field == 0 {
                app.form.active_field = total_fields - 1;
            } else {
                app.form.active_field -= 1;
            }
        }
        KeyCode::BackTab => {
            if app.form.active_field == 0 {
                app.form.active_field = total_fields - 1;
            } else {
                app.form.active_field -= 1;
            }
        }
        KeyCode::Enter => {
            // Open the relevant dropdown
            if on_restart && !app.form.restart_open {
                app.form.restart_open = true;
                return;
            }
            if on_protect_home && !app.form.protect_home_open {
                app.form.protect_home_open = true;
                return;
            }

            if app.form.name.trim().is_empty() && !is_update {
                app.show_message("Service name cannot be empty.", true);
                return;
            }
            if app.form.exec_start.trim().is_empty() {
                app.show_message("ExecStart cannot be empty.", true);
                return;
            }

            if is_update {
                let name = app.form.name.clone();
                let service_name = if name.ends_with(".service") { name } else { format!("{}.service", name) };
                app.update_service_from_form(service_name).await;
            } else {
                app.create_service_from_form().await;
            }
        }
        KeyCode::Backspace => {
            if is_update && app.form.active_field == 0 { return; }
            // Select fields are not text fields
            if on_select { return; }
            let idx = app.form.active_field;
            app.form.get_field_mut(idx).pop();
        }
        KeyCode::Char(c) => {
            if is_update && app.form.active_field == 0 { return; }
            // Select fields are not text fields
            if on_select { return; }
            // Numeric-only fields
            if let Some(field) = &current_field {
                if field.is_numeric() && !c.is_ascii_digit() { return; }
            }
            let idx = app.form.active_field;
            app.form.get_field_mut(idx).push(c);
        }
        _ => {}
    }
}

async fn handle_file_picker_input(app: &mut App, key: KeyCode) {
    // We need the visible height for scroll tracking; approximate it
    const VISIBLE_HEIGHT: usize = 20;

    match key {
        KeyCode::Esc => {
            app.close_file_picker(None);
        }
        KeyCode::Up => {
            if let Some(fp) = app.file_picker.as_mut() {
                fp.move_up();
            }
        }
        KeyCode::Down => {
            if let Some(fp) = app.file_picker.as_mut() {
                fp.move_down(VISIBLE_HEIGHT);
            }
        }
        KeyCode::Backspace => {
            if let Some(fp) = app.file_picker.as_mut() {
                fp.go_up();
            }
        }
        KeyCode::Enter => {
            // For ExecStart (pick_file=true): enter dir or select file
            // For WorkingDirectory (pick_file=false): enter dir; Space selects current dir
            let result = app.file_picker.as_mut().and_then(|fp| fp.enter_selected());
            if let Some(path) = result {
                // A file was selected
                app.close_file_picker(Some(path));
            }
            // If None was returned, we entered a directory — stay in picker
        }
        KeyCode::Char(' ') => {
            // Select the highlighted directory as the value (for WorkingDirectory)
            let picked = app.file_picker.as_ref().map(|fp| fp.confirm_dir());
            if let Some(path) = picked {
                app.close_file_picker(Some(path));
            }
        }
        _ => {}
    }
}

async fn handle_delete_input(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Char('y') | KeyCode::Char('Y') => {
            let name = if let Some(detail) = &app.detail {
                Some(detail.name.clone())
            } else {
                app.selected_service().map(|s| s.name.clone())
            };

            if let Some(name) = name {
                app.detail = None;
                app.delete_service(&name).await;
            } else {
                app.screen = Screen::List;
            }
        }
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
            if app.detail.is_some() {
                app.screen = Screen::Detail;
            } else {
                app.screen = Screen::List;
            }
        }
        _ => {}
    }
}
