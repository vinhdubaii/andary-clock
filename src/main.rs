use std::{
    io,
    time::{Duration, Instant},
};

use chrono::Local;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Paragraph, Tabs},
    Frame, Terminal,
};

// ────────────────────────────────────────────────────────────────
// Big-digit renderer (5 rows × 5 cols each)
// ────────────────────────────────────────────────────────────────

const DIGITS: [&[&str; 5]; 10] = [
    &["▛▀▀▀▜", "▌   ▐", "▌   ▐", "▌   ▐", "▙▄▄▄▟"],
    &["  ▐  ", "  ▐  ", "  ▐  ", "  ▐  ", "  ▐  "],
    &["▛▀▀▀▜", "    ▐", "▛▀▀▀▜", "▌    ", "▙▄▄▄▟"],
    &["▛▀▀▀▜", "    ▐", "  ▀▀▜", "    ▐", "▙▄▄▄▟"],
    &["▌   ▐", "▌   ▐", "▙▄▄▄▟", "    ▐", "    ▐"],
    &["▛▀▀▀▜", "▌    ", "▙▄▄▄▜", "    ▐", "▙▄▄▄▟"],
    &["▛▀▀▀▜", "▌    ", "▙▄▄▄▜", "▌   ▐", "▙▄▄▄▟"],
    &["▛▀▀▀▜", "    ▐", "    ▐", "    ▐", "    ▐"],
    &["▛▀▀▀▜", "▌   ▐", "▛▀▀▀▜", "▌   ▐", "▙▄▄▄▟"],
    &["▛▀▀▀▜", "▌   ▐", "▙▄▄▄▟", "    ▐", "▙▄▄▄▟"],
];

const COLON: [&str; 5] = ["   ", " ▓ ", "   ", " ▓ ", "   "];

/// Renders a time string like "12:34:56" into 5 rows of block characters.
fn render_big(time_str: &str) -> Vec<String> {
    let mut rows = vec![String::new(); 5];
    for ch in time_str.chars() {
        let cols: Vec<&str> = match ch {
            '0'..='9' => DIGITS[(ch as u8 - b'0') as usize].to_vec(),
            ':' => COLON.to_vec(),
            _ => continue,
        };
        for (i, col) in cols.iter().enumerate() {
            rows[i].push_str(col);
            rows[i].push(' ');
        }
    }
    rows
}

// ────────────────────────────────────────────────────────────────
// App state
// ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Clock,
    Stopwatch,
    Pomodoro,
}

#[derive(Clone, Copy, PartialEq)]
enum PomoPhase {
    Work,
    Break,
}

struct App {
    tab: Tab,

    // ── Stopwatch ────────────────────────────────────────────────
    sw_running: bool,
    sw_elapsed: Duration,
    sw_anchor:  Option<Instant>,
    sw_laps:    Vec<Duration>,

    // ── Pomodoro ─────────────────────────────────────────────────
    pomo_running:   bool,
    pomo_phase:     PomoPhase,
    pomo_remaining: Duration,
    pomo_anchor:    Option<Instant>,
    pomo_sessions:  u32,
    work_dur:       Duration,
    break_dur:      Duration,
}

impl App {
    fn new() -> Self {
        Self {
            tab: Tab::Clock,

            sw_running: false,
            sw_elapsed: Duration::ZERO,
            sw_anchor:  None,
            sw_laps:    Vec::new(),

            pomo_running:   false,
            pomo_phase:     PomoPhase::Work,
            pomo_remaining: Duration::from_secs(25 * 60),
            pomo_anchor:    None,
            pomo_sessions:  0,
            work_dur:       Duration::from_secs(25 * 60),
            break_dur:      Duration::from_secs(5 * 60),
        }
    }

    // Called every tick (~50 ms)
    fn tick(&mut self) {
        let now = Instant::now();

        if self.sw_running {
            if let Some(anchor) = self.sw_anchor {
                self.sw_elapsed += now - anchor;
                self.sw_anchor = Some(now);
            }
        }

        if self.pomo_running {
            if let Some(anchor) = self.pomo_anchor {
                let delta = now - anchor;
                self.pomo_anchor = Some(now);

                if delta >= self.pomo_remaining {
                    // phase switch
                    match self.pomo_phase {
                        PomoPhase::Work => {
                            self.pomo_sessions += 1;
                            self.pomo_phase     = PomoPhase::Break;
                            self.pomo_remaining = self.break_dur;
                        }
                        PomoPhase::Break => {
                            self.pomo_phase     = PomoPhase::Work;
                            self.pomo_remaining = self.work_dur;
                        }
                    }
                } else {
                    self.pomo_remaining -= delta;
                }
            }
        }
    }

    // ── Stopwatch controls ───────────────────────────────────────

    fn sw_toggle(&mut self) {
        self.sw_running = !self.sw_running;
        self.sw_anchor  = if self.sw_running { Some(Instant::now()) } else { None };
    }

    fn sw_reset(&mut self) {
        self.sw_running = false;
        self.sw_elapsed = Duration::ZERO;
        self.sw_anchor  = None;
        self.sw_laps.clear();
    }

    fn sw_lap(&mut self) {
        if self.sw_running {
            self.sw_laps.push(self.sw_elapsed);
        }
    }

    // ── Pomodoro controls ────────────────────────────────────────

    fn pomo_toggle(&mut self) {
        self.pomo_running = !self.pomo_running;
        self.pomo_anchor  = if self.pomo_running { Some(Instant::now()) } else { None };
    }

    fn pomo_reset(&mut self) {
        self.pomo_running   = false;
        self.pomo_phase     = PomoPhase::Work;
        self.pomo_remaining = self.work_dur;
        self.pomo_anchor    = None;
        self.pomo_sessions  = 0;
    }
}

// ────────────────────────────────────────────────────────────────
// Helpers
// ────────────────────────────────────────────────────────────────

fn fmt_stopwatch(d: Duration) -> String {
    let total = d.as_secs();
    let h  = total / 3600;
    let m  = (total % 3600) / 60;
    let s  = total % 60;
    let cs = d.subsec_millis() / 10; // centiseconds
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}:{:02}", m, s, cs)
    }
}

fn fmt_mmss(d: Duration) -> String {
    let total = d.as_secs();
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect::new(x, y, width.min(area.width), height.min(area.height))
}

// ────────────────────────────────────────────────────────────────
// UI
// ────────────────────────────────────────────────────────────────

fn ui(f: &mut Frame, app: &App) {
    let area = f.area();

    let layout = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(3),
    ])
    .split(area);

    // ── Tab bar ──────────────────────────────────────────────────
    let tab_names = vec!["  🕐 Đồng Hồ  ", "  ⏱  Đếm Giờ  ", "  🍅 Pomodoro  "];
    let selected  = match app.tab { Tab::Clock => 0, Tab::Stopwatch => 1, Tab::Pomodoro => 2 };

    let tabs = Tabs::new(tab_names)
        .select(selected)
        .block(Block::bordered().title(" ⏰ Đồng Hồ Andary "))
        .highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
        .style(Style::default().fg(Color::DarkGray));
    f.render_widget(tabs, layout[0]);

    // ── Content ──────────────────────────────────────────────────
    match app.tab {
        Tab::Clock     => draw_clock(f, layout[1]),
        Tab::Stopwatch => draw_stopwatch(f, layout[1], app),
        Tab::Pomodoro  => draw_pomodoro(f, layout[1], app),
    }

    // ── Help bar ─────────────────────────────────────────────────
    let help = match app.tab {
        Tab::Clock     => " Tab: Đổi tab   Q / Ctrl+C: Thoát",
        Tab::Stopwatch => " Tab: Đổi tab   Space: Bắt đầu/Dừng   L: Ghi lap   R: Đặt lại   Q: Thoát",
        Tab::Pomodoro  => " Tab: Đổi tab   Space: Bắt đầu/Dừng   R: Đặt lại   Q: Thoát",
    };
    f.render_widget(
        Paragraph::new(help)
            .style(Style::default().fg(Color::DarkGray))
            .block(Block::bordered()),
        layout[2],
    );
}

// ── Clock tab ────────────────────────────────────────────────────

fn draw_clock(f: &mut Frame, area: Rect) {
    let now  = Local::now();
    let time = now.format("%H:%M:%S").to_string();
    let date = now.format("%A, %d/%m/%Y").to_string();

    let block = Block::bordered()
        .title(" Thời Gian Hiện Tại ")
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let rows = render_big(&time);

    // render centred
    let big_w = rows[0].chars().count() as u16;
    let big_h = 5_u16;
    let rect  = centered_rect(big_w, big_h + 3, inner);

    let mut lines: Vec<Line> = rows
        .iter()
        .map(|r| Line::from(Span::styled(r.clone(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))))
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(date, Style::default().fg(Color::Yellow))));

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);
}

// ── Stopwatch tab ────────────────────────────────────────────────

fn draw_stopwatch(f: &mut Frame, area: Rect, app: &App) {
    let color = if app.sw_running { Color::Green } else { Color::Yellow };

    let block = Block::bordered()
        .title(" Đếm Giờ ")
        .border_style(Style::default().fg(color));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let lap_count = app.sw_laps.len().min(8) as u16;
    let laps_h    = if lap_count > 0 { lap_count + 2 } else { 0 };

    let vchunks = Layout::vertical([Constraint::Min(0), Constraint::Length(laps_h)])
        .split(inner);

    // Big timer
    let time_str = fmt_stopwatch(app.sw_elapsed);
    let rows     = render_big(&time_str);
    let big_w    = rows[0].chars().count() as u16;
    let rect     = centered_rect(big_w, 8, vchunks[0]);

    let status = if app.sw_running { "● ĐANG CHẠY" } else { "■  DỪNG    " };
    let mut lines: Vec<Line> = rows
        .iter()
        .map(|r| Line::from(Span::styled(r.clone(), Style::default().fg(color).add_modifier(Modifier::BOLD))))
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(status, Style::default().fg(color))));

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);

    // Lap list
    if !app.sw_laps.is_empty() {
        let lap_lines: Vec<Line> = app
            .sw_laps
            .iter()
            .enumerate()
            .rev()
            .take(8)
            .map(|(i, d)| {
                Line::from(vec![
                    Span::styled(format!("  Lap {:>2}  ", i + 1), Style::default().fg(Color::DarkGray)),
                    Span::styled(fmt_stopwatch(*d), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                ])
            })
            .collect();

        f.render_widget(
            Paragraph::new(lap_lines)
                .block(Block::default().borders(Borders::TOP).title(" Laps ")),
            vchunks[1],
        );
    }
}

// ── Pomodoro tab ─────────────────────────────────────────────────

fn draw_pomodoro(f: &mut Frame, area: Rect, app: &App) {
    let (label, color, total) = match app.pomo_phase {
        PomoPhase::Work  => ("🍅  LÀM VIỆC", Color::Red,   app.work_dur),
        PomoPhase::Break => ("☕  NGHỈ NGƠI", Color::Green, app.break_dur),
    };

    let block = Block::bordered()
        .title(format!(" Pomodoro — {} ", label))
        .border_style(Style::default().fg(color));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let vchunks = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(3),
        Constraint::Length(2),
    ])
    .split(inner);

    // Big timer
    let time_str = fmt_mmss(app.pomo_remaining);
    let rows     = render_big(&time_str);
    let big_w    = rows[0].chars().count() as u16;
    let rect     = centered_rect(big_w, 9, vchunks[0]);

    let status = if app.pomo_running { "● ĐANG CHẠY" } else { "■  DỪNG    " };
    let sessions_str = format!("Phiên hoàn thành: {}", app.pomo_sessions);

    let mut lines: Vec<Line> = rows
        .iter()
        .map(|r| Line::from(Span::styled(r.clone(), Style::default().fg(color).add_modifier(Modifier::BOLD))))
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(status, Style::default().fg(color))));
    lines.push(Line::from(Span::styled(sessions_str, Style::default().fg(Color::Yellow))));

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);

    // Progress bar
    let elapsed  = total.as_secs_f64() - app.pomo_remaining.as_secs_f64();
    let progress = (elapsed / total.as_secs_f64()).clamp(0.0, 1.0);

    f.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(color).bg(Color::DarkGray))
            .ratio(progress)
            .label(format!("{:.0}%", progress * 100.0))
            .block(Block::default().borders(Borders::NONE)),
        vchunks[1],
    );

    // Session tomatoes
    let tomatoes: String = (0..app.pomo_sessions).map(|_| "🍅").collect();
    f.render_widget(
        Paragraph::new(tomatoes).alignment(Alignment::Center),
        vchunks[2],
    );
}

// ────────────────────────────────────────────────────────────────
// Entry point
// ────────────────────────────────────────────────────────────────

fn main() -> io::Result<()> {
    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend  = CrosstermBackend::new(stdout);
    let mut term = Terminal::new(backend)?;

    let mut app      = App::new();
    let     tick     = Duration::from_millis(50);

    loop {
        term.draw(|f| ui(f, &app))?;

        if event::poll(tick)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    // Quit
                    KeyCode::Char('q') | KeyCode::Char('Q') => break,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,

                    // Switch tab
                    KeyCode::Tab | KeyCode::Right => {
                        app.tab = match app.tab {
                            Tab::Clock     => Tab::Stopwatch,
                            Tab::Stopwatch => Tab::Pomodoro,
                            Tab::Pomodoro  => Tab::Clock,
                        };
                    }
                    KeyCode::Left | KeyCode::BackTab => {
                        app.tab = match app.tab {
                            Tab::Clock     => Tab::Pomodoro,
                            Tab::Stopwatch => Tab::Clock,
                            Tab::Pomodoro  => Tab::Stopwatch,
                        };
                    }

                    // Controls
                    KeyCode::Char(' ') => match app.tab {
                        Tab::Stopwatch => app.sw_toggle(),
                        Tab::Pomodoro  => app.pomo_toggle(),
                        _              => {}
                    },
                    KeyCode::Char('r') | KeyCode::Char('R') => match app.tab {
                        Tab::Stopwatch => app.sw_reset(),
                        Tab::Pomodoro  => app.pomo_reset(),
                        _              => {}
                    },
                    KeyCode::Char('l') | KeyCode::Char('L') => {
                        if app.tab == Tab::Stopwatch { app.sw_lap(); }
                    }

                    _ => {}
                }
            }
        }

        app.tick();
    }

    // Restore terminal
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    term.show_cursor()?;
    Ok(())
}
