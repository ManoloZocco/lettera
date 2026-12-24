/// A color of the screen (sRGB), as CSS has it: the channels from 0 to 255, the opacity from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color::new(0, 0, 0, 0.0);

    pub const fn new(red: u8, green: u8, blue: u8, alpha: f32) -> Self {
        Color { red, green, blue, alpha }
    }

    /// The same color, with another opacity.
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Color { alpha, ..self }
    }

    fn channels(self) -> [f64; 3] {
        [self.red, self.green, self.blue].map(f64::from)
    }

    /// What is seen when this color is over an opaque one: the channels, from 0 to 255.
    fn seen_over(self, below: [f64; 3]) -> [f64; 3] {
        let alpha = f64::from(self.alpha);
        let own = self.channels();
        std::array::from_fn(|i| own[i] * alpha + below[i] * (1.0 - alpha))
    }

    /// The contrast of WCAG 2, from 1 to 21, of this color over some layers: the first one is at
    /// the bottom, and opaque.
    pub fn contrast_on(self, layers: &[Color]) -> f64 {
        let ground = layers.iter().fold([255.0; 3], |below, layer| layer.seen_over(below));
        let own = luminance(self.seen_over(ground)) + 0.05;
        let ground = luminance(ground) + 0.05;
        own.max(ground) / own.min(ground)
    }
}

fn luminance(channels: [f64; 3]) -> f64 {
    let [red, green, blue] = channels.map(|channel| {
        let value = channel / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contrast_is_the_one_of_wcag() {
        let black = Color::new(0, 0, 0, 1.0);
        let white = Color::new(255, 255, 255, 1.0);
        assert!((black.contrast_on(&[white]) - 21.0).abs() < 1e-9);
        assert!((white.contrast_on(&[white]) - 1.0).abs() < 1e-9);
        // The lightest gray that passes on white.
        assert!((Color::new(118, 118, 118, 1.0).contrast_on(&[white]) - 4.54).abs() < 0.01);
        assert!((black.with_alpha(0.0).contrast_on(&[white]) - 1.0).abs() < 1e-9);
    }
}
