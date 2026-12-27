//! The editor in a window without a screen: keys, mouse and input methods as someone uses them.
//! Every character is as wide as the others, so the places are easy to work out.
#![allow(clippy::unwrap_used)]

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Entity, EntityInputHandler, Focusable, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, point, px,
};
use lettera_doc::{Node, Selection, Typing};
use lettera_formats::markdown;
use lettera_model::Value;
use unicode_segmentation::UnicodeSegmentation as _;

use crate::pictures::{Extent, Name, Origin};
use crate::{
    EditorView, Fade, FindAround, FindParts, Lit, Snippet, Style, Typewriter, actions::bind_keys,
    motion,
};

struct Test<'a> {
    view: Entity<EditorView>,
    cx: &'a mut VisualTestContext,
}

fn open<'a>(source: &str, cx: &'a mut TestAppContext) -> Test<'a> {
    let doc = Node::from_model(&markdown::read(source, None).unwrap()).unwrap();
    cx.update(bind_keys);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = EditorView::new(doc, Style::default(), window, cx);
        view.set_typing(Typing {
            typography: true,
            close_brackets: false,
        });
        view
    });
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    cx.run_until_parked();
    Test { view, cx }
}

/// The keys of macOS as those that do the same on this system.
fn here(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        return keys.to_owned();
    }
    let key = |key: &str| match key {
        // There is no key for it elsewhere.
        "cmd-backspace" => "shift-home backspace".to_owned(),
        _ if key.starts_with("alt-") => key.replacen("alt", "ctrl", 1),
        _ => [
            ("cmd-up", "ctrl-home"),
            ("cmd-down", "ctrl-end"),
            ("cmd-left", "home"),
            ("cmd-right", "end"),
            ("cmd", "ctrl"),
        ]
        .iter()
        .fold(key.to_owned(), |key, (mac, other)| key.replace(mac, other)),
    };
    keys.split(' ').map(key).collect::<Vec<_>>().join(" ")
}

impl Test<'_> {
    fn keys(&mut self, keys: &str) -> &mut Self {
        self.cx.simulate_keystrokes(&here(keys));
        self
    }

    fn write(&mut self, text: &str) -> &mut Self {
        self.cx.simulate_input(text);
        self
    }

    /// The document in Markdown.
    fn markdown(&mut self) -> String {
        let doc = self
            .view
            .read_with(self.cx, |v, _| v.editor().state().doc().to_model());
        lettera_model::validate(&doc).unwrap();
        markdown::write(&doc, None).unwrap().trim_end().to_owned()
    }

    fn selection(&mut self) -> Selection {
        self.view
            .read_with(self.cx, |v, _| v.editor().state().selection())
    }

    /// The text before the cursor in its block.
    fn before(&mut self) -> String {
        self.view.read_with(self.cx, |v, _| {
            let doc = v.editor().state().doc();
            let (_, head) = v.editor().state().selection().anchor_head(doc);
            let start = doc.resolve(head).unwrap();
            motion::flat_text(doc, start.start(start.depth()), head)
        })
    }

    /// The text that is selected.
    fn selected(&mut self) -> String {
        self.view.read_with(self.cx, |v, _| {
            let doc = v.editor().state().doc();
            let (from, to) = v.editor().state().selection().range(doc);
            motion::flat_text(doc, from, to)
        })
    }

    fn select(&mut self, selection: Selection) -> &mut Self {
        let view = self.view.clone();
        self.cx
            .update(|window, cx| view.update(cx, |v, cx| v.select(selection, window, cx)));
        self.cx.run_until_parked();
        self
    }

    fn input<R>(
        &mut self,
        f: impl FnOnce(&mut EditorView, &mut gpui::Window, &mut gpui::Context<EditorView>) -> R,
    ) -> R {
        let view = self.view.clone();
        let result = self
            .cx
            .update(|window, cx| view.update(cx, |v, cx| f(v, window, cx)));
        self.cx.run_until_parked();
        result
    }

    /// Where a position is drawn.
    fn place(&mut self, pos: usize) -> Bounds<Pixels> {
        self.input(|v, window, cx| v.bounds_for_range(pos..pos, Bounds::default(), window, cx))
            .unwrap()
    }

    fn position(&mut self, text: &str) -> usize {
        self.view.read_with(self.cx, |v, _| {
            let doc = v.editor().state().doc();
            let flat = motion::flat_text(doc, 0, doc.content().size());
            flat[..flat.find(text).unwrap()].encode_utf16().count()
        })
    }

    fn click(&mut self, at: Point<Pixels>, modifiers: Modifiers) -> &mut Self {
        self.cx.simulate_click(at, modifiers);
        self
    }
}

const LONG: &str = "Nel mezzo del cammin di nostra vita mi ritrovai per una selva oscura, ché la diritta via era smarrita. Ahi quanto a dir qual era è cosa dura esta selva selvaggia e aspra e forte che nel pensier rinova la paura!";

#[gpui::test]
fn writing(cx: &mut TestAppContext) {
    let mut t = open("", cx);
    t.write("# Titolo")
        .keys("enter")
        .write("Un **testo** \"tra virgolette\".");
    assert_eq!(t.markdown(), "# Titolo\n\nUn **testo** “tra virgolette”.");
    t.keys("enter")
        .write("- [ ] uno")
        .keys("enter")
        .write("due")
        .keys("enter enter")
        .write("fine");
    assert_eq!(
        t.markdown(),
        "# Titolo\n\nUn **testo** “tra virgolette”.\n\n- [ ] uno\n- [ ] due\n\nfine"
    );
}

#[gpui::test]
fn deleting(cx: &mut TestAppContext) {
    let mut t = open("uno due 👨‍👩‍👧 è\n\ntre", cx);
    t.keys("cmd-right backspace backspace backspace");
    assert_eq!(t.markdown(), "uno due\n\ntre");
    t.keys("alt-backspace");
    assert_eq!(t.markdown(), "uno\n\ntre");
    t.keys("delete");
    assert_eq!(t.markdown(), "uno tre");
    t.keys("cmd-backspace");
    assert_eq!(t.markdown(), "tre");
    t.keys("cmd-z cmd-z cmd-z cmd-z cmd-z cmd-z cmd-z cmd-z");
    assert_eq!(t.markdown(), "uno due 👨‍👩‍👧 è\n\ntre");
}

#[gpui::test]
fn moving_to_the_sides(cx: &mut TestAppContext) {
    let mut t = open("uno **due** $x+y$ fine\n\ntre", cx);
    t.keys("alt-right alt-right");
    if cfg!(target_os = "windows") {
        assert_eq!(t.before(), "uno due ", "the space too");
    } else {
        assert_eq!(t.before(), "uno due");
        t.keys("right");
    }
    t.keys("right");
    assert_eq!(
        t.before(),
        "uno due \n￼x+y\n".replace('￼', ""),
        "a formula is crossed in one go"
    );
    t.keys("alt-shift-right");
    assert_eq!(t.selected(), " fine");
    t.keys("right right");
    assert_eq!(t.before(), "", "the next block");
    t.keys("left alt-left");
    assert_eq!(t.before().len(), "uno due \nx+y\n ".len());
    t.keys("shift-right shift-right left");
    assert_eq!(
        t.before().len(),
        "uno due \nx+y\n ".len(),
        "to the left side of what was selected"
    );
}

#[gpui::test]
fn words_from_a_paragraph_to_the_next(cx: &mut TestAppContext) {
    let mut t = open("uno due\n\ntre quattro", cx);
    // With an empty paragraph between the two.
    t.keys("alt-right alt-right enter up end alt-right");
    let mac = cfg!(target_os = "macos");
    let line = |t: &mut Test| t.before().split('\n').next_back().map(str::to_owned);
    if mac {
        assert_eq!(
            line(&mut t).as_deref(),
            Some("tre"),
            "as in every other app"
        );
        t.keys("alt-left alt-left");
        assert_eq!(line(&mut t).as_deref(), Some("uno "));
        t.keys("alt-right alt-shift-right");
        assert_eq!(t.selected().split('\n').next_back(), Some("tre"));
    } else {
        assert_eq!(line(&mut t).as_deref(), Some(""), "between the two");
    }
}

#[gpui::test]
fn moving_by_lines(cx: &mut TestAppContext) {
    let mut t = open(&format!("{LONG}\n\nCorto\n\n{LONG}"), cx);
    t.keys("alt-right alt-right");
    let first = t.before();
    t.keys("down");
    let second = t.before();
    assert!(second.len() > first.len() + 20);
    let (a, b) = (
        t.position("Nel") + first.len(),
        t.position("Nel") + second.chars().count(),
    );
    assert!((t.place(a).left() - t.place(b).left()).abs() < px(0.1));
    // The column is kept through a shorter line.
    t.keys("cmd-up down down down down down down down down down down down down up up up up up up up up up up up up");
    assert_eq!(t.before(), "");
    t.keys("cmd-right");
    let end = t.before();
    assert!(
        end.len() > 20 && end.len() < 100,
        "the end of the line, not of the paragraph: {end}"
    );
    // The cursor is drawn at the end of this line, and the next key goes on from there.
    t.keys("cmd-left");
    assert_eq!(t.before(), "");
    t.keys("cmd-right down cmd-left");
    assert!(t.before().starts_with(end.trim_end()), "one line below");
    t.keys("cmd-down");
    assert_eq!(t.before(), LONG);
    t.keys("shift-cmd-up");
    assert!(t.selected().contains("Corto"));
}

#[gpui::test]
fn the_cursor_goes_through_a_table(cx: &mut TestAppContext) {
    let mut t = open("sopra\n\n| a | b |\n| --- | --- |\n| c | d |\n\nsotto", cx);
    t.keys("down");
    assert_eq!(t.before(), "");
    t.write("1").keys("down").write("2").keys("down").write("3");
    let expected = "sopra\n\n| 1a  | b   |\n| --- | --- |\n| c2  | d   |\n\nsot3to";
    assert_eq!(t.markdown(), expected);
    let d = t.position("d");
    t.select(Selection::cursor(d)).keys("up");
    let b = t.position("b");
    assert_eq!(
        t.selection(),
        Selection::cursor(b),
        "the cell above, not the one beside"
    );
}

#[gpui::test]
fn a_table_shows_its_look(cx: &mut TestAppContext) {
    let mut t = open("| a<br>b | g |\n| --- | --- |\n| x | y |", cx);
    let g = t.position("g");
    t.select(Selection::cursor(g));
    let mut set = |name: &str, value: Value| {
        t.input(|v, window, cx| {
            v.run(window, cx, |tr| {
                let mut attrs = lettera_model::Attrs::new();
                attrs.insert(name, value);
                let table = lettera_doc::node_def(&lettera_model::NodeType::Table)?;
                lettera_doc::commands::update_attributes(tr, table, &attrs)
            });
        });
        t.cx.run_until_parked();
        let lines = t.view.read_with(t.cx, |v, _| v.cell_lines());
        (lines[0], t.place(g))
    };
    let text = |text: &str| Value::String(text.into());
    let (lines, at) = set("padding", Value::Number(8.));
    assert_eq!(lines, (px(1.), px(1.)));
    assert_eq!(
        set("borderStyle", text("horizontal")).0,
        (px(1.), Pixels::ZERO)
    );
    assert_eq!(
        set("borderWidth", Value::Number(3.)).0,
        (px(3.), Pixels::ZERO)
    );
    assert_eq!(set("borderStyle", text("none")).0, Default::default());
    let (_, middle) = set("valign", text("middle"));
    let (_, bottom) = set("valign", text("bottom"));
    assert!(at.top() < middle.top() && middle.top() < bottom.top());
    let (_, right) = set("align", text("right"));
    assert!(right.left() > at.left());
}

#[gpui::test]
fn the_mouse(cx: &mut TestAppContext) {
    let mut t = open(
        "uno due tre\n\n- [ ] fare\n\n| a | b |\n| --- | --- |\n| c | d |\n\n---\n\nfine",
        cx,
    );
    let due = t.position("due");
    let at = t.place(due + 1).center();
    t.click(at, Modifiers::default());
    assert_eq!(t.selection(), Selection::cursor(due + 1));
    let end = t.place(due + 6).center();
    t.click(end, Modifiers::shift());
    assert_eq!(t.selected(), "ue tr");
    // The box of the task.
    let fare = t.position("fare");
    let place = t.place(fare);
    t.click(
        point(place.left() - px(24.), place.center().y),
        Modifiers::default(),
    );
    assert!(t.markdown().contains("- [x] fare"));
    // From a cell to another.
    let (a, d) = (t.position("a\n"), t.position("d\n"));
    let (from, to) = (t.place(a).center(), t.place(d).center());
    t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    t.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    t.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert!(
        matches!(t.selection(), Selection::Cells { .. }),
        "{:?}",
        t.selection()
    );
    t.keys("cmd-c");
    let copied = t.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.unwrap(), "a\tb\nc\td");
}

#[gpui::test]
fn copy_and_paste(cx: &mut TestAppContext) {
    let mut t = open("uno **due** tre\n\nvoce", cx);
    let due = t.position("due");
    t.select(Selection::Text {
        anchor: due - 1,
        head: due + 3,
    })
    .keys("cmd-c cmd-down cmd-v");
    assert_eq!(t.markdown(), "uno **due** tre\n\nvoce **due**");
    t.keys("cmd-shift-v");
    assert_eq!(
        t.markdown(),
        "uno **due** tre\n\nvoce **due due**",
        "as the text around"
    );
    t.cx.write_to_clipboard(gpui::ClipboardItem::new_string("a\r\n\r\nb".into()));
    t.keys("cmd-up cmd-v");
    assert_eq!(t.markdown(), "a\n\nbuno **due** tre\n\nvoce **due due**");
    t.keys("cmd-a cmd-x");
    assert_eq!(t.markdown(), "");
    t.keys("cmd-v");
    assert_eq!(t.markdown(), "a\n\nbuno **due** tre\n\nvoce **due due**");
}

#[gpui::test]
fn composing(cx: &mut TestAppContext) {
    let mut t = open("ab", cx);
    t.keys("right");
    let compose = |t: &mut Test, text: &str| {
        let len = text.encode_utf16().count();
        t.input(|v, w, cx| v.replace_and_mark_text_in_range(None, text, Some(len..len), w, cx));
        t.input(|v, w, cx| v.marked_text_range(w, cx))
    };
    assert_eq!(compose(&mut t, "に"), Some(2..3));
    assert_eq!(compose(&mut t, "にほ"), Some(2..4));
    assert_eq!(t.markdown(), "aにほb");
    assert_eq!(compose(&mut t, "日本"), Some(2..4));
    t.input(|v, w, cx| v.replace_text_in_range(None, "日本", w, cx));
    assert_eq!(t.markdown(), "a日本b");
    assert_eq!(t.input(|v, w, cx| v.marked_text_range(w, cx)), None);
    t.keys("cmd-z");
    assert_eq!(t.markdown(), "ab", "undone all together");

    // A dead key, and the accents of a key that is held down.
    assert!(compose(&mut t, "´").is_some());
    t.input(|v, w, cx| v.replace_text_in_range(None, "é", w, cx));
    t.input(|v, w, cx| v.replace_text_in_range(Some(2..3), "è", w, cx));
    assert_eq!(t.markdown(), "aèb");
    // What the system reads has a unit for each position.
    let text = t
        .input(|v, w, cx| v.text_for_range(0..100, &mut None, w, cx))
        .unwrap();
    assert_eq!(text, "\naèb\n");
    // Undoing while a text is being composed, together with what was just typed: the next letter does not replace what is there.
    assert!(compose(&mut t, "´").is_some());
    t.keys("cmd-z");
    t.input(|v, w, cx| v.replace_text_in_range(None, "u", w, cx));
    assert_eq!(t.markdown(), "aub");
}

#[gpui::test]
fn the_cursor_stays_in_view(cx: &mut TestAppContext) {
    let mut t = open(&format!("{LONG}\n\n").repeat(60), cx);
    t.keys("cmd-down");
    t.cx.run_until_parked();
    let end = t.selection().cursor_pos().unwrap();
    let view = t.input(|_, window, _| window.viewport_size());
    let place = t.place(end);
    assert!(
        place.top() > px(0.) && place.bottom() < view.height,
        "{place:?}"
    );
    t.write("x").keys("cmd-up");
    let place = t.place(1);
    assert!(place.top() >= px(0.) && place.top() < px(200.), "{place:?}");
}

/// Everything in the documents of the reference corpus can be drawn, and every place where the
/// cursor stops can be found again with the mouse.
#[gpui::test]
fn the_reference_documents(cx: &mut TestAppContext) {
    let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden");
    for name in [
        "blocchi-speciali",
        "tabelle",
        "liste-annidate",
        "formule",
        "codice",
        "testo-italiano",
    ] {
        let path = std::fs::read_dir(format!("{golden}/{name}"))
            .unwrap()
            .flatten();
        let path = path
            .map(|f| f.path())
            .find(|p| p.extension().is_some_and(|e| e == "md"))
            .unwrap();
        let source = std::fs::read_to_string(path).unwrap();
        let mut t = open(&source, cx);
        let mut before = Selection::cursor(0);
        let mut steps = 0;
        while t.selection() != before && steps < 400 {
            before = t.selection();
            if let Some(pos) = before.cursor_pos() {
                let center = t.place(pos).center();
                let found = t.input(|v, w, cx| v.character_index_for_point(center, w, cx));
                let found = found.map(|p| t.place(p).origin);
                assert_eq!(found, Some(t.place(pos).origin), "{name}: {pos}");
            }
            t.keys("alt-right");
            steps += 1;
        }
        assert!(steps > 20, "{name}: stopped at {before:?}");
    }
}

#[gpui::test]
fn a_screen_reader_has_the_whole_document(cx: &mut TestAppContext) {
    let source = format!(
        "# Titolo\n\n{LONG}\n\n- uno **due** $x+y$ 👨‍👩‍👧 è\n\n---\n\n![Un gatto](a.png)\n\n| a | b |\n| --- | --- |\n| c | d |\n\n{}",
        format!("{LONG}\n\n").repeat(80)
    );
    let mut t = open(&source, cx);
    t.input(|v, _, _| {
        let texts: Vec<String> = (0..v.blocks())
            .flat_map(|ix| {
                v.reading(ix)
                    .texts()
                    .iter()
                    .map(|t| t.to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
        let text = texts.concat();
        assert!(text.starts_with("Titolo\nNel mezzo"));
        assert!(text.contains("la paura!\nuno due x+y 👨‍👩‍👧 è\n\nUn gatto\na\nb\nc\nd\nNel mezzo"));
        assert_eq!(text.matches("la paura!\n").count(), 81);
        assert!(
            texts.iter().any(|t| t.ends_with(' ')),
            "a line of the screen: {texts:?}"
        );
        // Every place goes to the reader and comes back.
        let spoken = v.speak(2.);
        assert_eq!(spoken.nodes.len(), texts.len());
        // Only what is on the screen is said to be there.
        let all = text.encode_utf16().count();
        let visible = v.on_screen(&spoken, 2.);
        assert_eq!(visible.start, 0);
        assert!(
            visible.end > "Titolo\n".len() && visible.end < all,
            "{visible:?} of {all}"
        );
        for ix in 0..v.blocks() {
            let reading = v.reading(ix);
            for (run, text) in reading.texts().iter().enumerate() {
                for character in 0..text.graphemes(true).count() {
                    let pos = reading.position((run, character)).unwrap();
                    let again = reading.position(reading.place(pos)).unwrap();
                    assert_eq!(pos, again, "{text}: {character}");
                }
            }
        }
    });
}

#[gpui::test]
fn a_change_does_not_move_what_is_shown(cx: &mut TestAppContext) {
    // A block taller than the window, with its start above it.
    let code = format!("```\n{}```\n\n- [ ] fare", "riga\n".repeat(200));
    let mut t = open(&code, cx);
    let middle = t.position("riga") + 5 * 120;
    t.select(Selection::cursor(middle));
    let before = t.place(middle).top();
    t.write("x");
    assert_eq!(t.place(middle).top(), before);
    // The box of a task, with the cursor far away.
    t.input(|v, _, cx| v.scroll_by(px(100_000.), cx));
    let task = t.position("fare");
    let place = t.place(task);
    t.click(
        point(place.left() - px(24.), place.center().y),
        Modifiers::default(),
    );
    assert!(t.markdown().contains("- [x] fare"));
    assert_eq!(t.place(task).top(), place.top());
}

#[gpui::test]
fn down_goes_to_the_next_line_even_if_it_is_not_below(cx: &mut TestAppContext) {
    let mut t = open("- uno\n    - due\n- tre\n\n> > cita\n\nfine", cx);
    for word in ["due", "tre", "cita", "fine"] {
        t.keys("down cmd-left").write("X");
        assert!(
            t.markdown().contains(&format!("X{word}")),
            "{word}: {}",
            t.markdown()
        );
        t.keys("cmd-left");
    }
    // The space above a block follows the level of the heading before it.
    let mut t = open("# Titolo\n\ntesto", cx);
    let testo = t.position("testo");
    let high = t.place(testo).top();
    t.input(|v, w, cx| {
        v.run(w, cx, |tr| {
            tr.set_node_attribute(0, "level", lettera_model::Value::Number(3.))
                .map(|_| true)
        })
    });
    let after = t.place(testo).top();
    let mut fresh = open("### Titolo\n\ntesto", cx);
    assert_eq!(fresh.place(testo).top(), after);
    assert!(after < high);
}

#[gpui::test]
fn cells_with_the_keyboard(cx: &mut TestAppContext) {
    let mut t = open("| a | b |\n| --- | --- |\n| c | d |\n| e | f |", cx);
    let (a, c) = (t.position("a\n"), t.position("c\n"));
    let (from, to) = (t.place(a).center(), t.place(c).center());
    t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    t.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    t.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    t.keys("shift-down cmd-c");
    let copied = |t: &mut Test| t.cx.read_from_clipboard().and_then(|i| i.text()).unwrap();
    assert_eq!(copied(&mut t), "a\nc\ne");
    t.keys("up");
    assert!(matches!(t.selection(), Selection::Text { .. }));
}

#[gpui::test]
fn text_from_other_programs(cx: &mut TestAppContext) {
    let mut t = open("", cx);
    t.cx.write_to_clipboard(gpui::ClipboardItem::new_string("a\u{2028}b".into()));
    t.keys("cmd-v");
    let (a, b) = (t.position("a"), t.position("b"));
    assert!(t.place(b).top() > t.place(a).top());
    let mut t = open("prima\\\ndopo", cx);
    t.keys("cmd-a cmd-c");
    let copied = t.cx.read_from_clipboard().and_then(|i| i.text()).unwrap();
    assert_eq!(copied, "prima\ndopo");
}

#[gpui::test]
fn text_with_a_format(cx: &mut TestAppContext) {
    let rich = |rtf: Option<&str>, html: Option<&str>| crate::clipboard::Rich {
        text: "testo".into(),
        rtf: rtf.map(str::to_owned),
        html: html.map(str::to_owned),
    };
    let paste = |t: &mut Test, rich: crate::clipboard::Rich| {
        assert!(t.input(|v, w, cx| v.paste_rich(&rich, crate::view::Origin::Elsewhere, w, cx)));
    };
    // To a service and back: the format stays, and the paragraph is the same.
    let mut t = open("## Il **gatto** nero\n\nfine", cx);
    let (il, nero) = (t.position("Il"), t.position("nero"));
    t.select(Selection::Text {
        anchor: il + 1,
        head: nero + 2,
    });
    let copied = t.input(|v, _, _| v.selected_rich()).unwrap();
    assert_eq!(copied.text, "l gatto ne");
    let html = copied.html.as_deref();
    assert_eq!(html, Some("l <strong>gatto</strong> ne"));
    // One format is enough to come back.
    paste(&mut t, rich(copied.rtf.as_deref(), None));
    assert_eq!(t.markdown(), "## Il **gatto** nero\n\nfine");
    t.keys("cmd-z");
    paste(&mut t, copied);
    assert_eq!(t.markdown(), "## Il **gatto** nero\n\nfine");
    t.keys("cmd-a");
    let copied = t.input(|v, _, _| v.selected_rich()).unwrap();
    paste(&mut t, copied);
    assert_eq!(t.markdown(), "## Il **gatto** nero\n\nfine");
    // From a page: the format, without its colors.
    let mut t = open("prima dopo", cx);
    t.keys("alt-right");
    if !cfg!(target_os = "windows") {
        t.keys("right");
    }
    let html = "<span style=\"color: rgb(31, 31, 31)\">una <b>parola</b>,</span>";
    paste(&mut t, rich(Some("{\\rtf1 no}"), Some(html)));
    assert_eq!(t.markdown(), "prima una **parola**,dopo");
    let colored = t.view.read_with(t.cx, |v, _| {
        let mut colored = false;
        v.editor().state().doc().descendants(|n, _| {
            colored |= n
                .marks()
                .iter()
                .any(|m| m.kind() == &lettera_model::MarkType::TextStyle);
            true
        });
        colored
    });
    assert!(!colored);
    paste(&mut t, rich(None, Some("<mark>giallo</mark>")));
    assert!(t.markdown().contains("==giallo=="), "{}", t.markdown());
    paste(
        &mut t,
        rich(
            None,
            Some("<meta charset=\"utf-8\"><ul><li>a</li><li>b</li></ul>"),
        ),
    );
    assert!(
        t.markdown().contains("-   a\n    \n-   b"),
        "{}",
        t.markdown()
    );
    // In the code there is only text.
    let mut t = open("```\nuno\n```", cx);
    paste(&mut t, rich(None, Some("<b>no</b>")));
    assert_eq!(t.markdown(), "```\ntestouno\n```");
}

#[gpui::test]
fn the_size_of_a_picture(cx: &mut TestAppContext) {
    let mut t = open("prima\n\n![Un gatto](gatto.png)\n\ndopo", cx);
    let after = t.position("dopo");
    let frame = t.place(after).top();
    let name = Name::Picture("gatto.png".into());
    let own = Extent {
        size: gpui::size(px(100.), px(50.)),
        baseline: px(50.),
    };
    t.input(|v, _, cx| v.picture_loaded(&name, Ok(own), cx));
    let small = t.place(after).top();
    assert!(small < frame, "as high as the picture");
    let picture = t.position("dopo") - 2;
    t.input(|v, w, cx| {
        v.run(w, cx, |tr| {
            tr.set_node_attribute(picture, "width", lettera_model::Value::Number(100.))
                .map(|_| true)
        })
    });
    let measure = Style::default().measure;
    let grown = t.place(after).top() - small;
    assert!(
        (grown - (measure / 2. - px(50.))).abs() < px(1.),
        "half the column, less what it was: {grown:?}"
    );
}

#[gpui::test]
fn snippets_and_formats(cx: &mut TestAppContext) {
    let snippet = |trigger: &str, text: &str| Snippet {
        trigger: trigger.into(),
        text: text.into(),
        content: Node::from_model(&lettera_formats::markdown::read(text, None).unwrap()).unwrap(),
    };
    let snippets = vec![snippet(";f", "**Mario** Rossi"), snippet(";e", "- a\n- b")];
    let set = |t: &mut Test| {
        let snippets = snippets.clone();
        t.input(|v, _, _| v.set_snippets(snippets));
    };
    let mut t = open("ciao dopo", cx);
    set(&mut t);
    let at = t.position("dopo");
    t.select(Selection::cursor(at));
    t.write(";f ");
    t.write("e");
    assert_eq!(t.markdown(), "ciao **Mario** Rossi edopo");
    let mut t = open("ciao", cx);
    set(&mut t);
    t.keys("cmd-right enter");
    t.write(";e");
    t.keys("tab");
    t.write("c");
    assert_eq!(t.markdown(), "ciao\n\n-   a\n    \n-   bc");
    let mut t = open("```\nx\n```", cx);
    set(&mut t);
    t.keys("cmd-right");
    t.write(" ;f");
    t.keys("tab");
    assert_eq!(t.markdown(), "```\nx **Mario** Rossi\n```");

    let mut t = open("uno", cx);
    for (keys, expected) in [
        ("cmd-alt-2", "## uno"),
        ("cmd-alt-2", "uno"),
        ("cmd-shift-8", "-   uno"),
        ("cmd-shift-8", "uno"),
        // What the system says when that key is pressed.
        ("cmd-*", "-   uno"),
        ("cmd-*", "uno"),
        ("cmd-&", "1.  uno"),
        ("cmd-&", "uno"),
        ("cmd-shift-b", "> uno"),
        ("cmd-shift-b", "uno"),
        ("cmd-shift-c", "> [!info]\n> uno"),
        ("cmd-shift-c", "uno"),
        ("cmd-right shift-left cmd-e", "un`o`"),
        ("cmd-shift-d", "un`oo`"),
    ] {
        t.keys(keys);
        assert_eq!(t.markdown(), expected, "{keys}");
    }
}

#[gpui::test]
fn a_picture_is_forgotten_when_no_editor_has_it(cx: &mut TestAppContext) {
    let resource = gpui::Resource::Embedded("gatto.png".into());
    let mut t = open("![](gatto.png)\n\ndopo", cx);
    let holders = |t: &mut Test| {
        let resource = resource.clone();
        t.cx.update(|_, cx| crate::pictures::holders(&Origin::Picture(resource.clone()), cx))
    };
    let found = resource.clone();
    t.input(|v, _, cx| v.set_pictures(std::rc::Rc::new(move |_| Some(found.clone())), cx));
    t.cx.run_until_parked();
    assert_eq!(holders(&mut t), 1);
    t.keys("cmd-a backspace");
    t.cx.run_until_parked();
    assert_eq!(holders(&mut t), 0);
}

#[gpui::test]
fn pasting_and_services(cx: &mut TestAppContext) {
    use crate::view::Origin;
    let address = crate::clipboard::Rich {
        text: "https://a.it/b".into(),
        ..Default::default()
    };
    for (origin, expected) in [
        (Origin::Elsewhere, "[uno](https://a.it/b)"),
        (Origin::Service, "https://a.it/b"),
    ] {
        let mut t = open("uno", cx);
        t.keys("cmd-a");
        assert!(t.input(|v, w, cx| v.paste_rich(&address, origin, w, cx)));
        assert_eq!(t.markdown(), expected);
    }
    let copy = |t: &mut Test| {
        let item = gpui::ClipboardItem::new_string("**a** e $x$".into());
        t.cx.write_to_clipboard(item);
    };
    let mut t = open("", cx);
    copy(&mut t);
    t.keys("cmd-v");
    assert_eq!(t.markdown(), "**a** e $x$");
    let mut t = open("", cx);
    copy(&mut t);
    t.keys("cmd-shift-v");
    assert_eq!(
        t.view
            .read_with(t.cx, |v, _| v.editor().state().doc().text_content()),
        "**a** e $x$"
    );
}

#[gpui::test]
fn a_long_text_for_a_picture_stays_under_it(cx: &mut TestAppContext) {
    let long = "parola ".repeat(60);
    let test = open(&format!("![{long}](manca.png)\n\nuno"), cx);
    let lines = test.view.read_with(test.cx, |v, _| v.label_lines());
    assert!(lines.len() > 2, "{lines:?}");
    for (from, to, width) in &lines {
        assert!(*from >= px(0.) && to < width && from < to, "{lines:?}");
    }
}

/// An editor of code, with its colours.
fn code<'a>(text: &str, language: &str, cx: &'a mut TestAppContext) -> Test<'a> {
    crate::syntax::load();
    let doc = lettera_doc::plain::document(text).unwrap();
    cx.update(bind_keys);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = EditorView::plain(doc, "  ", Style::default(), window, cx);
        view.set_syntax(Some(language), cx);
        view
    });
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    Test { view, cx }
}

impl Test<'_> {
    /// Draws until every line has its colours.
    fn colored(&mut self) -> Vec<crate::syntax::Tokens> {
        loop {
            self.cx.run_until_parked();
            self.view.update(self.cx, |_, cx| cx.notify());
            let lines = self.view.read_with(self.cx, |view, _| view.code_lines());
            if let Some(lines) = lines {
                return lines;
            }
        }
    }
}

#[gpui::test]
fn the_colors_follow_what_is_written(cx: &mut TestAppContext) {
    let source = "/* uno\ndue */\nfn main() {\n    let a = \"b\";\n}\n".repeat(40);
    let mut test = code(&source, "rust", cx);
    let whole = |text: &str| {
        let mut state = crate::syntax::State::of_file("rust").unwrap();
        text.split('\n')
            .map(|line| state.line(line))
            .collect::<Vec<_>>()
    };
    assert_eq!(test.colored(), whole(&source));
    let pieces = ["/*", "*/", "\"", "\n", "let x", "\n\n// a\n", "", "è 1"];
    let mut seed = 7_usize;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345) % (1 << 31);
        (seed >> 8) % below
    };
    for round in 0..200 {
        let piece = pieces[random(pieces.len())];
        let size = test
            .view
            .read_with(test.cx, |v, _| v.editor().state().doc().content().size());
        if size < 80 {
            break;
        }
        let from = 1 + random(size - 2);
        let to = (from + [0, 0, 3, 40][random(4)]).min(size - 1);
        test.view.update_in(test.cx, |view, window, cx| {
            let near = |view: &EditorView, pos: usize| {
                let pos = view.editor().state().doc().resolve(pos).unwrap();
                Selection::near(&pos, lettera_doc::Bias::After)
                    .range(view.editor().state().doc())
                    .0
            };
            let (anchor, head) = (near(view, from), near(view, to));
            view.select(Selection::Text { anchor, head }, window, cx);
            view.run(window, cx, |tr| lettera_doc::plain::insert(tr, piece));
        });
        // Some of the changes come before the colours of those above are done.
        if random(3) > 0 {
            continue;
        }
        let text = test.view.read_with(test.cx, |view, _| view.text());
        assert_eq!(test.colored(), whole(&text), "round {round}");
    }
}

#[gpui::test]
fn a_block_of_code_has_its_colors(cx: &mut TestAppContext) {
    let mut test = open("```rust\nfn main() {}\n```\n\n```\nfn\n```", cx);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !crate::syntax::is_ready() && std::time::Instant::now() < deadline {
        test.cx.run_until_parked();
    }
    test.cx.run_until_parked();
    let keyword = Style::default().colors.code.keyword;
    let colors = |test: &mut Test| test.view.read_with(test.cx, |view, _| view.colors_of(0));
    let first = colors(&mut test);
    assert_eq!(first[0], ("fn".to_owned(), keyword));
    // The cursor finds its place among the pieces, and what is written too.
    test.select(Selection::cursor(1)).write("let ");
    test.cx.run_until_parked();
    assert_eq!(colors(&mut test)[0], ("let".to_owned(), keyword));
    assert_eq!(
        test.view
            .read_with(test.cx, |view, _| view.colors_of(1))
            .len(),
        1
    );
    // Another language, and none.
    for (language, colored) in [("python", 0), ("rust", 1), ("plaintext", 0)] {
        test.view.update_in(test.cx, |view, window, cx| {
            view.run(window, cx, |tr| {
                let language = lettera_model::Value::String(language.to_owned());
                tr.set_node_attribute(0, "language", language)?;
                Ok(true)
            });
        });
        test.cx.run_until_parked();
        let words = colors(&mut test);
        let keywords = words.iter().filter(|(word, _)| word == "fn");
        assert_eq!(keywords.count(), colored, "{language} {words:?}");
    }
}

/// `cargo test --release -- --ignored --nocapture` says how long the colours take.
#[test]
#[ignore = "it measures, it does not check"]
fn measure_the_colors() {
    let start = std::time::Instant::now();
    crate::syntax::load();
    println!("grammars: {:?}", start.elapsed());
    for (language, source) in [
        ("rust", include_str!("view.rs")),
        (
            "json",
            include_str!("../../lettera-formats/tests/data/oracle-md.json"),
        ),
    ] {
        for _ in 0..2 {
            let start = std::time::Instant::now();
            let mut state = crate::syntax::State::of_file(language).unwrap();
            let lines = source.lines().map(|line| state.line(line)).count();
            println!(
                "{language}: {lines} lines, {} KB: {:?}",
                source.len() / 1024,
                start.elapsed()
            );
            let start = std::time::Instant::now();
            crate::syntax::block(language, source.get(..19_000).unwrap_or_default());
            println!("{language}: a block of 19 KB: {:?}", start.elapsed());
        }
    }
}

/// What does not fade: the blocks that do not, and in them the parts that do not.
fn bright(t: &mut Test) -> Vec<String> {
    t.input(|v, _, _| {
        let mut all = Vec::new();
        for ix in 0..v.blocks() {
            if v.faded(ix).is_some() {
                continue;
            }
            let block = v.editor().state().doc().child(ix).unwrap().clone();
            let size = block.content().size();
            match v.lit(ix) {
                None => all.push(block.text_between(0, size, "|")),
                Some(parts) => {
                    // The start of the block is one before that of its content.
                    let text = |r: &std::ops::Range<usize>| {
                        block.text_between(r.start - 1, r.end - 1, "|")
                    };
                    all.extend(parts.iter().map(text));
                }
            }
        }
        all
    })
}

fn fade(lit: Lit, t: &mut Test) {
    let fade = Fade { lit, opacity: 0.25 };
    t.input(|v, _, cx| v.set_fade(Some(fade), cx));
}

#[gpui::test]
fn what_is_being_written_does_not_fade(cx: &mut TestAppContext) {
    let source =
        "Primo.\n\n> Dentro una citazione. E poi 3.14 volte?! Fine.\n\n- voce uno\n- voce due\n";
    let mut t = open(source, cx);
    assert_eq!(bright(&mut t).len(), 3);
    fade(Lit::Block, &mut t);
    let pos = t.position("volte");
    t.select(Selection::cursor(pos));
    assert_eq!(
        bright(&mut t),
        ["Dentro una citazione. E poi 3.14 volte?! Fine."]
    );
    // The word with the cursor: nothing, if it is after a space.
    let find: FindAround = Rc::new(|node, at| {
        let text = node.text_between(0, node.content().size(), "");
        let start = text[..at].rfind(' ').map_or(0, |space| space + 1);
        let end = text[at..].find(' ').map_or(text.len(), |space| at + space);
        (start < end).then_some(start..end)
    });
    fade(Lit::Around(find), &mut t);
    assert_eq!(bright(&mut t), ["volte?!"]);
    let end = t.position("Fine") + 5;
    t.select(Selection::cursor(end)).write(" ");
    assert!(bright(&mut t).is_empty());
    t.write("Ancora");
    assert_eq!(bright(&mut t), ["Ancora"]);

    // Some parts of all the texts, that follow what is written.
    let find: FindParts = Rc::new(|node| {
        let text = node.text_between(0, node.content().size(), "");
        text.find("vo").map(|at| at..at + 2).into_iter().collect()
    });
    fade(Lit::Parts(find), &mut t);
    assert_eq!(bright(&mut t), ["vo", "vo", "vo"]);
    let pos = t.position("rimo");
    t.select(Selection::cursor(pos)).write("vo");
    assert_eq!(bright(&mut t), ["vo", "vo", "vo", "vo"]);
    t.input(|v, _, cx| v.set_fade(None, cx));
    // With the empty paragraph that a document has after a list, once it is changed.
    let all = bright(&mut t);
    assert_eq!((all.len(), all[3].as_str()), (4, ""));
}

#[gpui::test]
fn a_typewriter_keeps_the_line_where_it_is(cx: &mut TestAppContext) {
    let source: String = (0..80).map(|n| format!("Riga {n}\n\n")).collect();
    let mut t = open(&source, cx);
    let view = t.cx.update(|window, _| window.viewport_size());
    let mut typewriter = Typewriter {
        position: 0.5,
        on_click: false,
    };
    t.input(|v, _, cx| v.set_typewriter(Some(typewriter), cx));
    let middle = view.height * 0.5;
    let near = |place: Bounds<Pixels>| (place.top() - middle).abs() < px(6.);
    // The first line, one in the middle, and the last.
    for text in ["Riga 0", "Riga 40", "Riga 79"] {
        let pos = t.position(text);
        t.select(Selection::cursor(pos));
        let place = t.place(pos);
        assert!(near(place), "{text}: {place:?}");
    }
    t.keys("enter").write("Altra");
    let end = t.position("Altra");
    let place = t.place(end);
    assert!(near(place), "{place:?}");

    // A click does not move the page under the mouse, unless it is asked.
    let above = t.position("Riga 75");
    let place = t.place(above);
    t.click(place.center(), Modifiers::default());
    assert_eq!(t.place(above).top(), place.top());
    typewriter.on_click = true;
    t.input(|v, _, cx| v.set_typewriter(Some(typewriter), cx));
    let above = t.position("Riga 72");
    let place = t.place(above);
    t.click(place.center(), Modifiers::default());
    let place = t.place(above);
    assert!(near(place), "{place:?}");
}

#[gpui::test]
fn a_field_can_have_lines(cx: &mut TestAppContext) {
    for (has_lines, text, submitted) in [(true, "a\nb c\nd", 1), (false, "ab c d", 2)] {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let doc = lettera_doc::plain::document("").unwrap();
            let field = EditorView::field(doc, "Testo", "", Style::default(), window, cx);
            if has_lines { field.with_lines() } else { field }
        });
        let count = std::rc::Rc::new(std::cell::Cell::new(0));
        let counted = count.clone();
        cx.update(|window, cx| {
            bind_keys(cx);
            window.focus(&view.focus_handle(cx), cx);
            cx.subscribe(&view, move |_, event, _| {
                if matches!(event, crate::EditorEvent::Submitted) {
                    counted.set(counted.get() + 1);
                }
            })
            .detach();
        });
        cx.simulate_input("a");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("b");
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(" c\nd".into()));
        cx.simulate_keystrokes(&here("cmd-v cmd-enter"));
        assert_eq!(
            (
                view.read_with(cx, |view, _| view.text()).as_str(),
                count.get()
            ),
            (text, submitted)
        );
    }
}

/// Editors that draw each formula as a rectangle, as wide as its source: `!` cannot be drawn.
fn with_formulas<'a>(markdown: &str, cx: &'a mut TestAppContext) -> Test<'a> {
    cx.update(|cx| {
        let draw = |formula: &crate::Formula| {
            let (width, height) = (formula.source.len() as u32 * 20, formula.size / 50);
            if formula.source.contains('!') {
                return Err("wrong here".into());
            }
            Ok(crate::FormulaDrawing {
                width,
                height,
                baseline: height as f32 * 0.75,
                pixels: vec![255; (width * height * 4) as usize],
            })
        };
        crate::draw_formulas(std::sync::Arc::new(draw), cx);
    });
    let mut t = open(markdown, cx);
    t.settle();
    t
}

impl Test<'_> {
    /// Draws until the pictures that were asked for are there.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.cx.run_until_parked();
            self.input(|_, _, cx| cx.notify());
        }
    }
}

#[gpui::test]
fn a_formula_in_a_line_takes_the_room_of_its_picture(cx: &mut TestAppContext) {
    let mut t = with_formulas("Vale $a+b$, qui.\n\nMale $x!$ fine", cx);
    let start = t.position("Vale") + 5;
    let (before, after) = (t.place(start), t.place(start + 5));
    // Three letters of twenty pixels of a screen that has two in each one of the window.
    assert_eq!(after.left() - before.left(), px(30.));
    // The cursor passes over it, and what is wrong shows its source.
    t.select(Selection::cursor(start)).keys("right");
    assert_eq!(t.selection(), Selection::cursor(start + 5));
    let wrong = t.position("Male") + 5;
    assert!(t.place(wrong + 4).left() - t.place(wrong).left() < px(30.));
    // A click on it asks to change it.
    let asked = Rc::new(std::cell::Cell::new(None));
    let heard = asked.clone();
    let view = t.view.clone();
    let _events = t.cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event, _| {
            if let crate::EditorEvent::Formula(pos) = *event {
                heard.set(Some(pos));
            }
        })
    });
    let middle = point(before.left() + px(15.), before.center().y);
    t.click(middle, Modifiers::default());
    assert_eq!(asked.take(), Some(start));
    // What is wrong is a text like the others.
    let end = t.place(wrong + 6).center();
    t.click(end, Modifiers::default());
    assert_eq!(asked.get(), None);
}

#[gpui::test]
fn a_block_with_a_formula_shows_its_source_to_who_is_in_it(cx: &mut TestAppContext) {
    let mut t = with_formulas("prima\n\n$$\na\nb\nc\nd\n$$\n\ndopo", cx);
    let after = t.position("dopo");
    let drawn = t.place(after).top();
    t.keys("down");
    t.settle();
    let open = t.place(after).top();
    assert!(
        open > drawn + px(40.),
        "four lines of source: {drawn:?} {open:?}"
    );
    t.write("x");
    assert!(t.markdown().contains("$$\nxa\nb"), "{}", t.markdown());
    t.keys("cmd-down");
    t.settle();
    assert_eq!(t.place(after + 1).top(), drawn);
    // A click opens it again, and what is written goes in it.
    let at = point(t.place(after + 1).left() + px(300.), drawn - px(40.));
    t.click(at, Modifiers::default());
    t.settle();
    assert_eq!(t.place(after + 1).top(), open);
}

#[gpui::test]
fn a_diagram_shows_its_drawing_or_what_is_wrong(cx: &mut TestAppContext) {
    let mut t = with_formulas("prima\n\n```mermaid\na\nb\nc\nd\n```\n\ndopo", cx);
    let after = t.position("dopo");
    let drawn = t.place(after).top();
    // The source, only while it is being written.
    t.keys("down").settle();
    let open = t.place(after).top();
    assert!(open > drawn + px(40.), "{drawn:?} {open:?}");
    t.write("!").settle();
    assert_eq!(
        t.place(after + 1).top(),
        open,
        "nothing disturbs who writes"
    );
    t.keys("cmd-down").settle();
    assert!(t.place(after + 1).top() > open, "a line says what is wrong");
}

#[gpui::test]
fn a_diagram_can_be_beside_its_source(cx: &mut TestAppContext) {
    let mut t = with_formulas("```mermaid\na\nb\n```\n\ndopo", cx);
    let closed = {
        let after = t.position("dopo");
        t.place(after).top()
    };
    t.input(|v, _, cx| v.set_split_diagrams(true, cx));
    t.settle();
    let after = t.position("dopo");
    let split = t.place(after).top();
    assert!(split > closed + px(40.), "{closed:?} {split:?}");
    // While it is wrong, or is being drawn, the last drawing stays.
    t.select(Selection::cursor(1)).write("!");
    assert_eq!(t.place(after + 1).top(), split);
    t.settle();
    assert_eq!(t.place(after + 1).top(), split);
    t.keys("backspace").settle();
    assert_eq!(t.place(after).top(), split);
}

#[gpui::test]
fn a_text_fills_the_selected_cells(cx: &mut TestAppContext) {
    let table = "| a | b |\n| --- | --- |\n| c | d |\n| e | f |";
    let mut fill = |text: &str| {
        let mut t = open(table, cx);
        let from = t.position("a") - 2;
        let to = t.position("f") - 2;
        t.select(Selection::Cells {
            anchor: from,
            head: to,
        });
        let rich = crate::clipboard::Rich {
            text: text.into(),
            ..Default::default()
        };
        t.input(|v, w, cx| v.paste_rich(&rich, crate::view::Origin::Elsewhere, w, cx));
        let markdown = t.markdown();
        markdown
            .replace(' ', "")
            .replace("|-----|-----|\n", "")
            .replace("|---|---|\n", "")
    };
    assert_eq!(fill("1\t2\r\n3\t4\r\n5\t6\r\n"), "|1|2|\n|3|4|\n|5|6|");
    // An empty line is an empty row, and a short text is repeated.
    assert_eq!(fill("1\n\n3\n"), "|1|1|\n|||\n|3|3|");
}

#[gpui::test]
fn who_can_go_out_of_a_block_is_told(cx: &mut TestAppContext) {
    let mut t = open("> uno\n\n> [!info]\n> due\n\ntre", cx);
    t.input(|v, _, _| {
        v.set_hints(crate::Hints {
            document: "scrivi".into(),
            callout: "fuori dal riquadro".into(),
            quote: "fuori dalla citazione".into(),
        })
    });
    let hint = |t: &mut Test| t.input(|v, _, _| v.hint().map(|hint| hint.to_string()));
    assert_eq!(hint(&mut t), None);
    let end = t.position("uno") + 3;
    t.select(Selection::cursor(end)).keys("enter");
    assert_eq!(hint(&mut t).as_deref(), Some("fuori dalla citazione"));
    t.write("x");
    assert_eq!(hint(&mut t), None);
    let end = t.position("due") + 3;
    t.select(Selection::cursor(end)).keys("enter");
    assert_eq!(hint(&mut t).as_deref(), Some("fuori dal riquadro"));
    t.keys("enter");
    assert_eq!(hint(&mut t), None);
    // And who has nothing yet, where to begin.
    t.keys("cmd-a backspace");
    assert_eq!(hint(&mut t).as_deref(), Some("scrivi"));
    t.write("x");
    assert_eq!(hint(&mut t), None);
}

impl Test<'_> {
    /// Takes what is at a position, and leaves it at another one.
    fn carry(&mut self, from: usize, to: usize, modifiers: Modifiers) -> &mut Self {
        let (from, to) = (self.place(from).center(), self.place(to).center());
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, modifiers);
        self.cx
            .simulate_mouse_move(to, MouseButton::Left, modifiers);
        self.cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
        self.cx.run_until_parked();
        self
    }
}

#[gpui::test]
fn the_selected_text_goes_where_the_mouse_takes_it(cx: &mut TestAppContext) {
    let mut t = open("uno **due** tre\n\nquattro", cx);
    let (from, to) = (t.position("due"), t.position("tre"));
    let end = t.position("quattro") + 7;
    t.select(Selection::Text {
        anchor: from,
        head: to,
    });
    t.carry(from + 1, end, Modifiers::default());
    assert_eq!(t.markdown(), "uno tre\n\nquattro**due**");
    assert_eq!(t.selected(), "due ", "it is still selected");
    t.keys("cmd-z");
    assert_eq!(
        t.markdown(),
        "uno **due** tre\n\nquattro",
        "one thing to undo"
    );
    // With Option, a copy.
    t.select(Selection::Text {
        anchor: from,
        head: to,
    });
    t.carry(
        from + 1,
        end,
        Modifiers {
            alt: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Modifiers::default()
        },
    );
    assert_eq!(t.markdown(), "uno **due** tre\n\nquattro**due**");
    // Inside of itself it stays, and a click only puts the cursor.
    t.keys("cmd-z").select(Selection::Text {
        anchor: from,
        head: to,
    });
    t.carry(from + 1, from + 2, Modifiers::default());
    assert_eq!(t.markdown(), "uno **due** tre\n\nquattro");
    let middle = t.place(from + 1).center();
    t.click(middle, Modifiers::default());
    assert_eq!(t.selection(), Selection::cursor(from + 1));
}

#[gpui::test]
fn the_selected_code_goes_where_the_mouse_takes_it(cx: &mut TestAppContext) {
    let mut t = code("uno\ndue\ntre", "rs", cx);
    let text = |t: &mut Test| {
        t.view.read_with(t.cx, |v, _| {
            lettera_doc::plain::text(v.editor().state().doc().content())
        })
    };
    let (from, to, end) = (t.position("no"), t.position("ue"), t.position("tre") + 3);
    t.select(Selection::Text {
        anchor: from,
        head: to,
    });
    t.carry(from + 1, end, Modifiers::default());
    assert_eq!(text(&mut t), "uue\ntreno\nd");
    t.keys("cmd-z");
    assert_eq!(text(&mut t), "uno\ndue\ntre");
}

#[gpui::test]
fn the_columns_are_side_by_side(cx: &mut TestAppContext) {
    let row = "::: layout-row\n::: layout-column {width=\"30%\"}\nuno\n:::\n\n::: layout-column {width=\"70%\"}\ndue\n:::\n:::";
    let mut t = open(row, cx);
    let (one, two) = (t.position("uno"), t.position("due"));
    let (one, two) = (t.place(one), t.place(two));
    assert_eq!(one.top(), two.top());
    // Three tenths of what the space between them leaves.
    let style = Style::default();
    let gap = style.size * 1.333;
    let expected = (style.measure - gap) * 0.3 + gap;
    assert!((two.left() - one.left() - expected).abs() < px(1.));
}

#[gpui::test]
fn the_colors_of_our_own_text_stay(cx: &mut TestAppContext) {
    let mut t = open("prima dopo", cx);
    let is_red = |t: &mut Test, at: usize| {
        t.view.read_with(t.cx, |v, _| {
            let node = v.editor().state().doc().node_at(at).unwrap();
            let marks = node.marks().iter();
            marks
                .into_iter()
                .any(|m| m.kind() == &lettera_model::MarkType::TextStyle)
        })
    };
    let mut red = lettera_model::Attrs::new();
    red.insert("color", lettera_model::Value::String("#ff0000".into()));
    let kind = lettera_model::MarkType::TextStyle;
    t.select(Selection::Text { anchor: 1, head: 6 });
    t.input(|v, window, cx| {
        v.run(window, cx, |tr| {
            lettera_doc::commands::set_mark(tr, &kind, &red)
        })
    });
    assert!(is_red(&mut t, 1));
    t.keys("cmd-c right cmd-down cmd-v");
    let end = t.position("dopo") + 5;
    assert!(is_red(&mut t, end), "{}", t.markdown());
}

#[gpui::test]
fn a_document_is_measured_with_another_look(cx: &mut TestAppContext) {
    let test = open("uno\n\ndue parole", cx);
    test.view.update_in(test.cx, |view, window, _| {
        let style = |size: f32| Style {
            size: px(size),
            line_height: 1.5,
            paragraph_gap: 1.,
            ..Style::default()
        };
        // Two lines, and the space between them.
        assert_eq!(view.height_with(&style(20.), px(1000.), window), px(80.));
        assert_eq!(view.height_with(&style(10.), px(1000.), window), px(40.));
        assert!(view.height_with(&style(20.), px(60.), window) > px(80.));
        let doc = view.editor().state().doc().clone();
        assert_eq!(
            EditorView::height(&doc, &style(20.), px(1000.), window),
            px(80.)
        );
    });
}

/// Where the blocks end in the app of today, that a browser draws, with the same text and width.
#[gpui::test]
fn the_blocks_are_where_they_were(cx: &mut TestAppContext) {
    let blocks = [
        ("# Titolo", 41.6),
        ("Un paragrafo.\\\nDue righe.", 117.),
        ("Un secondo.", 158.7),
        ("## Titolo", 223.1),
        ("Testo", 264.7),
        ("### Titolo", 316.7),
        ("Testo", 354.4),
        ("#### Titolo", 414.4),
        ("Testo", 452.1),
        ("##### Titolo", 499.1),
        ("Testo", 536.8),
        ("###### Titolo", 581.1),
        ("Testo", 618.8),
        ("- uno\n- due\n  - tre\n  - quattro\n- cinque", 803.2),
        ("Testo", 844.9),
        ("1. uno\n2. due", 920.3),
        ("- [ ] uno\n- [x] due", 995.7),
        ("> Uno\n>\n> Due", 1097.),
        ("Testo", 1156.7),
        ("```js\nuno\ndue\n```", 1259.5),
        ("---", 1292.5),
        ("| a | b |\n| --- | --- |\n| c | d |\n| e | f |", 1445.7),
        ("Testo", 1499.4),
        ("> [!NOTE]\n> Uno", 1585.),
        ("Testo", 1639.),
    ];
    let style = Style {
        line_height: 1.65,
        ..Style::default()
    };
    let mut text = String::new();
    let mut wrong = Vec::new();
    let mut before = (0., 0.);
    for (block, bottom) in blocks {
        text += block;
        text += "\n\n";
        let test = open(&text, cx);
        let height = test.view.update_in(test.cx, |view, window, _| {
            view.height_with(&style, px(677.4), window)
        });
        let now = (bottom, f32::from(height));
        let (want, is) = (now.0 - before.0, now.1 - before.1);
        // Each line is on a whole pixel, and a table does not have a double edge.
        let edge = if block.starts_with('|') { 2. } else { 0. };
        if (want - edge - is).abs() > 1.3 {
            wrong.push((block, want, is));
        }
        before = now;
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[gpui::test]
fn a_heading_grows_with_the_text(cx: &mut TestAppContext) {
    let test = open("## Titolo", cx);
    test.view.update_in(test.cx, |view, window, _| {
        let height = |size: f32| {
            let style = Style {
                size: px(size),
                ..Style::default()
            };
            view.height_with(&style, px(1000.), window)
        };
        assert_eq!((height(18.), height(36.)), (px(32.5), px(65.)));
    });
}

#[gpui::test]
fn the_edges_of_a_picture_make_it_wider(cx: &mut TestAppContext) {
    let mut t = open("prima\n\n![Un gatto](gatto.png)\n\ndopo", cx);
    let name = Name::Picture("gatto.png".into());
    let own = Extent {
        size: gpui::size(px(200.), px(100.)),
        baseline: px(100.),
    };
    t.input(|v, _, cx| v.picture_loaded(&name, Ok(own), cx));
    let pos = t.position("dopo") - 2;
    t.input(|v, w, cx| v.select(Selection::Node(pos), w, cx));
    t.cx.run_until_parked();
    let measure = Style::default().measure;
    let (edge, share) = t.view.read_with(t.cx, |v, _| {
        let (bounds, _) = v.placed_picture(pos).unwrap();
        let edge = gpui::point(bounds.right(), bounds.center().y);
        (edge, v.selected_picture().unwrap().2)
    });
    let wide = (200. / measure.as_f32() * 100.).round();
    assert_eq!(share, Some(f64::from(wide)));
    let left = gpui::MouseButton::Left;
    t.cx.simulate_mouse_down(edge, left, Default::default());
    // Both edges go: 30 on one side are 60 in all.
    let to = edge + gpui::point(px(30.), px(0.));
    t.cx.simulate_mouse_move(to, left, Default::default());
    assert!(!t.markdown().contains("width"), "not before the end");
    t.cx.simulate_mouse_up(to, left, Default::default());
    let wide = (260. / measure.as_f32() * 100.).round();
    assert!(
        t.markdown().contains(&format!("\"width\":{wide}")),
        "{}",
        t.markdown()
    );
    // It is still the one that is selected, and it is one thing to undo.
    let still = t
        .view
        .read_with(t.cx, |v, _| v.selected_picture().unwrap().2);
    assert_eq!(still, Some(f64::from(wide)));
    t.input(|v, w, cx| v.change(w, cx, |editor, _| editor.undo(0)));
    assert!(!t.markdown().contains("width"), "{}", t.markdown());
    // What shows that the edge can be taken is inside: it can be taken there too, and not further in.
    for (inside, takes) in [(10., true), (30., false)] {
        let from = edge - gpui::point(px(inside), px(0.));
        t.cx.simulate_mouse_down(from, left, Default::default());
        t.cx.simulate_mouse_move(
            from + gpui::point(px(30.), px(0.)),
            left,
            Default::default(),
        );
        t.cx.simulate_mouse_up(
            from + gpui::point(px(30.), px(0.)),
            left,
            Default::default(),
        );
        assert_eq!(t.markdown().contains("width"), takes, "{inside}");
        if takes {
            t.input(|v, w, cx| v.change(w, cx, |editor, _| editor.undo(0)));
        }
    }
}

#[gpui::test]
fn a_block_is_moved_by_its_grip(cx: &mut TestAppContext) {
    let mut t = open("uno\n\n## due\n\n> tre\n> \n> quattro\n\ncinque", cx);
    let grip = |t: &mut Test, text: &str| {
        let at = t.position(text);
        let at = t.place(at).center();
        t.cx.simulate_mouse_move(at, None, Modifiers::default());
        t.cx.run_until_parked();
        t.view.read_with(t.cx, |v, _| v.grip_center())
    };
    assert_eq!(grip(&mut t, "due"), None, "only for who wants them");
    t.input(|v, _, cx| v.set_grips(Some(|_, _, _, _, _| {}), cx));
    let from = grip(&mut t, "due").unwrap();
    let place = t.position("due");
    let text = t.place(place);
    assert!(from.x < text.left() && (from.y - text.center().y).abs() < px(6.));
    // The cursor goes with the block.
    t.select(Selection::cursor(place + 1));
    let end = t.position("cinque");
    let end = t.place(end).bottom_left();
    let none = Modifiers::default();
    t.cx.simulate_mouse_down(from, MouseButton::Left, none);
    t.cx.simulate_mouse_move(end, MouseButton::Left, none);
    t.cx.run_until_parked();
    t.cx.simulate_mouse_up(end, MouseButton::Left, none);
    t.cx.run_until_parked();
    assert_eq!(
        t.markdown(),
        "uno\n\n> tre\n> \n> quattro\n\ncinque\n\n## due"
    );
    let place = t.position("due");
    assert_eq!(t.selection(), Selection::cursor(place + 1));
    t.keys("cmd-z");
    assert_eq!(
        t.markdown(),
        "uno\n\n## due\n\n> tre\n> \n> quattro\n\ncinque",
        "one thing to undo"
    );

    // Escape leaves it where it was.
    let from = grip(&mut t, "due").unwrap();
    t.cx.simulate_mouse_down(from, MouseButton::Left, none);
    t.cx.simulate_mouse_move(end, MouseButton::Left, none);
    t.keys("escape");
    t.cx.simulate_mouse_up(end, MouseButton::Left, none);
    assert_eq!(
        t.markdown(),
        "uno\n\n## due\n\n> tre\n> \n> quattro\n\ncinque"
    );
}

#[gpui::test]
fn the_keys_move_the_block_of_the_cursor(cx: &mut TestAppContext) {
    let mut t = open("uno\n\n> due\n> \n> tre\n\nquattro", cx);
    let at = t.position("tre");
    t.select(Selection::cursor(at + 2)).keys("cmd-alt-up");
    assert_eq!(t.markdown(), "> due\n> \n> tre\n\nuno\n\nquattro");
    let at = t.position("tre");
    assert_eq!(t.selection(), Selection::cursor(at + 2));
    t.keys("cmd-alt-up");
    assert_eq!(
        t.markdown(),
        "> due\n> \n> tre\n\nuno\n\nquattro",
        "it is the first"
    );
    t.keys("cmd-alt-down cmd-alt-down cmd-alt-down");
    assert_eq!(t.markdown(), "uno\n\nquattro\n\n> due\n> \n> tre");
}

/// The space is before and after the highlighted words, and not where their look changes.
#[gpui::test]
fn a_highlight_goes_a_little_beyond_its_text(cx: &mut TestAppContext) {
    let mut end = |source: &str| {
        let mut test = open(source, cx);
        let size = test.input(|v, _, _| v.editor().state().doc().content().size());
        test.place(size - 1).left() - test.place(1).left()
    };
    let (plain, lit) = (end("a uno due b"), end("a ==uno due== b"));
    let more = Style::default().size * 0.2;
    assert!((lit - plain - more).abs() < px(0.5), "{plain} {lit}");
    let (plain, lit) = (end("a uno **due** b"), end("a ==uno **due**== b"));
    assert!((lit - plain - more).abs() < px(0.5), "{plain} {lit}");
}

#[gpui::test]
fn a_click_on_the_number_of_a_note_goes_to_the_note_and_back(cx: &mut TestAppContext) {
    let far = "riga\n\n".repeat(80);
    let mut t = open(&format!("prima[^1] dopo\n\n{far}[^1]: La nota."), cx);
    let before = t
        .view
        .read_with(t.cx, |v, _| v.editor().state().selection());
    let shown = |t: &mut Test| t.view.read_with(t.cx, |v, _| v.shown().0);
    let citation = t.position("prima") + 5;
    let (from, to) = (t.place(citation), t.place(citation + 1));
    let on_it = point((from.left() + to.left()) / 2., from.center().y);
    t.click(on_it, Modifiers::default());
    assert!(shown(&mut t) > 40, "the note is on the screen");
    let after = t
        .view
        .read_with(t.cx, |v, _| v.editor().state().selection());
    assert_eq!(before, after, "the cursor stays where it was");
    let note = t.position("La nota");
    let text = t.place(note);
    let view = t.view.read_with(t.cx, |v, _| v.shown().1);
    assert!(view.contains(&text.origin));
    // The number is before the text, and it is not text.
    t.click(
        point(text.left() - px(10.), text.center().y),
        Modifiers::default(),
    );
    assert_eq!(shown(&mut t), 0);
    assert_eq!(
        before,
        t.view
            .read_with(t.cx, |v, _| v.editor().state().selection())
    );
    // The light goes away by itself.
    assert!(t.view.read_with(t.cx, |v, _| v.is_flashing()));
    for _ in 0..70 {
        t.cx.executor().advance_clock(Duration::from_millis(33));
        t.cx.run_until_parked();
    }
    assert!(t.view.read_with(t.cx, |v, _| !v.is_flashing()));
}

#[gpui::test]
fn a_picture_that_cannot_be_shown_takes_little_room(cx: &mut TestAppContext) {
    let mut t = open("prima\n\n![Un gatto](gatto.png)\n\ndopo", cx);
    let (before, after) = (t.position("prima"), t.position("dopo"));
    t.input(|v, _, cx| v.set_pictures(Rc::new(|_| None), cx));
    t.cx.run_until_parked();
    let room = t.place(after).top() - t.place(before).top();
    assert!(room > px(120.) && room < px(220.), "{room:?}");
}

#[gpui::test]
fn a_block_of_code_has_a_button_that_copies_it(cx: &mut TestAppContext) {
    let mut t = open("prima\n\n```\nlet uno = 1;\nlet due = 2;\n```", cx);
    let inside = t.position("let uno");
    let line = t.place(inside);
    let code = t.view.read_with(t.cx, |v, _| v.code_places());
    let button = point(code[0].right() - px(20.), code[0].top() + px(20.));
    assert!(code[0].contains(&line.origin));
    let before = t
        .view
        .read_with(t.cx, |v, _| v.editor().state().selection());
    t.cx.simulate_mouse_move(button, None, Modifiers::default());
    t.click(button, Modifiers::default());
    let copied = t.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("let uno = 1;\nlet due = 2;"));
    let after = t
        .view
        .read_with(t.cx, |v, _| v.editor().state().selection());
    assert_eq!(before, after, "the cursor stays where it was");
}
