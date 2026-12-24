//! The pictures of a document.
//!
//! Where a picture is, the application knows: the editor asks it for a resource that GPUI can load.
//! They are loaded when they are about to be drawn, made as small as they are shown, and forgotten
//! when they are far from the screen.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Asset, ImageAssetLoader, Pixels, RenderImage, Resource, SharedString, Size, px, size,
};
use lettera_doc::Node;

/// Says where the picture of an `image` node is.
pub type FindPicture = Rc<dyn Fn(&Node) -> Option<Resource>>;

/// The size that each picture has by itself.
pub(crate) type Sizes = HashMap<SharedString, Size<Pixels>>;

/// Wider than this, a picture is made smaller: a column of text is never wider, on any screen.
const WIDEST: u32 = 2048;

#[derive(Clone)]
pub(crate) struct Picture {
    pub image: Arc<RenderImage>,
    pub size: Size<Pixels>,
}

impl Asset for Picture {
    type Source = Resource;
    type Output = Result<Picture, SharedString>;

    fn load(source: Resource, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let whole = ImageAssetLoader::load(source, cx);
        async move {
            let image = whole.await.map_err(|e| SharedString::from(e.to_string()))?;
            let own = image.size(0);
            let size = size(px(own.width.0 as f32), px(own.height.0 as f32));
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

/// A copy that is not wider than [`WIDEST`]. Nothing if it is not needed, or if the picture moves.
fn smaller(image: &RenderImage) -> Option<Arc<RenderImage>> {
    let own = image.size(0);
    let (width, height) = (
        u32::try_from(own.width.0).ok()?,
        u32::try_from(own.height.0).ok()?,
    );
    if width <= WIDEST || image.frame_count() != 1 {
        return None;
    }
    let pixels =
        image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, image.as_bytes(0)?)?;
    let high = (u64::from(height) * u64::from(WIDEST) / u64::from(width)).max(1);
    let copy = image::imageops::thumbnail(&pixels, WIDEST, u32::try_from(high).ok()?);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(copy)])))
}
