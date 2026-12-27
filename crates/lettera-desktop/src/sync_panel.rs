//! The space of the devices of the user, in the settings.

use std::time::Duration;

use gpui::{ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight, Role, ScrollHandle, Subscription, Task, Window, div, prelude::*, px};
use lettera_editor::{EditorEvent, EditorView};

use crate::ui::Disabled as _;
use crate::Environment;
use crate::controls::{Size, Tone, action, action_icon};
use crate::icons::sized;
use crate::look::{self, color};
use crate::palette::field_style;
use crate::prose::prose;
use crate::settings_controls::{SMALL, SizedAs as _, field_box, radio};
use crate::sync::{self, Go, Sync};
use crate::ui::{Reads as _, Sights, Spoken as _};

pub struct SyncPanel {
    ticket: Entity<EditorView>,
    /// The other devices are cut off by the next click.
    confirms: bool,
    /// The user has a space of another device to go into.
    joins: bool,
    /// The code was copied a moment ago.
    copied: Option<Task<()>>,
    /// Has the keys when the button that had them goes away.
    focus: FocusHandle,
    sights: Sights,
    _events: Subscription,
}

/// The name of the field, and what it says while it is empty.
const WORDS: [&str; 2] = ["settings.sync.spaceIdLabel", "settings.sync.spaceIdPlaceholder"];

impl SyncPanel {
    /// `scroll` is what it is in.
    pub fn new(scroll: ScrollHandle, window: &mut Window, cx: &mut gpui::App) -> Option<Entity<Self>> {
        let doc = lettera_doc::plain::document("").ok()?;
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let texts = &cx.global::<Environment>().texts;
        let (name, hint) = (texts.get(WORDS[0]), texts.get(WORDS[1]));
        let ticket = cx.new(|cx| EditorView::field(doc, name, hint, style, window, cx));
        Some(cx.new(|cx| {
            let events = cx.subscribe_in(&ticket, window, |this: &mut Self, _, event, window, cx| match event {
                EditorEvent::Submitted => this.join(window, cx),
                EditorEvent::Changed => cx.notify(),
                _ => {}
            });
            Self { ticket, confirms: false, joins: false, copied: None, focus: cx.focus_handle(), sights: Sights::new(scroll), _events: events }
        }))
    }

    /// Follows the colours and the language.
    pub fn restyle(&self, window: &Window, cx: &mut gpui::App) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        look::renew(&self.ticket, style, WORDS, cx);
    }

    fn go(&mut self, what: Go, window: &mut Window, cx: &mut Context<Self>) {
        self.confirms = false;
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
            let text = cx.global::<Environment>().texts.get("settings.sync.copied");
            crate::settings_panel::tell(text, cx);
            self.copied = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                this.update(cx, |this, cx| {
                    this.copied = None;
                    cx.notify();
                })
                .ok();
            }));
            cx.notify();
        }
    }
}

impl Render for SyncPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        self.sights.prepare(3, window, cx);
        let Environment { texts, settings, .. } = cx.global::<Environment>();
        let (strong, quiet, red) = (color(colors.foreground), color(colors.muted_foreground), color(colors.destructive));
        let panel = div().id("sync-panel").track_focus(&self.focus).flex().flex_col();
        let Some(sync) = cx.try_global::<Sync>() else { return panel };
        let button = |id: &'static str, key: &str, tone, off: bool| {
            let name = texts.get(if sync.busy { "common.loading" } else { key });
            let button = action(id, name.clone(), tone, Size::Large, &colors).debug_selector(|| id.into()).px_4().gap_2();
            let button = button.when(id == "sync-rotate", |button| button.child(action_icon("key-round", 12., tone, &colors))).child(name);
            let off = off || sync.busy;
            (button.when(off, |button| button.disabled().opacity(0.5).cursor_not_allowed()), !off)
        };
        let about = |id: &'static str| {
            let text = texts.get(id);
            div().id(id).reads(text.clone()).sized_as(SMALL).text_color(quiet).child(prose(text))
        };
        let no_vault = settings.vault_folder.is_empty().then(|| {
            let text = texts.get("settings.sync.noVault");
            let sign = sized("triangle-alert", 12., red).flex_none().mt(px(2.));
            let alert = div().id("sync-no-vault").role(Role::Alert).spoken().aria_label(text.clone()).mt_2().flex().items_start().gap_1p5();
            alert.sized_as(SMALL).text_color(strong).child(sign).child(div().flex_1().min_w_0().child(prose(text)))
        });
        let error = sync.error.clone().map(|error| {
            let alert = div().id("sync-error").role(Role::Alert).spoken().aria_label(error.clone()).sized_as((12., 16.)).text_color(red);
            alert.child(prose(error))
        });
        let parts = if let Some(id) = sync.status.space_id.clone().filter(|_| sync.status.running) {
            let (active, count) = (texts.get("settings.sync.active"), texts.with("settings.sync.peerCount", "peers", &sync.status.peer_count.to_string()));
            let state = div()
                .id("sync-state")
                .role(Role::Status)
                .spoken()
                .aria_label(format!("{active}. {count}"))
                .flex()
                .items_center()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(color(colors.border))
                .bg(strong.opacity(0.05))
                .child(sized("wifi", 16., color(colors.primary)))
                .child(
                    div()
                        .child(div().sized_as((12., 16.)).font_weight(FontWeight::MEDIUM).child(active))
                        .child(div().sized_as(SMALL).text_color(quiet).child(count)),
                );
            let label = texts.get("settings.sync.yourSpaceId");
            let code = div()
                .id("sync-space")
                .reads(format!("{label}: {id}"))
                .flex_1()
                .min_w_0()
                .max_h(px(96.))
                .overflow_y_scroll()
                .px_3()
                .py_2()
                .rounded_sm()
                .bg(strong.opacity(0.05))
                .font_family("JetBrains Mono")
                .sized_as((12., 16.))
                .child(id);
            let copy = action("sync-copy", texts.get("common.copy"), Tone::Outline, Size::LargeIcon, &colors)
                .debug_selector(|| "sync-copy".into())
                .child(action_icon(if self.copied.is_some() { "check" } else { "copy" }, 12., Tone::Outline, &colors))
                .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
            let share = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().sized_as(SMALL).text_color(quiet).child(label))
                .child(div().flex().items_center().gap_2().child(code).child(copy))
                .child(about("settings.sync.shareSpaceId"));
            let warning = texts.get("settings.sync.securityWarning");
            let warning = div()
                .id("sync-warning")
                .role(Role::Note)
                .aria_label(warning.clone())
                .flex()
                .items_start()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(red.opacity(0.5))
                .bg(strong.opacity(0.05))
                .child(sized("triangle-alert", 16., red).flex_none().mt(px(2.)))
                .child(div().flex_1().min_w_0().sized_as(SMALL).child(prose(warning)));
            let (rotate, can) = button("sync-rotate", if self.confirms { "settings.sync.rotateConfirm" } else { "settings.sync.rotateButton" }, Tone::Outline, false);
            let rotate = rotate.when(can, |button| button.on_click(cx.listener(|this, _, window, cx| this.rotate(window, cx))));
            let rotate = div().flex().flex_col().items_start().gap_2().child(rotate).child(about("settings.sync.rotateDescription"));
            let (stop, can) = button("sync-stop", "settings.sync.stopButton", Tone::Destructive, false);
            let stop = stop.when(can, |button| button.on_click(cx.listener(|this, _, window, cx| this.go(Go::Stop, window, cx))));
            vec![
                state.into_any_element(),
                self.sights.around(0, share).into_any_element(),
                warning.into_any_element(),
                self.sights.around(1, rotate).into_any_element(),
                self.sights.around(2, div().flex().child(stop)).into_any_element(),
            ]
        } else {
            let ways = ["settings.sync.createSpace", "settings.sync.joinSpace"].into_iter().enumerate().map(|(ix, key)| {
                radio(("sync-way", ix), texts.get(key), self.joins == (ix == 1), &colors).on_click(cx.listener(move |this, _, _, cx| {
                    this.joins = ix == 1;
                    cx.notify();
                }))
            });
            let ways = div().id("sync-ways").role(Role::RadioGroup).aria_label(texts.get("settings.sync.title")).flex().flex_col().gap_2().children(ways);
            let ticket = self.joins.then(|| {
                let has_keys = self.ticket.focus_handle(cx).is_focused(window);
                let name = div().sized_as(SMALL).text_color(quiet).child(texts.get("settings.sync.spaceIdLabel"));
                let field = field_box(has_keys, &colors).debug_selector(|| "sync-ticket".into()).child(self.ticket.clone());
                self.sights.around(0, div().flex().flex_col().gap_2().child(name).child(field)).into_any_element()
            });
            let go = if self.joins {
                let (join, can) = button("sync-join", "settings.sync.joinButton", Tone::Outline, self.ticket.read(cx).text().trim().is_empty());
                join.when(can, |button| button.on_click(cx.listener(|this, _, window, cx| this.join(window, cx))))
            } else {
                let (create, can) = button("sync-create", "settings.sync.createButton", Tone::Outline, false);
                create.when(can, |button| button.on_click(cx.listener(|this, _, window, cx| this.go(Go::Create, window, cx))))
            };
            [Some(ways.into_any_element()), ticket, Some(self.sights.around(1, div().flex().child(go)).into_any_element())].into_iter().flatten().collect()
        };
        panel.children(no_vault).child(div().mt_6().flex().flex_col().gap_4().children(parts).children(error))
    }
}
