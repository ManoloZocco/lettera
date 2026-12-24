//! The mixer of the ambient sounds: in the settings, and in a panel above the status bar. It changes the
//! settings; `sound` makes them heard.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Orientation, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Window, accesskit::Toggled, div, prelude::*, px, relative,
};
use lettera_config::Text;
use lettera_config::ambient::{self, Channel, MAX_SAVED_MIXES, NameError, SavedMix, Variant};
use lettera_editor::{EditorEvent, EditorView};
use lettera_sound::ambient::Status;
use lettera_theme::Palette;

use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious, RenameTab};
use crate::palette::{Dismiss, field_style};
use crate::settings_panel::change;
use crate::sound::{self, Download, Sounds};
use crate::ui::{Sights, Step, button, option, step_inside, steps, switch};
use crate::{Environment, LetteraWindow, Texts};

/// The user is done with the panel.
pub struct Closed;

/// The switch of a channel, its takes, its volume and the button to try again.
fn ids(channel: Channel) -> [&'static str; 4] {
    macro_rules! ids {
        ($name:literal) => {
            [concat!("mixer-", $name), concat!("mixer-", $name, "-take"), concat!("mixer-", $name, "-volume"), concat!("mixer-", $name, "-again")]
        };
    }
    match channel {
        Channel::Rain => ids!("rain"),
        Channel::Storm => ids!("storm"),
        Channel::Fireplace => ids!("fireplace"),
        Channel::Stream => ids!("stream"),
        Channel::Waves => ids!("waves"),
        Channel::Cafe => ids!("cafe"),
        Channel::Noise => ids!("noise"),
    }
}

fn take_name(variant: Variant) -> &'static str {
    match variant {
        Variant::RainCountryside => "settings.experience.ambient.rain.countryside",
        Variant::RainCourtyard => "settings.experience.ambient.rain.courtyard",
        Variant::StormBalcony => "settings.experience.ambient.storm.balcony",
        Variant::StormDistant => "settings.experience.ambient.storm.distant",
        Variant::FireplaceRoom => "settings.experience.ambient.fireplace.room",
        Variant::FireplaceCrackle => "settings.experience.ambient.fireplace.crackle",
        Variant::StreamGentle => "settings.experience.ambient.stream.gentle",
        Variant::StreamForest => "settings.experience.ambient.stream.forest",
        Variant::WavesSteady => "settings.experience.ambient.waves.steady",
        Variant::WavesBaltic => "settings.experience.ambient.waves.baltic",
        Variant::CafeCrowded => "settings.experience.ambient.cafe.crowded",
        Variant::CafeTokyo => "settings.experience.ambient.cafe.tokyo",
        Variant::WhiteNoise => "settings.experience.ambient.noise.white",
        Variant::PinkNoise => "settings.experience.ambient.noise.pink",
        Variant::BrownNoise => "settings.experience.ambient.noise.brown",
    }
}

/// What the name that is being written is for.
#[derive(Clone, PartialEq)]
enum Naming {
    New,
    Again(Text),
}

struct Name {
    naming: Naming,
    field: Entity<EditorView>,
    error: Option<SharedString>,
    _events: Subscription,
}

pub struct Mixer {
    /// In a panel of its own, and not in the settings.
    is_panel: bool,
    focus: FocusHandle,
    play: FocusHandle,
    name: Option<Name>,
    /// The mix that was thrown away last, and where it was.
    thrown: Option<(SavedMix, usize)>,
    /// What a screen reader hears.
    said: SharedString,
    /// The channels, and then the saved mixes.
    sights: Sights,
    scroll: ScrollHandle,
    _watching: Subscription,
}

impl EventEmitter<Closed> for Mixer {}

impl Focusable for Mixer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.play.clone()
    }
}

/// Switches a channel. The first one that is on starts the music.
fn toggle(channel: Channel, cx: &mut App) {
    let state = cx.global::<Environment>().settings.ambient_mix[channel];
    if state.on {
        return change(cx, |s| s.ambient_mix[channel].on = false);
    }
    let on = move |cx: &mut App| {
        change(cx, |s| {
            s.ambient_mix[channel].on = true;
            s.ambient_playing = true;
        });
    };
    sound::with(state.variant, Rc::new(on), cx);
}

pub(crate) fn choose(variant: Variant, cx: &mut App) {
    let chosen = move |cx: &mut App| change(cx, |s| s.ambient_mix[variant.channel()].variant = variant);
    sound::with(variant, Rc::new(chosen), cx);
}

fn percent(volume: f64) -> f64 {
    (volume * 100.).round()
}

/// A volume that goes up and down of five in a hundred.
fn volume(id: &'static str, label: SharedString, now: f64, set: fn(&mut App, f64), colors: &Palette) -> Stateful<Div> {
    let by = move |more: bool, now: f64| ((percent(now) + if more { 5. } else { -5. }) / 100.).clamp(0., 1.);
    let step: Step = Rc::new(move |more, cx| set(cx, by(more, now)));
    steps(id, label, (percent(now), format!("{}%", percent(now)).into()), (0., 100.), step, colors)
}

fn megabytes(texts: &Texts, bytes: u64) -> String {
    let size = format!("{:.1}", bytes as f64 / 1e6);
    let size = size.strip_suffix(".0").unwrap_or(&size);
    format!("{} MB", if texts.is_italian() { size.replace('.', ",") } else { size.to_owned() })
}

impl Mixer {
    /// `scroll` is what it is in.
    pub fn new(is_panel: bool, scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        Self {
            is_panel,
            focus: cx.focus_handle(),
            play: cx.focus_handle().tab_stop(true),
            name: None,
            thrown: None,
            said: SharedString::default(),
            sights: Sights::new(scroll.clone()),
            scroll,
            _watching: cx.observe_global::<Sounds>(|_, cx| cx.notify()),
        }
    }

    fn outline(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
        button(id, label.clone(), colors).border_1().border_color(color(colors.border)).child(label)
    }

    // The name of a mix.

    fn ask_name(&mut self, naming: Naming, window: &mut Window, cx: &mut Context<Self>) {
        let environment = cx.global::<Environment>();
        let (texts, saved) = (&environment.texts, &environment.settings.ambient_mixes);
        let (name, label) = match &naming {
            Naming::New => (ambient::next_name(saved, &texts.get("ambient.mixDefaultName")), texts.get("ambient.mixName")),
            Naming::Again(id) => {
                let Some(mix) = saved.iter().find(|mix| mix.id == *id) else { return };
                let name = mix.name.lossy().into_owned();
                let label = texts.with("ambient.renameLabel", "name", &name);
                (name, label)
            }
        };
        let Ok(doc) = lettera_doc::plain::document(&name) else { return };
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let field = cx.new(|cx| EditorView::field(doc, label, "", style, window, cx));
        field.update(cx, |field, cx| field.select_text(window, cx));
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            EditorEvent::Submitted => this.give_name(window, cx),
            EditorEvent::Changed => {
                if let Some(name) = &mut this.name {
                    name.error = None;
                    cx.notify();
                }
            }
            _ => {}
        });
        window.focus(&field.focus_handle(cx), cx);
        self.name = Some(Name { naming, field, error: None, _events: events });
        cx.notify();
    }

    fn give_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = &mut self.name else { return };
        let text = name.field.read(cx).text();
        let environment = cx.global::<Environment>();
        let settings = &environment.settings;
        let id = match &name.naming {
            Naming::New => None,
            Naming::Again(id) => Some(id.lossy().into_owned()),
        };
        let error = match ambient::validate_name(&text, &settings.ambient_mixes, id.as_deref()) {
            Some(NameError::Empty) => Some("ambient.nameError.empty"),
            Some(NameError::TooLong) => Some("ambient.nameError.tooLong"),
            Some(NameError::Duplicate) => Some("ambient.nameError.duplicate"),
            None => id.is_none().then(|| cannot_save(settings)).flatten(),
        };
        if let Some(error) = error {
            name.error = Some(environment.texts.get(error));
            return cx.notify();
        }
        let naming = name.naming.clone();
        change(cx, |settings| match naming {
            Naming::New => {
                let mix = ambient::create_saved(&text, &settings.ambient_mix, &mut || uuid::Uuid::new_v4().to_string());
                settings.ambient_mixes.push(mix);
            }
            Naming::Again(id) => {
                if let Some(mix) = settings.ambient_mixes.iter_mut().find(|mix| mix.id == id) {
                    mix.name = Text::Utf8(text.trim().to_owned());
                }
            }
        });
        self.leave_name(window, cx);
    }

    fn leave_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.name = None;
        window.focus(&self.play, cx);
        cx.notify();
    }

    // The saved mixes.

    fn throw_away(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mix) = cx.global::<Environment>().settings.ambient_mixes.get(at).cloned() else { return };
        self.said = cx.global::<Environment>().texts.with("ambient.mixDeleted", "name", &mix.name.lossy());
        change(cx, |settings| settings.ambient_mixes.retain(|other| other.id != mix.id));
        self.thrown = Some((mix, at));
        // The button that had the keys is not there any more.
        window.focus(&self.play, cx);
        cx.notify();
    }

    fn bring_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((mix, at)) = self.thrown.take() else { return };
        change(cx, |settings| {
            let mixes = &mut settings.ambient_mixes;
            if mixes.len() < MAX_SAVED_MIXES {
                mixes.insert(at.min(mixes.len()), mix);
            }
        });
        self.said = SharedString::default();
        window.focus(&self.play, cx);
        cx.notify();
    }

    /// The field of the name, with what is wrong with it.
    fn name_field(&self, name: &Name, colors: &Palette, cx: &Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let (save, cancel) = (texts.get("common.save"), texts.get("common.cancel"));
        let error = name.error.clone().map(|error| {
            div().id("mix-error").role(Role::Alert).aria_label(error.clone()).text_color(color(colors.destructive)).child(error)
        });
        let field = div()
            .flex_1()
            .min_w(px(120.))
            .h(px(28.))
            .px_2()
            .py(px(5.))
            .rounded_md()
            .border_1()
            .border_color(color(if error.is_some() { colors.destructive } else { colors.border }))
            .child(name.field.clone());
        let line = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(field)
            .child(Self::outline("mix-save", save, colors).on_click(cx.listener(|this, _, window, cx| this.give_name(window, cx))))
            .child(Self::outline("mix-cancel", cancel, colors).on_click(cx.listener(|this, _, window, cx| this.leave_name(window, cx))));
        div().flex().flex_col().flex_1().gap_1().child(line).children(error)
    }

    fn mixes(&self, colors: &Palette, cx: &Context<Self>) -> Div {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let active = ambient::find_active(&settings.ambient_mix, &settings.ambient_mixes).map(|mix| &mix.id);
        let mixes = settings.ambient_mixes.iter().enumerate().map(|(at, mix)| {
            let (name, id): (SharedString, _) = (mix.name.lossy().into_owned().into(), mix.id.clone());
            if let Some(field) = self.name.as_ref().filter(|name| name.naming == Naming::Again(mix.id.clone())) {
                return self.sights.around(Channel::ALL.len() + at, self.name_field(field, colors, cx)).w_full().into_any_element();
            }
            let label = format!("{}: {name}", texts.get("ambient.recall")).into();
            let recall = option(("mix", at), label, active == Some(&mix.id), colors).child(div().truncate().child(name.clone())).on_click({
                let mix = mix.clone();
                move |_, _, cx| {
                    change(cx, |settings| {
                        settings.ambient_mix = ambient::apply_saved(&settings.ambient_mix, &mix);
                        settings.ambient_playing = true;
                    });
                }
            });
            if self.is_panel {
                return recall.into_any_element();
            }
            let action = |what: &'static str, key: &str| {
                let shown = texts.get(key);
                button((what, at), format!("{shown}: {name}").into(), colors).debug_selector(|| format!("{what}-{at}")).child(shown)
            };
            let rename = {
                let id = id.clone();
                action("mix-rename", "ambient.rename").on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_name(Naming::Again(id.clone()), window, cx);
                }))
            };
            let delete = action("mix-delete", "ambient.delete")
                .text_color(color(colors.destructive))
                .on_click(cx.listener(move |this, _, window, cx| this.throw_away(at, window, cx)));
            let line = div()
                .flex()
                .items_center()
                .gap_1()
                .on_action(cx.listener(move |this, _: &RenameTab, window, cx| this.ask_name(Naming::Again(id.clone()), window, cx)))
                .child(div().flex().flex_1().min_w_0().child(recall))
                .child(rename)
                .child(delete);
            self.sights.around(Channel::ALL.len() + at, line).w_full().into_any_element()
        });
        let mixes: Vec<_> = mixes.collect();
        let none = mixes.is_empty().then(|| {
            let none = texts.get(if self.is_panel { "ambient.noSavedMixesInMenu" } else { "ambient.noSavedMixes" });
            div().text_color(color(colors.muted_foreground)).child(none)
        });
        let new = self.name.as_ref().filter(|name| name.naming == Naming::New);
        let new = match (new, cannot_save(settings)) {
            (Some(name), _) => self.name_field(name, colors, cx).into_any_element(),
            (None, Some(why)) => div().text_size(px(12.)).text_color(color(colors.muted_foreground)).child(texts.get(why)).into_any_element(),
            (None, None) => Self::outline("mix-new", texts.get("ambient.saveMix"), colors)
                .debug_selector(|| "mix-new".into())
                .on_click(cx.listener(|this, _, window, cx| this.ask_name(Naming::New, window, cx)))
                .into_any_element(),
        };
        let back = self.thrown.is_some().then(|| {
            div().flex().items_center().gap_2().child(self.said.clone()).child(
                Self::outline("mix-undo", texts.get("common.undo"), colors)
                    .debug_selector(|| "mix-undo".into())
                    .on_click(cx.listener(|this, _, window, cx| this.bring_back(window, cx))),
            )
        });
        let title = texts.get("ambient.savedMixes");
        let list = div().id("mixes").role(Role::Group).aria_label(title.clone()).flex().flex_wrap().gap_1p5().children(mixes);
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_2()
            .child(div().font_weight(FontWeight::MEDIUM).child(title))
            .child(list.w_full())
            .children(none)
            .children(back)
            .child(new)
    }

    fn channel(&self, channel: Channel, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let state = settings.ambient_mix[channel];
        let [id, take, loud, again] = ids(channel);
        let name = texts.get(&format!("settings.experience.ambient.group.{}", channel.id()));
        let quiet = color(colors.muted_foreground);
        let sounds = cx.try_global::<Sounds>();
        let coming = sounds.and_then(|sounds| sounds.coming(channel, state.variant));
        let going = coming.and_then(|(_, download)| match download {
            Download::Going(part) => Some(part),
            Download::Failed => None,
        });
        let to_download = sounds.and_then(|sounds| sounds.to_download(state.variant)).filter(|_| going.is_none());
        let to_download = to_download.map(|bytes| texts.with("ambient.toDownload", "size", &megabytes(texts, bytes)));
        let label = to_download.as_ref().map_or_else(|| name.clone(), |size| format!("{name}, {size}").into());
        let status = match sounds.map(|sounds| sounds.status(channel)) {
            Some(Status::Loading) if coming.is_none() => Some(("ambient.loading", quiet)),
            Some(Status::Failed) if coming.is_none() => Some(("ambient.error", color(colors.destructive))),
            _ => None,
        };
        let status = status.map(|(key, tint)| {
            let text = texts.get(key);
            div().id((id, 1_usize)).role(Role::Status).aria_label(format!("{name}: {text}")).text_color(tint).child(text)
        });
        let shown = coming.map_or(state.variant, |(variant, _)| variant);
        let takes = channel.variants().iter().enumerate().map(|(at, variant)| {
            let label = texts.get(take_name(*variant));
            let variant = *variant;
            option((take, at), label.clone(), variant == shown, colors).child(label).on_click(move |_, _, cx| choose(variant, cx))
        });
        let takes = div()
            .id(take)
            .role(Role::Group)
            .aria_label(texts.with("ambient.channelVariant", "channel", &name))
            .flex()
            .flex_wrap()
            .gap_1()
            .children(takes);
        let last: AnyElement = match going {
            Some(part) => {
                let label = texts.with("ambient.downloading", "channel", &name);
                div()
                    .id((id, 2_usize))
                    .role(Role::ProgressIndicator)
                    .aria_label(label)
                    .aria_numeric_value(f64::from(part) * 100.)
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(100.)
                    .w(px(106.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(color(colors.muted))
                    .child(div().h_full().w(relative(part)).rounded_full().bg(color(colors.primary)))
                    .into_any_element()
            }
            None if state.on => {
                let set = set_volume(channel);
                volume(loud, texts.with("ambient.channelVolume", "channel", &name), state.volume, set, colors).into_any_element()
            }
            None => div().text_size(px(12.)).text_color(quiet).children(to_download).into_any_element(),
        };
        let failed = coming.is_some_and(|(_, download)| download == Download::Failed).then(|| {
            let (text, retry) = (texts.get("ambient.downloadFailed"), texts.get("ambient.retry"));
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().id((id, 3_usize)).role(Role::Alert).aria_label(format!("{name}: {text}")).text_color(color(colors.destructive)).child(text))
                .child(
                    Self::outline(again, retry, colors)
                        .debug_selector(|| again.to_owned())
                        .aria_description(name.clone())
                        .on_click(move |_, _, cx| sound::again(channel, cx)),
                )
        });
        div()
            .id((id, 4_usize))
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(switch(id, label, state.on, colors).on_click(move |_, _, cx| toggle(channel, cx)))
                    .child(div().font_weight(FontWeight::MEDIUM).child(name))
                    .children(status)
                    .child(div().flex_1())
                    .child(last),
            )
            .child(takes)
            .children(failed)
    }

    fn step(&self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !step_inside(&self.focus, next, window, cx) {
            window.focus(&self.play, cx);
        }
    }
}

/// Why the mix of now cannot be saved.
fn cannot_save(settings: &lettera_config::settings::Settings) -> Option<&'static str> {
    if settings.ambient_mixes.len() >= MAX_SAVED_MIXES {
        return Some("ambient.limitReached");
    }
    ambient::active_channels(&settings.ambient_mix).is_empty().then_some("ambient.nothingToSave")
}

fn set_volume(channel: Channel) -> fn(&mut App, f64) {
    macro_rules! set {
        ($($channel:ident),*) => {
            match channel { $(Channel::$channel => |cx, to| change(cx, |s| s.ambient_mix[Channel::$channel].volume = to)),* }
        };
    }
    set!(Rain, Storm, Fireplace, Stream, Waves, Cafe, Noise)
}

impl Render for Mixer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let saved = cx.global::<Environment>().settings.ambient_mixes.len();
        self.sights.prepare(Channel::ALL.len() + saved, window, cx);
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let playing = settings.ambient_playing;
        let play = texts.get(if playing { "ambient.pause" } else { "ambient.play" });
        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                button("mixer-play", play, &colors)
                    .debug_selector(|| "mixer-play".into())
                    .track_focus(&self.play)
                    .aria_toggled(if playing { Toggled::True } else { Toggled::False })
                    .border_1()
                    .border_color(color(if playing { colors.primary } else { colors.border }))
                    .size(px(30.))
                    .child(if playing { "❚❚" } else { "▶" })
                    .on_click(|_, _, cx| change(cx, |s| s.ambient_playing = !s.ambient_playing)),
            )
            .child(div().flex_1().child(texts.get("ambient.masterVolume")))
            .child(volume("mixer-volume", texts.get("ambient.masterVolume"), settings.ambient_volume, |cx, to| change(cx, |s| s.ambient_volume = to), &colors));
        let (title, note) = (texts.get("ambient.title"), texts.get("ambient.note"));
        let channels: Vec<_> = Channel::ALL.into_iter().enumerate().map(|(at, channel)| self.sights.around(at, self.channel(channel, &colors, cx))).collect();
        let said = (!self.said.is_empty()).then(|| div().id("mixer-said").role(Role::Status).aria_label(self.said.clone()));
        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(head)
            .child(self.mixes(&colors, cx))
            .children(channels)
            .child(div().text_size(px(12.)).text_color(color(colors.muted_foreground)).child(note))
            .children(said)
            // Escape leaves the name first.
            .when(self.name.is_some(), |body| {
                body.key_context("Overlay").on_action(cx.listener(|this, _: &Dismiss, window, cx| this.leave_name(window, cx)))
            });
        if !self.is_panel {
            return div().id("mixer").role(Role::Group).aria_label(title).track_focus(&self.focus).child(body).into_any_element();
        }
        div()
            .id("mixer")
            .key_context("Overlay Lettera")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .aria_orientation(Orientation::Vertical)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Closed)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.step(false, window, cx)))
            .on_mouse_down_out(cx.listener(|_, event: &gpui::MouseDownEvent, window, cx| {
                // Its button is in the status bar, and closes it too.
                if event.position.y < window.viewport_size().height - crate::modes::STATUS_HEIGHT {
                    cx.emit(Closed);
                }
            }))
            .absolute()
            .bottom(px(36.))
            .right(px(12.))
            .w(px(360.))
            .max_w(relative(0.96))
            .max_h(relative(0.85))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .occlude()
            .p_4()
            .rounded_xl()
            .shadow_xl()
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.background))
            .text_color(color(colors.foreground))
            .text_size(px(13.))
            .child(div().id("mixer-title").role(Role::Heading).aria_level(2).aria_label(title.clone()).mb_3().font_weight(FontWeight::MEDIUM).child(title))
            .child(body)
            .into_any_element()
    }
}

impl LetteraWindow {
    /// The panel of the sounds, above the status bar.
    pub(crate) fn toggle_mixer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mixer.is_some() {
            self.close_mixer(window, cx);
            // The button has them now, and the next thing is to write.
            return self.give_keys(window, cx);
        }
        let mixer = cx.new(|cx| Mixer::new(true, ScrollHandle::new(), cx));
        let events = cx.subscribe_in(&mixer, window, |this, _, _: &Closed, window, cx| this.close_mixer(window, cx));
        window.focus(&mixer.focus_handle(cx), cx);
        self.mixer = Some((mixer, events));
        cx.notify();
    }

    fn close_mixer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((mixer, _)) = self.mixer.take() else { return };
        if mixer.read(cx).focus.contains_focused(window, cx) {
            self.give_keys(window, cx);
        }
        cx.notify();
    }

    /// The button of the status bar, with how many sounds are on.
    pub(crate) fn sounds_button(&self, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let count = Channel::ALL.into_iter().filter(|channel| settings.ambient_mix[*channel].on).count();
        let count = if settings.ambient_playing { count } else { 0 };
        let title = texts.get("ambient.title");
        let key = if count == 1 { "ambient.activeCount_one" } else { "ambient.activeCount" };
        let label = if count > 0 { format!("{title}, {}", texts.with(key, "count", &count.to_string())).into() } else { title };
        button("sounds", label, colors)
            .debug_selector(|| "sounds".into())
            .aria_expanded(self.mixer.is_some())
            .gap_1()
            .when(count > 0, |button| button.text_color(color(colors.primary)))
            .child(texts.get("ambient.statusButton"))
            .when(count > 0, |button| button.child(count.to_string()))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_mixer(window, cx)))
    }
}
