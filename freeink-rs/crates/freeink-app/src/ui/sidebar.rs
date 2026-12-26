use crate::state::{new_id, now_ms, FreeInkApp};
use crate::ui::{
    bar, bold, field, hint, icon_button, muted, paper_preview, primary, FOOT_HEIGHT, HEAD_HEIGHT,
};
use egui::{vec2, Align, Color32, Layout, Margin, RichText};
use freeink_core::duplicate_page;

pub fn draw_sidebar(app: &mut FreeInkApp, ctx: &egui::Context) {
    let ease = egui::emath::easing::cubic_out;
    let shown =
        ctx.animate_bool_with_easing(egui::Id::new("sidebar_shown"), app.sidebar_open, ease);
    if shown == 0. {
        return;
    }
    let fill = ctx.style().visuals.panel_fill;
    let id = egui::Id::new("freeink_sidebar");
    let mut panel = egui::SidePanel::left(id)
        .default_width(264.)
        .width_range(232.0..=(ctx.screen_rect().width() - 500.).clamp(232., 380.));
    let mut hidden = 0.;
    if shown < 1. {
        // It slides behind the left edge: another panel, so that this one keeps its width.
        let whole = egui::containers::panel::PanelState::load(ctx, id);
        let width = whole.map_or(264., |panel| panel.rect.width());
        hidden = width * (1. - shown);
        let moving = egui::SidePanel::left("sidebar_moving").resizable(false);
        panel = moving.exact_width(width - hidden);
    }
    let panel = panel.frame(egui::Frame::NONE.fill(fill));
    panel.show(ctx, |ui| {
        let mut place = ui.max_rect();
        place.min.x -= hidden;
        // The same id in both panels: the list stays where it was scrolled to.
        let inside = egui::UiBuilder::new()
            .max_rect(place)
            .layer_id(ui.layer_id());
        let mut inside = egui::Ui::new(ctx.clone(), id.with("inside"), inside);
        inside.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
        contents(app, ctx, &mut inside);
        ui.expand_to_include_rect(ui.max_rect());
    });
}

fn contents(app: &mut FreeInkApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    crate::ui::tour::mark(ui, "Notes", ui.max_rect());
    egui::TopBottomPanel::top("sidebar_head")
        .exact_height(HEAD_HEIGHT)
        .frame(bar(ctx))
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                crate::ui::topbar::logo(app, ui);
                ui.label(RichText::new("FreeInk").font(bold(20.)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    crate::ui::topbar::sidebar_button(app, ui);
                });
            });
        });
    egui::TopBottomPanel::bottom("sidebar_foot")
        .exact_height(FOOT_HEIGHT)
        .frame(bar(ctx))
        .show_inside(ui, |ui| foot(app, ui));
    let body = egui::Frame::NONE.inner_margin(Margin {
        left: 16,
        right: 16,
        top: 4,
        bottom: 8,
    });
    egui::CentralPanel::default()
        .frame(body)
        .show_inside(ui, |ui| notes(app, ui));
}

fn foot(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    ui.horizontal_centered(|ui| {
        let help = ui.button(format!("?   {}", app.t("Help")));
        crate::ui::tour::mark(ui, "Help", help.rect);
        if help.clicked() {
            app.show_help = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dark = ui.visuals().dark_mode;
            let name = app.t(if dark { "Light mode" } else { "Dark mode" });
            let theme = icon_button(ui, true, name, |p, c, stroke| {
                if dark {
                    p.circle_stroke(c, 3.8, stroke);
                    for i in 0..8 {
                        let ray = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                        p.line_segment([c + ray * 6.6, c + ray * 8.8], stroke);
                    }
                } else {
                    // A crescent: the outer edge of one circle, then back along another.
                    let arc = |x: f32, r: f32, from: f32, to: f32| {
                        (0..=16).map(move |i| {
                            let turn = from + (to - from) * i as f32 / 16.;
                            c + vec2(x, -x) + r * egui::Vec2::angled(turn)
                        })
                    };
                    let mut moon: Vec<_> = arc(0., 7.8, 0.15, 4.56).collect();
                    moon.extend(arc(3.4, 5.6, 3.55, 1.16));
                    p.add(egui::Shape::closed_line(moon, stroke));
                }
            });
            if theme.clicked() {
                app.dark = Some(!dark);
            }
        });
    });
}

/// Lower case and without Vietnamese accents, which few people type in a search.
fn plain(text: &str) -> String {
    let without_accent = |c| match c {
        'à'..='å' | 'ă' | 'ạ'..='ặ' => Some('a'),
        'è'..='ë' | 'ẹ'..='ệ' => Some('e'),
        'ì'..='ï' | 'ĩ' | 'ỉ'..='ị' => Some('i'),
        'ò'..='ö' | 'ơ' | 'ọ'..='ợ' => Some('o'),
        'ù'..='ü' | 'ũ' | 'ư' | 'ụ'..='ự' => Some('u'),
        'ý' | 'ỳ'..='ỹ' => Some('y'),
        'đ' => Some('d'),
        // Accents that are letters of their own, as in file names from a Mac.
        '\u{300}'..='\u{36f}' => None,
        c => Some(c),
    };
    text.to_lowercase()
        .chars()
        .filter_map(without_accent)
        .collect()
}

fn notes(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let new = primary(format!("+   {}", app.t("New note")));
    if ui.add_sized([ui.available_width(), 40.], new).clicked() {
        app.new_note_modal.title.clear();
        app.new_note_modal.open = true;
    }
    let hint = hint(ui, app.t("Search notes…"));
    field(
        ui,
        egui::TextEdit::singleline(&mut app.search_query)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
    ui.add_space(8.);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(app.t("My notes"))
                .font(bold(13.))
                .color(muted(ui)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(app.notes.len().to_string())
                    .size(13.)
                    .color(muted(ui)),
            );
        });
    });
    let query = app.search_query.trim();
    let q = if query.is_empty() {
        String::new()
    } else {
        plain(query)
    };
    let mut action = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            let mut found = false;
            for (i, note) in app.notes.iter().enumerate() {
                if !q.is_empty() && !plain(&note.title).contains(&q) {
                    continue;
                }
                found = true;
                let selected = i == app.current_note_idx;
                let (count, paper) = note.summary();
                ui.push_id(&note.id, |ui| {
                    let (row, response) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 58.), egui::Sense::click());
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    if !ui.is_rect_visible(row) {
                        return;
                    }
                    let title: std::borrow::Cow<'_, str> = if note.title.trim().is_empty() {
                        app.t("Untitled note").into()
                    } else {
                        (&note.title).into()
                    };
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            &title,
                        )
                    });
                    if selected || response.hovered() {
                        ui.painter().rect_filled(
                            row,
                            9.,
                            if selected {
                                ui.visuals().selection.bg_fill
                            } else {
                                ui.visuals().widgets.inactive.weak_bg_fill
                            },
                        );
                    }
                    let preview = egui::Rect::from_center_size(
                        row.left_center() + vec2(23., 0.),
                        vec2(25., 34.),
                    );
                    paper_preview(ui, preview, paper);
                    let text_rect =
                        egui::Rect::from_min_max(row.min + vec2(48., 11.), row.max - vec2(36., 6.));
                    let color = if selected {
                        ui.visuals().hyperlink_color
                    } else {
                        ui.visuals().text_color()
                    };
                    ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.add(
                            egui::Label::new(
                                RichText::new(title.as_ref()).color(color).font(bold(14.)),
                            )
                            .truncate()
                            .selectable(false)
                            .sense(egui::Sense::hover()),
                        );
                        let pages = match count {
                            0 => app.t("Damaged"),
                            1 => format!("1 {}", app.t("page")),
                            _ => format!("{count} {}", app.t("pages")),
                        };
                        let pages = match note.word {
                            Some(_) if count > 0 => format!("Word · {pages}"),
                            _ => pages,
                        };
                        ui.add(
                            egui::Label::new(RichText::new(pages).size(12.).color(muted(ui)))
                                .selectable(false),
                        );
                    });
                    let mut actions = |ui: &mut egui::Ui| {
                        crate::ui::roomy_menu(ui);
                        for (name, act) in [
                            ("Rename", SidebarAction::Rename(i)),
                            ("Duplicate", SidebarAction::Duplicate(i)),
                            ("Export", SidebarAction::Export(i)),
                        ] {
                            if ui.button(app.t(name)).clicked() {
                                action = Some(act);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        ui.menu_button(
                            RichText::new(app.t("Delete")).color(ui.visuals().error_fg_color),
                            |ui| {
                                crate::ui::roomy_menu(ui);
                                ui.spacing_mut().item_spacing.y = 8.;
                                ui.label(app.t("Delete this note permanently?"));
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(app.t("Delete")).color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(187, 52, 63)),
                                    )
                                    .clicked()
                                {
                                    action = Some(SidebarAction::Delete(i));
                                    ui.close_menu();
                                }
                            },
                        );
                    };
                    response.context_menu(&mut actions);
                    let menu_rect = egui::Rect::from_center_size(
                        row.right_center() - vec2(18., 0.),
                        vec2(32., 32.),
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(menu_rect)
                            .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
                        |ui| {
                            ui.spacing_mut().button_padding.x = 4.;
                            egui::menu::menu_custom_button(
                                ui,
                                egui::Button::new(RichText::new("•••").color(muted(ui)))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::NONE)
                                    .min_size(menu_rect.size()),
                                &mut actions,
                            )
                            .response
                            .on_hover_text(app.t("Options"));
                        },
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(title.as_ref())
                        .clicked()
                        && !selected
                    {
                        action = Some(SidebarAction::Switch(i));
                    }
                });
            }
            if !found {
                ui.colored_label(muted(ui), app.t("No matching notes"));
            }
        });
    if let Some(act) = action {
        match act {
            SidebarAction::Switch(i) => {
                app.switch_note(i);
            }
            SidebarAction::Export(i) => {
                if app.switch_note(i) {
                    app.open_export_modal();
                }
            }
            SidebarAction::Duplicate(i) => {
                if !app.leave_word() {
                    return;
                }
                app.commit_text_edit();
                let mut clone = match app.complete_note(i) {
                    Ok(note) => note,
                    Err(e) => return app.show_toast(e.to_string(), None, None),
                };
                clone.id = Some(new_id());
                clone.title = format!("{} ({})", clone.title, app.t("copy"));
                clone.created = now_ms();
                clone.modified = now_ms();
                clone.pages = clone
                    .pages
                    .iter()
                    .map(|p| duplicate_page(p, new_id))
                    .collect();
                app.add_note(clone);
                app.show_toast(app.t("Note duplicated"), None, None);
            }
            SidebarAction::Rename(i) => {
                if let Some(id) = app.notes[i].id.clone() {
                    app.rename_modal.note_id = id;
                    app.rename_modal.title = app.notes[i].title.clone();
                    app.rename_modal.open = true;
                }
            }
            SidebarAction::Delete(i) => app.delete_note(i),
        }
    }
}

enum SidebarAction {
    Switch(usize),
    Export(usize),
    Duplicate(usize),
    Rename(usize),
    Delete(usize),
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn no_button_covers_another() {
        use crate::{state::FreeInkApp, updater::UpdateStage};
        for lang in [freeink_core::Language::En, freeink_core::Language::Vi] {
            for size in [
                egui::vec2(1420., 920.),
                egui::vec2(760., 440.),
                egui::vec2(745., 440.),
            ] {
                let mut app = crate::state::tests::app();
                app.lang = lang;
                let ctx = egui::Context::default();
                crate::ui::configure(&ctx, &app.resources);
                let frame = |app: &mut FreeInkApp, size| {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    let mut output = ctx.run(input, |ctx| app.frame(ctx));
                    let window = output.viewport_output.remove(&egui::ViewportId::ROOT);
                    window.unwrap().repaint_delay.is_zero()
                };
                frame(&mut app, size);
                app.sidebar_open = true;
                // The window without room leaves the sidebar as narrow as it can be dragged.
                for _ in 0..15 {
                    frame(&mut app, egui::vec2(600., 440.));
                }
                // The button for updates is there from the first look to the end.
                app.updater.shown = true;
                let offer = crate::updater::UpdateOffer {
                    version: "9.9.9".into(),
                    asset_name: String::new(),
                    download_url: String::new(),
                    size: 12_000_000,
                    digest: String::new(),
                };
                let half = UpdateStage::Downloading {
                    offer: offer.clone(),
                    percent: 50,
                };
                let ready = UpdateStage::ReadyToInstall {
                    offer,
                    new: Default::default(),
                };
                let failed = UpdateStage::Error("x".into());
                for stage in [
                    UpdateStage::Checking,
                    half,
                    ready,
                    UpdateStage::InStore,
                    failed,
                    UpdateStage::Idle,
                ] {
                    app.updater.stage = stage;
                    let moving = (0..30).map(|_| frame(&mut app, size)).last().unwrap();
                    // Nothing draws the window again and again when all is in its place.
                    let checking = matches!(app.updater.stage, UpdateStage::Checking);
                    assert_eq!(moving, checking, "{:?}", app.updater.stage);
                    let update = egui::Id::new("update_button");
                    let shown = ctx
                        .read_response(update)
                        .is_some_and(|b| b.rect.width() >= 34.);
                    let idle = matches!(app.updater.stage, UpdateStage::Idle);
                    assert_eq!(shown, !idle, "{:?}", app.updater.stage);
                    let layer = egui::LayerId::background();
                    let buttons: Vec<_> = ctx.viewport(|v| {
                        let widgets = v.prev_pass.widgets.get_layer(layer);
                        let small = widgets.filter(|w| {
                            (w.sense.senses_click() || w.id == update) && w.rect.height() < 50.
                        });
                        small.map(|w| w.rect).collect()
                    });
                    assert!(buttons.len() > 20);
                    for (i, a) in buttons.iter().enumerate() {
                        for b in &buttons[i + 1..] {
                            let both = a.intersect(*b);
                            let apart = both.width() < 1. || both.height() < 1.;
                            let inside = a.contains_rect(*b) || b.contains_rect(*a);
                            assert!(apart || inside, "{lang:?} {size:?}: {a} and {b}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_search_needs_no_accents() {
        let vowels = [
            ("a", "áàảãạăắằẳẵặâấầẩẫậ"),
            ("e", "éèẻẽẹêếềểễệ"),
            ("i", "íìỉĩị"),
            ("o", "óòỏõọôốồổỗộơớờởỡợ"),
            ("u", "úùủũụưứừửữự"),
            ("y", "ýỳỷỹỵ"),
            ("d", "đ"),
        ];
        for (letter, accented) in vowels {
            let expected = letter.repeat(accented.chars().count());
            assert_eq!(plain(accented), expected);
            assert_eq!(plain(&accented.to_uppercase()), expected);
        }
        assert_eq!(plain("Ba\u{300}i gia\u{309}ng 1"), "bai giang 1");
        assert_eq!(plain("Größe 数学 ×÷"), "große 数学 ×÷");
    }
}
