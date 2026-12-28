//! The building blocks of a settings page: tabs, page header, card, section title and rows.
//! Every measure lives here, so all the pages line up.

use egui::{Align, Align2, Layout, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::icons;
use crate::theme::{self, Tokens};

/// Tabs with an icon each and a line under all of them; the open one is in the accent.
pub fn tabs(ui: &mut Ui, tabs: &[(&str, &str)], open: &mut usize) {
    const H: f32 = 44.0;
    let t = Tokens::get(ui.ctx());
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::hover());
    ui.painter()
        .hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, t.separator));
    let mut x = bar.left();
    for (i, (icon, label)) in tabs.iter().enumerate() {
        let on = *open == i;
        let text = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), theme::medium(13.0), t.text);
        let w = 12.0 + 16.0 + 8.0 + text.size().x + 12.0;
        let r = Rect::from_min_size(pos2(x, bar.top()), vec2(w, H));
        let resp = ui.interact(r, ui.id().with(("form-tab", i)), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *label)
        });
        if resp.clicked() {
            *open = i;
        }
        let color = if on {
            t.accent_ink
        } else if resp.hovered() || resp.has_focus() {
            t.text
        } else {
            t.text_dim
        };
        let y = r.center().y;
        let icon_rect = Rect::from_center_size(pos2(x + 20.0, y), vec2(16.0, 16.0));
        icons::paint(ui, icon_rect, icon, 16.0, color);
        ui.painter().text(
            pos2(x + 36.0, y),
            Align2::LEFT_CENTER,
            label,
            theme::medium(13.0),
            color,
        );
        if on {
            ui.painter()
                .hline(r.x_range(), bar.bottom(), Stroke::new(2.0, t.accent));
        }
        x += w + 4.0;
    }
}

/// The page's icon and title, a line about it, and a separator.
pub fn page_header(ui: &mut Ui, icon: &str, title: &str, about: &str) {
    let t = Tokens::get(ui.ctx());
    heading(ui, icon, 20.0, title, 20.0, about);
    ui.add_space(12.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        Stroke::new(1.0, t.separator),
    );
    ui.add_space(20.0);
}

/// A white card for one group of settings: its title, then its rows.
pub fn card(ui: &mut Ui, icon: &str, title: &str, about: &str, rows: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.separator))
        .corner_radius(t.radius_lg)
        .inner_margin(egui::Margin {
            left: 20,
            right: 20,
            top: 20,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            heading(ui, icon, 16.0, title, 16.0, about);
            ui.add_space(12.0);
            rows(ui);
        });
    ui.add_space(16.0);
}

/// One setting: name and explanation on the left, `control` centred on the right in a space
/// `control_w` wide. A line above separates it from the title or the row before.
pub fn row(ui: &mut Ui, name: &str, about: &str, control_w: f32, control: impl FnOnce(&mut Ui)) {
    const PAD: f32 = 12.0;
    const GAP: f32 = 3.0;
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width();
    let wrap = (width - control_w - 24.0).max(80.0);
    let p = ui.painter();
    let name = p.layout(name.to_owned(), theme::medium(13.0), t.text, wrap);
    let about = (!about.is_empty()).then(|| {
        p.layout(
            about.to_owned(),
            egui::FontId::proportional(12.0),
            t.text_faint,
            wrap,
        )
    });
    let text_h = name.size().y + about.as_ref().map_or(0.0, |g| GAP + g.size().y);
    let (rect, _) =
        ui.allocate_exact_size(vec2(width, (text_h + 2.0 * PAD).max(52.0)), Sense::hover());
    let p = ui.painter();
    p.hline(rect.x_range(), rect.top(), Stroke::new(1.0, t.separator));
    let mut y = rect.center().y - text_h / 2.0;
    let name_h = name.size().y;
    p.galley(pos2(rect.left(), y), name, t.text);
    y += name_h + GAP;
    if let Some(about) = about {
        p.galley(pos2(rect.left(), y), about, t.text_faint);
    }
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.with_min_x(rect.right() - control_w))
            .layout(Layout::right_to_left(Align::Center)),
    );
    // Every kind of control comes out 28 high with the same corners.
    right.spacing_mut().item_spacing.x = 8.0;
    right.spacing_mut().interact_size.y = 28.0;
    let radius = egui::CornerRadius::same(t.radius as u8);
    let w = &mut right.visuals_mut().widgets;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = radius;
    }
    control(&mut right);
}

fn heading(ui: &mut Ui, icon: &str, icon_size: f32, title: &str, size: f32, about: &str) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), size + 8.0), Sense::hover());
    let y = r.center().y;
    let icon_rect = Rect::from_center_size(
        pos2(r.left() + icon_size / 2.0, y),
        vec2(icon_size, icon_size),
    );
    icons::paint(ui, icon_rect, icon, icon_size, t.accent);
    ui.painter().text(
        pos2(r.left() + icon_size + 8.0, y),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(size),
        t.text,
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(about)
            .font(egui::FontId::proportional(12.0))
            .color(t.text_faint),
    );
}
