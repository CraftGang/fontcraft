//! The filter rows the library's and the online browser's filter columns share.

use craft::egui::{Ui, Vec2};
use craft::i18n::Format;
use craft::ui::choice::{Radio, RadioGroup};
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::runtime::env::{Env, Label};
use craft::ui::style::TypeRole;

/// The room a count takes at a row's end, in lines of caption text.
const COUNT_ROOM: f32 = 2.5;

/// Shows a row's named control in the room its count leaves, so a long name is cut there (whole in
/// the control's tooltip) and never reaches the count.
pub(crate) fn named_in_room(ui: &mut Ui, control: impl FnOnce(&mut Ui)) {
    let line = Env::of(ui).tokens.typography.get(TypeRole::Caption).line_height;
    let room = (ui.available_width() - line * COUNT_ROOM).max(0.0);
    ui.allocate_ui(Vec2::new(room, 0.0), |ui| {
        ui.set_min_width(room);
        control(ui);
    });
}

/// A radio group named `label` of `rows`, each a value, its name and how many families it would
/// show, the number at the row's end and in the radio's description. A control high with no gap
/// between rows, as a list's rows stand.
pub(crate) fn radio_column<T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &mut Ui,
    label: Label,
    format: &Format,
    current: &mut T,
    rows: &[(T, Label, u64)],
) {
    RadioGroup::new(label, Bind::bound(current)).show(ui, |ui, _| {
        Stack::new().gap(Gap::None).show(ui, |ui, _| {
            for (value, name, count) in rows {
                let count = format.integer(*count);
                Row::new().fill_width().gap(Gap::None).show(ui, |ui, _| {
                    named_in_room(ui, |ui| {
                        Radio::new(value.clone()).label(name.clone()).description(count.clone()).tooltip(name.clone()).show(ui);
                    });
                    Text::new(count.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
                });
            }
        });
    });
}
