//! The settings that have a range: the setters of `src/stores/app-store.ts`. A file read from the
//! disk does not go through here, as in the app: whoever writes a number by hand keeps it.

use crate::settings::Settings;

impl Settings {
    pub fn set_font_size(&mut self, size: f64) {
        self.font_size = size.clamp(12.0, 28.0);
    }

    /// In steps of 5%.
    pub fn set_editor_zoom(&mut self, zoom: f64) {
        self.editor_zoom = (zoom.clamp(0.75, 1.5) * 20.0).round() / 20.0;
    }

    pub fn set_export_pdf_font_size(&mut self, points: f64) {
        self.export_pdf_font_size_pt = points.clamp(10.0, 14.0);
    }

    pub fn set_distraction_free_font_size(&mut self, size: f64) {
        self.distraction_free_font_size = size.clamp(14.0, 36.0);
    }

    pub fn set_distraction_free_width(&mut self, width: f64) {
        self.distraction_free_width = width.clamp(500.0, 1200.0);
    }

    /// The recent files past the limit are forgotten at once.
    pub fn set_recent_files_limit(&mut self, limit: f64) {
        self.recent_files_limit = limit.round().clamp(1.0, 20.0);
        self.recent_files.truncate(self.recent_files_limit as usize);
    }

    pub fn set_sidebar_width(&mut self, width: f64) {
        self.sidebar_width = width.clamp(160.0, 600.0);
    }

    /// Where the line that is written stays, from the top (0) to the bottom (1).
    pub fn set_typewriter_position(&mut self, position: f64) {
        self.typewriter_position = position.clamp(0.0, 1.0);
    }

    pub fn set_focus_mode_opacity(&mut self, opacity: f64) {
        self.focus_mode_opacity = opacity.clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_stays_in_its_range() {
        let mut settings = Settings::default();
        assert_eq!((settings.sidebar_width, settings.typewriter_position, settings.editor_zoom), (260.0, 0.5, 1.0));
        type Case = (fn(&mut Settings, f64), fn(&Settings) -> f64, [(f64, f64); 3]);
        let cases: [Case; 9] = [
            (Settings::set_font_size, |s| s.font_size, [(3.0, 12.0), (19.0, 19.0), (99.0, 28.0)]),
            (Settings::set_editor_zoom, |s| s.editor_zoom, [(0.2, 0.75), (1.23, 1.25), (2.3, 1.5)]),
            (Settings::set_export_pdf_font_size, |s| s.export_pdf_font_size_pt, [(3.0, 10.0), (11.5, 11.5), (99.0, 14.0)]),
            (Settings::set_distraction_free_font_size, |s| s.distraction_free_font_size, [(3.0, 14.0), (20.0, 20.0), (99.0, 36.0)]),
            (Settings::set_distraction_free_width, |s| s.distraction_free_width, [(3.0, 500.0), (700.0, 700.0), (9999.0, 1200.0)]),
            (Settings::set_recent_files_limit, |s| s.recent_files_limit, [(0.0, 1.0), (7.6, 8.0), (99.0, 20.0)]),
            (Settings::set_sidebar_width, |s| s.sidebar_width, [(100.0, 160.0), (320.0, 320.0), (9999.0, 600.0)]),
            (Settings::set_typewriter_position, |s| s.typewriter_position, [(-0.1, 0.0), (0.33, 0.33), (1.5, 1.0)]),
            (Settings::set_focus_mode_opacity, |s| s.focus_mode_opacity, [(-1.0, 0.0), (0.3, 0.3), (2.0, 1.0)]),
        ];
        for (set, get, values) in cases {
            for (wanted, found) in values {
                set(&mut settings, wanted);
                assert_eq!(get(&settings), found, "{wanted}");
            }
        }
    }
}
