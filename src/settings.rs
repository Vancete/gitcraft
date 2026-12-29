//! User settings: stored with the app state, readable from anywhere through the egui context.

use egui::{RichText, Ui};
use serde::{Deserialize, Serialize};

use crate::code_theme::SyntaxStyle;
use crate::form;
use crate::icons;
use crate::repo::widgets::{SliderUnit, slider};
use crate::theme::{self, Tokens};
use crate::vscode;

/// The room a switch needs in its row.
const SWITCH: f32 = 40.0;

/// The code each theme is shown with.
const SAMPLE: &str = "/// Opens the server on `port`.
pub fn listen(port: u16) -> Result<Server> {
    let addr = format!(\"0.0.0.0:{port}\");
    let socket = TcpListener::bind(&addr)?;
    log!(\"listening on {}\", addr); // ok
    Ok(Server { socket, open: true })
}";

/// A name and email to commit with, applied per repository.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub label: String,
    pub name: String,
    pub email: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Interface zoom (1.0 = 100 %).
    pub ui_scale: f32,
    pub terminal_font: f32,
    /// Program of the default shell; empty = the platform's default.
    pub shell: String,
    /// Width of the branch/tag column of the graph.
    pub refs_width: f32,
    /// Width of the graph column; 0 = fit the lanes of the repository.
    pub graph_width: f32,
    /// Widths of the author, when, date and hash columns (dragged in the graph header).
    pub author_width: f32,
    pub when_width: f32,
    pub date_width: f32,
    pub hash_width: f32,
    /// The column bar dragged last: that column keeps its width while the others make room.
    pub last_resized: Option<crate::repo::columns::Bar>,
    /// How far that bar was pulled past its column's minimum, shrinking the columns right of it.
    pub column_push: f32,
    pub show_author: bool,
    /// How long ago each commit was made ("3 hours ago").
    pub show_when: bool,
    /// An absolute date column.
    pub show_date: bool,
    pub show_hash: bool,
    /// Diffs side by side rather than unified.
    pub diff_split: bool,
    /// Diffs show the whole file, not just the lines around the changes.
    pub diff_whole_file: bool,
    /// A commit's files in a tree of their folders rather than a list of paths.
    pub files_as_tree: bool,
    /// The Uncommitted changes row stays on top while the history scrolls.
    pub pin_changes: bool,
    /// Every other row of the graph a shade darker.
    pub zebra_rows: bool,
    /// Branches in the left pane grouped into folders by the `/` in their names.
    pub branch_folders: bool,
    /// Background fetch interval in minutes; 0 turns it off.
    pub auto_fetch_minutes: u32,
    /// Git signs in to GitHub over HTTPS as the account of `gh`, not with its own helper.
    pub gh_sign_in: bool,
    /// Load avatars: GitHub / GitLab accounts on repositories hosted there, Gravatar otherwise.
    pub avatars: bool,
    /// Command that opens a folder or file in the user's editor.
    pub editor: String,
    /// Desktop notifications when a long operation ends while the window is in the background.
    pub notifications: bool,
    /// Ask GitHub every 12 hours whether a newer release exists.
    pub check_updates: bool,
    /// The theme code is coloured with in diffs and blame.
    pub theme: CodeTheme,
    /// VS Code colour themes imported into the settings.
    pub imported_themes: Vec<vscode::ThemeInfo>,
    pub profiles: Vec<Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            terminal_font: 12.5,
            shell: String::new(),
            refs_width: 270.0,
            graph_width: 0.0,
            author_width: 150.0,
            when_width: 100.0,
            date_width: 118.0,
            hash_width: 70.0,
            last_resized: None,
            column_push: 0.0,
            show_author: true,
            show_when: true,
            show_date: false,
            show_hash: false,
            diff_split: false,
            diff_whole_file: false,
            files_as_tree: false,
            pin_changes: true,
            zebra_rows: false,
            branch_folders: true,
            auto_fetch_minutes: 10,
            gh_sign_in: true,
            avatars: true,
            editor: "code".to_owned(),
            notifications: true,
            check_updates: true,
            theme: CodeTheme::default(),
            imported_themes: Vec::new(),
            profiles: Vec::new(),
        }
    }
}

/// The code's theme: one of gitcraft's own, or a VS Code colour theme imported, which also
/// colours the rest of the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CodeTheme {
    Builtin(SyntaxStyle),
    VsCode(String),
}

impl Default for CodeTheme {
    fn default() -> Self {
        CodeTheme::Builtin(SyntaxStyle::default())
    }
}

fn id() -> egui::Id {
    egui::Id::new("gitcraft-settings")
}

impl Settings {
    pub fn get(ctx: &egui::Context) -> Settings {
        ctx.data(|d| d.get_temp::<Settings>(id()))
            .unwrap_or_default()
    }

    pub fn set(&self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(id(), self.clone()));
        ctx.set_zoom_factor(self.ui_scale.clamp(0.7, 2.0));
    }

    /// The imported VS Code theme chosen, if one is.
    pub fn vscode_theme(&self) -> Option<&vscode::ThemeInfo> {
        match &self.theme {
            CodeTheme::VsCode(name) => self.imported_themes.iter().find(|t| t.name == *name),
            CodeTheme::Builtin(_) => None,
        }
    }

    /// The settings form, in six tabs. The open tab is kept for the session only.
    /// Returns true when something changed.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let before = self.clone();
        let tab_id = ui.id().with("settings-tab");
        let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
        form::tabs(
            ui,
            &[
                ("settings", "General"),
                ("git-merge", "Graph"),
                ("palette", "Themes"),
                ("git-branch", "Git"),
                ("square-terminal", "Terminal"),
                ("user-round", "Identities"),
            ],
            &mut tab,
        );
        ui.data_mut(|d| d.insert_temp(tab_id, tab));
        ui.add_space(24.0);
        match tab {
            0 => self.general(ui),
            1 => self.graph(ui),
            2 => self.themes_page(ui),
            3 => self.git(ui),
            4 => self.terminal(ui),
            _ => self.identities(ui),
        }
        *self != before
    }

    fn general(&mut self, ui: &mut Ui) {
        form::page_header(
            ui,
            "settings",
            "General",
            "How gitcraft looks and what it tells you.",
        );
        let about = "The size of the interface and the pictures beside commits.";
        form::card(ui, "eye", "Display", about, |ui| {
            form::row(
                ui,
                "Zoom",
                "Scales everything in the window.",
                340.0,
                |ui| self.zoom(ui),
            );
            let about = "Load account pictures from GitHub, GitLab or Gravatar.";
            form::row(ui, "Avatars", about, SWITCH, |ui| {
                icons::switch(ui, &mut self.avatars, true).on_hover_text(
                    "On a GitHub repository, its commit list says which account each author \
                     is; on GitLab, the host is asked by email. Other authors: an MD5 hash of \
                     the email goes to gravatar.com. Cached on disk.",
                );
            });
        });
        let about = "What gitcraft lets you know about, and when.";
        form::card(ui, "circle-alert", "Notices", about, |ui| {
            let about = "Tell me when a long operation ends in the background.";
            form::row(ui, "Notifications", about, SWITCH, |ui| {
                icons::switch(ui, &mut self.notifications, true);
            });
            let about = "Check GitHub for a new version every 12 hours.";
            form::row(ui, "Updates", about, SWITCH, |ui| {
                icons::switch(ui, &mut self.check_updates, true);
            });
        });
        let Some(appimage) = crate::desktop_entry::appimage() else {
            return;
        };
        form::card(
            ui,
            "laptop",
            "System",
            "How gitcraft sits on this computer.",
            |ui| {
                let about = "Starts this AppImage, and follows it when you replace it.";
                form::row(ui, "Applications menu", about, 160.0, |ui| {
                    let installed = crate::desktop_entry::installed();
                    let label = if installed {
                        "Remove gitcraft"
                    } else {
                        "Add gitcraft"
                    };
                    if icons::button(
                        ui,
                        icons::ButtonKind::Neutral,
                        icons::ButtonSpec::new(label),
                    )
                    .clicked()
                    {
                        let _ = if installed {
                            crate::desktop_entry::uninstall()
                        } else {
                            crate::desktop_entry::install(&appimage)
                        };
                    }
                });
            },
        );
    }

    fn graph(&mut self, ui: &mut Ui) {
        form::page_header(
            ui,
            "git-merge",
            "Graph",
            "What the commit history shows, and how.",
        );
        let about = "The details beside each commit.";
        form::card(ui, "columns-2", "Columns", about, |ui| {
            for (name, about, on) in [
                ("Author", "Who wrote the commit.", &mut self.show_author),
                ("When", "How long ago it was made.", &mut self.show_when),
                ("Date", "The day it was made.", &mut self.show_date),
                ("Hash", "The commit's short id.", &mut self.show_hash),
            ] {
                form::row(ui, name, about, SWITCH, |ui| {
                    icons::switch(ui, on, true);
                });
            }
            let about = "Room for branch and tag names, left of the graph.";
            form::row(ui, "Branch column width", about, 240.0, |ui| {
                slider(
                    ui,
                    &mut self.refs_width,
                    150.0..=2000.0,
                    10.0,
                    SliderUnit::Suffix(" px"),
                );
            });
        });
        form::card(
            ui,
            "rows-2",
            "Rows",
            "How the list of commits behaves.",
            |ui| {
                let about = "Keep the Uncommitted changes row on top while scrolling.";
                form::row(ui, "Pin uncommitted changes", about, SWITCH, |ui| {
                    icons::switch(ui, &mut self.pin_changes, true);
                });
                let about = "Make every other row a shade darker.";
                form::row(ui, "Shade alternate rows", about, SWITCH, |ui| {
                    icons::switch(ui, &mut self.zebra_rows, true);
                });
            },
        );
        form::card(
            ui,
            "git-branch",
            "Branches",
            "How the sidebar lists them.",
            |ui| {
                let about = "Group branches into folders by the / in their names.";
                form::row(ui, "Branch folders", about, SWITCH, |ui| {
                    icons::switch(ui, &mut self.branch_folders, true);
                });
            },
        );
    }

    fn themes_page(&mut self, ui: &mut Ui) {
        form::page_header(
            ui,
            "palette",
            "Themes",
            "The colours of code, and of the window.",
        );
        let about = "Used in diffs and files. Light and dark follow the window.";
        form::card(ui, "code", "Code theme", about, |ui| {
            self.themes(ui);
            ui.add_space(12.0);
        });
    }

    fn git(&mut self, ui: &mut Ui) {
        form::page_header(
            ui,
            "git-branch",
            "Git",
            "How gitcraft talks to remotes and other apps.",
        );
        let about = "Fetching and signing in.";
        form::card(ui, "cloud-download", "Remotes", about, |ui| {
            let about = "Minutes between fetches. 0 turns it off.";
            form::row(ui, "Fetch in the background", about, 100.0, |ui| {
                ui.add(
                    egui::DragValue::new(&mut self.auto_fetch_minutes)
                        .range(0..=240)
                        .suffix(" min"),
                );
            });
            let about = "Push, pull and clone as the account of gh.";
            form::row(ui, "GitHub", about, SWITCH, |ui| {
                icons::switch(ui, &mut self.gh_sign_in, true).on_hover_text(
                    "The one at the top right, over HTTPS. Turned off, git signs in on its \
                     own (Git Credential Manager…). A user in a remote's URL goes first; \
                     ssh is as ever.",
                );
            });
        });
        form::card(ui, "code", "Editor", "Where files open.", |ui| {
            let about = "Run with a folder or file path, such as code, subl or idea.";
            form::row(ui, "Editor command", about, 220.0, |ui| {
                icons::input(ui, &mut self.editor, "code", 220.0);
            });
        });
    }

    fn terminal(&mut self, ui: &mut Ui) {
        let shells = crate::terminal::available_shells();
        form::page_header(
            ui,
            "square-terminal",
            "Terminal",
            "The terminal under each repository.",
        );
        let about = "What new terminals start with.";
        form::card(ui, "square-terminal", "Shell and text", about, |ui| {
            let about = "The program a new terminal runs.";
            form::row(ui, "Default shell", about, 240.0, |ui| {
                let current = shells
                    .iter()
                    .find(|s| s.program == self.shell)
                    .map(|s| s.label.clone())
                    .unwrap_or_else(|| "System default".to_owned());
                egui::ComboBox::from_id_salt("settings-shell")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.shell, String::new(), "System default");
                        for s in &shells {
                            ui.selectable_value(&mut self.shell, s.program.clone(), &s.label);
                        }
                    });
            });
            form::row(ui, "Font size", "The size of terminal text.", 240.0, |ui| {
                slider(
                    ui,
                    &mut self.terminal_font,
                    9.0..=20.0,
                    0.5,
                    SliderUnit::Suffix(" pt"),
                );
            });
        });
    }

    fn identities(&mut self, ui: &mut Ui) {
        form::page_header(
            ui,
            "user-round",
            "Identities",
            "The names you commit under.",
        );
        let about = "Pick one for a repository from its commit box.";
        form::card(ui, "user-round", "Saved identities", about, |ui| {
            let mut remove = None;
            for (i, p) in self.profiles.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    icons::input(ui, &mut p.label, "Work", 120.0);
                    icons::input(ui, &mut p.name, "Name", 220.0);
                    let rest = ui.available_width() - 36.0;
                    icons::input(ui, &mut p.email, "email@example.com", rest);
                    if icons::ghost_icon(ui, "x", "Remove", false, true).clicked() {
                        remove = Some(i);
                    }
                });
                ui.add_space(8.0);
            }
            if let Some(i) = remove {
                self.profiles.remove(i);
            }
            let add = icons::ButtonSpec::new("Add identity").icon("plus");
            if icons::button(ui, icons::ButtonKind::Neutral, add).clicked() {
                self.profiles.push(Profile::default());
            }
            ui.add_space(12.0);
        });
    }
}

impl Settings {
    /// The zoom slider and its Apply button: the zoom changes once applied, not while the
    /// slider moves (the slider would move under the pointer as the window rescales).
    fn zoom(&mut self, ui: &mut Ui) {
        let id = ui.id().with("zoom-draft");
        let mut draft = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(self.ui_scale);
        let pending = (draft - self.ui_scale).abs() > 0.001;
        // The row runs right to left: Apply is at its end.
        let apply = icons::ButtonSpec::new("Apply").enabled(pending);
        if icons::button(ui, icons::ButtonKind::Neutral, apply).clicked() && pending {
            self.ui_scale = draft;
        }
        slider(ui, &mut draft, 0.7..=2.0, 0.05, SliderUnit::Percent);
        let cancel = icons::ButtonSpec::new("Cancel");
        if pending && icons::button(ui, icons::ButtonKind::Ghost, cancel).clicked() {
            draft = self.ui_scale;
        }
        ui.data_mut(|d| d.insert_temp(id, draft));
    }

    /// gitcraft's code styles as cards, the VS Code themes imported below them.
    fn themes(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        egui::Grid::new("settings-themes")
            .num_columns(2)
            .spacing([12.0, 12.0])
            .show(ui, |ui| {
                for (i, style) in SyntaxStyle::ALL.into_iter().enumerate() {
                    let chosen = self.theme == CodeTheme::Builtin(style);
                    let card = Card {
                        label: style.label(),
                        theme: style.theme(t.dark()),
                        background: t.dock,
                        text: t.text,
                    };
                    if card.ui(ui, chosen, false).0.clicked() {
                        self.theme = CodeTheme::Builtin(style);
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(12.0);
        self.import_button(ui);

        if self.imported_themes.is_empty() {
            return;
        }
        ui.add_space(14.0);
        ui.label(
            RichText::new("VS Code themes")
                .font(theme::medium(12.0))
                .color(t.text_dim),
        );
        ui.label(
            RichText::new("A VS Code theme colours the whole window, not just the code.")
                .color(t.text_faint)
                .small(),
        );
        ui.add_space(4.0);
        let mut remove = None;
        egui::Grid::new("settings-vscode-themes")
            .num_columns(2)
            .spacing([12.0, 12.0])
            .show(ui, |ui| {
                for (i, info) in self.imported_themes.iter().enumerate() {
                    let name = &info.name;
                    let chosen = self.theme == CodeTheme::VsCode(name.clone());
                    let (resp, removed) = match vscode::color_theme(info) {
                        Some(vs) => Card {
                            label: name,
                            theme: &vs.syntax,
                            background: vs.color("editor.background").unwrap_or(t.dock),
                            text: vs.color("editor.foreground").unwrap_or(t.text),
                        }
                        .ui(ui, chosen, true),
                        None => missing_card(ui, name),
                    };
                    if resp.clicked() {
                        self.theme = CodeTheme::VsCode(name.clone());
                    }
                    if removed {
                        remove = Some(i);
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        if let Some(i) = remove {
            let info = self.imported_themes.remove(i);
            if self.theme == CodeTheme::VsCode(info.name) {
                self.theme = CodeTheme::default();
            }
        }
    }

    /// "Import VS Code themes": a list of the colour themes installed in VS Code; picking one
    /// adds it to the VS Code themes.
    fn import_button(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let import = icons::ButtonSpec::new("Import VS Code themes…");
        let resp = icons::button(ui, icons::ButtonKind::Neutral, import);
        egui::Popup::menu(&resp)
            .style(theme::menu_style)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let installed = vscode::color_themes();
                if installed.is_empty() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(16, 4))
                        .show(ui, |ui| {
                            ui.label(RichText::new("No VS Code themes found").color(t.text_faint));
                        });
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        ui.set_width(280.0);
                        for info in installed {
                            let imported = self.imported_themes.iter().any(|t| t.name == info.name);
                            let kind = if info.dark { "dark" } else { "light" };
                            let label = ui.add_enabled(
                                !imported,
                                egui::Button::new(&info.name)
                                    .right_text(RichText::new(kind).color(t.text_faint).small())
                                    .frame(false)
                                    .min_size(egui::vec2(280.0, 0.0)),
                            );
                            if label.clicked() {
                                self.imported_themes.push(info);
                            }
                        }
                    });
            });
    }
}

/// A theme's preview in the settings: its name over the sample code in its colours.
struct Card<'a> {
    label: &'a str,
    theme: &'a syntect::highlighting::Theme,
    background: egui::Color32,
    text: egui::Color32,
}

const CARD_W: f32 = 354.0;

impl Card<'_> {
    /// Draws it, the chosen one outlined; with `removable`, a button to remove it shows on
    /// hover. Returns its response and whether it was removed.
    fn ui(&self, ui: &mut Ui, chosen: bool, removable: bool) -> (egui::Response, bool) {
        let t = Tokens::get(ui.ctx());
        let font = egui::FontId::monospace(11.0);
        let mut job = egui::text::LayoutJob::default();
        let lines = crate::repo::highlight::highlight_with(
            "sample.rs",
            self.theme,
            SAMPLE.lines(),
            self.text,
        )
        .unwrap_or_default();
        for (n, spans) in lines.iter().enumerate() {
            if n > 0 {
                job.append("\n", 0.0, egui::TextFormat::simple(font.clone(), self.text));
            }
            for (color, text) in spans {
                job.append(text, 0.0, egui::TextFormat::simple(font.clone(), *color));
            }
        }
        let galley = ui.painter().layout_job(job);
        let size = egui::vec2(CARD_W, galley.size().y + 42.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        card_frame(ui, rect, &resp, chosen, self.background);
        let p = ui.painter();
        let label = if chosen {
            self.text
        } else {
            self.text.gamma_multiply(0.75)
        };
        p.with_clip_rect(rect.shrink(2.0)).text(
            rect.left_top() + egui::vec2(12.0, 10.0),
            egui::Align2::LEFT_TOP,
            self.label,
            theme::semibold(12.0),
            label,
        );
        p.with_clip_rect(rect.shrink(2.0)).galley(
            rect.left_top() + egui::vec2(12.0, 32.0),
            galley,
            self.text,
        );
        let mut removed = false;
        if removable && ui.rect_contains_pointer(rect) {
            let close = egui::Rect::from_center_size(
                rect.right_top() + egui::vec2(-16.0, 16.0),
                egui::vec2(20.0, 20.0),
            );
            let x = ui.interact(close, resp.id.with("remove"), egui::Sense::click());
            let color = if x.hovered() { self.text } else { t.text_faint };
            crate::icons::paint(ui, close, "x", 14.0, color);
            removed = x.on_hover_text("Remove").clicked();
        }
        (resp, removed)
    }
}

/// An imported theme VS Code no longer has: a card saying so, to remove it.
fn missing_card(ui: &mut Ui, name: &str) -> (egui::Response, bool) {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(CARD_W, 60.0), egui::Sense::hover());
    card_frame(ui, rect, &resp, false, t.dock);
    ui.painter().text(
        rect.left_top() + egui::vec2(12.0, 10.0),
        egui::Align2::LEFT_TOP,
        format!("{name}\nnot found in VS Code"),
        egui::FontId::proportional(12.0),
        t.text_faint,
    );
    let close = egui::Rect::from_center_size(
        rect.right_top() + egui::vec2(-16.0, 16.0),
        egui::vec2(20.0, 20.0),
    );
    let x = ui.interact(close, resp.id.with("remove"), egui::Sense::click());
    crate::icons::paint(ui, close, "x", 14.0, t.text_faint);
    let removed = x.on_hover_text("Remove").clicked();
    (resp, removed)
}

fn card_frame(ui: &Ui, rect: egui::Rect, resp: &egui::Response, chosen: bool, fill: egui::Color32) {
    let t = Tokens::get(ui.ctx());
    let stroke = if chosen {
        egui::Stroke::new(2.0, t.accent)
    } else if resp.hovered() {
        egui::Stroke::new(1.0, t.text_faint)
    } else {
        egui::Stroke::new(1.0, t.field_border)
    };
    ui.painter()
        .rect(rect, t.radius, fill, stroke, egui::StrokeKind::Inside);
}
