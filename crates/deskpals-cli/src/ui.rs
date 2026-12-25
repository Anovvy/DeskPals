//! Ratatui rendering for the DeskPals banner, Code Entry, Single Showcase, and Squad Showcase.

use crate::app::{App, Screen};
use crate::preview::{render_pet_cli_preview, STAGE_BG};
use deskpals_core::{PetId, PetMetadata};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};
use ratatui::Frame;

const BANNER_ART: [&str; 3] = [
    "█▀▄ █▀▀ █▀▀ █▄▀ █▀█ ▄▀█ █   █▀▀",
    "█ █ █▀▀ ▀▀█ █▀▄ █▀▀ █▀█ █   ▀▀█",
    "▀▀  ▀▀▀ ▀▀▀ ▀ ▀ ▀   ▀ ▀ ▀▀▀ ▀▀▀",
];

/// Renders the current `App` screen into the ratatui `Frame`.
pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([Constraint::Length(5), Constraint::Min(10)])
        .split(frame.area());

    render_banner(frame, chunks[0]);

    match app.screen {
        Screen::CodeEntry => render_code_entry(frame, chunks[1], app),
        Screen::SingleShowcase => render_single_showcase(frame, chunks[1], app),
        Screen::SquadShowcase => render_squad_showcase(frame, chunks[1], app),
        Screen::DuoShowcase => render_duo_showcase(frame, chunks[1], app),
    }
}

fn rounded_block(title: impl Into<String>, border_color: Color) -> Block<'static> {
    Block::default()
        .title(title.into())
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
}

fn render_banner(frame: &mut Frame, area: Rect) {
    let colors = [Color::Cyan, Color::LightCyan, Color::Yellow];
    let lines: Vec<Line<'static>> = BANNER_ART
        .iter()
        .zip(colors)
        .map(|(row, color)| {
            Line::from(Span::styled(
                *row,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ))
        })
        .collect();

    let banner = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .block(rounded_block(
            format!(" DeskPals v{} ", deskpals_core::version()),
            Color::Cyan,
        ));
    frame.render_widget(banner, area);
}

fn render_code_entry(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Length(3),
            Constraint::Min(3),
        ])
        .split(area);

    let intro = vec![
        Line::from("Enter your personal DeskPals code to unlock your desktop companion."),
        Line::from(Span::styled(
            "Codes are verified using exact case-sensitive matching.",
            Style::default().fg(Color::Gray),
        )),
    ];
    let welcome = Paragraph::new(intro)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .block(rounded_block(" Welcome ", Color::Blue));
    frame.render_widget(welcome, chunks[0]);

    let input = Paragraph::new(format!("> {}▌", app.code_input))
        .style(Style::default().fg(Color::White))
        .block(rounded_block(" Personal Code ", Color::Yellow));
    frame.render_widget(input, chunks[1]);

    let footer = status_paragraph(app, "", Alignment::Center);
    frame.render_widget(footer, chunks[2]);
}

fn render_single_showcase(frame: &mut Frame, area: Rect, app: &App) {
    let Some(pet) = app.active_pet_metadata() else {
        return;
    };

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(10), Constraint::Length(5)])
        .split(area);

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(vertical[0]);

    // Fit tight-cropped CLI preview cleanly inside the left stage panel with dark slate contrast.
    let max_cols = columns[0].width.saturating_sub(2).max(8) as u32;
    let max_rows = columns[0].height.saturating_sub(2).max(4) as u32;
    let sprite_text = render_pet_cli_preview(&pet, max_cols, max_rows);

    let preview = Paragraph::new(sprite_text)
        .alignment(Alignment::Center)
        .style(Style::default().bg(STAGE_BG))
        .block(rounded_block(
            format!(" {} — IDLE ", pet.display_name),
            Color::Cyan,
        ));
    frame.render_widget(preview, columns[0]);

    let habitat = if pet.aquatic {
        format!("Aquatic hover (+{} px above taskbar)", pet.hover_height_px)
    } else {
        "Taskbar ground companion".to_string()
    };

    let info_lines = vec![
        Line::from(vec![
            Span::styled("Name: ", Style::default().fg(Color::Gray)),
            Span::styled(
                pet.display_name.clone(),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(format!("Species: {}", pet.species)),
        Line::from(format!("ID: {}", pet.pet_id)),
        Line::from(format!("Habitat: {habitat}")),
        Line::from(format!("Walk Speed: {:.0} px/s", pet.walk_speed_px_per_sec)),
        Line::from(format!("Favorite Food: {}", pet.favorite_food_name)),
        Line::from(format!(
            "Animation Sheet: {} rows / {} frames",
            pet.expected_rows, pet.expected_frames
        )),
    ];

    let details = Paragraph::new(info_lines)
        .wrap(Wrap { trim: true })
        .block(rounded_block(" Companion Profile ", Color::Green));
    frame.render_widget(details, columns[1]);

    render_prompt_bar(frame, vertical[1], app, "");
}

fn render_squad_showcase(frame: &mut Frame, area: Rect, app: &App) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(12), Constraint::Length(5)])
        .split(area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Ratio(1, 2), Constraint::Ratio(1, 2)])
        .split(vertical[0]);

    for (row_idx, row_area) in rows.iter().enumerate() {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Ratio(1, 3),
                Constraint::Ratio(1, 3),
                Constraint::Ratio(1, 3),
            ])
            .split(*row_area);

        for (col_idx, cell_area) in cols.iter().enumerate() {
            let pet_id = PetId::SQUAD[row_idx * 3 + col_idx];
            if let Some(pet) = app.registry.get(pet_id) {
                let is_active = app.active_pet == Some(pet_id);
                render_squad_card(frame, *cell_area, pet, is_active);
            }
        }
    }

    render_prompt_bar(frame, vertical[1], app, "");
}

fn render_duo_showcase(frame: &mut Frame, area: Rect, app: &App) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(12), Constraint::Length(5)])
        .split(area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Ratio(1, 2), Constraint::Ratio(1, 2)])
        .split(vertical[0]);

    for (col_idx, cell_area) in cols.iter().enumerate() {
        let pet_id = PetId::DUO[col_idx];
        if let Some(pet) = app.registry.get_or_hidden_default(pet_id) {
            let is_active = app.active_pet == Some(pet_id);
            render_duo_card(frame, *cell_area, &pet, is_active);
        }
    }

    render_prompt_bar(frame, vertical[1], app, "");
}

fn render_duo_card(frame: &mut Frame, area: Rect, pet: &PetMetadata, is_active: bool) {
    let border_color = if is_active {
        Color::Yellow
    } else if pet.pet_id == PetId::Tepig {
        Color::LightRed
    } else {
        Color::LightCyan
    };
    let title = if is_active {
        format!(" ★ {} ", pet.display_name)
    } else {
        format!(" {} ", pet.display_name)
    };

    let max_cols = area.width.saturating_sub(2).max(8) as u32;
    let max_rows = area.height.saturating_sub(4).max(4) as u32;
    let preview = render_pet_cli_preview(pet, max_cols, max_rows);

    let mut lines = preview.lines;
    lines.push(Line::from(Span::styled(
        pet.species.clone(),
        Style::default().fg(Color::Gray),
    )));
    lines.push(Line::from(Span::styled(
        format!("Food: {}", pet.favorite_food_name),
        Style::default().fg(Color::DarkGray),
    )));

    let card = Paragraph::new(Text::from(lines))
        .alignment(Alignment::Center)
        .style(Style::default().bg(STAGE_BG))
        .block(rounded_block(title, border_color));
    frame.render_widget(card, area);
}

fn render_squad_card(frame: &mut Frame, area: Rect, pet: &PetMetadata, is_active: bool) {
    let border_color = if is_active {
        Color::Yellow
    } else {
        Color::Cyan
    };
    let title = if is_active {
        format!(" ★ {} ", pet.display_name)
    } else {
        format!(" {} ", pet.display_name)
    };

    let max_cols = area.width.saturating_sub(2).max(8) as u32;
    let max_rows = area.height.saturating_sub(4).max(4) as u32;
    let preview = render_pet_cli_preview(pet, max_cols, max_rows);

    let mut lines = preview.lines;
    let tag = if pet.aquatic { " [Aquatic]" } else { "" };
    lines.push(Line::from(Span::styled(
        format!("{}{tag}", pet.species),
        Style::default().fg(Color::Gray),
    )));
    lines.push(Line::from(Span::styled(
        format!("Food: {}", pet.favorite_food_name),
        Style::default().fg(Color::DarkGray),
    )));

    let card = Paragraph::new(Text::from(lines))
        .alignment(Alignment::Center)
        .block(rounded_block(title, border_color));
    frame.render_widget(card, area);
}

fn render_prompt_bar(frame: &mut Frame, area: Rect, app: &App, default_hint: &str) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(2)])
        .split(area);

    let prompt = Paragraph::new(format!("> {}▌", app.command_input))
        .style(Style::default().fg(Color::White))
        .block(rounded_block(" Command Prompt ", Color::Yellow));
    frame.render_widget(prompt, chunks[0]);

    let status = status_paragraph(app, default_hint, Alignment::Left);
    frame.render_widget(status, chunks[1]);
}

fn status_paragraph<'a>(app: &'a App, default_hint: &'a str, align: Alignment) -> Paragraph<'a> {
    let (text, color) = if let Some(err) = &app.error_message {
        (err.as_str(), Color::LightRed)
    } else if let Some(status) = &app.status_message {
        (status.as_str(), Color::LightGreen)
    } else {
        (default_hint, Color::Gray)
    };

    Paragraph::new(text)
        .alignment(align)
        .style(Style::default().fg(color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::StartMode;
    use deskpals_core::{PetRegistry, UserProfile};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn renders_all_four_screens_without_panicking() {
        let registry =
            PetRegistry::from_json_str(include_str!("../../../config/pets_registry.json"))
                .expect("repo registry must parse");

        for (profile, start_mode) in [
            (None, StartMode::Normal),
            (Some(UserProfile::new(PetId::BlackDog)), StartMode::Normal),
            (Some(UserProfile::new(PetId::Kitten)), StartMode::Squad),
            (Some(UserProfile::new(PetId::Tepig)), StartMode::Duo),
        ] {
            let app = App::new(registry.clone(), profile, None, start_mode);
            let backend = TestBackend::new(100, 32);
            let mut terminal = Terminal::new(backend).expect("test terminal");
            terminal.draw(|frame| render(frame, &app)).expect("render");
        }
    }

    #[test]
    fn tui_screens_omit_command_hints() {
        let registry =
            PetRegistry::from_json_str(include_str!("../../../config/pets_registry.json"))
                .expect("repo registry must parse");

        let forbidden = [
            "Commands:",
            "deskpals roam",
            "deskpals squad",
            "deskpals duo",
            "Demo mode",
            "Press Enter to unlock",
        ];

        for (profile, start_mode) in [
            (None, StartMode::Normal),
            (Some(UserProfile::new(PetId::BlackDog)), StartMode::Normal),
            (Some(UserProfile::new(PetId::Kitten)), StartMode::Squad),
            (Some(UserProfile::new(PetId::Tepig)), StartMode::Duo),
        ] {
            let app = App::new(registry.clone(), profile, None, start_mode);
            let backend = TestBackend::new(100, 32);
            let mut terminal = Terminal::new(backend).expect("test terminal");
            terminal.draw(|frame| render(frame, &app)).expect("render");
            let buf = terminal.backend().buffer();
            let mut rendered = String::new();
            for y in 0..buf.area.height {
                for x in 0..buf.area.width {
                    rendered.push_str(buf[(x, y)].symbol());
                }
                rendered.push('\n');
            }
            for needle in forbidden {
                assert!(
                    !rendered.contains(needle),
                    "TUI unexpectedly leaked hint '{needle}'"
                );
            }
        }
    }
}
