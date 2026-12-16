//! The installer window: its state, the background worker and the drawing code.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, Ui,
};
use ferrocord::bundle::{Bundle, BUNDLE};
use ferrocord::discord::{self, Install};
use ferrocord::patch::{self, State};

use crate::theme;

const ROW_HEIGHT: f32 = 50.0;
/// With more installs than this the list scrolls; the half row shows that there is more.
const ROWS_VISIBLE: f32 = 3.5;
const LOG_HEIGHT: f32 = 110.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Update,
    Uninstall,
}

impl Action {
    fn progressive(self) -> &'static str {
        match self {
            Action::Install => "Installing",
            Action::Update => "Updating",
            Action::Uninstall => "Restoring",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

impl Line {
    fn new(level: Level, text: impl Into<String>) -> Line {
        Line {
            level,
            text: text.into(),
        }
    }
}

struct Entry {
    install: Install,
    /// Added with Browse rather than found automatically.
    custom: bool,
    state: State,
}

/// A running install, update or uninstall; the worker thread reports its log lines here.
struct Job {
    done: Receiver<Vec<Line>>,
}

/// Everything the window shows, without any drawing code.
pub struct Model {
    entries: Vec<Entry>,
    selected: usize,
    /// One flag per plugin in `BUNDLE`.
    enabled: Vec<bool>,
    log: Vec<Line>,
    job: Option<Job>,
}

impl Model {
    pub fn new() -> Model {
        Model::with_installs(discord::detect())
    }

    pub fn with_installs(installs: Vec<Install>) -> Model {
        let found = installs.len();
        let entries = installs
            .into_iter()
            .map(|install| Entry {
                install,
                custom: false,
                state: State::Missing,
            })
            .collect();
        let mut model = Model {
            entries,
            selected: 0,
            enabled: vec![true; BUNDLE.plugins.len()],
            log: Vec::new(),
            job: None,
        };
        model.refresh();
        model.say(
            Level::Info,
            match found {
                0 => "No Discord installation found. Use Browse to pick the folder.".to_owned(),
                1 => "Found 1 Discord install.".to_owned(),
                n => format!("Found {n} Discord installs."),
            },
        );
        model
    }

    /// The bundle to install: every plugin that is ticked.
    pub fn bundle(&self) -> Bundle {
        let wanted: Vec<&str> = BUNDLE
            .plugins
            .iter()
            .zip(&self.enabled)
            .filter(|(_, on)| **on)
            .map(|(plugin, _)| plugin.name)
            .collect();
        BUNDLE.with_plugins(|plugin| wanted.contains(&plugin.name))
    }

    /// Re-reads the state of every install.
    pub fn refresh(&mut self) {
        let bundle = self.bundle();
        for entry in &mut self.entries {
            entry.state = patch::inspect(&entry.install.resources, &bundle);
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn say(&mut self, level: Level, text: impl Into<String>) {
        self.log.push(Line::new(level, text));
    }

    fn selected_state(&self) -> Option<State> {
        self.entries.get(self.selected).map(|entry| entry.state)
    }

    pub fn can(&self, action: Action) -> bool {
        if self.busy() {
            return false;
        }
        matches!(
            (action, self.selected_state()),
            (Action::Install, Some(State::Clean))
                | (
                    Action::Update | Action::Uninstall,
                    Some(State::Installed { .. })
                )
        )
    }

    /// Runs `action` on the selected install in a background thread.
    pub fn start(&mut self, action: Action, ctx: &egui::Context) {
        if !self.can(action) {
            return;
        }
        let install = self.entries[self.selected].install.clone();
        let bundle = self.bundle();
        let ctx = ctx.clone();

        self.say(
            Level::Info,
            format!("{} {}...", action.progressive(), install.channel),
        );
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(perform(action, &install, &bundle));
            ctx.request_repaint();
        });
        self.job = Some(Job { done: receiver });
    }

    /// Picks up the result of a finished job.
    pub fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        match job.done.try_recv() {
            Ok(lines) => self.log.extend(lines),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.say(Level::Error, "The installer stopped unexpectedly.")
            }
        }
        self.job = None;
        self.refresh();
    }

    /// Adds a folder chosen with Browse and selects it.
    pub fn add_folder(&mut self, folder: &Path) {
        let Some(install) = discord::resolve(folder) else {
            self.say(
                Level::Error,
                "That folder has no Discord install in it (no app.asar was found).",
            );
            return;
        };

        let known = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let wanted = known(&install.resources);
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| known(&entry.install.resources) == wanted)
        {
            self.selected = index;
            self.say(Level::Info, "That install is already in the list.");
            return;
        }

        self.say(
            Level::Info,
            format!("Added {}.", install.resources.display()),
        );
        self.entries.push(Entry {
            install,
            custom: true,
            state: State::Missing,
        });
        self.selected = self.entries.len() - 1;
        self.refresh();
    }
}

/// Does the work and turns the result into log lines. Runs on the worker thread.
fn perform(action: Action, install: &Install, bundle: &Bundle) -> Vec<Line> {
    let result = match action {
        Action::Install => patch::install(install, bundle),
        Action::Update => patch::update(install, bundle),
        Action::Uninstall => patch::uninstall(install, bundle),
    };

    match result {
        Ok(outcome) => outcome
            .steps(bundle)
            .into_iter()
            .map(|(label, message)| {
                if label == "Finished" {
                    Line::new(Level::Success, format!("Done. {}.", capitalize(&message)))
                } else {
                    Line::new(Level::Info, format!("{label:<8} {message}"))
                }
            })
            .collect(),
        Err(err) => {
            let mut lines = vec![Line::new(Level::Error, err.to_string())];
            if let Some(hint) = err.hint() {
                lines.push(Line::new(Level::Info, hint));
            }
            lines
        }
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(windows)]
fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose your Discord folder")
        .pick_folder()
}

#[cfg(not(windows))]
fn pick_folder() -> Option<PathBuf> {
    None
}

pub struct App {
    model: Model,
    logo: TextureHandle,
}

impl App {
    pub fn new(ctx: &egui::Context) -> App {
        App::with_model(ctx, Model::new())
    }

    fn with_model(ctx: &egui::Context, model: Model) -> App {
        theme::install(ctx);
        let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], crate::ICON_RGBA);
        let logo = ctx.load_texture("logo", image, egui::TextureOptions::LINEAR);
        App { model, logo }
    }

    /// Draws one frame.
    fn show(&mut self, ctx: &egui::Context) {
        self.model.poll();
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::same(20)))
            .show(ctx, |ui| self.contents(ui));
    }

    fn contents(&mut self, ui: &mut Ui) {
        self.header(ui);
        ui.add_space(14.0);

        section(ui, "DISCORD INSTALL");
        self.installs(ui);
        ui.add_space(6.0);

        if !BUNDLE.plugins.is_empty() {
            section(ui, "PLUGINS");
            self.plugins(ui);
            ui.add_space(6.0);
        }

        self.buttons(ui);
        ui.label(RichText::new(self.hint()).size(12.0).color(theme::MUTED));
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            section(ui, "LOG");
            if self.model.busy() {
                ui.add(egui::Spinner::new().size(12.0));
            }
        });
        log_view(ui, &self.model.log);
    }

    fn header(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.image(egui::load::SizedTexture::new(
                self.logo.id(),
                vec2(40.0, 40.0),
            ));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("FerroCord").heading().strong());
                ui.label(
                    RichText::new("Install tweaks into your Discord client")
                        .size(13.0)
                        .color(theme::MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                ui.label(
                    RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
        });
    }

    fn installs(&mut self, ui: &mut Ui) {
        let idle = !self.model.busy();

        if self.model.entries.is_empty() {
            Frame::new()
                .fill(theme::SURFACE)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("No Discord installation found.").color(theme::MUTED));
                });
        } else {
            let visible = (self.model.entries.len() as f32).min(ROWS_VISIBLE);
            ScrollArea::vertical()
                .max_height(visible * (ROW_HEIGHT + ui.spacing().item_spacing.y))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for index in 0..self.model.entries.len() {
                        let selected = index == self.model.selected;
                        let row = install_row(ui, &self.model.entries[index], selected, idle);
                        if row.clicked() && idle {
                            self.model.selected = index;
                        }
                    }
                });
        }

        if ui
            .add_enabled(idle, small_button("Browse..."))
            .on_hover_text("Pick a Discord folder that was not found automatically")
            .clicked()
        {
            if cfg!(windows) {
                if let Some(folder) = pick_folder() {
                    self.model.add_folder(&folder);
                }
            } else {
                self.model.say(
                    Level::Info,
                    "Browse is only available in the Windows build.",
                );
            }
        }
    }

    fn plugins(&mut self, ui: &mut Ui) {
        let idle = !self.model.busy();
        let mut changed = false;
        for (plugin, on) in BUNDLE.plugins.iter().zip(&mut self.model.enabled) {
            changed |= ui
                .add_enabled(idle, egui::Checkbox::new(on, plugin.name))
                .changed();
        }
        if changed {
            self.model.refresh();
        }
    }

    fn buttons(&mut self, ui: &mut Ui) {
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - 2.0 * gap) / 3.0;
        let mut clicked = None;

        ui.horizontal(|ui| {
            let rows = [
                ("Install", Kind::Primary, Action::Install),
                ("Update / Repair", Kind::Secondary, Action::Update),
                ("Uninstall", Kind::Danger, Action::Uninstall),
            ];
            for (label, kind, action) in rows {
                if action_button(ui, label, kind, self.model.can(action), width) {
                    clicked = Some(action);
                }
            }
        });

        if let Some(action) = clicked {
            let ctx = ui.ctx().clone();
            self.model.start(action, &ctx);
        }
    }

    fn hint(&self) -> &'static str {
        match self.model.selected_state() {
            Some(State::Foreign) => {
                "Another tool changed this install, so FerroCord leaves it alone."
            }
            Some(State::Missing) => "There is no app.asar in this folder.",
            None => "Pick a Discord folder with Browse to get started.",
            Some(State::Installed { current: false }) => {
                "An update is available. Close Discord, then press Update / Repair."
            }
            Some(_) => "Close Discord completely before you install, update or uninstall.",
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(11.0).strong().color(theme::MUTED));
}

fn small_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(13.0))
        .fill(theme::SURFACE)
        .stroke(theme::stroke(1.0, theme::BORDER))
}

fn state_label(state: State) -> (&'static str, Color32) {
    match state {
        State::Clean => ("Not patched", theme::MUTED),
        State::Installed { current: true } => ("Installed", theme::GREEN),
        State::Installed { current: false } => ("Update available", theme::YELLOW),
        State::Foreign => ("Modified by another tool", theme::RED),
        State::Missing => ("app.asar missing", theme::RED),
    }
}

/// One selectable row: radio dot, channel name, state, and the folder underneath.
fn install_row(ui: &mut Ui, entry: &Entry, selected: bool, enabled: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let hovered = enabled && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let radius = CornerRadius::same(6);
    let stroke = if selected {
        theme::stroke(1.5, theme::ACCENT)
    } else {
        theme::stroke(1.0, theme::BORDER)
    };
    let fill = if hovered {
        theme::SURFACE_HOVER
    } else {
        theme::SURFACE
    };
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);

    let dot = egui::pos2(rect.left() + 18.0, rect.center().y);
    let dot_color = if selected {
        theme::ACCENT
    } else {
        theme::MUTED
    };
    painter.circle_stroke(dot, 7.0, theme::stroke(1.5, dot_color));
    if selected {
        painter.circle_filled(dot, 3.5, theme::ACCENT);
    }

    let left = rect.left() + 38.0;
    let right = rect.right() - 14.0;
    let top_line = rect.top() + 18.0;
    let bottom_line = rect.top() + 36.0;

    let name = painter.text(
        egui::pos2(left, top_line),
        Align2::LEFT_CENTER,
        entry.install.channel.to_string(),
        FontId::proportional(14.5),
        theme::TEXT,
    );
    if entry.custom {
        painter.text(
            egui::pos2(name.right() + 8.0, top_line),
            Align2::LEFT_CENTER,
            "custom",
            FontId::proportional(11.5),
            theme::MUTED,
        );
    }
    let (text, color) = state_label(entry.state);
    painter.text(
        egui::pos2(right, top_line),
        Align2::RIGHT_CENTER,
        text,
        FontId::proportional(12.5),
        color,
    );

    let font = FontId::proportional(12.0);
    let path = entry.install.resources.display().to_string();
    painter.text(
        egui::pos2(left, bottom_line),
        Align2::LEFT_CENTER,
        fit_middle(ui, &path, &font, right - left),
        font,
        theme::MUTED,
    );

    response.on_hover_text(path)
}

/// Shortens `text` with an ellipsis in the middle until it fits in `max_width`.
fn fit_middle(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let width = |candidate: &str| {
        ui.fonts(|fonts| {
            fonts
                .layout_no_wrap(candidate.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    if width(text) <= max_width {
        return text.to_owned();
    }

    let chars: Vec<char> = text.chars().collect();
    for keep in (4..chars.len()).rev() {
        let (head, tail) = (keep.div_ceil(2), keep / 2);
        let candidate: String = chars[..head]
            .iter()
            .chain(&['…'])
            .chain(&chars[chars.len() - tail..])
            .collect();
        if width(&candidate) <= max_width {
            return candidate;
        }
    }
    "…".to_owned()
}

#[derive(Clone, Copy)]
enum Kind {
    Primary,
    Secondary,
    Danger,
}

fn action_button(ui: &mut Ui, label: &str, kind: Kind, enabled: bool, width: f32) -> bool {
    let (fill, text, stroke) = match kind {
        Kind::Primary => (theme::ACCENT, Color32::WHITE, Stroke::NONE),
        Kind::Secondary => (
            theme::SURFACE,
            theme::TEXT,
            theme::stroke(1.0, theme::BORDER),
        ),
        Kind::Danger => (
            Color32::TRANSPARENT,
            theme::RED,
            theme::stroke(1.0, theme::RED.gamma_multiply(0.6)),
        ),
    };
    let button = egui::Button::new(RichText::new(label).size(14.0).strong().color(text))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6))
        .min_size(vec2(width, 40.0));
    ui.add_enabled(enabled, button).clicked()
}

fn log_view(ui: &mut Ui, lines: &[Line]) {
    Frame::new()
        .fill(theme::INSET)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .max_height(LOG_HEIGHT)
                .min_scrolled_height(LOG_HEIGHT)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for line in lines {
                        let color = match line.level {
                            Level::Info => theme::TEXT,
                            Level::Success => theme::GREEN,
                            Level::Error => theme::RED,
                        };
                        ui.label(RichText::new(&line.text).monospace().color(color));
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, Instant};

    /// A fake Discord in a throwaway folder; the folder is removed when this is dropped.
    struct Fake(PathBuf);

    impl Fake {
        fn new(name: &str) -> Fake {
            let dir =
                std::env::temp_dir().join(format!("ferrocord-gui-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("resources")).unwrap();
            fs::write(dir.join("resources/app.asar"), "original").unwrap();
            Fake(dir)
        }

        fn install(&self) -> Install {
            discord::resolve(&self.0).expect("fake discord resolves")
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn finish(model: &mut Model) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while model.busy() {
            assert!(Instant::now() < deadline, "the worker never finished");
            thread::sleep(Duration::from_millis(5));
            model.poll();
        }
    }

    fn last_lines(model: &Model, count: usize) -> Vec<String> {
        let skip = model.log.len().saturating_sub(count);
        model.log[skip..]
            .iter()
            .map(|line| line.text.clone())
            .collect()
    }

    #[test]
    fn buttons_follow_the_state_of_the_selected_install() {
        let fake = Fake::new("buttons");
        let mut model = Model::with_installs(vec![fake.install()]);
        assert!(model.can(Action::Install));
        assert!(!model.can(Action::Update) && !model.can(Action::Uninstall));

        let ctx = egui::Context::default();
        model.start(Action::Install, &ctx);
        assert!(
            model.busy() && !model.can(Action::Install),
            "nothing is clickable while busy"
        );
        finish(&mut model);

        assert!(!model.can(Action::Install));
        assert!(model.can(Action::Update) && model.can(Action::Uninstall));
    }

    #[test]
    fn install_update_and_uninstall_run_on_the_worker() {
        let fake = Fake::new("worker");
        let mut model = Model::with_installs(vec![fake.install()]);
        let ctx = egui::Context::default();

        model.start(Action::Install, &ctx);
        finish(&mut model);
        assert_eq!(
            model.selected_state(),
            Some(State::Installed { current: true })
        );
        let lines = last_lines(&model, 5);
        assert_eq!(lines[0], "Installing Stable...");
        assert!(lines[1].starts_with("Backup"), "{lines:?}");
        assert_eq!(lines.last().unwrap(), "Done. Restart Discord to apply.");
        assert_eq!(model.log.last().unwrap().level, Level::Success);

        model.start(Action::Update, &ctx);
        finish(&mut model);
        assert!(model.can(Action::Uninstall));

        model.start(Action::Uninstall, &ctx);
        finish(&mut model);
        assert_eq!(model.selected_state(), Some(State::Clean));
        assert_eq!(
            fs::read_to_string(fake.0.join("resources/app.asar")).unwrap(),
            "original"
        );
    }

    #[test]
    fn errors_show_up_in_the_log_with_their_hint() {
        let fake = Fake::new("errors");
        let mut model = Model::with_installs(vec![fake.install()]);
        // Another tool's loader appears after the window started.
        fs::create_dir_all(fake.0.join("resources/app")).unwrap();
        fs::write(fake.0.join("resources/app/index.js"), "// other").unwrap();
        model.selected = 0;
        model.entries[0].state = State::Clean; // stale on purpose: the worker must still refuse

        model.start(Action::Install, &egui::Context::default());
        finish(&mut model);

        let error = model
            .log
            .iter()
            .find(|line| line.level == Level::Error)
            .expect("an error line");
        assert!(error.text.contains("another tool"), "{}", error.text);
        assert_eq!(
            model.selected_state(),
            Some(State::Foreign),
            "the state is re-read afterwards"
        );
    }

    #[test]
    fn browse_adds_selects_and_deduplicates_folders() {
        let auto = Fake::new("auto");
        let picked = Fake::new("picked");
        let mut model = Model::with_installs(vec![auto.install()]);

        model.add_folder(&picked.0);
        assert_eq!(model.entries.len(), 2);
        assert_eq!(model.selected, 1);
        assert!(model.entries[1].custom);

        model.selected = 0;
        model.add_folder(&picked.0);
        assert_eq!(model.entries.len(), 2, "the same folder is not added twice");
        assert_eq!(model.selected, 1, "but it is selected again");

        model.add_folder(&std::env::temp_dir().join("no-discord-here"));
        assert_eq!(model.log.last().unwrap().level, Level::Error);
    }

    #[test]
    fn unticking_a_plugin_marks_the_install_as_outdated() {
        let fake = Fake::new("plugins");
        let mut model = Model::with_installs(vec![fake.install()]);
        let ctx = egui::Context::default();
        model.start(Action::Install, &ctx);
        finish(&mut model);
        assert_eq!(
            model.selected_state(),
            Some(State::Installed { current: true })
        );

        model.enabled[0] = false;
        model.refresh();

        assert_eq!(
            model.selected_state(),
            Some(State::Installed { current: false })
        );
        assert!(model.bundle().plugins.is_empty());
    }

    #[test]
    fn the_window_draws_without_panicking() {
        let fake = Fake::new("draw");
        let ctx = egui::Context::default();
        let mut app = App::with_model(&ctx, Model::with_installs(vec![fake.install()]));

        // Two passes, as egui does on its first frame; then again with nothing selected.
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.show(ctx));
        }
        app.model.entries.clear();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.show(ctx));
    }
}
