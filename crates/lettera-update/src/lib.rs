//! The updates, as the releases of today's app publish them: `latest.json`, with a signed file for each
//! system. Nothing here goes on the network or touches the disk.

use std::fmt;

use base64::{prelude::BASE64_STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde_json::Value;

/// Where the releases are. An update that is elsewhere is not ours, whatever a manifest says.
const HOME: &str = "https://github.com/manolozocco/lettera/releases/download/";

/// A list of the last releases, for the channels that have no address of their own.
pub const RELEASES: &str = "https://api.github.com/repos/ManoloZocco/Lettera/releases?per_page=50";

/// The manifest of the last release that is for everybody.
pub const STABLE: &str = "https://github.com/ManoloZocco/Lettera/releases/latest/download/latest.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The answer is not what it should be.
    Unreadable,
    /// There is no release in this channel.
    NoRelease,
    /// There is a new version, but not for this system.
    NotForThisSystem,
    /// It comes from another place.
    Elsewhere,
    /// It is not what we signed: the download is broken, or somebody changed it.
    NotSigned,
    /// It is a version of ours, but not the one that it should be.
    OtherVersion,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "the answer of the server cannot be read",
            Self::NoRelease => "there is no release in this channel",
            Self::NotForThisSystem => "the new version is not there for this system",
            Self::Elsewhere => "the file is not among our releases",
            Self::NotSigned => "the signature is not ours",
            Self::OtherVersion => "the file is of another version",
        })
    }
}

impl std::error::Error for Error {}

/// A version that is newer than this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub url: String,
    signature: String,
}

fn version(text: &str) -> Option<Version> {
    Version::parse(text.trim().trim_start_matches('v')).ok()
}

fn is_ours(url: &str) -> bool {
    url.get(..HOME.len()).is_some_and(|start| start.eq_ignore_ascii_case(HOME)) && !url.contains("..")
}

/// The update of a manifest, if it is newer than `current`. `targets` are the names of this system there, the best one first.
pub fn find(manifest: &str, current: &str, targets: &[String]) -> Result<Option<Update>, Error> {
    let manifest: Value = serde_json::from_str(manifest).map_err(|_| Error::Unreadable)?;
    let name = manifest["version"].as_str().ok_or(Error::Unreadable)?;
    let (new, current) = (version(name).ok_or(Error::Unreadable)?, version(current).ok_or(Error::Unreadable)?);
    if new <= current {
        return Ok(None);
    }
    let file = targets.iter().find_map(|target| {
        let file = &manifest["platforms"][target.as_str()];
        Some((file["url"].as_str()?, file["signature"].as_str()?))
    });
    let (url, signature) = file.ok_or(Error::NotForThisSystem)?;
    if !is_ours(url) {
        return Err(Error::Elsewhere);
    }
    Ok(Some(Update { version: new.to_string(), url: url.to_owned(), signature: signature.to_owned() }))
}

/// The address of the manifest of a channel, `beta` or `dev`, in the answer of [`RELEASES`].
pub fn manifest_of(releases: &str, channel: &str) -> Result<String, Error> {
    let releases: Value = serde_json::from_str(releases).map_err(|_| Error::Unreadable)?;
    let marks: &[&str] = if channel == "dev" { &["-dev", "-test"] } else { &["-beta"] };
    let release = releases.as_array().ok_or(Error::Unreadable)?.iter().find(|release| {
        let tag = release["tag_name"].as_str().unwrap_or_default();
        release["draft"] != true && release["prerelease"] == true && marks.iter().any(|mark| tag.contains(mark))
    });
    let release = release.ok_or(Error::NoRelease)?;
    let files = release["assets"].as_array().map_or(&[][..], Vec::as_slice);
    let manifest = files.iter().filter(|file| file["name"].as_str().is_some_and(|name| name.ends_with(".json")));
    let url = manifest.filter_map(|file| file["browser_download_url"].as_str()).next().map(str::to_owned);
    let url = url.unwrap_or_else(|| {
        let tag = release["tag_name"].as_str().unwrap_or_default();
        format!("https://github.com/ManoloZocco/Lettera/releases/download/{tag}/latest.json")
    });
    if is_ours(&url) { Ok(url) } else { Err(Error::Elsewhere) }
}

impl Update {
    /// If these are the bytes that we signed for this version. `key` is the public one, as the settings of today's app have it.
    pub fn verify(&self, bytes: &[u8], key: &str) -> Result<(), Error> {
        let text = |coded: &str| String::from_utf8(BASE64_STANDARD.decode(coded.trim()).ok()?).ok();
        let key = text(key).and_then(|key| PublicKey::decode(&key).ok()).ok_or(Error::NotSigned)?;
        let signature = text(&self.signature).and_then(|text| Signature::decode(&text).ok()).ok_or(Error::NotSigned)?;
        key.verify(bytes, &signature, false).map_err(|_| Error::NotSigned)?;
        // The manifest is not signed: without this, it could give an old version the number of a new one.
        let signed = signature.trusted_comment().split('\t').find_map(|part| version(part.strip_prefix("version:")?));
        if signed.is_some() && signed == version(&self.version) { Ok(()) } else { Err(Error::OtherVersion) }
    }
}

/// How much of a download is done, from 0 to 1. `None` if the server did not say how long it is.
pub fn fraction(done: u64, total: Option<u64>) -> Option<f64> {
    let total = total.filter(|total| *total > 0)?;
    Some((done as f64 / total as f64).min(1.))
}
