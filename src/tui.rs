use crate::config::{Config, DefaultAction, Rule};
use crate::xdg;
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::{Frame, Terminal};
use std::io;

/// Splits a space-separated argument string into a Vec<String>, and joins
/// it back. Good enough for launch flags and the "%u" placeholder; this
/// tool doesn't need shell-style quoting.
fn args_to_string(args: &[String]) -> String {
    args.join(" ")
}

fn string_to_args(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

/// What a form edits, so `submit` knows how to apply the fields back.
enum FormKind {
    Rule { index: Option<usize> }, // None = new rule, appended on submit
    Default,
    Import,
    Export,
    Scheme,
    Search,
}

/// Converts a char index into the corresponding byte index of `s`, so a
/// cursor position (counted in chars) can be used with `String` byte APIs.
fn byte_index(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(b, _)| b).unwrap_or(s.len())
}

/// A small modal text-field editor with a movable cursor per field, so a
/// char in the middle of a value can be edited without retyping the suffix.
struct Form {
    title: &'static str,
    labels: Vec<&'static str>,
    values: Vec<String>,
    active: usize,
    cursor: usize,
    kind: FormKind,
}

impl Form {
    fn rule(index: Option<usize>, rule: &Rule) -> Self {
        let values = vec![
            rule.name.clone(),
            rule.pattern.clone(),
            rule.command.clone(),
            args_to_string(&rule.args),
            if rule.enabled { "yes".into() } else { "no".into() },
            if rule.regex { "yes".into() } else { "no".into() },
        ];
        Self {
            title: "Rule",
            labels: vec!["Name", "Pattern", "Command", "Args (%u = URL)", "Enabled (space)", "Regex (space)"],
            cursor: values[0].chars().count(),
            values,
            active: 0,
            kind: FormKind::Rule { index },
        }
    }

    fn blank_rule() -> Self {
        Self::rule(
            None,
            &Rule {
                name: String::new(),
                pattern: String::new(),
                command: String::new(),
                args: vec!["%u".into()],
                enabled: true,
                regex: false,
            },
        )
    }

    fn default_action(default: &DefaultAction) -> Self {
        let values = vec![
            default.name.clone(),
            default.command.clone(),
            args_to_string(&default.args),
        ];
        Self {
            title: "Default action",
            labels: vec!["Name", "Command", "Args (%u = URL)"],
            cursor: values[0].chars().count(),
            values,
            active: 0,
            kind: FormKind::Default,
        }
    }

    fn prompt(title: &'static str, label: &'static str, kind: FormKind) -> Self {
        Self {
            title,
            labels: vec![label],
            values: vec![String::new()],
            active: 0,
            cursor: 0,
            kind,
        }
    }

    fn import_prompt() -> Self {
        Self {
            title: "Import",
            labels: vec!["File path", "Force replace config (space)"],
            values: vec![String::new(), "no".into()],
            active: 0,
            cursor: 0,
            kind: FormKind::Import,
        }
    }

    fn is_toggle_field(&self) -> bool {
        self.labels[self.active].ends_with("(space)")
    }

    /// Moves to a new active field, placing the cursor at the end of its value.
    fn set_active(&mut self, active: usize) {
        self.active = active;
        self.cursor = self.values[self.active].chars().count();
    }

    /// Handles one key. Returns `Some(true)` on submit, `Some(false)` on
    /// cancel, `None` if the form is still being edited.
    fn handle_key(&mut self, code: KeyCode) -> Option<bool> {
        match code {
            KeyCode::Esc => return Some(false),
            KeyCode::Enter => return Some(true),
            KeyCode::Tab | KeyCode::Down => {
                self.set_active((self.active + 1) % self.labels.len());
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.set_active((self.active + self.labels.len() - 1) % self.labels.len());
            }
            KeyCode::Left => {
                self.cursor = self.cursor.saturating_sub(1);
            }
            KeyCode::Right => {
                self.cursor = (self.cursor + 1).min(self.values[self.active].chars().count());
            }
            KeyCode::Home => {
                self.cursor = 0;
            }
            KeyCode::End => {
                self.cursor = self.values[self.active].chars().count();
            }
            // The editing keys below are all gated on the field not being a
            // toggle: a toggle's value is compared against the literal "yes"
            // on submit, so letting it be typed into or backspaced would
            // silently turn a rule off (or a forced import into an append).
            KeyCode::Backspace if !self.is_toggle_field() => {
                if self.cursor > 0 {
                    let idx = byte_index(&self.values[self.active], self.cursor - 1);
                    self.values[self.active].remove(idx);
                    self.cursor -= 1;
                }
            }
            KeyCode::Delete if !self.is_toggle_field() => {
                if self.cursor < self.values[self.active].chars().count() {
                    let idx = byte_index(&self.values[self.active], self.cursor);
                    self.values[self.active].remove(idx);
                }
            }
            KeyCode::Char(' ') if self.is_toggle_field() => {
                let v = &mut self.values[self.active];
                *v = if v == "yes" { "no".into() } else { "yes".into() };
                self.cursor = self.values[self.active].chars().count();
            }
            KeyCode::Char(_) if self.is_toggle_field() => {}
            KeyCode::Char(c) => {
                let idx = byte_index(&self.values[self.active], self.cursor);
                self.values[self.active].insert(idx, c);
                self.cursor += 1;
            }
            _ => {}
        }
        None
    }

    fn render(&self, f: &mut Frame, area: Rect) {
        let popup = centered_rect(70, self.labels.len(), area);
        f.render_widget(Clear, popup);

        let block = Block::default()
            .title(format!(" {} — Tab/↑↓ move, Enter save, Esc cancel ", self.title))
            .borders(Borders::ALL);
        let inner = block.inner(popup);
        f.render_widget(block, popup);

        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints(vec![Constraint::Length(1); self.labels.len()])
            .split(inner);

        for (i, (label, value)) in self.labels.iter().zip(self.values.iter()).enumerate() {
            let label_span = Span::styled(format!("{label:<16}"), Style::default().add_modifier(Modifier::BOLD));
            let line = if i == self.active {
                let field_style = Style::default().fg(Color::Black).bg(Color::Yellow);
                let cursor_style = Style::default().fg(Color::Yellow).bg(Color::Black);
                let idx = byte_index(value, self.cursor);
                let (before, at_and_after) = value.split_at(idx);
                let mut chars = at_and_after.chars();
                let cursor_span = match chars.next() {
                    Some(c) => Span::styled(c.to_string(), cursor_style),
                    None => Span::styled(" ", cursor_style),
                };
                let after = chars.as_str();
                Line::from(vec![
                    label_span,
                    Span::styled(before.to_string(), field_style),
                    cursor_span,
                    Span::styled(after.to_string(), field_style),
                ])
            } else {
                Line::from(vec![label_span, Span::raw(value.clone())])
            };
            f.render_widget(Paragraph::new(line), rows[i]);
        }
    }
}

/// A popup sized to the form it holds: one row per field plus the top and
/// bottom borders, so a one-field prompt isn't a half-screen empty box.
fn centered_rect(percent_x: u16, fields: usize, area: Rect) -> Rect {
    let height = (fields as u16 + 2).min(area.height);
    centered_fixed_rect(percent_x, height, area)
}

fn centered_fixed_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(height), Constraint::Min(0)])
        .split(area);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[0]);
    cols[1]
}

fn render_confirm(f: &mut Frame, area: Rect, name: &str) {
    let popup = centered_fixed_rect(60, 4.min(area.height), area);
    f.render_widget(Clear, popup);
    let block = Block::default().title(" Confirm delete ").borders(Borders::ALL);
    let inner = block.inner(popup);
    f.render_widget(block, popup);
    let text = Paragraph::new(format!("Delete '{name}'? y = yes, n/Esc = no")).wrap(Wrap { trim: false });
    f.render_widget(text, inner);
}

/// Number of rows greedy word-wrapping `text` takes up at the given `width`,
/// matching the wrapping ratatui's `Paragraph` does with `Wrap { trim: false }`.
fn wrapped_line_count(text: &str, width: u16) -> u16 {
    if width == 0 {
        return 1;
    }
    let width = width as usize;
    text.split('\n')
        .map(|line| wrapped_rows(line, width))
        .sum::<u16>()
        .max(1)
}

/// Rows a single newline-free `line` wraps into. A run of non-space
/// characters wider than `width` fits on no row at all, so it is broken
/// across as many rows as it needs — status text is built from error
/// strings that can hold a long unbroken path, and under-counting here
/// clips the message off the bottom of the screen.
fn wrapped_rows(line: &str, width: usize) -> u16 {
    let mut rows: u16 = 1;
    let mut col = 0usize;
    for word in line.split(' ') {
        let word_len = word.chars().count();
        if col > 0 {
            if col + 1 + word_len <= width {
                col += 1 + word_len;
                continue;
            }
            // Doesn't fit: start a new row, which the word then lands at
            // column 0 of (col is set by both branches below).
            rows += 1;
        }
        if word_len <= width {
            col = word_len;
        } else {
            let overflow_rows = (word_len - 1) / width;
            rows += overflow_rows as u16;
            col = word_len - overflow_rows * width;
        }
    }
    rows
}

struct App {
    config: Config,
    state: TableState,
    status: String,
    form: Option<Form>,
    should_quit: bool,
    grabbed: bool,
    /// Set while a grabbed rule has been moved but not yet dropped, so the
    /// reorder is written once on drop instead of once per swap.
    reordered: bool,
    confirm: Option<usize>,
    last_deleted: Option<(usize, Rule)>,
    /// Lowercased needle from the last `/` search, reused by n/N.
    last_search: String,
}

impl App {
    fn new(config: Config) -> Self {
        let mut state = TableState::default();
        if !config.rules.is_empty() {
            state.select(Some(0));
        }
        Self {
            config,
            state,
            status: format!("Loaded {}", Config::config_path().display()),
            form: None,
            should_quit: false,
            grabbed: false,
            reordered: false,
            confirm: None,
            last_deleted: None,
            last_search: String::new(),
        }
    }

    fn save(&mut self) {
        match self.config.save() {
            Ok(()) => self.status = format!("Saved to {}", Config::config_path().display()),
            Err(err) => self.status = format!("Error saving config: {err}"),
        }
    }

    fn selected(&self) -> Option<usize> {
        self.state.selected().filter(|i| *i < self.config.rules.len())
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.config.rules.len();
        if len == 0 {
            return;
        }
        let cur = self.selected().unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(len as isize) as usize;
        self.state.select(Some(next));
    }

    /// Swaps the grabbed rule with its neighbor in the given direction and
    /// keeps the selection on it, so it appears to move within the list.
    /// The config is written when the rule is dropped rather than on every
    /// swap, so moving a rule several rows is one write, not one per row.
    fn move_rule(&mut self, delta: isize) {
        let Some(i) = self.selected() else { return };
        let Some(target) = i.checked_add_signed(delta) else { return };
        if target >= self.config.rules.len() {
            return;
        }
        self.config.rules.swap(i, target);
        self.state.select(Some(target));
        self.reordered = true;
        self.status = "Moving — m/Enter/Esc to drop and save".into();
    }

    fn drop_grabbed(&mut self) {
        self.grabbed = false;
        if self.reordered {
            self.reordered = false;
            self.save();
        } else {
            self.status = "Dropped".into();
        }
    }

    /// Drops a grabbed rule if one is held, flushing any pending reorder.
    /// Every path that takes focus off the list calls this, so a grab can't
    /// outlive the keypress that interrupted it and turn a later ↑/↓ into a
    /// silent reorder.
    fn release_grab(&mut self) {
        if self.grabbed {
            self.drop_grabbed();
        }
    }

    fn open_form(&mut self, form: Form) {
        self.release_grab();
        self.form = Some(form);
    }

    /// True if any of a rule's editable fields contain the (already
    /// lowercased) needle.
    fn rule_matches(rule: &Rule, needle: &str) -> bool {
        let fields = [
            rule.name.as_str(),
            rule.pattern.as_str(),
            rule.command.as_str(),
        ];
        fields.iter().any(|f| f.to_lowercase().contains(needle))
            || args_to_string(&rule.args).to_lowercase().contains(needle)
    }

    /// Selects the next rule matching `last_search`, scanning in `delta`'s
    /// direction from `start` and wrapping around the end of the list.
    fn search_from(&mut self, start: isize, delta: isize) {
        if self.last_search.is_empty() {
            self.status = "No search yet — press / to search".into();
            return;
        }
        let len = self.config.rules.len();
        if len == 0 {
            self.status = "No rules to search".into();
            return;
        }
        for step in 1..=len as isize {
            let i = (start + delta * step).rem_euclid(len as isize) as usize;
            if Self::rule_matches(&self.config.rules[i], &self.last_search) {
                self.state.select(Some(i));
                self.status = format!(
                    "'{}' → rule {} of {}: {}",
                    self.last_search,
                    i + 1,
                    len,
                    self.config.rules[i].name
                );
                return;
            }
        }
        self.status = format!("No rule matches '{}'", self.last_search);
    }

    /// n / N: jump from the current selection to the next or previous match.
    fn search_next(&mut self, delta: isize) {
        let start = self.selected().unwrap_or(0) as isize;
        self.search_from(start, delta);
    }

    fn delete_rule(&mut self, i: usize) {
        if i >= self.config.rules.len() {
            return;
        }
        let rule = self.config.rules.remove(i);
        let name = rule.name.clone();
        self.last_deleted = Some((i, rule));
        if self.config.rules.is_empty() {
            self.state.select(None);
        } else {
            self.state.select(Some(i.min(self.config.rules.len() - 1)));
        }
        self.save();
        self.status = format!("Deleted '{name}' — press u to undo");
    }

    fn undo_delete(&mut self) {
        let Some((i, rule)) = self.last_deleted.take() else {
            self.status = "Nothing to undo".into();
            return;
        };
        let idx = i.min(self.config.rules.len());
        let name = rule.name.clone();
        self.config.rules.insert(idx, rule);
        self.state.select(Some(idx));
        self.save();
        self.status = format!("Restored '{name}'");
    }

    fn handle_key(&mut self, code: KeyCode) {
        if let Some(form) = self.form.as_mut() {
            match form.handle_key(code) {
                Some(true) => self.submit_form(),
                Some(false) => {
                    self.form = None;
                    self.status = "Cancelled".into();
                }
                None => {}
            }
            return;
        }

        if let Some(i) = self.confirm {
            match code {
                KeyCode::Char('y') | KeyCode::Enter => {
                    self.confirm = None;
                    self.delete_rule(i);
                }
                KeyCode::Char('n') | KeyCode::Esc => {
                    self.confirm = None;
                    self.status = "Delete cancelled".into();
                }
                _ => {}
            }
            return;
        }

        match code {
            KeyCode::Char('q') => {
                self.release_grab();
                self.should_quit = true;
            }
            KeyCode::Esc => {
                if self.grabbed {
                    self.drop_grabbed();
                } else {
                    self.should_quit = true;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.grabbed {
                    self.move_rule(-1);
                } else {
                    self.move_selection(-1);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.grabbed {
                    self.move_rule(1);
                } else {
                    self.move_selection(1);
                }
            }
            KeyCode::Char('m') => {
                if self.grabbed {
                    self.drop_grabbed();
                } else if self.selected().is_some() {
                    self.grabbed = true;
                    self.status = "Grabbed — ↑/↓ or j/k to move, m/Enter/Esc to drop".into();
                }
            }
            KeyCode::Char(' ') => {
                if let Some(i) = self.selected() {
                    self.config.rules[i].enabled = !self.config.rules[i].enabled;
                    self.save();
                }
            }
            KeyCode::Enter => {
                if self.grabbed {
                    self.drop_grabbed();
                } else if let Some(i) = self.selected() {
                    let form = Form::rule(Some(i), &self.config.rules[i]);
                    self.open_form(form);
                }
            }
            KeyCode::Char('a') => {
                self.open_form(Form::blank_rule());
            }
            KeyCode::Char('d') => {
                self.release_grab();
                if let Some(i) = self.selected() {
                    self.confirm = Some(i);
                    self.status = format!("Delete rule '{}'? y/n", self.config.rules[i].name);
                }
            }
            KeyCode::Char('u') => {
                self.release_grab();
                self.undo_delete();
            }
            KeyCode::Char('D') => {
                let form = Form::default_action(&self.config.default);
                self.open_form(form);
            }
            KeyCode::Char('i') => {
                self.open_form(Form::import_prompt());
            }
            KeyCode::Char('e') => {
                self.open_form(Form::prompt("Export", "File path", FormKind::Export));
            }
            KeyCode::Char('r') => {
                self.open_form(Form::prompt(
                    "Register scheme",
                    "Scheme (e.g. steam)",
                    FormKind::Scheme,
                ));
            }
            KeyCode::Char('/') => {
                self.open_form(Form::prompt(
                    "Search",
                    "Find (name/pattern/command/args)",
                    FormKind::Search,
                ));
            }
            KeyCode::Char('n') => self.search_next(1),
            KeyCode::Char('N') => self.search_next(-1),
            _ => {}
        }
    }

    fn submit_form(&mut self) {
        let Some(form) = self.form.take() else { return };
        match form.kind {
            FormKind::Rule { index } => {
                let rule = Rule {
                    name: form.values[0].clone(),
                    pattern: form.values[1].clone(),
                    command: form.values[2].clone(),
                    args: string_to_args(&form.values[3]),
                    enabled: form.values[4] == "yes",
                    regex: form.values[5] == "yes",
                };
                match index {
                    Some(i) => self.config.rules[i] = rule,
                    None => {
                        self.config.rules.push(rule);
                        self.state.select(Some(self.config.rules.len() - 1));
                    }
                }
                self.save();
            }
            FormKind::Default => {
                self.config.default = DefaultAction {
                    name: form.values[0].clone(),
                    command: form.values[1].clone(),
                    args: string_to_args(&form.values[2]),
                };
                self.save();
            }
            FormKind::Import => {
                let path = std::path::PathBuf::from(form.values[0].trim());
                let force = form.values[1] == "yes";
                match Config::import(&path, force) {
                    Ok(config) => {
                        self.config = config;
                        self.state.select(if self.config.rules.is_empty() { None } else { Some(0) });
                        let mode = if force { "replaced with" } else { "appended, now" };
                        self.status = format!("Imported from {}, config {mode} {} rule(s)", path.display(), self.config.rules.len());
                    }
                    Err(err) => self.status = format!("Import failed: {err}"),
                }
            }
            FormKind::Export => {
                let path = std::path::PathBuf::from(form.values[0].trim());
                match self.config.export(&path) {
                    Ok(()) => self.status = format!("Exported to {}", path.display()),
                    Err(err) => self.status = format!("Export failed: {err}"),
                }
            }
            FormKind::Search => {
                let query = form.values[0].trim().to_lowercase();
                if query.is_empty() {
                    // A bare Enter repeats the last search, same as n.
                    self.search_next(1);
                    return;
                }
                self.last_search = query;
                // Start one before the selection so a match on the currently
                // selected rule counts as the first hit.
                let start = self.selected().unwrap_or(0) as isize - 1;
                self.search_from(start, 1);
            }
            FormKind::Scheme => {
                let scheme = form.values[0].trim();
                if scheme.is_empty() {
                    self.status = "Enter a scheme name first, e.g. steam".into();
                } else {
                    self.status = match xdg::register_scheme(scheme) {
                        Ok(()) => format!("ppu now handles {scheme}:// links"),
                        Err(err) => format!("Failed to register scheme: {err}"),
                    };
                }
            }
        }
    }

    fn render(&mut self, f: &mut Frame) {
        let area = f.area();
        let help = "↑↓/jk move  m grab/drop  space toggle  Enter edit  a add  d delete  u undo  / search  n/N next/prev match  i import  e export  r register-scheme  q quit";
        let help_lines = wrapped_line_count(help, area.width);
        let status_lines = wrapped_line_count(&self.status, area.width);
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Length(3),
                Constraint::Min(3),
                Constraint::Length(help_lines + status_lines),
            ])
            .split(area);

        let header = Paragraph::new(vec![
            Line::from(Span::styled(
                "Ping Pong URLs",
                Style::default().add_modifier(Modifier::BOLD),
            )),
            Line::from("Route links and app-scheme URIs to the right browser or app."),
        ])
        .block(Block::default().borders(Borders::ALL));
        f.render_widget(header, chunks[0]);

        let d = &self.config.default;
        let default_line = Paragraph::new(format!(
            "Default: {}  ({} {})",
            d.name,
            d.command,
            args_to_string(&d.args)
        ))
        .block(Block::default().title(" Default action [D] to edit ").borders(Borders::ALL));
        f.render_widget(default_line, chunks[1]);

        let header_row = Row::new(vec!["On", "Name", "Pattern", "Command", "Args"])
            .style(Style::default().add_modifier(Modifier::BOLD));
        let rows: Vec<Row> = self
            .config
            .rules
            .iter()
            .map(|r| {
                Row::new(vec![
                    Cell::from(if r.enabled { "✓" } else { " " }),
                    Cell::from(r.name.clone()),
                    Cell::from(if r.regex {
                        format!("/{}/", r.pattern)
                    } else {
                        r.pattern.clone()
                    }),
                    Cell::from(r.command.clone()),
                    Cell::from(args_to_string(&r.args)),
                ])
            })
            .collect();
        let table = Table::new(
            rows,
            [
                Constraint::Length(3),
                Constraint::Percentage(20),
                Constraint::Percentage(30),
                Constraint::Percentage(20),
                Constraint::Percentage(30),
            ],
        )
        .header(header_row)
        .row_highlight_style(if self.grabbed {
            Style::default().bg(Color::Yellow).fg(Color::Black)
        } else {
            Style::default().bg(Color::Blue).fg(Color::White)
        })
        .block(
            Block::default()
                .title(" Rules — checked top to bottom, first enabled match wins ")
                .borders(Borders::ALL),
        );
        f.render_stateful_widget(table, chunks[2], &mut self.state);

        let status_line = Paragraph::new(format!("{help}\n{}", self.status))
            .wrap(Wrap { trim: false });
        f.render_widget(status_line, chunks[3]);

        if let Some(form) = &self.form {
            form.render(f, area);
        }

        if let Some(i) = self.confirm {
            if let Some(rule) = self.config.rules.get(i) {
                render_confirm(f, area, &rule.name);
            }
        }
    }
}

pub fn run() -> Result<()> {
    let config = Config::load()?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(config);
    let result = (|| -> Result<()> {
        while !app.should_quit {
            terminal.draw(|f| app.render(f))?;
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key.code);
                }
            }
        }
        Ok(())
    })();

    // Each restore step runs even if an earlier one failed, so a terminal
    // that's already half broken still gets back as much of its state as it
    // can — and the event loop's own error is reported ahead of any of them.
    let raw = disable_raw_mode();
    let screen = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let cursor = terminal.show_cursor();

    result?;
    raw?;
    screen?;
    cursor?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, pattern: &str, command: &str, args: &[&str]) -> Rule {
        Rule {
            name: name.into(),
            pattern: pattern.into(),
            command: command.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            enabled: true,
            regex: false,
        }
    }

    #[test]
    fn wraps_on_word_boundaries() {
        assert_eq!(wrapped_line_count("one two three", 80), 1);
        assert_eq!(wrapped_line_count("one two three", 8), 2);
        assert_eq!(wrapped_line_count("", 80), 1);
    }

    #[test]
    fn breaks_words_longer_than_the_width() {
        // A single unbroken run can't fit on one row, so it takes ceil(len/width).
        assert_eq!(wrapped_line_count(&"x".repeat(30), 10), 3);
        assert_eq!(wrapped_line_count(&"x".repeat(31), 10), 4);
        // ...and the row it spills onto is still available to the next word.
        assert_eq!(wrapped_line_count(&format!("{} ab", "x".repeat(12)), 10), 2);
    }

    #[test]
    fn counts_explicit_newlines() {
        assert_eq!(wrapped_line_count("help\nstatus", 80), 2);
    }

    #[test]
    fn zero_width_is_one_line() {
        assert_eq!(wrapped_line_count("anything", 0), 1);
    }

    fn app(rules: Vec<Rule>) -> App {
        App::new(Config {
            default: DefaultAction {
                name: "Default browser".into(),
                command: "firefox".into(),
                args: vec!["%u".into()],
            },
            rules,
        })
    }

    /// Three rules that all contain an "s" somewhere, so a search for it
    /// cycles through every row.
    fn sample_rules() -> Vec<Rule> {
        vec![
            rule("Steam", "*steampowered.com*", "steam", &["%u"]),
            rule("Work", "*intranet*", "google-chrome-stable", &["%u"]),
            rule("Videos", "*youtube.com*", "mpv", &["%u"]),
        ]
    }

    fn names(app: &App) -> Vec<&str> {
        app.config.rules.iter().map(|r| r.name.as_str()).collect()
    }

    fn type_keys(app: &mut App, keys: &str) {
        for c in keys.chars() {
            app.handle_key(KeyCode::Char(c));
        }
    }

    #[test]
    fn opening_a_modal_releases_a_grabbed_rule() {
        let mut app = app(sample_rules());
        app.handle_key(KeyCode::Char('m'));
        assert!(app.grabbed);

        app.handle_key(KeyCode::Char('i')); // import form takes focus
        assert!(!app.grabbed, "the grab must not outlive the modal");
        app.handle_key(KeyCode::Esc); // cancel it

        // The next arrow key moves the cursor; it must not reorder rules.
        app.handle_key(KeyCode::Down);
        assert_eq!(names(&app), ["Steam", "Work", "Videos"]);
        assert_eq!(app.state.selected(), Some(1));
    }

    #[test]
    fn moving_a_grabbed_rule_defers_the_write_until_it_is_dropped() {
        let mut app = app(sample_rules());
        app.handle_key(KeyCode::Char('m'));
        app.handle_key(KeyCode::Down);
        assert_eq!(names(&app), ["Work", "Steam", "Videos"]);
        assert_eq!(app.state.selected(), Some(1));
        assert!(app.reordered, "the move is pending, not yet written to disk");
    }

    #[test]
    fn toggle_fields_ignore_editing_keys() {
        let mut form = Form::rule(Some(0), &sample_rules()[0]);
        form.set_active(4); // "Enabled (space)"
        assert_eq!(form.values[4], "yes");

        form.handle_key(KeyCode::Backspace);
        form.handle_key(KeyCode::Delete);
        form.handle_key(KeyCode::Char('x'));
        assert_eq!(form.values[4], "yes", "only space may change a toggle");

        form.handle_key(KeyCode::Char(' '));
        assert_eq!(form.values[4], "no");
    }

    #[test]
    fn search_selects_a_match_and_n_wraps_around() {
        let mut app = app(sample_rules());
        type_keys(&mut app, "/chrome");
        app.handle_key(KeyCode::Enter);
        assert_eq!(app.state.selected(), Some(1));

        type_keys(&mut app, "/s");
        app.handle_key(KeyCode::Enter);
        assert_eq!(app.state.selected(), Some(1), "the current row can match");
        app.handle_key(KeyCode::Char('n'));
        assert_eq!(app.state.selected(), Some(2));
        app.handle_key(KeyCode::Char('n'));
        assert_eq!(app.state.selected(), Some(0), "n wraps past the end");
        app.handle_key(KeyCode::Char('N'));
        assert_eq!(app.state.selected(), Some(2));
    }

    #[test]
    fn a_search_with_no_match_leaves_the_selection_alone() {
        let mut app = app(sample_rules());
        app.handle_key(KeyCode::Down);
        type_keys(&mut app, "/nothing-matches-this");
        app.handle_key(KeyCode::Enter);
        assert_eq!(app.state.selected(), Some(1));
        assert!(app.status.contains("No rule matches"));
    }

    #[test]
    fn searching_an_empty_rule_list_does_not_panic() {
        let mut app = app(vec![]);
        type_keys(&mut app, "/anything");
        app.handle_key(KeyCode::Enter);
        app.handle_key(KeyCode::Char('n'));
        assert_eq!(app.state.selected(), None);
    }

    #[test]
    fn search_matches_any_rule_field_case_insensitively() {
        let r = rule("Work links", "*intranet*", "google-chrome-stable", &["--incognito", "%u"]);
        assert!(App::rule_matches(&r, "work"));
        assert!(App::rule_matches(&r, "intranet"));
        assert!(App::rule_matches(&r, "chrome"));
        assert!(App::rule_matches(&r, "incognito"));
        assert!(!App::rule_matches(&r, "firefox"));
    }
}
