//! The HTML parser (html5ever) filling our tree, like `DOMParser.parseFromString` and `innerHTML`
//! in the WebKit that the app runs in. [`Filter`], between the tokenizer and the tree builder,
//! corrects the few points where html5ever strays from the specification and WebKit does not.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use html5ever::interface::tree_builder::{ElementFlags, NodeOrText, QuirksMode, Tracer, TreeSink};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts};
use html5ever::TokenizerResult;
use html5ever::{local_name, ns, Attribute, LocalName, QualName};

use super::dom::{Attr, AttrNs, Data, Dom, Id, Ns};

/// The most elements that WebKit keeps open, `html` included (`maximumHTMLParserDOMTreeDepth` in its
/// settings): to open one more it closes the last.
const MAX_OPEN: usize = 512;

/// What the parser keeps for a node: the index and, for elements, the name (the parser asks for
/// it all the time and must be able to read it without borrowing the tree).
#[derive(Clone)]
struct H {
    id: Id,
    name: Option<Rc<QualName>>,
    /// `<annotation-xml encoding="text/html">`: an HTML integration point inside MathML.
    annotation: bool,
}

impl H {
    fn node(id: Id) -> Self {
        H { id, name: None, annotation: false }
    }
}

struct Sink {
    dom: RefCell<Dom>,
    document: Id,
    fake_name: QualName,
    /// An element was put `MAX_OPEN` levels deep. As many cannot be open before that, which spares a
    /// walk down the stack at every start tag.
    deep: Cell<bool>,
}

fn ns_of(url: &str) -> Ns {
    match url {
        "http://www.w3.org/2000/svg" => Ns::Svg,
        "http://www.w3.org/1998/Math/MathML" => Ns::MathMl,
        _ => Ns::Html,
    }
}

fn attr_of(a: &Attribute) -> Attr {
    let ns = match &*a.name.ns {
        "http://www.w3.org/XML/1998/namespace" => AttrNs::Xml,
        "http://www.w3.org/2000/xmlns/" => AttrNs::Xmlns,
        "http://www.w3.org/1999/xlink" => AttrNs::Xlink,
        _ => AttrNs::Plain,
    };
    Attr { ns, name: a.name.local.to_string(), value: a.value.to_string() }
}

/// Collects the elements of the tree builder's internal state: the stack of open elements and
/// then (after it) the active formatting elements, the `head`, the `form` and the context.
struct Collector(RefCell<Vec<Id>>);

impl Tracer for Collector {
    type Handle = H;
    fn trace_handle(&self, node: &H) {
        self.0.borrow_mut().push(node.id);
    }
}

impl Sink {
    fn append_node(&self, parent: Id, child: NodeOrText<H>, before: Option<Id>) {
        let mut dom = self.dom.borrow_mut();
        let node = match child {
            NodeOrText::AppendNode(n) => n.id,
            NodeOrText::AppendText(t) => {
                // The text joins the text node right before it.
                let previous = match before {
                    Some(p) => dom.prev(p),
                    None => dom.last_child(parent),
                };
                if let Some(p) = previous {
                    if let Data::Text(s) = dom.data_mut(p) {
                        s.push_str(&t);
                        return;
                    }
                }
                dom.create_text(t.to_string())
            }
        };
        dom.insert_before(parent, node, before);
        if !self.deep.get() && dom.is_element(node) {
            let levels = std::iter::successors(Some(node), |&e| dom.parent_element(e));
            self.deep.set(levels.count() >= MAX_OPEN);
        }
    }
}

impl TreeSink for Sink {
    type Handle = H;
    type Output = Dom;
    type ElemName<'a> = &'a QualName;

    fn finish(self) -> Dom {
        self.dom.into_inner()
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> H {
        H::node(self.document)
    }

    fn elem_name<'a>(&'a self, target: &'a H) -> &'a QualName {
        target.name.as_deref().unwrap_or(&self.fake_name)
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> H {
        let attrs: Vec<Attr> = attrs.iter().map(attr_of).collect();
        let real = if &*name.local == ISINDEX_DISGUISED { "isindex" } else { &*name.local };
        let id = self.dom.borrow_mut().create_element(ns_of(&name.ns), real, attrs);
        H { id, name: Some(Rc::new(name)), annotation: flags.mathml_annotation_xml_integration_point }
    }

    fn create_comment(&self, text: StrTendril) -> H {
        H::node(self.dom.borrow_mut().create_comment(text.to_string()))
    }

    fn create_pi(&self, _: StrTendril, data: StrTendril) -> H {
        H::node(self.dom.borrow_mut().create_comment(data.to_string()))
    }

    fn append(&self, parent: &H, child: NodeOrText<H>) {
        self.append_node(parent.id, child, None);
    }

    fn append_based_on_parent_node(&self, element: &H, prev_element: &H, child: NodeOrText<H>) {
        let parent = self.dom.borrow().parent(element.id);
        match parent {
            Some(p) => self.append_node(p, child, Some(element.id)),
            None => self.append_node(prev_element.id, child, None),
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &H) -> H {
        let dom = self.dom.borrow();
        H::node(dom.element(target.id).and_then(|e| e.content).unwrap_or(target.id))
    }

    fn same_node(&self, x: &H, y: &H) -> bool {
        x.id == y.id
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &H, new_node: NodeOrText<H>) {
        let parent = self.dom.borrow().parent(sibling.id);
        if let Some(p) = parent {
            self.append_node(p, new_node, Some(sibling.id));
        }
    }

    fn add_attrs_if_missing(&self, target: &H, attrs: Vec<Attribute>) {
        let mut dom = self.dom.borrow_mut();
        if let Some(e) = dom.element_mut(target.id) {
            for a in attrs.iter().map(attr_of) {
                if !e.attrs.iter().any(|x| x.ns == a.ns && x.name == a.name) {
                    e.attrs.push(a);
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &H) {
        self.dom.borrow_mut().detach(target.id);
    }

    fn reparent_children(&self, node: &H, new_parent: &H) {
        let mut dom = self.dom.borrow_mut();
        for f in dom.children(node.id) {
            dom.append(new_parent.id, f);
        }
    }

    fn is_mathml_annotation_xml_integration_point(&self, handle: &H) -> bool {
        handle.annotation
    }

    fn allow_declarative_shadow_roots(&self, _: &H) -> bool {
        false
    }
}

fn sink() -> Sink {
    let mut dom = Dom::new();
    let document = dom.create_document();
    Sink {
        dom: RefCell::new(dom),
        document,
        fake_name: QualName::new(None, ns!(html), local_name!("")),
        deep: Cell::new(false),
    }
}

/// For html5ever `isindex` is a "special" element (the specification dropped that, and so did
/// WebKit). It is passed in under another name that no HTML text can write (a NUL in a tag name
/// becomes U+FFFD), and `create_element` gives it back its real name.
const ISINDEX_DISGUISED: &str = "isindex\u{0}";

/// Sits between the tokenizer and html5ever's tree builder, and corrects these points:
///
/// - `isindex` is an ordinary element;
/// - parse errors are not passed on: each one makes the tree builder forget that the first line
///   feed after `<pre>` must be ignored (`<pre>&#xa` at the end of the text);
/// - MathML's `annotation-xml` bounds the search for the element that an end tag closes
///   ([`Filter::blocked_by_annotation_xml`]);
/// - the elements open are [`MAX_OPEN`] at most ([`Filter::make_room`]).
struct Filter {
    inner: TreeBuilder<H, Sink>,
    /// A start tag `annotation-xml` came. None can be open before that, which spares a walk down the
    /// stack at every end tag.
    annotation_seen: Cell<bool>,
}

impl Filter {
    fn stack(&self) -> Vec<Id> {
        let c = Collector(RefCell::new(Vec::new()));
        self.inner.trace_handles(&c);
        c.0.into_inner()
    }

    /// The stack of open elements, bottom first. The tracer lists it first, followed by other
    /// elements the tree builder remembers (formatting elements, `head`, `form`), so the stack is
    /// the longest prefix in which each element is a child of the one before it (or a child of
    /// the one before it that is a `template`, or a foster parented one, after a table part).
    fn open_stack(&self) -> Vec<Id> {
        let all = self.stack();
        let dom = self.inner.sink.dom.borrow();
        let mut out: Vec<Id> = Vec::new();
        for &id in all.iter().skip(1) {
            if let Some(&prev) = out.last() {
                let parent = dom.parent(id);
                let direct = parent == Some(prev);
                let in_template = dom.is_html(prev, "template")
                    && dom.element(prev).and_then(|e| e.content).is_some_and(|c| parent == Some(c));
                let foster = ["table", "tbody", "tfoot", "thead", "tr"].iter().any(|n| dom.is_html(prev, n));
                if !(direct || in_template || (foster && parent.is_some())) {
                    break;
                }
            }
            out.push(id);
        }
        out
    }

    /// True if an `annotation-xml` of MathML is open above the element that the end tag `name` would
    /// close, so the tag must be ignored: html5ever leaves `annotation-xml` out of the elements that
    /// bound a scope. The tags left out do more than close an element, or look in table scope.
    fn blocked_by_annotation_xml(&self, name: &str) -> bool {
        const LEFT_OUT: &[&str] = &[
            "p", "br", "template", "table", "caption", "colgroup", "tbody", "tfoot", "thead", "tr", "td", "th",
        ];
        if !self.annotation_seen.get() || LEFT_OUT.contains(&name) {
            return false;
        }
        let stack = self.open_stack();
        let dom = self.inner.sink.dom.borrow();
        let elements = || stack.iter().rev().filter_map(|&id| dom.element(id));
        // From a foreign element, an end tag first looks among the foreign ones around it, with no bounds.
        if elements().take_while(|e| e.ns != Ns::Html).any(|e| e.name.eq_ignore_ascii_case(name)) {
            return false;
        }
        for e in elements() {
            if e.ns == Ns::Html && e.name == name {
                return false;
            }
            if e.ns == Ns::MathMl && e.name == "annotation-xml" {
                return true;
            }
        }
        false
    }

    /// Closes the last open element if there is no room for the one that the tag `name` opens, or for a
    /// comment. WebKit takes it off the stack just before it inserts the new one; this passes its end tag
    /// before the new tag. It is the same but for a formatting element (`b`), which WebKit may open again,
    /// and for the tags that close others by themselves (`li`).
    fn make_room(&self, name: &str, line: u64) {
        const IGNORED_IN_THE_BODY: &[&str] = &[
            "html", "head", "body", "frameset", "frame", "caption", "colgroup", "col", "tbody", "tfoot", "thead", "tr", "td", "th",
        ];
        if !self.inner.sink.deep.get() || IGNORED_IN_THE_BODY.contains(&name) {
            return;
        }
        let stack = self.open_stack();
        if stack.len() < MAX_OPEN {
            return;
        }
        let last = stack.last().and_then(|&id| self.inner.sink.dom.borrow().element_name(id).map(LocalName::from));
        if let Some(name) = last {
            let end = Tag { kind: TagKind::EndTag, name, self_closing: false, attrs: Vec::new(), had_duplicate_attributes: false };
            // Nothing to pass on: only the start of a script or of raw text says something to the tokenizer.
            let _ = self.inner.process_token(Token::TagToken(end), line);
        }
    }
}

impl TokenSink for Filter {
    type Handle = H;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<H> {
        let mut t = match token {
            Token::ParseError(_) => return TokenSinkResult::Continue,
            Token::TagToken(t) => t,
            Token::CommentToken(_) => {
                self.make_room("#comment", line);
                return self.inner.process_token(token, line);
            }
            other => return self.inner.process_token(other, line),
        };
        let start = t.kind == TagKind::StartTag;
        match &*t.name {
            "isindex" => t.name = LocalName::from(ISINDEX_DISGUISED),
            "annotation-xml" if start => self.annotation_seen.set(true),
            _ => {}
        }
        // `</br>` is read as `<br>`.
        if start || &*t.name == "br" {
            self.make_room(&t.name, line);
        } else if self.blocked_by_annotation_xml(&t.name) {
            return TokenSinkResult::Continue;
        }
        self.inner.process_token(Token::TagToken(t), line)
    }

    fn end(&self) {
        self.inner.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.inner.adjusted_current_node_present_but_not_in_html_namespace()
    }
}

fn tokenizer_options() -> TokenizerOpts {
    // WebKit leaves a BOM at the start in the text.
    TokenizerOpts { discard_bom: false, ..TokenizerOpts::default() }
}

fn tree_options() -> TreeBuilderOpts {
    TreeBuilderOpts { scripting_enabled: false, ..TreeBuilderOpts::default() }
}

fn run(tokenizer: Tokenizer<Filter>, html: &str) -> Dom {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(html));
    while !matches!(tokenizer.feed(&queue), TokenizerResult::Done) {}
    tokenizer.end();
    tokenizer.sink.inner.sink.finish()
}

fn filter(inner: TreeBuilder<H, Sink>) -> Filter {
    Filter {
        inner,
        annotation_seen: Cell::new(false),
    }
}

/// `new DOMParser().parseFromString(html, "text/html")`: the tree and its document.
pub(crate) fn document(html: &str) -> (Dom, Id) {
    let sink = sink();
    let doc = sink.document;
    let builder = TreeBuilder::new(sink, tree_options());
    let dom = run(Tokenizer::new(filter(builder), tokenizer_options()), html);
    (dom, doc)
}

/// The fragment that `context.innerHTML = html` creates, with `context` an HTML element given by
/// its name (`div`, `template`): the root of the fragment in the returned tree, with the nodes as
/// children.
pub(crate) fn fragment(html: &str, context: &str) -> (Dom, Id) {
    let sink = sink();
    let doc = sink.document;
    let name = QualName::new(None, ns!(html), LocalName::from(context));
    let element = html5ever::tree_builder::create_element(&sink, name, Vec::new());
    let builder = TreeBuilder::new_for_fragment(sink, element, None, tree_options());
    let options = TokenizerOpts {
        initial_state: Some(builder.tokenizer_state_for_context_elem(false)),
        ..tokenizer_options()
    };
    let mut dom = run(Tokenizer::new(filter(builder), options), html);
    // html5ever puts the result under a root `html` element: its children are the fragment.
    let root = dom.first_element_child(doc);
    let fragment = dom.create_fragment();
    if let Some(r) = root {
        for f in dom.children(r) {
            dom.append(fragment, f);
        }
    }
    (dom, fragment)
}
