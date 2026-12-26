use std::time::Duration;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Runtime, Webview};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

use super::{RELEASES_API_URL, RELEASES_DOWNLOAD_URL};

/// Progress of an in-app update, streamed to the webview so it can say what
/// is happening instead of sitting on a spinner.
#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UpdateEvent {
    Checking,
    #[serde(rename_all = "camelCase")]
    Downloading {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Installing { version: String },
}

/// Bytes between two progress events when the server sends no length.
const UNKNOWN_LENGTH_STEP: u64 = 256 * 1024;

// A plain function, not a command: it accepts any endpoint URL, so the
// webview only reaches it through `check_and_install_channel_update`, which
// constrains the destination to the release repo.
async fn install_update_from_endpoint<R: Runtime>(
    webview: Webview<R>,
    endpoint: String,
    on_event: Channel<UpdateEvent>,
) -> Result<Option<String>, String> {
    let endpoint = Url::parse(&endpoint).map_err(|e| format!("Invalid endpoint URL: {e}"))?;

    // The same timeout covers the bundle download, which takes minutes on a
    // slow connection: 30 s (enough for the check alone) would cut it off.
    let updater = webview
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|e| format!("Invalid updater endpoints: {e}"))?
        .timeout(Duration::from_secs(15 * 60))
        .build()
        .map_err(|e| format!("Failed to build updater: {e}"))?;

    let _ = on_event.send(UpdateEvent::Checking);

    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?
    else {
        return Ok(None);
    };

    let version = update.version.clone();

    let progress = on_event.clone();
    let progress_version = version.clone();
    let mut downloaded: u64 = 0;
    let mut last_sent: Option<u64> = None;
    let finished = on_event.clone();
    let finished_version = version.clone();

    let bytes = update
        .download(
            move |chunk_length, content_length| {
                downloaded += chunk_length as u64;
                // One event per whole percent (or per 256 KB without a
                // length) instead of one per network chunk.
                let mark = match content_length {
                    Some(total) if total > 0 => downloaded * 100 / total,
                    _ => downloaded / UNKNOWN_LENGTH_STEP,
                };
                if last_sent != Some(mark) {
                    last_sent = Some(mark);
                    let _ = progress.send(UpdateEvent::Downloading {
                        version: progress_version.clone(),
                        downloaded,
                        total: content_length,
                    });
                }
            },
            move || {
                let _ = finished.send(UpdateEvent::Installing {
                    version: finished_version,
                });
            },
        )
        .await
        .map_err(|e| format!("Update install failed: {e}"))?;
    install(&update, &bytes).map_err(|e| format!("Update install failed: {e}"))?;

    Ok(Some(version))
}

/// Installs an update whose signature `Update::download` has verified.
fn install(update: &Update, bytes: &[u8]) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if tauri::utils::platform::bundle_type() == Some(tauri::utils::config::BundleType::Rpm) {
        return install_rpm(bytes);
    }
    update.install(bytes).map_err(|e| e.to_string())
}

/// The updater runs a bare `rpm -U`, which since rpm 6 (Fedora 43) refuses a package without a signature of the
/// system's own kind. Ours is checked against the key of the app instead, before it gets here.
#[cfg(target_os = "linux")]
fn install_rpm(bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let folder = std::env::temp_dir().join(format!("lettera-update-{}-{started}", std::process::id()));
    // Only the user can write in it, and it fails if somebody made it already.
    std::fs::DirBuilder::new().mode(0o700).create(&folder).map_err(|e| e.to_string())?;
    let file = folder.join("lettera.rpm");
    let done = std::fs::write(&file, bytes).map_err(|e| e.to_string()).and_then(|()| {
        let run = |program: &str| std::process::Command::new(program).args(["rpm", "-U", "--nosignature"]).arg(&file).status();
        // Without a desktop there is nobody to ask for the password but the terminal.
        match run("pkexec").or_else(|_| run("sudo")) {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("rpm: {status}")),
            Err(e) => Err(e.to_string()),
        }
    });
    let _ = std::fs::remove_dir_all(&folder);
    done
}

fn is_tag_for_channel(tag: &str, channel: &str) -> bool {
    if channel == "dev" {
        tag.contains("-dev") || tag.contains("-test")
    } else if channel == "beta" {
        tag.contains("-beta")
    } else {
        let marker = format!("-{}", channel);
        tag.contains(&marker)
    }
}

/// The updater manifest of a GitHub release: its `.json` asset, or the
/// address the release workflow uploads it to.
fn manifest_url(release: &serde_json::Value) -> String {
    release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["name"].as_str().is_some_and(|n| n.ends_with(".json")))
        .find_map(|a| a["browser_download_url"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let tag = release["tag_name"].as_str().unwrap_or_default();
            format!("{RELEASES_DOWNLOAD_URL}/{tag}/latest.json")
        })
}

pub async fn resolve_channel_endpoint(channel: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("lettera-updater")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let url = format!("{RELEASES_API_URL}?per_page=50");
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("GitHub API request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("GitHub API returned error status: {}", response.status()));
    }

    let releases: Vec<serde_json::Value> = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub releases: {e}"))?;

    if channel == "stable" {
        // Find the latest stable release (prerelease: false, draft: false)
        let matched = releases
            .into_iter()
            .find(|r| {
                let draft = r["draft"].as_bool().unwrap_or(false);
                let prerelease = r["prerelease"].as_bool().unwrap_or(false);
                !draft && !prerelease
            });

        match matched {
            Some(r) => Ok(manifest_url(&r)),
            None => Err("No published stable release found".to_string()),
        }
    } else {
        // dev or beta
        let matched = releases
            .into_iter()
            .find(|r| {
                let draft = r["draft"].as_bool().unwrap_or(false);
                let prerelease = r["prerelease"].as_bool().unwrap_or(false);
                let tag = r["tag_name"].as_str().unwrap_or("");
                !draft && prerelease && is_tag_for_channel(tag, channel)
            });

        match matched {
            Some(r) => Ok(manifest_url(&r)),
            None => Err(format!("No published {channel} release found")),
        }
    }
}

#[tauri::command]
pub async fn check_and_install_channel_update<R: Runtime>(
    webview: Webview<R>,
    channel: String,
    on_event: Channel<UpdateEvent>,
) -> Result<Option<String>, String> {
    let endpoint = resolve_channel_endpoint(&channel).await?;
    install_update_from_endpoint(webview, endpoint, on_event).await
}

/// Only checks if an update is available; returns the version string if so, without installing.
#[tauri::command]
pub async fn check_channel_update_available<R: Runtime>(
    webview: Webview<R>,
    channel: String,
) -> Result<Option<String>, String> {
    let endpoint = resolve_channel_endpoint(&channel).await?;
    let parsed_url = Url::parse(&endpoint).map_err(|e| format!("Invalid endpoint URL: {e}"))?;

    let updater = webview
        .updater_builder()
        .endpoints(vec![parsed_url])
        .map_err(|e| format!("Invalid updater endpoints: {e}"))?
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to build updater: {e}"))?;

    let update = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;

    Ok(update.map(|u| u.version))
}

pub async fn run_cli_update(
    app_handle: &tauri::AppHandle,
    cli_channel: Option<String>,
) -> Result<(), String> {
    // 1. Determine channel
    let settings = super::settings::load_settings().unwrap_or_default();
    let channel = cli_channel.unwrap_or(settings.update_channel);
    println!("Checking for updates on channel: {}", channel);

    // 2. Resolve endpoint
    let endpoint = resolve_channel_endpoint(&channel).await?;

    println!("Resolved updater endpoint: {}", endpoint);
    let parsed_url = Url::parse(&endpoint).map_err(|e| format!("Invalid endpoint URL: {e}"))?;

    // 3. Build Tauri updater
    let mut builder = app_handle.updater_builder();
    builder = builder
        .endpoints(vec![parsed_url])
        .map_err(|e| format!("Invalid updater endpoints: {e}"))?;
    // It covers the download too.
    builder = builder.timeout(Duration::from_secs(15 * 60));

    let updater = builder
        .build()
        .map_err(|e| format!("Failed to build updater: {e}"))?;

    println!("Checking for updates...");
    let update = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;

    let Some(update) = update else {
        println!("You are on the latest version.");
        return Ok(());
    };

    println!("New version {} is available!", update.version);
    println!("Downloading update bundle...");

    let mut downloaded = 0;
    let bytes = update
        .download(
            move |chunk_length, content_length| {
                downloaded += chunk_length;
                if let Some(total) = content_length {
                    let percent = (downloaded as f64 / total as f64 * 100.0) as u32;
                    print!(
                        "\rDownloading: {}% ({:.2} MB / {:.2} MB)",
                        percent,
                        downloaded as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0
                    );
                } else {
                    print!("\rDownloading: {:.2} MB", downloaded as f64 / 1_048_576.0);
                }
                use std::io::Write;
                let _ = std::io::stdout().flush();
            },
            || {
                println!("\nDownload finished. Installing update...");
            },
        )
        .await
        .map_err(|e| format!("Failed to install update: {e}"))?;
    install(&update, &bytes).map_err(|e| format!("Failed to install update: {e}"))?;

    println!("Update installed successfully. Please restart Lettera.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_tag_for_channel() {
        assert!(is_tag_for_channel("v0.1.1-dev.1", "dev"));
        assert!(is_tag_for_channel("v0.1.1-test12", "dev"));
        assert!(is_tag_for_channel("v0.1.1-beta.1", "beta"));
        assert!(!is_tag_for_channel("v0.1.1-beta.1", "dev"));
        assert!(!is_tag_for_channel("v0.1.1", "dev"));
    }
}

