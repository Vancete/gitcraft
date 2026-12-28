//! Lucide icons (ISC, see `assets/icons/LICENSE-lucide.txt`), embedded as SVG, recoloured to
//! white, rasterised by egui_extras at the on-screen size and tinted per use. Same approach as
//! PhotoCraft: no Unicode glyphs, which half the time render as boxes.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use egui::{Color32, CornerRadius, Rect, Response, Sense, Ui, Vec2, load::Bytes, pos2, vec2};

use crate::theme::{self, Tokens};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../assets/icons/", $name, ".svg")))),*]
    };
}

const SOURCES: &[(&str, &str)] = icons![
    "archive",
    "arrow-down",
    "arrow-down-to-line",
    "arrow-up",
    "arrow-up-from-line",
    "book-open",
    "check",
    "chevron-down",
    "chevron-right",
    "chevron-up",
    "circle-alert",
    "cloud",
    "cloud-download",
    "code",
    "columns-2",
    "command",
    "copy",
    "database",
    "ellipsis",
    "external-link",
    "eye",
    "eye-off",
    "file-diff",
    "flask-conical",
    "folder",
    "folder-git-2",
    "folder-open",
    "folder-plus",
    "folder-tree",
    "gamepad-2",
    "git-branch",
    "git-branch-plus",
    "git-merge",
    "git-pull-request",
    "globe",
    "heart",
    "history",
    "laptop",
    "list",
    "log-in",
    "minus",
    "package",
    "palette",
    "pilcrow",
    "plus",
    "redo-2",
    "refresh-cw",
    "rocket",
    "rows-2",
    "search",
    "server",
    "settings",
    "smartphone",
    "square-terminal",
    "star",
    "tag",
    "undo-2",
    "unfold-vertical",
    "user-round",
    "wrench",
    "x",
];

fn white_icons() -> &'static HashMap<&'static str, Arc<[u8]>> {
    static MAP: OnceLock<HashMap<&'static str, Arc<[u8]>>> = OnceLock::new();
    MAP.get_or_init(|| {
        SOURCES
            .iter()
            .map(|(name, svg)| {
                let white = svg.replace("currentColor", "#ffffff");
                (*name, Arc::from(white.into_bytes().into_boxed_slice()))
            })
            .collect()
    })
}

/// Opacity of a translucent layer (hover, pressed, tag fill) painted over a surface.
pub fn alpha(amount: f32) -> u8 {
    (amount * 255.0).round().clamp(0.0, 255.0) as u8
}

/// `color` at `amount` opacity, for layers painted over a surface.
pub fn faded(color: Color32, amount: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha(amount))
}

/// An egui image for an icon, tinted. Unknown names give an empty image.
pub fn image(name: &str, size: f32, tint: Color32) -> egui::Image<'static> {
    let bytes = white_icons()
        .get(name)
        .cloned()
        .unwrap_or_else(|| Arc::from(Vec::new().into_boxed_slice()));
    egui::Image::from_bytes(format!("bytes://icons/{name}.svg"), Bytes::Shared(bytes))
        .fit_to_exact_size(Vec2::splat(size))
        .tint(tint)
}

/// Paints an icon centred in `rect`.
pub fn paint(ui: &Ui, rect: Rect, name: &str, size: f32, tint: Color32) {
    let r = Rect::from_center_size(rect.center(), Vec2::splat(size));
    image(name, size, tint).paint_at(ui, r);
}

/// A small square icon-only button (rows, panel headers).
pub fn small_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.pressed);
    }
    let tint = if !ui.is_enabled() {
        t.text_faint
    } else if resp.hovered() {
        t.text
    } else {
        t.icon
    };
    paint(ui, rect, icon, 14.0, tint);
    resp.on_hover_text(tooltip)
}

/// An icon-only button of the window's title bar, a size up from [`small_button`].
/// [`ghost_icon`] with no active state.
pub fn bar_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
    ghost_icon(ui, icon, tooltip, false, true)
}

/// The kind of a painted [`button`]: which colours it takes. One per view at most for
/// `Primary` — orange means "the main action".
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// `card` fill, 1 px `field_border`, `text`.
    Neutral,
    /// `accent` fill, no border, semibold `accent_text`.
    Primary,
    /// `danger` at 10 % fill, 30 % border, `danger` text.
    Danger,
    /// No fill or border, `text_dim`, `hover` on hover.
    Ghost,
}

impl ButtonKind {
    /// Every kind in the design language's control table, in table order.
    #[cfg(test)]
    pub const ALL: [ButtonKind; 4] = [
        ButtonKind::Neutral,
        ButtonKind::Primary,
        ButtonKind::Danger,
        ButtonKind::Ghost,
    ];
}

/// Fixed heights for [`button`]: 28 in headers and panels, 32 in dialogs and settings.
pub fn button_height(dialog: bool) -> f32 {
    if dialog { 32.0 } else { 28.0 }
}

/// What a painted [`button`] shows, apart from its kind: optional leading icon, optional
/// right-hand badge (a pull/push count), an optional chevron after the label, the 32-high
/// dialog height, and an optional minimum width (a full-width commit button).
pub struct ButtonSpec<'a> {
    pub label: &'a str,
    pub icon: Option<&'a str>,
    pub badge: Option<u32>,
    pub chevron: bool,
    pub dialog: bool,
    pub enabled: bool,
    pub min_width: Option<f32>,
}

impl<'a> ButtonSpec<'a> {
    /// A bare label, 28 high, enabled.
    pub fn new(label: &'a str) -> Self {
        ButtonSpec {
            label,
            icon: None,
            badge: None,
            chevron: false,
            dialog: false,
            enabled: true,
            min_width: None,
        }
    }

    pub fn icon(mut self, icon: &'a str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn badge(mut self, badge: u32) -> Self {
        self.badge = Some(badge);
        self
    }

    /// A chevron after the label, as the branch switcher shows.
    pub fn chevron(mut self) -> Self {
        self.chevron = true;
        self
    }

    pub fn dialog(mut self, dialog: bool) -> Self {
        self.dialog = dialog;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }
}

/// The shared button for every later phase: painted by hand at a fixed size, so hovering
/// never moves its neighbours (egui's own button grows its border on hover). Returns the
/// click response; when disabled the label dims to `text_faint` at 50 %.
///
/// A `Neutral` button with a label and no icon is semibold; one with an icon is medium
/// (Pull, the branch switcher). `Primary` and `Danger` are always semibold.
pub fn button(ui: &mut Ui, kind: ButtonKind, spec: ButtonSpec) -> Response {
    const PAD: f32 = 10.0;
    const ICON: f32 = 16.0;
    const GAP: f32 = 6.0;
    const BADGE: f32 = 16.0;
    let t = Tokens::get(ui.ctx());
    let ButtonSpec {
        label,
        icon,
        badge,
        chevron,
        dialog,
        enabled,
        min_width,
    } = spec;
    let height = button_height(dialog);
    let (text_color, icon_color) = match kind {
        ButtonKind::Neutral => (t.text, t.icon),
        ButtonKind::Primary => (t.accent_text, t.accent_text),
        ButtonKind::Danger => (t.danger, t.danger),
        ButtonKind::Ghost => (t.text_dim, t.text_dim),
    };
    let (text_color, icon_color) = if enabled {
        (text_color, icon_color)
    } else {
        (faded(t.text_faint, 0.5), faded(t.text_faint, 0.5))
    };
    // A Neutral label with an icon (Pull, the branch switcher) is medium; Primary and
    // Danger are always semibold, as is a chevron label.
    let font = match kind {
        ButtonKind::Primary | ButtonKind::Danger => theme::semibold(13.0),
        ButtonKind::Neutral | ButtonKind::Ghost => {
            if icon.is_some() && !chevron {
                theme::medium(13.0)
            } else {
                theme::semibold(13.0)
            }
        }
    };
    let galley = if label.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(label.to_owned(), font, text_color),
        )
    };
    let badge_galley = match badge {
        Some(count) if count > 0 => Some(ui.painter().layout_no_wrap(
            if count > 99 {
                "99+".to_owned()
            } else {
                count.to_string()
            },
            theme::semibold(10.0),
            if enabled { t.accent_text } else { t.text_faint },
        )),
        _ => None,
    };
    let badge_width = badge_galley
        .as_ref()
        .map_or(0.0, |g| GAP + (g.size().x + 8.0).max(BADGE));
    let width = min_width.unwrap_or(0.0).max(
        PAD + icon.map_or(0.0, |_| ICON + GAP)
            + galley.as_ref().map_or(0.0, |g| g.size().x)
            + if chevron { GAP + 12.0 } else { 0.0 }
            + badge_width
            + PAD,
    );
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let radius = CornerRadius::same(t.radius as u8);
    match kind {
        ButtonKind::Neutral => {
            // `hover` is translucent, so paint it over the `card` fill rather than
            // using it as the fill itself.
            ui.painter().rect_filled(rect, radius, t.card);
            if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(rect, radius, faded(t.hover, 0.6));
            } else if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(rect, radius, t.hover);
            }
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(1.0, t.field_border),
                egui::StrokeKind::Inside,
            );
        }
        ButtonKind::Primary => {
            ui.painter().rect_filled(
                rect,
                radius,
                if enabled && resp.hovered() {
                    t.accent_hover
                } else {
                    t.accent
                },
            );
        }
        ButtonKind::Danger => {
            let fill = if enabled && resp.hovered() {
                faded(t.danger, 0.18)
            } else {
                faded(t.danger, 0.10)
            };
            ui.painter().rect_filled(rect, radius, fill);
            ui.painter().rect_stroke(
                rect,
                radius,
                egui::Stroke::new(1.0, faded(t.danger, 0.30)),
                egui::StrokeKind::Inside,
            );
        }
        ButtonKind::Ghost => {
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(rect, radius, t.hover);
            }
        }
    }
    let y = rect.center().y;
    let mut x = rect.left() + PAD;
    if let Some(name) = icon {
        paint(
            ui,
            Rect::from_min_size(pos2(x, y - ICON / 2.0), vec2(ICON, ICON)),
            name,
            ICON,
            icon_color,
        );
        x += ICON + GAP;
    }
    if let Some(g) = galley {
        let width = g.size().x;
        ui.painter()
            .galley(pos2(x, y - g.size().y / 2.0), g, text_color);
        x += width;
    }
    if chevron {
        paint(
            ui,
            Rect::from_center_size(pos2(x + GAP + 6.0, y), vec2(12.0, 12.0)),
            "chevron-down",
            12.0,
            icon_color,
        );
        x += GAP + 12.0;
    }
    if let Some(g) = badge_galley {
        let pill = Rect::from_min_size(
            pos2(x + GAP, y - BADGE / 2.0),
            vec2((g.size().x + 8.0).max(BADGE), BADGE),
        );
        ui.painter().rect_filled(
            pill,
            BADGE / 2.0,
            if enabled { t.accent } else { t.text_faint },
        );
        ui.painter().galley(
            pill.center() - g.size() / 2.0,
            g,
            if enabled { t.accent_text } else { t.text_faint },
        );
    }
    resp
}

/// An icon-only button of a panel or header, with no fill at rest and the `hover`
/// layer on hover. `active` paints the accent 10 % fill and `accent_ink` icon instead of
/// the old accent underline. Fixed size, so hovering moves nothing.
pub fn ghost_icon(ui: &mut Ui, icon: &str, tooltip: &str, active: bool, enabled: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let radius = CornerRadius::same(t.radius as u8);
    if active {
        ui.painter()
            .rect_filled(rect, radius, faded(t.accent, 0.10));
    } else if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, radius, t.hover);
    }
    let tint = if !enabled {
        faded(t.text_faint, 0.5)
    } else if active {
        t.accent_ink
    } else if resp.hovered() {
        t.text
    } else {
        t.text_dim
    };
    paint(ui, rect, icon, 16.0, tint);
    resp.on_hover_text(tooltip)
}

/// A tab strip: each label in `text_dim`, the selected one in `text` with an
/// `accent` underline. 32 high, for settings and the like; the underline
/// replaces an accent-filled segment so the strip stays quiet. Returns the
/// selected index. `dialog` picks the 32-high settings height.
pub fn tab_bar(ui: &mut Ui, labels: &[&str], selected: usize, dialog: bool) -> usize {
    let t = Tokens::get(ui.ctx());
    let height = button_height(dialog);
    let mut out = selected;
    ui.horizontal(|ui| {
        for (i, label) in labels.iter().enumerate() {
            let galley =
                ui.painter()
                    .layout_no_wrap((*label).to_owned(), theme::medium(13.0), t.text);
            let (rect, resp) =
                ui.allocate_exact_size(vec2(galley.size().x + 16.0, height), Sense::click());
            if resp.clicked() {
                out = i;
            }
            let color = if i == selected || resp.hovered() {
                t.text
            } else {
                t.text_dim
            };
            ui.painter().galley(
                pos2(
                    rect.center().x - galley.size().x / 2.0,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                color,
            );
            if i == selected {
                ui.painter().hline(
                    rect.x_range().shrink(2.0),
                    rect.bottom(),
                    egui::Stroke::new(2.0, t.accent),
                );
            }
        }
    });
    out
}

/// A single-line input: `field` fill, 1 px `field_border`, radius 8. On focus the
/// border becomes `accent_ink` (egui's own active stroke is `accent`, which is too
/// pale for a small border in the light theme), so the frame is rebuilt each frame
/// from whether the field had focus last frame. `frame` overrides the box — the
/// palette's input sits on its surface with no box of its own. `hint` is shown in
/// `text_faint` until there is text. Phase 8's palette is its first caller; until then
/// only the tests exercise it.
#[cfg(test)]
pub fn input(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    dialog: bool,
    frame: Option<egui::Frame>,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let id = ui.next_auto_id();
    let focused = ui.memory(|mem| mem.has_focus(id));
    let radius = CornerRadius::same(t.radius as u8);
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .hint_text(egui::RichText::new(hint).color(t.text_faint))
        .text_color(t.text)
        .font(egui::FontId::proportional(13.0))
        .margin(egui::Margin::symmetric(10, 6))
        .frame(frame.unwrap_or_else(|| {
            egui::Frame::new()
                .fill(t.field)
                .stroke(egui::Stroke::new(
                    1.0,
                    if focused {
                        t.accent_ink
                    } else {
                        t.field_border
                    },
                ))
                .corner_radius(radius)
                .inner_margin(egui::Margin::ZERO)
        }))
        .min_size(vec2(0.0, button_height(dialog)));
    ui.add(edit)
}

/// A 32×16 pill switch: `text_faint` at 30 % with a 12 px knob, `accent` when on.
pub fn switch(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, mut resp) = ui.allocate_exact_size(vec2(32.0, 28.0), Sense::click());
    if enabled && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    const KNOB: f32 = 12.0;
    let pill = Rect::from_min_size(
        pos2(rect.center().x - 16.0, rect.center().y - 8.0),
        vec2(32.0, 16.0),
    );
    let fill = if !enabled {
        faded(t.text_faint, 0.20)
    } else if *on {
        t.accent
    } else {
        faded(t.text_faint, 0.30)
    };
    ui.painter().rect_filled(pill, 8.0, fill);
    let knob_x = if *on {
        pill.right() - 8.0 - KNOB / 2.0
    } else {
        pill.left() + 8.0 + KNOB / 2.0
    };
    ui.painter()
        .circle_filled(pos2(knob_x, pill.center().y), KNOB / 2.0, t.card);
    resp
}

/// A two-way choice in a track: the selected segment gets the accent 10 % fill and
/// `accent_ink` text. Returns the selected index, unchanged when a disabled segment is
/// clicked. `id` salts the segments' ids, so two choices can share one `Ui`.
/// Phase 6's file header and Phase 7's diff headers are its callers.
pub fn segmented(
    ui: &mut Ui,
    id: &str,
    options: &[&str],
    selected: usize,
    dialog: bool,
    enabled: &[bool],
) -> usize {
    let t = Tokens::get(ui.ctx());
    let height = button_height(dialog);
    let mut widths = Vec::with_capacity(options.len());
    for option in options {
        let galley = ui
            .painter()
            .layout_no_wrap((*option).to_owned(), theme::medium(13.0), t.text);
        widths.push(galley.size().x + 16.0);
    }
    let total: f32 = widths.iter().sum::<f32>() + 3.0 * options.len() as f32 + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(t.radius as u8),
        faded(t.text, 0.05),
    );
    let inner = rect.shrink2(vec2(3.0, 3.0));
    let mut x = inner.left();
    let mut out = selected;
    for (i, (option, w)) in options.iter().zip(&widths).enumerate() {
        let seg = Rect::from_min_size(pos2(x, inner.top()), vec2(*w, inner.height()));
        let on = enabled.get(i).copied().unwrap_or(true);
        let resp = ui.interact(seg, ui.id().with(("segmented", id, i)), Sense::click());
        let is_selected = i == selected;
        if is_selected {
            ui.painter().rect_filled(
                seg,
                CornerRadius::same(t.radius_sm as u8),
                faded(t.accent, 0.10),
            );
        } else if on && resp.hovered() {
            ui.painter()
                .rect_filled(seg, CornerRadius::same(t.radius_sm as u8), t.hover);
        }
        let text_color = if !on {
            faded(t.text_faint, 0.5)
        } else if is_selected {
            t.accent_ink
        } else {
            t.text_dim
        };
        let galley =
            ui.painter()
                .layout_no_wrap((*option).to_owned(), theme::medium(13.0), text_color);
        ui.painter().galley(
            pos2(
                seg.center().x - galley.size().x / 2.0,
                seg.center().y - galley.size().y / 2.0,
            ),
            galley,
            text_color,
        );
        if on && resp.clicked() {
            out = i;
        }
        x += *w + 3.0;
    }
    out
}

/// A fully round tag: `color` at 14 % fill and 30 % border, with `text` and an optional
/// icon in `color` moved toward the page — 35 % toward white in dark themes, toward black
/// in light ones, so every lane keeps contrast above 4.5:1. `solid` paints the fill itself
/// instead, with the text chosen by the fill's brightness (near-black on bright fills,
/// white on dark ones). `borderless` drops the border (a remote-only branch).
pub fn tag(
    ui: &mut Ui,
    text: &str,
    icon: Option<&str>,
    color: Color32,
    solid: bool,
    borderless: bool,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(12.0);
    let text_color = if solid {
        if luma(color) > 0.45 {
            Color32::from_rgb(10, 10, 10)
        } else {
            Color32::WHITE
        }
    } else {
        move_toward(
            color,
            if t.kind == theme::ThemeKind::Dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            0.35,
        )
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, text_color);
    const ICON: f32 = 12.0;
    const GAP: f32 = 4.0;
    const PAD: f32 = 6.0;
    let inner = if icon.is_some() { ICON + GAP } else { 0.0 };
    let size = vec2(galley.size().x + inner + PAD * 2.0, 18.0);
    // Click sense, not just hover: the graph's tags check a branch out on double-click.
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if solid {
        ui.painter().rect_filled(rect, 9.0, color);
    } else if !borderless {
        ui.painter().rect_filled(rect, 9.0, faded(color, 0.14));
    }
    if !solid && !borderless {
        ui.painter().rect_stroke(
            rect,
            9.0,
            egui::Stroke::new(1.0, faded(color, 0.30)),
            egui::StrokeKind::Inside,
        );
    }
    let mut x = rect.left() + PAD;
    if let Some(name) = icon {
        paint(
            ui,
            Rect::from_min_size(pos2(x, rect.center().y - ICON / 2.0), vec2(ICON, ICON)),
            name,
            ICON,
            text_color,
        );
        x += ICON + GAP;
    }
    ui.painter().galley(
        pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );
    resp
}

/// The relative luminance of a colour, 0 to 1. Moved here from `with_vscode`, which
/// also uses it.
pub fn luma(c: Color32) -> f32 {
    0.2126 * (c.r() as f32 / 255.0)
        + 0.7152 * (c.g() as f32 / 255.0)
        + 0.0722 * (c.b() as f32 / 255.0)
}

/// `color` moved `amount` of the way toward `toward`.
pub fn move_toward(color: Color32, toward: Color32, amount: f32) -> Color32 {
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    Color32::from_rgb(
        mix(color.r(), toward.r()),
        mix(color.g(), toward.g()),
        mix(color.b(), toward.b()),
    )
}

/// An icon laid out inline, like a label.
pub fn inline(ui: &mut Ui, name: &str, size: f32, tint: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint(ui, rect, name, size, tint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luma_grades_black_to_white() {
        assert!(luma(Color32::BLACK) < 0.01);
        assert!((luma(Color32::WHITE) - 1.0).abs() < 0.01);
    }

    #[test]
    fn move_toward_reaches_the_target_at_full_amount() {
        assert_eq!(
            move_toward(Color32::from_rgb(10, 20, 30), Color32::WHITE, 1.0),
            Color32::WHITE
        );
        assert_eq!(
            move_toward(Color32::from_rgb(10, 20, 30), Color32::WHITE, 0.0),
            Color32::from_rgb(10, 20, 30)
        );
    }

    #[test]
    fn faded_keeps_the_rgb_and_scales_alpha() {
        let c = faded(Color32::from_rgb(255, 137, 4), 0.5);
        assert_eq!((c.r(), c.g(), c.b()), (128, 69, 2));
        assert_eq!(c.a(), 128);
    }

    /// One frame of a context with the app fonts, draining the texture delta the
    /// icon images leave behind.
    fn frame(ctx: &egui::Context, f: impl FnMut(&mut egui::Ui)) {
        let mut out = ctx.run_ui(egui::RawInput::default(), f);
        out.textures_delta.clear();
    }

    #[test]
    fn all_four_button_kinds_render_at_fixed_heights() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        frame(&ctx, |ui| {
            ui.horizontal(|ui| {
                for kind in ButtonKind::ALL {
                    assert_eq!(
                        button(
                            ui,
                            kind,
                            ButtonSpec::new("Pull")
                                .icon("arrow-down")
                                .badge(3)
                                .chevron()
                                .enabled(true),
                        )
                        .rect
                        .height(),
                        28.0
                    );
                }
            });
        });
        frame(&ctx, |ui| {
            assert_eq!(
                button(
                    ui,
                    ButtonKind::Primary,
                    ButtonSpec::new("Commit").dialog(true).enabled(true),
                )
                .rect
                .height(),
                32.0
            );
        });
    }

    #[test]
    fn segmented_returns_the_selected_index() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut got = None;
        frame(&ctx, |ui| {
            got = Some(segmented(
                ui,
                "diff",
                &["Unified", "Split"],
                1,
                false,
                &[true, true],
            ));
        });
        assert_eq!(got, Some(1));
    }

    #[test]
    fn input_renders_and_keeps_its_text() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut text = String::from("main");
        frame(&ctx, |ui| {
            input(ui, &mut text, "Filter…", false, None);
            input(ui, &mut text, "Filter…", true, None);
            // The palette form: no box of its own.
            input(
                ui,
                &mut text,
                "Type a command…",
                false,
                Some(egui::Frame::new()),
            );
        });
        assert_eq!(text, "main");
    }

    #[test]
    fn switch_and_ghost_icon_and_tag_render_without_panicking() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        frame(&ctx, |ui| {
            let mut on = false;
            switch(ui, &mut on, true);
            ghost_icon(ui, "search", "Search", true, true);
            tag(
                ui,
                "main",
                Some("git-branch"),
                Color32::from_rgb(255, 137, 4),
                false,
                false,
            );
            tag(
                ui,
                "origin/main",
                Some("git-branch"),
                Color32::from_rgb(255, 137, 4),
                true,
                false,
            );
            tag(
                ui,
                "v1.0",
                Some("tag"),
                Color32::from_rgb(212, 212, 212),
                false,
                true,
            );
            assert!(luma(Color32::WHITE) > 0.5);
            assert_eq!(
                move_toward(Color32::from_rgb(0, 0, 0), Color32::WHITE, 0.5),
                Color32::from_rgb(128, 128, 128)
            );
        });
    }
}
