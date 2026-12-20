//! L'albero del documento: nodi, mark e i loro tipi.

use crate::schema::schema;
use crate::valore::Attrs;

/// Definisce un enum di tipi noti più `Altro(String)`, con la conversione da e verso il nome
/// che ProseMirror (e quindi il JSON) usa.
macro_rules! tipo_con_nome {
    ($(#[$meta:meta])* $enum:ident { $($variante:ident => $nome:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $enum {
            $(
                #[doc = concat!("`", $nome, "`.")]
                $variante,
            )+
            /// Un tipo che lo schema non conosce. Si conserva il nome, così il JSON non perde
            /// niente; `valida` lo segnala.
            Altro(String),
        }

        impl $enum {
            /// Il tipo che ha questo nome nel JSON. Un nome sconosciuto diventa `Altro`.
            pub fn da_nome(nome: &str) -> Self {
                match nome {
                    $($nome => Self::$variante,)+
                    altro => Self::Altro(altro.to_owned()),
                }
            }

            /// Il nome che il tipo ha nel JSON.
            pub fn nome(&self) -> &str {
                match self {
                    $(Self::$variante => $nome,)+
                    Self::Altro(nome) => nome,
                }
            }
        }
    };
}

tipo_con_nome! {
    /// Il tipo di un nodo: quelli dello schema di Lettera, più `Altro` per il resto.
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

tipo_con_nome! {
    /// Il tipo di un mark: quelli dello schema di Lettera, più `Altro` per il resto.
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

/// Un nodo del documento, sul modello di ProseMirror: un albero generico, non un tipo per nodo.
///
/// Il nodo `text` ha `text` e niente `content`; gli altri hanno `content` e niente `text`.
/// Il modello non lo impone (altrimenti non si potrebbe leggere ogni JSON senza perdere
/// niente): lo controlla [`valida`](crate::valida).
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Il tipo.
    pub kind: NodeType,
    /// Gli attributi, nell'ordine in cui TipTap li scrive.
    pub attrs: Attrs,
    /// I figli.
    pub content: Vec<Node>,
    /// I mark (grassetto, collegamento, ...), nell'ordine dello schema.
    pub marks: Vec<Mark>,
    /// Il testo, solo per i nodi `text`.
    pub text: Option<String>,
}

/// Un mark applicato a un nodo di testo.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Il tipo.
    pub kind: MarkType,
    /// Gli attributi, nell'ordine in cui TipTap li scrive.
    pub attrs: Attrs,
}

impl Node {
    /// Un nodo vuoto del tipo dato, con tutti gli attributi dello schema ai loro default e
    /// nello stesso ordine in cui li scrive TipTap. Per un tipo che lo schema non conosce, gli
    /// attributi sono vuoti.
    pub fn nuovo(kind: NodeType) -> Self {
        let attrs = schema()
            .nodo(&kind)
            .map(|def| def.attrs_predefiniti())
            .unwrap_or_default();
        Node {
            kind,
            attrs,
            content: Vec::new(),
            marks: Vec::new(),
            text: None,
        }
    }

    /// Un nodo di testo, senza mark.
    pub fn testo(testo: impl Into<String>) -> Self {
        Node {
            kind: NodeType::Text,
            attrs: Attrs::new(),
            content: Vec::new(),
            marks: Vec::new(),
            text: Some(testo.into()),
        }
    }
}

impl Mark {
    /// Un mark del tipo dato, con gli attributi dello schema ai loro default.
    pub fn nuovo(kind: MarkType) -> Self {
        let attrs = schema()
            .mark(&kind)
            .map(|def| def.attrs_predefiniti())
            .unwrap_or_default();
        Mark { kind, attrs }
    }
}
