//! The pictures of a document.
//!
//! Where a picture is, the application knows: the editor asks it for a resource that GPUI can load.
//! They are loaded when they are about to be drawn, made as small as they are shown, and forgotten
//! when they are far from the screen.

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Asset, ImageAssetLoader, Pixels, RenderImage, Resource, SharedString, Size, Window, px,
    size,
};
use lettera_doc::Node;

/// Says where the picture of an `image` node is.
pub type FindPicture = Rc<dyn Fn(&Node) -> Option<Resource>>;

/// The size that each picture has by itself.
pub(crate) type Sizes = HashMap<SharedString, Size<Pixels>>;

/// Larger than this, a picture is made smaller: a column of text is never wider, on any screen, and
/// a graphics card does not take a picture that is much higher.
const LARGEST: (u32, u32) = (2048, 8192);

/// How many editors show each picture: what is loaded is one for all of them.
#[derive(Default)]
struct Shown(HashMap<Resource, usize>);

impl gpui::Global for Shown {}

/// An editor starts to show a picture.
pub(crate) fn hold(resource: &Resource, cx: &mut App) {
    *cx.default_global::<Shown>()
        .0
        .entry(resource.clone())
        .or_default() += 1;
}

/// An editor does not show it any more: if it was the last one, the picture is forgotten.
pub(crate) fn release(resource: &Resource, window: Option<&mut Window>, cx: &mut App) {
    let shown = &mut cx.default_global::<Shown>().0;
    match shown.get_mut(resource) {
        Some(count) if *count > 1 => *count -= 1,
        Some(_) => {
            shown.remove(resource);
            // Who holds a picture has already asked for it: this does not load it again.
            if let Some(Ok(picture)) = cx.fetch_asset::<Picture>(resource) {
                cx.drop_image(picture.image, window);
            }
            cx.remove_asset::<Picture>(resource);
        }
        None => {}
    }
}

/// How many editors show a picture.
#[cfg(test)]
pub(crate) fn holders(resource: &Resource, cx: &mut App) -> usize {
    let shown = &cx.default_global::<Shown>().0;
    shown.get(resource).copied().unwrap_or(0)
}

/// If a file has the name of a picture.
pub fn is_picture(file: &Path) -> bool {
    let kind = file.extension().unwrap_or_default().to_ascii_lowercase();
    let kinds = [
        "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "ico", "avif",
    ];
    kinds.iter().any(|known| kind == *known)
}

fn is_svg(resource: &Resource) -> bool {
    let name = match resource {
        Resource::Uri(uri) => uri.split(['?', '#']).next().unwrap_or_default().to_owned(),
        Resource::Path(path) => path.to_string_lossy().into_owned(),
        // Its address can be the whole picture.
        Resource::Embedded(name) => {
            return name.ends_with(".svg") || name.starts_with("data:image/svg");
        }
    };
    name.to_ascii_lowercase().ends_with(".svg")
}

#[derive(Clone)]
pub(crate) struct Picture {
    pub image: Arc<RenderImage>,
    pub size: Size<Pixels>,
}

impl Asset for Picture {
    type Source = Resource;
    type Output = Result<Picture, SharedString>;

    fn load(source: Resource, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        // GPUI draws them larger than they are, so that they stay sharp.
        let scale = if is_svg(&source) {
            gpui::SMOOTH_SVG_SCALE_FACTOR
        } else {
            1.
        };
        let whole = ImageAssetLoader::load(source, cx);
        async move {
            let image = whole.await.map_err(|e| SharedString::from(e.to_string()))?;
            let own = image.size(0);
            let size = size(px(own.width.0 as f32), px(own.height.0 as f32)) / scale;
            if size.width <= Pixels::ZERO || size.height <= Pixels::ZERO {
                return Err("the picture is empty".into());
            }
            Ok(Picture {
                image: smaller(&image).unwrap_or(image),
                size,
            })
        }
    }
}

/// A copy that is not larger than [`LARGEST`]. Nothing if it is not needed, or if the picture moves.
fn smaller(image: &RenderImage) -> Option<Arc<RenderImage>> {
    let own = image.size(0);
    let (width, height) = (
        u32::try_from(own.width.0).ok()?,
        u32::try_from(own.height.0).ok()?,
    );
    if image.frame_count() != 1 {
        return None;
    }
    let (width_now, height_now) = fit(width, height)?;
    let pixels =
        image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, image.as_bytes(0)?)?;
    let copy = image::imageops::thumbnail(&pixels, width_now, height_now);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(copy)])))
}

/// The size that a picture has to have, if it is not its own.
fn fit(width: u32, height: u32) -> Option<(u32, u32)> {
    let share = |own: u32, most: u32| f64::from(most) / f64::from(own.max(1));
    let share = share(width, LARGEST.0).min(share(height, LARGEST.1));
    let scaled = |own: u32| ((f64::from(own) * share) as u32).max(1);
    (share < 1.).then(|| (scaled(width), scaled(height)))
}

#[cfg(test)]
#[test]
fn a_large_picture_is_made_smaller() {
    assert_eq!(fit(2048, 8192), None);
    assert_eq!(fit(6000, 4000), Some((2048, 1365)));
    assert_eq!(fit(1200, 20_000), Some((491, 8192)));
    assert_eq!(fit(100_000, 1), Some((2048, 1)));
}
