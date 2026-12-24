#![allow(clippy::unwrap_used)]

use lettera_update::{find, fraction, manifest_of, Error};

const APP: &[u8] = include_bytes!("data/app.tar.gz");
const SIGNATURE: &str = include_str!("data/app.tar.gz.sig");
const KEY: &str = include_str!("data/test.pub");
const FILES: &str = "https://github.com/ManoloZocco/lettera/releases/download/v1.2.0/";

fn manifest(version: &str, url: &str) -> String {
    let file = serde_json::json!({ "url": url, "signature": SIGNATURE });
    serde_json::json!({ "version": version, "platforms": { "darwin-aarch64": file } }).to_string()
}

fn targets() -> [String; 2] {
    ["darwin-aarch64-app".into(), "darwin-aarch64".into()]
}

#[test]
fn only_a_newer_version_is_an_update() {
    let url = format!("{FILES}Lettera_aarch64.app.tar.gz");
    let found = |version: &str, current: &str| find(&manifest(version, &url), current, &targets()).unwrap().map(|update| update.version);
    assert_eq!(found("v1.2.0", "1.1.9").as_deref(), Some("1.2.0"));
    assert_eq!(found("1.10.0", "1.9.0").as_deref(), Some("1.10.0"));
    assert_eq!((found("1.2.0", "1.2.0"), found("1.2.0", "1.3.0")), (None, None));
    // A trial version comes before the one that it is a trial of.
    assert_eq!(found("1.2.0-beta.1", "1.2.0"), None);
    assert_eq!(find("{}", "1.0.0", &targets()), Err(Error::Unreadable));
    assert_eq!(find(&manifest("1.2.0", &url), "1.0.0", &["linux-x86_64".into()]), Err(Error::NotForThisSystem));
}

#[test]
fn a_file_that_is_not_among_the_releases_is_refused() {
    for url in [
        "https://example.com/Lettera.app.tar.gz",
        "http://github.com/ManoloZocco/lettera/releases/download/v1.2.0/a",
        "https://github.com/ManoloZocco/lettera/releases/download/../../../../altri/a",
        "https://github.com/è",
    ] {
        assert_eq!(find(&manifest("1.2.0", url), "1.0.0", &targets()), Err(Error::Elsewhere), "{url}");
    }
}

#[test]
fn only_what_was_signed_for_that_version_is_installed() {
    let update = |version: &str| find(&manifest(version, &format!("{FILES}a")), "1.0.0", &targets()).unwrap().unwrap();
    assert_eq!(update("1.2.0").verify(APP, KEY), Ok(()));
    let mut broken = APP.to_vec();
    broken[20] ^= 1;
    assert_eq!(update("1.2.0").verify(&broken, KEY), Err(Error::NotSigned));
    // An old version, that somebody gives as a new one.
    assert_eq!(update("1.3.0").verify(APP, KEY), Err(Error::OtherVersion));
    // The key of the app is another one.
    let real = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFDNzc0NDM3MTJDNEUwREUKUldUZTRNUVNOMFIzckxLRk9VUzdFRUNHWSs5dVEybkEzYUh3eGhLUEw0eW5xazRXTHpNbTNDYWgK";
    assert_eq!(update("1.2.0").verify(APP, real), Err(Error::NotSigned));
}

#[test]
fn a_channel_has_its_last_release() {
    let release = |tag: &str, draft: bool, prerelease: bool, files: serde_json::Value| serde_json::json!({ "tag_name": tag, "draft": draft, "prerelease": prerelease, "assets": files });
    let file = |tag: &str| serde_json::json!([{ "name": "a.deb" }, { "name": "latest.json", "browser_download_url": format!("https://github.com/ManoloZocco/Lettera/releases/download/{tag}/latest.json") }]);
    let releases = serde_json::json!([
        release("v3.0.0-beta.1", true, true, file("v3.0.0-beta.1")),
        release("v2.0.0", false, false, file("v2.0.0")),
        release("v2.0.0-beta.2", false, true, file("v2.0.0-beta.2")),
        release("v1.9.0-test1", false, true, serde_json::json!([])),
    ])
    .to_string();
    assert!(manifest_of(&releases, "beta").unwrap().ends_with("/v2.0.0-beta.2/latest.json"));
    assert!(manifest_of(&releases, "dev").unwrap().ends_with("/v1.9.0-test1/latest.json"));
    assert_eq!(manifest_of("[]", "beta"), Err(Error::NoRelease));
}

#[test]
fn a_download_is_measured_only_if_its_length_is_known() {
    assert_eq!((fraction(50, Some(200)), fraction(300, Some(200))), (Some(0.25), Some(1.)));
    assert_eq!((fraction(50, None), fraction(50, Some(0))), (None, None));
}
