//! The oracle of `lettera-doc`: does again, in Rust, the operations that ProseMirror did
//! (`scripts/oracolo/doc.run.ts`), and compares documents, steps and mapped positions.

use lettera_doc::{
    can_join, can_split, drop_point, find_wrapping, insert_point, join_point, lift_target,
    node_def, Bias, Error, Fragment, Mapping, Mark, MarkFilter, Markup, Node, Slice, Step,
    Transform,
};
use lettera_model::{from_json, to_json, Attrs, MarkType, NodeType};
use serde_json::{json, Value};

/// What went wrong, for a person.
pub type Failure = String;

pub(crate) fn failure(e: impl std::fmt::Display) -> Failure {
    e.to_string()
}

/// A JSON value as a node of the model. The JSON of ProseMirror omits what is empty.
fn model(v: &Value) -> Result<lettera_model::Node, Failure> {
    from_json(&v.to_string()).map_err(failure)
}

/// A node from its ProseMirror JSON.
pub fn node(v: &Value) -> Result<Node, Failure> {
    Node::from_model(&model(v)?).map_err(failure)
}

/// The JSON of a node.
pub fn node_json(node: &Node) -> Result<Value, Failure> {
    serde_json::from_str(&to_json(&node.to_model())).map_err(failure)
}

/// The attributes of a JSON object, or `None` for `null`.
pub fn attrs(v: &Value) -> Result<Option<Attrs>, Failure> {
    if !v.is_object() {
        return Ok(None);
    }
    // Reads them as those of a node: the model does not read loose attributes.
    Ok(Some(model(&json!({ "type": "x", "attrs": v }))?.attrs))
}

/// A mark from its JSON.
pub fn mark(v: &Value) -> Result<Mark, Failure> {
    let kind = MarkType::from_name(v["type"].as_str().unwrap_or_default());
    Mark::new(&kind, &attrs(&v["attrs"])?.unwrap_or_default()).map_err(failure)
}

/// The JSON of a mark.
pub fn mark_json(mark: &Mark) -> Result<Value, Failure> {
    let text = Node::new_text("x", vec![mark.clone()]).ok_or("no text")?;
    Ok(node_json(&text)?["marks"][0].clone())
}

/// A slice from its JSON.
pub fn slice(v: &Value) -> Result<Slice, Failure> {
    let nodes = v["content"].as_array().map_or(&[][..], Vec::as_slice);
    let content = nodes.iter().map(node).collect::<Result<Vec<_>, _>>()?;
    Ok(Slice {
        content: Fragment::from_nodes(content),
        open_start: number(v, "openStart")?,
        open_end: number(v, "openEnd")?,
    })
}

/// A position or a count; missing is 0.
pub fn number(v: &Value, key: &str) -> Result<usize, Failure> {
    match &v[key] {
        Value::Null => Ok(0),
        n => n
            .as_u64()
            .map(|n| n as usize)
            .ok_or_else(|| format!("{key} is not a position")),
    }
}

/// A step as ProseMirror writes it.
pub fn step_json(step: &Step) -> Result<Value, Failure> {
    let with_slice = |mut out: Value, slice: &Slice, structure: bool| {
        if slice.size() > 0 {
            let nodes: Result<Vec<_>, _> = slice.content.iter().map(node_json).collect();
            out["slice"] = json!({ "content": nodes? });
            if slice.open_start > 0 {
                out["slice"]["openStart"] = json!(slice.open_start);
            }
            if slice.open_end > 0 {
                out["slice"]["openEnd"] = json!(slice.open_end);
            }
        }
        if structure {
            out["structure"] = json!(true);
        }
        Ok::<_, Failure>(out)
    };
    Ok(match step {
        Step::Replace {
            from,
            to,
            slice,
            structure,
        } => with_slice(
            json!({ "stepType": "replace", "from": from, "to": to }),
            slice,
            *structure,
        )?,
        Step::ReplaceAround {
            from,
            to,
            gap_from,
            gap_to,
            slice,
            insert,
            structure,
        } => with_slice(
            json!({
                "stepType": "replaceAround", "from": from, "to": to,
                "gapFrom": gap_from, "gapTo": gap_to, "insert": insert,
            }),
            slice,
            *structure,
        )?,
        Step::AddMark { from, to, mark } => {
            json!({ "stepType": "addMark", "from": from, "to": to, "mark": mark_json(mark)? })
        }
        Step::RemoveMark { from, to, mark } => {
            json!({ "stepType": "removeMark", "from": from, "to": to, "mark": mark_json(mark)? })
        }
        Step::MarkSet(steps) => {
            let steps: Result<Vec<_>, _> = steps.iter().map(step_json).collect();
            json!({ "stepType": "markSet", "steps": steps? })
        }
        Step::Attr { pos, attr, value } => {
            let mut holder = lettera_model::Node::new(NodeType::Doc);
            holder.attrs.insert(attr.as_str(), value.clone());
            let holder: Value = serde_json::from_str(&to_json(&holder)).map_err(failure)?;
            json!({ "stepType": "attr", "pos": pos, "attr": attr, "value": holder["attrs"][attr] })
        }
    })
}

fn split_types(v: &Value) -> Result<Vec<Option<Markup>>, Failure> {
    let list = v.as_array().map_or(&[][..], Vec::as_slice);
    list.iter()
        .map(|t| t.is_object().then(|| markup(t)).transpose())
        .collect()
}

/// A type with its attributes.
pub fn markup(v: &Value) -> Result<Markup, Failure> {
    let mut markup = Markup::new(definition(&v["type"])?);
    markup.attrs = attrs(&v["attrs"])?;
    Ok(markup)
}

/// The definition of a type from its name.
pub fn definition(v: &Value) -> Result<&'static lettera_model::NodeDef, Failure> {
    node_def(&NodeType::from_name(v.as_str().unwrap_or_default())).map_err(failure)
}

/// Does an operation. The outer error is a broken case, the inner one an operation refused; the
/// value is what the operation answers besides changing the document.
fn operate(tr: &mut Transform, op: &Value) -> Result<Result<Value, Error>, Failure> {
    let (from, to, pos) = (number(op, "from")?, number(op, "to")?, number(op, "pos")?);
    let doc = tr.doc().clone();
    let done = |r: Result<(), Error>| r.map(|()| Value::Null);
    let kind = op["op"].as_str().unwrap_or_default();
    Ok(match kind {
        "replace" => done(tr.replace(from, to, &slice(&op["slice"])?)),
        "replaceRange" => done(tr.replace_range(from, to, &slice(&op["slice"])?)),
        "replaceRangeWith" => done(tr.replace_range_with(from, to, node(&op["node"])?)),
        "delete" => done(tr.delete(from, to)),
        "deleteRange" => done(tr.delete_range(from, to)),
        "addMark" => done(tr.add_mark(from, to, &mark(&op["mark"])?)),
        "removeMark" => {
            let mark = mark(&op["mark"])?;
            let filter = match op["how"].as_str() {
                Some("all") => MarkFilter::All,
                Some("kind") => MarkFilter::Kind(mark.kind()),
                _ => MarkFilter::Exactly(&mark),
            };
            done(tr.remove_mark(from, to, filter))
        }
        "split" => {
            let (depth, types) = (number(op, "depth")?, split_types(&op["types"])?);
            can_split(&doc, pos, depth, &types).and_then(|can| {
                if can {
                    tr.split(pos, depth, &types)?;
                }
                Ok(json!(can))
            })
        }
        "join" => {
            let side = if op["dir"] == json!(-1) {
                Bias::Before
            } else {
                Bias::After
            };
            (|| {
                let point = join_point(&doc, pos, side)?;
                let here = can_join(&doc, pos)?;
                if let Some(at) = if here { Some(pos) } else { point } {
                    tr.join(at, 1)?;
                }
                Ok(json!([point, here]))
            })()
        }
        "lift" => (|| {
            let range = doc.resolve(from)?.block_range(&doc.resolve(to)?, &|_| true);
            let target = range.as_ref().and_then(lift_target);
            if let (Some(range), Some(target)) = (&range, target) {
                tr.lift(range, target)?;
            }
            Ok(json!(target))
        })(),
        "wrap" => {
            let markup = markup(op)?;
            (|| {
                let range = doc.resolve(from)?.block_range(&doc.resolve(to)?, &|_| true);
                let around = range.as_ref().and_then(|r| find_wrapping(r, markup, r));
                if let (Some(range), Some(around)) = (&range, &around) {
                    tr.wrap(range, around)?;
                }
                Ok(json!(
                    around.map(|a| a.iter().map(|m| m.def.name).collect::<Vec<_>>())
                ))
            })()
        }
        "setBlockType" => {
            let attrs = attrs(&op["attrs"])?;
            done(tr.set_block_type(from, to, definition(&op["type"])?, attrs.as_ref()))
        }
        "setNodeMarkup" => {
            let def = op["type"].is_string().then(|| definition(&op["type"]));
            done(tr.set_node_markup(pos, def.transpose()?, attrs(&op["attrs"])?.as_ref()))
        }
        "setNodeAttribute" => {
            let attr = op["attr"].as_str().unwrap_or_default();
            let holder = attrs(&json!({ attr: op["value"] }))?.unwrap_or_default();
            let value = holder
                .get(attr)
                .cloned()
                .unwrap_or(lettera_model::Value::Null);
            done(tr.set_node_attribute(pos, attr, value))
        }
        "points" => {
            let (def, slice) = (definition(&op["type"])?, slice(&op["slice"])?);
            (|| {
                let text = doc.text_between(0, doc.content().size(), "\n");
                Ok(json!([
                    insert_point(&doc, pos, &def.kind)?,
                    drop_point(&doc, pos, &slice)?,
                    text
                ]))
            })()
        }
        other => return Err(format!("unknown operation {other}")),
    })
}

pub(crate) fn same(what: &str, rust: &Value, typescript: &Value) -> Result<(), Failure> {
    if rust == typescript {
        Ok(())
    } else {
        Err(format!("{what}\n    rust: {rust}\n    ts:   {typescript}"))
    }
}

/// Undoing the steps from the last gives the document of before.
fn check_undo(tr: &Transform) -> Result<(), Failure> {
    let mut doc = tr.doc().clone();
    for (step, before) in tr.steps().iter().zip(tr.docs()).rev() {
        let inverse = step
            .invert(before)
            .map_err(|e| format!("cannot invert {step:?}: {e}"))?;
        doc = inverse
            .apply(&doc)
            .map_err(|e| format!("cannot apply {inverse:?}: {e}"))?;
        if doc != *before {
            return Err(format!("{inverse:?} does not undo {step:?}"));
        }
    }
    Ok(())
}

/// Replays one case. The error says at which operation the two sides differ.
pub fn check(case: &Value) -> Result<usize, Failure> {
    let mut doc = node(&case["doc"])?;
    let ops = case["ops"].as_array().ok_or("no operations")?;
    for (i, step) in ops.iter().enumerate() {
        let (op, out) = (&step["op"], &step["out"]);
        doc = check_one(&doc, op, out).map_err(|e| {
            let doc = node_json(&doc).unwrap_or_default();
            format!("operation {i}: {op}\n  {e}\n  doc: {doc}")
        })?;
    }
    Ok(ops.len())
}

fn check_one(doc: &Node, op: &Value, out: &Value) -> Result<Node, Failure> {
    let mut tr = Transform::new(doc.clone());
    let result = operate(&mut tr, op)?;
    let refused = out["error"] == json!(true);
    // ProseMirror left an invalid document: there is nothing to compare, but ours has to be valid.
    let broken = out["invalid"] == json!(true);
    let value = match result {
        Err(_) if refused || broken => return Ok(doc.clone()),
        Err(e) => return Err(format!("Rust refuses: {e}\n    ts: {}", out["steps"])),
        Ok(_) if refused => return Err("ProseMirror refuses, Rust does not".to_owned()),
        Ok(value) => value,
    };
    if let Err(e) = lettera_model::validate(&tr.doc().to_model()) {
        return Err(format!("{e}: {}", node_json(tr.doc())?));
    }
    if broken {
        check_undo(&tr)?;
        return Ok(doc.clone());
    }
    // ProseMirror has a step for each change of marks, we have one for all.
    let steps = tr.steps().iter().flat_map(|step| match step {
        Step::MarkSet(steps) => steps.as_slice(),
        step => std::slice::from_ref(step),
    });
    let steps: Result<Vec<_>, _> = steps.map(step_json).collect();
    same("steps", &json!(steps?), &out["steps"])?;
    same(
        "document",
        &node_json(tr.doc())?,
        &node_json(&node(&out["doc"])?)?,
    )?;
    same("answer", &value, &out["value"])?;
    for map in out["maps"].as_array().into_iter().flatten() {
        let pos = map[0].as_u64().unwrap_or_default() as usize;
        let bias = if map[1] == json!(-1) {
            Bias::Before
        } else {
            Bias::After
        };
        let m = tr.maps().map_result(pos, bias);
        let ours = json!([
            pos,
            map[1],
            m.pos,
            m.deleted,
            m.deleted_before,
            m.deleted_after,
            m.deleted_across
        ]);
        same("mapped position", &ours, map)?;
    }
    let (old, new) = (doc.content(), tr.doc().content());
    let diff = json!([
        old.diff_start(new, 0),
        old.diff_end(new, old.size(), new.size())
    ]);
    same("difference", &diff, &out["diff"])?;
    check_undo(&tr)?;
    Ok(if op["back"] == json!(true) {
        doc.clone()
    } else {
        tr.doc().clone()
    })
}
