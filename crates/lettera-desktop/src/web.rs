//! What the app takes from the web: the recordings of the sounds, and its updates.

use std::io::Read;
use std::time::Duration;

/// The cryptography of the network: the same as today's app.
#[allow(deprecated)] // Newer versions of rustls prefer another library, that needs CMake.
fn install_cryptography() {
    // An error is only that it is there already.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// What is at an address, never more than `most` bytes and one. `progress` hears how much there is, and how much there will be if the server says it.
pub fn get(url: &str, most: u64, progress: &dyn Fn(u64, Option<u64>)) -> Result<Vec<u8>, String> {
    install_cryptography();
    let client = reqwest::blocking::Client::builder()
        .user_agent("lettera")
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(15 * 60))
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
