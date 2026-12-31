//! The Shots page: every widget in a named cell, for the documentation screenshots.
//!
//! `tools/screenshots.ps1` starts the gallery with `GUI_SHOTS=<file>`; the gallery opens on this
//! page, writes the logical-pixel rectangle of every cell to that file once they are all laid
//! out and settled, and the script crops one PNG per cell from the screen.

use super::*;

/// Cell names, in page order. The PNG is `<name>.png`.
pub const SHOTS: &[&str] = &[
    "button",
    "button-tones",
    "button-variants",
    "icon-button",
    "checkbox",
    "radio",
    "toggle",
    "slider",
    "range-slider",
    "text-input",
    "text-area",
    "select",
    "badge",
    "progress",
    "avatar",
    "spinner",
    "tabs",
    "accordion",
    "table",
    "card",
    "list-view",
    "menu",
    "dialog",
    "separator",
    "density",
];

fn cell(name: &'static str, body: impl Into<Element<Msg>>) -> Element<Msg> {
    div()
        .name(format!("shot:{name}"))
        .p(4.0)
        .rounded(2.0)
        .bg(t::surface())
        .child(body.into())
}

const TONES: [Tone; 8] = [
    Tone::Primary,
    Tone::Secondary,
    Tone::Accent,
    Tone::Neutral,
    Tone::Info,
    Tone::Success,
    Tone::Warning,
    Tone::Error,
];

impl Gallery {
    pub(crate) fn shots_page(&self) -> Element<Msg> {
        let col = || div().flex_col().gap(3.0);
        let row = || div().flex_row().items_center().gap(3.0);
        let clicked = || Msg::Clicked;
        let cells: Vec<Element<Msg>> = vec![
            cell("button", row().child(w::button("Save", clicked()))),
            cell(
                "button-tones",
                div().flex_row().flex_wrap().w(110.0).gap(2.0).children(
                    TONES
                        .iter()
                        .map(|t| w::button(format!("{t:?}"), clicked()).tone(*t)),
                ),
            ),
            cell(
                "button-variants",
                row()
                    .child(w::button("Solid", clicked()))
                    .child(w::button("Soft", clicked()).soft())
                    .child(w::button("Ghost", clicked()).ghost())
                    .child(w::button("Disabled", clicked()).disabled(true)),
            ),
            cell(
                "icon-button",
                row()
                    .child(w::icon_button(gui::core::icon_svg(X_SVG), clicked()))
                    .child(w::icon_button(gui::core::icon_svg(X_SVG), clicked()).ghost())
                    .child(w::button("Close", clicked()).icon(gui::core::icon_svg(X_SVG))),
            ),
            cell(
                "checkbox",
                col()
                    .child(w::checkbox("Checked", true, |v| Msg::Check(0, v)))
                    .child(w::checkbox("Unchecked", false, |v| Msg::Check(1, v)))
                    .child(w::checkbox("Disabled", true, |v| Msg::Check(2, v)).disabled(true)),
            ),
            cell(
                "radio",
                col()
                    .child(w::radio("One", true, Msg::Radio(0)))
                    .child(w::radio("Two", false, Msg::Radio(1))),
            ),
            cell(
                "toggle",
                col()
                    .child(w::toggle("On", true, Msg::Toggle))
                    .child(w::toggle("Off", false, Msg::Toggle)),
            ),
            cell(
                "slider",
                div().w(60.0).child(w::slider(0.6, |v, _| Msg::Volume(v))),
            ),
            cell(
                "range-slider",
                div().w(80.0).child(
                    range_slider(&self.ranges[0], |v, c| Msg::Range(0, v, c))
                        .range(0.0, 100.0)
                        .pips(w::Pips::Ends),
                ),
            ),
            cell(
                "text-input",
                w::text_input(&self.sample, Msg::Sample)
                    .placeholder("Type here")
                    .width(200.0),
            ),
            cell(
                "text-area",
                w::text_area(&self.sample, Msg::Sample).rows(3).width(200.0),
            ),
            cell(
                "select",
                w::select(["Small", "Medium", "Large"])
                    .selected(1)
                    .width(36.0)
                    .on_toggle(clicked())
                    .on_pick(|_| Msg::Clicked),
            ),
            cell(
                "badge",
                row().children(TONES.iter().map(|t| w::badge(format!("{t:?}")).tone(*t))),
            ),
            cell(
                "progress",
                div()
                    .flex_col()
                    .gap(3.0)
                    .w(60.0)
                    .child(w::progress(0.3))
                    .child(w::progress(0.7).tone(Tone::Success)),
            ),
            cell(
                "avatar",
                row()
                    .child(w::avatar("AB").tone(Tone::Primary))
                    .child(w::avatar("CD").tone(Tone::Accent).diameter(11.0)),
            ),
            cell("spinner", w::spinner()),
            cell(
                "tabs",
                w::tabs(["Overview", "Details", "Settings"], 1, Msg::Tab),
            ),
            cell(
                "accordion",
                div().w(70.0).child(w::accordion(
                    "Section",
                    true,
                    w::muted("Body of the section."),
                    clicked(),
                )),
            ),
            cell(
                "table",
                div().w(120.0).child(
                    w::table(["Name", "Status", "Score"])
                        .rows([["Alpha", "Active", "91"], ["Beta", "Paused", "64"]])
                        .weights([2.0, 1.0, 1.0]),
                ),
            ),
            cell(
                "card",
                div()
                    .w(70.0)
                    .child(w::card("Title", w::muted("Card body text."))),
            ),
            cell(
                "list-view",
                div().w(60.0).child(w::list_view(
                    ["One", "Two", "Three"],
                    Some(1),
                    24.0,
                    Msg::Pick,
                )),
            ),
            cell(
                "menu",
                w::menu([
                    w::menu_item("Rename", Msg::MenuPick("rename")),
                    w::menu_item("Duplicate", Msg::MenuPick("duplicate")),
                ])
                .width(36.0),
            ),
            cell(
                "dialog",
                w::dialog(
                    "Delete project?",
                    w::muted("This cannot be undone."),
                    Msg::Dialog(false),
                )
                .action(w::button("Cancel", clicked()).tone(Tone::Neutral).soft())
                .action(w::button("Delete", clicked()).tone(Tone::Error))
                .width(80.0),
            ),
            cell(
                "separator",
                div()
                    .w(60.0)
                    .flex_col()
                    .gap(3.0)
                    .child(w::label("Above"))
                    .child(w::separator())
                    .child(w::label("Below")),
            ),
            cell(
                "density",
                col().children([Size::Sm, Size::Md, Size::Lg].map(|s| {
                    row()
                        .child(w::button("Button", clicked()))
                        .child(w::checkbox("Check", true, |v| Msg::Check(0, v)))
                        .sized(s)
                })),
            ),
        ];
        self.write_shots();
        div()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(4.0)
            .children(cells)
    }

    /// Once every cell has a rectangle and they stop moving, write them out (once per change).
    fn write_shots(&self) {
        let Some(path) = &self.shots else { return };
        let rects: Vec<(&str, gui::core::Rect)> = SHOTS
            .iter()
            .filter_map(|n| rect_of(&format!("shot:{n}")).map(|r| (*n, r)))
            .collect();
        if rects.len() != SHOTS.len() {
            return;
        }
        let mut json = String::from("{\n");
        for (i, (n, r)) in rects.iter().enumerate() {
            json += &format!(
                "  \"{n}\": [{:.2}, {:.2}, {:.2}, {:.2}]{}\n",
                r.x,
                r.y,
                r.w,
                r.h,
                if i + 1 < rects.len() { "," } else { "" }
            );
        }
        json += "}\n";
        if self.shots_json.borrow().as_str() != json {
            if std::fs::write(path, &json).is_ok() {
                *self.shots_json.borrow_mut() = json;
            }
        }
    }
}
