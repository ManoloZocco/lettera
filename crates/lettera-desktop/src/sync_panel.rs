//! The space of the devices of the user, in the settings.

use gpui::{ClipboardItem, Context, Entity, FocusHandle, Focusable, Role, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px};
use lettera_editor::{EditorEvent, EditorView};

use crate::ui::Spoken as _;
use crate::Environment;
use crate::look::{self, color};
use crate::palette::field_style;
use crate::sync::{self, Go, Sync};
use crate::ui::{Sights, outlined, plain};

pub struct SyncPanel {
    ticket: Entity<EditorView>,
    /// The other devices are cut off by the next click.
    confirms: bool,
    said: SharedString,
    /// Has the keys when the button that had them goes away.
    focus: FocusHandle,
    sights: Sights,
    _events: Subscription,
}

impl SyncPanel {
    /// `scroll` is what it is in.
    pub fn new(scroll: ScrollHandle, window: &mut Window, cx: &mut gpui::App) -> Option<Entity<Self>> {
        let doc = lettera_doc::plain::document("").ok()?;
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let texts = &cx.global::<Environment>().texts;
        let (name, hint) = (texts.get("settings.sync.spaceIdLabel"), texts.get("settings.sync.spaceIdPlaceholder"));
        let ticket = cx.new(|cx| EditorView::field(doc, name, hint, style, window, cx));
        Some(cx.new(|cx| {
            let events = cx.subscribe_in(&ticket, window, |this: &mut Self, _, event, window, cx| match event {
                EditorEvent::Submitted => this.join(window, cx),
                EditorEvent::Changed => cx.notify(),
                _ => {}
            });
            Self { ticket, confirms: false, said: SharedString::default(), focus: cx.focus_handle(), sights: Sights::new(scroll), _events: events }
        }))
    }

    fn go(&mut self, what: Go, window: &mut Window, cx: &mut Context<Self>) {
        self.confirms = false;
        self.said = SharedString::default();
        window.focus(&self.focus, cx);
        // The windows are told, and this one is busy now.
        cx.defer(move |cx| sync::go(what, cx));
        cx.notify();
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ticket = self.ticket.read(cx).text().trim().to_owned();
        if ticket.is_empty() {
            return window.focus(&self.ticket.focus_handle(cx), cx);
        }
        self.go(Go::Join(ticket), window, cx);
    }

    fn rotate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.confirms, true) {
            return cx.notify();
        }
        self.go(Go::Rotate, window, cx);
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = cx.global::<Sync>().status.space_id.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(id));
            self.said = cx.global::<Environment>().texts.get("settings.sync.copied");
            cx.notify();
        }
    }
}

impl Render for SyncPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        self.sights.prepare(3, window, cx);
        let Environment { texts, settings, .. } = cx.global::<Environment>();
        let quiet = color(colors.muted_foreground);
        let panel = div().id("sync-panel").track_focus(&self.focus).flex().flex_col().gap_3();
        let Some(sync) = cx.try_global::<Sync>() else { return panel };
        let action = |id: &'static str, key: &str| {
            let name = texts.get(if sync.busy { "common.loading" } else { key });
            outlined(id, name, &colors).debug_selector(|| id.into())
        };
        let about = |key: &str| plain(texts.get(key)).text_size(px(12.)).text_color(quiet);
        let alert = |id: &'static str, text: SharedString| {
            div().id(id).role(Role::Alert).spoken().aria_label(text.clone()).text_size(px(12.)).text_color(color(colors.destructive)).child(text)
        };
        let row = || div().flex().items_center().gap_2();
        let no_vault = settings.vault_folder.is_empty().then(|| alert("sync-no-vault", texts.get("settings.sync.noVault")));
        let error = sync.error.clone().map(|error| alert("sync-error", error));
        let said = div().id("sync-said").role(Role::Status).spoken().aria_label(self.said.clone()).text_color(quiet).child(self.said.clone());
        let parts = if let Some(id) = sync.status.space_id.clone().filter(|_| sync.status.running) {
            let count = texts.with("settings.sync.peerCount", "peers", &sync.status.peer_count.to_string());
            let state: SharedString = format!("{}. {count}", texts.get("settings.sync.active")).into();
            let label = texts.get("settings.sync.yourSpaceId");
            let id = div()
                .id("sync-space")
                .role(Role::Label)
                .aria_label(format!("{label}: {id}"))
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family("JetBrains Mono")
                .child(id);
            let copy = outlined("sync-copy", texts.get("common.copy"), &colors)
                .debug_selector(|| "sync-copy".into())
                .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
            let rotate = action("sync-rotate", if self.confirms { "settings.sync.rotateConfirm" } else { "settings.sync.rotateButton" })
                .on_click(cx.listener(|this, _, window, cx| this.rotate(window, cx)));
            let stop = action("sync-stop", "settings.sync.stopButton")
                .text_color(color(colors.destructive))
                .on_click(cx.listener(|this, _, window, cx| this.go(Go::Stop, window, cx)));
            let warning = texts.get("settings.sync.securityWarning");
            let share = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(label)
                .child(row().child(id).child(copy))
                .child(about("settings.sync.shareSpaceId"))
                .child(alert("sync-warning", warning).role(Role::Note));
            let rotate = div().flex().flex_col().items_start().gap_1().child(rotate).child(about("settings.sync.rotateDescription"));
            vec![
                div().id("sync-state").role(Role::Status).spoken().aria_label(state.clone()).child(state).into_any_element(),
                self.sights.around(0, share).into_any_element(),
                self.sights.around(1, rotate).into_any_element(),
                self.sights.around(2, row().child(stop)).into_any_element(),
            ]
        } else {
            let create = action("sync-create", "settings.sync.createButton")
                .on_click(cx.listener(|this, _, window, cx| this.go(Go::Create, window, cx)));
            let join = action("sync-join", "settings.sync.joinButton").on_click(cx.listener(|this, _, window, cx| this.join(window, cx)));
            let field = div().debug_selector(|| "sync-ticket".into()).flex_1().h(px(30.)).px_2().py(px(5.)).rounded_md().border_1().border_color(color(colors.border)).child(self.ticket.clone());
            let join = div().flex().flex_col().gap_1().child(texts.get("settings.sync.joinSpace")).child(row().child(field).child(join));
            vec![
                self.sights.around(0, row().child(create)).into_any_element(),
                self.sights.around(1, join).into_any_element(),
            ]
        };
        panel.children(no_vault).children(parts).child(said).children(error)
    }
}
