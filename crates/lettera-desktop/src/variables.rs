//! The variables of a project in its documents. Their values are in the file of the project.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{Context, Entity, Focusable as _, Subscription, Window, div, px};
use lettera_editor::{EditorEvent, EditorView};
use lettera_model::Value;
use lettera_theme::Palette;
use lettera_workspace::panes::TabId;

use crate::look::{self, color};
use crate::manuscript::{project_of, set_variable, variables};
use crate::notices::Mood;
use crate::palette::{Dismiss, field_style};
use crate::window::{LetteraWindow, home};

/// Where the value of a variable is being written, over it.
pub(crate) struct Field {
    tab: TabId,
    pos: usize,
    key: String,
    old: String,
    project: PathBuf,
    field: Entity<EditorView>,
    _events: [Subscription; 2],
}

impl LetteraWindow {
    /// Gives the editors the values that the projects of their documents have now.
    pub(crate) fn variables_changed(&self, cx: &mut Context<Self>) {
        let mut known: HashMap<Option<PathBuf>, Rc<BTreeMap<_, _>>> = HashMap::new();
        for (id, shown) in &self.shown {
            let Some(tab) = self.panes.tab(*id).filter(|tab| !tab.content.is_plain()) else { continue };
            let project = home(tab).and_then(project_of);
            let values = known.entry(project.clone()).or_insert_with(|| Rc::new(project.and_then(|project| variables(&project)).unwrap_or_default()));
            let values = Some(values.clone());
            shown.view.update(cx, |view, cx| view.set_variables(values, cx));
        }
    }

    /// Lets the user write another value for a variable. Out of a project it has none.
    pub(crate) fn edit_variable(&mut self, tab: TabId, pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(shown), Some(project)) = (self.shown.get(&tab), self.panes.tab(tab).and_then(home).and_then(project_of)) else { return };
        let key = shown.view.read(cx).editor().state().doc().node_at(pos).and_then(|node| match node.attrs().get("key") {
            Some(Value::String(key)) => Some(key.clone()),
            _ => None,
        });
        let Some(key) = key else { return };
        let old = variables(&project).and_then(|all| all.get(&key).cloned()).unwrap_or_default();
        let Ok(doc) = lettera_doc::plain::document(&old) else { return };
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let label = key.clone();
        let field = cx.new(|cx| {
            let mut field = EditorView::field(doc, label, "", style, window, cx);
            field.select(lettera_doc::Selection::All, window, cx);
            field
        });
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if matches!(event, EditorEvent::Submitted) {
                this.end_variable(true, window, cx);
            }
        });
        let focus = field.focus_handle(cx);
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |this, window, cx| this.end_variable(true, window, cx));
        self.variable = Some(Field { tab, pos, key, old, project, field, _events: [events, blur] });
        cx.notify();
    }

    /// The user wrote the value, or gave up.
    fn end_variable(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Field { key, old, project, field, .. }) = self.variable.take() else { return };
        cx.notify();
        if field.focus_handle(cx).is_focused(window) {
            self.give_keys(window, cx);
        }
        let value = field.read(cx).text();
        if !wanted || value == old {
            return;
        }
        if let Err(error) = set_variable(&project, &key, &value) {
            let text = self.texts(cx).get("project.saveFailed");
            self.notify(Mood::Bad, "variable", text, Some(error.into()), None, cx);
        }
        self.variables_changed(cx);
    }

    pub(crate) fn variable_field(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let Field { tab, pos, field, .. } = self.variable.as_ref()?;
        let (view, pos) = (self.shown.get(tab)?.view.clone(), *pos);
        let place = view.update(cx, |view, _| view.atom_bounds(pos, window))?;
        let high = px(22.);
        Some(
            div()
                .key_context("Overlay")
                .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_variable(false, window, cx)))
                .debug_selector(|| "variable-field".into())
                .absolute()
                .left(place.left() + px(2.))
                .top(place.center().y - high / 2.)
                .w(px(96.))
                .h(high)
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .border_1()
                .border_color(color(colors.warning))
                .bg(color(colors.background))
                .occlude()
                .child(field.clone()),
        )
    }
}
