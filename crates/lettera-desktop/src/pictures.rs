//! The pictures: those that the user adds to a document, and the files that are only a picture.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{AssetSource, Context, ExternalPaths, Image, ImageFormat, PathPromptOptions, Pixels, Point, SharedString, Window, div, img, prelude::*, px};
use lettera_doc::commands;
use lettera_editor::{NewPicture, Place, is_picture};
use lettera_theme::Palette;
use lettera_workspace::panes::{Kind, Tab, TabId};
use lettera_workspace::paths::{extension, file_name, folder};

use crate::document::Document;
use crate::look::color;
use crate::window::LetteraWindow;
use crate::{export, icons, recent, web};

/// The folder of the pictures, beside the document.
const FOLDER: &str = "assets";

/// The pictures that are whole in their address, and those of the web: the editor asks for them as for those of the app.
pub struct Addresses(pub Option<web::Web>);

impl AssetSource for Addresses {
    fn load(&self, address: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if let Some(icon) = icons::find(address) {
            return Ok(Some(Cow::Borrowed(icon)));
        }
        if let Some(web) = self.0.as_ref().filter(|_| web::is_address(address)) {
            return Ok(web.picture(address).ok().map(Cow::Owned));
        }
        Ok(export::from_address(address).filter(|_| export::is_data(address)).map(Cow::Owned))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// What there is to know of a file that is only a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    size: Option<(u32, u32)>,
    bytes: u64,
}

impl Details {
    pub fn read(path: &str) -> Result<Self, String> {
        let data = lettera_disk::read_capped(Path::new(path))?;
        Ok(Self { size: export::picture_size(&data), bytes: data.len() as u64 })
    }

    fn told(&self, path: &str) -> String {
        let kind = match extension(path).as_str() {
            "jpeg" => "JPG".to_owned(),
            other => other.to_uppercase(),
        };
        let bytes = match self.bytes as f64 {
            bytes if bytes < 1024. => format!("{bytes} B"),
            bytes if bytes < 1024. * 1024. => format!("{:.1} KB", bytes / 1024.),
            bytes => format!("{:.1} MB", bytes / 1024. / 1024.),
        };
        let size = self.size.map(|(width, height)| format!("{width} × {height}  ·  "));
        format!("{}{kind}  ·  {bytes}", size.unwrap_or_default())
    }
}

/// The picture of a tab, as large as there is room for.
pub fn viewer(tab: &Tab<Document>, colors: &Palette, missing: SharedString) -> Option<impl IntoElement + use<>> {
    let (path, details) = (tab.path.clone()?, tab.content.picture.as_ref()?);
    let told: SharedString = details.told(&path).into();
    let name: SharedString = file_name(&path).to_owned().into();
    let muted = color(colors.muted_foreground);
    Some(
        div()
            .id("picture")
            .debug_selector(|| "picture".to_owned())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .p_8()
            .child(
                img(PathBuf::from(path))
                    .id("picture-itself")
                    .role(gpui::accesskit::Role::Image)
                    .aria_label(name)
                    .object_fit(gpui::ObjectFit::ScaleDown)
                    .flex_1()
                    .min_h_0()
                    .max_w_full()
                    .with_fallback(move || div().text_color(muted).child(missing.clone()).into_any_element()),
            )
            .child(div().id("picture-details").role(gpui::accesskit::Role::Label).aria_label(told.clone()).flex_none().text_size(px(12.)).text_color(muted).child(told)),
    )
}

/// A picture to keep.
pub(crate) enum New {
    Picture(NewPicture),
    /// One with a name that is good for its file.
    Named(String, Vec<u8>),
}

/// Keeps a picture beside its document, and gives back its address there. A document that has no file
/// yet has no folder: the address is the picture itself, or that of its file.
pub(crate) fn keep(picture: New, document: Option<&str>, now: i64) -> Result<String, String> {
    let (name, data) = match picture {
        New::Picture(NewPicture::File(file)) => {
            let Some(document) = document else {
                return Ok(file.to_string_lossy().replace('\\', "/"));
            };
            let name = file_name(&file.to_string_lossy()).to_owned();
            // One that is there already does not need a copy.
            let beside = Path::new(folder(document));
            if let Ok(inside) = file.strip_prefix(beside.join(FOLDER)) {
                return Ok(format!("{FOLDER}/{}", inside.to_string_lossy().replace('\\', "/")));
            }
            (name, std::fs::read(&file).map_err(|error| error.to_string())?)
        }
        New::Picture(NewPicture::Memory(Image { format, bytes, .. })) => {
            // The other programs, and the web, do not know these.
            let known = matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Webp | ImageFormat::Gif | ImageFormat::Svg);
            let (format, bytes) = match known {
                true => (format, bytes),
                false => (ImageFormat::Png, export::to_png(&bytes).ok_or("the picture cannot be read")?),
            };
            let whole = || format!("data:{};base64,{}", format.mime_type(), STANDARD.encode(&bytes));
            if document.is_none() {
                return Ok(whole());
            }
            (format!("image.{}", format.extension()), bytes)
        }
        New::Named(name, bytes) => {
            if document.is_none() {
                let kind = export::picture_kind(&bytes).ok_or("this is not a picture")?;
                let kind = match kind {
                    "jpg" => "jpeg",
                    "svg" => "svg+xml",
                    kind => kind,
                };
                return Ok(format!("data:image/{kind};base64,{}", STANDARD.encode(&bytes)));
            }
            (name, bytes)
        }
    };
    let Some(document) = document else { return Err("the document has no folder".to_owned()) };
    let safe = |c: char| if c.is_ascii_alphanumeric() || ".-".contains(c) { c } else { '_' };
    let name: String = name.chars().map(safe).collect();
    let beside = Path::new(folder(document)).join(FOLDER);
    std::fs::create_dir_all(&beside).map_err(|error| error.to_string())?;
    for n in 0.. {
        let name = format!("{}-{name}", now + n);
        match std::fs::File::create_new(beside.join(&name)) {
            Ok(mut file) => {
                return match std::io::Write::write_all(&mut file, &data) {
                    Ok(()) => Ok(format!("{FOLDER}/{name}")),
                    Err(error) => {
                        std::fs::remove_file(beside.join(&name)).ok();
                        Err(error.to_string())
                    }
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("no free name".to_owned())
}

impl LetteraWindow {
    /// Adds some pictures to the document of a tab, in the place kept for them. In the meantime the
    /// user can go on writing, or go to another tab.
    pub(crate) fn add_pictures(&mut self, id: TabId, pictures: Vec<NewPicture>, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, path)) = self.view(id, window, cx).map(|view| view.downgrade()).zip(self.panes.tab(id).map(|tab| tab.path.clone())) else {
            return;
        };
        let now = recent::now();
        cx.spawn_in(window, async move |this, cx| {
            let kept = cx.background_spawn(async move {
                let keep = |picture| keep(New::Picture(picture), path.as_deref(), now);
                pictures.into_iter().map(keep).collect::<Vec<Result<_, _>>>()
            });
            let (mut sources, mut failed) = (Vec::new(), None);
            for kept in kept.await {
                match kept {
                    Ok(src) => sources.push(commands::picture(src)),
                    Err(error) => failed = Some(error),
                }
            }
            view.update_in(cx, |view, window, cx| view.insert_pictures(place, &sources, window, cx)).ok();
            this.update(cx, |this, cx| {
                if let Some(error) = failed {
                    let text = this.texts(cx).get("image.addFailed");
                    this.notify("picture", text, Some(error.into()), None, cx);
                }
                this.read_files(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Asks for some files with a picture.
    pub(crate) fn ask_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.panes.active().filter(|tab| tab.kind == Kind::Rich).map(Tab::id) else { return };
        let Some(view) = self.view(id, window, cx) else { return };
        let Some(place) = view.update(cx, |view, _| view.keep_place(None)) else { return };
        let prompt = Some(self.texts(cx).get("command.insertImageFile"));
        let files = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt });
        cx.spawn_in(window, async move |this, cx| {
            let files = files.await.ok().and_then(Result::ok).flatten().unwrap_or_default();
            let pictures = files.into_iter().filter(|file| is_picture(file)).map(NewPicture::File).collect();
            this.update_in(cx, |this, window, cx| this.add_pictures(id, pictures, place, window, cx)).ok();
        })
        .detach();
    }

    /// Files from another program: the pictures go in the document that they are left on, all the rest
    /// is opened.
    pub(crate) fn dropped(&mut self, files: &ExternalPaths, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.dragged = None;
        let (pictures, mut others): (Vec<PathBuf>, Vec<PathBuf>) = files.paths().iter().cloned().partition(|file| is_picture(file));
        let shown = self.panes.panes().iter().filter_map(|pane| pane.active()).filter(|tab| tab.kind == Kind::Rich).map(Tab::id);
        let mut place = None;
        if !pictures.is_empty() {
            place = shown.collect::<Vec<_>>().into_iter().find_map(|id| {
                let view = self.view(id, window, cx)?;
                Some((id, view.update(cx, |view, _| view.keep_place(Some(at)))?))
            });
        }
        match place {
            Some((id, place)) => self.add_pictures(id, pictures.into_iter().map(NewPicture::File).collect(), place, window, cx),
            None => others.extend(pictures),
        }
        for file in others {
            let file = file.to_string_lossy().into_owned();
            if Path::new(&file).is_dir() {
                self.open_folder(file, cx);
            } else {
                self.open(&file, None, window, cx).detach();
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn png() -> Vec<u8> {
        let mut data = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(3, 2).write_to(&mut data, image::ImageFormat::Png).unwrap();
        data.into_inner()
    }

    #[test]
    fn a_picture_goes_beside_its_document() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        let document = path("uno.md");
        let document = document.to_str();
        std::fs::write(path("la mia foto.png"), png()).unwrap();
        let file = || NewPicture::File(path("la mia foto.png"));
        // Never over another one, even at the same time.
        assert_eq!(keep(New::Picture(file()), document, 7).unwrap(), "assets/7-la_mia_foto.png");
        assert_eq!(keep(New::Picture(file()), document, 7).unwrap(), "assets/8-la_mia_foto.png");
        assert_eq!(std::fs::read(path("assets/8-la_mia_foto.png")).unwrap(), png());
        // Already there.
        let inside = NewPicture::File(path("assets/7-la_mia_foto.png"));
        assert_eq!(keep(New::Picture(inside), document, 9).unwrap(), "assets/7-la_mia_foto.png");
        assert!(keep(New::Picture(NewPicture::File(path("manca.png"))), document, 9).is_err());
    }

    #[test]
    fn without_a_file_a_picture_is_its_own_address() {
        let copied = |format, bytes| NewPicture::Memory(Image::from_bytes(format, bytes));
        let src = keep(New::Picture(copied(ImageFormat::Png, png())), None, 7).unwrap();
        assert!(src.starts_with("data:image/png;base64,"));
        assert_eq!(Addresses(None).load(&src).unwrap().unwrap(), png());
        assert!(Addresses(None).load("icona.svg").unwrap().is_none());
        // What a browser does not show.
        let mut bmp = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(3, 2).write_to(&mut bmp, image::ImageFormat::Bmp).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let document = folder.path().join("uno.md");
        let src = keep(New::Picture(copied(ImageFormat::Bmp, bmp.into_inner())), document.to_str(), 7).unwrap();
        assert_eq!(src, "assets/7-image.png");
    }

    #[test]
    fn a_picture_says_what_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.png");
        std::fs::write(&file, png()).unwrap();
        let mut details = Details::read(file.to_str().unwrap()).unwrap();
        assert_eq!(details.size, Some((3, 2)));
        details.bytes = 1536;
        assert_eq!(details.told("a.jpeg"), "3 × 2  ·  JPG  ·  1.5 KB");
    }
}
