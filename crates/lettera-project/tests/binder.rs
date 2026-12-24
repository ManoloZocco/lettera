//! The cases of `src/lib/binder.test.ts`, the pure one of `tests/binder.test.ts`, and what has no
//! case there.

#![allow(clippy::unwrap_used)]

use lettera_project::binder::{
    build_tree, new_manifest, project_candidates, sync, BinderItem, DirEntry, Manifest,
};
use lettera_project::compile::{flatten, Config};
use lettera_project::json::{self, Json, MAX_DEPTH};
use lettera_project::Error;

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id-{n}")
    }
}

fn file(name: &str) -> DirEntry {
    DirEntry { name: name.to_owned(), ..DirEntry::default() }
}

fn folder(name: &str, children: Vec<DirEntry>) -> DirEntry {
    DirEntry { name: name.to_owned(), is_directory: true, children }
}

fn tree_of(names: &[&str]) -> Vec<BinderItem> {
    build_tree(&names.iter().map(|n| file(n)).collect::<Vec<_>>(), &mut ids())
}

fn paths(tree: &[BinderItem]) -> Vec<&str> {
    tree.iter()
        .filter_map(|i| match i {
            BinderItem::File { path, .. } => Some(path.as_str()),
            BinderItem::Folder { .. } => None,
        })
        .collect()
}

#[test]
fn keeps_text_documents_and_drops_other_files() {
    let tree = tree_of(&["capitolo-1.md", "cover.png", "note.txt", "lettera.json"]);
    assert_eq!(paths(&tree), ["capitolo-1.md", "note.txt"]);
    let titles: Vec<_> = tree
        .iter()
        .map(|i| match i {
            BinderItem::File { title, .. } => title.as_str(),
            BinderItem::Folder { .. } => "",
        })
        .collect();
    assert_eq!(titles, ["capitolo-1", "note"]);
}

#[test]
fn keeps_the_same_extensions_as_the_rest_of_lettera() {
    let names = ["doc.md", "doc.markdown", "doc.mdx", "doc.mdown", "doc.mkd", "doc.txt", "doc.text"];
    let mut all = names.to_vec();
    all.extend(["script.py", "note.org"]);
    assert_eq!(paths(&tree_of(&all)), names);
}

#[test]
fn keeps_every_markdown_spelling_and_text_files() {
    assert_eq!(paths(&tree_of(&["a.mdown", "b.mkd", "c.text", "d.py"])), ["a.mdown", "b.mkd", "c.text"]);
    // As in the app: a name without a dot is all extension.
    assert_eq!(paths(&tree_of(&["MD", ".md", "x.TXT", "md.", "readme"])), ["MD", ".md", "x.TXT"]);
}

#[test]
fn keeps_folders_only_when_they_contain_text_documents_with_relative_paths() {
    let entries =
        [folder("parte-1", vec![file("cap-1.md")]), folder("immagini", vec![file("foto.jpg")])];
    let tree = build_tree(&entries, &mut ids());
    assert_eq!(tree.len(), 1);
    let BinderItem::Folder { id, children, .. } = &tree[0] else { panic!("a folder") };
    assert_eq!(paths(children), ["parte-1/cap-1.md"]);
    // The identifiers of the children come first.
    assert_eq!(id, "id-2");
}

#[test]
fn assigns_unique_ids_to_every_item() {
    let tree = tree_of(&["a.md", "b.md"]);
    let ids: Vec<_> = tree.iter().map(|i| i.to_value().get("id").cloned()).collect();
    assert_eq!(ids, [Some(Json::string("id-1")), Some(Json::string("id-2"))]);
}

#[test]
fn parses_and_serializes_a_valid_project_manifest() {
    let manifest = Manifest::parse(
        r#"{"binderVersion":"1.0","title":"My Book","tree":[{"id":"1","type":"file","path":"intro.md","title":"Intro"}]}"#,
    )
    .unwrap();
    assert_eq!(manifest.title(), "My Book");
    assert_eq!(flatten(&manifest).unwrap()[0].id(), "1");
    assert_eq!(Manifest::parse(&manifest.to_json()).unwrap(), manifest);
}

#[test]
fn a_new_manifest_is_written_as_the_app_writes_it() {
    let manifest = new_manifest("Il \"mare\"", &[file("a.md")], &mut ids());
    let expected = r#"{
  "binderVersion": "1",
  "title": "Il \"mare\"",
  "tree": [
    {
      "id": "id-1",
      "type": "file",
      "path": "a.md",
      "title": "a"
    }
  ],
  "compileConfig": {
    "separator": "pageBreak",
    "autoHeading": true,
    "headingLevel": 1,
    "fontFamily": "Literata",
    "fontSizePt": 11,
    "lineSpacing": "onePointFive",
    "margins": "normal",
    "pageNumbers": true,
    "pageNumberPosition": "bottomCenter",
    "selectedDocIds": [],
    "docOrder": [],
    "variables": {}
  }
}"#;
    assert_eq!(manifest.to_json(), expected);
    assert_eq!(Config::of(&manifest), Config::default());
}

#[test]
fn sync_appends_new_files_and_keeps_what_it_does_not_know() {
    let text = r#"{"zeta":1,"tree":[{"colour":"red","type":"folder","title":"p","children":[{"id":"x","type":"file","path":"p/uno.md","title":"Uno","note":{"b":1,"a":2}}]}],"binderVersion":"1"}"#;
    let mut manifest = Manifest::parse(text).unwrap();
    let entries = [folder("p", vec![file("uno.md")])];
    assert_eq!(sync(&mut manifest, &entries, &mut ids()), Ok(false));
    assert_eq!(manifest, Manifest::parse(text).unwrap());

    let entries = [folder("p", vec![file("uno.md"), file("due.md")])];
    assert_eq!(sync(&mut manifest, &entries, &mut ids()), Ok(true));
    let expected = text.replace(
        r#"}]}],"binderVersion""#,
        r#"}]},{"id":"id-2","type":"file","path":"p/due.md","title":"due"}],"binderVersion""#,
    );
    assert_eq!(manifest.to_json(), Manifest::parse(&expected).unwrap().to_json());
}

#[test]
fn a_manifest_that_is_not_one() {
    for text in ["null", "false", "0", "\"\""] {
        assert!(!Manifest::parse(text).unwrap().is_project(), "{text}");
    }
    assert!(Manifest::parse("\u{feff}{}").is_err());
    for text in ["5", "{}", r#"{"tree":"abc"}"#, r#"{"tree":[null]}"#, r#"{"tree":[{"children":3}]}"#] {
        let mut manifest = Manifest::parse(text).unwrap();
        assert!(sync(&mut manifest, &[file("a.md")], &mut ids()).is_err(), "{text}");
        assert!(flatten(&manifest).is_err(), "{text}");
    }
}

#[test]
fn json_as_javascript_reads_and_writes_it() {
    let round = |text: &str| json::parse(text).unwrap().to_pretty();
    assert_eq!(round(r#"{"b":1,"2":2,"a":3,"1":4,"b":5,"01":6}"#), round(r#"{"1":4,"2":2,"b":5,"a":3,"01":6}"#));
    assert_eq!(round("[1e400,-0,1.50,1e21,\"\\ud800x\\u0041\\/\"]"), "[\n  null,\n  0,\n  1.5,\n  1e+21,\n  \"\\ud800xA/\"\n]");
    assert_eq!(round("\"\\ud83d\\ude42\""), "\"🙂\"");
    for bad in ["01", "1.", ".1", "+1", "[1,]", "{\"a\":1,}", "'a'", "\"\t\"", "nul", "[] []", "NaN", "\"\\x\""] {
        assert!(json::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn walks_up_from_a_folder() {
    assert_eq!(project_candidates("/a/b/c", 2), ["/a/b/c", "/a/b"]);
    assert_eq!(project_candidates("/a", 4), ["/a", ""]);
    assert_eq!(project_candidates("C:\\x\\y", 4), ["C:\\x\\y", "C:\\x", "C:"]);
    assert_eq!(project_candidates("/a/", 4), ["/a/"]);
}

/// Deeply nested files must end in an answer, not in a stack overflow.
#[test]
fn a_manifest_nested_thousands_of_times() {
    std::thread::Builder::new()
        .stack_size(1536 << 10)
        .spawn(|| {
            for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
                let text = format!("{}1{}", open.repeat(100_000), close.repeat(100_000));
                assert_eq!(Manifest::parse(&text), Err(Error::TooDeep));
            }
            // As deep as it can be: every walk, the writing and the drop, on the same stack.
            let levels = (MAX_DEPTH - 3) / 2;
            let text = format!(
                "{{\"tree\":[{}{{\"type\":\"file\",\"path\":\"a.md\"}}{}]}}",
                "{\"children\":[".repeat(levels),
                "]}".repeat(levels)
            );
            let mut manifest = Manifest::parse(&text).unwrap();
            assert_eq!(flatten(&manifest).unwrap().len(), 1);
            assert_eq!(sync(&mut manifest, &[file("b.md")], &mut ids()), Ok(true));
            assert_eq!(manifest.clone(), manifest);
            assert!(Manifest::parse(&manifest.to_json()).is_ok());

            // A folder tree deeper than any disk gives is cut, and the manifest stays readable.
            let mut entry = file("a.md");
            for _ in 0..1000 {
                entry = folder("d", vec![entry, file("x.md")]);
            }
            let made = new_manifest("t", std::slice::from_ref(&entry), &mut ids());
            assert!(Manifest::parse(&made.to_json()).is_ok());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn files_with_the_same_name_get_one_of_their_own() {
    let source = r#"{"tree":[{"id":"a","type":"file","path":"1.md"},{"id":"p","type":"folder","children":[
        {"id":"a","type":"file","path":"2.md"},{"type":"file","path":"3.md"},{"id":7,"type":"file","path":"4.md"}]}]}"#;
    let mut manifest = Manifest::parse(source).unwrap();
    let mut n = 0;
    let mut new_id = || {
        n += 1;
        format!("new{n}")
    };
    assert!(manifest.repair_ids(&mut new_id));
    assert!(!manifest.repair_ids(&mut new_id));
    let ids: Vec<_> = lettera_project::compile::flatten(&manifest).unwrap().iter().map(|item| item.id()).collect();
    assert_eq!(ids, ["a", "new1", "new2", "\u{0}7"]);
}
