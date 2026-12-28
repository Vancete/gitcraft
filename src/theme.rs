//! Design tokens: a dark sidebar beside a flat page, a blue accent, soft rounded controls,
//! Inter for the UI and JetBrains Mono for hashes and diffs.
//!
//! Widgets read [`Tokens::get`] instead of hard-coding colours, so every theme applies everywhere.
//! With a VS Code theme chosen, [`Tokens::with_vscode`] repaints them in its workbench colours.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_medium_gray_loads_as_dark() {
        assert!(matches!(
            serde_json::from_str::<ThemeKind>(r#""MediumGray""#),
            Ok(ThemeKind::Dark)
        ));
    }
}

use crate::vscode::theme::EditorTheme;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    /// Charcoal panels.
    #[default]
    #[serde(alias = "MediumGray")]
    Dark,
    /// Light panels.
    Light,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 2] = [ThemeKind::Dark, ThemeKind::Light];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => "Dark",
            ThemeKind::Light => "Light",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub kind: ThemeKind,
    /// Toolbars and the active tab.
    pub chrome: Color32,
    /// Behind panels (the graph area).
    pub dock: Color32,
    /// Left sidebar and the tab strip.
    pub sidebar: Color32,
    /// Raised surfaces: buttons, inputs, menus, dialogs.
    pub card: Color32,
    /// Inputs and code blocks.
    pub field: Color32,
    pub field_border: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    pub icon: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    /// Accent for text and icons on a surface, when the fill colour is too pale for small text.
    pub accent_ink: Color32,
    pub separator: Color32,
    pub shadow: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub success: Color32,
    /// Window tab strip and panel headers.
    pub tab_strip: Color32,
    pub row_selected: Color32,
    pub diff_add_bg: Color32,
    pub diff_del_bg: Color32,
    pub radius_sm: f32,
    pub radius: f32,
    pub radius_lg: f32,
}

impl Tokens {
    pub fn for_kind(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::Dark => Tokens {
                kind,
                chrome: Color32::from_rgb(15, 23, 43),
                dock: Color32::from_rgb(15, 23, 43),
                sidebar: Color32::from_rgb(2, 6, 24),
                card: Color32::from_rgb(29, 41, 61),
                field: Color32::from_rgb(29, 41, 61),
                field_border: Color32::from_rgb(59, 74, 97),
                hover: Color32::from_rgba_unmultiplied(248, 250, 252, 18),
                pressed: Color32::from_rgba_unmultiplied(248, 250, 252, 32),
                text: Color32::from_rgb(248, 250, 252),
                text_dim: Color32::from_rgb(202, 213, 226),
                text_faint: Color32::from_rgb(144, 161, 185),
                icon: Color32::from_rgb(202, 213, 226),
                accent: Color32::from_rgb(80, 162, 255),
                accent_hover: Color32::from_rgb(142, 197, 255),
                accent_text: Color32::from_rgb(2, 6, 24),
                accent_ink: Color32::from_rgb(80, 162, 255),
                separator: Color32::from_rgb(38, 51, 74),
                shadow: Color32::from_black_alpha(140),
                danger: Color32::from_rgb(255, 100, 103),
                warning: Color32::from_rgb(255, 185, 0),
                success: Color32::from_rgb(5, 223, 114),
                tab_strip: Color32::from_rgb(2, 6, 24),
                row_selected: Color32::from_rgba_unmultiplied(80, 162, 255, 36),
                diff_add_bg: Color32::from_rgba_unmultiplied(0, 201, 80, 34),
                diff_del_bg: Color32::from_rgba_unmultiplied(251, 44, 54, 38),
                radius_sm: 4.0,
                radius: 8.0,
                radius_lg: 12.0,
            },
            ThemeKind::Light => Tokens {
                kind,
                chrome: Color32::from_rgb(248, 250, 252),
                dock: Color32::from_rgb(248, 250, 252),
                sidebar: Color32::from_rgb(237, 241, 246),
                card: Color32::WHITE,
                field: Color32::WHITE,
                field_border: Color32::from_rgb(213, 221, 232),
                hover: Color32::from_rgba_unmultiplied(2, 6, 24, 16),
                pressed: Color32::from_rgba_unmultiplied(2, 6, 24, 30),
                text: Color32::from_rgb(2, 6, 24),
                text_dim: Color32::from_rgb(69, 85, 108),
                text_faint: Color32::from_rgb(98, 116, 142),
                icon: Color32::from_rgb(49, 65, 88),
                accent: Color32::from_rgb(21, 93, 252),
                accent_hover: Color32::from_rgb(20, 71, 230),
                accent_text: Color32::WHITE,
                accent_ink: Color32::from_rgb(20, 71, 230),
                separator: Color32::from_rgb(226, 232, 240),
                shadow: Color32::from_black_alpha(36),
                danger: Color32::from_rgb(193, 0, 7),
                warning: Color32::from_rgb(187, 77, 0),
                success: Color32::from_rgb(0, 130, 54),
                tab_strip: Color32::from_rgb(237, 241, 246),
                row_selected: Color32::from_rgba_unmultiplied(21, 93, 252, 22),
                diff_add_bg: Color32::from_rgba_unmultiplied(0, 201, 80, 36),
                diff_del_bg: Color32::from_rgba_unmultiplied(251, 44, 54, 30),
                radius_sm: 4.0,
                radius: 8.0,
                radius_lg: 12.0,
            },
        }
    }

    /// The tokens recoloured with a VS Code theme's workbench colours (as CodeCraft does). The
    /// base is gitcraft's dark or light palette, whichever matches the theme, for anything it
    /// doesn't set.
    pub fn with_vscode(vs: &EditorTheme) -> Self {
        let base = Tokens::for_kind(if vs.dark {
            ThemeKind::Dark
        } else {
            ThemeKind::Light
        });
        let editor = vs
            .color("editor.background")
            .unwrap_or(base.dock)
            .to_opaque();
        // Translucent colours are laid over the editor's background.
        let get = |keys: &[&str]| keys.iter().find_map(|k| vs.color(k));
        let solid =
            |keys: &[&str], fallback: Color32| get(keys).map_or(fallback, |c| over(editor, c));
        let text = solid(&["editor.foreground", "foreground"], base.text);
        let sidebar = solid(&["sideBar.background"], editor);
        // The colour VS Code marks the active tab or view with.
        let accent = solid(
            &[
                "tab.activeBorderTop",
                "tab.activeBorder",
                "activityBar.activeBorder",
                "activityBarBadge.background",
                "focusBorder",
            ],
            base.accent,
        );
        // Dark text on a bright accent, white on a dark one.
        let [r, g, b, _] = accent.to_srgba_unmultiplied();
        let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        let accent_text = if luma > 150.0 {
            Color32::from_rgb(30, 30, 30)
        } else {
            Color32::WHITE
        };
        let mix = |a: Color32, b: Color32, t: f32| a.lerp_to_gamma(b, t);
        Tokens {
            chrome: sidebar,
            dock: editor,
            sidebar,
            card: sidebar,
            field: solid(&["input.background"], mix(editor, Color32::BLACK, 0.1)),
            field_border: solid(
                &["input.border", "dropdown.border", "widget.border"],
                mix(editor, text, 0.25),
            ),
            hover: solid(&["list.hoverBackground"], mix(sidebar, text, 0.08)),
            pressed: mix(sidebar, text, 0.16),
            text,
            text_dim: solid(&["sideBar.foreground"], mix(text, editor, 0.25)),
            text_faint: solid(&["descriptionForeground"], mix(text, editor, 0.45)),
            icon: solid(&["icon.foreground"], mix(text, editor, 0.15)),
            accent,
            accent_hover: mix(accent, text, 0.2),
            accent_text,
            accent_ink: accent,
            separator: solid(
                &["sideBar.border", "editorGroup.border", "panel.border"],
                mix(editor, Color32::BLACK, 0.25),
            ),
            tab_strip: solid(&["editorGroupHeader.tabsBackground"], sidebar),
            row_selected: solid(
                &[
                    "list.activeSelectionBackground",
                    "list.inactiveSelectionBackground",
                ],
                base.row_selected,
            ),
            // Laid over the lines, so they stay translucent.
            diff_add_bg: get(&[
                "diffEditor.insertedLineBackground",
                "diffEditor.insertedTextBackground",
            ])
            .unwrap_or(base.diff_add_bg),
            diff_del_bg: get(&[
                "diffEditor.removedLineBackground",
                "diffEditor.removedTextBackground",
            ])
            .unwrap_or(base.diff_del_bg),
            ..base
        }
    }

    pub fn dark(&self) -> bool {
        self.kind != ThemeKind::Light
    }

    pub fn get(ctx: &egui::Context) -> Tokens {
        ctx.data(|d| d.get_temp::<Tokens>(tokens_id()))
            .unwrap_or_else(|| Tokens::for_kind(ThemeKind::default()))
    }

    /// Colour of a graph lane; lanes keep their colour for their whole life.
    pub fn lane(&self, lane: usize) -> Color32 {
        const DARK: [Color32; 10] = [
            Color32::from_rgb(80, 162, 255),
            Color32::from_rgb(255, 137, 4),
            Color32::from_rgb(38, 205, 67),
            Color32::from_rgb(251, 193, 39),
            Color32::from_rgb(178, 101, 250),
            Color32::from_rgb(44, 216, 208),
            Color32::from_rgb(251, 100, 182),
            Color32::from_rgb(154, 230, 0),
            Color32::from_rgb(124, 134, 255),
            Color32::from_rgb(0, 213, 190),
        ];
        const LIGHT: [Color32; 10] = [
            Color32::from_rgb(21, 93, 252),
            Color32::from_rgb(245, 73, 0),
            Color32::from_rgb(0, 166, 62),
            Color32::from_rgb(208, 135, 0),
            Color32::from_rgb(127, 34, 254),
            Color32::from_rgb(0, 146, 184),
            Color32::from_rgb(230, 0, 118),
            Color32::from_rgb(94, 165, 0),
            Color32::from_rgb(79, 57, 246),
            Color32::from_rgb(0, 150, 137),
        ];
        let set = if self.dark() { &DARK } else { &LIGHT };
        set[lane % set.len()]
    }
}

/// `top` painted over `bottom`, opaque.
fn over(bottom: Color32, top: Color32) -> Color32 {
    let [r, g, b, a] = top.to_srgba_unmultiplied();
    let solid = Color32::from_rgb(r, g, b);
    bottom.lerp_to_gamma(solid, a as f32 / 255.0)
}

fn tokens_id() -> egui::Id {
    egui::Id::new("gitcraft-theme")
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Inter and JetBrains Mono first; egui's default fonts stay last for symbols Inter lacks.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(
            name.to_owned(),
            Arc::new(FontData::from_static(bytes).tweak(egui::FontTweak {
                hinting: Some(false),
                ..Default::default()
            })),
        );
    };
    add("Inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add(
        "Inter-Medium",
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    );
    add(
        "Inter-SemiBold",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    );
    add(
        "JetBrainsMono",
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    );
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter".to_owned());
    let fallback = proportional.clone();
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "JetBrainsMono".to_owned());
    for (family, primary) in [("medium", "Inter-Medium"), ("semibold", "Inter-SemiBold")] {
        let mut stack = vec![primary.to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(family.into()), stack);
    }
    ctx.set_fonts(fonts);
}

/// Menus and context menus: raised `card` with a 1 px border, 4 px of padding, and rows
/// rounded at radius 6, so the highlight never touches the menu's edge.
pub fn menu_style(s: &mut egui::Style) {
    s.spacing.menu_margin = egui::Margin::same(4);
    s.spacing.button_padding = egui::vec2(12.0, 6.0);
    s.spacing.item_spacing.y = 2.0;
    // `apply` already paints windows in `card` with a `field_border` stroke and a shadow;
    // only the menu's corner radius differs from a dialog's.
    s.visuals.menu_corner_radius = CornerRadius::same(8);
    let w = &mut s.visuals.widgets;
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    for wv in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        wv.bg_stroke = Stroke::NONE;
        wv.corner_radius = CornerRadius::same(6);
    }
}

/// Makes `t` the theme of the whole UI.
pub fn apply(ctx: &egui::Context, t: Tokens) {
    ctx.data_mut(|d| d.insert_temp(tokens_id(), t));
    let mut v = if t.dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = t.chrome;
    v.window_fill = t.card;
    v.window_stroke = Stroke::new(1.0, t.field_border);
    v.extreme_bg_color = t.field;
    v.faint_bg_color = t.card;
    v.code_bg_color = t.field;
    v.override_text_color = Some(t.text);
    v.hyperlink_color = t.accent;
    v.warn_fg_color = t.warning;
    v.error_fg_color = t.danger;
    v.window_corner_radius = CornerRadius::same(t.radius_lg as u8);
    v.menu_corner_radius = CornerRadius::same(t.radius_lg as u8);
    v.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: t.shadow,
    };
    v.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: t.shadow,
    };
    v.selection.bg_fill = t.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, t.accent_ink);
    v.striped = false;
    let r = CornerRadius::same(t.radius_sm as u8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.card;
    w.noninteractive.weak_bg_fill = t.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0, t.separator);
    w.noninteractive.fg_stroke = Stroke::new(1.0, t.text_dim);
    w.noninteractive.corner_radius = r;
    for (wv, bg, stroke) in [
        (&mut w.inactive, t.field, t.field_border),
        (&mut w.hovered, t.hover, t.field_border),
        (&mut w.active, t.pressed, t.accent),
        (&mut w.open, t.hover, t.field_border),
    ] {
        wv.bg_fill = bg;
        wv.weak_bg_fill = bg;
        wv.bg_stroke = Stroke::new(1.0, stroke);
        wv.fg_stroke = Stroke::new(1.0, t.text);
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Heading, semibold(16.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.interact_size = egui::vec2(24.0, 24.0);
        // Tooltips and other popups (menus set their own, see `menu_style`).
        s.spacing.menu_margin = egui::Margin::symmetric(12, 7);
        s.spacing.window_margin = egui::Margin::same(16);
        s.spacing.icon_width = 14.0;
        s.visuals.indent_has_left_vline = false;
        let mut scroll = egui::style::ScrollStyle::thin();
        scroll.interact_handle_opacity = 1.0;
        scroll.interact_background_opacity = 0.4;
        scroll.floating_width = 4.0;
        s.spacing.scroll = scroll;
        s.spacing.tooltip_width = 320.0;
    });
    // egui picks its style branch from the OS appearance; both branches get our palette.
    let style = ctx.global_style();
    ctx.set_style_of(egui::Theme::Light, Arc::clone(&style));
    ctx.set_style_of(egui::Theme::Dark, style);
}
