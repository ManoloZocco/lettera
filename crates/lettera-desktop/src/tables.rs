//! What can be done to a table: the commands of its menu, and the panel with its look.

use std::rc::Rc;

use gpui::{Action, AnyElement, Context, Div, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*, px};
use lettera_doc::commands::{self, Done};
use lettera_doc::{Axis, Bias, Node, Transaction, node_def};
use lettera_editor::EditorView;
use lettera_model::{Attrs, NodeType, Value};
use lettera_theme::Palette;

use crate::scrollbar::Scrolls as _;
use crate::ui::Disabled as _;
use crate::LetteraWindow;
use crate::icons::sized;
use crate::look::color;
use crate::side::Panel;
use crate::ui::{Step, bare, under_caption, steps, toggled};

/// A command of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    Duplicate(Axis),
    Clear(Axis),
    Paint(Axis),
    ClearStyle,
    Look,
    DeleteRow,
    DeleteColumn,
    DeleteTable,
    /// Adds a row and a column.
    Both,
}

/// Those of the menu, with their names, and if there is a line above.
pub const EDITS: [(Edit, &str, bool); 15] = [
    (Edit::RowAbove, "table.insertRowAbove", false),
    (Edit::RowBelow, "table.insertRowBelow", false),
    (Edit::ColumnLeft, "table.insertColumnLeft", false),
    (Edit::ColumnRight, "table.insertColumnRight", false),
    (Edit::Duplicate(Axis::Horizontal), "table.duplicateRow", true),
    (Edit::Duplicate(Axis::Vertical), "table.duplicateColumn", false),
    (Edit::Clear(Axis::Horizontal), "table.clearRow", false),
    (Edit::Clear(Axis::Vertical), "table.clearColumn", false),
    (Edit::Paint(Axis::Horizontal), "table.rowBackground", true),
    (Edit::Paint(Axis::Vertical), "table.columnBackground", false),
    (Edit::ClearStyle, "table.clearStyle", false),
    (Edit::Look, "table.tableSettings", true),
    (Edit::DeleteRow, "table.deleteRow", true),
    (Edit::DeleteColumn, "table.deleteColumn", false),
    (Edit::DeleteTable, "table.deleteTable", true),
];

/// Changes the table that the cursor is in.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = lettera, no_json)]
pub struct EditTable(pub Edit);

/// Puts a table with a row of headers where the cursor is.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = lettera, no_json)]
pub struct InsertTable {
    pub rows: usize,
    pub columns: usize,
}

impl Default for InsertTable {
    fn default() -> Self {
        Self { rows: 2, columns: 2 }
    }
}

/// The size that is in what someone looks for: `tabella 4x3`.
pub fn size_in(query: &str) -> Option<InsertTable> {
    let text = query.trim_end();
    let columns: String = text.chars().rev().take_while(char::is_ascii_digit).collect();
    let before = text[..text.len() - columns.len()].trim_end().strip_suffix(['x', 'X', '×'])?.trim_end();
    let rows: String = before.chars().rev().take_while(char::is_ascii_digit).collect();
    let number = |digits: String| digits.chars().rev().collect::<String>().parse().ok().filter(|n| (1..=50).contains(n));
    Some(InsertTable { rows: number(rows)?, columns: number(columns)? })
}

/// The colour behind the cells, as today's app writes it: it follows the theme.
const PAINT: &str = "var(--secondary)";

fn paint(tr: &mut Transaction, axis: Axis, value: Value) -> Done {
    commands::select_line(tr, axis)?;
    commands::set_cell_attribute(tr, "backgroundColor", &value)?;
    Ok(true)
}

/// Adds that many rows after the one of the cursor, or columns; or takes away the last ones, if they are empty.
pub(crate) fn grow(tr: &mut Transaction, axis: Axis, by: i32) -> Done {
    if by < 0 {
        return commands::trim_table(tr, axis, by.unsigned_abs() as usize);
    }
    let mut done = false;
    for _ in 0..by.min(50) {
        done |= if axis == Axis::Horizontal { commands::add_row(tr, Bias::After)? } else { commands::add_column(tr, Bias::After)? };
    }
    Ok(done)
}

fn edit(tr: &mut Transaction, edit: Edit) -> Done {
    if !commands::in_table(tr) {
        return Ok(false);
    }
    match edit {
        Edit::RowAbove => commands::add_row(tr, Bias::Before),
        Edit::RowBelow => commands::add_row(tr, Bias::After),
        Edit::ColumnLeft => commands::add_column(tr, Bias::Before),
        Edit::ColumnRight => commands::add_column(tr, Bias::After),
        Edit::Duplicate(axis) => commands::duplicate_line(tr, axis),
        Edit::Clear(axis) => {
            commands::select_line(tr, axis)?;
            commands::delete_cell_selection(tr)
        }
        Edit::Paint(axis) => paint(tr, axis, Value::String(PAINT.into())),
        Edit::ClearStyle => paint(tr, Axis::Horizontal, Value::Null),
        Edit::Look => Ok(false),
        Edit::DeleteRow => commands::delete_row(tr),
        Edit::DeleteColumn => commands::delete_column(tr),
        Edit::DeleteTable => commands::delete_table(tr),
        Edit::Both => Ok(commands::add_column(tr, Bias::After)? | commands::add_row(tr, Bias::After)?),
    }
}

fn set(view: &mut EditorView, name: &str, value: Value, window: &mut Window, cx: &mut Context<EditorView>) {
    let mut attrs = Attrs::new();
    attrs.insert(name, value);
    view.run(window, cx, |tr| commands::update_attributes(tr, node_def(&NodeType::Table)?, &attrs));
}

/// The colours for the lines. The first is the one of the tables that nobody changed.
const COLORS: [&str; 8] = ["#d0d0d0", "#000000", "#6b7280", "#2563eb", "#16a34a", "#d97706", "#dc2626", "#9333ea"];

/// A number of the look: its name in the document, that in the texts, the least, the most and the step.
const NUMBERS: [(&str, &str, f64, f64, f64, f64); 3] = [
    ("padding", "table.settings.padding", 0., 32., 1., 8.),
    ("lineHeight", "table.settings.lineHeight", 1., 2.5, 0.1, 1.4),
    ("borderWidth", "table.settings.borderWidth", 0., 8., 1., 1.),
];

/// The things to choose from: the value, its name, and its icon if it has one.
type Way = (&'static str, &'static str, Option<&'static str>);

const BORDERS: [Way; 3] = [("all", "table.bordersAll", None), ("horizontal", "table.bordersHorizontal", None), ("none", "table.bordersNone", None)];
const ALIGN: [Way; 3] = [
    ("left", "table.settings.alignLeft", Some("align-left")),
    ("center", "table.settings.alignCenter", Some("align-center")),
    ("right", "table.settings.alignRight", Some("align-right")),
];
const VALIGN: [Way; 3] = [
    ("top", "table.settings.valignTop", Some("align-vertical-justify-start")),
    ("middle", "table.settings.valignMiddle", Some("align-vertical-justify-center")),
    ("bottom", "table.settings.valignBottom", Some("align-vertical-justify-end")),
];

/// One of some buttons of which one is chosen.
fn choice((id, ix): (&'static str, usize), label: SharedString, selected: bool, colors: &Palette) -> Stateful<Div> {
    bare((id, ix), label, colors).tab_index(0).debug_selector(|| format!("{id}-{ix}")).aria_toggled(toggled(selected))
}

/// What cannot be used now is there, but faint.
fn off(control: Stateful<Div>, is_off: bool) -> Stateful<Div> {
    if !is_off {
        return control;
    }
    control.opacity(0.4).cursor_default().tab_stop(false).disabled()
}

/// The table that the cursor is in.
pub fn table_of(view: &EditorView) -> Option<Node> {
    let state = view.editor().state();
    let (_, head) = state.selection().anchor_head(state.doc());
    let at = state.doc().resolve(head).ok()?;
    let depth = (1..=at.depth()).rev().find(|depth| at.node(*depth).kind() == &NodeType::Table)?;
    Some(at.node(depth).clone())
}

impl LetteraWindow {
    pub(crate) fn edit_table(&mut self, what: Edit, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let Some(view) = self.active_view(window, cx).filter(|view| table_of(view.read(cx)).is_some()) else {
            // The keys can be of something else.
            return cx.propagate();
        };
        if what == Edit::Look {
            return self.open_panel(Panel::Table, cx);
        }
        view.update(cx, |view, cx| view.run(window, cx, |tr| edit(tr, what)));
    }

    pub(crate) fn insert_table(&mut self, size: &InsertTable, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let Some(view) = self.active_view(window, cx).filter(|view| !view.read(cx).editor().is_plain()) else { return };
        view.update(cx, |view, cx| view.run(window, cx, |tr| commands::insert_table(tr, size.rows, size.columns, true)));
    }

    /// The look of the table that the cursor is in.
    pub(crate) fn table_panel(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = self.active_view(window, cx);
        let Some((view, table)) = view.and_then(|view| Some((view.clone(), table_of(view.read(cx))?))) else {
            return div().into_any_element();
        };
        let texts = self.texts(cx);
        let text = |name: &str| match table.attrs().get(name) {
            Some(Value::String(text)) => text.clone(),
            _ => String::new(),
        };
        let has_lines = text("borderStyle") != "none";
        let row = |name: &str, what: AnyElement| under_caption(texts.get(name), colors).child(what).into_any_element();
        let numbers = NUMBERS.map(|(name, label, least, most, by, usual)| {
            let now = match table.attrs().get(name) {
                Some(Value::Number(now)) => *now,
                _ => usual,
            };
            let view = view.clone();
            // Without lines, how thick they are is not to choose.
            let is_off = name == "borderWidth" && !has_lines;
            let step: Step = Rc::new(move |up, window, cx| {
                if is_off {
                    return;
                }
                // Without the crumbs of the sum: 1.5000000000000002.
                let next = ((now + if up { by } else { -by }) * 10.).round() / 10.;
                view.update(cx, |view, cx| set(view, name, Value::Number(next.clamp(least, most)), window, cx));
            });
            let steps = steps(label, texts.get(label), (now, now.to_string().into()), (least, most), step, colors);
            let steps = steps.h(px(26.)).justify_between().text_size(px(12.)).border_1().border_color(color(colors.control_border)).bg(color(colors.background));
            row(label, off(steps, is_off).into_any_element())
        });
        let [padding, line_height, width] = numbers;
        let choices = |name: &'static str, label: &'static str, ways: [Way; 3]| {
            let now = text(name);
            let buttons = ways.into_iter().enumerate().map(|(ix, (value, key, picture))| {
                let (view, selected, says) = (view.clone(), now == value || now.is_empty() && ix == 0, texts.get(key));
                let tint = color(if selected { colors.foreground } else { colors.muted_foreground });
                choice((label, ix), says.clone(), selected, colors)
                    .flex_1()
                    .text_size(px(11.))
                    .text_color(tint)
                    .when(selected, |button| button.bg(color(colors.foreground).opacity(0.05)).font_weight(FontWeight::MEDIUM))
                    .map(|button| match picture {
                        Some(picture) => button.child(sized(picture, 13., tint)),
                        None => button.child(says),
                    })
                    .on_click(move |_, window, cx| view.update(cx, |view, cx| set(view, name, Value::String(value.into()), window, cx)))
            });
            let group = div().id(label).role(Role::Group).aria_label(texts.get(label)).flex().gap_1().children(buttons);
            row(label, group.into_any_element())
        };
        let borders = choices("borderStyle", "table.settings.borderStyle", BORDERS);
        let (align, valign) = (choices("align", "table.settings.align", ALIGN), choices("valign", "table.settings.valign", VALIGN));
        let colors_of_lines = {
            let (label, now) = ("table.settings.borderColor", text("borderColor"));
            // One chosen in today's app can be any.
            let other = (!now.is_empty() && !COLORS.contains(&now.as_str())).then(|| SharedString::from(now.clone()));
            let all = COLORS.into_iter().map(SharedString::from).chain(other);
            let swatches = all.enumerate().map(|(ix, value)| {
                let (view, selected) = (view.clone(), *value == now || now.is_empty() && ix == 0);
                let fill = if ix == 0 { Some(color(colors.border)) } else { lettera_editor::parse_color(&value) };
                let swatch = choice((label, ix), texts.with("colorPicker.swatch", "color", &value), selected, colors)
                    .size(px(24.))
                    .rounded_full()
                    .border_2()
                    .border_color(if selected { color(colors.primary) } else { color(colors.border) })
                    .bg(fill.unwrap_or(gpui::transparent_black()));
                if !has_lines {
                    return off(swatch, true);
                }
                swatch.on_click(move |_, window, cx| view.update(cx, |view, cx| set(view, "borderColor", Value::String(value.to_string()), window, cx)))
            });
            let group = div().id(label).role(Role::Group).aria_label(texts.get(label)).flex().flex_wrap().gap_1().children(swatches);
            row(label, group.into_any_element())
        };
        div()
            .id("table-panel")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .p_3()
            .children([padding, line_height, borders, colors_of_lines, width, align, valign])
            .scrolled("bar")
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_read_in_what_is_looked_for() {
        let size = |query| size_in(query).map(|size| (size.rows, size.columns));
        assert_eq!(size("tabella 4x3"), Some((4, 3)));
        assert_eq!(size("12 × 10 "), Some((12, 10)));
        for query in ["tabella", "x3", "4x", "0x3", "4x99", "", "è3"] {
            assert_eq!(size(query), None, "{query}");
        }
    }
}
