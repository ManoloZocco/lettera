//! A deck of cards as pictures, or as a PDF.

use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui::{ClipboardItem, Context, Image, ImageFormat, PathPromptOptions, Window, prelude::*};
use lettera_cards::{Align, Deck, Fill, Format, MarkPlace, Resolution, STRIP_FONT, STRIP_GAP, STRIP_HEIGHT, Scope, WIDTH, Zone};
use lettera_pdf::{Background, CardLook, Mark, Pages, Strip};
use lettera_workspace::panes::{Tab, TabId};

use crate::Environment;
use crate::export;
use crate::notices::Mood;
use crate::window::{LetteraWindow, home};

/// A deck as it is on the screen, with what its pages need.
struct Job {
    deck: Deck,
    title: String,
    /// The folder of the pictures.
    home: Option<String>,
    language: String,
}

/// The pages of some cards, that are a part of the deck.
fn pages(job: &Job, wanted: Range<usize>) -> Result<Pages, String> {
    let deck = &job.deck;
    let settings = &deck.settings;
    let rgb = |color: &str| lettera_cards::rgb(color).unwrap_or([255; 3]);
    let strip = |zone: Option<Zone>, font: &str, ix: usize| {
        let number = settings.number(ix, deck.cards.len());
        zone.map(|zone| Strip { text: zone.text.unwrap_or_default(), font: font.to_owned(), number: zone.number.map(|left| (number, left)) })
    };
    let cards = deck.cards.iter().enumerate().skip(wanted.start).take(wanted.len()).map(|(ix, card)| {
        let zones = settings.zones(&card.own);
        lettera_pdf::Card {
            doc: card.doc.to_model(),
            size: card.own.font_size.unwrap_or(settings.font_size),
            font: card.own.body_font.clone().unwrap_or_else(|| settings.fonts.body.clone()),
            align: Some(card.own.align.unwrap_or(settings.align).name()).filter(|name| *name != Align::Left.name()),
            header: strip(zones.header, &settings.header.font, ix),
            footer: strip(zones.footer, &settings.footer.font, ix),
        }
    });
    let cards: Vec<_> = cards.collect();
    let mark = &settings.export.watermark;
    let look = CardLook {
        title: job.title.clone(),
        language: job.language.clone(),
        size: (WIDTH, settings.ratio.height()),
        margins: [settings.margins.top, settings.margins.right, settings.margins.bottom, settings.margins.left],
        background: match &settings.background.gradient {
            Some(gradient) if settings.background.fill == Fill::Gradient => {
                Background::Gradient { from: rgb(&gradient.from), to: rgb(&gradient.to), angle: gradient.direction.angle().into() }
            }
            _ => Background::Plain(rgb(&settings.background.color)),
        },
        is_dark: settings.is_dark(),
        color: settings.text_color(),
        line_height: settings.spacing.line_height.line_height(),
        paragraph_gap: settings.spacing.paragraph_gap.paragraph_gap(),
        strip: (STRIP_HEIGHT, STRIP_FONT, STRIP_GAP),
        mark: (mark.enabled && !mark.text.trim().is_empty()).then(|| Mark {
            text: mark.text.trim().to_owned(),
            place: match mark.position {
                MarkPlace::TopLeft => (-1, -1),
                MarkPlace::TopRight => (1, -1),
                MarkPlace::Center => (0, 0),
                MarkPlace::BottomLeft => (-1, 1),
                MarkPlace::BottomRight => (1, 1),
            },
            opacity: mark.opacity,
        }),
    };
    let fonts = cards.iter().map(|card| card.font.as_str()).chain([settings.header.font.as_str(), settings.footer.font.as_str()]);
    let resources = export::resources(cards.iter().map(|card| &card.doc), job.home.as_deref(), fonts);
    lettera_pdf::lay_out_cards(&cards, &look, &resources).map_err(|error| error.to_string())
}

fn picture(pages: &Pages, page: usize, deck: &Deck, format: Format) -> Result<Vec<u8>, String> {
    let options = &deck.settings.export;
    let width = deck.settings.ratio.pixels().0 * if options.resolution == Resolution::Double { 2 } else { 1 };
    let failed = |error: image::ImageError| error.to_string();
    let picture = pages.picture(page, width).ok_or_else(|| format!("page {page}"))?;
    let picture = image::RgbaImage::from_raw(picture.width, picture.height, picture.pixels).ok_or_else(|| format!("page {page}"))?;
    let mut data = Vec::new();
    if format == Format::Jpeg {
        // The cards have no holes: nothing is lost with the fourth byte.
        let picture = image::DynamicImage::ImageRgba8(picture).into_rgb8();
        let quality = (options.jpeg_quality * 100.).round().clamp(1., 100.) as u8;
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, quality).encode_image(&picture).map_err(failed)?;
    } else {
        picture.write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Png).map_err(failed)?;
    }
    Ok(data)
}

/// A name for each file, when they are more than one.
fn names(count: usize, format: Format) -> impl Iterator<Item = String> {
    let end = extension(format);
    (1..=count).map(move |n| format!("slide-{n:02}.{end}"))
}

fn extension(format: Format) -> &'static str {
    match format {
        Format::Png => "png",
        Format::Jpeg => "jpg",
        Format::Pdf => "pdf",
    }
}

/// Where some files can go without taking the place of others: the folder itself, or a new one in it.
fn room_for(folder: PathBuf, names: &[String]) -> Result<PathBuf, String> {
    if names.iter().all(|name| !folder.join(name).exists()) {
        return Ok(folder);
    }
    for n in 1.. {
        let new = folder.join(if n == 1 { "cards".to_owned() } else { format!("cards {n}") });
        match std::fs::create_dir(&new) {
            Ok(()) => return Ok(new),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(folder)
}

fn zipped(files: impl Iterator<Item = (String, Result<Vec<u8>, String>)>) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // They are pictures: there is nothing left to press.
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in files {
        zip.start_file(name, options).map_err(|error| error.to_string())?;
        zip.write_all(&data?).map_err(|error| error.to_string())?;
    }
    Ok(zip.finish().map_err(|error| error.to_string())?.into_inner())
}

/// Writes the cards where the user said: a file, or a folder if each card has its own.
fn write(job: &Job, wanted: Range<usize>, to: &Path) -> Result<(), String> {
    let deck = &job.deck;
    let (options, count) = (&deck.settings.export, wanted.len());
    let pages = pages(job, wanted)?;
    let one = |page| picture(&pages, page, deck, options.format);
    if options.format == Format::Pdf {
        return lettera_disk::atomic_write(to, &export::to_pdf(&pages)?);
    }
    if options.scope == Scope::Current {
        return lettera_disk::atomic_write(to, &one(0)?);
    }
    let names: Vec<String> = names(count, options.format).collect();
    if options.zip {
        let files = names.into_iter().enumerate().map(|(page, name)| (name, one(page)));
        return lettera_disk::atomic_write(to, &zipped(files)?);
    }
    let folder = room_for(to.to_owned(), &names)?;
    names.iter().enumerate().try_for_each(|(page, name)| lettera_disk::atomic_write(&folder.join(name), &one(page)?))
}

impl LetteraWindow {
    fn deck_to_export(&self, id: TabId, cx: &Context<Self>) -> Option<(Job, usize)> {
        let (cards, _) = self.decks.get(&id)?;
        let (deck, active) = (cards.read(cx).on_the_screen(cx), cards.read(cx).active());
        let tab: &Tab<_> = self.panes.tab(id)?;
        let language = export::language(&cx.global::<Environment>().settings);
        Some((Job { deck, title: tab.title.clone(), home: home(tab).map(str::to_owned), language }, active))
    }

    pub(crate) fn export_cards(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some((job, active)) = self.deck_to_export(id, cx) else { return };
        let options = &job.deck.settings.export;
        let (is_one, is_pdf) = (options.scope == Scope::Current || job.deck.cards.len() == 1, options.format == Format::Pdf);
        let wanted = if is_one { active..active + 1 } else { 0..job.deck.cards.len() };
        let folder = job.home.clone().map(PathBuf::from).or_else(std::env::home_dir).unwrap_or_default();
        let is_file = is_one || is_pdf || options.zip;
        let name = match (is_one, options.zip && !is_pdf) {
            (true, _) => format!("card.{}", extension(options.format)),
            (false, true) => "cards.zip".to_owned(),
            (false, false) => format!("cards.{}", extension(options.format)),
        };
        let (file, folder) = if is_file {
            (Some(cx.prompt_for_new_path(&folder, Some(&name))), None)
        } else {
            let prompt = Some(self.texts(cx).get("cardMode.selectExportFolder"));
            (None, Some(cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt })))
        };
        cx.spawn_in(window, async move |this, cx| {
            let to = match (file, folder) {
                (Some(file), _) => file.await.ok().and_then(Result::ok).flatten(),
                (_, Some(folder)) => folder.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next()),
                _ => None,
            };
            let Some(to) = to else { return };
            this.update(cx, |this, cx| this.exporting_cards(id, true, cx)).ok();
            let written = cx.background_spawn(async move { write(&job, wanted, &to) }).await;
            this.update(cx, |this, cx| {
                this.exporting_cards(id, false, cx);
                if let Err(error) = written {
                    let text = this.texts(cx).get("cardMode.exportFailed");
                    this.notify(Mood::Bad, "export", text, Some(error.into()), None, cx);
                }
                this.read_files(cx);
            })
            .ok();
        })
        .detach();
    }

    fn exporting_cards(&self, id: TabId, is_busy: bool, cx: &mut Context<Self>) {
        if let Some((cards, _)) = self.decks.get(&id) {
            cards.update(cx, |cards, cx| {
                cards.is_exporting = is_busy;
                cx.notify();
            });
        }
    }

    /// The picture of the card with the cursor, for another app.
    pub(crate) fn copy_card(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some((job, active)) = self.deck_to_export(id, cx) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let made = cx.background_spawn(async move {
                let pages = pages(&job, active..active + 1)?;
                picture(&pages, 0, &job.deck, Format::Png)
            });
            let made = made.await;
            this.update(cx, |this, cx| {
                let (key, detail) = match made {
                    Ok(data) => {
                        cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, data)));
                        ("cardMode.copiedToClipboard", None)
                    }
                    Err(error) => ("cardMode.copyFailed", Some(error.into())),
                };
                let text = this.texts(cx).get(key);
                this.notify(Mood::of(detail.is_none()), "export", text, detail, None, cx);
            })
            .ok();
        })
        .detach();
    }
}
