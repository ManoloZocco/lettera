//! The diagrams of Mermaid. Merman lays them out as SVG, and Typst draws it with the fonts of the
//! document.

use merman::{
    MermaidEngine, OperationControl, ParseOptions, RenderOutput, RenderRequest, Renderer,
    SourcePresentationConfig,
};
use std::time::Duration;
use typst::layout::Abs;
use typst::text::{FontInstance, FontStretch, FontStyle, FontVariant, FontVariations, FontWeight};

use crate::Error;
use crate::world::Pages;

const FONT: &str = "Inter";

/// A diagram that takes more than this is not for a page.
const PATIENCE: Duration = Duration::from_secs(5);

/// The diagram as SVG, for a light or a dark page. An error says what is wrong in its source.
pub(crate) fn svg(source: &str, dark: bool, fonts: &Pages) -> Result<String, Error> {
    let config = SourcePresentationConfig::from_value(serde_json::json!({
        "look": "classic",
        "theme": if dark { "dark" } else { "default" },
        "fontFamily": FONT,
        "themeVariables": { "fontFamily": FONT },
    }));
    let renderer = Renderer::new()
        .with_presentation_engine(MermaidEngine::new().with_site_config(config))
        .with_parse_options(ParseOptions::strict());
    let mut request = renderer.default_svg_request();
    let face = |weight| {
        let variant = FontVariant::new(FontStyle::Normal, weight, FontStretch::NORMAL);
        let font = fonts.find_font(FONT, variant)?;
        Some(font.instantiate(variant, Abs::pt(16.), &FontVariations::default()))
    };
    if let (Some(regular), Some(bold)) = (face(FontWeight::REGULAR), face(FontWeight::BOLD)) {
        request.environment = request
            .environment
            .with_line_width_measurer(move |text, style| {
                let weight = style.font_weight.as_deref().unwrap_or("");
                let is_bold =
                    weight.starts_with("bold") || weight.parse().is_ok_and(|w: f64| w > 550.);
                Some(width(if is_bold { &bold } else { &regular }, text) * style.font_size)
            });
    }
    let control = OperationControl::new().with_deadline(PATIENCE);
    let output = renderer
        .render(RenderRequest::svg(source, control, request))
        .map_err(|error| Error(error.to_string()))?;
    match output {
        RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_string()),
        _ => Err(Error("this is not a diagram".into())),
    }
}

/// How wide a line is, for letters of size 1.
fn width(font: &FontInstance, text: &str) -> f64 {
    let glyphs = text.chars().filter_map(|c| font.ttf().glyph_index(c));
    glyphs
        .filter_map(|glyph| font.x_advance(glyph.0))
        .map(|advance| advance.get())
        .sum()
}
