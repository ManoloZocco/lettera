//! The oracle of the state, the commands and the history of `lettera-doc`: does again what the
//! editor of the app did (`scripts/oracolo/stato.run.ts`), and compares the answer of each
//! command, the document, the selection, the marks for the next text and what can be undone.

use lettera_doc::commands::{self as c, keys, Done};
use lettera_doc::{Bias, Error, History, Node, Recording, Selection, State, Transaction};
use serde_json::{json, Value};

use crate::doc_oracle::{
    attrs, definition, failure, mark, mark_json, markup, node, node_json, number, same, slice,
    Failure,
};

fn selection(v: &Value) -> Result<Selection, Failure> {
    Ok(match v["type"].as_str() {
        Some("text") => Selection::Text {
            anchor: number(v, "anchor")?,
            head: number(v, "head")?,
        },
        Some("node") => Selection::Node(number(v, "anchor")?),
        Some("cell") => Selection::Cells {
            anchor: number(v, "anchor")?,
            head: number(v, "head")?,
        },
        Some("all") => Selection::All,
        _ => return Err(format!("unknown selection {v}")),
    })
}

fn selection_json(selection: Selection) -> Value {
    match selection {
        Selection::Text { anchor, head } => {
            json!({ "type": "text", "anchor": anchor, "head": head })
        }
        Selection::Node(pos) => json!({ "type": "node", "anchor": pos }),
        Selection::Cells { anchor, head } => {
            json!({ "type": "cell", "anchor": anchor, "head": head })
        }
        Selection::All => json!({ "type": "all" }),
    }
}

fn marks_json(state: &State) -> Result<Value, Failure> {
    let marks = state.stored_marks();
    let marks = marks.map(|m| m.iter().map(mark_json).collect::<Result<Vec<_>, _>>());
    Ok(json!(marks.transpose()?))
}

/// Does an operation on a transaction. The outer error is a broken case.
fn operate(tr: &mut Transaction, op: &Value) -> Result<Done, Failure> {
    let yes = |r: Result<(), Error>| r.map(|()| true);
    let text = op["text"].as_str().unwrap_or_default();
    let attrs = attrs(&op["attrs"])?.unwrap_or_default();
    let name = op["op"].as_str().unwrap_or_default();
    Ok(match name {
        "key" => match op["name"].as_str().unwrap_or_default() {
            "Enter" => keys::enter(tr),
            "Mod-Enter" => keys::mod_enter(tr),
            "Backspace" => keys::backspace(tr),
            "Delete" => keys::delete(tr),
            "Tab" => keys::tab(tr),
            "Shift-Tab" => keys::shift_tab(tr),
            other => return Err(format!("unknown key {other}")),
        },
        "deleteSelection" => c::delete_selection(tr),
        "joinBackward" => c::join_backward(tr),
        "joinForward" => c::join_forward(tr),
        "joinTextblockBackward" => c::join_textblock_backward(tr),
        "joinTextblockForward" => c::join_textblock_forward(tr),
        "selectNodeBackward" => c::select_node_backward(tr),
        "selectNodeForward" => c::select_node_forward(tr),
        "selectParentNode" => c::select_parent_node(tr),
        "selectTextblockStart" => c::select_textblock_start(tr),
        "selectTextblockEnd" => c::select_textblock_end(tr),
        "selectAll" => c::select_all(tr),
        "liftEmptyBlock" => c::lift_empty_block(tr),
        "newlineInCode" => c::newline_in_code(tr),
        "exitCode" => c::exit_code(tr),
        "createParagraphNear" => c::create_paragraph_near(tr),
        "splitBlock" => c::split_block(tr),
        "clearNodes" => c::clear_nodes(tr),
        "deleteCurrentNode" => c::delete_current_node(tr),
        "unsetAllMarks" => c::unset_all_marks(tr),
        "exitBlock" => c::exit_block(tr),
        "lift" => c::lift(tr),
        "insertText" => yes(tr.insert_text(text)),
        "insertTextAt" => yes(tr.insert_text_at(text, number(op, "from")?, number(op, "to")?)),
        "replaceSelection" => yes(tr.replace_selection(&slice(&op["slice"])?)),
        "replaceSelectionWith" => {
            yes(tr.replace_selection_with(node(&op["node"])?, op["inherit"] == json!(true)))
        }
        "toggleMark" | "setMark" | "unsetMark" | "extendMarkRange" => {
            let attrs = crate::doc_oracle::attrs(&op["mark"]["attrs"])?.unwrap_or_default();
            let kind = mark(&op["mark"])?.kind().clone();
            match name {
                "toggleMark" => c::toggle_mark(tr, &kind, &attrs),
                "setMark" => c::set_mark(tr, &kind, &attrs),
                "unsetMark" => c::unset_mark(tr, &kind),
                _ => c::extend_mark_range(tr, &kind),
            }
        }
        "setNode" => c::set_node(tr, definition(&op["type"])?, &attrs),
        "toggleNode" => c::toggle_node(tr, definition(&op["type"])?, &attrs),
        "wrapIn" => c::wrap_in(tr, &markup(op)?),
        "toggleWrap" => c::toggle_wrap(tr, &markup(op)?),
        "updateAttributes" => c::update_attributes(tr, definition(&op["type"])?, &attrs),
        "toggleList" => c::toggle_list(tr, &markup(op)?, definition(&op["item"])?),
        "wrapInList" => c::wrap_in_list(tr, &markup(op)?),
        "splitListItem" => c::split_list_item(tr, definition(&op["item"])?),
        "liftListItem" => c::lift_list_item(tr, &definition(&op["item"])?.kind),
        "sinkListItem" => c::sink_list_item(tr, &definition(&op["item"])?.kind),
        "insertTable" => {
            let header = op["withHeaderRow"] == json!(true);
            c::insert_table(tr, number(op, "rows")?, number(op, "cols")?, header)
        }
        "addColumnBefore" => c::add_column(tr, Bias::Before),
        "addColumnAfter" => c::add_column(tr, Bias::After),
        "deleteColumn" => c::delete_column(tr),
        "addRowBefore" => c::add_row(tr, Bias::Before),
        "addRowAfter" => c::add_row(tr, Bias::After),
        "deleteRow" => c::delete_row(tr),
        "deleteTable" => c::delete_table(tr),
        "mergeCells" => c::merge_cells(tr),
        "splitCell" => c::split_cell(tr),
        "mergeOrSplit" => c::merge_or_split(tr),
        "toggleHeaderRow" => c::toggle_header(tr, c::Header::Row),
        "toggleHeaderColumn" => c::toggle_header(tr, c::Header::Column),
        "toggleHeaderCell" => c::toggle_header(tr, c::Header::Cells),
        "goToNextCell" => c::go_to_cell(tr, Bias::After),
        "goToPreviousCell" => c::go_to_cell(tr, Bias::Before),
        "setCellAttribute" => {
            let name = op["name"].as_str().unwrap_or_default();
            let value = match op["value"].as_str() {
                Some(text) => lettera_model::Value::String(text.to_owned()),
                None => lettera_model::Value::Null,
            };
            c::set_cell_attribute(tr, name, &value)
        }
        "pasteCells" => c::paste_cells(tr, &slice(&op["slice"])?),
        "elsewhere" => yes(tr.delete(number(op, "from")?, number(op, "to")?)),
        other => return Err(format!("unknown operation {other}")),
    })
}

/// The state after the editor corrected what it does by itself, and how.
fn settled(state: &State, before: &Node) -> Result<(State, Transaction), Error> {
    let mut tr = state.transaction();
    tr.settle(before)?;
    Ok((state.apply(&tr), tr))
}

/// Replays one case. The error says at which operation the two sides differ.
pub fn check(case: &Value) -> Result<usize, Failure> {
    let mut state = State::new(node(&case["doc"])?);
    let mut history = History::new();
    let ops = case["ops"].as_array().ok_or("no operations")?;
    for (i, step) in ops.iter().enumerate() {
        let (op, out) = (&step["op"], &step["out"]);
        if op["select"].is_object() {
            let selection = selection(&op["select"])?;
            state = state.with_selection(selection).map_err(failure)?;
            state = settled(&state, state.doc()).map_err(failure)?.0;
        }
        check_one(&mut state, &mut history, op, out).map_err(|e| {
            let doc = node_json(state.doc()).unwrap_or_default();
            let selection = selection_json(state.selection());
            format!("operation {i}: {op}\n  {e}\n  selection: {selection}\n  doc: {doc}")
        })?;
    }
    Ok(ops.len())
}

fn check_one(
    state: &mut State,
    history: &mut History,
    op: &Value,
    out: &Value,
) -> Result<(), Failure> {
    let mut after_history = history.clone();
    let time = op["time"].as_u64().ok_or("no time")?;
    let name = op["op"].as_str().unwrap_or_default();
    let mut tr = state.transaction();
    let answer: Done = match name {
        "undo" | "redo" => {
            let done = if name == "undo" {
                after_history.undo(state)
            } else {
                after_history.redo(state)
            };
            done.map(|done| done.map(|done| tr = done).is_some())
        }
        "closeGroup" => {
            after_history.close_group();
            Ok(true)
        }
        _ => operate(&mut tr, op)?.and_then(|done| {
            let how = if name == "elsewhere" {
                Recording::Skip
            } else {
                Recording::Normal
            };
            if done {
                after_history.record(state, &tr, how, time, None)?;
            }
            Ok(done)
        }),
    };
    let mut after = state.apply(&tr);
    // Only if the command did something: otherwise nothing changes.
    if let Ok(true) = answer {
        let (state, fixes) = settled(&after, state.doc()).map_err(failure)?;
        // What corrects a change made elsewhere is not undone either.
        let how = match name {
            "elsewhere" => Recording::Skip,
            _ => Recording::Continue,
        };
        let recorded = after_history.record(&after, &fixes, how, time, None);
        recorded.map_err(failure)?;
        after = state;
    }
    // The editor of today failed, or left an invalid document: ours has to be valid all the same.
    let broken = out["broken"] == json!(true);
    let answer = match answer {
        Err(_) if broken => return Ok(()),
        Err(e) => return Err(format!("Rust refuses: {e}\n    ts: {out}")),
        Ok(answer) => answer,
    };
    if let Err(e) = lettera_model::validate(&after.doc().to_model()) {
        return Err(format!("{e}: {}", node_json(after.doc())?));
    }
    after.selection().ends(after.doc()).map_err(failure)?;
    if broken {
        return Ok(());
    }
    // The editor of today recorded something useless on the way: only the document counts.
    if out["loose"] == json!(true) {
        let expected = node_json(&node(&out["doc"])?)?;
        return same("document", &node_json(after.doc())?, &expected);
    }
    same("answer", &json!(answer), &out["answer"])?;
    if !answer {
        if after != *state {
            return Err("it answers no, but changed something".to_owned());
        }
        return Ok(());
    }
    let expected = node_json(&node(&out["doc"])?)?;
    same("document", &node_json(after.doc())?, &expected)?;
    let selection = selection_json(after.selection());
    same("selection", &selection, &out["selection"])?;
    same("marks", &marks_json(&after)?, &out["marks"])?;
    let depths = json!([after_history.undo_depth(), after_history.redo_depth()]);
    same("history", &depths, &out["depths"])?;
    if op["back"] != json!(true) {
        *state = after;
        *history = after_history;
    }
    Ok(())
}
