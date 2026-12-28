//! The box: the picture with its drawing tools, a text field and two buttons.

use bevy::prelude::*;
use nova_debug::bevy_egui::{egui, EguiContext, PrimaryEguiContext};

use crate::{
    marks::{self, Mark, MarkType},
    office::state_folder,
    speech::Speech,
    Draft, Phase, ReportTool,
};

/// The part of the screen that the picture can take, so the rest of the box
/// stays on screen.
const PICTURE_SHARE: egui::Vec2 = egui::vec2(0.8, 0.6);
const TEXT_ROWS: usize = 4;

/// What the user did in the box this frame.
#[derive(PartialEq, Eq)]
enum Choice {
    None,
    Send,
    Cancel,
}

/// Draw the box while it is open, and the line about the last report.
pub(crate) fn draw_report_tool(world: &mut World) {
    let Ok(context) = world
        .query_filtered::<&mut EguiContext, With<PrimaryEguiContext>>()
        .single(world)
    else {
        return;
    };
    let context = context.clone().get_mut().clone();
    let mut tool = world.resource_mut::<ReportTool>();
    if let Some(note) = tool.note() {
        draw_note(&context, note);
    }
    if let Phase::Writing(draft) = &mut tool.phase {
        let old = draft.text.chars().count();
        draft.hear();
        follow_words(&context, old, draft.text.chars().count());
    }
    match draw_box(&context, &mut tool) {
        Choice::None => {}
        Choice::Send => {
            if let Phase::Writing(draft) = std::mem::take(&mut tool.phase) {
                tool.phase = Phase::Sending(draft);
            }
        }
        // `read_keys` lets the clocks go on.
        Choice::Cancel => tool.phase = Phase::Closed,
    }
}

fn text_id() -> egui::Id {
    egui::Id::new("nova_report_text")
}

/// Keep a cursor that was at the end of the text there, so the user types after
/// the spoken words.
fn follow_words(context: &egui::Context, old: usize, new: usize) {
    let Some(mut state) = egui::TextEdit::load_state(context, text_id()) else {
        return;
    };
    let at_end = state
        .cursor
        .char_range()
        .is_none_or(|range| range.primary.index.0 == old);
    if new != old && at_end {
        let end = egui::text::CCursor::new(new);
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(context, text_id());
    }
}

fn draw_note(context: &egui::Context, note: &str) {
    egui::Area::new(egui::Id::new("nova_report_note"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 12.0])
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.label(note);
            });
        });
}

fn draw_box(context: &egui::Context, tool: &mut ReportTool) -> Choice {
    let Phase::Writing(draft) = &mut tool.phase else {
        return Choice::None;
    };
    let texture = draft.texture.get_or_insert_with(|| {
        let size = [
            draft.picture.width() as usize,
            draft.picture.height() as usize,
        ];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, draft.picture.as_raw());
        context.load_texture("nova_report", pixels, egui::TextureOptions::LINEAR)
    });
    let texture = egui::load::SizedTexture::from_handle(texture);
    let most = context.content_rect().size() * PICTURE_SHARE;
    let scale = (most / texture.size).min_elem();
    let size = texture.size * scale;

    let modal = egui::Modal::new(egui::Id::new("nova_report")).show(context, |ui| {
        ui.set_width(size.x);
        draw_tools(ui, draft);
        // Before the picture: the Enter that ends a text there sends nothing.
        let labels = draft.writes_on_picture();
        draw_picture(
            ui,
            draft,
            egui::load::SizedTexture::new(texture.id, size),
            scale,
        );
        ui.add_space(4.0);
        let field = ui.add(
            egui::TextEdit::multiline(&mut draft.text)
                .id(text_id())
                .hint_text("What is wrong?")
                .desired_rows(TEXT_ROWS)
                .desired_width(f32::INFINITY)
                .return_key(egui::KeyboardShortcut::new(
                    egui::Modifiers::SHIFT,
                    egui::Key::Enter,
                )),
        );
        // Keys always go into a text: this one, or the one on the picture.
        if !draft.writes_on_picture() {
            field.request_focus();
        }
        let enter = !labels
            && ui.input(|input| input.key_pressed(egui::Key::Enter) && !input.modifiers.shift);
        // The last words of a recording come after its end, so Enter ends it first.
        let speaks = draft.speech.is_some();
        let ready = !speaks && !draft.text.trim().is_empty();
        ui.horizontal(|ui| {
            let send = ui.add_enabled(ready, egui::Button::new("Send"));
            draw_speech(ui, draft, enter);
            let cancel = ui.button("Cancel");
            if let Some(error) = &draft.speech_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            } else if speaks {
                ui.weak("Enter stops the recording");
            } else {
                ui.weak("Enter sends, Shift+Enter starts a new line, Escape cancels");
            }
            if ready && (enter || send.clicked()) {
                Choice::Send
            } else if cancel.clicked() {
                Choice::Cancel
            } else {
                Choice::None
            }
        })
        .inner
    });
    modal.inner
}

/// The button that starts and stops the microphone of the Office.
fn draw_speech(ui: &mut egui::Ui, draft: &mut Draft, enter: bool) {
    let Some(speech) = &mut draft.speech else {
        if ui.button("Speak").clicked() {
            draft.speech_error = None;
            match state_folder() {
                Some(state) => draft.speech = Some(Speech::start(state)),
                None => draft.speech_error = Some("This system has no Office".to_owned()),
            }
        }
        return;
    };
    if speech.is_stopping() {
        ui.add_enabled(false, egui::Button::new("Writing ..."));
    } else if ui.button("Stop").clicked() || enter {
        speech.stop();
    }
}

fn draw_tools(ui: &mut egui::Ui, draft: &mut Draft) {
    ui.horizontal(|ui| {
        ui.heading("Report");
        ui.separator();
        for (kind, name) in MarkType::ALL {
            if ui.selectable_label(draft.mark_kind == kind, name).clicked() {
                draft.finish_mark();
                draft.mark_kind = kind;
            }
        }
        ui.separator();
        if ui
            .add_enabled(!draft.marks.is_empty(), egui::Button::new("Undo"))
            .clicked()
        {
            draft.marks.pop();
        }
    });
}

/// The picture with the marks. A drag on it draws, and a click with the text
/// tool starts a text there.
fn draw_picture(
    ui: &mut egui::Ui,
    draft: &mut Draft,
    texture: egui::load::SizedTexture,
    scale: f32,
) {
    let response = ui.add(egui::Image::new(texture).sense(egui::Sense::click_and_drag()));
    let corner = response.rect.min;
    let picture = egui::Rect::from_min_size(egui::Pos2::ZERO, response.rect.size() / scale);
    let pointer = response
        .interact_pointer_pos()
        .map(|at| picture.clamp(((at - corner) / scale).to_pos2()));
    // Where the button went down: a drag starts some points later.
    let origin = ui
        .input(|input| input.pointer.press_origin())
        .map(|at| picture.clamp(((at - corner) / scale).to_pos2()));
    let writes = draft.mark_kind == MarkType::Text;
    if let Some(at) = origin.filter(|_| response.drag_started() && !writes) {
        draft.finish_mark();
        draft.open_mark = Some(Mark::start(draft.mark_kind, at));
    }
    if let Some(at) = pointer {
        if writes && response.clicked() {
            draft.finish_mark();
            draft.open_mark = Some(Mark::start(MarkType::Text, at));
        } else if let Some(mark) = &mut draft.open_mark {
            mark.drag(at);
        }
    }
    if response.drag_stopped() {
        draft.finish_mark();
    }

    let marks = draft.marks.iter().chain(&draft.open_mark);
    let painter = ui.painter_at(response.rect);
    marks::paint(&painter, marks, picture.height(), corner, scale);

    if let Some(mark) = draft
        .open_mark
        .as_mut()
        .filter(|mark| mark.kind == MarkType::Text)
    {
        // Under the words, so the user sees them as the ticket shows them.
        let below = corner + mark.points[0].to_vec2() * scale + egui::vec2(0.0, 24.0);
        let size = egui::vec2(200.0, 20.0);
        let place = egui::Rect::from_min_size(below, size);
        // `put` would move the rest of the box up to here.
        let field = ui.place(
            response
                .rect
                .intersect(place.translate((response.rect.max - place.max).min(egui::Vec2::ZERO))),
            egui::TextEdit::singleline(&mut mark.text).hint_text("Text, then Enter"),
        );
        field.request_focus();
        if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            draft.finish_mark();
        }
    }
}
