use std::path::Path;
use std::time::Duration;

use super::files::validate_write_path;

const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024; // 25 MB

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedImage {
    pub file_name: String,
    pub mime: String,
}

fn extension_for_mime(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/svg+xml" => Some("svg"),
        "image/bmp" => Some("bmp"),
        "image/avif" => Some("avif"),
        "image/x-icon" | "image/vnd.microsoft.icon" => Some("ico"),
        _ => None,
    }
}

/// Only characters that the address of a Markdown image holds as they are: with a space the image would be read
/// back as text, and an accent would not find its file.
pub(super) fn address_safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Derives a filesystem-safe basename from a URL's last path segment,
/// stripping any query string/fragment and existing extension (the
/// content-type response header decides the real extension).
fn sanitize_basename(url: &str) -> String {
    // Take the last path segment only. Splitting the raw string would happily
    // fall back to the host for URLs with an empty path ("https://example.com/"
    // would yield "example"), so parse the URL when we can.
    // A parsed URL with no usable path segment yields "image" — it must not
    // fall through to the raw-string handling, which would find the host.
    let from_path = url::Url::parse(url).ok().map(|parsed| {
        let segment = parsed
            .path_segments()
            .and_then(|mut segments| segments.rfind(|s| !s.is_empty()))
            .unwrap_or("");

        percent_encoding::percent_decode_str(segment)
            .decode_utf8_lossy()
            .into_owned()
    });

    let fallback;
    let last_segment = match from_path.as_deref() {
        Some(segment) => segment,
        // Not a URL (e.g. a bare file name): strip query/fragment by hand.
        None => {
            let without_fragment = url.split('#').next().unwrap_or(url);
            let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
            fallback = without_query
                .rsplit('/')
                .find(|s| !s.is_empty())
                .unwrap_or("image")
                .to_string();
            &fallback
        }
    };

    let without_ext = match last_segment.rfind('.') {
        Some(idx) if idx > 0 => &last_segment[..idx],
        _ => last_segment,
    };

    let sanitized = address_safe(without_ext);

    if sanitized.is_empty() {
        "image".to_string()
    } else {
        sanitized
    }
}

/// Downloads a remote image and writes it into `dest_dir` (must already be,
/// or be creatable within, a trusted scope). Returns the generated file name
/// so the caller can build the `assets/<file_name>` relative path.
#[tauri::command]
pub async fn download_image(url: String, dest_dir: String) -> Result<DownloadedImage, String> {
    let lower_url = url.to_ascii_lowercase();
    if !lower_url.starts_with("http://") && !lower_url.starts_with("https://") {
        return Err("Only http and https URLs are allowed".to_string());
    }

    let validated_dest = validate_write_path(&dest_dir)?;

    let client = reqwest::Client::builder()
        .user_agent("lettera")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("Server returned {}", response.status()));
    }

    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default();

    let ext = extension_for_mime(&mime)
        .ok_or_else(|| format!("URL did not return an image (content-type: {mime})"))?;

    if let Some(len) = response.content_length() {
        if len > MAX_IMAGE_BYTES {
            return Err("Image is too large (max 25 MB)".to_string());
        }
    }

    let bytes = response.bytes().await.map_err(|e| format!("Download failed: {e}"))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("Image is too large (max 25 MB)".to_string());
    }

    std::fs::create_dir_all(&validated_dest)
        .map_err(|e| format!("Failed to create assets dir: {e}"))?;

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let file_name = format!("{timestamp}-{}.{ext}", sanitize_basename(&url));
    let dest_path = validated_dest.join(&file_name);

    std::fs::write(&dest_path, &bytes).map_err(|e| format!("Failed to write image: {e}"))?;

    Ok(DownloadedImage { file_name, mime })
}

/// Copies a local image file (chosen by the user via a native file picker)
/// into `dest_dir` under `file_name`. `dest_dir` must be within a trusted
/// scope; `file_name` is caller-generated and must not contain path
/// separators or traversal sequences.
#[tauri::command]
pub fn copy_image_file(src_path: String, dest_dir: String, file_name: String) -> Result<(), String> {
    if file_name.contains('/') || file_name.contains('\\') || file_name.contains("..") || file_name.is_empty() {
        return Err("Invalid file name".to_string());
    }

    let validated_dest = validate_write_path(&dest_dir)?;
    std::fs::create_dir_all(&validated_dest)
        .map_err(|e| format!("Failed to create assets dir: {e}"))?;

    let src = Path::new(&src_path);
    if !src.is_file() {
        return Err(format!("Source file not found: {src_path}"));
    }

    let dest_path = validated_dest.join(&file_name);
    std::fs::copy(src, &dest_path).map_err(|e| format!("Failed to copy image: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extension_for_mime() {
        assert_eq!(extension_for_mime("image/png"), Some("png"));
        assert_eq!(extension_for_mime("image/jpeg"), Some("jpg"));
        assert_eq!(extension_for_mime("image/svg+xml"), Some("svg"));
        assert_eq!(extension_for_mime("text/html"), None);
        assert_eq!(extension_for_mime(""), None);
    }

    #[test]
    fn test_sanitize_basename() {
        assert_eq!(sanitize_basename("https://example.com/path/photo.png"), "photo");
        assert_eq!(sanitize_basename("https://example.com/path/photo.png?w=200&h=100"), "photo");
        assert_eq!(sanitize_basename("https://example.com/path/photo.png#frag"), "photo");
        assert_eq!(sanitize_basename("https://example.com/"), "image");
        assert_eq!(sanitize_basename("https://example.com"), "image");
        assert_eq!(sanitize_basename("https://example.com/weird name!!.jpg"), "weird_name__");
    }

    #[test]
    fn test_copy_image_file_rejects_unsafe_file_names() {
        assert!(copy_image_file("/tmp/a.png".to_string(), "/tmp".to_string(), "../evil.png".to_string()).is_err());
        assert!(copy_image_file("/tmp/a.png".to_string(), "/tmp".to_string(), "sub/evil.png".to_string()).is_err());
        assert!(copy_image_file("/tmp/a.png".to_string(), "/tmp".to_string(), "sub\\evil.png".to_string()).is_err());
        assert!(copy_image_file("/tmp/a.png".to_string(), "/tmp".to_string(), String::new()).is_err());
    }
}
