//! The look of a deck: what is in the frontmatter of its file (`CardSettings` in the app of today).

use yaml_rust2::{yaml::Hash, Yaml};

/// An enum whose values have a name in the file.
macro_rules! named {
    ($(#[$doc:meta])* $name:ident { $($value:ident = $text:literal),+ $(,)? } default $default:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($value),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$value),+];

            pub fn name(self) -> &'static str {
                match self { $(Self::$value => $text),+ }
            }

            pub fn of(name: &str) -> Option<Self> {
                match name { $($text => Some(Self::$value),)+ _ => None }
            }
        }

        impl Default for $name {
            fn default() -> Self { Self::$default }
        }

        impl Field for $name {
            fn read(yaml: &Yaml) -> Option<Self> { Self::of(yaml.as_str()?) }
            fn write(&self) -> Yaml { Yaml::String(self.name().to_owned()) }
        }
    };
}

/// A value of the file. One that is not as it should be is as if it was not there.
trait Field: Sized {
    fn read(yaml: &Yaml) -> Option<Self>;
    fn write(&self) -> Yaml;
}

impl Field for bool {
    fn read(yaml: &Yaml) -> Option<Self> {
        yaml.as_bool()
    }
    fn write(&self) -> Yaml {
        Yaml::Boolean(*self)
    }
}

impl Field for f64 {
    fn read(yaml: &Yaml) -> Option<Self> {
        yaml.as_i64().map(|n| n as f64).or_else(|| yaml.as_f64()).filter(|n| n.is_finite())
    }
    fn write(&self) -> Yaml {
        Yaml::Real(self.to_string())
    }
}

impl Field for String {
    /// A text that looks like a number is one that somebody wrote by hand without quotes.
    fn read(yaml: &Yaml) -> Option<Self> {
        match yaml {
            Yaml::String(text) | Yaml::Real(text) => Some(text.clone()),
            Yaml::Integer(n) => Some(n.to_string()),
            _ => None,
        }
    }
    fn write(&self) -> Yaml {
        Yaml::String(self.clone())
    }
}

/// A struct whose fields have a name in the file, in the order in which they are written.
macro_rules! fields {
    ($(#[$doc:meta])* $name:ident { $($(#[$about:meta])* $field:ident: $kind:ty = $key:literal or $default:expr),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name { $($(#[$about])* pub $field: $kind),+ }

        impl Default for $name {
            fn default() -> Self { Self { $($field: $default),+ } }
        }

        impl $name {
            #[allow(dead_code)]
            const KEYS: &'static [&'static str] = &[$($key),+];
        }

        impl Field for $name {
            fn read(yaml: &Yaml) -> Option<Self> {
                yaml.as_hash()?;
                let default = Self::default();
                Some(Self { $($field: <$kind>::read(&yaml[$key]).unwrap_or(default.$field)),+ })
            }
            fn write(&self) -> Yaml {
                let mut hash = Hash::new();
                $(match self.$field.write() {
                    Yaml::BadValue => {}
                    value => { hash.insert(Yaml::String($key.to_owned()), value); }
                })+
                Yaml::Hash(hash)
            }
        }
    };
}

named!(
    /// Width and height of a card.
    Ratio { Square = "1:1", Portrait = "3:4", Post = "4:5", Story = "9:16", Wide = "16:9" } default Story);
named!(Spacing { Compact = "compact", Normal = "normal", Wide = "wide" } default Normal);
named!(Align { Left = "left", Center = "center", Right = "right", Justify = "justify" } default Left);
named!(Fill { Solid = "solid", Gradient = "gradient" } default Solid);
named!(
    Direction {
        Up = "to top", UpRight = "to top-right", Right = "to right", DownRight = "to bottom-right",
        Down = "to bottom", DownLeft = "to bottom-left", Left = "to left", UpLeft = "to top-left",
    } default Down);
named!(NumberFormat { Current = "current", Total = "current/total" } default Total);
named!(
    Corner { TopLeft = "top-left", TopRight = "top-right", BottomLeft = "bottom-left", BottomRight = "bottom-right" }
    default BottomRight);
named!(
    MarkPlace {
        TopLeft = "top-left", TopRight = "top-right", Center = "center", BottomLeft = "bottom-left", BottomRight = "bottom-right",
    } default BottomRight);
named!(Format { Png = "png", Jpeg = "jpeg", Pdf = "pdf" } default Png);
named!(Resolution { Single = "1x", Double = "2x" } default Double);
named!(Scope { Current = "current", All = "all" } default Current);

fields!(Gradient {
    from: String = "from" or "#ffffff".into(),
    to: String = "to" or "#000000".into(),
    direction: Direction = "direction" or Direction::Down,
});

/// The colours of a gradient stay in the file when it is not used.
impl Field for Option<Gradient> {
    fn read(yaml: &Yaml) -> Option<Self> {
        Gradient::read(yaml).map(Some)
    }
    fn write(&self) -> Yaml {
        self.as_ref().map_or(Yaml::BadValue, Field::write)
    }
}

fields!(Background {
    fill: Fill = "type" or Fill::Solid,
    color: String = "color" or "#ffffff".into(),
    gradient: Option<Gradient> = "gradient" or None,
});
fields!(Fonts {
    title: String = "title" or "Inter".into(),
    body: String = "body" or "Literata".into(),
    footer: String = "footer" or "Inter".into(),
});
fields!(Spaces {
    line_height: Spacing = "lineHeight" or Spacing::Normal,
    paragraph_gap: Spacing = "paragraphGap" or Spacing::Normal,
});
fields!(PageNumber {
    enabled: bool = "enabled" or false,
    format: NumberFormat = "format" or NumberFormat::Total,
    position: Corner = "position" or Corner::BottomRight,
});
fields!(
    /// The strip above or below the text.
    Strip {
        enabled: bool = "enabled" or false,
        text: String = "text" or String::new(),
        font: String = "font" or "Inter".into(),
    });
fields!(
    /// The safe area, in the pixels of a card of [`crate::WIDTH`].
    Margins {
        top: f64 = "top" or 74.,
        bottom: f64 = "bottom" or 74.,
        left: f64 = "left" or 24.,
        right: f64 = "right" or 24.,
    });
fields!(Watermark {
    enabled: bool = "enabled" or false,
    text: String = "text" or "Lettera".into(),
    position: MarkPlace = "position" or MarkPlace::BottomRight,
    opacity: f64 = "opacity" or 0.8,
});
fields!(Export {
    format: Format = "format" or Format::Png,
    resolution: Resolution = "resolution" or Resolution::Double,
    scope: Scope = "scope" or Scope::Current,
    zip: bool = "zip" or false,
    jpeg_quality: f64 = "jpegQuality" or 0.9,
    watermark: Watermark = "watermark" or Watermark::default(),
});
fields!(Settings {
    ratio: Ratio = "aspectRatio" or Ratio::Story,
    background: Background = "background" or Background::default(),
    fonts: Fonts = "fonts" or Fonts::default(),
    font_size: f64 = "fontSize" or 18.,
    font_size_min: f64 = "fontSizeMin" or 7.,
    spacing: Spaces = "spacing" or Spaces::default(),
    align: Align = "alignment" or Align::Left,
    page_number: PageNumber = "pageNumber" or PageNumber::default(),
    header: Strip = "header" or Strip::default(),
    footer: Strip = "footer" or Strip::default(),
    margins: Margins = "safeMargins" or Margins::default(),
    export: Export = "exportOptions" or Export::default(),
});

impl Settings {
    /// From the frontmatter, with what it has that is not of the cards: the app keeps it as it is.
    pub(crate) fn read(yaml: &Yaml) -> (Self, Hash) {
        let mut settings = <Self as Field>::read(yaml).unwrap_or_default();
        // Sizes that a card can have, whatever is in the file.
        settings.font_size = settings.font_size.clamp(1., 200.);
        settings.font_size_min = settings.font_size_min.clamp(1., 200.);
        for margin in [&mut settings.margins.top, &mut settings.margins.bottom, &mut settings.margins.left, &mut settings.margins.right] {
            *margin = margin.clamp(0., 500.);
        }
        settings.export.jpeg_quality = settings.export.jpeg_quality.clamp(0.1, 1.);
        settings.export.watermark.opacity = settings.export.watermark.opacity.clamp(0.1, 1.);
        let is_ours = |key: &Yaml| key.as_str().is_some_and(|key| key == "cardMode" || Self::KEYS.contains(&key));
        let others = yaml.as_hash().into_iter().flatten().filter(|(key, _)| !is_ours(key));
        (settings, others.map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    /// A look that the user saved, without what makes a file a deck.
    pub fn to_json(&self) -> String {
        crate::yaml::to_json(&<Self as Field>::write(self)).to_string()
    }

    /// JSON is a part of YAML.
    pub fn from_json(text: &str) -> Option<Self> {
        let yaml = crate::yaml::read(text)?;
        yaml.as_hash()?;
        Some(Self::read(&yaml).0)
    }

    pub(crate) fn write(&self, others: &Hash) -> Yaml {
        let mut all = Hash::new();
        all.insert(Yaml::String("cardMode".to_owned()), Yaml::Boolean(true));
        if let Yaml::Hash(ours) = <Self as Field>::write(self) {
            all.extend(ours);
        }
        all.extend(others.iter().map(|(key, value)| (key.clone(), value.clone())));
        Yaml::Hash(all)
    }
}
