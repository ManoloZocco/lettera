// Nei test unwrap() è il modo normale di far fallire il test.
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod commands;
mod document_formats;
mod menu;
mod sync;

use commands::ambient;
use commands::clipboard;
use commands::compile;
use commands::diagnostics;
use commands::export;
use commands::files;
use commands::import;
use commands::fonts;
use commands::images;
use commands::markdown;
use commands::menu as menu_commands;
use commands::search;
use commands::settings;
use commands::thesaurus;
use commands::updates;
use sync as sync_commands;

use tauri::Manager;
use tauri::http::Response;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use tauri::Emitter;
use std::sync::Mutex;
use once_cell::sync::Lazy;

static PENDING_OPEN_FILES: Lazy<Mutex<Vec<String>>> = Lazy::new(|| Mutex::new(Vec::new()));

pub fn get_pending_open_files_internal() -> Vec<String> {
    if let Ok(mut pending) = PENDING_OPEN_FILES.lock() {
        std::mem::take(&mut *pending)
    } else {
        Vec::new()
    }
}

// Response::builder con stato e intestazioni letterali non può fallire.
#[allow(clippy::unwrap_used)]
pub fn handle_localfile_request(request: &tauri::http::Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = request.uri().to_string();

    // Strip platform-specific prefix:
    // macOS/Linux: "localfile://localhost/..."
    // Windows:     "http://localfile.localhost/..."
    let encoded_path = if let Some(p) = uri.strip_prefix("localfile://localhost/") {
        p
    } else if let Some(p) = uri.strip_prefix("http://localfile.localhost/") {
        p
    } else {
        return Response::builder()
            .status(400)
            .body(b"Invalid URL format".to_vec())
            .unwrap();
    };

    // Decode percent-encoded path (e.g. %20 → space)
    let decoded = percent_encoding::percent_decode_str(encoded_path)
        .decode_utf8_lossy()
        .to_string();

    // Ensure path is absolute (starts with / on Unix or drive letter on Windows)
    let file_path = if decoded.starts_with('/') || decoded.chars().nth(1) == Some(':') {
        decoded
    } else {
        format!("/{decoded}")
    };

    // Block path traversal before anything else looks at the path: the trust
    // check canonicalizes, and a `..` that resolves inside a trusted folder
    // would pass it while still naming a file the user never opened.
    if file_path.contains("..") {
        return Response::builder()
            .status(403)
            .body(b"Path traversal not allowed".to_vec())
            .unwrap();
    }

    // Security Hardening: Ensure path is within a trusted scope
    let path_buf = std::path::PathBuf::from(&file_path);
    if !files::is_path_trusted(&path_buf) {
        return Response::builder()
            .status(403)
            .body(b"Security Error: Image path is not in a trusted scope".to_vec())
            .unwrap();
    }

    // Restrict localfile:// to image MIME types and PDF files
    let allowed_extensions = ["png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "ico", "avif", "pdf"];
    let ext = std::path::Path::new(&file_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !allowed_extensions.contains(&ext.as_str()) {
        return Response::builder()
            .status(403)
            .body(b"Only image and PDF files are allowed via localfile://".to_vec())
            .unwrap();
    }

    match std::fs::read(&file_path) {
        Ok(data) => {
            // Guess MIME type from extension
            let mime = match std::path::Path::new(&file_path).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "svg" => "image/svg+xml",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                "ico" => "image/x-icon",
                "avif" => "image/avif",
                "pdf" => "application/pdf",
                _ => "application/octet-stream",
            };

            Response::builder()
                .status(200)
                .header("Content-Type", mime)
                .header("Access-Control-Allow-Origin", "tauri://localhost")
                // Defense in depth: these files are meant to be rendered as
                // static resources (<img>, PDF viewer). If one is ever loaded
                // as a top-level/framed document (e.g. an SVG, which may embed
                // scripts), this policy prevents any active content or network
                // access from running in the localfile origin.
                .header(
                    "Content-Security-Policy",
                    "default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'",
                )
                .header("X-Content-Type-Options", "nosniff")
                .body(data)
                .unwrap()
        }
        Err(_) => {
            Response::builder()
                .status(404)
                .body(b"File not found".to_vec())
                .unwrap()
        }
    }
}

/// Shows the main window if it is hidden, and brings it to the front.
#[cfg(target_os = "macos")]
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if !window.is_visible().unwrap_or(true) {
            let _ = window.show();
        }
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Panic hook: log panic info before crashing
    std::panic::set_hook(Box::new(|info| {
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());

        log::error!("[PANIC] {} at {}", payload, location);
        eprintln!("[PANIC] {} at {}", payload, location);
    }));

    // reqwest uses rustls without a built-in crypto provider (see Cargo.toml):
    // install ring, the one the updater and iroh already bring.
    let _ = rustls::crypto::ring::default_provider().install_default();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_notification::init());

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    let builder = builder
        .register_uri_scheme_protocol("localfile", |_app, request| {
            handle_localfile_request(&request)
        })
        .menu(menu::build_menu)
        .on_menu_event(menu::on_menu_event)
        .on_page_load(|webview, payload| {
            // The page that asked before quitting is gone: the new one says when it does.
            if webview.label() == "main" && payload.event() == tauri::webview::PageLoadEvent::Started {
                menu::set_quit_guarded(false);
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    window.app_handle().exit(0);
                }
            }
        })
        .setup(|app| {
            // Logging always enabled — Warn in production, Debug in dev
            let log_level = if cfg!(debug_assertions) {
                log::LevelFilter::Debug
            } else {
                log::LevelFilter::Warn
            };

            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(log_level)
                    .max_file_size(2_000_000) // 2 MB per file
                    .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepAll)
                    .build(),
            )?;

            // Apply native window effects
            let window = app
                .handle()
                .get_webview_window("main")
                .expect("Failed to get main window");

            #[cfg(target_os = "windows")]
            {
                use window_vibrancy::apply_mica;
                let _ = apply_mica(&window, None);
            }

            // No vibrancy on macOS: the page covers the whole window with opaque
            // backgrounds, so it never showed, and a transparent window (see
            // tauri.macos.conf.json) made WebKit redraw far more at every blink of
            // the caret: about 4% of CPU at rest against 1%, on a MacBook Air M1.

            let args: Vec<String> = std::env::args().collect();
            let is_update = args.iter().any(|arg| arg == "update");

            let mut cli_channel = None;
            for (i, arg) in args.iter().enumerate() {
                if arg == "--channel" && i + 1 < args.len() {
                    cli_channel = Some(args[i + 1].clone());
                }
            }

            // Double-clicking a .md file gives macOS a RunEvent::Opened, but
            // gives Windows and Linux a plain argument. Without this, the file
            // associations declared in tauri.conf.json open an empty editor
            // on those two platforms.
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                let mut cli_paths: Vec<String> = Vec::new();
                let mut skip_next = false;
                for arg in args.iter().skip(1) {
                    if skip_next {
                        skip_next = false;
                        continue;
                    }
                    if arg.as_str() == "--channel" {
                        skip_next = true;
                        continue;
                    }
                    if arg.as_str() == "update" || arg.starts_with('-') {
                        continue;
                    }
                    if std::path::Path::new(arg).is_file() {
                        cli_paths.push(arg.clone());
                    }
                }
                if !cli_paths.is_empty() {
                    if let Ok(mut pending) = PENDING_OPEN_FILES.lock() {
                        pending.extend(cli_paths);
                    }
                }
            }

            if !is_update {
                let _ = window.show();
            } else {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    match commands::updates::run_cli_update(&app_handle, cli_channel).await {
                        Ok(_) => std::process::exit(0),
                        Err(e) => {
                            eprintln!("Update error: {e}");
                            std::process::exit(1);
                        }
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::print::print_page,
            files::read_directory,
            files::read_file,
            files::write_file,
            files::read_text_file,
            files::write_text_file,
            files::create_file,
            files::read_image_base64,
            files::write_binary_file,
            files::create_directory,
            files::rename_path,
            files::delete_path,
            files::atomic_write_file,
            files::file_exists,
            files::get_file_size,
            files::get_file_mtime,
            files::reveal_path,
            files::get_file_previews,
            files::register_trusted_scope,
            files::list_vault_files,
            import::import_document,
            export::export_document,
            markdown::document_to_markdown,
            markdown::markdown_to_document,
            files::copy_file,
            files::restore_file,
            files::hard_link_file,
            settings::load_settings,
            settings::save_settings,
            settings::get_config_dir,
            settings::leave_for_next_app,
            clipboard::read_clipboard_text,
            clipboard::write_clipboard_text,
            menu_commands::update_menu_enabled,
            menu_commands::guard_quit,
            diagnostics::read_crash_logs,
            diagnostics::get_system_info,
            fonts::list_system_font_families,
            search::workspace_search,
            // `install_update_from_endpoint` is intentionally NOT exposed to the
            // webview: it accepts an arbitrary endpoint URL. The channel-based
            // commands below reach the same code path but constrain the
            // destination to the trusted release repo, so the frontend never
            // needs the unconstrained variant.
            updates::check_and_install_channel_update,
            updates::check_channel_update_available,
            compile::compile_project_to_pdf,
            compile::pdf_engine_available,
            files::get_pending_open_files,
            files::open_external_url,
            images::download_image,
            images::copy_image_file,
            ambient::ambient_downloaded,
            ambient::ambient_download,
            ambient::ambient_load,
            thesaurus::thesaurus_lookup,
            // CRDT Sync commands
            sync_commands::sync_create_document,
            sync_commands::sync_get_document,
            sync_commands::sync_update_content,
            sync_commands::sync_update_title,
            sync_commands::sync_list_documents,
            sync_commands::sync_delete_document,
            sync_commands::sync_get_data_dir,
            // Vault files as CRDT documents
            sync_commands::sync_upsert_file,
            sync_commands::sync_mirror_file,
            sync_commands::sync_file_written,
            sync_commands::sync_pending_moves,
            sync_commands::sync_file_moved,
            sync_commands::sync_use_vault,
            sync_commands::sync_vault_is_there,
            sync_commands::sync_has_another_vault,
            sync_commands::sync_forget_vault,
            sync_commands::sync_rename_file,
            sync_commands::sync_delete_file,
            sync_commands::sync_rename_folder,
            sync_commands::sync_delete_folder,
            sync_commands::sync_get_file,
            sync_commands::sync_list_files,
            // P2P Network commands
            sync_commands::sync_start,
            sync_commands::sync_join,
            sync_commands::sync_stop,
            sync_commands::sync_rotate_key,
            sync_commands::sync_peers,
            sync_commands::sync_status,
        ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        // Only the macOS arm below reads it.
        let _ = app_handle;
        match event {
            // Cocoa's "open with" event. Windows and Linux hand the paths over
            // as process arguments instead, handled during setup.
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            tauri::RunEvent::Opened { urls } => {
                let mut paths = Vec::new();
                for url in urls {
                    if url.scheme() == "file" {
                        if let Ok(path) = url.to_file_path() {
                            if let Some(path_str) = path.to_str() {
                                paths.push(path_str.to_string());
                            }
                        }
                    }
                }

                for path in &paths {
                    let _ = app_handle.emit("open-file", path);
                }

                if let Ok(mut pending) = PENDING_OPEN_FILES.lock() {
                    pending.extend(paths);
                }

                // A file opened while the window is closed (hidden, see below).
                #[cfg(target_os = "macos")]
                show_main_window(app_handle);
            }
            // On a Mac closing the window only hides it (useCloseGuard): a
            // click on the Dock icon shows it again, ready.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => show_main_window(app_handle),
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::Request;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_handle_localfile_request_security() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.png");
        fs::write(&file_path, "fake png data").unwrap();

        let uri = if cfg!(windows) {
            format!("http://localfile.localhost/{}", file_path.to_str().unwrap().replace('\\', "/"))
        } else {
            format!("localfile://localhost{}", file_path.to_str().unwrap())
        };

        let request = Request::builder()
            .uri(&uri)
            .body(Vec::new())
            .unwrap();

        // Initially it should fail (403) because it's not in a trusted scope
        let response = handle_localfile_request(&request);
        assert_eq!(response.status(), 403);
        assert_eq!(String::from_utf8_lossy(response.body()), "Security Error: Image path is not in a trusted scope");

        // Add to trusted scope
        commands::files::add_trusted_scope(dir.path().to_path_buf());

        // Now it should succeed (200)
        let response = handle_localfile_request(&request);
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers().get("Content-Type").unwrap(), "image/png");
        assert_eq!(String::from_utf8_lossy(response.body()), "fake png data");
    }

    #[test]
    fn test_handle_localfile_request_invalid_extension() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        fs::write(&file_path, "some text").unwrap();
        commands::files::add_trusted_scope(dir.path().to_path_buf());

        let uri = if cfg!(windows) {
            format!("http://localfile.localhost/{}", file_path.to_str().unwrap().replace('\\', "/"))
        } else {
            format!("localfile://localhost{}", file_path.to_str().unwrap())
        };

        let request = Request::builder()
            .uri(&uri)
            .body(Vec::new())
            .unwrap();

        let response = handle_localfile_request(&request);
        assert_eq!(response.status(), 403);
        assert_eq!(String::from_utf8_lossy(response.body()), "Only image and PDF files are allowed via localfile://");
    }

    #[test]
    fn test_handle_localfile_request_pdf_allowed() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.pdf");
        fs::write(&file_path, "%PDF-1.4...").unwrap();
        commands::files::add_trusted_scope(dir.path().to_path_buf());

        let uri = if cfg!(windows) {
            format!("http://localfile.localhost/{}", file_path.to_str().unwrap().replace('\\', "/"))
        } else {
            format!("localfile://localhost{}", file_path.to_str().unwrap())
        };

        let request = Request::builder().uri(&uri).body(Vec::new()).unwrap();
        let response = handle_localfile_request(&request);
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers().get("Content-Type").unwrap(), "application/pdf");
    }

    /// A `..` is refused even when it resolves back inside a trusted folder,
    /// so the rule holds whatever the canonicalized path turns out to be.
    #[test]
    fn test_handle_localfile_request_rejects_traversal_within_a_trusted_scope() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("nested");
        fs::create_dir_all(&nested).unwrap();
        let file_path = dir.path().join("test.png");
        fs::write(&file_path, "fake png data").unwrap();
        commands::files::add_trusted_scope(dir.path().to_path_buf());

        let traversing = nested.join("..").join("test.png");
        let uri = if cfg!(windows) {
            format!(
                "http://localfile.localhost/{}",
                traversing.to_str().unwrap().replace('\\', "/")
            )
        } else {
            format!("localfile://localhost{}", traversing.to_str().unwrap())
        };

        let request = Request::builder().uri(&uri).body(Vec::new()).unwrap();
        let response = handle_localfile_request(&request);

        assert_eq!(response.status(), 403);
        assert_eq!(
            String::from_utf8_lossy(response.body()),
            "Path traversal not allowed"
        );
    }
}
