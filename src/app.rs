//! Window shell: git check, browser-like tabs, the start page and cloning.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use egui::{Align2, CornerRadius, Key, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::askpass;
use crate::code_theme::{self, CodeColors, SyntaxStyle};
use crate::forge::Login;
use crate::gh_account::{self, GhAccount, InFront};
use crate::git;
use crate::icons;
use crate::repo::{BranchFilter, RepoTab};
use crate::settings::{CodeTheme, Settings};
use crate::tab_look::{self, TabLook};
use crate::theme::{self, ThemeKind, Tokens};
use crate::update;
use crate::vscode;
use crate::window_controls;

const MAX_RECENT: usize = 12;
const TAB_H: f32 = 40.0;

/// Set by `main` when the window was closed maximized: it opens restored and is maximized once
/// it shows its first frame. Created maximized, winit shows the hidden window for an instant
/// (`ShowWindow(SW_MAXIMIZE)`) before anything is painted, a white flash on Windows.
pub static MAXIMIZE_WHEN_SHOWN: AtomicBool = AtomicBool::new(false);

/// What survives a restart.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    open: Vec<PathBuf>,
    active: usize,
    recent: Vec<PathBuf>,
    theme: ThemeKind,
    clone_parent: Option<PathBuf>,
    settings: Settings,
    /// Unix time of the last update check.
    update_checked: i64,
    /// A release the user chose to skip.
    skipped_version: String,
    /// Repository tabs given their own icon or colour.
    tab_looks: BTreeMap<PathBuf, TabLook>,
    /// Branches hidden from or soloed in each repository's graph.
    branch_filters: BTreeMap<PathBuf, BranchFilter>,
    /// Repositories with an account of `gh` of their own.
    gh_logins: BTreeMap<PathBuf, Login>,
}

enum Tab {
    /// The start page ("new tab"): open, create or clone a repository.
    Home,
    Repo(Box<RepoTab>),
    Settings,
}

struct CloneForm {
    url: String,
    parent: String,
    name: String,
    /// The user typed a name; stop deriving it from the URL.
    name_edited: bool,
    error: Option<String>,
    focus: bool,
    /// The remote asked for a username and password / token.
    auth: bool,
    username: String,
    password: String,
}

pub struct App {
    git_version: Result<String, String>,
    tabs: Vec<Tab>,
    active: usize,
    recent: Vec<PathBuf>,
    theme: ThemeKind,
    clone_parent: Option<PathBuf>,
    error: Option<String>,
    was_focused: bool,
    clone_form: Option<CloneForm>,
    /// A clone running in the background: (destination, result).
    cloning: Option<(PathBuf, Receiver<Result<(), String>>)>,
    /// The form of the running clone, back on screen if it needs credentials.
    cloning_form: Option<CloneForm>,
    /// A newer release than this build.
    update: Option<update::Release>,
    update_rx: Option<Receiver<Result<update::Release, String>>>,
    update_checked: i64,
    skipped_version: String,
    tab_looks: BTreeMap<PathBuf, TabLook>,
    branch_filters: BTreeMap<PathBuf, BranchFilter>,
    /// The repositories with an account of `gh` of their own.
    gh_logins: BTreeMap<PathBuf, Login>,
    settings: Settings,
    manual_open: bool,
    palette: Option<Palette>,
    toasts: Vec<Toast>,
    tab_drag: Option<TabDrag>,
    /// A question from ssh on screen, with what is typed in answer.
    askpass: Option<(askpass::Request, String)>,
    /// The pill with the account of `gh`.
    gh_account: GhAccount,
    /// Tabs closed, latest last, with where they were: Ctrl+Shift+T opens them again.
    closed: Vec<(Closed, usize)>,
}

/// A tab closed, as it can be opened again.
enum Closed {
    Repo(PathBuf),
    Settings,
}

/// How many closed tabs are remembered.
const MAX_CLOSED: usize = 20;

/// A tab being dragged along the strip.
#[derive(Clone, Copy)]
struct TabDrag {
    /// Its index when the drag started.
    from: usize,
    /// Where the pointer holds it, from its left edge.
    grab: f32,
}

/// Seconds tabs take to slide into their place.
const TAB_SLIDE: f32 = 0.15;

/// The command palette (Ctrl+P): type to filter, Enter runs.
struct Palette {
    query: String,
    selected: usize,
    focus: bool,
}

struct Toast {
    text: String,
    error: bool,
    until: std::time::Instant,
}

/// What a palette entry does outside the open repository.
enum AppCommand {
    NewTab,
    ReopenTab,
    Open,
    Create,
    Clone,
    Settings,
    Manual,
    Theme(ThemeKind),
}

enum Entry {
    App(AppCommand),
    /// Index into the active repository's palette items.
    Repo(usize),
}

impl App {
    /// `open_arg`: a repository passed on the command line, opened (or focused) on start.
    pub fn new(cc: &eframe::CreationContext<'_>, open_arg: Option<PathBuf>) -> Self {
        let saved: Saved = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
        askpass::init(ctx);
        theme::install_fonts(ctx);
        saved.settings.set(ctx);
        crate::desktop_entry::refresh();

        let mut app = Self {
            git_version: git::version(),
            tabs: Vec::new(),
            active: 0,
            recent: saved.recent,
            theme: saved.theme,
            clone_parent: saved.clone_parent,
            settings: saved.settings.clone(),
            manual_open: false,
            palette: None,
            toasts: Vec::new(),
            tab_drag: None,
            askpass: None,
            gh_account: GhAccount::default(),
            closed: Vec::new(),
            error: None,
            was_focused: true,
            clone_form: None,
            cloning: None,
            cloning_form: None,
            update: None,
            update_rx: None,
            update_checked: saved.update_checked,
            skipped_version: saved.skipped_version,
            tab_looks: saved.tab_looks,
            branch_filters: saved.branch_filters,
            gh_logins: saved.gh_logins,
        };
        app.apply_theme(ctx);
        app.gh_account.refresh(ctx);
        if saved.settings.check_updates && git::now() - saved.update_checked > update::INTERVAL {
            let (tx, rx) = channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(update::latest());
                ctx2.request_repaint();
            });
            app.update_rx = Some(rx);
        }
        if app.git_version.is_ok() {
            for path in saved.open {
                if path.is_dir() {
                    let tab = app.repo_tab(path, ctx);
                    app.tabs.push(tab);
                }
            }
        }
        if app.tabs.is_empty() {
            app.tabs.push(Tab::Home);
        }
        app.active = saved.active.min(app.tabs.len() - 1);
        if let Some(path) = open_arg
            && app.git_version.is_ok()
        {
            app.open_repo(&path, ctx);
        }
        app
    }

    /// A tab for the repository at `path`, with what is remembered of it.
    fn repo_tab(&self, path: PathBuf, ctx: &egui::Context) -> Tab {
        let filter = self.branch_filters.get(&path).cloned().unwrap_or_default();
        let login = self.gh_logins.get(&path).cloned();
        let mut tab = RepoTab::with_filter(path, filter, ctx);
        tab.login = login;
        Tab::Repo(Box::new(tab))
    }

    /// Gives the active tab's repository an account of `gh` of its own, or none.
    fn set_login(&mut self, login: Option<Login>, ctx: &egui::Context) {
        let Some(Tab::Repo(repo)) = self.tabs.get_mut(self.active) else {
            return;
        };
        match &login {
            Some(login) => self.gh_logins.insert(repo.path.clone(), login.clone()),
            None => self.gh_logins.remove(&repo.path),
        };
        if repo.login != login {
            repo.login = login;
            repo.github_account_changed(ctx);
        }
    }

    /// Opens `path` as the start page's "Open" button does (for `examples/ui_shot.rs`).
    pub fn open_tab(&mut self, path: &Path, ctx: &egui::Context) {
        self.open_repo(path, ctx);
    }

    /// Opens `path` in the active tab if it's a start page, otherwise in a new tab.
    fn open_repo(&mut self, path: &Path, ctx: &egui::Context) {
        let root = match git::toplevel(path) {
            Ok(root) => root,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let root = strip_verbatim(root);
        self.remember(&root);
        self.error = None;

        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::Repo(r) if r.path == root))
        {
            self.active = i;
            return;
        }
        let tab = self.repo_tab(root, ctx);
        if matches!(self.tabs.get(self.active), Some(Tab::Home)) {
            self.tabs[self.active] = tab;
        } else {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        }
    }

    fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(MAX_RECENT);
    }

    fn pick_existing(&mut self, ctx: &egui::Context) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Open a git repository")
            .pick_folder()
        {
            self.open_repo(&dir, ctx);
        }
    }

    fn pick_new(&mut self, ctx: &egui::Context) {
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Choose a folder for the new repository")
            .pick_folder()
        else {
            return;
        };
        // Already the root of a repository: just open it rather than re-initialising.
        if let Ok(root) = git::toplevel(&dir)
            && same_path(&root, &dir)
        {
            self.open_repo(&dir, ctx);
            return;
        }
        match git::init(&dir) {
            Ok(()) => self.open_repo(&dir, ctx),
            Err(e) => self.error = Some(format!("git init failed: {e}")),
        }
    }

    fn start_clone(&mut self) {
        let parent = self
            .clone_parent
            .clone()
            .or_else(|| {
                self.recent
                    .first()
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
            })
            .or_else(home_dir)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.clone_form = Some(CloneForm {
            url: String::new(),
            parent,
            name: String::new(),
            name_edited: false,
            error: None,
            focus: true,
            auth: false,
            username: String::new(),
            password: String::new(),
        });
    }

    /// Opens the tab closed last again, where it was (Ctrl+Shift+T).
    fn reopen_tab(&mut self, ctx: &egui::Context) {
        let Some((closed, at)) = self.closed.pop() else {
            return;
        };
        let tab = match closed {
            Closed::Settings => {
                if let Some(i) = self.tabs.iter().position(|t| matches!(t, Tab::Settings)) {
                    self.active = i;
                    return;
                }
                Tab::Settings
            }
            Closed::Repo(path) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| matches!(t, Tab::Repo(r) if r.path == path))
                {
                    self.active = i;
                    return;
                }
                if !path.is_dir() {
                    return self.reopen_tab(ctx);
                }
                self.repo_tab(path, ctx)
            }
        };
        // A lone start page gives its place up.
        if self.tabs.len() == 1 && matches!(self.tabs.first(), Some(Tab::Home)) {
            self.tabs.clear();
        }
        let at = at.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.active = at;
    }

    fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let closed = match self.tabs.remove(i) {
            Tab::Repo(r) => {
                // Its graph filter outlives the tab.
                if r.graph_filter.is_active() {
                    self.branch_filters
                        .insert(r.path.clone(), r.graph_filter.clone());
                } else {
                    self.branch_filters.remove(&r.path);
                }
                Some(Closed::Repo(r.path.clone()))
            }
            Tab::Settings => Some(Closed::Settings),
            Tab::Home => None,
        };
        if let Some(closed) = closed {
            self.closed.push((closed, i));
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
        }
        if self.tabs.is_empty() {
            self.tabs.push(Tab::Home);
        }
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    /// Moves tab `from` to index `to`; the same tab stays active.
    fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = if self.active == from {
            to
        } else if from < self.active && to >= self.active {
            self.active - 1
        } else if from > self.active && to <= self.active {
            self.active + 1
        } else {
            self.active
        };
    }

    fn new_tab(&mut self) {
        self.tabs.push(Tab::Home);
        self.active = self.tabs.len() - 1;
    }

    fn set_theme(&mut self, ctx: &egui::Context, kind: ThemeKind) {
        self.theme = kind;
        self.apply_theme(ctx);
    }

    /// Applies the themes chosen: a VS Code one colours the whole window and the code; with
    /// gitcraft's own, the window takes the look picked in the theme menu and code the style
    /// picked in the settings. Open diffs are coloured again.
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let vs = self.settings.vscode_theme().and_then(vscode::color_theme);
        let (tokens, colors) = match vs {
            Some(vs) => (Tokens::with_vscode(&vs), CodeColors::VsCode(vs)),
            None => (
                Tokens::for_kind(self.theme),
                CodeColors::Builtin(match &self.settings.theme {
                    CodeTheme::Builtin(style) => *style,
                    CodeTheme::VsCode(_) => SyntaxStyle::default(),
                }),
            ),
        };
        code_theme::set_current(colors);
        theme::apply(ctx, tokens);
        for tab in &mut self.tabs {
            if let Tab::Repo(r) = tab {
                r.recolor(ctx);
            }
        }
    }

    /// Document tabs on the app surface, `+` after them, the search and settings controls
    /// at the end. A tab can be dragged along the strip, the others sliding out of its way.
    /// The active tab is a page-coloured shape (radius 8 on the top corners) over the strip.
    fn tab_strip(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let mut select = None;
        let mut close = None;
        let mut add = false;
        let mut restyle = None;
        let default_look = TabLook::default();
        let mut moved = None;
        let mut login = None;
        ui.horizontal(|ui| {
            const GAP: f32 = 1.0;
            let window_buttons = window_controls::layout();
            if let Some(layout) = window_buttons.filter(|l| !l.left.is_empty()) {
                ui.add_space(4.0);
                window_controls::buttons(ui, &layout.left, TAB_H);
                ui.add_space(10.0);
            }
            ui.spacing_mut().item_spacing.x = GAP;
            let ctx = ui.ctx().clone();
            let n = self.tabs.len();
            // Each tab's title and width.
            let titles: Vec<_> = self
                .tabs
                .iter()
                .enumerate()
                .map(|(i, tab)| {
                    let active = i == self.active;
                    let title = match tab {
                        Tab::Home => "New tab".to_owned(),
                        Tab::Repo(r) => r.name.clone(),
                        Tab::Settings => "Settings".to_owned(),
                    };
                    let font = if active {
                        theme::medium(13.0)
                    } else {
                        egui::FontId::proportional(13.0)
                    };
                    let color = if active { t.text } else { t.text_dim };
                    let galley = ui.painter().layout_no_wrap(title, font, color);
                    let w = (galley.size().x + 66.0).clamp(110.0, 260.0);
                    (galley, color, w)
                })
                .collect();
            let width = |i: usize| titles.get(i).map_or(0.0, |g| g.2);
            let total: f32 = titles.iter().map(|g| g.2 + GAP).sum::<f32>() - GAP;
            let (strip, _) = ui.allocate_exact_size(vec2(total.max(0.0), TAB_H), Sense::hover());

            // The dragged tab follows the pointer; the slot it would drop into is where its
            // middle is among the others.
            let dragged = self.tab_drag.filter(|d| d.from < n).and_then(|d| {
                let x = ctx.pointer_interact_pos()?.x - d.grab;
                let max = (strip.right() - width(d.from)).max(strip.left());
                Some((d.from, x.clamp(strip.left(), max)))
            });
            let mut order: Vec<usize> = (0..n).collect();
            if let Some((from, x)) = dragged {
                let middle = x + width(from) / 2.0;
                let mut left = strip.left();
                let mut slot = 0;
                for j in (0..n).filter(|&j| j != from) {
                    if left + width(j) / 2.0 < middle {
                        slot += 1;
                    }
                    left += width(j) + GAP;
                }
                order.retain(|&j| j != from);
                order.insert(slot, from);
                if !ctx.input(|i| i.pointer.primary_down()) {
                    moved = Some((from, slot));
                }
            }
            let mut place = vec![strip.left(); n];
            let mut x = strip.left();
            for &j in &order {
                if let Some(p) = place.get_mut(j) {
                    *p = x;
                }
                x += width(j) + GAP;
            }

            // The dragged tab is drawn last, over the others.
            let dragging = dragged.map(|(from, _)| from);
            let paint_order = (0..n).filter(|&j| Some(j) != dragging).chain(dragging);
            let mut homes = 0;
            let ids: Vec<egui::Id> = self
                .tabs
                .iter()
                .map(|tab| match tab {
                    Tab::Repo(r) => egui::Id::new(("tab", &r.path)),
                    Tab::Home => {
                        homes += 1;
                        egui::Id::new(("tab-home", homes))
                    }
                    Tab::Settings => egui::Id::new("tab-settings"),
                })
                .collect();
            for i in paint_order {
                let (Some(tab), Some((galley, color, w)), Some(&id)) =
                    (self.tabs.get(i), titles.get(i), ids.get(i))
                else {
                    continue;
                };
                let (galley, color, w) = (galley.clone(), *color, *w);
                let active = i == self.active;
                let (tooltip, busy) = match tab {
                    Tab::Home => ("Open, create or clone a repository".to_owned(), false),
                    Tab::Repo(r) => (r.path.display().to_string(), r.is_busy()),
                    Tab::Settings => ("Settings".to_owned(), false),
                };
                let x = match dragged {
                    Some((from, x)) if from == i => {
                        ctx.animate_value_with_time(id.with("x"), x, 0.0)
                    }
                    _ => ctx.animate_value_with_time(
                        id.with("x"),
                        place.get(i).copied().unwrap_or(strip.left()),
                        TAB_SLIDE,
                    ),
                };
                let rect = Rect::from_min_size(pos2(x, strip.top()), vec2(w, TAB_H));
                let resp = ui.interact(rect, id, Sense::click_and_drag());
                // By the pointer, not `hovered()`: over the close button, that one has the hover.
                let hovered = dragging.is_none() && ui.rect_contains_pointer(rect);
                let look = match tab {
                    Tab::Repo(r) => self.tab_looks.get(&r.path).unwrap_or(&default_look),
                    Tab::Home | Tab::Settings => &default_look,
                };
                let accent = look.color.color(&t);
                let p = ui.painter();
                if dragging == Some(i) && !active {
                    // Opaque, so the tabs it passes over don't show through.
                    p.rect_filled(rect, 0.0, t.hover);
                } else if active {
                    // Page-coloured, with radius 8 on the top corners only.
                    p.rect_filled(
                        rect,
                        CornerRadius {
                            nw: t.radius as u8,
                            ne: t.radius as u8,
                            sw: 0,
                            se: 0,
                        },
                        t.chrome,
                    );
                } else if hovered {
                    p.rect_filled(rect, 0.0, t.hover.gamma_multiply(0.6));
                }
                let y = rect.center().y;
                let icon = match tab {
                    Tab::Home => "plus",
                    Tab::Settings => "settings",
                    Tab::Repo(_) => look.icon(),
                };
                // A chosen colour also marks the tab when it is in the background.
                let icon_tint = if active {
                    accent
                } else if look.color != tab_look::TabColor::default() {
                    accent.gamma_multiply(0.75)
                } else {
                    t.text_faint
                };
                icons::paint(
                    ui,
                    Rect::from_center_size(pos2(rect.left() + 18.0, y), vec2(16.0, 16.0)),
                    icon,
                    14.0,
                    icon_tint,
                );
                let text_clip = Rect::from_min_max(
                    pos2(rect.left() + 32.0, rect.top()),
                    pos2(rect.right() - 28.0, rect.bottom()),
                );
                ui.painter().with_clip_rect(text_clip).galley(
                    pos2(text_clip.left(), y - galley.size().y / 2.0),
                    galley,
                    color,
                );

                let close_rect =
                    Rect::from_center_size(pos2(rect.right() - 15.0, y), vec2(18.0, 18.0));
                if busy {
                    egui::Spinner::new().size(11.0).paint_at(ui, close_rect);
                } else {
                    // Always there to click; drawn on the active tab and the one under the pointer.
                    let c = ui.interact(close_rect, resp.id.with("close"), Sense::click());
                    if active || hovered {
                        if c.hovered() {
                            ui.painter().rect_filled(close_rect, t.radius_sm, t.pressed);
                        }
                        icons::paint(
                            ui,
                            close_rect,
                            "x",
                            12.0,
                            if c.hovered() { t.text } else { t.text_faint },
                        );
                    }
                    if c.clicked() || c.middle_clicked() {
                        close = Some(i);
                    }
                    if dragging.is_none() {
                        c.on_hover_text("Close tab (Ctrl+W)");
                    }
                }
                if resp.drag_started_by(egui::PointerButton::Primary)
                    && let Some(origin) = ctx.input(|i| i.pointer.press_origin())
                {
                    self.tab_drag = Some(TabDrag {
                        from: i,
                        grab: origin.x - rect.left(),
                    });
                    select = Some(i);
                }
                if let Tab::Repo(r) = tab {
                    egui::Popup::context_menu(&resp)
                        .style(crate::theme::menu_style)
                        .show(|ui| {
                            if let Some(new) = tab_look::menu(ui, look) {
                                restyle = Some((r.path.clone(), new));
                            }
                        });
                }
                if dragging.is_none() {
                    resp.clone().on_hover_text(tooltip);
                }
                if resp.clicked() && close.is_none() {
                    select = Some(i);
                }
                if resp.middle_clicked() {
                    close = Some(i);
                }
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.tab_drag = None;
            }
            ui.add_space(4.0);
            if icons::small_button(ui, "plus", "New tab (Ctrl+T)").clicked() {
                add = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if let Some(layout) = window_buttons.filter(|l| !l.right.is_empty()) {
                    window_controls::right_buttons(ui, layout, TAB_H);
                    ui.add_space(10.0);
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                let repo = match self.tabs.get(self.active) {
                    Some(Tab::Repo(r)) => Some(InFront {
                        host: r.github_host(),
                        own: r.login.as_ref(),
                    }),
                    _ => None,
                };
                login = self.gh_account.ui(ui, repo);
                // Settings: one menu with Settings, Appearance and the manual (F1).
                let settings_resp = icons::bar_button(ui, "settings", "Settings");
                egui::Popup::menu(&settings_resp)
                    .style(crate::theme::menu_style)
                    .show(|ui| {
                        if ui.button("Settings").clicked() {
                            self.open_settings();
                        }
                        ui.separator();
                        ui.label(
                            RichText::new("Appearance")
                                .font(theme::medium(12.0))
                                .color(t.text_dim),
                        );
                        let following = self.settings.vscode_theme().map(|vs| vs.name.clone());
                        ui.add_enabled_ui(following.is_none(), |ui| {
                            for kind in ThemeKind::ALL {
                                if ui.radio(self.theme == kind, kind.label()).clicked() {
                                    self.set_theme(ui.ctx(), kind);
                                }
                            }
                        });
                        if let Some(name) = following {
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(16, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("VS Code theme: {name}"))
                                            .color(t.text_faint)
                                            .small(),
                                    );
                                });
                            if ui.button("Use gitcraft's themes").clicked() {
                                self.settings.theme = CodeTheme::default();
                                self.settings.set(ui.ctx());
                                self.apply_theme(ui.ctx());
                            }
                        }
                        ui.separator();
                        if ui
                            .button("Manual and shortcuts")
                            .on_hover_text("F1")
                            .clicked()
                        {
                            self.manual_open = true;
                        }
                    });
                // "Search or run…": an input-shaped button, 220 wide, that opens the palette.
                let (search_rect, search_resp) =
                    ui.allocate_exact_size(vec2(240.0, 28.0), Sense::click());
                let search_radius = CornerRadius::same(t.radius as u8);
                let well = if search_resp.hovered() { 0.09 } else { 0.05 };
                ui.painter()
                    .rect_filled(search_rect, search_radius, icons::faded(t.text, well));
                icons::paint(
                    ui,
                    Rect::from_center_size(
                        pos2(search_rect.left() + 14.0, search_rect.center().y),
                        vec2(14.0, 14.0),
                    ),
                    "search",
                    14.0,
                    t.text_faint,
                );
                ui.painter().text(
                    pos2(search_rect.left() + 30.0, search_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Search or run…",
                    egui::FontId::proportional(13.0),
                    t.text_dim,
                );
                ui.painter().text(
                    pos2(search_rect.right() - 12.0, search_rect.center().y),
                    Align2::RIGHT_CENTER,
                    "Ctrl+P",
                    theme::medium(11.0),
                    t.text_faint,
                );
                if search_resp.clicked() {
                    self.open_palette(String::new());
                }
                // A newer release: first in the row, before the icons.
                if let Some(release) = self.update.clone() {
                    ui.add_space(4.0);
                    let pill = ui.add(
                        egui::Button::new(
                            RichText::new(format!("v{} available", release.version))
                                .color(t.accent_text)
                                .font(theme::medium(12.0)),
                        )
                        .fill(t.accent)
                        .corner_radius(10.0),
                    );
                    egui::Popup::menu(&pill)
                        .style(crate::theme::menu_style)
                        .show(|ui| {
                            // Menus have no side margin (their buttons pad themselves); the
                            // text gets the buttons' own.
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: 16,
                                    right: 16,
                                    top: 4,
                                    bottom: 8,
                                })
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "gitcraft {} is out (you have {}).",
                                            release.version,
                                            update::CURRENT
                                        ))
                                        .color(t.text_dim),
                                    );
                                });
                            if ui.button("Open the release page").clicked() {
                                let _ = open::that_detached(&release.url);
                            }
                            if ui.button("Skip this version").clicked() {
                                self.skipped_version = release.version.clone();
                                self.update = None;
                            }
                        });
                }
                // What's left between the tabs and the icons moves the window.
                if window_buttons.is_some() {
                    window_controls::drag_area(ui, ui.available_rect_before_wrap());
                }
            });
        });
        if let Some(login) = login {
            self.set_login(login.own(), ui.ctx());
        }
        if let Some(i) = select {
            self.active = i;
        }
        if let Some((from, to)) = moved {
            self.move_tab(from, to);
        }
        if let Some((path, look)) = restyle {
            if look == TabLook::default() {
                self.tab_looks.remove(&path);
            } else {
                self.tab_looks.insert(path, look);
            }
        }
        if let Some(i) = close {
            self.close_tab(i);
        }
        if add {
            self.new_tab();
        }
    }

    fn home(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let t = Tokens::get(&ctx);
        let mut open = None;
        let mut forget = None;
        let mut action = None;

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(720.0);
                    ui.add_space((ui.available_height() * 0.10).max(32.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (mark, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                        icons::paint(ui, mark, "logo-lane", 36.0, t.text);
                        icons::paint(ui, mark, "logo-head", 36.0, t.accent);
                        ui.label(RichText::new("gitcraft").font(theme::semibold(28.0)));
                    });
                    ui.add_space(4.0);
                    if let Ok(v) = &self.git_version {
                        ui.horizontal(|ui| {
                            icons::inline(ui, "check", 14.0, t.success);
                            ui.label(RichText::new(v).color(t.text_dim));
                        });
                    }
                    if let Some(appimage) = crate::desktop_entry::appimage()
                        && !crate::desktop_entry::installed()
                    {
                        ui.add_space(4.0);
                        let link = ui
                            .link("Add gitcraft to the applications menu")
                            .on_hover_text(appimage.display().to_string());
                        if link.clicked() {
                            self.error = crate::desktop_entry::install(&appimage).err();
                        }
                    }
                    ui.add_space(26.0);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let w = (ui.available_width() - 24.0) / 3.0;
                        for (i, (icon, title, sub)) in [
                            ("folder-open", "Open", "A folder on this computer"),
                            ("folder-plus", "Create", "A new, empty repository"),
                            ("log-in", "Clone", "A copy from a URL"),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if action_card(ui, w, icon, title, sub).clicked() {
                                action = Some(i);
                            }
                        }
                    });

                    if let Some(err) = &self.error {
                        ui.add_space(12.0);
                        ui.colored_label(t.danger, err);
                    }
                    if let Some((dest, _)) = &self.cloning {
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!("Cloning into {}…", dest.display()));
                        });
                    }

                    if !self.recent.is_empty() {
                        ui.add_space(30.0);
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.label(
                                RichText::new("Recent")
                                    .font(theme::semibold(16.0))
                                    .color(t.text),
                            );
                            ui.add_space(4.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (i, path) in self.recent.iter().enumerate() {
                                match recent_row(ui, path) {
                                    Some(RecentClick::Open) => open = Some(path.clone()),
                                    Some(RecentClick::Forget) => forget = Some(i),
                                    None => {}
                                }
                            }
                        });
                    }
                });
            });

        match action {
            Some(0) => self.pick_existing(&ctx),
            Some(1) => self.pick_new(&ctx),
            Some(_) => self.start_clone(),
            None => {}
        }
        if let Some(path) = open {
            self.open_repo(&path, &ctx);
        }
        if let Some(i) = forget {
            self.recent.remove(i);
        }
    }

    fn clone_dialog(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.clone_form else {
            return;
        };
        let t = Tokens::get(ctx);
        let frame = egui::Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius_lg)
            .inner_margin(egui::Margin::same(20))
            .shadow(ctx.global_style().visuals.window_shadow);
        let mut submit = false;
        let mut cancel = false;
        let resp = egui::Modal::new(egui::Id::new("clone-dialog"))
            .frame(frame)
            .backdrop_color(egui::Color32::from_black_alpha(110))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(RichText::new("Clone repository").font(theme::semibold(16.0)));
                ui.add_space(10.0);
                ui.label(RichText::new("URL").color(t.text_dim).small());
                let url = crate::icons::field(egui::TextEdit::singleline(&mut form.url)
                        .hint_text("https://github.com/user/repo.git")
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 6)), ui);
                if form.focus {
                    url.request_focus();
                    form.focus = false;
                }
                if url.changed() && !form.name_edited {
                    form.name = git::clone_dir_name(&form.url);
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Into folder").color(t.text_dim).small());
                ui.horizontal(|ui| {
                    crate::icons::field(egui::TextEdit::singleline(&mut form.parent)
                            .desired_width(ui.available_width() - 90.0)
                            .margin(egui::Margin::symmetric(8, 6)), ui);
                    if icons::button(
                        ui,
                        icons::ButtonKind::Neutral,
                        icons::ButtonSpec::new("Browse…").min_width(80.0),
                    )
                    .clicked()
                        && let Some(dir) =
                            rfd::FileDialog::new().set_title("Clone into").pick_folder()
                    {
                        form.parent = dir.display().to_string();
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new("Name").color(t.text_dim).small());
                if crate::icons::field(egui::TextEdit::singleline(&mut form.name)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 6)), ui)
                    .changed()
                {
                    form.name_edited = true;
                }
                let dest = PathBuf::from(form.parent.trim()).join(form.name.trim());
                ui.label(
                    RichText::new(dest.display().to_string())
                        .color(t.text_faint)
                        .small(),
                );
                if form.auth {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("The remote wants to know who you are. Most hosts take a personal access token as the password.")
                            .color(t.text_dim)
                            .small(),
                    );
                    ui.add_space(4.0);
                    crate::icons::field(egui::TextEdit::singleline(&mut form.username)
                            .hint_text("Username")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 6)), ui);
                    crate::icons::field(egui::TextEdit::singleline(&mut form.password)
                            .password(true)
                            .hint_text("Password or token")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 6)), ui);
                }
                if let Some(err) = &form.error {
                    ui.colored_label(t.danger, err);
                }
                ui.add_space(12.0);
                let valid = !form.url.trim().is_empty()
                    && !form.parent.trim().is_empty()
                    && !form.name.trim().is_empty();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    if crate::repo::primary_button(ui, "Clone", valid, 90.0).clicked()
                        || (enter && valid)
                    {
                        submit = true;
                    }
                    if icons::button(
                        ui,
                        icons::ButtonKind::Neutral,
                        icons::ButtonSpec::new("Cancel").dialog(true).min_width(80.0),
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if resp.should_close() {
            cancel = true;
        }

        if submit {
            let dest = PathBuf::from(form.parent.trim()).join(form.name.trim());
            let occupied = dest.exists()
                && std::fs::read_dir(&dest)
                    .map(|mut d| d.next().is_some())
                    .unwrap_or(true);
            if occupied {
                form.error = Some(format!("{} already exists and isn't empty", dest.display()));
                return;
            }
            let url = form.url.trim().to_owned();
            let creds = (form.auth && !form.username.trim().is_empty()).then(|| git::Credentials {
                username: form.username.trim().to_owned(),
                password: form.password.clone(),
            });
            let sign_in = match creds {
                Some(creds) => Some(git::SignIn::Typed(creds)),
                None => gh_account::sign_in(ctx, None, std::iter::once(url.as_str())),
            };
            self.clone_parent = Some(PathBuf::from(form.parent.trim()));
            let (tx, rx) = channel();
            let ctx2 = ctx.clone();
            let dest2 = dest.clone();
            std::thread::spawn(move || {
                let _ = tx.send(git::clone(&url, &dest2, sign_in.as_ref()));
                ctx2.request_repaint();
            });
            self.cloning = Some((dest, rx));
            self.cloning_form = self.clone_form.take();
            self.error = None;
        } else if cancel {
            self.clone_form = None;
        }
    }

    fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.update_rx = None;
        // A failed check (offline…) is tried again next start.
        if let Ok(release) = result {
            self.update_checked = git::now();
            if update::newer(&release.version, update::CURRENT)
                && release.version != self.skipped_version
            {
                self.update = Some(release);
            }
        }
    }

    fn poll_gh_account(&mut self, ctx: &egui::Context) {
        let Some(news) = self.gh_account.poll(ctx) else {
            return;
        };
        for tab in &mut self.tabs {
            let Tab::Repo(r) = tab else { continue };
            // One signed out of gh since it was chosen leaves its repositories to the active one.
            let login = self.gh_logins.get(&r.path);
            let login = login.filter(|l| self.gh_account.has(l)).cloned();
            // Another account may see other pull requests.
            if r.login != login || (news.active_changed && login.is_none()) {
                r.login = login;
                r.github_account_changed(ctx);
            }
        }
        if let Some(e) = news.failed {
            self.toasts.push(Toast {
                text: format!("gh didn't switch accounts: {e}"),
                error: true,
                until: std::time::Instant::now() + std::time::Duration::from_secs(6),
            });
        }
    }

    fn poll_clone(&mut self, ctx: &egui::Context) {
        let Some((dest, rx)) = &self.cloning else {
            return;
        };
        let Ok(result) = rx.try_recv() else { return };
        let dest = dest.clone();
        self.cloning = None;
        match result {
            Ok(()) => {
                // Show it in a start page tab if one is active, otherwise in a new tab.
                self.open_repo(&dest, ctx);
                // The credentials that cloned it also fetch and push in its tab.
                if let Some(form) = self.cloning_form.take().filter(|f| f.auth)
                    && let Some(Tab::Repo(repo)) = self.tabs.get_mut(self.active)
                {
                    repo.set_credentials(git::Credentials {
                        username: form.username.trim().to_owned(),
                        password: form.password,
                    });
                }
            }
            // Back to the form, asking for credentials.
            Err(e) if git::is_auth_error(&e) => match self.cloning_form.take() {
                Some(mut form) => {
                    form.error = Some(if form.auth {
                        "Those credentials were refused.".to_owned()
                    } else {
                        gh_account::advice(ctx, None, form.url.trim(), &e)
                            .unwrap_or_else(|| "This repository needs you to sign in.".to_owned())
                    });
                    form.auth = true;
                    form.password.clear();
                    self.clone_form = Some(form);
                }
                None => self.error = Some(format!("Clone failed: {e}")),
            },
            Err(e) => {
                let form = self.cloning_form.as_ref().filter(|f| !f.auth);
                let advice = form.and_then(|f| gh_account::advice(ctx, None, f.url.trim(), &e));
                self.error = Some(match advice {
                    Some(advice) => format!("Clone failed: {advice}\n{e}"),
                    None => format!("Clone failed: {e}"),
                });
            }
        }
        self.cloning_form = None;
    }

    fn git_missing(&mut self, ui: &mut Ui, err: &str) {
        let t = Tokens::get(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            icons::inline(ui, "circle-alert", 40.0, t.warning);
            ui.add_space(8.0);
            ui.label(RichText::new("Git was not found").font(theme::semibold(24.0)));
            ui.add_space(8.0);
            ui.label("gitcraft uses the git command line. Install git and make sure `git` is on your PATH.");
            ui.add_space(4.0);
            ui.label(RichText::new(err).color(t.text_faint).small());
            ui.add_space(16.0);
            if crate::repo::primary_button(ui, "Check again", true, 140.0).clicked() {
                self.git_version = git::version();
            }
            ui.add_space(8.0);
            ui.hyperlink_to("Download git", "https://git-scm.com/downloads");
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = Tokens::get(&ctx);
        // Settings changed outside the Settings tab (the diff view's options, the column widths
        // dragged in a graph header) live in the context; keep them for saving.
        self.settings = Settings::get(&ctx);

        // eframe shows the window after the first frame; maximize it on the next one.
        if MAXIMIZE_WHEN_SHOWN.load(Ordering::Relaxed) {
            if ctx.cumulative_frame_nr() >= 1 {
                MAXIMIZE_WHEN_SHOWN.store(false, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            } else {
                ctx.request_repaint();
            }
        }

        if let Err(err) = self.git_version.clone() {
            if let Some(layout) = window_controls::layout() {
                egui::Panel::top("window")
                    .frame(egui::Frame::new().fill(t.tab_strip).inner_margin(8))
                    .show(ui, |ui| window_controls::bare_bar(ui, layout));
                window_controls::resize_edges(&ctx);
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(t.dock))
                .show(ui, |ui| self.git_missing(ui, &err));
            return;
        }
        self.poll_clone(&ctx);
        self.poll_update();
        self.poll_gh_account(&ctx);

        // Shortcuts.
        // A focused text field or the terminal keeps these keys for itself.
        let modal_open = self.clone_form.is_some()
            || self.askpass.is_some()
            || self.palette.is_some()
            || self.manual_open
            || ctx.egui_wants_keyboard_input();
        let (new_tab, reopen, close, refresh, focused, palette, manual) = ctx.input(|i| {
            (
                i.modifiers.command && !i.modifiers.shift && i.key_pressed(Key::T),
                i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::T),
                i.modifiers.command && i.key_pressed(Key::W),
                i.key_pressed(Key::F5),
                i.focused,
                i.modifiers.command && i.key_pressed(Key::P),
                i.key_pressed(Key::F1),
            )
        });
        if manual && self.clone_form.is_none() && self.palette.is_none() {
            self.manual_open = !self.manual_open;
        }
        if palette && self.clone_form.is_none() {
            if self.palette.is_some() {
                self.palette = None;
            } else {
                self.open_palette(String::new());
            }
        }
        if new_tab && !modal_open {
            self.new_tab();
        }
        if reopen && !modal_open {
            self.reopen_tab(&ctx);
        }
        if close && !modal_open {
            self.close_tab(self.active);
        }
        // Coming back to the window (e.g. after using git elsewhere) refreshes the open repo.
        let regained = focused && !self.was_focused;
        self.was_focused = focused;
        if regained {
            self.gh_account.refresh(&ctx);
        }
        if let Some(Tab::Repo(r)) = self.tabs.get_mut(self.active)
            && ((refresh && !modal_open) || regained)
        {
            r.reload(&ctx);
        }

        // Background repos still need their results drained.
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            if let Tab::Repo(r) = tab
                && i != self.active
            {
                r.poll(&ctx);
            }
        }

        egui::Panel::top("tabs")
            .frame(
                egui::Frame::new()
                    .fill(t.tab_strip)
                    .inner_margin(egui::Margin {
                        left: 6,
                        right: 6,
                        top: 0,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| self.tab_strip(ui));

        let active = self.active;
        // What the tab asked for while painting, taken out before acting on it.
        let mut palette_request = None;
        let mut open_request = None;
        match self.tabs.get_mut(active) {
            Some(Tab::Repo(repo)) => {
                repo.keys_blocked = self.palette.is_some()
                    || self.manual_open
                    || self.clone_form.is_some()
                    || self.askpass.is_some();
                repo.ui(ui);
                // The toolbar's branch button asked for the palette, prefilled.
                palette_request = repo.palette_request.take();
                // A worktree asked to be opened in its own tab.
                open_request = repo.open_request.take();
            }
            Some(Tab::Settings) => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(t.dock))
                    .show(ui, |ui| self.settings_page(ui));
            }
            _ => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(t.dock))
                    .show(ui, |ui| self.home(ui));
            }
        }
        if let Some(query) = palette_request {
            self.open_palette(query);
        }
        if let Some(path) = open_request {
            let login = match self.tabs.get(self.active) {
                Some(Tab::Repo(repo)) => repo.login.clone(),
                _ => None,
            };
            let open = self.tabs.len();
            self.open_repo(&path, &ctx);
            // A worktree goes with its repository's account unless it has another.
            if let Some(Tab::Repo(opened)) = self.tabs.get(self.active)
                && self.tabs.len() > open
                && login.is_some()
                && !self.gh_logins.contains_key(&opened.path)
            {
                self.set_login(login, &ctx);
            }
        }
        self.clone_dialog(&ctx);
        self.palette_ui(&ctx);
        self.manual_ui(&ctx);
        self.askpass_ui(&ctx);

        // Long operations that ended: a toast, and a desktop notification when away.
        for tab in &mut self.tabs {
            if let Tab::Repo(r) = tab
                && let Some((text, error)) = r.finished.take()
            {
                if !focused && self.settings.notifications {
                    notify(&text);
                }
                self.toasts.push(Toast {
                    text,
                    error,
                    until: std::time::Instant::now() + std::time::Duration::from_secs(6),
                });
            }
        }
        self.toasts_ui(&ctx);
        if window_controls::layout().is_some() {
            window_controls::resize_edges(&ctx);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // Each open repository's graph filter; one emptied is forgotten.
        for tab in &self.tabs {
            if let Tab::Repo(r) = tab {
                if r.graph_filter.is_active() {
                    self.branch_filters
                        .insert(r.path.clone(), r.graph_filter.clone());
                } else {
                    self.branch_filters.remove(&r.path);
                }
            }
        }
        let open: Vec<PathBuf> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Repo(r) => Some(r.path.clone()),
                Tab::Home | Tab::Settings => None,
            })
            .collect();
        // Index of the active tab among the saved (repo) tabs.
        let active = self
            .tabs
            .iter()
            .take(self.active + 1)
            .filter(|t| matches!(t, Tab::Repo(_)))
            .count()
            .saturating_sub(1);
        let saved = Saved {
            open,
            active,
            recent: self.recent.clone(),
            theme: self.theme,
            clone_parent: self.clone_parent.clone(),
            settings: self.settings.clone(),
            update_checked: self.update_checked,
            skipped_version: self.skipped_version.clone(),
            tab_looks: self.tab_looks.clone(),
            branch_filters: self.branch_filters.clone(),
            gh_logins: self.gh_logins.clone(),
        };
        eframe::set_value(storage, eframe::APP_KEY, &saved);
    }
}

/// The window and taskbar icon (the `.exe` gets the same picture from `build.rs`).
pub fn window_icon() -> egui::IconData {
    // On macOS this is the Dock's icon too, which Apple's grid draws with a margin around it.
    #[cfg(target_os = "macos")]
    let png: &[u8] = include_bytes!("../assets/app-icon/gitcraft-macos-1024.png");
    #[cfg(not(target_os = "macos"))]
    let png: &[u8] = include_bytes!("../assets/app-icon/gitcraft-256.png");
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
}

/// A large clickable card on the start page.
/// The icon sits in an `accent` tile over the title and a one-line description, all from one
/// left edge; the tile is the only colour, so the three cards read as equals.
fn action_card(ui: &mut Ui, width: f32, icon: &str, title: &str, subtitle: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 116.0), Sense::click());
    let radius = CornerRadius::same(t.radius_lg as u8);
    icons::control_shadow(ui, rect, radius);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, radius, t.card);
    if resp.hovered() {
        p.rect_filled(rect, radius, t.hover);
    }
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, t.separator),
        egui::StrokeKind::Inside,
    );
    // Everything hangs from one left edge, 16 in: tile, title, subtitle.
    let left = rect.left() + 16.0;
    let tile = Rect::from_min_size(pos2(left, rect.top() + 16.0), vec2(36.0, 36.0));
    p.rect_filled(tile, 8.0, icons::faded(t.accent, 0.12));
    icons::paint(ui, tile, icon, 18.0, t.accent_ink);
    p.text(
        pos2(left, rect.top() + 72.0),
        Align2::LEFT_CENTER,
        title,
        theme::medium(13.0),
        t.text,
    );
    p.text(
        pos2(left, rect.top() + 92.0),
        Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(12.0),
        t.text_faint,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

enum RecentClick {
    Open,
    Forget,
}

fn recent_row(ui: &mut Ui, path: &Path) -> Option<RecentClick> {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, t.radius, t.hover);
    }
    let y = rect.center().y;
    icons::paint(
        ui,
        Rect::from_center_size(pos2(rect.left() + 20.0, y), vec2(18.0, 18.0)),
        "folder-git-2",
        16.0,
        t.icon,
    );
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Leave room for the remove button; long paths are cut at the row's edge.
    let p = ui.painter_at(rect.with_max_x(rect.right() - 36.0));
    p.text(
        pos2(rect.left() + 40.0, y - 8.0),
        Align2::LEFT_CENTER,
        name,
        theme::medium(13.0),
        t.text,
    );
    p.text(
        pos2(rect.left() + 40.0, y + 8.0),
        Align2::LEFT_CENTER,
        path.display().to_string(),
        egui::FontId::proportional(11.0),
        t.text_faint,
    );
    let mut forget = false;
    if hovered || ui.rect_contains_pointer(rect) {
        let x_rect = Rect::from_center_size(pos2(rect.right() - 18.0, y), vec2(20.0, 20.0));
        let x = ui
            .interact(x_rect, resp.id.with("forget"), Sense::click())
            .on_hover_text("Remove from list");
        if x.hovered() {
            ui.painter().rect_filled(x_rect, t.radius_sm, t.pressed);
        }
        icons::paint(ui, x_rect, "x", 12.0, t.text_faint);
        forget = x.clicked();
    }
    if forget {
        Some(RecentClick::Forget)
    } else if resp.clicked() {
        Some(RecentClick::Open)
    } else {
        None
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// `canonicalize` on Windows returns `\\?\C:\…`; show and store the familiar form.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

impl App {
    fn open_palette(&mut self, query: String) {
        self.palette = Some(Palette {
            query,
            selected: 0,
            focus: true,
        });
    }

    /// Every palette entry: (label, hint, what it runs).
    fn palette_entries(&self) -> Vec<(String, String, Entry)> {
        let mut list = vec![
            (
                "New tab".to_owned(),
                "Ctrl+T".to_owned(),
                Entry::App(AppCommand::NewTab),
            ),
            (
                "Reopen closed tab".to_owned(),
                "Ctrl+Shift+T".to_owned(),
                Entry::App(AppCommand::ReopenTab),
            ),
            (
                "Open repository…".to_owned(),
                "app".to_owned(),
                Entry::App(AppCommand::Open),
            ),
            (
                "Create repository…".to_owned(),
                "app".to_owned(),
                Entry::App(AppCommand::Create),
            ),
            (
                "Clone repository…".to_owned(),
                "app".to_owned(),
                Entry::App(AppCommand::Clone),
            ),
            (
                "Settings".to_owned(),
                "app".to_owned(),
                Entry::App(AppCommand::Settings),
            ),
            (
                "Manual and keyboard shortcuts".to_owned(),
                "F1".to_owned(),
                Entry::App(AppCommand::Manual),
            ),
        ];
        for kind in ThemeKind::ALL {
            list.push((
                format!("Theme: {}", kind.label()),
                "theme".to_owned(),
                Entry::App(AppCommand::Theme(kind)),
            ));
        }
        if let Some(Tab::Repo(repo)) = self.tabs.get(self.active) {
            for (i, (label, hint, _)) in repo.palette_items().into_iter().enumerate() {
                list.push((label, hint, Entry::Repo(i)));
            }
        }
        list
    }

    fn run_entry(&mut self, entry: Entry, ctx: &egui::Context) {
        match entry {
            Entry::App(AppCommand::NewTab) => self.new_tab(),
            Entry::App(AppCommand::ReopenTab) => self.reopen_tab(ctx),
            Entry::App(AppCommand::Open) => self.pick_existing(ctx),
            Entry::App(AppCommand::Create) => self.pick_new(ctx),
            Entry::App(AppCommand::Clone) => self.start_clone(),
            Entry::App(AppCommand::Settings) => self.open_settings(),
            Entry::App(AppCommand::Manual) => self.manual_open = true,
            Entry::App(AppCommand::Theme(kind)) => self.set_theme(ctx, kind),
            Entry::Repo(i) => {
                if let Some(Tab::Repo(repo)) = self.tabs.get_mut(self.active)
                    && let Some((_, _, action)) = repo.palette_items().into_iter().nth(i)
                {
                    repo.queue(action);
                    ctx.request_repaint();
                }
            }
        }
    }

    fn palette_ui(&mut self, ctx: &egui::Context) {
        if self.palette.is_none() {
            return;
        }
        let t = Tokens::get(ctx);
        let entries = self.palette_entries();
        let Some(palette) = &mut self.palette else {
            return;
        };
        let query = palette.query.to_lowercase();
        let shown = palette_order(&entries, &query);
        palette.selected = palette.selected.min(shown.len().saturating_sub(1));
        let (up, down, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        if down {
            palette.selected = (palette.selected + 1).min(shown.len().saturating_sub(1));
        }
        if up {
            palette.selected = palette.selected.saturating_sub(1);
        }
        let mut run = None;
        let mut close = esc;
        let frame = egui::Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius_lg)
            .inner_margin(egui::Margin::symmetric(8, 8))
            .shadow(ctx.global_style().visuals.window_shadow);
        let area = egui::Area::new(egui::Id::new("palette"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 70.0));
        let resp = area.show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(640.0);
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut palette.query)
                        .hint_text("Type a command or a branch…")
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::symmetric(8, 8))
                        .font(theme::medium(14.0)),
                );
                if std::mem::take(&mut palette.focus) {
                    edit.request_focus();
                }
                if edit.changed() {
                    palette.selected = 0;
                }
                // One separator under the input; the rows below belong to the panel.
                ui.add(egui::Separator::default());
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    // Without it the list collapses to a row or two: the popup sizes itself
                    // to its content, and the list to the popup.
                    .min_scrolled_height(380.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let mut last_group: Option<&'static str> = None;
                        for (k, &i) in shown.iter().enumerate() {
                            let (label, hint, _) = &entries[i];
                            if let Some(group) = palette_group(&entries[i])
                                && last_group != Some(group)
                            {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(group)
                                            .color(t.text_faint)
                                            .font(theme::medium(12.0)),
                                    );
                                });
                                ui.add_space(2.0);
                                last_group = Some(group);
                            }
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 32.0),
                                Sense::click(),
                            );
                            if k == palette.selected {
                                ui.painter().rect_filled(rect, t.radius, t.row_selected);
                                if up || down {
                                    ui.scroll_to_rect(rect, None);
                                }
                            } else if r.hovered() {
                                ui.painter().rect_filled(rect, t.radius, t.hover);
                            }
                            ui.painter().text(
                                pos2(rect.left() + 10.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                egui::FontId::proportional(13.0),
                                t.text,
                            );
                            ui.painter().text(
                                pos2(rect.right() - 10.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                hint,
                                egui::FontId::proportional(11.0),
                                t.text_faint,
                            );
                            if r.clicked() {
                                run = Some(i);
                            }
                        }
                        if shown.is_empty() {
                            ui.label(RichText::new("Nothing matches").color(t.text_faint));
                        }
                    });
            });
        });
        if enter && let Some(&i) = shown.get(palette.selected) {
            run = Some(i);
        }
        if resp.response.clicked_elsewhere()
            && ctx.input(|i| i.pointer.any_pressed())
            && run.is_none()
        {
            close = true;
        }
        if close || run.is_some() {
            self.palette = None;
        }
        if let Some(i) = run
            && let Some((_, _, entry)) = entries.into_iter().nth(i)
        {
            self.run_entry(entry, ctx);
        }
    }

    /// Focuses the settings tab, opening it after the others when there is none.
    fn open_settings(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| matches!(t, Tab::Settings)) {
            self.active = i;
        } else {
            self.tabs.push(Tab::Settings);
            self.active = self.tabs.len() - 1;
        }
    }

    /// The settings tab: the form in a centred column, scrolling as a whole.
    fn settings_page(&mut self, ui: &mut Ui) {
        const WIDTH: f32 = 760.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let side = ((ui.available_width() - WIDTH) / 2.0).max(24.0);
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(WIDTH.min(ui.available_width() - 24.0));
                        ui.add_space(32.0);
                        let before = self.settings.clone();
                        if self.settings.ui(ui) {
                            self.settings.set(ui.ctx());
                            if self.settings.theme != before.theme
                                || self.settings.imported_themes != before.imported_themes
                            {
                                self.apply_theme(ui.ctx());
                            }
                        }
                        ui.add_space(32.0);
                    });
                });
            });
    }

    /// ssh asking for a password or passphrase, or whether to trust a host it hasn't seen.
    fn askpass_ui(&mut self, ctx: &egui::Context) {
        if self.askpass.is_none() {
            self.askpass = askpass::take().map(|r| (r, String::new()));
        }
        let Some((request, typed)) = &mut self.askpass else {
            return;
        };
        let t = Tokens::get(ctx);
        let frame = egui::Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius_lg)
            .inner_margin(egui::Margin::same(20))
            .shadow(ctx.global_style().visuals.window_shadow);
        let confirm = request.is_confirmation();
        let mut answer: Option<Option<String>> = None;
        let resp = egui::Modal::new(egui::Id::new("askpass"))
            .frame(frame)
            .backdrop_color(egui::Color32::from_black_alpha(110))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.horizontal(|ui| {
                    icons::inline(ui, "server", 16.0, t.icon);
                    let title = if confirm {
                        "Trust this host?"
                    } else if request.prompt.to_lowercase().contains("passphrase") {
                        "SSH asks for your key's passphrase"
                    } else {
                        "SSH asks for a password"
                    };
                    ui.label(RichText::new(title).font(theme::semibold(16.0)));
                });
                ui.add_space(8.0);
                ui.label(RichText::new(&request.prompt).color(t.text_dim));
                ui.add_space(10.0);
                if !confirm {
                    let field = crate::icons::field(
                        egui::TextEdit::singleline(typed)
                            .password(true)
                            .desired_width(f32::INFINITY),
                        ui,
                    );
                    if !field.has_focus() {
                        field.request_focus();
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        answer = Some(Some(typed.clone()));
                    }
                    ui.add_space(10.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = if confirm { "Trust and connect" } else { "OK" };
                    if icons::button(
                        ui,
                        icons::ButtonKind::Primary,
                        icons::ButtonSpec::new(ok).dialog(true).min_width(90.0),
                    )
                    .clicked()
                    {
                        answer = Some(Some(if confirm {
                            "yes".to_owned()
                        } else {
                            typed.clone()
                        }));
                    }
                    if icons::button(
                        ui,
                        icons::ButtonKind::Neutral,
                        icons::ButtonSpec::new("Cancel")
                            .dialog(true)
                            .min_width(80.0),
                    )
                    .clicked()
                    {
                        answer = Some(None);
                    }
                });
            });
        if resp.should_close() && answer.is_none() {
            answer = Some(None);
        }
        if let Some(answer) = answer
            && let Some((request, _)) = self.askpass.take()
        {
            request.answer(answer);
        }
    }

    fn manual_ui(&mut self, ctx: &egui::Context) {
        if !self.manual_open {
            return;
        }
        let t = Tokens::get(ctx);
        let frame = egui::Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius_lg)
            .inner_margin(egui::Margin::same(20))
            .shadow(ctx.global_style().visuals.window_shadow);
        let mut close = false;
        let resp = egui::Modal::new(egui::Id::new("manual"))
            .frame(frame)
            .backdrop_color(egui::Color32::from_black_alpha(110))
            .show(ctx, |ui| {
                ui.set_width(640.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Manual").font(theme::semibold(16.0)));
                    ui.label(
                        RichText::new(format!("gitcraft {}", update::CURRENT)).color(t.text_faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::small_button(ui, "x", "Close (Esc)").clicked() {
                            close = true;
                        }
                    });
                });
                let max = (ctx.content_rect().height() - 140.0).max(240.0);
                egui::ScrollArea::vertical()
                    .max_height(max)
                    .min_scrolled_height(max)
                    .show(ui, crate::manual::ui);
            });
        if close || resp.should_close() {
            self.manual_open = false;
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let t = Tokens::get(ctx);
        egui::Area::new(egui::Id::new("toasts"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0))
            .show(ctx, |ui| {
                for toast in &self.toasts {
                    egui::Frame::new()
                        .fill(t.card)
                        .stroke(Stroke::new(1.0, t.field_border))
                        .corner_radius(t.radius)
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .shadow(ctx.global_style().visuals.popup_shadow)
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.horizontal(|ui| {
                                let icon = if toast.error { "circle-alert" } else { "check" };
                                icons::inline(
                                    ui,
                                    icon,
                                    16.0,
                                    if toast.error { t.danger } else { t.success },
                                );
                                ui.add(egui::Label::new(&toast.text).wrap());
                            });
                        });
                    ui.add_space(6.0);
                }
            });
    }
}

/// `needle`'s characters appear in `haystack` in order ("cmain" → "Check out main").
fn fuzzy(haystack: &str, needle: &str) -> bool {
    let mut chars = haystack.chars();
    needle
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|n| chars.any(|h| h == n))
}

/// The palette's group label for an entry, in display order: Repository, Branches,
/// Compare and merge, App. `None` for entries that belong to no group (the app's own).
fn palette_group(entry: &(String, String, Entry)) -> Option<&'static str> {
    match &entry.2 {
        Entry::App(_) => Some("App"),
        Entry::Repo(_) => {
            let label = entry.0.as_str();
            if label.starts_with("Check out")
                || label.starts_with("Create branch")
                || label.starts_with("Create tag")
            {
                Some("Branches")
            } else if label.contains("Compare")
                || label.contains("Merge")
                || label.contains("Rebase")
                || label.starts_with("Changes")
            {
                Some("Compare and merge")
            } else {
                Some("Repository")
            }
        }
    }
}

/// The entries matching `query`, group by group: Repository, Branches, Compare and merge, App.
/// A group with an entry that contains the query as typed goes before those that only match
/// it loosely, and so does the entry in its group.
fn palette_order(entries: &[(String, String, Entry)], query: &str) -> Vec<usize> {
    const GROUPS: [&str; 4] = ["Repository", "Branches", "Compare and merge", "App"];
    let rank = |i: usize| {
        palette_group(&entries[i])
            .and_then(|g| GROUPS.iter().position(|x| *x == g))
            .unwrap_or(GROUPS.len())
    };
    let exact = |i: usize| entries[i].0.to_lowercase().contains(query);
    let mut shown: Vec<usize> = (0..entries.len())
        .filter(|&i| fuzzy(&entries[i].0.to_lowercase(), query))
        .collect();
    let mut close = [false; GROUPS.len() + 1];
    for &i in &shown {
        close[rank(i)] |= exact(i);
    }
    shown.sort_by_key(|&i| (!close[rank(i)], rank(i), !exact(i)));
    shown.truncate(60);
    shown
}

/// A desktop notification, on its own thread (it can take a moment to show).
fn notify(text: &str) {
    let text = text.to_owned();
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new()
            .appname("gitcraft")
            .summary("gitcraft")
            .body(&text)
            .show();
    });
}

#[cfg(test)]
mod tests {
    use super::{AppCommand, Entry, Saved, fuzzy, palette_group, palette_order, window_icon};
    use crate::tab_look::{TabColor, TabLook};

    /// A storage that keeps strings in memory, as eframe's own does on disk.
    #[derive(Default)]
    struct Memory(std::collections::HashMap<String, String>);

    impl eframe::Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn what_tabs_were_given_survives_a_restart() {
        let look = TabLook {
            icon: Some("rocket".to_owned()),
            color: TabColor::Purple,
        };
        let mut saved = Saved::default();
        saved.tab_looks.insert("C:/code/app".into(), look.clone());
        let login = crate::forge::Login {
            host: "github.com".to_owned(),
            login: "ana".to_owned(),
        };
        saved.gh_logins.insert("C:/code/app".into(), login.clone());
        let mut storage = Memory::default();
        eframe::set_value(&mut storage, eframe::APP_KEY, &saved);
        let back: Option<Saved> = eframe::get_value(&storage, eframe::APP_KEY);
        let path = std::path::Path::new("C:/code/app");
        assert!(back.is_some_and(|b| {
            b.tab_looks.get(path) == Some(&look) && b.gh_logins.get(path) == Some(&login)
        }));
    }

    #[test]
    fn window_icon_decodes() {
        let icon = window_icon();
        // macOS gets the 1024 px picture drawn in Apple's grid.
        let size = if cfg!(target_os = "macos") { 1024 } else { 256 };
        assert_eq!((icon.width, icon.height), (size, size));
        assert!(
            icon.rgba.chunks(4).any(|p| p[3] > 0),
            "the icon isn't blank"
        );
    }

    #[test]
    fn fuzzy_matching() {
        assert!(fuzzy("check out main", "cmain"));
        assert!(fuzzy("check out main", "co main"));
        assert!(!fuzzy("fetch", "push"));
        assert!(fuzzy("anything", ""));
    }

    #[test]
    fn palette_keeps_groups_together_and_puts_what_was_typed_first() {
        let app = |label: &str| {
            (
                label.to_owned(),
                String::new(),
                Entry::App(AppCommand::NewTab),
            )
        };
        let repo = |label: &str| (label.to_owned(), String::new(), Entry::Repo(0));
        let entries = [
            app("New tab"),
            app("Settings"),
            repo("Stage everything in this repo, get going"),
            repo("Check out main"),
        ];
        assert_eq!(palette_order(&entries, ""), vec![2, 3, 0, 1]);
        assert_eq!(palette_order(&entries, "settings").first(), Some(&1));
    }

    #[test]
    fn palette_groups_in_display_order() {
        let repo = |label: &str| (label.to_owned(), "hint".to_owned(), Entry::Repo(0));
        assert_eq!(palette_group(&repo("Fetch")), Some("Repository"));
        assert_eq!(palette_group(&repo("Check out main")), Some("Branches"));
        assert_eq!(palette_group(&repo("Create tag")), Some("Branches"));
        assert_eq!(
            palette_group(&repo("Compare main with feature")),
            Some("Compare and merge")
        );
        assert_eq!(
            palette_group(&repo("Merge feature into main")),
            Some("Compare and merge")
        );
        assert_eq!(
            palette_group(&(
                "New tab".to_owned(),
                String::new(),
                Entry::App(AppCommand::NewTab)
            )),
            Some("App")
        );
    }
}
