//! The column with the settings of a deck of cards.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Div, Entity, Focusable, PromptButton, PromptLevel, Role, SharedString, Stateful, Subscription, Window, div, prelude::*, px};
use lettera_cards::{Align, Corner, Direction, Fill, Format, Gradient, MarkPlace, NumberFormat, Ratio, Resolution, Scope, Settings, Spacing};
use lettera_config::{Json, json, Object, presets::Preset};
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;

use crate::Environment;
use crate::environment::PRESETS;
use crate::cards::{CardsEvent, CardsView};
use crate::compile::field;
use crate::look::{self, color};
use crate::palette::field_style;
use crate::settings_panel;
use crate::ui::{button, option, outlined, pressable, steps, switch};

const FONTS: [&str; 4] = ["Inter", "Literata", "JetBrains Mono", "Special Elite"];
/// Those of today's app.
const COLORS: [&str; 10] =
    ["#ffffff", "#000000", "#1a1a1a", "#f5f5f5", "#faf8f0", "#e8f0fe", "#fde8ef", "#e6f4ea", "#fef7e0", "#f3e8fd"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Canvas,
    Typography,
    Elements,
    Margins,
    Export,
    Presets,
}

/// What is written in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Name {
    Color,
    From,
    To,
    Header,
    Footer,
    Mark,
}

impl Name {
    const ALL: [(Self, &'static str); 6] = [
        (Self::Color, "cardSettings.background"),
        (Self::From, "cardSettings.from"),
        (Self::To, "cardSettings.to"),
        (Self::Header, "cardSettings.headerText"),
        (Self::Footer, "cardSettings.footerText"),
        (Self::Mark, "cardMode.watermark.text"),
    ];

    fn now(self, settings: &Settings) -> String {
        let gradient = settings.background.gradient.clone().unwrap_or_default();
        match self {
            Self::Color => settings.background.color.clone(),
            Self::From => gradient.from,
            Self::To => gradient.to,
            Self::Header => settings.header.text.clone(),
            Self::Footer => settings.footer.text.clone(),
            Self::Mark => settings.export.watermark.text.clone(),
        }
    }

    /// A colour that is not one yet changes nothing.
    fn set(self, settings: &mut Settings, text: String) {
        let is_color = matches!(self, Self::Color | Self::From | Self::To);
        if is_color && lettera_cards::rgb(&text).is_none() {
            return;
        }
        match self {
            Self::Color => settings.background.color = text,
            Self::From => gradient(settings).from = text,
            Self::To => gradient(settings).to = text,
            Self::Header => settings.header.text = text,
            Self::Footer => settings.footer.text = text,
            Self::Mark => settings.export.watermark.text = text,
        }
    }
}

fn gradient(settings: &mut Settings) -> &mut Gradient {
    settings.background.gradient.get_or_insert_default()
}

pub(crate) struct Fields(Vec<(Name, Entity<EditorView>, Subscription)>);

impl Fields {
    pub(crate) fn new(settings: &Settings, window: &mut Window, cx: &mut Context<CardsView>) -> Self {
        let made = Name::ALL.into_iter().filter_map(|(name, label)| {
            let label = cx.global::<Environment>().texts.get(label);
            let view = field(label, &name.now(settings), window, cx)?;
            let events = cx.subscribe_in(&view, window, move |this, view, event, window, cx| {
                if matches!(event, EditorEvent::Changed) {
                    let text = view.read(cx).text().trim().to_owned();
                    this.change(|settings| name.set(settings, text), window, cx);
                }
            });
            Some((name, view, events))
        });
        Self(made.collect())
    }

    /// Shows the settings that changed elsewhere. Not in the field where the user is writing.
    pub(crate) fn follow(&self, settings: &Settings, window: &mut Window, cx: &mut App) {
        for (name, view, _) in &self.0 {
            let now = name.now(settings);
            if view.read(cx).text().trim() == now.trim() || view.focus_handle(cx).is_focused(window) {
                continue;
            }
            if let Ok(doc) = lettera_doc::plain::document(&now) {
                view.update(cx, |view, cx| view.follow(&doc, window, cx));
            }
        }
    }

    pub(crate) fn restyle(&self, window: &mut Window, cx: &mut App) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        for (_, view, _) in &self.0 {
            view.update(cx, |view, cx| view.set_style(style.clone(), cx));
        }
    }

    fn get(&self, name: Name) -> Option<Entity<EditorView>> {
        self.0.iter().find(|field| field.0 == name).map(|field| field.1.clone())
    }
}

/// A row of things to choose from: the value, its name for who does not see it, and what is shown.
type Choice<T> = (T, SharedString, SharedString);

fn row(label: SharedString, control: impl IntoElement) -> AnyElement {
    div().flex().items_center().justify_between().gap_2().child(label).child(control).into_any_element()
}

impl CardsView {
    fn choices<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        now: Option<T>,
        set: fn(&mut Settings, T),
        all: impl IntoIterator<Item = Choice<T>>,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = self.texts(cx).get(id);
        let buttons = all.into_iter().enumerate().map(|(ix, (value, name, shown))| {
            option((id, ix), name, now == Some(value), colors)
                .child(shown)
                .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| set(settings, value), window, cx)))
        });
        let buttons: Vec<_> = buttons.collect();
        let group = div().id(id).role(Role::Group).aria_label(label.clone()).flex().flex_wrap().gap_1().children(buttons);
        div().flex().flex_col().gap_1().child(label).child(group).into_any_element()
    }

    fn number(
        &self,
        id: &'static str,
        (now, text): (f64, String),
        (from, to, by): (f64, f64, f64),
        set: fn(&mut Settings, f64),
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (label, this) = (self.texts(cx).get(id), cx.weak_entity());
        let step = Rc::new(move |more: bool, window: &mut Window, cx: &mut App| {
            // Tenths of a tenth would pile up.
            let next = ((now + if more { by } else { -by }) / by).round() * by;
            let next = ((next * 100.).round() / 100.).clamp(from, to.max(from));
            this.update(cx, |this, cx| this.change(|settings| set(settings, next), window, cx)).ok();
        });
        row(label.clone(), steps(id, label, (now, text.into()), (from, to), step, colors))
    }

    fn on_off(&self, id: &'static str, on: bool, set: fn(&mut Settings, bool), colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let label = self.texts(cx).get(id);
        let button = switch(id, label.clone(), on, colors)
            .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| set(settings, !on), window, cx)));
        row(label, button)
    }

    fn written(&self, name: Name, colors: &Palette) -> Option<AnyElement> {
        let view = self.fields.get(name)?;
        let field = div().flex_1().h(px(28.)).px_2().py_1().rounded_md().border_1().border_color(color(colors.border)).overflow_hidden().child(view);
        Some(field.into_any_element())
    }

    fn section(&self, section: Section, label: &'static str, parts: impl IntoIterator<Item = AnyElement>, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let (label, is_open) = (self.texts(cx).get(label), self.open.contains(&section));
        let head = pressable(label.clone(), label.clone(), colors)
            .tab_index(0)
            .aria_expanded(is_open)
            .justify_between()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(label)
            .child(if is_open { "▾" } else { "▸" })
            .on_click(cx.listener(move |this, _, _, cx| {
                if is_open {
                    this.open.retain(|open| *open != section);
                } else {
                    this.open.push(section);
                }
                cx.notify();
            }));
        let body = is_open.then(|| div().flex().flex_col().gap_3().px_2().pb_3().children(parts));
        div().flex().flex_col().border_b_1().border_color(color(colors.border)).child(head).children(body)
    }

    fn canvas_settings(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (settings, texts) = (&self.deck.settings, self.texts(cx));
        // 16:9 is not offered in today's app either; a deck that has it keeps it.
        let ratios = Ratio::ALL.iter().filter(|ratio| **ratio != Ratio::Wide || settings.ratio == Ratio::Wide);
        let ratios: Vec<Choice<Ratio>> = ratios.map(|ratio| (*ratio, ratio.name().into(), ratio.name().into())).collect();
        let fills = [(Fill::Solid, texts.get("cardMode.solid")), (Fill::Gradient, texts.get("cardSettings.gradient"))];
        let swatches = COLORS.map(|value| (value, texts.with("colorPicker.swatch", "color", value)));
        let arrows = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];
        let names = ["up", "upRight", "right", "downRight", "down", "downLeft", "left", "upLeft"];
        let directions = Direction::ALL.iter().zip(arrows).zip(names);
        let directions: Vec<Choice<Direction>> =
            directions.map(|((way, arrow), name)| (*way, texts.get(&format!("cardSettings.direction.{name}")), arrow.into())).collect();
        let (from, to) = (texts.get("cardSettings.from"), texts.get("cardSettings.to"));

        let mut parts = vec![
            self.choices("cardSettings.aspectRatio", Some(settings.ratio), |s, ratio| s.set_ratio(ratio), ratios, colors, cx),
            self.choices("cardSettings.background", Some(settings.background.fill), |s, fill| {
                s.background.fill = fill;
                if fill == Fill::Gradient {
                    gradient(s);
                }
            }, fills.map(|(fill, name)| (fill, name.clone(), name)), colors, cx),
        ];
        if settings.background.fill == Fill::Solid {
            let buttons = swatches.into_iter().enumerate().map(|(ix, (value, name))| {
                option(("card-color", ix), name, settings.background.color.eq_ignore_ascii_case(value), colors)
                    .px_1()
                    .child(div().size(px(14.)).rounded_sm().border_1().border_color(color(colors.border)).bg(lettera_editor::parse_color(value).unwrap_or_default()))
                    .on_click(cx.listener(move |this, _, window, cx| this.change(|s| s.background.color = value.to_owned(), window, cx)))
            });
            parts.push(div().flex().flex_wrap().gap_1().children(buttons).into_any_element());
            parts.extend(self.written(Name::Color, colors));
        } else {
            let now = settings.background.gradient.as_ref().map(|gradient| gradient.direction);
            for (label, name) in [(from, Name::From), (to, Name::To)] {
                parts.extend(self.written(name, colors).map(|field| row(label, field)));
            }
            parts.push(self.choices("cardSettings.gradientDirection", now, |s, way| gradient(s).direction = way, directions, colors, cx));
        }
        parts
    }

    fn typography(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (settings, texts) = (&self.deck.settings, self.texts(cx));
        let spaces = || levels(texts);
        let aligns = [(Align::Left, "left", "⇤"), (Align::Center, "center", "↔"), (Align::Right, "right", "⇥"), (Align::Justify, "justify", "≡")];
        let aligns = aligns.map(|(align, name, sign)| (align, texts.get(&format!("cardSettings.alignment.{name}")), sign.into()));
        let (lines, gaps) = (spaces(), spaces());
        let (size, least) = (settings.font_size, settings.font_size_min);
        vec![
            self.fonts("cardSettings.bodyFont", &settings.fonts.body, |s, font| s.fonts.body = font.to_owned(), colors, cx),
            self.number("cardSettings.fontSize", (size, format!("{size} px")), (7., 48., 1.), |s, size| s.font_size = size, colors, cx),
            self.number("cardSettings.minFontSize", (least, format!("{least} px")), (5., size, 1.), |s, size| s.font_size_min = size, colors, cx),
            self.choices("cardSettings.lineHeight", Some(settings.spacing.line_height), |s, level| s.spacing.line_height = level, lines, colors, cx),
            self.choices("cardSettings.paragraphGap", Some(settings.spacing.paragraph_gap), |s, level| s.spacing.paragraph_gap = level, gaps, colors, cx),
            self.choices("cardSettings.alignment", Some(settings.align), |s, align| s.align = align, aligns, colors, cx),
        ]
    }

    fn fonts(&self, id: &'static str, now: &str, set: fn(&mut Settings, &'static str), colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = FONTS.into_iter().find(|font| *font == now);
        self.choices(id, now, set, FONTS.map(|font| (font, font.into(), font.into())), colors, cx)
    }

    fn elements(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (settings, texts) = (&self.deck.settings, self.texts(cx));
        let formats = [(NumberFormat::Current, "cardMode.currentOnly"), (NumberFormat::Total, "cardMode.currentTotal")];
        let formats = formats.map(|(format, name)| (format, texts.get(name), texts.get(name)));
        let corners = [(Corner::TopLeft, "topLeft", "↖"), (Corner::TopRight, "topRight", "↗"), (Corner::BottomLeft, "bottomLeft", "↙"), (Corner::BottomRight, "bottomRight", "↘")];
        let corners = corners.map(|(corner, name, sign)| (corner, texts.get(&format!("cardSettings.position.{name}")), sign.into()));

        let mut parts = vec![self.on_off("cardSettings.header", settings.header.enabled, |s, on| s.header.enabled = on, colors, cx)];
        if settings.header.enabled {
            parts.extend(self.written(Name::Header, colors));
            parts.push(self.fonts("cardSettings.headerFont", &settings.header.font, |s, font| s.header.font = font.to_owned(), colors, cx));
        }
        parts.push(self.on_off("cardSettings.footer", settings.footer.enabled, |s, on| s.footer.enabled = on, colors, cx));
        if settings.footer.enabled {
            parts.extend(self.written(Name::Footer, colors));
            parts.push(self.fonts("cardMode.fontFooter", &settings.footer.font, |s, font| s.footer.font = font.to_owned(), colors, cx));
        }
        parts.push(self.on_off("cardSettings.pageNumbers", settings.page_number.enabled, |s, on| s.page_number.enabled = on, colors, cx));
        if settings.page_number.enabled {
            parts.push(self.choices("cardSettings.format", Some(settings.page_number.format), |s, format| s.page_number.format = format, formats, colors, cx));
            parts.push(self.choices("cardSettings.position", Some(settings.page_number.position), |s, corner| s.page_number.position = corner, corners, colors, cx));
        }
        parts
    }

    fn margins(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.deck.settings;
        let (margins, tall, wide) = (&settings.margins, settings.margin_limit(false), settings.margin_limit(true));
        let all = levels(self.texts(cx));
        let one = |id, now: f64, limit, set, cx: &mut Context<Self>| self.number(id, (now, format!("{now} px")), (0., limit, 1.), set, colors, cx);
        vec![
            self.choices("cardSettings.padding", settings.margins_level(), |s, level| s.margins = s.ratio.margins_of(level), all, colors, cx),
            one("cardSettings.top", margins.top, tall, |s, size| s.margins.top = size, cx),
            one("cardSettings.bottom", margins.bottom, tall, |s, size| s.margins.bottom = size, cx),
            one("cardSettings.left", margins.left, wide, |s, size| s.margins.left = size, cx),
            one("cardSettings.right", margins.right, wide, |s, size| s.margins.right = size, cx),
        ]
    }

    fn export_settings(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (export, texts) = (&self.deck.settings.export, self.texts(cx));
        let mark = &export.watermark;
        let formats = [(Format::Png, "PNG"), (Format::Jpeg, "JPEG"), (Format::Pdf, "PDF")].map(|(format, name)| (format, name.into(), name.into()));
        let sizes = Resolution::ALL.iter().map(|size| (*size, size.name().into(), size.name().into()));
        let scopes = [(Scope::Current, "cardSettings.current"), (Scope::All, "cardSettings.all")];
        let scopes = scopes.map(|(scope, name)| (scope, texts.get(name), texts.get(name)));
        let places = MarkPlace::ALL.iter().zip([("topLeft", "↖"), ("topRight", "↗"), ("center", "•"), ("bottomLeft", "↙"), ("bottomRight", "↘")]);
        let places: Vec<Choice<MarkPlace>> =
            places.map(|(place, (name, sign))| (*place, texts.get(&format!("cardMode.watermark.position.{name}")), sign.into())).collect();
        let percent = |part: f64| (part, format!("{}%", (part * 100.).round()));

        let mut parts = vec![
            self.choices("cardSettings.exportFormat", Some(export.format), |s, format| s.export.format = format, formats, colors, cx),
            self.choices("cardSettings.scope", Some(export.scope), |s, scope| s.export.scope = scope, scopes, colors, cx),
        ];
        if export.format != Format::Pdf {
            parts.push(self.choices("cardSettings.resolution", Some(export.resolution), |s, size| s.export.resolution = size, sizes, colors, cx));
            if export.format == Format::Jpeg {
                parts.push(self.number("cardSettings.quality", percent(export.jpeg_quality), (0.1, 1., 0.05), |s, part| s.export.jpeg_quality = part, colors, cx));
            }
            if export.scope == Scope::All {
                parts.push(self.on_off("cardSettings.zip", export.zip, |s, on| s.export.zip = on, colors, cx));
            }
        }
        parts.push(self.on_off("cardMode.watermark.enable", mark.enabled, |s, on| s.export.watermark.enabled = on, colors, cx));
        if mark.enabled {
            parts.extend(self.written(Name::Mark, colors));
            parts.push(self.choices("cardMode.watermark.position", Some(mark.position), |s, place| s.export.watermark.position = place, places, colors, cx));
            parts.push(self.number("cardMode.watermark.opacity", percent(mark.opacity), (0.1, 1., 0.05), |s, part| s.export.watermark.opacity = part, colors, cx));
        }
        let name = self.texts(cx).get(if self.is_exporting { "cardMode.exporting" } else { "cardMode.exportConfirm" });
        let start = outlined("card-export", name, colors).debug_selector(|| "card-export".into());
        parts.push(start.on_click(cx.listener(|this, _, _, cx| {
            if !this.is_exporting {
                cx.emit(CardsEvent::Export);
            }
        })).into_any_element());
        parts
    }

    pub(crate) fn preset_field(window: &mut Window, cx: &mut Context<Self>) -> Option<(Entity<EditorView>, Subscription)> {
        let view = field(cx.global::<Environment>().texts.get("cardSettings.presetName"), "", window, cx)?;
        let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            if matches!(event, EditorEvent::Submitted) {
                this.save_preset(window, cx);
            }
        });
        Some((view, events))
    }

    fn save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((field, _)) = &self.preset else { return };
        let name = field.read(cx).text().trim().to_owned();
        let Ok(Json::Object(settings)) = json::parse(&self.deck.settings.to_json()) else { return };
        if name.is_empty() {
            return;
        }
        let id = Some(uuid::Uuid::new_v4().to_string());
        self.change_presets(|all| all.push(Preset { id, name, settings, extra: Object::new() }), cx);
        self.preset = Self::preset_field(window, cx);
    }

    fn change_presets(&self, change: impl FnOnce(&mut Vec<Preset>), cx: &mut Context<Self>) {
        let environment = cx.global_mut::<Environment>();
        change(&mut environment.presets);
        let saved = environment.save_presets();
        // The other decks show them too.
        settings_panel::changed(false, saved.then_some(()).ok_or(PRESETS), cx);
    }

    fn delete_preset(&self, preset: Preset, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let buttons = [PromptButton::ok(texts.get("common.delete")), PromptButton::cancel(texts.get("common.cancel"))];
        let answer = window.prompt(PromptLevel::Warning, &texts.get("cardSettings.deletePresetConfirm"), Some(&preset.name), &buttons, cx);
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| this.change_presets(|all| all.retain(|other| *other != preset), cx)).ok();
            }
        })
        .detach();
    }

    fn presets(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        if let Some((field, _)) = &self.preset {
            let save = outlined("card-preset-save", self.texts(cx).get("cardSettings.savePreset"), colors).debug_selector(|| "card-preset-save".into());
            parts.push(div().px_2().py_1().rounded_md().border_1().border_color(color(colors.border)).overflow_hidden().child(field.clone()).into_any_element());
            parts.push(save.on_click(cx.listener(|this, _, window, cx| this.save_preset(window, cx))).into_any_element());
        }
        let presets = cx.global::<Environment>().presets.clone();
        if presets.is_empty() {
            parts.push(div().text_color(color(colors.muted_foreground)).child(self.texts(cx).get("cardSettings.noPresets")).into_any_element());
        }
        for (ix, preset) in presets.into_iter().enumerate() {
            let texts = self.texts(cx);
            let (apply, delete) = (texts.with("cardSettings.presetApply", "name", &preset.name), texts.with("cardSettings.presetDelete", "name", &preset.name));
            let (name, settings) = (SharedString::from(preset.name.clone()), preset.settings.clone());
            let apply = button(("card-preset", ix), apply, colors).debug_selector(|| format!("card-preset-{ix}")).flex_1().justify_start().truncate().child(name);
            let apply = apply.on_click(cx.listener(move |this, _, window, cx| {
                if let Some(look) = Settings::from_json(&Json::Object(settings.clone()).to_pretty()) {
                    this.change(|settings| *settings = look, window, cx);
                }
            }));
            let delete = button(("card-preset-delete", ix), delete, colors).debug_selector(|| format!("card-preset-delete-{ix}")).child("×");
            let delete = delete.on_click(cx.listener(move |this, _, window, cx| this.delete_preset(preset.clone(), window, cx)));
            parts.push(div().flex().items_center().child(apply).child(delete).into_any_element());
        }
        parts
    }

    pub(crate) fn settings_panel(&self, colors: &Palette, _: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let parts = [
            (Section::Canvas, "cardSettings.canvas", self.canvas_settings(colors, cx)),
            (Section::Typography, "cardSettings.typography", self.typography(colors, cx)),
            (Section::Elements, "cardSettings.elements", self.elements(colors, cx)),
            (Section::Margins, "cardMode.settings.margins", self.margins(colors, cx)),
            (Section::Export, "cardSettings.export", self.export_settings(colors, cx)),
            (Section::Presets, "cardSettings.presets", self.presets(colors, cx)),
        ];
        let texts = self.texts(cx);
        let (title, reset) = (texts.get("cardSettings.title"), texts.get("cardSettings.resetDefaults"));
        div()
            .id("card-settings")
            .role(Role::Region)
            .aria_label(title)
            .flex_none()
            .w(px(280.))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.panel_scroll)
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .text_size(px(12.))
            .bg(color(colors.background))
            .border_l_1()
            .border_color(color(colors.border))
            .children(parts.into_iter().map(|(section, label, parts)| self.section(section, label, parts, colors, cx)).collect::<Vec<_>>())
            .child(
                outlined("card-reset", reset, colors)
                    .debug_selector(|| "card-reset".into())
                    .on_click(cx.listener(|this, _, window, cx| this.change(|settings| *settings = Settings::default(), window, cx))),
            )
    }
}

fn levels(texts: &crate::Texts) -> [Choice<Spacing>; 3] {
    [(Spacing::Compact, "cardSettings.compact"), (Spacing::Normal, "cardSettings.normal"), (Spacing::Wide, "cardSettings.wide")]
        .map(|(level, name)| (level, texts.get(name), texts.get(name)))
}
