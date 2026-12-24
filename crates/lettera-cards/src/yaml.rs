//! The frontmatter of a deck, as the `yaml` library of the app of today writes it.

use std::fmt::Write;

use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::{Yaml, YamlLoader};

/// Deeper than any settings, and not as deep as to end the stack.
const DEPTH: usize = 32;

/// `None` if it cannot be read. References to other values are refused: a few lines of them can fill the memory.
pub(crate) fn read(text: &str) -> Option<Yaml> {
    let mut parser = Parser::new_from_str(text);
    let mut depth = 0_usize;
    loop {
        match parser.next_token().ok()?.0 {
            Event::StreamEnd => break,
            Event::Alias(_) => return None,
            Event::SequenceStart(..) | Event::MappingStart(..) => depth += 1,
            Event::SequenceEnd | Event::MappingEnd => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > DEPTH {
            return None;
        }
    }
    YamlLoader::load_from_str(text).ok()?.into_iter().next()
}

pub(crate) fn write(value: &Yaml) -> String {
    let mut out = String::new();
    block(&mut out, value, 0);
    out
}

/// The same value for JSON, that has no keys but texts.
pub(crate) fn to_json(value: &Yaml) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Yaml::Hash(hash) => Value::Object(hash.iter().filter_map(|(key, value)| Some((key.as_str()?.to_owned(), to_json(value)))).collect()),
        Yaml::Array(list) => list.iter().map(to_json).collect(),
        Yaml::String(text) => text.as_str().into(),
        Yaml::Boolean(value) => (*value).into(),
        Yaml::Integer(value) => (*value).into(),
        // Without a needless `.0`, as the app of today writes them.
        Yaml::Real(value) => value.parse::<i64>().map(Value::from).ok().or_else(|| value.parse::<f64>().ok().map(Value::from)).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

/// A map or a list, one entry on each line.
fn block(out: &mut String, value: &Yaml, indent: usize) {
    match value {
        Yaml::Hash(hash) => {
            for (key, value) in hash {
                let _ = write!(out, "{:indent$}{}:", "", scalar(key));
                entry(out, value, indent + 2);
            }
        }
        Yaml::Array(list) => {
            for value in list {
                let _ = write!(out, "{:indent$}-", "");
                entry(out, value, indent + 2);
            }
        }
        _ => {}
    }
}

fn entry(out: &mut String, value: &Yaml, indent: usize) {
    let is_block = match value {
        Yaml::Hash(hash) => !hash.is_empty(),
        Yaml::Array(list) => !list.is_empty(),
        _ => false,
    };
    if is_block {
        out.push('\n');
        block(out, value, indent);
    } else {
        let _ = writeln!(out, " {}", scalar(value));
    }
}

fn scalar(value: &Yaml) -> String {
    match value {
        Yaml::String(text) if is_plain(text) => text.clone(),
        // Every JSON text is a text of YAML.
        Yaml::String(text) => serde_json::Value::from(text.as_str()).to_string(),
        Yaml::Real(number) => number.clone(),
        Yaml::Integer(number) => number.to_string(),
        Yaml::Boolean(value) => value.to_string(),
        Yaml::Hash(_) => "{}".to_owned(),
        Yaml::Array(_) => "[]".to_owned(),
        Yaml::Null | Yaml::Alias(_) | Yaml::BadValue => "null".to_owned(),
    }
}

/// If a text is the same without quotes.
fn is_plain(text: &str) -> bool {
    let simple = |c: char| c.is_alphanumeric() || " -_/.,:()".contains(c);
    text.starts_with(char::is_alphanumeric)
        && text.ends_with(|c: char| c.is_alphanumeric() || c == ')')
        && text.chars().all(simple)
        && !text.contains(": ")
        && matches!(Yaml::from_str(text), Yaml::String(_))
        // Words that other readers take for true, false or nothing.
        && !["true", "false", "null", "yes", "no", "on", "off", "y", "n", "nan", "inf"].contains(&text.to_lowercase().as_str())
}
