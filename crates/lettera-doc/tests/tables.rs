//! Tables: what the comparison with the editor of the app leaves out because that one gets it
//! wrong, and the actions of the app on an area of cells.
#![allow(clippy::unwrap_used)]

use lettera_doc::commands::{self, keys};
use lettera_doc::{Axis, Bias, History, Node, Recording, Selection, Slice, State, TableMap, Transaction};
use lettera_model::{from_json, NodeType};

/// A document from rows of cells: `ab` is a cell with that text, `ab:2x3` takes two columns and
/// three rows, `#ab` is a header. After the table there is a paragraph.
fn table(rows: &[&str]) -> State {
    let cell = |cell: &str| {
        let (cell, kind) = match cell.strip_prefix('#') {
            Some(cell) => (cell, "tableHeader"),
            None => (cell, "tableCell"),
        };
        let (text, spans) = cell.split_once(':').unwrap_or((cell, "1x1"));
        let (columns, rows) = spans.split_once('x').unwrap();
        let text = match text {
            "_" => String::new(),
            text => format!(r#"{{"type":"text","text":"{text}"}}"#),
        };
        format!(
            r#"{{"type":"{kind}","attrs":{{"colspan":{columns},"rowspan":{rows}}},"content":[{{"type":"paragraph","content":[{text}]}}]}}"#
        )
    };
    let rows: Vec<_> = rows
        .iter()
        .map(|row| {
            let cells: Vec<_> = row.split_whitespace().map(cell).collect();
            format!(r#"{{"type":"tableRow","content":[{}]}}"#, cells.join(","))
        })
        .collect();
    let json = format!(
        r#"{{"type":"doc","content":[{{"type":"table","content":[{}]}},{{"type":"paragraph"}}]}}"#,
        rows.join(",")
    );
    State::new(Node::from_model(&from_json(&json).unwrap()).unwrap())
}

/// The table written as in [`table`].
fn rows(state: &State) -> Vec<String> {
    let table = state.doc().child(0).unwrap();
    assert_eq!(table.kind(), &NodeType::Table);
    let number = |cell: &Node, name| match cell.attrs().get(name) {
        Some(lettera_model::Value::Number(n)) => *n as usize,
        _ => 1,
    };
    let cell = |cell: &Node| {
        let header = cell.kind() == &NodeType::TableHeader;
        let text = Some(cell.text_content()).filter(|t| !t.is_empty());
        let spans = (number(cell, "colspan"), number(cell, "rowspan"));
        format!(
            "{}{}{}",
            if header { "#" } else { "" },
            text.as_deref().unwrap_or("_"),
            match spans {
                (1, 1) => String::new(),
                (columns, rows) => format!(":{columns}x{rows}"),
            }
        )
    };
    let row = |row: &Node| row.content().iter().map(cell).collect::<Vec<_>>().join(" ");
    table.content().iter().map(row).collect()
}

/// The position before the cell at a row and a column.
fn cell(state: &State, row: usize, col: usize) -> usize {
    1 + TableMap::new(state.doc().child(0).unwrap())
        .at(row, col)
        .unwrap()
}

fn select(state: State, anchor: (usize, usize), head: (usize, usize)) -> State {
    let selection = Selection::Cells {
        anchor: cell(&state, anchor.0, anchor.1),
        head: cell(&state, head.0, head.1),
    };
    state.with_selection(selection).unwrap()
}

fn cursor(state: State, row: usize, col: usize) -> State {
    let pos = cell(&state, row, col) + 2;
    state.with_selection(Selection::cursor(pos)).unwrap()
}

/// Runs a command, and corrects what the editor corrects by itself.
fn run(state: &State, command: impl FnOnce(&mut Transaction) -> commands::Done) -> State {
    let mut tr = state.transaction();
    assert!(command(&mut tr).unwrap());
    tr.settle(state).unwrap();
    let after = state.apply(&tr);
    lettera_model::validate(&after.doc().to_model()).unwrap();
    after
}

fn copied(state: &State) -> Slice {
    state.selection().content(state.doc()).unwrap()
}

fn texts(rows: &[&[&str]]) -> Vec<Vec<String>> {
    let row = |row: &&[&str]| row.iter().map(|t| t.to_string()).collect();
    rows.iter().map(row).collect()
}

const THREE: [&str; 3] = ["#H1 #H2 #H3", "alfa beta gamma", "x y z"];

#[test]
fn a_new_table_has_a_header_and_the_cursor_in_its_first_cell() {
    let empty = r#"{"type":"doc","content":[{"type":"paragraph"}]}"#;
    let state = State::new(Node::from_model(&from_json(empty).unwrap()).unwrap());
    let after = run(&state, |tr| commands::insert_table(tr, 2, 3, true));
    assert_eq!(rows(&after), ["#_ #_ #_", "_ _ _"]);
    assert_eq!(after.selection(), Selection::cursor(4));
}

#[test]
fn a_row_added_after_a_merged_cell_keeps_the_columns() {
    // The editor of the app loses count after a cell merged both ways.
    let state = cursor(table(&["#a b:2x3 #c", "#d e", "#f g"]), 1, 0);
    let after = run(&state, |tr| commands::add_row(tr, Bias::After));
    assert_eq!(rows(&after), ["#a b:2x4 #c", "#d e", "#_ _", "#f g"]);
}

#[test]
fn a_row_removed_with_merged_cells_moves_them_down() {
    let state = cursor(table(&["a b:2x2 c", "d e", "f g h i"]), 0, 0);
    let after = run(&state, commands::delete_row);
    assert_eq!(rows(&after), ["d b:2x1 e", "f g h i"]);
}

#[test]
fn deleting_all_the_rows_is_not_deleting_a_row() {
    let state = select(table(&THREE), (0, 0), (2, 0));
    let mut tr = state.transaction();
    assert!(!commands::delete_row(&mut tr).unwrap());
}

#[test]
fn only_the_last_lines_that_are_empty_are_trimmed() {
    let state = cursor(table(&["a b _", "c _ _", "_ _ _", "_ _ _"]), 3, 2);
    let after = run(&state, |tr| commands::trim_table(tr, Axis::Horizontal, 1));
    assert_eq!(rows(&after), ["a b _", "c _ _", "_ _ _"]);
    let after = run(&after, |tr| commands::trim_table(tr, Axis::Horizontal, 9));
    assert_eq!(rows(&after), ["a b _", "c _ _"]);
    let after = run(&after, |tr| commands::trim_table(tr, Axis::Vertical, 9));
    assert_eq!(rows(&after), ["a b", "c _"]);
    assert!(!commands::trim_table(&mut after.transaction(), Axis::Vertical, 9).unwrap());
    let empty = cursor(table(&["_", "_"]), 1, 0);
    assert_eq!(rows(&run(&empty, |tr| commands::trim_table(tr, Axis::Horizontal, 9))), ["_"]);
}

#[test]
fn cells_merge_and_split_again() {
    let state = select(table(&["a b c", "d _ f"]), (0, 0), (1, 1));
    let merged = run(&state, commands::merge_cells);
    assert_eq!(rows(&merged), ["abd:2x2 c", "f"]);
    let split = run(&merged, commands::split_cell);
    assert_eq!(rows(&split), ["abd _ c", "_ _ f"]);
}

#[test]
fn pasted_cells_divide_the_merged_ones_they_touch() {
    let source = select(table(&["1 2", "3 4"]), (0, 0), (1, 1));
    let state = cursor(table(&["a:1x3 b c", "d e", "f g"]), 1, 1);
    let after = run(&state, |tr| commands::paste_cells(tr, &copied(&source)));
    assert_eq!(rows(&after), ["a:1x3 b c", "1 2", "3 4"]);
    let state = select(table(&["a:1x3 b", "d", "f"]), (0, 0), (0, 0));
    let one = select(table(&["1"]), (0, 0), (0, 0));
    let after = run(&state, |tr| commands::paste_cells(tr, &copied(&one)));
    assert_eq!(rows(&after), ["1 b", "1 d", "1 f"]);
}

#[test]
fn a_cell_merged_downwards_is_divided_where_the_paste_starts() {
    let source = select(table(&["1 2 3"]), (0, 0), (0, 2));
    let state = select(table(&["a:2x2 b", "c", "d e f"]), (2, 0), (2, 0));
    let below = run(&state, |tr| commands::paste_cells(tr, &copied(&source)));
    // One cell selected: only what fits in it is pasted.
    assert_eq!(rows(&below), ["a:2x2 b", "c", "1 e f"]);
    let state = cursor(table(&["a b:2x3 c", "d e", "f g"]), 1, 0);
    let after = run(&state, |tr| commands::paste_cells(tr, &copied(&source)));
    assert_eq!(rows(&after), ["a b:2x1 c", "1 2 3 e", "f _:2x1 g"]);
}

#[test]
fn a_tall_cell_is_cut_where_the_selection_ends() {
    let source = select(table(&["1:1x3 2", "3", "4"]), (0, 0), (2, 1));
    let state = select(table(&["a b", "c d", "e f"]), (0, 0), (1, 1));
    let after = run(&state, |tr| commands::paste_cells(tr, &copied(&source)));
    assert_eq!(rows(&after), ["1:1x2 2", "3", "e f"]);
}

#[test]
fn a_table_grows_to_hold_the_pasted_cells() {
    let source = select(table(&["1 2", "3 4"]), (0, 0), (1, 1));
    let state = cursor(table(&["#a", "b"]), 1, 0);
    let after = run(&state, |tr| commands::paste_cells(tr, &copied(&source)));
    assert_eq!(rows(&after), ["#a #_", "1 2", "3 4"]);
}

#[test]
fn a_table_that_lost_a_cell_gets_it_back() {
    let state = table(&["a b", "c d"]);
    let from = cell(&state, 1, 0);
    let after = run(&state, |tr| {
        tr.delete(from, from + 5)?;
        Ok(true)
    });
    assert_eq!(rows(&after), ["a b", "d _"]);
}

#[test]
fn a_huge_table_is_left_alone() {
    let wide = vec!["a:1000x1"; 100].join(" ");
    let state = table(&vec![wide.as_str(); 60]);
    let map = TableMap::new(state.doc().child(0).unwrap());
    assert_eq!((map.width, map.height), (0, 0));
    let state = state.with_selection(Selection::cursor(4)).unwrap();
    let mut tr = state.transaction();
    assert!(!commands::add_row(&mut tr, Bias::After).unwrap());
}

#[test]
fn too_many_cells_are_not_pasted_as_cells() {
    let huge = select(table(&["a:1000x1000 b:1000x1"]), (0, 0), (0, 1000));
    let copied = copied(&huge);
    let state = cursor(table(&["x"]), 0, 0);
    let mut tr = state.transaction();
    assert!(!commands::paste_cells(&mut tr, &copied).unwrap());
    assert!(!tr.doc_changed());
}

#[test]
fn cells_that_go_one_over_the_other_do_no_harm() {
    let rows = ["a b:1x2", "c:2x1", "d"];
    let source = select(table(&["1 2", "3 4"]), (0, 0), (1, 1));
    let source = copied(&source);
    let places = [(0, 0), (0, 1), (1, 0), (2, 0)];
    for a in places {
        for b in places {
            let state = select(table(&rows), a, b);
            for command in [
                commands::merge_cells,
                commands::split_cell,
                commands::delete_row,
                commands::delete_column,
            ] {
                command(&mut state.transaction()).unwrap();
            }
            commands::paste_cells(&mut state.transaction(), &source).unwrap();
        }
    }
}

#[test]
fn tab_goes_to_the_next_cell_and_adds_a_row_after_the_last() {
    let state = cursor(table(&["a b", "c d"]), 0, 1);
    let next = run(&state, keys::tab);
    let start = cell(&next, 1, 0) + 2;
    let selected = Selection::Text {
        anchor: start,
        head: start + 1,
    };
    assert_eq!(next.selection(), selected);
    let state = select(table(&["a b"]), (0, 0), (0, 1));
    let after = run(&state, keys::tab);
    assert_eq!(rows(&after), ["a b", "_ _"]);
    let first = cell(&after, 1, 0) + 2;
    assert_eq!(after.selection(), Selection::cursor(first));
}

#[test]
fn backspace_empties_the_selected_cells_and_deletes_the_table_if_they_are_all() {
    let state = select(table(&THREE), (1, 0), (1, 2));
    let after = run(&state, keys::backspace);
    assert_eq!(rows(&after), ["#H1 #H2 #H3", "_ _ _", "x y z"]);
    // And an empty row goes away, but not a part of it.
    for key in [keys::backspace, keys::delete] {
        assert_eq!(rows(&run(&after, key)), ["#H1 #H2 #H3", "x y z"]);
    }
    let part = select(table(&["a b", "_ _"]), (1, 0), (1, 0));
    assert_eq!(rows(&run(&part, keys::backspace)), ["a b", "_ _"]);
    let state = select(table(&THREE), (0, 0), (2, 2));
    let after = run(&state, keys::backspace);
    assert_eq!(after.doc().child_count(), 1);
}

#[test]
fn emptying_cells_is_undone_at_once_and_does_nothing_on_empty_ones() {
    let state = select(table(&THREE), (1, 0), (1, 2));
    let mut history = History::new();
    let mut tr = state.transaction();
    assert!(commands::delete_cell_selection(&mut tr).unwrap());
    history
        .record(&state, &tr, Recording::Normal, 0, None)
        .unwrap();
    let after = state.apply(&tr);
    let mut again = after.transaction();
    commands::delete_cell_selection(&mut again).unwrap();
    assert!(!again.doc_changed());
    let undo = history.undo(&after).unwrap().unwrap();
    assert_eq!(rows(&after.apply(&undo)), THREE);
}

#[test]
fn a_cell_with_only_a_line_break_or_more_lines_is_emptied() {
    let json = r#"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[
        {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"hardBreak"}]}]},
        {"type":"tableCell","content":[{"type":"paragraph"},{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}
    ]}]}]}"#;
    let state = State::new(Node::from_model(&from_json(json).unwrap()).unwrap());
    let state = select(state, (0, 0), (0, 1));
    let after = run(&state, commands::delete_cell_selection);
    let row = after.doc().child(0).unwrap().child(0).unwrap();
    assert!(row.content().iter().all(|cell| cell.content().size() == 2));
}

#[test]
fn texts_go_each_in_its_cell_even_with_merged_ones() {
    let state = select(table(&THREE), (2, 0), (2, 2));
    let line = texts(&[&["uno uno", "due", "tre"]]);
    let after = run(&state, |tr| commands::set_selected_texts(tr, &line));
    let row = after.doc().child(0).unwrap().child(2).unwrap();
    let cells: Vec<_> = row.content().iter().map(Node::text_content).collect();
    assert_eq!(cells, ["uno uno", "due", "tre"]);

    let wide = select(table(&["unita:2x1", "c d"]), (0, 0), (1, 1));
    let square = texts(&[&["A", "B"], &["C", "D"]]);
    let after = run(&wide, |tr| commands::set_selected_texts(tr, &square));
    assert_eq!(rows(&after), ["A:2x1", "C D"]);

    let tall = select(table(&["unita:1x2 b", "d"]), (0, 0), (1, 1));
    assert_eq!(
        commands::selected_texts(&tall.transaction()).unwrap(),
        Some(texts(&[&["unita", "b"], &["", "d"]]))
    );
    let after = run(&tall, |tr| commands::set_selected_texts(tr, &square));
    assert_eq!(rows(&after), ["A:1x2 B", "D"]);
}

#[test]
fn whole_rows_stay_whole_when_a_column_is_added() {
    let state = select(table(&THREE), (1, 0), (1, 2));
    let after = run(&state, |tr| commands::add_column(tr, Bias::After));
    let head = cell(&after, 1, 3);
    let anchor = cell(&after, 1, 0);
    assert_eq!(after.selection(), Selection::Cells { anchor, head });
}

#[test]
fn a_selected_table_becomes_a_selection_of_its_cells() {
    let state = table(&THREE).with_selection(Selection::Node(0)).unwrap();
    let mut tr = state.transaction();
    tr.settle(&state).unwrap();
    assert_eq!(tr.selection().cells(tr.doc()).len(), 9);
}

#[test]
fn a_copied_row_takes_with_it_those_that_a_merged_cell_ties() {
    let copy = |state: State, axis| {
        let after = run(&state, |tr| commands::duplicate_line(tr, axis));
        rows(&after)
    };
    let state = || cursor(table(&["a b:1x2 c", "d e", "f g h"]), 1, 0);
    assert_eq!(
        copy(state(), Axis::Horizontal),
        ["a b:1x2 c", "d e", "a b:1x2 c", "d e", "f g h"]
    );
    assert_eq!(
        copy(state(), Axis::Vertical),
        ["a a b:1x2 c", "d d e", "f f g h"]
    );
    let merged = || table(&["a b:2x1", "c:1x2 d e", "f g"]);
    assert_eq!(
        copy(cursor(merged(), 1, 1), Axis::Vertical),
        ["a b:2x1 b:2x1", "c:1x2 d e d e", "f g f g"]
    );
    assert_eq!(
        copy(cursor(merged(), 2, 1), Axis::Horizontal),
        ["a b:2x1", "c:1x2 d e", "f g", "c:1x2 d e", "f g"]
    );
    // All that is selected, in its order.
    let two = select(table(&["1 2 3"]), (0, 0), (0, 1));
    assert_eq!(copy(two, Axis::Vertical), ["1 2 1 2 3"]);
}

#[test]
fn a_whole_line_is_selected_also_where_a_merged_cell_ends() {
    let state = cursor(table(&["a b:1x2", "c", "d e"]), 1, 0);
    let row = run(&state, |tr| commands::select_line(tr, Axis::Horizontal));
    assert!(matches!(row.selection(), Selection::Cells { .. }));
    let column = run(&state, |tr| commands::select_line(tr, Axis::Vertical));
    assert_eq!(
        commands::selected_texts(&column.transaction()).unwrap(),
        Some(texts(&[&["a"], &["c"], &["d"]]))
    );
}
