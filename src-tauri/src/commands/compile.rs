use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::collections::HashMap;

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileDocumentInput {
    pub id: String,
    pub title: String,
    pub html: String,
    pub markdown: String,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileConfigInput {
    pub separator: String,
    pub auto_heading: bool,
    pub heading_level: u8,
    pub font_family: String,
    pub font_size_pt: f32,
    pub line_spacing: String,
    pub margins: String,
    pub page_numbers: bool,
    pub page_number_position: String,
    pub variables: Option<HashMap<String, String>>,
}

const CHROME_REQUIRED_PDF: &[u8] = b"%PDF-1.4\n\
1 0 obj\n\
<< /Type /Catalog /Pages 2 0 R >>\n\
endobj\n\
2 0 obj\n\
<< /Type /Pages /Kids [ 3 0 R ] /Count 1 >>\n\
endobj\n\
3 0 obj\n\
<< /Type /Page /Parent 2 0 R /MediaBox [ 0 0 612 792 ] /Resources 4 0 R /Contents 5 0 R >>\n\
endobj\n\
4 0 obj\n\
<< /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>\n\
endobj\n\
5 0 obj\n\
<< /Length 73 >>\n\
stream\n\
BT\n\
/F1 12 Tf\n\
72 712 Td\n\
(Google Chrome is required to generate PDF previews. Please install it.) Tj\n\
ET\n\
endstream\n\
endobj\n\
xref\n\
0 6\n\
0000000000 65535 f \n\
0000000009 00000 n \n\
0000000058 00000 n \n\
0000000115 00000 n \n\
0000000216 00000 n \n\
0000000301 00000 n \n\
trailer\n\
<< /Size 6 /Root 1 0 R >>\n\
startxref\n\
424\n\
%%EOF\n";

fn app_cache_dir() -> PathBuf {
    let cache_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("lettera")
        .join("cache");
    if !cache_dir.exists() {
        let _ = std::fs::create_dir_all(&cache_dir);
    }
    cache_dir
}

fn find_chrome_executable() -> Option<PathBuf> {
    // 1. Check OS specific standard locations
    #[cfg(target_os = "macos")]
    {
        let mac_paths = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary",
        ];
        for path in mac_paths {
            if Path::new(path).exists() {
                return Some(PathBuf::from(path));
            }
        }
        // Per-user install location (~/Applications)
        if let Some(home) = dirs::home_dir() {
            let user_chrome =
                home.join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
            if user_chrome.exists() {
                return Some(user_chrome);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let win_paths = [
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Users\\Default\\AppData\\Local\\Google\\Chrome\\Application\\chrome.exe",
        ];
        for path in win_paths {
            if Path::new(path).exists() {
                return Some(PathBuf::from(path));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let linux_paths = [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium-browser",
            "/usr/bin/chromium",
        ];
        for path in linux_paths {
            if Path::new(path).exists() {
                return Some(PathBuf::from(path));
            }
        }
    }

    // 2. Fallback to PATH commands
    let fallback_cmds = ["google-chrome", "chrome", "chromium", "google-chrome-stable"];
    for cmd in fallback_cmds {
        if let Ok(output) = Command::new("which").arg(cmd).output() {
            if output.status.success() {
                let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path_str.is_empty() && Path::new(&path_str).exists() {
                    return Some(PathBuf::from(path_str));
                }
            }
        }
    }

    None
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Font family names are interpolated into a CSS string context; restrict them
/// to characters that cannot terminate the string or open a new HTML/CSS
/// context. Anything else falls back to a safe default.
fn sanitize_font_family(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | ',' | '.'))
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "Georgia".to_string()
    } else {
        clean.to_string()
    }
}

fn substitute_variables(text: &str, variables: &HashMap<String, String>) -> String {
    let mut result = text.to_string();
    for (key, val) in variables {
        let placeholder = format!("{{{{{}}}}}", key);
        result = result.replace(&placeholder, val);
    }
    result
}

pub fn compile_html_to_pdf(html_content: &str) -> Result<String, String> {
    let cache_dir = app_cache_dir();
    let temp_html_path = cache_dir.join("compile_temp.html");
    let output_pdf_path = cache_dir.join("compile_preview.pdf");

    std::fs::write(&temp_html_path, html_content)
        .map_err(|e| format!("Failed to write temporary HTML: {}", e))?;

    if let Some(chrome_bin) = find_chrome_executable() {
        let output = Command::new(chrome_bin)
            .arg("--headless")
            .arg("--disable-gpu")
            // Without these Chrome prints the date, the title and the file
            // path at the top and bottom of every page. The first is the
            // current name, the second the one older versions know.
            .arg("--no-pdf-header-footer")
            .arg("--print-to-pdf-no-header")
            .arg(format!("--print-to-pdf={}", output_pdf_path.to_string_lossy()))
            .arg(temp_html_path.to_string_lossy().to_string())
            .output();

        match output {
            Ok(out) if out.status.success() => {
                crate::commands::files::add_trusted_scope(cache_dir);
                Ok(output_pdf_path.to_string_lossy().to_string())
            }
            Ok(out) => {
                let err_msg = String::from_utf8_lossy(&out.stderr).to_string();
                Err(format!("Chrome execution failed: {}", err_msg))
            }
            Err(e) => Err(format!("Failed to run Chrome command: {}", e)),
        }
    } else {
        std::fs::write(&output_pdf_path, CHROME_REQUIRED_PDF)
            .map_err(|e| format!("Failed to write fallback PDF: {}", e))?;
        crate::commands::files::add_trusted_scope(cache_dir);
        Ok(output_pdf_path.to_string_lossy().to_string())
    }
}

/// Whether the manuscript PDF can be made here: it is printed by Chrome. Without
/// it the preview says so, and "Esporta PDF" goes through the print dialog.
#[tauri::command]
pub async fn pdf_engine_available() -> bool {
    find_chrome_executable().is_some()
}

/// Compiles the manuscript to a PDF. `stylesheet` is added to the page as it
/// is: the look of the blocks, the same as when printing, and the formulas'
/// (KaTeX's stylesheet with its fonts). The app makes it.
#[tauri::command]
pub async fn compile_project_to_pdf(
    documents: Vec<CompileDocumentInput>,
    config: CompileConfigInput,
    stylesheet: String,
) -> Result<String, String> {
    compile_html_to_pdf(&manuscript_html(&documents, &config, &stylesheet))
}

/// The page Chrome prints the manuscript from.
fn manuscript_html(documents: &[CompileDocumentInput], config: &CompileConfigInput, stylesheet: &str) -> String {
    let empty_map = HashMap::new();
    let variables = config.variables.as_ref().unwrap_or(&empty_map);

    // Variable values are plain text supplied by the user; escape them so they
    // can never introduce markup when substituted into the document HTML.
    let escaped_variables: HashMap<String, String> = variables
        .iter()
        .map(|(k, v)| (k.clone(), escape_html(v)))
        .collect();

    let font_family = sanitize_font_family(&config.font_family);
    let heading_level = config.heading_level.clamp(1, 6);
    let font_size_pt = if config.font_size_pt.is_finite() {
        config.font_size_pt.clamp(6.0, 72.0)
    } else {
        11.0
    };

    let mut combined_html = String::new();
    for (i, doc) in documents.iter().enumerate() {
        if i > 0 {
            match config.separator.as_str() {
                "pageBreak" => {
                    combined_html.push_str("<div class=\"page-break\"></div>");
                }
                "horizontalRule" => {
                    combined_html.push_str("<hr style=\"border: none; border-top: 1px solid #ddd; margin: 2em 0;\" />");
                }
                "extraSpace" => {
                    combined_html.push_str("<div style=\"height: 3em;\"></div>");
                }
                _ => {}
            }
        }

        let substituted_title = substitute_variables(&doc.title, variables);
        let substituted_html = substitute_variables(&doc.html, &escaped_variables);

        if config.auto_heading {
            let _ = write!(
                combined_html,
                "<h{}>{}</h{}>",
                heading_level,
                escape_html(&substituted_title),
                heading_level
            );
        }

        combined_html.push_str(&substituted_html);
    }

    // The same margins as the printed manuscript (compilePrintLayout in
    // src/lib/compile.ts): this PDF is the one "Esporta PDF" saves.
    let margin_css = match config.margins.as_str() {
        "narrow" => "0.7in",
        "wide" => "1.3in",
        _ => "1in",
    };

    let line_height_css = match config.line_spacing.as_str() {
        "single" => "1.4",
        "double" => "2.0",
        _ => "1.6",
    };

    let page_numbers_css = if config.page_numbers {
        let align = match config.page_number_position.as_str() {
            "bottomRight" => "right",
            _ => "center",
        };
        format!(
            "@bottom-{} {{ content: counter(page); font-size: 9pt; color: #999; font-family: '{}', Georgia, serif; }}",
            align, font_family
        )
    } else {
        String::new()
    };

    format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="script-src 'none'; connect-src 'none'; object-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'">
<style>
  @page {{
    size: A4;
    margin: {};
    {}
  }}
  body {{
    font-family: '{}', Georgia, serif;
    font-size: {}pt;
    line-height: {};
    color: #1a1a1a;
  }}
  h1, h2, h3, h4, h5, h6 {{
    page-break-after: avoid;
  }}
  .page-break {{
    page-break-before: always;
  }}
</style>
<style>{}</style>
</head>
<body>
  {}
</body>
</html>"#,
        margin_css,
        page_numbers_css,
        font_family,
        font_size_pt,
        line_height_css,
        // "</" cannot close the element: CSS reads "<\/" the same way.
        stylesheet.replace("</", "<\\/"),
        combined_html
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_font_family_filters_unsafe_chars() {
        assert_eq!(sanitize_font_family("Literata"), "Literata");
        assert_eq!(sanitize_font_family("Times New Roman"), "Times New Roman");
        assert_eq!(
            sanitize_font_family("Georgia', serif; } </style><script>x</script>"),
            "Georgia, serif  stylescriptxscript"
        );
        assert_eq!(sanitize_font_family("'\";{}<>"), "Georgia");
        assert_eq!(sanitize_font_family("   "), "Georgia");
    }

    /// The Compile preview of the website's demo (src/demo/seed/compila.pdf), from the
    /// arguments the demo passes: `DEMO_COMPILE_ARGS=<args.json> DEMO_COMPILE_OUT=<file.pdf>
    /// cargo test --lib compile_for_demo -- --ignored` (see scripts/sito/compila-prova.mjs).
    #[test]
    #[ignore]
    fn compile_for_demo() {
        #[derive(serde::Deserialize)]
        struct Args {
            documents: Vec<CompileDocumentInput>,
            config: CompileConfigInput,
            #[serde(default)]
            stylesheet: String,
        }
        let args: Args = serde_json::from_str(&std::fs::read_to_string(std::env::var("DEMO_COMPILE_ARGS").unwrap()).unwrap()).unwrap();
        let pdf = tauri::async_runtime::block_on(compile_project_to_pdf(args.documents, args.config, args.stylesheet)).unwrap();
        std::fs::copy(pdf, std::env::var("DEMO_COMPILE_OUT").unwrap()).unwrap();
    }

    #[test]
    fn manuscript_html_adds_the_stylesheet_and_keeps_it_inside_its_element() {
        let config: CompileConfigInput = serde_json::from_value(serde_json::json!({
            "separator": "none", "autoHeading": false, "headingLevel": 1, "fontFamily": "Georgia",
            "fontSizePt": 12.0, "lineSpacing": "single", "margins": "normal", "pageNumbers": false,
            "pageNumberPosition": "bottomCenter", "variables": null
        }))
        .unwrap();
        let documents = [CompileDocumentInput {
            id: "1".into(),
            title: "Uno".into(),
            html: "<p>Testo</p>".into(),
            markdown: String::new(),
        }];

        let html = manuscript_html(&documents, &config, ".katex { font: 1.21em KaTeX_Main; }</style><script>x</script>");

        assert!(html.contains("<style>.katex { font: 1.21em KaTeX_Main; }<\\/style><script>x<\\/script></style>"));
        assert!(html.contains("<p>Testo</p>"));
    }

    #[test]
    fn test_pdf_compilation_creates_file() {
        let output_path = compile_html_to_pdf("<h1>Test</h1>").unwrap();
        assert!(Path::new(&output_path).exists());
        
        // Cleanup
        let _ = std::fs::remove_file(output_path);
    }
}
