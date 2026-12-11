//! An owned, simplified view of a parsed `.slint` file: just what lint rules
//! need (elements, their bindings, and expression tokens), free of the
//! compiler's types so rules survive Slint upgrades untouched.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// One parsed `.slint` file.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Path relative to the lint root (as shown in findings).
    pub path: PathBuf,
    pub components: Vec<ComponentNode>,
    /// `import ... from "path"` and `export ... from "path"`, in source order.
    pub imports: Vec<Import>,
    /// Every token of the file outside comments, in source order.
    pub tokens: Vec<Token>,
    /// `// lint-allow: <reason>` comments by line (the reason may be empty,
    /// which the runner reports).
    pub allows: BTreeMap<usize, String>,
}

impl SourceFile {
    /// Calls `f` for every element of every component (globals excluded),
    /// depth first, with its ancestors (outermost first).
    pub fn walk(&self, mut f: impl FnMut(&ElementNode, &[&ElementNode])) {
        fn go<'a>(
            element: &'a ElementNode,
            ancestors: &mut Vec<&'a ElementNode>,
            f: &mut dyn FnMut(&ElementNode, &[&ElementNode]),
        ) {
            f(element, ancestors);
            ancestors.push(element);
            for child in &element.children {
                go(child, ancestors, f);
            }
            ancestors.pop();
        }
        for component in self.components.iter().filter(|c| !c.global) {
            go(&component.root, &mut Vec::new(), &mut f);
        }
    }
}

/// The path of an `import ... from "path";` or `export ... from "path";`,
/// as written (unquoted, unresolved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub path: String,
    pub line: usize,
}

/// `[export] component Name [inherits Base] { ... }`.
#[derive(Debug, Clone)]
pub struct ComponentNode {
    pub name: String,
    pub exported: bool,
    /// `global Name { ... }`: holds shared values (e.g. design tokens).
    pub global: bool,
    /// The component's root element; its `type_name` is the base type.
    pub root: ElementNode,
}

/// How an element is instantiated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    /// A component's root element.
    Root,
    Plain,
    /// `for x in model: Element { }`.
    Repeated,
    /// `if cond: Element { }` (or a `match` arm).
    Conditional,
}

#[derive(Debug, Clone)]
pub struct ElementNode {
    pub kind: ElementKind,
    /// `Rectangle`, `Foo.Bar`, ... `None` for a root without base type.
    pub type_name: Option<String>,
    /// `id := ...`.
    pub id: Option<String>,
    /// 1-based line where the element starts.
    pub line: usize,
    /// `name: expr;` bindings.
    pub bindings: Vec<BindingNode>,
    /// Default bindings of `property <T> name: expr;` declarations.
    pub declarations: Vec<BindingNode>,
    /// The element hosts `@children`.
    pub children_placeholder: bool,
    pub children: Vec<ElementNode>,
}

impl ElementNode {
    /// True when the element's type is `name` (exact, qualified match).
    pub fn is(&self, name: &str) -> bool {
        self.type_name.as_deref() == Some(name)
    }

    pub fn binding(&self, name: &str) -> Option<&BindingNode> {
        self.bindings.iter().find(|b| b.name == name)
    }

    /// The binding's expression text, whitespace-trimmed.
    pub fn binding_text(&self, name: &str) -> Option<&str> {
        self.binding(name).map(|b| b.text.as_str())
    }

    /// How the element reads in a finding: `id := Type`, `Type`, or `id`.
    pub fn label(&self) -> String {
        match (&self.id, &self.type_name) {
            (Some(id), Some(ty)) => format!("{id} := {ty}"),
            (None, Some(ty)) => ty.clone(),
            (Some(id), None) => id.clone(),
            (None, None) => "<element>".to_string(),
        }
    }
}

/// `name: expr;` (or a declaration's default).
#[derive(Debug, Clone)]
pub struct BindingNode {
    pub name: String,
    pub line: usize,
    /// The expression's source text, trimmed (code blocks included).
    pub text: String,
    /// The expression's tokens.
    pub tokens: Vec<Token>,
}

impl BindingNode {
    /// True when the expression reads `parent.<member>`.
    pub fn reads_parent(&self, member: &str) -> bool {
        self.tokens
            .windows(3)
            .any(|w| w[0].is_ident("parent") && w[1].is_punct(".") && w[2].is_ident(member))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Ident,
    /// A number with its unit: `4px`, `100%`, `2`.
    Number,
    /// A string literal, quotes and escapes included.
    String,
    Color,
    /// Operators and delimiters.
    Punct,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub line: usize,
}

impl Token {
    pub fn is_ident(&self, text: &str) -> bool {
        self.kind == TokenKind::Ident && self.text == text
    }

    pub fn is_punct(&self, text: &str) -> bool {
        self.kind == TokenKind::Punct && self.text == text
    }

    /// `(value, unit)` of a number literal (`unit` empty when unitless).
    pub fn number(&self) -> Option<(f64, &str)> {
        if self.kind != TokenKind::Number {
            return None;
        }
        let split = self
            .text
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(self.text.len());
        let value = self.text[..split].parse().ok()?;
        Some((value, &self.text[split..]))
    }

    /// The value of a `px` literal.
    pub fn px(&self) -> Option<f64> {
        self.number()
            .and_then(|(v, unit)| (unit == "px").then_some(v))
    }
}
