//! The oracle of the state, the commands and the history of `lettera-doc`: does again what the
//! editor of the app did (`scripts/oracolo/stato.run.ts`), and compares the answer of each
//! command, the document, the selection, the marks for the next text and what can be undone.

use lettera_doc::commands::{self as c, Done};
use lettera_doc::{Bias, Editor, Error, Key, Recording, Selection, State, Transaction, Typing};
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
        "turnInto" => c::turn_into(tr, block_type(op)?),
        "toggleCallout" => c::toggle_callout(tr, text),
        "setCalloutType" => c::set_callout_type(tr, text),
        "insertPlainText" => c::insert_plain_text(tr, text),
        "duplicateSelection" => c::duplicate_selection(tr),
        "insertBlocks" => {
            let (from, to) = (number(op, "from")?, number(op, "to")?);
            c::insert_blocks(tr, from, to, &slice(&op["slice"])?.content, text)
        }
        "pasteCells" => c::paste_cells(tr, &slice(&op["slice"])?),
        other => return Err(format!("unknown operation {other}")),
    })
}

fn block_type(op: &Value) -> Result<c::BlockType, Failure> {
    Ok(match op["kind"].as_str().unwrap_or_default() {
        "paragraph" => c::BlockType::Paragraph,
        "heading" => c::BlockType::Heading(op["level"].as_u64().ok_or("no level")? as u8),
        "bulletList" => c::BlockType::BulletList,
        "orderedList" => c::BlockType::OrderedList,
        "taskList" => c::BlockType::TaskList,
        "blockquote" => c::BlockType::Blockquote,
        "codeBlock" => c::BlockType::CodeBlock,
        other => return Err(format!("unknown block {other}")),
    })
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        "Mod-Enter" => Key::ModEnter,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Tab" => Key::Tab,
        "Shift-Tab" => Key::ShiftTab,
        _ => return None,
    })
}

/// Replays one case. The error says at which operation the two sides differ.
pub fn check(case: &Value) -> Result<usize, Failure> {
    let mut editor = Editor::new(State::new(node(&case["doc"])?));
    editor.typing = Typing {
        typography: case["typography"] == json!(true),
        close_brackets: case["brackets"] == json!(true),
    };
    let ops = case["ops"].as_array().ok_or("no operations")?;
    for (i, step) in ops.iter().enumerate() {
        let (op, out) = (&step["op"], &step["out"]);
        if op["select"].is_object() {
            editor.select(selection(&op["select"])?).map_err(failure)?;
        }
        check_one(&mut editor, op, out).map_err(|e| {
            let doc = node_json(editor.state().doc()).unwrap_or_default();
            let selection = selection_json(editor.state().selection());
            format!("operation {i}: {op}\n  {e}\n  selection: {selection}\n  doc: {doc}")
        })?;
    }
    Ok(ops.len())
}

fn check_one(editor: &mut Editor, op: &Value, out: &Value) -> Result<(), Failure> {
    let time = op["time"].as_u64().ok_or("no time")?;
    let text = |name: &str| op[name].as_str().unwrap_or_default();
    let mut after = editor.clone();
    let answer: Done = match text("op") {
        "undo" => after.undo(time),
        "redo" => after.redo(time),
        "closeGroup" => {
            after.close_group();
            Ok(true)
        }
        "type" => after.type_text(text("text"), time).map(|()| true),
        "key" => match key(text("name")) {
            Some(key) => after.press(key, time),
            None => return Err(format!("unknown key {}", text("name"))),
        },
        "elsewhere" => {
            let mut tr = after.state().transaction();
            let (from, to) = (number(op, "from")?, number(op, "to")?);
            let done = tr.delete(from, to);
            done.and_then(|()| after.apply(&tr, Recording::Skip, time))
                .map(|()| true)
        }
        _ => {
            let mut broken = None;
            let done = after.run(time, |tr| match operate(tr, op) {
                Ok(done) => done,
                Err(e) => {
                    broken = Some(e);
                    Ok(false)
                }
            });
            if let Some(e) = broken {
                return Err(e);
            }
            done
        }
    };
    // The editor of today failed, or left an invalid document: ours has to be valid all the same.
    let broken = out["broken"] == json!(true);
    let answer = match answer {
        Err(_) if broken => return Ok(()),
        Err(e) => return Err(format!("Rust refuses: {e}\n    ts: {out}")),
        Ok(answer) => answer,
    };
    let state = after.state();
    if let Err(e) = lettera_model::validate(&state.doc().to_model()) {
        return Err(format!("{e}: {}", node_json(state.doc())?));
    }
    state.selection().ends(state.doc()).map_err(failure)?;
    if broken {
        return Ok(());
    }
    // The editor of today recorded something useless on the way: only the document counts.
    if out["loose"] == json!(true) {
        let expected = node_json(&node(&out["doc"])?)?;
        return same("document", &node_json(state.doc())?, &expected);
    }
    same("answer", &json!(answer), &out["answer"])?;
    if !answer {
        if state != editor.state() {
            return Err("it answers no, but changed something".to_owned());
        }
        return Ok(());
    }
    let expected = node_json(&node(&out["doc"])?)?;
    same("document", &node_json(state.doc())?, &expected)?;
    let selection = selection_json(state.selection());
    same("selection", &selection, &out["selection"])?;
    same("marks", &marks_json(state)?, &out["marks"])?;
    let history = after.history();
    let depths = json!([history.undo_depth(), history.redo_depth()]);
    same("history", &depths, &out["depths"])?;
    if op["back"] != json!(true) {
        *editor = after;
    }
    Ok(())
}
