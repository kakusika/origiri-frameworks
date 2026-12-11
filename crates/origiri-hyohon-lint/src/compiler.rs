//! The only module that touches `i-slint-compiler`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use i_slint_compiler::CompilerConfiguration;
use i_slint_compiler::diagnostics::BuildDiagnostics;
use i_slint_compiler::generator::OutputFormat;
use i_slint_compiler::object_tree::Component;
use i_slint_compiler::parser::{SyntaxKind, SyntaxNode, identifier_text};
use i_slint_compiler::source_path::SourcePath;
use i_slint_compiler::typeloader::TypeLoader;

use crate::cost::Cost;
use crate::syntax::{
    BindingNode, ComponentNode, ElementKind, ElementNode, Import, SourceFile, Token, TokenKind,
};

/// Names of the components `file` exports (directly or re-exported),
/// excluding globals, structs, and enums. Sorted.
///
/// Only the import passes run (`TypeLoader::load_file`): code-generation
/// passes would prune non-Window exports and reject e.g. a `PopupWindow`
/// as a top level, neither of which matters for listing a library's API.
/// `library_paths` resolves `@name` imports, as for the Slint compiler.
pub fn exported_components(
    file: &Path,
    library_paths: &HashMap<String, PathBuf>,
) -> Result<Vec<String>, String> {
    let file = std::fs::canonicalize(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let source = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut config = CompilerConfiguration::new(OutputFormat::Interpreter);
    config.library_paths = library_paths.clone();
    if let Some(dir) = file.parent() {
        config.project_roots.push(SourcePath::new(dir));
    }

    let mut diagnostics = BuildDiagnostics::default();
    let mut loader = TypeLoader::new(config, &mut diagnostics);
    let path = SourcePath::new(&file);
    block_on(loader.load_file(&path, source, false, &mut diagnostics));
    if diagnostics.has_errors() {
        return Err(format!(
            "{} does not load:\n{}",
            file.display(),
            diagnostics.to_string_vec().join("\n")
        ));
    }

    let document = loader
        .get_document(&path)
        .ok_or_else(|| format!("{} was not loaded", file.display()))?;
    let mut names: Vec<String> = document
        .exports
        .iter()
        .filter_map(|(name, export)| {
            let component: &Rc<Component> = export.as_ref().left()?;
            (!component.is_global()).then(|| name.name.to_string())
        })
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// The compiled cost of each component `file` exports, after every
/// optimization pass of the generated (Rust / C++) code: what one instance
/// creates, counting each repeated or conditional template and each popup
/// once. `library_paths` resolves `@name` imports.
pub fn compiled_cost(
    file: &Path,
    library_paths: &HashMap<String, PathBuf>,
) -> Result<Vec<(String, Cost)>, String> {
    use i_slint_compiler::llr::{CompilationUnit, SubComponentIdx};

    fn count(unit: &CompilationUnit, index: SubComponentIdx) -> Cost {
        let c = &unit.sub_components[index];
        let mut cost = Cost {
            items: c.items.len(),
            properties: c.properties.len(),
            bindings: c.property_init.len(),
            two_way_bindings: c.two_way_bindings.len(),
            change_callbacks: c.change_callbacks.len(),
            animations: c.animations.len(),
        };
        for child in &c.sub_components {
            cost += count(unit, child.ty);
        }
        for repeated in &c.repeated {
            cost += count(unit, repeated.sub_tree.root);
        }
        for popup in &c.popup_windows {
            cost += count(unit, popup.item_tree.root);
        }
        cost
    }

    let source = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut config = CompilerConfiguration::new(OutputFormat::Llr);
    config.library_paths = library_paths.clone();
    let mut diagnostics = BuildDiagnostics::default();
    let syntax =
        i_slint_compiler::parser::parse(source, Some(SourcePath::new(file)), &mut diagnostics);
    let (document, diagnostics, _) = block_on(i_slint_compiler::compile_syntax_node(
        syntax,
        diagnostics,
        config.clone(),
    ));
    if diagnostics.has_errors() {
        return Err(format!(
            "{} does not compile:\n{}",
            file.display(),
            diagnostics.to_string_vec().join("\n")
        ));
    }
    let unit = i_slint_compiler::llr::lower_to_item_tree::lower_to_item_tree(&document, &config);
    Ok(unit
        .public_components
        .iter()
        .map(|c| (c.name.to_string(), count(&unit, c.item_tree.root)))
        .collect())
}

/// The compiler's loading is synchronous behind an async API.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

/// Parses `source` (syntax only: no imports are resolved) into the owned
/// [`SourceFile`] model. `path` is what findings show.
pub(crate) fn parse_source(path: &Path, source: String) -> Result<SourceFile, String> {
    let mut diagnostics = BuildDiagnostics::default();
    let lines = LineIndex::new(&source);
    let document =
        i_slint_compiler::parser::parse(source, Some(SourcePath::new(path)), &mut diagnostics);
    if diagnostics.has_errors() {
        return Err(diagnostics.to_string_vec().join("\n"));
    }

    let mut allows = std::collections::BTreeMap::new();
    for token in document
        .node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        if token.kind() != SyntaxKind::Comment {
            continue;
        }
        if let Some((_, reason)) = token.text().split_once("lint-allow:") {
            let reason = reason.trim().trim_end_matches("*/").trim();
            allows.insert(
                lines.line(token.text_range().start().into()),
                reason.to_string(),
            );
        }
    }

    let components = document
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::Component)
        .filter_map(|node| {
            let name = node.child_node(SyntaxKind::DeclaredIdentifier)?;
            let element = node.child_node(SyntaxKind::Element)?;
            let exported = node
                .parent()
                .is_some_and(|p| p.kind() == SyntaxKind::ExportsList);
            Some(ComponentNode {
                name: identifier_text(&name)?.to_string(),
                exported,
                global: node.child_text(SyntaxKind::Identifier).as_deref() == Some("global"),
                root: lower_element(&element, &node, ElementKind::Root, None, &lines),
            })
        })
        .collect();

    let imports = document
        .descendants()
        .filter(|node| {
            matches!(
                node.kind(),
                SyntaxKind::ImportSpecifier | SyntaxKind::ExportModule
            )
        })
        .filter_map(|node| {
            let literal = node.child_token(SyntaxKind::StringLiteral)?;
            Some(Import {
                path: i_slint_compiler::literals::unescape_string(literal.text())?.to_string(),
                line: lines.line(literal.text_range().start().into()),
            })
        })
        .collect();

    Ok(SourceFile {
        path: path.to_path_buf(),
        components,
        imports,
        tokens: tokens(&document, &lines),
        allows,
    })
}

/// `start` is the node the element's line is taken from (the component, the
/// `id :=` sub-element, or the `for` / `if`).
fn lower_element(
    element: &SyntaxNode,
    start: &SyntaxNode,
    kind: ElementKind,
    id: Option<String>,
    lines: &LineIndex,
) -> ElementNode {
    let mut node = ElementNode {
        kind,
        type_name: element
            .child_node(SyntaxKind::QualifiedName)
            .map(|q| q.text().to_string().split_whitespace().collect()),
        id,
        line: lines.line(start.text_range().start().into()),
        bindings: Vec::new(),
        declarations: Vec::new(),
        children_placeholder: element
            .child_node(SyntaxKind::ChildrenPlaceholder)
            .is_some(),
        children: Vec::new(),
    };
    for child in element.children() {
        match child.kind() {
            SyntaxKind::Binding => {
                if let Some(binding) = lower_binding(&child, identifier_text(&child), lines) {
                    node.bindings.push(binding);
                }
            }
            SyntaxKind::PropertyDeclaration => {
                let name = child
                    .child_node(SyntaxKind::DeclaredIdentifier)
                    .and_then(|d| identifier_text(&d));
                if let Some(binding) = lower_binding(&child, name, lines) {
                    node.declarations.push(binding);
                }
            }
            _ => collect_sub_elements(
                &child,
                &child,
                ElementKind::Plain,
                lines,
                &mut node.children,
            ),
        }
    }
    node
}

/// Child elements under `node`: direct `SubElement`s, and those wrapped in
/// `for`, `if`, and `match`. `start` / `kind` describe the wrapper.
fn collect_sub_elements(
    node: &SyntaxNode,
    start: &SyntaxNode,
    kind: ElementKind,
    lines: &LineIndex,
    out: &mut Vec<ElementNode>,
) {
    match node.kind() {
        SyntaxKind::SubElement => {
            let Some(element) = node.child_node(SyntaxKind::Element) else {
                return;
            };
            let id = node
                .child_text(SyntaxKind::Identifier)
                .map(|id| i_slint_compiler::parser::normalize_identifier(&id).to_string());
            out.push(lower_element(&element, start, kind, id, lines));
        }
        SyntaxKind::RepeatedElement => {
            for child in node.children() {
                collect_sub_elements(&child, node, ElementKind::Repeated, lines, out);
            }
        }
        SyntaxKind::ConditionalElement
        | SyntaxKind::MatchElement
        | SyntaxKind::MatchCase
        | SyntaxKind::WildcardMatchCase => {
            for child in node.children() {
                collect_sub_elements(&child, start, ElementKind::Conditional, lines, out);
            }
        }
        _ => {}
    }
}

/// The `BindingExpression` under `node`, named `name`.
fn lower_binding(
    node: &SyntaxNode,
    name: Option<impl ToString>,
    lines: &LineIndex,
) -> Option<BindingNode> {
    let expression = node.child_node(SyntaxKind::BindingExpression)?;
    Some(BindingNode {
        name: name?.to_string(),
        line: lines.line(node.text_range().start().into()),
        text: expression
            .text()
            .to_string()
            .trim()
            .trim_end_matches(';')
            .trim()
            .to_string(),
        tokens: tokens(&expression, lines),
    })
}

/// Tokens under `node`, minus whitespace and comments.
fn tokens(node: &SyntaxNode, lines: &LineIndex) -> Vec<Token> {
    node.node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter_map(|token| {
            let kind = match token.kind() {
                SyntaxKind::Whitespace | SyntaxKind::Comment | SyntaxKind::Eof => return None,
                SyntaxKind::Identifier => TokenKind::Ident,
                SyntaxKind::NumberLiteral => TokenKind::Number,
                SyntaxKind::StringLiteral => TokenKind::String,
                SyntaxKind::ColorLiteral => TokenKind::Color,
                _ => TokenKind::Punct,
            };
            Some(Token {
                kind,
                text: token.text().to_string(),
                line: lines.line(token.text_range().start().into()),
            })
        })
        .collect()
}

/// Byte offset -> 1-based line.
struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str) -> Self {
        let starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self { starts }
    }

    fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|&start| start <= offset)
    }
}
