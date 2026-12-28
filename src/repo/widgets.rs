//! Small painted widgets shared by the repository panes.

use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Ui, pos2, vec2};

use crate::icons;
use crate::theme::{self, Tokens};

pub const ROW_H: f32 = 28.0;

/// The header of a page panel: 40 high on the page surface, title at 13 semibold on
/// the left, buttons on the right. No tab shape, no band — the panel's own separator
/// line is enough.
pub fn panel_header(ui: &mut Ui, title: &str, add_buttons: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(13.0),
        t.text,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(rect.left() + 12.0, rect.top()),
                rect.max - vec2(12.0, 0.0),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    add_buttons(&mut child);
}

/// The header of a centre view: 40 high on the page surface, a file name in medium
/// weight with its folder in `text_faint` on the left, controls in the middle, and the
/// close at the far right. The closure gets the painted name's click response — for
/// the file's right-click menu — and a right-to-left child for the controls, so
/// everything packs in from the right edge and nothing can run under the name. The
/// close is painted here, first in the row, so it stays at the far right. Returns
/// whether close was clicked, for the caller to push its close `Action`. The caller
/// paints the separator line under the row, so the header itself has no fill or stroke.
pub fn centre_header(ui: &mut Ui, path: &str, add: impl FnOnce(&mut Ui, &Response)) -> bool {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let y = rect.center().y;
    let (folder, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", path),
    };
    let name_rect = ui.painter().text(
        pos2(rect.left() + 12.0, y),
        Align2::LEFT_CENTER,
        name,
        theme::medium(13.0),
        t.text,
    );
    let mut end = name_rect.right();
    if !folder.is_empty() {
        let folder_rect = ui.painter().text(
            pos2(end + 8.0, y),
            Align2::LEFT_CENTER,
            folder,
            egui::FontId::proportional(12.0),
            t.text_faint,
        );
        end = folder_rect.right();
    }
    let title_rect = Rect::from_min_max(
        pos2(rect.left() + 12.0, rect.top()),
        pos2(end, rect.bottom()),
    );
    let title = ui.interact(
        title_rect,
        ui.id().with(("centre-header-title", path)),
        Sense::click(),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(title_rect.right() + 8.0, rect.top()),
                rect.max - vec2(12.0, 0.0),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    // First in a right-to-left row, so the close lands at the far right.
    let close = icons::ghost_icon(&mut child, "x", "Close (Esc)", false, true).clicked();
    add(&mut child, &title);
    close
}

/// A 1 px `separator` line under a [`centre_header`], drawn over the row's bottom edge.
pub fn header_separator(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, t.separator);
}

/// A collapsible section header: label, chevron right after it, count at the right
/// edge. Returns whether it is open. While `filtering`, the section is forced open
/// regardless of what was remembered.
pub fn section(
    ui: &mut Ui,
    id: &str,
    title: &str,
    count: impl std::fmt::Display,
    default_open: bool,
    filtering: bool,
) -> bool {
    section_with_button(ui, id, title, count, default_open, filtering, None).0
}

/// [`section`] with a `+` button on the header, left of the count. The button only shows
/// while the header is hovered or focused, so a resting sidebar stays quiet. Returns
/// (open, button clicked).
pub fn section_with_button(
    ui: &mut Ui,
    id: &str,
    title: &str,
    count: impl std::fmt::Display,
    default_open: bool,
    filtering: bool,
    button: Option<(&str, &str)>,
) -> (bool, bool) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(12.0);
    let id = ui.id().with(("section", id));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(default_open);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let open = open || filtering;
    let y = rect.center().y;
    let text = ui.painter().text(
        pos2(rect.left(), y),
        Align2::LEFT_CENTER,
        title,
        theme::medium(12.0),
        t.text_dim,
    );
    icons::paint(
        ui,
        Rect::from_center_size(pos2(text.right() + 8.0, y), vec2(12.0, 12.0)),
        if open {
            "chevron-down"
        } else {
            "chevron-right"
        },
        12.0,
        t.text_faint,
    );
    let count = ui.painter().text(
        pos2(rect.right(), y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        theme::medium(11.0),
        t.text_faint,
    );
    let mut clicked = false;
    if let Some((icon, tooltip)) = button
        && (resp.hovered() || resp.has_focus())
    {
        // Left of the count, but never over the label and chevron.
        let x = (count.left() - 18.0)
            .max(text.right() + 24.0)
            .min(rect.right() - 24.0);
        let r = Rect::from_center_size(pos2(x, y), vec2(20.0, 20.0));
        clicked = section_add_button(ui, r, id.with("button"), icon, tooltip);
    }
    (open, clicked)
}

/// Paints a row's highlight — a rounded rect inset 6 px from each edge of the panel, not
/// a full-bleed band. The clickable area stays full width.
pub fn row_highlight(ui: &mut Ui, rect: Rect, fill: Color32) {
    let inner = rect.shrink2(vec2(6.0, 0.0));
    ui.painter().rect_filled(inner, CornerRadius::same(8), fill);
}

pub fn status_color(t: &Tokens, code: char) -> Color32 {
    match code {
        'A' | '?' => t.success,
        'D' => t.danger,
        'R' | 'C' => t.accent,
        'U' => t.danger,
        _ => t.warning,
    }
}

/// What a file row shows on its right edge.
pub enum RowExtra<'a> {
    /// `+added −removed` (`None` for binary files).
    Stats(Option<u32>, Option<u32>),
    /// Icon buttons shown while the row is hovered: `(icon, tooltip)`.
    Buttons(&'a [(&'a str, &'a str)]),
}

pub struct FileRowResponse {
    pub row: Response,
    /// Index of the clicked hover button.
    pub button: Option<usize>,
}

/// One changed file: status letter, file name, its folder dimmed, and `extra` on the right.
pub fn file_row(
    ui: &mut Ui,
    code: char,
    path: &str,
    old_path: Option<&str>,
    selected: bool,
    extra: RowExtra<'_>,
) -> FileRowResponse {
    file_row_in(ui, code, path, old_path, None, selected, extra)
}

/// [`file_row`] in a tree of folders, `indent` in: just the file's name, its folder being the
/// rows above.
pub fn file_row_in(
    ui: &mut Ui,
    code: char,
    path: &str,
    old_path: Option<&str>,
    indent: Option<f32>,
    selected: bool,
    extra: RowExtra<'_>,
) -> FileRowResponse {
    let shift = indent.unwrap_or(0.0);
    let t = Tokens::get(ui.ctx());
    let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let painter = ui.painter_at(rect);
    if selected {
        row_highlight(ui, rect, t.row_selected);
    } else if hovered {
        row_highlight(ui, rect, t.hover);
    }
    let y = rect.center().y;

    // Status letter in a small rounded square.
    let color = status_color(&t, code);
    let badge = Rect::from_center_size(pos2(rect.left() + 18.0 + shift, y), vec2(16.0, 16.0));
    painter.rect_filled(badge, CornerRadius::same(3), color.gamma_multiply(0.22));
    let letter = if code == '?' { 'A' } else { code };
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        letter.to_string(),
        theme::semibold(10.5),
        color,
    );

    // Right edge first, so the name is clipped before it.
    let mut right = rect.right() - 8.0;
    let mut button = None;
    match extra {
        RowExtra::Stats(added, removed) => {
            let small = theme::mono(11.0);
            match (added, removed) {
                (Some(a), Some(d)) => {
                    let r = painter.text(
                        pos2(right, y),
                        Align2::RIGHT_CENTER,
                        format!("−{d}"),
                        small.clone(),
                        t.danger,
                    );
                    right = r.left() - 6.0;
                    let r = painter.text(
                        pos2(right, y),
                        Align2::RIGHT_CENTER,
                        format!("+{a}"),
                        small,
                        t.success,
                    );
                    right = r.left() - 8.0;
                }
                _ => {
                    let r = painter.text(
                        pos2(right, y),
                        Align2::RIGHT_CENTER,
                        "bin",
                        small,
                        t.text_faint,
                    );
                    right = r.left() - 8.0;
                }
            }
        }
        RowExtra::Buttons(buttons) => {
            if hovered || selected {
                for (i, (icon, tooltip)) in buttons.iter().enumerate().rev() {
                    let r = Rect::from_center_size(pos2(right - 10.0, y), vec2(20.0, 20.0));
                    let resp = ui
                        .interact(r, row.id.with(("btn", i)), Sense::click())
                        .on_hover_text(*tooltip);
                    if resp.hovered() {
                        painter.rect_filled(r, t.radius_sm, t.pressed);
                    }
                    icons::paint(
                        ui,
                        r,
                        icon,
                        14.0,
                        if resp.hovered() { t.text } else { t.icon },
                    );
                    if resp.clicked() {
                        button = Some(i);
                    }
                    right = r.left() - 2.0;
                }
            }
        }
    }

    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", path),
    };
    let text_clip = Rect::from_min_max(
        pos2(rect.left() + 32.0 + shift, rect.top()),
        pos2(right, rect.bottom()),
    );
    let tp = painter.with_clip_rect(text_clip);
    let name_rect = tp.text(
        pos2(text_clip.left(), y),
        Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(12.5),
        t.text,
    );
    let mut faint = String::new();
    if let Some(old) = old_path {
        faint.push_str("← ");
        faint.push_str(old);
        faint.push_str("  ");
    }
    if indent.is_none() {
        faint.push_str(dir);
    }
    if !faint.is_empty() {
        tp.text(
            pos2(name_rect.right() + 8.0, y),
            Align2::LEFT_CENTER,
            faint,
            egui::FontId::proportional(11.5),
            t.text_faint,
        );
    }
    // The full path only adds something when the row shows it cut short.
    let row = match old_path {
        Some(old) => row.on_hover_text(format!("{old} → {path}")),
        None if !dir.is_empty() => row.on_hover_text(path),
        None => row,
    };
    FileRowResponse { row, button }
}

/// A ghost button (no fill or border at rest, `text_dim`). [`icons::button`] with
/// [`icons::ButtonKind::Ghost`]. Until later phases call it, only the tests do.
#[cfg(test)]
pub fn ghost_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    icons::button(
        ui,
        icons::ButtonKind::Ghost,
        icons::ButtonSpec::new(text).enabled(enabled),
    )
}

/// A danger button (translucent `danger`, `danger` text). [`icons::button`] with
/// [`icons::ButtonKind::Danger`]. Until later phases call it, only the tests do.
#[cfg(test)]
pub fn danger_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    icons::button(
        ui,
        icons::ButtonKind::Danger,
        icons::ButtonSpec::new(text).enabled(enabled),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame of a context with the app fonts, draining the texture delta the
    /// icon images leave behind.
    fn frame(ctx: &egui::Context, f: impl FnMut(&mut Ui)) {
        let mut out = ctx.run_ui(egui::RawInput::default(), f);
        out.textures_delta.clear();
    }

    #[test]
    fn ghost_and_danger_buttons_render_at_the_header_height() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        frame(&ctx, |ui| {
            assert_eq!(ghost_button(ui, "Stage all", true).rect.height(), 28.0);
            assert_eq!(danger_button(ui, "Discard", true).rect.height(), 28.0);
            assert_eq!(ghost_button(ui, "Stage all", false).rect.height(), 28.0);
        });
    }
}

/// A primary (accent-filled) button. [`icons::button`] with [`icons::ButtonKind::Primary`],
/// kept for the callers still painting their own layout around it.
pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool, width: f32) -> Response {
    icons::button(
        ui,
        icons::ButtonKind::Primary,
        icons::ButtonSpec::new(text)
            .dialog(true)
            .enabled(enabled)
            .min_width(width),
    )
}

/// A round avatar: the author's picture when one is loaded (see `avatars`), their initials in
/// a colour of their own until then.
pub fn avatar(ui: &Ui, center: egui::Pos2, radius: f32, name: &str, email: &str) {
    let rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
    if crate::avatars::paint(ui, rect, email) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let painter = ui.painter();
    painter.circle_filled(center, radius, t.lane(name_hash(name)));
    painter.text(
        center,
        Align2::CENTER_CENTER,
        initials(name),
        theme::semibold(radius * 0.8),
        t.text,
    );
}

fn initials(name: &str) -> String {
    let mut parts = name.split_whitespace().filter_map(|w| w.chars().next());
    let first = parts.next().unwrap_or('?');
    let last = parts.next_back();
    let mut s: String = first.to_uppercase().collect();
    if let Some(l) = last {
        s.extend(l.to_uppercase());
    }
    s
}

fn name_hash(name: &str) -> usize {
    name.bytes()
        .fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize))
}

/// The terminal panel's strip: one tab per shell, `+` with a shell menu, and close.
pub fn terminal_tabs(
    ui: &mut Ui,
    terminals: &[crate::terminal::Terminal],
    active: usize,
    acts: &mut Vec<super::Action>,
) {
    let t = Tokens::get(ui.ctx());
    // A page-surface strip, not the app surface: the terminal is a dock, not chrome.
    // The panel's own separator line divides it from the shell below.
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    ui.painter().rect_filled(strip, 0.0, t.dock);
    ui.painter().hline(
        strip.x_range(),
        strip.bottom(),
        egui::Stroke::new(1.0, t.separator),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip.shrink2(vec2(6.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 4.0;
    for (i, term) in terminals.iter().enumerate() {
        let selected = i == active;
        let label = format!("{} {}", i + 1, term.shell);
        let galley = ui
            .painter()
            .layout_no_wrap(label, theme::medium(13.0), t.text_dim);
        let (rect, resp) =
            ui.allocate_exact_size(vec2(galley.size().x + 44.0, 28.0), Sense::click());
        // Ghost tab: the selected one gets the accent 10 % fill and `accent_ink`
        // text, `hover` on hover, nothing at rest.
        if selected {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius as u8),
                crate::icons::faded(t.accent, 0.10),
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(t.radius as u8), t.hover);
        }
        icons::paint(
            ui,
            Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(14.0, 14.0)),
            "square-terminal",
            12.0,
            if selected {
                t.accent_ink
            } else if resp.hovered() {
                t.text
            } else {
                t.text_dim
            },
        );
        ui.painter().galley(
            pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0),
            galley,
            if selected {
                t.accent_ink
            } else if resp.hovered() {
                t.text
            } else {
                t.text_dim
            },
        );
        let x_rect =
            Rect::from_center_size(pos2(rect.right() - 11.0, rect.center().y), vec2(16.0, 16.0));
        let x = ui
            .interact(x_rect, resp.id.with("close"), Sense::click())
            .on_hover_text("Close (ends the shell)");
        if x.hovered() {
            ui.painter().rect_filled(x_rect, t.radius_sm, t.pressed);
        }
        icons::paint(
            ui,
            x_rect,
            "x",
            11.0,
            if x.hovered() { t.text } else { t.text_faint },
        );
        if x.clicked() {
            acts.push(super::Action::CloseTerminal(i));
        } else if resp.clicked() {
            acts.push(super::Action::SelectTerminal(i));
        }
    }
    ui.add_space(4.0);
    let plus = icons::ghost_icon(ui, "plus", "New terminal", false, true);
    if plus.clicked() {
        acts.push(super::Action::NewTerminal {
            shell: None,
            cwd: None,
        });
    }
    egui::Popup::context_menu(&plus)
        .style(crate::theme::menu_style)
        .show(|ui| {
            for shell in crate::terminal::available_shells() {
                if ui.button(&shell.label).clicked() {
                    acts.push(super::Action::NewTerminal {
                        shell: Some(shell),
                        cwd: None,
                    });
                }
            }
        });
    let more = icons::ghost_icon(ui, "chevron-down", "New terminal with…", false, true);
    egui::Popup::menu(&more)
        .style(crate::theme::menu_style)
        .show(|ui| {
            for shell in crate::terminal::available_shells() {
                if ui.button(&shell.label).clicked() {
                    acts.push(super::Action::NewTerminal {
                        shell: Some(shell),
                        cwd: None,
                    });
                }
            }
        });
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_space(4.0);
        if icons::ghost_icon(ui, "x", "Hide the panel (shells keep running)", false, true).clicked()
        {
            acts.push(super::Action::ToggleTerminal);
        }
    });
}

/// Right-click menu for a file of the working tree or a commit: open it, its folder, copy path.
/// Right-click menu of a file. `rev`: the commit it is shown in (history and blame start there);
/// `ignorable`: a working-tree file that can be added to `.gitignore`.
pub fn file_menu(
    resp: &Response,
    path: &str,
    rev: Option<&str>,
    ignorable: bool,
    acts: &mut Vec<super::Action>,
) {
    use super::Action;
    use super::file_view::FileTab;
    egui::Popup::context_menu(resp)
        .style(crate::theme::menu_style)
        .show(|ui| {
            let rel = std::path::PathBuf::from(path);
            if ui.button("Open file").clicked() {
                acts.push(Action::OpenPath(rel.clone()));
            }
            if ui.button("Open in editor").clicked() {
                acts.push(Action::OpenInEditor(rel.clone()));
            }
            if ui.button(super::reveal_label()).clicked() {
                acts.push(Action::OpenPath(
                    rel.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
                ));
            }
            ui.separator();
            if ui.button("File history").clicked() {
                acts.push(Action::FileView {
                    path: path.to_owned(),
                    rev: rev.map(str::to_owned),
                    tab: FileTab::History,
                });
            }
            if ui.button("Blame").clicked() {
                acts.push(Action::FileView {
                    path: path.to_owned(),
                    rev: rev.map(str::to_owned),
                    tab: FileTab::Blame,
                });
            }
            if ignorable {
                ui.menu_button("Ignore", |ui| {
                    for (label, pattern, untrack) in ignore_patterns(path) {
                        if ui.button(label).clicked() {
                            acts.push(Action::Ignore {
                                pattern,
                                path: untrack,
                            });
                        }
                    }
                });
            }
            ui.separator();
            if ui.button("Copy path").clicked() {
                ui.ctx().copy_text(path.to_owned());
            }
        });
}

/// The ways to ignore `path`: (menu label, `.gitignore` line, what to stop tracking).
fn ignore_patterns(path: &str) -> Vec<(String, String, String)> {
    let p = std::path::Path::new(path);
    let mut out = vec![("This file".to_owned(), format!("/{path}"), path.to_owned())];
    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
        out.push((
            format!("All .{ext} files"),
            format!("*.{ext}"),
            path.to_owned(),
        ));
    }
    if let Some(dir) = path.rsplit_once('/').map(|(d, _)| d) {
        out.push((format!("Folder {dir}/"), format!("/{dir}/"), dir.to_owned()));
    }
    out
}

/// How a slider's value reads in the box beside it.
#[derive(Clone, Copy)]
pub enum SliderUnit {
    /// `1.25` reads `125 %`.
    Percent,
    /// The number and a unit after it, like ` px`.
    Suffix(&'static str),
}

/// The section header's `+` as a ghost icon, shown only while the header is hovered
/// or focused — used by [`section_with_button`].
fn section_add_button(ui: &mut Ui, rect: Rect, id: egui::Id, icon: &str, tooltip: &str) -> bool {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tooltip);
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.pressed);
    }
    icons::paint(
        ui,
        rect,
        icon,
        13.0,
        if resp.hovered() { t.text } else { t.icon },
    );
    resp.clicked()
}

/// A slider: a rail filled up to a round knob in the theme's accent, and the value beside it
/// to drag or type. Returns the slider's and the box's response together.
pub fn slider(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    unit: SliderUnit,
) -> Response {
    const KNOB: f32 = 7.0;
    let t = Tokens::get(ui.ctx());
    let (min, max) = (*range.start(), *range.end());
    ui.horizontal(|ui| {
        let size = vec2(ui.spacing().slider_width, ui.spacing().interact_size.y);
        let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let resp_hover = resp.clone();
        let track = rect.x_range().shrink(KNOB);
        if let Some(p) = resp.interact_pointer_pos() {
            let f = ((p.x - track.min) / track.span()).clamp(0.0, 1.0);
            let mut v = min + f * (max - min);
            if step > 0.0 {
                v = min + ((v - min) / step).round() * step;
            }
            let v = v.clamp(min, max);
            if (v - *value).abs() > f32::EPSILON {
                *value = v;
                resp.mark_changed();
            }
        }
        let f = if max > min {
            ((*value - min) / (max - min)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let y = rect.center().y;
        let x = track.min + f * track.span();
        let p = ui.painter();
        let rail = Rect::from_min_max(pos2(rect.left(), y - 2.0), pos2(rect.right(), y + 2.0));
        p.rect_filled(rail, 2.0, t.field_border);
        p.rect_filled(rail.with_max_x(x), 2.0, t.accent.gamma_multiply(0.6));
        let lifted = resp_hover.hovered() || resp_hover.dragged();
        p.circle_filled(pos2(x, y), if lifted { KNOB + 1.0 } else { KNOB }, t.accent);
        let resp = resp.on_hover_cursor(egui::CursorIcon::Grab);

        let mut drag = egui::DragValue::new(value)
            .range(min..=max)
            .speed(step.max(0.01));
        drag = match unit {
            SliderUnit::Percent => drag
                .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                .custom_parser(|s| {
                    let n: f64 = s.trim().trim_end_matches('%').trim().parse().ok()?;
                    Some(n / 100.0)
                }),
            SliderUnit::Suffix(suffix) => drag.suffix(suffix),
        };
        resp | ui.add(drag)
    })
    .inner
}
