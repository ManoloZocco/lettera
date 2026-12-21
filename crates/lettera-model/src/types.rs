//! The document tree: nodes, marks and their types.

use crate::schema::schema;
use crate::value::Attrs;

/// Defines an enum of known types plus `Other(String)`, with conversion from and to the name
/// that ProseMirror (and therefore the JSON) uses.
macro_rules! named_type {
    ($(#[$meta:meta])* $enum:ident { $($variant:ident => $name:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $enum {
            $(
                #[doc = concat!("`", $name, "`.")]
                $variant,
            )+
            /// A type that the schema does not know. The name is kept, so the JSON loses
            /// nothing; `validate` reports it.
            Other(String),
        }

        impl $enum {
            /// The type that has this name in the JSON. An unknown name becomes `Other`.
            pub fn from_name(name: &str) -> Self {
                match name {
                    $($name => Self::$variant,)+
                    other => Self::Other(other.to_owned()),
                }
            }

            /// The name that the type has in the JSON.
            pub fn name(&self) -> &str {
                match self {
                    $(Self::$variant => $name,)+
                    Self::Other(name) => name,
                }
            }
        }
    };
}

named_type! {
    /// The type of a node: those of the Lettera schema, plus `Other` for the rest.
    NodeType {
        Doc => "doc",
        Paragraph => "paragraph",
        Text => "text",
        Heading => "heading",
        Blockquote => "blockquote",
        BulletList => "bulletList",
        OrderedList => "orderedList",
        ListItem => "listItem",
        TaskList => "taskList",
        TaskItem => "taskItem",
        CodeBlock => "codeBlock",
        HorizontalRule => "horizontalRule",
        HardBreak => "hardBreak",
        Image => "image",
        Table => "table",
        TableRow => "tableRow",
        TableCell => "tableCell",
        TableHeader => "tableHeader",
        MathBlock => "mathBlock",
        MathInline => "mathInline",
        MermaidDiagram => "mermaidDiagram",
        Callout => "callout",
        FootnoteRef => "footnoteRef",
        FootnoteContent => "footnoteContent",
        FootnoteRenumber => "footnoteRenumber",
        Variable => "variable",
        LayoutRow => "layoutRow",
        LayoutColumn => "layoutColumn",
    }
}

named_type! {
    /// The type of a mark: those of the Lettera schema, plus `Other` for the rest.
    MarkType {
        Link => "link",
        Highlight => "highlight",
        TextStyle => "textStyle",
        Bold => "bold",
        Code => "code",
        Italic => "italic",
        Strike => "strike",
        Underline => "underline",
        Superscript => "superscript",
        Subscript => "subscript",
    }
}

/// A document node, modelled on ProseMirror: a generic tree, not one type per node.
///
/// A `text` node has `text` and no `content`; the others have `content` and no `text`.
/// The model does not enforce this (otherwise not every JSON could be read without loss): it is
/// checked by [`validate`](crate::validate()).
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The type.
    pub kind: NodeType,
    /// The attributes, in the order in which TipTap writes them.
    pub attrs: Attrs,
    /// The children.
    pub content: Vec<Node>,
    /// The marks (bold, link, ...), in the order of the schema.
    pub marks: Vec<Mark>,
    /// The text, only for `text` nodes.
    pub text: Option<String>,
}

/// A mark applied to a text node.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// The type.
    pub kind: MarkType,
    /// The attributes, in the order in which TipTap writes them.
    pub attrs: Attrs,
}

impl Node {
    /// An empty node of the given type, with all the attributes of the schema at their defaults
    /// and in the same order in which TipTap writes them. For a type that the schema does not
    /// know, the attributes are empty.
    pub fn new(kind: NodeType) -> Self {
        let attrs = schema()
            .node(&kind)
            .map(|def| def.default_attrs())
            .unwrap_or_default();
        Node {
            kind,
            attrs,
            content: Vec::new(),
            marks: Vec::new(),
            text: None,
        }
    }

    /// A text node, without marks.
    pub fn text(text: impl Into<String>) -> Self {
        Node {
            kind: NodeType::Text,
            attrs: Attrs::new(),
            content: Vec::new(),
            marks: Vec::new(),
            text: Some(text.into()),
        }
    }
}

impl Mark {
    /// A mark of the given type, with the attributes of the schema at their defaults.
    pub fn new(kind: MarkType) -> Self {
        let attrs = schema()
            .mark(&kind)
            .map(|def| def.default_attrs())
            .unwrap_or_default();
        Mark { kind, attrs }
    }
}
