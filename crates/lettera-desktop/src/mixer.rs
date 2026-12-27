//! The mixer of the ambient sounds: in the settings, and in a panel above the status bar. It changes the
//! settings; `sound` makes them heard.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Window, accesskit::Toggled, div, prelude::*, px, relative,
};
use lettera_config::Text;
use lettera_config::ambient::{self, Channel, MAX_SAVED_MIXES, NameError, SavedMix, Variant};
use lettera_editor::{EditorEvent, EditorView};
use lettera_sound::ambient::Status;
use lettera_theme::Palette;

use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious, RenameTab};
use crate::palette::{Dismiss, field_style};
use crate::settings_panel::change;
use crate::sound::{self, Download, Sounds};
use crate::controls::{Size, Tone, action, action_icon, segment, segments, select, slider};
use crate::icons::sized;
use crate::popup::{Done, Item, Place, Popup};
use crate::status_bar::{self, Ink, Spot};
use crate::ui::{Sights, bare, floating_panel, hint, outlined, panel_title, plain, sheet_on_top, step_inside};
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
    /// The window of a new one.
    window: FocusHandle,
    error: Option<SharedString>,
    _events: Subscription,
}

/// What the menu of the mixes does.
#[derive(Clone)]
enum Pick {
    Recall(Text),
    Save,
}

pub struct Mixer {
    /// The button that opened it in a panel of its own. Without one, it is in the settings.
    spot: Option<Spot>,
    focus: FocusHandle,
    play: FocusHandle,
    name: Option<Name>,
    /// The mix that was thrown away last, and where it was.
    thrown: Option<(SavedMix, usize)>,
    /// The button with the name of the mix of now, and the menu that it opens.
    mixes: (Spot, FocusHandle),
    menu: Option<(Entity<Popup<Pick>>, Subscription)>,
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

fn volume(id: &'static str, label: SharedString, now: f64, off: bool, set: fn(&mut App, f64), colors: &Palette) -> Stateful<Div> {
    slider(id, label, now, off, Rc::new(move |to, _, cx| set(cx, to)), colors)
}

/// Puts the saved mix in the place of the one of now, and plays it.
fn recall(id: &Text, cx: &mut App) {
    change(cx, |settings| {
        if let Some(mix) = settings.ambient_mixes.iter().find(|mix| mix.id == *id).cloned() {
            settings.ambient_mix = ambient::apply_saved(&settings.ambient_mix, &mix);
            settings.ambient_playing = true;
        }
    });
}

fn picture(channel: Channel) -> &'static str {
    match channel {
        Channel::Rain => "cloud-rain",
        Channel::Storm => "cloud-lightning",
        Channel::Fireplace => "flame",
        Channel::Stream => "droplets",
        Channel::Waves => "waves",
        Channel::Cafe => "coffee",
        Channel::Noise => "audio-waveform",
    }
}

fn megabytes(texts: &Texts, bytes: u64) -> String {
    let size = format!("{:.1}", bytes as f64 / 1e6);
    let size = size.strip_suffix(".0").unwrap_or(&size);
    format!("{} MB", if texts.is_italian() { size.replace('.', ",") } else { size.to_owned() })
}

impl Mixer {
    /// `scroll` is what it is in.
    pub fn new(spot: Option<Spot>, scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        Self {
            spot,
            focus: cx.focus_handle(),
            play: cx.focus_handle().tab_stop(true),
            name: None,
            thrown: None,
            mixes: (Spot::default(), cx.focus_handle().tab_stop(true)),
            menu: None,
            said: SharedString::default(),
            sights: Sights::new(scroll.clone()),
            scroll,
            _watching: cx.observe_global::<Sounds>(|_, cx| cx.notify()),
        }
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
        self.name = Some(Name { naming, field, window: cx.focus_handle(), error: None, _events: events });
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
        let is_new = self.name.take().is_some_and(|name| name.naming == Naming::New);
        window.focus(if is_new { &self.mixes.1 } else { &self.play }, cx);
        cx.notify();
    }

    // The saved mixes.

    fn throw_away(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mix) = cx.global::<Environment>().settings.ambient_mixes.get(at).cloned() else { return };
        self.said = cx.global::<Environment>().texts.with("ambient.mixDeleted", "name", &mix.name.lossy());
        change(cx, |settings| settings.ambient_mixes.retain(|other| other.id != mix.id));
        self.thrown = Some((mix, at));
        // It can be the one that was getting a name.
        self.name = None;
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
            div().id("mix-error").role(Role::Alert).spoken().aria_label(error.clone()).text_color(color(colors.destructive)).child(error)
        });
        let field = div()
            .flex_1()
            .min_w(px(120.))
            .h(px(28.))
            .px_2()
            .py(px(5.))
            .rounded_lg()
            .border_1()
            .border_color(color(if error.is_some() { colors.destructive } else { colors.border }))
            .child(name.field.clone());
        let line = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(field)
            .child(outlined("mix-save", save, colors).on_click(cx.listener(|this, _, window, cx| this.give_name(window, cx))))
            .child(outlined("mix-cancel", cancel, colors).on_click(cx.listener(|this, _, window, cx| this.leave_name(window, cx))));
        div().flex().flex_col().flex_1().gap_1().child(line).children(error)
    }

    /// The window that asks the name of a new mix.
    fn new_name(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let name = self.name.as_ref().filter(|name| name.naming == Naming::New)?;
        let texts = &cx.global::<Environment>().texts;
        let [title, label, save, cancel] = ["ambient.saveMixTitle", "ambient.mixName", "common.save", "common.cancel"].map(|key| texts.get(key));
        let (quiet, red) = (color(colors.muted_foreground), color(colors.destructive));
        let is_writing = name.field.focus_handle(cx).is_focused(window);
        let error = name.error.clone().map(|error| {
            div().id("mix-error").role(Role::Alert).spoken().aria_label(error.clone()).mt_1p5().text_color(red).child(error)
        });
        let field = div()
            .mt_1p5()
            .h_8()
            .px_2()
            .py(px(6.))
            .rounded_lg()
            .border_1()
            .border_color(color(if is_writing { colors.primary } else { colors.control_border }))
            .bg(color(colors.background))
            .child(name.field.clone());
        let button = |id: &'static str, label: SharedString, tone| action(id, label.clone(), tone, Size::Medium, colors).debug_selector(|| id.into()).child(label);
        let buttons = div()
            .mt_5()
            .flex()
            .justify_end()
            .gap_2()
            .child(button("mix-cancel", cancel, Tone::Secondary).on_click(cx.listener(|this, _, window, cx| this.leave_name(window, cx))))
            .child(button("mix-save", save, Tone::Primary).on_click(cx.listener(|this, _, window, cx| this.give_name(window, cx))));
        let head = div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(color(colors.foreground)).child(title.clone());
        let content = div().p_5().text_size(px(11.)).line_height(px(16.5)).child(head).child(div().mt_4().text_color(quiet).child(label)).child(field).children(error).child(buttons);
        let focus = name.window.clone();
        let step = |this: &mut Self, next: bool, window: &mut Window, cx: &mut Context<Self>| {
            if let Some(name) = &this.name {
                step_inside(&name.window, next, window, cx);
            }
        };
        Some(sheet_on_top(("save-mix", title, px(360.)), &focus, (Self::leave_name, step), colors, content.into_any_element(), window, cx).into_any_element())
    }

    /// The mix of now, that opens the menu of the saved ones.
    fn mix_menu(&self, colors: &Palette, cx: &Context<Self>) -> AnyElement {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let active = ambient::find_active(&settings.ambient_mix, &settings.ambient_mixes);
        let name: SharedString = active.map_or_else(|| texts.get("ambient.customMix"), |mix| mix.name.lossy().into_owned().into());
        let (spot, focus) = &self.mixes;
        select("mixes", texts.with("ambient.mixMenu", "name", &name), Some("bookmark"), name, colors)
            .debug_selector(|| "mixes".into())
            .track_focus(focus)
            .aria_expanded(self.menu.is_some())
            .child(spot.mark())
            .on_click(cx.listener(|this, _, window, cx| this.open_mixes(window, cx)))
            .into_any_element()
    }

    fn open_mixes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let active = ambient::find_active(&settings.ambient_mix, &settings.ambient_mixes).map(|mix| &mix.id);
        let mixes = &settings.ambient_mixes;
        let mut items: Vec<_> =
            mixes.iter().map(|mix| Item::new(mix.name.lossy().into_owned().into(), Pick::Recall(mix.id.clone())).on(active == Some(&mix.id))).collect();
        let why_not = cannot_save(settings).map(|why| texts.get(why));
        items.push(Item::new(texts.get("ambient.saveMix"), Pick::Save).icon("bookmark-plus").why_not(why_not).apart(true));
        let note = mixes.is_empty().then(|| texts.get("ambient.noSavedMixesInMenu"));
        let (label, at) = (texts.get("ambient.savedMixes"), Place::Below(self.mixes.0.get()));
        let menu = cx.new(|cx| {
            let mut menu = Popup::new(label, items, at, window, cx);
            menu.note = note;
            menu
        });
        let events = cx.subscribe_in(&menu, window, |this, menu, Done(pick), window, cx| {
            // A menu that closes loses the keys, and says it again.
            if this.menu.as_ref().is_none_or(|(now, _)| now != menu) {
                return;
            }
            this.menu = None;
            if menu.focus_handle(cx).is_focused(window) {
                window.focus(&this.mixes.1, cx);
            }
            match pick {
                Some(Pick::Recall(id)) => recall(id, cx),
                Some(Pick::Save) => this.ask_name(Naming::New, window, cx),
                None => {}
            }
            cx.notify();
        });
        self.menu = Some((menu, events));
        cx.notify();
    }

    /// The saved mixes, one below the other: for the settings.
    fn saved(&self, colors: &Palette, cx: &Context<Self>) -> Div {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let quiet = color(colors.muted_foreground);
        let mixes = settings.ambient_mixes.iter().enumerate().map(|(at, mix)| {
            let (name, id): (SharedString, _) = (mix.name.lossy().into_owned().into(), mix.id.clone());
            let line = div().flex().items_center().gap_2().px_3().py_2().when(at > 0, |line| line.border_t_1().border_color(color(colors.border)));
            let line = line.child(sized("bookmark", 13., quiet));
            if let Some(field) = self.name.as_ref().filter(|name| name.naming == Naming::Again(mix.id.clone())) {
                return self.sights.around(Channel::ALL.len() + at, line.child(self.name_field(field, colors, cx))).w_full().into_any_element();
            }
            let act = |what: &'static str, picture, key: &str, tone| {
                let shown = texts.get(key);
                action((what, at), format!("{shown}: {name}").into(), tone, Size::Small, colors)
                    .debug_selector(|| format!("{what}-{at}"))
                    .child(action_icon(picture, 12., tone, colors))
                    .child(shown)
            };
            let play = act("mix", "play", "ambient.recall", Tone::Ghost).on_click({
                let id = id.clone();
                move |_, _, cx| recall(&id, cx)
            });
            let rename = act("mix-rename", "pencil", "ambient.rename", Tone::Ghost).on_click({
                let id = id.clone();
                cx.listener(move |this, _, window, cx| this.ask_name(Naming::Again(id.clone()), window, cx))
            });
            let delete = act("mix-delete", "trash2", "ambient.delete", Tone::Destructive)
                .on_click(cx.listener(move |this, _, window, cx| this.throw_away(at, window, cx)));
            let line = line
                .on_action(cx.listener(move |this, _: &RenameTab, window, cx| this.ask_name(Naming::Again(id.clone()), window, cx)))
                .child(div().flex_1().min_w_0().truncate().text_color(color(colors.foreground)).child(name.clone()))
                .child(play)
                .child(rename)
                .child(delete);
            self.sights.around(Channel::ALL.len() + at, line).w_full().into_any_element()
        });
        let mixes: Vec<_> = mixes.collect();
        let title = texts.get("ambient.savedMixes");
        let list = div().id("saved-mixes").role(Role::Group).aria_label(title.clone());
        let list = if mixes.is_empty() {
            list.child(plain(texts.get("ambient.noSavedMixes")).text_size(px(11.)).text_color(quiet))
        } else {
            list.rounded_lg().border_1().border_color(color(colors.border)).children(mixes)
        };
        let back = self.thrown.is_some().then(|| {
            div().flex().items_center().gap_2().child(self.said.clone()).child(
                outlined("mix-undo", texts.get("common.undo"), colors)
                    .debug_selector(|| "mix-undo".into())
                    .on_click(cx.listener(|this, _, window, cx| this.bring_back(window, cx))),
            )
        });
        div().mt_4().flex().flex_col().gap_3().child(crate::settings_controls::title("saved-mixes-title", title, colors)).child(list).children(back)
    }

    fn channel(&self, channel: Channel, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let environment = cx.global::<Environment>();
        let (texts, settings) = (&environment.texts, &environment.settings);
        let state = settings.ambient_mix[channel];
        let [id, take, loud, again] = ids(channel);
        let is_panel = self.spot.is_some();
        let name = texts.get(&format!("settings.experience.ambient.group.{}", channel.id()));
        let (quiet, strong, primary) = (color(colors.muted_foreground), color(colors.foreground), color(colors.primary));
        let sounds = cx.try_global::<Sounds>();
        let coming = sounds.and_then(|sounds| sounds.coming(channel, state.variant));
        let going = coming.and_then(|(_, download)| match download {
            Download::Going(part) => Some(part),
            Download::Failed => None,
        });
        let shown = coming.map_or(state.variant, |(variant, _)| variant);
        let to_download = sounds.and_then(|sounds| sounds.to_download(shown)).filter(|_| going.is_none());
        let to_download = to_download.map(|bytes| texts.with("ambient.toDownload", "size", &megabytes(texts, bytes)));
        let label: SharedString = to_download.as_ref().map_or_else(|| name.clone(), |size| format!("{name}, {size}").into());
        let status = match sounds.map(|sounds| sounds.status(channel)) {
            Some(Status::Loading) if coming.is_none() => Some(("ambient.loading", "loader-circle", quiet)),
            Some(Status::Failed) if coming.is_none() => Some(("ambient.error", "triangle-alert", color(colors.destructive))),
            _ => None,
        };
        let status = status.map(|(key, picture, tint)| {
            let text = texts.get(key);
            div()
                .id((id, 1_usize))
                .role(Role::Status)
                .spoken()
                .aria_label(format!("{name}: {text}"))
                .flex()
                .items_center()
                .gap_1()
                .text_color(tint)
                .tooltip(hint(text.clone()))
                .child(sized(picture, 12., tint))
                .when(!is_panel && key == "ambient.error", |status| status.child(text))
        });
        let switch = bare(id, label.clone(), colors)
            .debug_selector(|| id.to_owned())
            .role(Role::Switch)
            .aria_toggled(if state.on { Toggled::True } else { Toggled::False })
            .tab_index(0)
            .group(id)
            .relative()
            .flex_none()
            .size(px(36.))
            .rounded_xl()
            .border_1()
            .tooltip(hint(label));
        let switch = if state.on {
            switch.border_color(primary.opacity(0.4)).bg(primary.opacity(0.1)).child(sized(picture(channel), 17., primary))
        } else {
            switch
                .border_color(color(colors.border))
                .hover(move |s| s.border_color(quiet))
                .child(sized(picture(channel), 17., quiet).group_hover(id, move |s| s.text_color(strong)))
        };
        let badge = to_download.is_some().then(|| {
            div().absolute().right(px(-4.)).bottom(px(-4.)).p(px(1.)).rounded_full().bg(color(colors.background)).child(sized("download", 9., quiet))
        });
        let switch = switch.children(badge).on_click(move |_, _, cx| toggle(channel, cx));
        let takes = channel.variants().iter().enumerate().map(|(at, variant)| {
            let variant = *variant;
            segment((take, at), texts.get(take_name(variant)), variant == shown, is_panel, colors).on_click(move |_, _, cx| choose(variant, cx))
        });
        let takes = segments(take, texts.with("ambient.channelVariant", "channel", &name), colors).children(takes);
        let last = match going {
            Some(part) => div()
                .id((id, 2_usize))
                .role(Role::ProgressIndicator)
                .aria_label(texts.with("ambient.downloading", "channel", &name))
                .aria_numeric_value(f64::from(part) * 100.)
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(100.)
                .w_full()
                .h(px(6.))
                .rounded_full()
                .bg(strong.opacity(0.1))
                .child(div().h_full().w(relative(part)).rounded_full().bg(primary)),
            None => volume(loud, texts.with("ambient.channelVolume", "channel", &name), state.volume, !state.on, set_volume(channel), colors),
        };
        let failed = coming.is_some_and(|(_, download)| download == Download::Failed).then(|| {
            let (text, retry) = (texts.get("ambient.downloadFailed"), texts.get("ambient.retry"));
            let alert = div().id((id, 3_usize)).role(Role::Alert).spoken().aria_label(format!("{name}: {text}"));
            div().flex().items_center().gap_2().child(alert.text_color(color(colors.destructive)).child(text)).child(
                action(again, retry.clone(), Tone::Outline, Size::Small, colors)
                    .debug_selector(|| again.to_owned())
                    .aria_description(name.clone())
                    .child(retry)
                    .on_click(move |_, _, cx| sound::again(channel, cx)),
            )
        });
        let title = div().font_weight(FontWeight::MEDIUM).text_color(if state.on { strong } else { quiet }).child(name.clone());
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_1p5()
            .child(div().flex().items_center().gap_1p5().child(title).children(status))
            .child(takes)
            .child(last)
            .children(failed);
        div().id((id, 4_usize)).role(Role::Group).aria_label(name).flex().items_start().gap_3().child(switch).child(body)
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
        let tone = if playing { Tone::Primary } else { Tone::Outline };
        let loud = format!("{}%", percent(settings.ambient_volume));
        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                action("mixer-play", play, tone, Size::LargeIcon, &colors)
                    .debug_selector(|| "mixer-play".into())
                    .track_focus(&self.play)
                    .aria_toggled(if playing { Toggled::True } else { Toggled::False })
                    .child(action_icon(if playing { "pause" } else { "play" }, 16., tone, &colors))
                    .on_click(|_, _, cx| change(cx, |s| s.ambient_playing = !s.ambient_playing)),
            )
            .child(
                div().flex_1().child(volume("mixer-volume", texts.get("ambient.masterVolume"), settings.ambient_volume, false, |cx, to| change(cx, |s| s.ambient_volume = to), &colors)),
            )
            .child(div().w(px(32.)).flex().justify_end().text_color(color(colors.muted_foreground)).child(loud));
        let (title, note) = (texts.get("ambient.title"), texts.get("ambient.note"));
        let is_panel = self.spot.is_some();
        let channels = Channel::ALL.into_iter().enumerate().map(|(at, channel)| {
            let channel = self.sights.around(at, self.channel(channel, &colors, cx));
            // Two in a row, in the settings.
            if is_panel { channel.w_full() } else { channel.w(relative(0.48)) }
        });
        let channels = div().flex().flex_wrap().justify_between().gap_y(px(if is_panel { 12. } else { 16. })).children(channels.collect::<Vec<_>>());
        let said = (!self.said.is_empty()).then(|| div().id("mixer-said").role(Role::Status).spoken().aria_label(self.said.clone()));
        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .text_size(px(if is_panel { 11. } else { 12. }))
            .line_height(px(if is_panel { 16.5 } else { 16. }))
            .child(head)
            .child(self.mix_menu(&colors, cx))
            .child(channels)
            .child(div().text_size(px(11.)).text_color(color(colors.muted_foreground)).child(note))
            .when(!is_panel, |body| body.child(self.saved(&colors, cx)))
            .children(self.menu.as_ref().map(|(menu, _)| menu.clone()))
            .children(self.new_name(&colors, window, cx))
            .children(said)
            // Escape leaves the name first.
            .when(self.name.is_some(), |body| {
                body.key_context("Overlay").on_action(cx.listener(|this, _: &Dismiss, window, cx| this.leave_name(window, cx)))
            });
        let Some(spot) = &self.spot else {
            return div().id("mixer").role(Role::Group).aria_label(title).track_focus(&self.focus).child(body).into_any_element();
        };
        spot.place(floating_panel("mixer", title.clone(), &colors), px(320.), true, window)
            .key_context("Overlay Lettera")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Closed)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.step(false, window, cx)))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if this.menu.is_none() && this.name.is_none() && this.spot.as_ref().is_none_or(|spot| !spot.has(event)) {
                    cx.emit(Closed);
                }
            }))
            .max_w(relative(0.96))
            .track_scroll(&self.scroll)
            .child(panel_title("mixer-title", title, &colors))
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
        // They are in the same place.
        self.close_pomodoro(window, cx);
        let mixer = cx.new(|cx| Mixer::new(Some(self.bar.sounds.clone()), ScrollHandle::new(), cx));
        let events = cx.subscribe_in(&mixer, window, |this, _, _: &Closed, window, cx| this.close_mixer(window, cx));
        window.focus(&mixer.focus_handle(cx), cx);
        self.mixer = Some((mixer, events));
        cx.notify();
    }

    pub(crate) fn close_mixer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let label = if count > 0 { format!("{title}, {}", texts.with("ambient.activeCount", "count", &count.to_string())).into() } else { title };
        let ink = if count > 0 { Ink::On(color(colors.primary)) } else { Ink::Lit };
        status_bar::item("sounds", label, &ink, colors)
            .aria_expanded(self.mixer.is_some())
            .gap_1p5()
            .tooltip(hint(texts.get("ambient.openMixer")))
            .child(self.bar.sounds.mark())
            .child(status_bar::picture("audio-lines", 10., &ink, colors))
            .child(div().font_weight(FontWeight::MEDIUM).child(texts.get("ambient.statusButton")))
            .when(count > 0, |button| button.child(status_bar::after_a_line(count.to_string(), &ink, colors)))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_mixer(window, cx)))
    }
}
