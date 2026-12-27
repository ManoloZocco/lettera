//! The round buttons on the edges of a table: its menu, and what adds rows and columns. They are there for
//! the table that has the cursor, and for the one under the pointer.

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation,
    Pixels, Point, Role, SharedString, Stateful, Window, anchored, canvas, div, point, prelude::*, px,
};
use lettera_doc::Axis;
use lettera_editor::{EditorView, TablePlace};
use lettera_theme::Palette;

use crate::format_bar::FormatBar;
use crate::look::color;
use crate::palette::Dismiss;
use crate::popup::Place;
use crate::shade::{Shade, Shaded as _};
use crate::tables::{Edit, EditTable, grow};
use crate::ui::{LIT, bare, hint, lit};
use crate::Environment;

const SIZE: Pixels = px(24.);

/// What is under the button that the mouse took.
struct Drag {
    axis: Axis,
    from: Pixels,
    /// How far the mouse goes for each row, or column.
    step: Pixels,
    by: i32,
}

pub(crate) struct Handles {
    keys: [FocusHandle; 4],
    /// Where they were when they were drawn.
    at: Option<TablePlace>,
    /// The cell under the pointer.
    over: Option<usize>,
    drag: Option<Drag>,
}

/// The names of the buttons: the menu, and what adds a column, a row, and both.
const NAMES: [(&str, &str); 4] =
    [("table-menu", "table.actions"), ("table-column", "table.addColumn"), ("table-row", "table.addRow"), ("table-both", "table.expandBoth")];

impl Handles {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { keys: std::array::from_fn(|_| cx.focus_handle()), at: None, over: None, drag: None }
    }

    /// Another document is in front.
    pub(crate) fn forget(&mut self) {
        (self.at, self.over, self.drag) = (None, None, None);
    }

    /// The first button, if they are there.
    pub(crate) fn first(&self) -> Option<&FocusHandle> {
        self.at.map(|_| &self.keys[0])
    }
}

/// How many rows a table has, and how many columns, from one of its cells.
fn lines(view: &EditorView, cell: usize) -> Option<(usize, usize)> {
    let cell = view.editor().state().doc().resolve(cell).ok()?;
    let table = cell.node(cell.depth().checked_sub(1)?);
    Some((table.child_count(), table.child(0)?.child_count()))
}

impl FormatBar {
    fn table_now(&self, window: &Window, cx: &App) -> Option<TablePlace> {
        let (view, _) = self.view.as_ref()?;
        let has_keys = view.focus_handle(cx).is_focused(window) || self.menu.is_some() || self.table.keys.iter().any(|key| key.is_focused(window));
        let view = view.read(cx);
        if !view.can_write() || view.editor().is_plain() || view.is_selecting() {
            return None;
        }
        let over = self.table.over.and_then(|cell| view.cell_place(cell));
        over.or_else(|| view.table_place(None).filter(|_| has_keys))
    }

    /// What they do is about the cell under the pointer.
    fn go_to_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(cell), Some((view, _))) = (self.table.over, &self.view) {
            view.update(cx, |view, cx| view.enter_cell(cell, window, cx));
        }
    }

    fn press_handle(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.table.at else { return };
        // It was dragged: when the mouse goes up is told elsewhere.
        if self.table.drag.as_ref().is_some_and(|drag| drag.by != 0) {
            return;
        }
        self.go_to_cell(window, cx);
        let edit = match ix {
            0 => {
                let texts = &cx.global::<Environment>().texts;
                let button = gpui::Bounds::centered_at(handle_center(0, &at), gpui::size(SIZE, SIZE));
                return self.open_menu(texts.get(NAMES[0].1), Self::table_edits(texts), Place::Under(button), window, cx);
            }
            1 => Edit::ColumnRight,
            2 => Edit::RowBelow,
            _ => Edit::Both,
        };
        self.give_keys(window, cx);
        window.dispatch_action(Box::new(EditTable(edit)), cx);
    }

    fn handle_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &self.table.keys;
        let Some(now) = keys.iter().position(|key| key.is_focused(window)) else { return };
        let next = match event.keystroke.key.as_str() {
            "right" | "down" => (now + 1) % keys.len(),
            "left" | "up" => (now + keys.len() - 1) % keys.len(),
            "home" => 0,
            "end" => keys.len() - 1,
            _ => return,
        };
        window.focus(&keys[next], cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn take(&mut self, ix: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let (Some(at), Some((view, _))) = (self.table.at, &self.view) else { return };
        let Some((rows, columns)) = lines(view.read(cx), at.pos) else { return };
        let (axis, from, all, count) = match ix {
            1 => (Axis::Vertical, event.position.x, at.table.size.width, columns),
            2 => (Axis::Horizontal, event.position.y, at.table.size.height, rows),
            _ => return,
        };
        self.table.drag = Some(Drag { axis, from, step: (all / count.max(1) as f32).max(px(16.)), by: 0 });
    }

    fn pointer_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.table.drag {
            let at = if drag.axis == Axis::Vertical { event.position.x } else { event.position.y };
            let by = ((at - drag.from) / drag.step).round() as i32;
            if drag.by != by {
                drag.by = by;
                cx.notify();
            }
            return;
        }
        // While its menu is open they stay where they are.
        let Some((view, _)) = self.view.as_ref().filter(|_| self.menu.is_none() && event.pressed_button.is_none()) else { return };
        let view = view.read(cx);
        let found = view.is_pointed().then(|| view.table_place(Some(event.position))).flatten().map(|place| place.pos);
        // The buttons are partly out of the table.
        let is_near = |at: &TablePlace| at.table.dilate(SIZE / 2.).contains(&event.position);
        let over = found.or_else(|| self.table.over.filter(|_| self.table.at.as_ref().is_some_and(is_near)));
        if over != self.table.over {
            self.table.over = over;
            cx.notify();
        }
    }

    fn pointer_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((axis, by)) = self.table.drag.as_ref().map(|drag| (drag.axis, drag.by)) else { return };
        // The click comes with it, and has to know.
        cx.defer_in(window, |this, _, cx| {
            this.table.drag = None;
            cx.notify();
        });
        if by == 0 {
            return;
        }
        self.go_to_cell(window, cx);
        if let Some((view, _)) = &self.view {
            view.update(cx, |view, cx| view.run(window, cx, |tr| grow(tr, axis, by)));
        }
        self.give_keys(window, cx);
    }

    fn handle(&self, ix: usize, label: SharedString, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let (edge, back) = (color(colors.primary).opacity(0.5), color(colors.accent));
        bare(NAMES[ix].0, label.clone(), colors)
            .debug_selector(|| NAMES[ix].0.into())
            .track_focus(&self.table.keys[ix])
            .group(LIT)
            .tooltip(hint(label))
            .size(SIZE)
            .rounded_full()
            .border_1()
            .border_color(color(colors.border).opacity(0.7))
            .bg(color(colors.background).opacity(0.85))
            .shade(Shade::Small)
            .hover(move |s| s.border_color(edge).bg(back))
            .occlude()
            // The keys stay in the text.
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event, window, cx| {
                window.prevent_default();
                this.take(ix, event, cx);
            }))
            .when(ix == 0, |button| button.aria_expanded(self.menu.is_some()))
            .child(lit(if ix == 0 { "ellipsis" } else { "plus" }, 14., colors))
            .on_click(cx.listener(move |this, _, window, cx| this.press_handle(ix, window, cx)))
    }

    pub(crate) fn table_handles(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.table.at = self.table_now(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let buttons = self.table.at.map(|at| {
            let shown = (0..NAMES.len()).filter(|ix| at.view.contains(&handle_center(*ix, &at)));
            let buttons = shown.map(|ix| {
                let place = handle_center(ix, &at) - point(SIZE / 2., SIZE / 2.);
                anchored().position(place).child(self.handle(ix, texts.get(NAMES[ix].1), colors, cx))
            });
            let count = self.table.drag.as_ref().filter(|drag| drag.by != 0).map(|drag| {
                let key = if drag.axis == Axis::Horizontal { "table.dragRows" } else { "table.dragCols" };
                let place = point(at.table.center().x - px(30.), at.table.top() - px(30.));
                let label = div().px_2().py_1().rounded_lg().border_1().border_color(color(colors.border)).bg(color(colors.popover)).shade(Shade::Medium);
                let text = texts.with(key, "count", &drag.by.to_string());
                anchored().position(place).child(label.text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.popover_foreground)).child(text))
            });
            div()
                .id("table-handles")
                .key_context("Overlay")
                .role(Role::Toolbar)
                .aria_label(texts.get("table.actions"))
                .aria_orientation(Orientation::Horizontal)
                .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.give_keys(window, cx)))
                .on_key_down(cx.listener(Self::handle_key))
                .children(buttons)
                .children(count)
                .into_any_element()
        });
        let this = cx.entity();
        let follow = canvas(
            |_, _, _| {},
            move |_, (), window, cx| {
                // The editor knows where the table and the picture are when it is painted.
                let bar = this.read(cx);
                if bar.table.at != bar.table_now(window, cx) || bar.picture.at != bar.picture_now(cx) {
                    let this = this.clone();
                    window.defer(cx, move |_, cx| this.update(cx, |_, cx| cx.notify()));
                }
                let (moved, up) = (this.clone(), this);
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Bubble {
                        // After the editor, that knows if the pointer is over it.
                        let (moved, event) = (moved.clone(), event.clone());
                        window.defer(cx, move |_, cx| moved.update(cx, |this, cx| this.pointer_moved(&event, cx)));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Bubble {
                        up.update(cx, |this, cx| this.pointer_up(window, cx));
                    }
                });
            },
        );
        buttons.into_iter().chain([follow.size_0().into_any_element()]).collect()
    }
}

/// The middle of each button: above the cell, and on the edges of the table.
fn handle_center(ix: usize, at: &TablePlace) -> Point<Pixels> {
    let table = at.table;
    match ix {
        0 => point(at.cell.center().x, at.cell.top()),
        1 => point(table.right(), table.center().y),
        2 => point(table.center().x, table.bottom()),
        _ => table.bottom_right(),
    }
}
