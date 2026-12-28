//! User settings: stored with the app state, readable from anywhere through the egui context.

use egui::{Align2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::code_theme::SyntaxStyle;
use crate::repo::widgets::{SliderUnit, slider};
use crate::theme::{self, Tokens};
use crate::vscode;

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

    /// The settings form, in six tabs: General, Graph, Themes, Git, Terminal, Identities.
    /// The open tab is kept for the session only, so the tab bar never moves a saved field.
    /// Returns true when something changed.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let before = self.clone();
        let tab_id = ui.id().with("settings-tab");
        let tab = crate::icons::tab_bar(
            ui,
            &[
                "General",
                "Graph",
                "Themes",
                "Git",
                "Terminal",
                "Identities",
            ],
            ui.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0),
            true,
        );
        ui.data_mut(|d| d.insert_temp(tab_id, tab));
        ui.add_space(16.0);
        match tab {
            0 => self.general(ui),
            1 => self.graph(ui),
            2 => self.themes(ui),
            3 => self.git(ui),
            4 => self.terminal(ui),
            _ => self.identities(ui),
        }
        *self != before
    }

    /// A `card` fill with a 1 px border, for a group of [`setting_row`]s. The
    /// separators between rows are painted by `setting_row`, not by the frame.
    fn card(ui: &mut Ui, rows: impl FnOnce(&mut Ui)) {
        let t = Tokens::get(ui.ctx());
        egui::Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius)
            .inner_margin(egui::Margin::symmetric(0, 0))
            .show(ui, rows);
    }

    /// One setting in a card: name with a one-line description under it on the left,
    /// the control on the right, and a separator under it unless it is the card's
    /// last row. The control is built in a right-to-left child, so it hugs the
    /// right edge at any width.
    fn setting_row(
        ui: &mut Ui,
        name: &str,
        description: &str,
        last: bool,
        control: impl FnOnce(&mut Ui),
    ) {
        let t = Tokens::get(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().text(
            pos2(rect.left() + 12.0, rect.top() + 13.0),
            Align2::LEFT_TOP,
            name,
            theme::medium(13.0),
            t.text,
        );
        if !description.is_empty() {
            ui.painter().text(
                pos2(rect.left() + 12.0, rect.top() + 27.0),
                Align2::LEFT_TOP,
                description,
                egui::FontId::proportional(12.0),
                t.text_dim,
            );
        }
        if !last {
            ui.painter().hline(
                rect.x_range().shrink(12.0),
                rect.bottom(),
                Stroke::new(1.0, t.separator),
            );
        }
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    pos2(rect.left() + 12.0, rect.top()),
                    rect.max - vec2(12.0, 0.0),
                ))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        control(&mut child);
    }

    fn general(&mut self, ui: &mut Ui) {
        Self::card(ui, |ui| {
            Self::setting_row(ui, "Zoom", "Interface zoom (1.0 = 100 %)", false, |ui| {
                self.zoom(ui);
            });
            Self::setting_row(
                ui,
                "Avatars",
                "Load from GitHub, GitLab or Gravatar",
                false,
                |ui| {
                    let resp = crate::icons::switch(ui, &mut self.avatars, true);
                    let _ = resp.on_hover_text(
                        "On a GitHub repository, its commit list says which account each author \
                         is; on GitLab, the host is asked by email. Other authors: an MD5 hash of \
                         the email goes to gravatar.com. Cached on disk.",
                    );
                },
            );
            Self::setting_row(
                ui,
                "Notifications",
                "When a long operation ends in the background",
                false,
                |ui| {
                    let _ = crate::icons::switch(ui, &mut self.notifications, true);
                },
            );
            if let Some(appimage) = crate::desktop_entry::appimage() {
                Self::setting_row(
                    ui,
                    "Applications menu",
                    "Starts this AppImage; follows it when you replace it",
                    false,
                    |ui| {
                        if crate::desktop_entry::installed() {
                            if crate::icons::button(
                                ui,
                                crate::icons::ButtonKind::Neutral,
                                crate::icons::ButtonSpec::new("Remove gitcraft").dialog(true),
                            )
                            .clicked()
                            {
                                let _ = crate::desktop_entry::uninstall();
                            }
                        } else if crate::icons::button(
                            ui,
                            crate::icons::ButtonKind::Neutral,
                            crate::icons::ButtonSpec::new("Add gitcraft").dialog(true),
                        )
                        .clicked()
                        {
                            let _ = crate::desktop_entry::install(&appimage);
                        }
                    },
                );
            }
            Self::setting_row(
                ui,
                "Updates",
                "Check GitHub for a new version every 12 hours",
                true,
                |ui| {
                    let _ = crate::icons::switch(ui, &mut self.check_updates, true);
                },
            );
        });
    }

    fn graph(&mut self, ui: &mut Ui) {
        Self::card(ui, |ui| {
            Self::setting_row(
                ui,
                "Branch column width",
                "Width of the branch/tag column of the graph",
                false,
                |ui| {
                    slider(
                        ui,
                        &mut self.refs_width,
                        150.0..=2000.0,
                        10.0,
                        SliderUnit::Suffix(" px"),
                    );
                },
            );
            Self::setting_row(
                ui,
                "Graph columns",
                "Which columns the history shows",
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_author, "Author");
                        ui.checkbox(&mut self.show_when, "When");
                        ui.checkbox(&mut self.show_date, "Date");
                        ui.checkbox(&mut self.show_hash, "Hash");
                    });
                },
            );
            Self::setting_row(
                ui,
                "Pin uncommitted changes",
                "Keep the Uncommitted changes row on top while scrolling",
                false,
                |ui| {
                    let _ = crate::icons::switch(ui, &mut self.pin_changes, true);
                },
            );
            Self::setting_row(
                ui,
                "Shade alternate rows",
                "Every other row of the graph a shade darker",
                false,
                |ui| {
                    let _ = crate::icons::switch(ui, &mut self.zebra_rows, true);
                },
            );
            Self::setting_row(
                ui,
                "Branch folders",
                "Group branches into folders by the / in their names",
                true,
                |ui| {
                    let _ = crate::icons::switch(ui, &mut self.branch_folders, true);
                },
            );
        });
    }

    fn git(&mut self, ui: &mut Ui) {
        Self::card(ui, |ui| {
            Self::setting_row(ui, "Fetch in the background", "0 = off", false, |ui| {
                ui.add(
                    egui::DragValue::new(&mut self.auto_fetch_minutes)
                        .range(0..=240)
                        .suffix(" min"),
                );
            });
            Self::setting_row(
                ui,
                "GitHub",
                "Push, pull and clone as the account of gh",
                false,
                |ui| {
                    let resp = crate::icons::switch(ui, &mut self.gh_sign_in, true);
                    let _ = resp.on_hover_text(
                        "The one at the top right, over HTTPS. Turned off, git signs in on its \
                         own (Git Credential Manager…). A user in a remote's URL goes first; \
                         ssh is as ever.",
                    );
                },
            );
            Self::setting_row(
                ui,
                "Editor command",
                "Run with a folder or file path, e.g. code, subl, idea",
                true,
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.editor)
                            .hint_text("code")
                            .desired_width(200.0),
                    )
                    .on_hover_text("Run with a folder or file path, e.g. code, subl, idea");
                },
            );
        });
    }

    fn terminal(&mut self, ui: &mut Ui) {
        let shells = crate::terminal::available_shells();
        Self::card(ui, |ui| {
            Self::setting_row(
                ui,
                "Default shell",
                "Program of the default shell; empty = the platform default",
                false,
                |ui| {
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
                },
            );
            Self::setting_row(ui, "Font size", "Terminal text size", true, |ui| {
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
        let t = Tokens::get(ui.ctx());
        ui.label(
            RichText::new(
                "Name and email pairs you can apply to a repository from its commit box.",
            )
            .color(t.text_dim)
            .font(egui::FontId::proportional(12.0)),
        );
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            let mut remove = None;
            for (i, p) in self.profiles.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut p.label)
                            .hint_text("Work")
                            .desired_width(80.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut p.name)
                            .hint_text("Name")
                            .desired_width(140.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut p.email)
                            .hint_text("email@example.com")
                            .desired_width(190.0),
                    );
                    if crate::icons::ghost_icon(ui, "x", "Remove", false, true).clicked() {
                        remove = Some(i);
                    }
                });
                ui.add_space(8.0);
            }
            if let Some(i) = remove {
                self.profiles.remove(i);
            }
        });
        ui.add_space(12.0);
        if crate::icons::button(
            ui,
            crate::icons::ButtonKind::Neutral,
            crate::icons::ButtonSpec::new("Add identity")
                .dialog(true)
                .min_width(120.0),
        )
        .clicked()
        {
            self.profiles.push(Profile::default());
        }
    }
}

impl Settings {
    /// The zoom slider and its Apply button: the zoom changes once applied, not while the
    /// slider moves (the slider would move under the pointer as the window rescales).
    fn zoom(&mut self, ui: &mut Ui) {
        let id = ui.id().with("zoom-draft");
        let mut draft = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(self.ui_scale);
        ui.horizontal(|ui| {
            slider(ui, &mut draft, 0.7..=2.0, 0.05, SliderUnit::Percent);
            let pending = (draft - self.ui_scale).abs() > 0.001;
            if crate::icons::button(
                ui,
                crate::icons::ButtonKind::Neutral,
                crate::icons::ButtonSpec::new("Apply")
                    .dialog(true)
                    .enabled(pending),
            )
            .clicked()
            {
                self.ui_scale = draft;
            }
            if pending
                && crate::icons::button(
                    ui,
                    crate::icons::ButtonKind::Ghost,
                    crate::icons::ButtonSpec::new("Cancel").dialog(true),
                )
                .clicked()
            {
                draft = self.ui_scale;
            }
        });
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
        let resp = ui.button("Import VS Code themes…");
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

const CARD_W: f32 = 312.0;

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
