//! What the app takes from the web: the recordings of the sounds, and its updates.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use gpui::Global;

/// The cryptography of the network: the same as today's app.
#[allow(deprecated)] // Newer versions of rustls prefer another library, that needs CMake.
fn install_cryptography() {
    // An error is only that it is there already.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// What is at an address, never more than `most` bytes and one. `progress` hears how much there is, and how much there will be if the server says it.
pub fn get(url: &str, most: u64, progress: &dyn Fn(u64, Option<u64>)) -> Result<Vec<u8>, String> {
    get_within(Duration::from_secs(15 * 60), url, most, progress)
}

/// The same, for who does not wait long.
pub fn get_within(time: Duration, url: &str, most: u64, progress: &dyn Fn(u64, Option<u64>)) -> Result<Vec<u8>, String> {
    install_cryptography();
    let client = reqwest::blocking::Client::builder()
        .user_agent("lettera")
        .connect_timeout(Duration::from_secs(20))
        .timeout(time)
        .build()
        .map_err(|error| error.to_string())?;
    let answer = client.get(url).send().and_then(|answer| answer.error_for_status());
    let answer = answer.map_err(|error| error.to_string())?;
    let total = answer.content_length();
    let mut answer = answer.take(most + 1);
    let (mut bytes, mut piece) = (Vec::new(), vec![0; 64 * 1024]);
    loop {
        match answer.read(&mut piece).map_err(|error| error.to_string())? {
            0 => return Ok(bytes),
            count => bytes.extend_from_slice(&piece[..count]),
        }
        progress(bytes.len() as u64, total);
    }
}

/// More than this is not a picture for a document.
const LARGEST: u64 = 25 * 1024 * 1024;

pub type Get = dyn Fn(&str, u64, &dyn Fn(u64, Option<u64>)) -> Result<Vec<u8>, String> + Send + Sync;

/// The web, as the pictures see it: the tests have another one.
#[derive(Clone)]
pub struct Web(pub Arc<Get>);

impl Global for Web {}

impl Web {
    pub fn picture(&self, address: &str) -> Result<Vec<u8>, String> {
        let bytes = (self.0)(address, LARGEST, &|_, _| {})?;
        if bytes.len() as u64 > LARGEST { Err("the picture is larger than 25 MB".into()) } else { Ok(bytes) }
    }
}

/// If something is the address of a page or of a file of the web.
pub fn is_address(text: &str) -> bool {
    let starts = |start: &str| text.get(..start.len()).is_some_and(|text| text.eq_ignore_ascii_case(start)) && text.len() > start.len();
    starts("https://") || starts("http://")
}

/// The name for the file that is at an address, without its extension.
pub fn name_of(address: &str) -> String {
    let path = address.split(['?', '#']).next().unwrap_or_default();
    let path = path.split_once("://").map_or(path, |(_, path)| path);
    // What comes first is the computer, not a name.
    let last = path.split('/').skip(1).filter(|part| !part.is_empty()).last().unwrap_or("image");
    let last = String::from_utf8_lossy(&crate::export::decoded(last)).into_owned();
    let stem = last.rsplit_once('.').map_or(last.as_str(), |(stem, _)| stem);
    // Some addresses have more in them than a name of a file can.
    let stem: String = stem.chars().take(80).collect();
    let name = lettera_disk::pictures::address_safe(&stem);
    if name.is_empty() { "image".into() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_the_web_has_a_name() {
        for (address, name) in [
            ("https://example.com/path/photo.png?w=200&h=100", "photo"),
            ("https://example.com/path/photo.png#frag", "photo"),
            ("https://example.com/", "image"),
            ("https://example.com", "image"),
            ("https://example.com/weird%20name!!.jpg", "weird_name__"),
            (&format!("https://example.com/{}", "a".repeat(400)), &"a".repeat(80)),
            ("https://example.com/..%2F..%2Fetc", "image"),
        ] {
            let found = name_of(address);
            assert!(!found.contains(['/', '.']), "{found}");
            if !address.contains("%2F") {
                assert_eq!(found, name, "{address}");
            }
        }
        assert!(is_address("HTTPS://a.it/b") && !is_address("https://") && !is_address("file:///a") && !is_address("è"));
    }
}
