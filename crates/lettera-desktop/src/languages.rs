//! The translations of the community: files as `de.json`, with the same names as those of the app, in
//! the folder `locales` of the configuration and in that of the vault.

use std::collections::BTreeMap;
use std::path::Path;

use lettera_config::{Json, json};

pub const FOLDER: &str = "locales";

pub struct Language {
    /// As the name of its file: `de`, `pt-BR`.
    pub code: String,
    pub name: String,
    /// Its file.
    pub words: String,
}

fn is_code(code: &str) -> bool {
    let (language, region) = code.split_once('-').map_or((code, None), |(language, region)| (language, Some(region)));
    (2..=3).contains(&language.len())
        && language.bytes().all(|byte| byte.is_ascii_lowercase())
        && region.is_none_or(|region| (2..=4).contains(&region.len()) && region.bytes().all(|byte| byte.is_ascii_alphabetic()))
}

/// How a language calls itself, for a file that does not say it.
fn own_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "ar" => "العربية",
        "ca" => "Català",
        "cs" => "Čeština",
        "da" => "Dansk",
        "de" => "Deutsch",
        "el" => "Ελληνικά",
        "es" => "Español",
        "eu" => "Euskara",
        "fi" => "Suomi",
        "fr" => "Français",
        "gl" => "Galego",
        "he" => "עברית",
        "hr" => "Hrvatski",
        "hu" => "Magyar",
        "ja" => "日本語",
        "ko" => "한국어",
        "nb" | "no" => "Norsk",
        "nl" => "Nederlands",
        "pl" => "Polski",
        "pt" => "Português",
        "pt-BR" => "Português (Brasil)",
        "ro" => "Română",
        "ru" => "Русский",
        "sk" => "Slovenčina",
        "sl" => "Slovenščina",
        "sq" => "Shqip",
        "sv" => "Svenska",
        "tr" => "Türkçe",
        "uk" => "Українська",
        "zh" => "中文",
        _ => return None,
    })
}

fn read(path: &Path) -> Option<Language> {
    let code = path.file_name()?.to_str()?.strip_suffix(".json")?.to_owned();
    if !is_code(&code) || !path.is_file() {
        return None;
    }
    let words = lettera_disk::read_capped(path).ok().and_then(|bytes| String::from_utf8(bytes).ok());
    let parsed = words.and_then(|words| match json::parse(&words) {
        Ok(Json::Object(object)) => Some((words, object)),
        _ => None,
    });
    let Some((words, object)) = parsed else {
        crate::report::complain!("{} is not a translation", path.display());
        return None;
    };
    let name = object.get("language.name").and_then(Json::as_str).map(|name| name.into_owned()).filter(|name| !name.is_empty());
    let name = name.or_else(|| own_name(&code).map(str::to_owned)).unwrap_or_else(|| code.to_uppercase());
    Some(Language { code, name, words })
}

/// Those that there are, by name. The ones of the vault win over the others of the same language.
pub fn find(config_dir: &Path, vault: &str) -> Vec<Language> {
    let vault = vault.trim();
    let folders = [Some(config_dir.join(FOLDER)), (!vault.is_empty()).then(|| Path::new(vault).join(".lettera").join(FOLDER))];
    let mut found = BTreeMap::new();
    for folder in folders.into_iter().flatten() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if let Some(language) = read(&entry.path()) {
                found.insert(language.code.clone(), language);
            }
        }
    }
    let mut found: Vec<_> = found.into_values().collect();
    found.sort_by_key(|language| language.name.to_lowercase());
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_translations_of_the_vault_win() {
        let folder = tempfile::tempdir().unwrap();
        let (config, vault) = (folder.path().join("config"), folder.path().join("vault"));
        let names = |vault: &str| find(&config, vault).into_iter().map(|language| (language.code, language.name)).collect::<Vec<_>>();
        assert!(names("  ").is_empty());
        let put = |folder: &Path, name: &str, text: &str| {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), text).unwrap();
        };
        let own = config.join("locales");
        put(&own, "de.json", r#"{"common.save":"Speichern"}"#);
        put(&own, "xx.json", "{}");
        for (name, text) in [("notes.json", "{}"), ("fr.json", "{"), ("es.json", "[]"), ("nl.txt", "{}"), ("DE.json", "[]")] {
            // Where capitals do not count, the last one would be the first.
            if name != "DE.json" || !own.join(name).exists() {
                put(&own, name, text);
            }
        }
        assert_eq!(names(""), [("de".into(), "Deutsch".into()), ("xx".into(), "XX".to_owned())]);
        put(&vault.join(".lettera/locales"), "de.json", r#"{"language.name":"Deutsch (vault)","common.save":"Sichern"}"#);
        let vault = vault.to_string_lossy();
        assert_eq!(names(&vault), [("de".into(), "Deutsch (vault)".into()), ("xx".into(), "XX".to_owned())]);
        assert!(find(&config, &vault)[0].words.contains("Sichern"));
    }
}
