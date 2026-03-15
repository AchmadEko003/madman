use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{
        Block, BorderType, Borders, Cell, Clear, List, ListItem, Paragraph, Row, Table, Wrap,
    },
    Frame,
};

use crate::app::{num_cpus, App, FormField, Screen, PROTECT_HOME_OPTIONS, RESTART_OPTIONS};
use crate::systemd::{display_name, ServiceMode, UnitInfo};

pub fn draw(f: &mut Frame, app: &App) {
    match &app.screen {
        Screen::ModeSelect => draw_mode_select(f, app),
        Screen::List => draw_list(f, app),
        Screen::Detail => draw_detail(f, app),
        Screen::Create => draw_form(f, app, false),
        Screen::Update => draw_form(f, app, true),
        Screen::Delete => draw_delete_confirm(f, app),
        Screen::Message => draw_message(f, app),
        Screen::FilePicker => draw_file_picker(f, app),
    }
}

fn draw_mode_select(f: &mut Frame, app: &App) {
    let area = f.area();
    let popup = centered_rect(50, 40, area);
    f.render_widget(Clear, popup);

    let outer = Block::default()
        .title(" madman — Select Mode ")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = outer.inner(popup);
    f.render_widget(outer, popup);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4), // system option
            Constraint::Length(4), // user option
            Constraint::Min(1),    // spacer
            Constraint::Length(3), // help
        ])
        .split(inner);

    let modes = [
        (
            ServiceMode::System,
            "System mode",
            "/etc/systemd/system  (requires sudo)",
            Color::Red,
        ),
        (
            ServiceMode::User,
            "User mode",
            "~/.config/systemd/user  (no sudo needed)",
            Color::Green,
        ),
    ];

    for (i, (mode, label, desc, color)) in modes.iter().enumerate() {
        let is_current = app.mode == *mode;
        let border_style = if is_current {
            Style::default().fg(*color)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let marker = if is_current { "▶ " } else { "  " };
        let text = vec![
            Line::from(vec![
                Span::styled(
                    marker,
                    Style::default().fg(*color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    *label,
                    Style::default().fg(*color).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::raw("  "),
                Span::styled(*desc, Style::default().fg(Color::DarkGray)),
            ]),
        ];
        let para = Paragraph::new(text).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(border_style),
        );
        f.render_widget(para, chunks[i]);
    }

    let help = Paragraph::new("1: System  2: User  q: quit")
        .style(Style::default().fg(Color::DarkGray))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        )
        .alignment(Alignment::Center);
    f.render_widget(help, chunks[3]);
}

fn active_service_style(unit: &UnitInfo) -> Style {
    match unit.active_state.as_str() {
        "active" => Style::default().fg(Color::Green),
        "failed" => Style::default().fg(Color::Red),
        "inactive" => Style::default().fg(Color::DarkGray),
        _ => Style::default().fg(Color::Yellow),
    }
}

fn state_symbol(unit: &UnitInfo) -> &str {
    match unit.active_state.as_str() {
        "active" => "●",
        "failed" => "✗",
        "inactive" => "○",
        "activating" | "deactivating" => "↻",
        _ => "?",
    }
}

fn draw_list(f: &mut Frame, app: &App) {
    let area = f.area();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // header
            Constraint::Length(3), // filter bar
            Constraint::Min(1),    // table
            Constraint::Length(3), // help bar
        ])
        .split(area);

    // Header — shows current mode with colour coding
    let (mode_label, mode_color) = match app.mode {
        ServiceMode::System => ("SYSTEM", Color::Red),
        ServiceMode::User => ("USER", Color::Green),
    };
    let title = Paragraph::new(Text::from(vec![Line::from(vec![
        Span::styled(
            "madman",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" — systemd service manager  ["),
        Span::styled(
            mode_label,
            Style::default().fg(mode_color).add_modifier(Modifier::BOLD),
        ),
        Span::raw("]  (m: switch mode)"),
    ])]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded),
    )
    .alignment(Alignment::Center);
    f.render_widget(title, chunks[0]);

    // Filter bar
    let filter_style = if app.filter_mode {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let filter_text = if app.filter.is_empty() {
        if app.filter_mode {
            "Search: _".to_string()
        } else {
            "Press / to search".to_string()
        }
    } else {
        format!("Search: {}", app.filter)
    };
    let filter_bar = Paragraph::new(filter_text).style(filter_style).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded),
    );
    f.render_widget(filter_bar, chunks[1]);

    // Services table
    let services = app.filtered_services();
    let total = services.len();

    let header_cells = ["", "Name", "Description", "Active", "Sub", "Enabled"]
        .iter()
        .map(|h| {
            Cell::from(*h).style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
        });
    let header = Row::new(header_cells).height(1).bottom_margin(0);

    let rows: Vec<Row> = services
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let is_selected = i == app.selected_index;
            let style = if is_selected {
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD)
            } else {
                active_service_style(s)
            };

            let symbol = state_symbol(s);
            let name = display_name(&s.name);
            let desc = if s.description.len() > 40 {
                format!("{}...", &s.description[..37])
            } else {
                s.description.clone()
            };
            let enabled = match s.unit_file_state.as_str() {
                "enabled" => "enabled",
                "disabled" => "disabled",
                "static" => "static",
                "masked" => "masked",
                _ => &s.unit_file_state,
            };

            Row::new(vec![
                Cell::from(symbol),
                Cell::from(name.to_string()),
                Cell::from(desc),
                Cell::from(s.active_state.clone()),
                Cell::from(s.sub_state.clone()),
                Cell::from(enabled.to_string()),
            ])
            .style(style)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Length(30),
            Constraint::Min(20),
            Constraint::Length(12),
            Constraint::Length(12),
            Constraint::Length(10),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(format!(" Services ({}) ", total)),
    )
    .row_highlight_style(Style::default().add_modifier(Modifier::BOLD));
    f.render_widget(table, chunks[2]);

    // Help bar
    let help = if app.filter_mode {
        "Enter: confirm  Esc: cancel filter"
    } else {
        "↑/↓: navigate  Enter: detail  c: create  u: update  d: delete  /: filter  m: mode  q: quit"
    };
    let help_bar = Paragraph::new(help)
        .style(Style::default().fg(Color::DarkGray))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        )
        .alignment(Alignment::Center);
    f.render_widget(help_bar, chunks[3]);
}

fn draw_detail(f: &mut Frame, app: &App) {
    let area = f.area();
    let detail = match &app.detail {
        Some(d) => d,
        None => return,
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(area);

    // Header
    let title = Paragraph::new(format!(" Detail: {} ", display_name(&detail.name)))
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        )
        .alignment(Alignment::Center);
    f.render_widget(title, chunks[0]);

    // Detail content
    let active_color = match detail.active_state.as_str() {
        "active" => Color::Green,
        "failed" => Color::Red,
        "inactive" => Color::DarkGray,
        _ => Color::Yellow,
    };

    let memory_str = if detail.memory_current == u64::MAX || detail.memory_current == 0 {
        "N/A".to_string()
    } else {
        format_bytes(detail.memory_current)
    };

    let items = vec![
        ListItem::new(Line::from(vec![
            Span::styled(
                "Name:            ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("{} ({})", display_name(&detail.name), detail.name)),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Description:     ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(detail.description.clone()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Load State:      ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(detail.load_state.clone()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Active State:    ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                detail.active_state.clone(),
                Style::default()
                    .fg(active_color)
                    .add_modifier(Modifier::BOLD),
            ),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Sub State:       ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(detail.sub_state.clone()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Enabled:         ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(detail.unit_file_state.clone()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "ExecStart:       ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(detail.exec_start.clone()),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Main PID:        ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(if detail.pid == 0 {
                "N/A".to_string()
            } else {
                detail.pid.to_string()
            }),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Memory:          ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(memory_str),
        ])),
        ListItem::new(Line::from(vec![
            Span::styled(
                "Unit File Path:  ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(detail.unit_file_path.clone()),
        ])),
    ];

    let detail_list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Properties "),
    );
    f.render_widget(detail_list, chunks[1]);

    // Help bar
    let help =
        "s: start  S: stop  r: restart  e: enable  E: disable  u: update  d: delete  Esc/q: back";
    let help_bar = Paragraph::new(help)
        .style(Style::default().fg(Color::DarkGray))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        )
        .alignment(Alignment::Center);
    f.render_widget(help_bar, chunks[2]);
}

fn draw_form(f: &mut Frame, app: &App, is_update: bool) {
    let area = f.area();

    // Split: form on top, keymap bar pinned at the very bottom
    const KEYMAP_H: u16 = 3;
    let v_split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(KEYMAP_H)])
        .split(area);

    let form_area = v_split[0];
    let keymap_area = v_split[1];

    let title = if is_update {
        " Update Service "
    } else {
        " Create New Service "
    };

    // Outer border (wraps only the form area)
    let outer_block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .style(Style::default().fg(Color::Cyan));
    let inner = outer_block.inner(form_area);
    f.render_widget(outer_block, form_area);

    // Split inner horizontally: 60% fields | 40% hint panel
    let h_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(inner);

    let left = h_chunks[0];
    let right = h_chunks[1];

    // ── LEFT: scrollable form fields ──────────────────────────────────────────
    let fields = FormField::all();
    let total_fields = fields.len();

    const FIELD_H: u16 = 3;

    // Fields fill the entire left column (no internal help bar)
    let fields_area = left;

    // How many fields fit in the visible area
    let visible = (fields_area.height / FIELD_H) as usize;

    // Compute scroll offset so the active field is always visible
    let active = app.form.active_field;
    let scroll = if active < visible {
        0
    } else {
        active + 1 - visible
    };

    // Scroll indicator suffix in title area
    let can_scroll_up = scroll > 0;
    let can_scroll_down = scroll + visible < total_fields;

    // Lay out only the visible fields as a flat vertical stack
    let visible_count = visible.min(total_fields.saturating_sub(scroll));
    let field_constraints: Vec<Constraint> = (0..visible_count)
        .map(|_| Constraint::Length(FIELD_H))
        .collect();

    let field_chunks = if field_constraints.is_empty() {
        vec![]
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints(field_constraints)
            .split(fields_area)
            .to_vec()
    };

    let mut restart_chunk: Option<Rect> = None;
    let mut protect_home_chunk: Option<Rect> = None;

    for (slot, chunk) in field_chunks.iter().enumerate() {
        let i = slot + scroll; // global field index
        let field = match fields.get(i) {
            Some(f) => f,
            None => break,
        };
        let is_active = i == active;
        let label = field.label();

        let border_style = if is_active {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        if *field == FormField::Restart {
            restart_chunk = Some(*chunk);
            let opt = &RESTART_OPTIONS[app.form.restart_selected];
            let indicator = if is_active && app.form.restart_open {
                "▲"
            } else {
                "▼"
            };
            let display = format!("{}  {}  {}", indicator, opt.value, opt.description);
            let style = if is_active {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            f.render_widget(
                Paragraph::new(display).style(style).block(
                    Block::default()
                        .title(format!(" {} ", label))
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(border_style),
                ),
                *chunk,
            );
        } else if *field == FormField::ProtectHome {
            protect_home_chunk = Some(*chunk);
            let opt = &PROTECT_HOME_OPTIONS[app.form.protect_home_selected];
            let indicator = if is_active && app.form.protect_home_open {
                "▲"
            } else {
                "▼"
            };
            let display = format!("{}  {}  {}", indicator, opt.value, opt.description);
            let style = if is_active {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            f.render_widget(
                Paragraph::new(display).style(style).block(
                    Block::default()
                        .title(format!(" {} ", label))
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(border_style),
                ),
                *chunk,
            );
        } else {
            let value = app.form.get_field(field);
            let style = if is_active {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let display_value = if is_update && *field == FormField::Name {
                format!("{} (read-only)", value)
            } else if is_active {
                format!("{}_", value)
            } else {
                value.to_string()
            };
            f.render_widget(
                Paragraph::new(display_value).style(style).block(
                    Block::default()
                        .title(format!(" {} ", label))
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .border_style(border_style),
                ),
                *chunk,
            );
        }
    }

    // ── RIGHT: contextual hint panel ──────────────────────────────────────────
    draw_form_hint(f, app, right);

    // ── Keymap bar — outside the form border, at the very bottom ─────────────
    let scroll_hint = match (can_scroll_up, can_scroll_down) {
        (true, true) => "  ↑↓ more  │",
        (true, false) => "  ↑ more  │",
        (false, true) => "  ↓ more  │",
        (false, false) => "",
    };
    let field_pos = format!("field {}/{}", active + 1, total_fields);
    let keymap = format!(
        "↑/↓: navigate  │  Tab: browse path  │  Enter: submit / open select  │  Esc: cancel  │  {}  {}",
        field_pos, scroll_hint
    );
    f.render_widget(
        Paragraph::new(keymap)
            .style(Style::default().fg(Color::DarkGray))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded),
            )
            .alignment(Alignment::Center),
        keymap_area,
    );

    // ── Dropdown overlays (rendered last, on top of everything) ──────────────
    if app.form.restart_open {
        if let Some(anchor) = restart_chunk {
            draw_restart_dropdown(f, app, anchor);
        }
    }
    if app.form.protect_home_open {
        if let Some(anchor) = protect_home_chunk {
            draw_protect_home_dropdown(f, app, anchor);
        }
    }
}

fn draw_form_hint(f: &mut Frame, app: &App, area: Rect) {
    let fields = FormField::all();
    let active_field = fields
        .get(app.form.active_field)
        .cloned()
        .unwrap_or(FormField::Name);

    let on_restart = active_field == FormField::Restart;
    let on_protect_home = active_field == FormField::ProtectHome;
    let warning = active_field.warning();

    // For CPUQuota we build a dynamic hint with the live core count
    let cpu_hint_owned: String;
    let hint_text: &str = if active_field == FormField::CpuQuota {
        let cores = num_cpus();
        let max_pct = cores * 100;
        cpu_hint_owned = format!(
            "Limits CPU time as a percentage.\n\n\
             100% = one full core.\n\
             Values above 100% span multiple cores.\n\n\
             \u{1f5a5}  This server has {} logical CPU core{}.\n\
             Max usable quota: {}% (all cores).\n\n\
             Leave empty for no limit.\n\n\
             Examples:\n\
              50%   — half a core\n\
              100%  — one full core\n\
              {}%  — all {} cores",
            cores,
            if cores == 1 { "" } else { "s" },
            max_pct,
            max_pct,
            cores,
        );
        &cpu_hint_owned
    } else {
        active_field.hint()
    };

    // For Restart: hint box (top) + warning (middle) + options list (bottom)
    // Restart / ProtectHome: hint + warning + options list
    // Others: hint + optional warning
    if on_restart || on_protect_home {
        let (options_title, items): (&str, Vec<ListItem>) = if on_restart {
            let items = RESTART_OPTIONS
                .iter()
                .enumerate()
                .map(|(i, opt)| {
                    let is_sel = i == app.form.restart_selected;
                    options_list_item(opt.value, opt.description, is_sel)
                })
                .collect();
            (" Restart Options ", items)
        } else {
            let items = PROTECT_HOME_OPTIONS
                .iter()
                .enumerate()
                .map(|(i, opt)| {
                    let is_sel = i == app.form.protect_home_selected;
                    options_list_item(opt.value, opt.description, is_sel)
                })
                .collect();
            (" ProtectHome Options ", items)
        };

        let warn_height = if warning.is_some() { 3u16 } else { 0 };
        let v_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(6),
                Constraint::Length(warn_height),
                Constraint::Min(1),
            ])
            .split(area);

        render_hint_box(f, hint_text, v_chunks[0]);
        if let Some(w) = warning {
            render_warning_box(f, w, v_chunks[1]);
        }

        let list = List::new(items).block(
            Block::default()
                .title(options_title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Cyan)),
        );
        f.render_widget(list, v_chunks[2]);
        return;
    }

    if on_restart {
        let warn_height = if warning.is_some() { 3u16 } else { 0 };
        let v_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(6),           // hint
                Constraint::Length(warn_height), // warning (may be 0)
                Constraint::Min(1),              // restart options list
            ])
            .split(area);

        // Hint
        render_hint_box(f, hint_text, v_chunks[0]);
        if let Some(w) = warning {
            render_warning_box(f, w, v_chunks[1]);
        }

        // Restart options list
        let items: Vec<ListItem> = RESTART_OPTIONS
            .iter()
            .enumerate()
            .map(|(i, opt)| {
                let is_sel = i == app.form.restart_selected;
                let value_style = if is_sel {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Cyan)
                };
                let desc_style = if is_sel {
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                let marker = if is_sel { "▶ " } else { "  " };
                ListItem::new(vec![
                    Line::from(vec![
                        Span::styled(marker, value_style),
                        Span::styled(opt.value, value_style),
                    ]),
                    Line::from(vec![
                        Span::raw("   "),
                        Span::styled(opt.description, desc_style),
                    ]),
                ])
            })
            .collect();

        let list = List::new(items).block(
            Block::default()
                .title(" Restart Options ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Cyan)),
        );
        f.render_widget(list, v_chunks[2]);
    } else {
        let warn_height = if warning.is_some() { 4u16 } else { 0 };
        let v_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),              // hint
                Constraint::Length(warn_height), // warning (may be 0)
            ])
            .split(area);

        render_hint_box(f, hint_text, v_chunks[0]);

        if let Some(w) = warning {
            render_warning_box(f, w, v_chunks[1]);
        }
    }
}

fn render_hint_box(f: &mut Frame, text: &str, area: Rect) {
    let hint = Paragraph::new(text)
        .style(Style::default().fg(Color::White))
        .block(
            Block::default()
                .title(" About this field ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Cyan)),
        )
        .wrap(Wrap { trim: false });
    f.render_widget(hint, area);
}

fn render_warning_box(f: &mut Frame, text: &str, area: Rect) {
    let warning = Paragraph::new(text)
        .style(Style::default().fg(Color::Yellow))
        .block(
            Block::default()
                .title(" Warning ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Yellow)),
        )
        .wrap(Wrap { trim: false });
    f.render_widget(warning, area);
}

fn draw_restart_dropdown(f: &mut Frame, app: &App, anchor: Rect) {
    let n = RESTART_OPTIONS.len() as u16;
    // Height: n options + 2 border lines
    let height = n + 2;

    // Position the dropdown just below the anchor field, same left edge.
    // Clamp so it doesn't overflow the terminal.
    let term = f.area();
    let top = anchor.y + anchor.height;
    let top = top.min(term.height.saturating_sub(height));
    let left = anchor.x;
    let width = anchor.width.min(term.width.saturating_sub(left));

    let dropdown_area = Rect {
        x: left,
        y: top,
        width,
        height: height.min(term.height.saturating_sub(top)),
    };

    f.render_widget(Clear, dropdown_area);

    let items: Vec<ListItem> = RESTART_OPTIONS
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let is_sel = i == app.form.restart_selected;
            let line = Line::from(vec![
                Span::styled(
                    format!(" {:12}", opt.value),
                    if is_sel {
                        Style::default()
                            .fg(Color::Black)
                            .bg(Color::Yellow)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::White)
                    },
                ),
                Span::styled(
                    format!("  {}", opt.description),
                    if is_sel {
                        Style::default().fg(Color::Black).bg(Color::Yellow)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    },
                ),
            ]);
            ListItem::new(line)
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::Yellow))
            .title(" Select Restart Policy "),
    );
    f.render_widget(list, dropdown_area);
}

fn options_list_item<'a>(value: &'a str, description: &'a str, is_sel: bool) -> ListItem<'a> {
    let value_style = if is_sel {
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Cyan)
    };
    let desc_style = if is_sel {
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let marker = if is_sel { "▶ " } else { "  " };
    ListItem::new(vec![
        Line::from(vec![
            Span::styled(marker, value_style),
            Span::styled(value, value_style),
        ]),
        Line::from(vec![
            Span::raw("   "),
            Span::styled(description, desc_style),
        ]),
    ])
}

fn draw_protect_home_dropdown(f: &mut Frame, app: &App, anchor: Rect) {
    let n = PROTECT_HOME_OPTIONS.len() as u16;
    let height = n * 2 + 2; // 2 lines per option + border
    let term = f.area();
    let top = anchor.y + anchor.height;
    let top = top.min(term.height.saturating_sub(height));
    let left = anchor.x;
    let width = anchor.width.min(term.width.saturating_sub(left));

    let dropdown_area = Rect {
        x: left,
        y: top,
        width,
        height: height.min(term.height.saturating_sub(top)),
    };

    f.render_widget(Clear, dropdown_area);

    let items: Vec<ListItem> = PROTECT_HOME_OPTIONS
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let is_sel = i == app.form.protect_home_selected;
            let line = Line::from(vec![
                Span::styled(
                    format!(" {:12}", opt.value),
                    if is_sel {
                        Style::default()
                            .fg(Color::Black)
                            .bg(Color::Yellow)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::White)
                    },
                ),
                Span::styled(
                    format!("  {}", opt.description),
                    if is_sel {
                        Style::default().fg(Color::Black).bg(Color::Yellow)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    },
                ),
            ]);
            ListItem::new(line)
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::Yellow))
            .title(" Select ProtectHome "),
    );
    f.render_widget(list, dropdown_area);
}

fn draw_delete_confirm(f: &mut Frame, app: &App) {
    let area = f.area();
    let popup_area = centered_rect(50, 30, area);
    f.render_widget(Clear, popup_area);

    let service_name = app
        .selected_service()
        .map(|s| s.name.clone())
        .unwrap_or_default();

    let text = format!(
        "\n Are you sure you want to delete:\n\n   {}\n\n This will stop, disable, and remove the unit file.\n\n  [y] Yes   [n] No / Esc",
        service_name
    );

    let confirm = Paragraph::new(text)
        .style(Style::default().fg(Color::Red))
        .block(
            Block::default()
                .title(" Confirm Delete ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Red)),
        )
        .wrap(Wrap { trim: false });
    f.render_widget(confirm, popup_area);
}

fn draw_message(f: &mut Frame, app: &App) {
    let area = f.area();
    let popup_area = centered_rect(55, 25, area);
    f.render_widget(Clear, popup_area);

    let color = if app.message_is_error {
        Color::Red
    } else {
        Color::Green
    };

    let title = if app.message_is_error {
        " Error "
    } else {
        " Success "
    };
    let text = format!("\n\n  {}\n\n  Press any key to continue.", app.message);

    let msg = Paragraph::new(text)
        .style(Style::default().fg(color))
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(color)),
        )
        .wrap(Wrap { trim: false });
    f.render_widget(msg, popup_area);
}

fn draw_file_picker(f: &mut Frame, app: &App) {
    let fp = match &app.file_picker {
        Some(fp) => fp,
        None => return,
    };

    let area = f.area();
    let popup_area = centered_rect(70, 80, area);
    f.render_widget(Clear, popup_area);

    let mode_label = if fp.pick_file { "file" } else { "directory" };
    let title = format!(" Browse {} — {} ", mode_label, fp.current_dir.display());

    let outer_block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = outer_block.inner(popup_area);
    f.render_widget(outer_block, popup_area);

    // Split: path breadcrumb (1 line) + list (rest) + help (3)
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(inner);

    // Breadcrumb
    let crumb = Paragraph::new(fp.current_dir.to_string_lossy().to_string())
        .style(Style::default().fg(Color::Yellow));
    f.render_widget(crumb, chunks[0]);

    // Entries list
    let visible_height = chunks[1].height as usize;
    let visible_entries: Vec<ListItem> = fp
        .entries
        .iter()
        .skip(fp.scroll)
        .take(visible_height)
        .enumerate()
        .map(|(i, entry)| {
            let abs_idx = i + fp.scroll;
            let is_selected = abs_idx == fp.selected;

            let (icon, color) = if entry.is_dir {
                ("  ", Color::Cyan)
            } else {
                ("  ", Color::White)
            };

            let style = if is_selected {
                Style::default()
                    .bg(Color::DarkGray)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(color)
            };

            ListItem::new(Line::from(vec![
                Span::raw(icon),
                Span::styled(entry.name.clone(), style),
            ]))
        })
        .collect();

    let list = List::new(visible_entries).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    f.render_widget(list, chunks[1]);

    // Help bar
    let help = if fp.pick_file {
        "↑/↓: navigate  Enter: open dir / select file  Backspace: go up  Esc: cancel"
    } else {
        "↑/↓: navigate  Enter: open dir  Space/Enter on dir: select  Backspace: go up  Esc: cancel"
    };
    let help_bar = Paragraph::new(help)
        .style(Style::default().fg(Color::DarkGray))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        )
        .alignment(Alignment::Center);
    f.render_widget(help_bar, chunks[2]);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}
