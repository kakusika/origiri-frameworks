//! Built-in rules. Each is generic; the host names its own design-system
//! specifics (token hints, widget names) when configuring them.

use std::collections::HashSet;

use crate::lint::{Finding, Rule};
use crate::syntax::{BindingNode, ElementNode, SourceFile, TokenKind};

const LAYOUTS: [&str; 2] = ["HorizontalLayout", "VerticalLayout"];
const PADDINGS: [&str; 5] = [
    "padding",
    "padding-left",
    "padding-right",
    "padding-top",
    "padding-bottom",
];

/// Non-zero `px` literals bound to the given properties (e.g. spacing and
/// padding, which should come from design tokens).
pub struct LengthLiterals {
    name: String,
    properties: Vec<String>,
    declarations: bool,
    hint: String,
}

impl LengthLiterals {
    pub fn new(
        name: impl Into<String>,
        properties: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            properties: properties.into_iter().map(Into::into).collect(),
            declarations: true,
            hint: String::new(),
        }
    }

    /// What to use instead, appended to the message.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    /// Also check `property <length> name: ...;` defaults (default true).
    pub fn declarations(mut self, check: bool) -> Self {
        self.declarations = check;
        self
    }
}

impl Rule for LengthLiterals {
    fn name(&self) -> &str {
        &self.name
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            let declarations = if self.declarations {
                element.declarations.as_slice()
            } else {
                &[]
            };
            for binding in element.bindings.iter().chain(declarations) {
                if !self.properties.contains(&binding.name) {
                    continue;
                }
                if let Some(px) = binding
                    .tokens
                    .iter()
                    .find(|t| t.px().is_some_and(|v| v != 0.0))
                {
                    let hint = if self.hint.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", self.hint)
                    };
                    findings.push(Finding::new(
                        self,
                        file,
                        px.line,
                        format!(
                            "`{}: {}` uses a raw `{}` literal{hint}",
                            binding.name, binding.text, px.text
                        ),
                    ));
                }
            }
        });
    }
}

/// Fractional `px` literals (`0.5px`): they land between device pixels at
/// scale 1 and blur.
pub struct FractionalPx;

impl Rule for FractionalPx {
    fn name(&self) -> &str {
        "fractional-px"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        for token in &file.tokens {
            if token.px().is_some_and(|v| v.fract() != 0.0) {
                findings.push(Finding::new(
                    self,
                    file,
                    token.line,
                    format!("fractional `{}` (use whole pixels)", token.text),
                ));
            }
        }
    }
}

/// `x:` / `y:` halving a length outside `round()` / `floor()` / `ceil()`:
/// centering on an odd size lands on a half pixel.
pub struct RoundedCentering;

impl Rule for RoundedCentering {
    fn name(&self) -> &str {
        "rounded-centering"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            for binding in &element.bindings {
                if (binding.name == "x" || binding.name == "y") && has_unrounded_half(binding) {
                    findings.push(Finding::new(
                        self,
                        file,
                        binding.line,
                        format!(
                            "`{}: {}` halves without rounding (wrap in `round((...) / 1px) * 1px`)",
                            binding.name, binding.text
                        ),
                    ));
                }
            }
        });
    }
}

/// A `/ 2` not inside a rounding call's arguments.
fn has_unrounded_half(binding: &BindingNode) -> bool {
    // One entry per open parenthesis: does it open a rounding call?
    let mut parens: Vec<bool> = Vec::new();
    let tokens = &binding.tokens;
    for (i, token) in tokens.iter().enumerate() {
        if token.is_punct("(") {
            let call = i > 0
                && tokens[i - 1].kind == TokenKind::Ident
                && matches!(tokens[i - 1].text.as_str(), "round" | "floor" | "ceil");
            parens.push(call);
        } else if token.is_punct(")") {
            parens.pop();
        } else if token.is_punct("/")
            && tokens.get(i + 1).and_then(|t| t.number()) == Some((2.0, ""))
            && !parens.contains(&true)
        {
            return true;
        }
    }
    false
}

/// A direct child of a padded `HorizontalLayout` / `VerticalLayout` sized
/// with `parent.width` / `parent.height`: that is the layout's outer size,
/// so the child overflows the padding.
pub struct ParentSizeInPaddedLayout;

impl Rule for ParentSizeInPaddedLayout {
    fn name(&self) -> &str {
        "parent-size-in-padded-layout"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            let is_layout = LAYOUTS.iter().any(|l| element.is(l));
            let padded = element
                .bindings
                .iter()
                .any(|b| PADDINGS.contains(&b.name.as_str()) && !matches!(b.text.as_str(), "0" | "0px"));
            if !(is_layout && padded) {
                return;
            }
            for child in &element.children {
                for (prop, member) in [("width", "width"), ("height", "height")] {
                    if let Some(binding) = child.binding(prop).filter(|b| b.reads_parent(member)) {
                        findings.push(Finding::new(
                            self,
                            file,
                            binding.line,
                            format!(
                                "`{}` in padded `{}` uses `{}: {}` (use `100%` or leave it to the layout)",
                                child.label(),
                                element.label(),
                                prop,
                                binding.text
                            ),
                        ));
                    }
                }
            }
        });
    }
}

/// Children of a `HorizontalLayout` must fill its height (so their own
/// content can center) or be wrapped in a centering layout: a fixed-height
/// child sticks to the top. `y:` is ignored by the layout.
///
/// [`fixed_widgets_in`](Self::fixed_widgets_in) adds slot-like components
/// (which lay their children out horizontally) and fixed-height widgets
/// that must not be placed in them directly.
#[derive(Default)]
pub struct HorizontalLayoutCentering {
    hosts: Vec<String>,
    fixed: Vec<String>,
}

impl HorizontalLayoutCentering {
    pub fn fixed_widgets_in(
        mut self,
        hosts: impl IntoIterator<Item = impl Into<String>>,
        widgets: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.hosts.extend(hosts.into_iter().map(Into::into));
        self.fixed.extend(widgets.into_iter().map(Into::into));
        self
    }
}

impl Rule for HorizontalLayoutCentering {
    fn name(&self) -> &str {
        "hl-centering"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            if element.is("HorizontalLayout") {
                for child in &element.children {
                    if let Some(y) = child.binding("y") {
                        findings.push(Finding::new(
                            self,
                            file,
                            y.line,
                            format!("`{}` sets `y:` inside `HorizontalLayout` (the layout overrides it)", child.label()),
                        ));
                    }
                    if !stretches_vertically(child) {
                        findings.push(Finding::new(
                            self,
                            file,
                            child.line,
                            format!(
                                "`{}` inside `HorizontalLayout` does not fill its height (wrap in `VerticalLayout {{ alignment: center; }}` or use `height: 100%`)",
                                child.label()
                            ),
                        ));
                    }
                }
            }
            if self.hosts.iter().any(|h| element.is(h)) {
                for child in &element.children {
                    if self.fixed.iter().any(|w| child.is(w)) && child.binding("y").is_none() {
                        findings.push(Finding::new(
                            self,
                            file,
                            child.line,
                            format!(
                                "`{}` placed directly in `{}` (wrap in `VerticalLayout {{ alignment: center; }}`)",
                                child.label(),
                                element.label()
                            ),
                        ));
                    }
                }
            }
        });
    }
}

fn fills_height(element: &ElementNode) -> bool {
    element
        .binding("height")
        .is_some_and(|h| h.text.contains("100%") || h.reads_parent("height"))
}

fn has_fixed_height(element: &ElementNode) -> bool {
    element.binding("height").is_some_and(|h| {
        !h.text.contains("100%")
            && !h.text.contains("preferred-height")
            && !h.reads_parent("height")
            && h.text != "0px"
    })
}

fn stretches_vertically(element: &ElementNode) -> bool {
    ["VerticalLayout", "HorizontalLayout", "Text", "TextInput"]
        .iter()
        .any(|t| element.is(t))
        || (element.is("Rectangle") && !has_fixed_height(element))
        || fills_height(element)
        || matches!(element.binding_text("vertical-stretch"), Some("1" | "1.0"))
}

/// `Text` that can be clipped horizontally must elide or wrap: inside a
/// `HorizontalLayout` that (or whose parent) clips, or directly inside an
/// exported component that clips and lays `@children` out in a
/// `HorizontalLayout`.
pub struct ClippedTextElides;

impl Rule for ClippedTextElides {
    fn name(&self) -> &str {
        "clipped-text-elides"
    }

    fn check(&self, file: &SourceFile, files: &[SourceFile], findings: &mut Vec<Finding>) {
        let hosts: HashSet<&str> = files
            .iter()
            .flat_map(|f| &f.components)
            .filter(|c| {
                c.exported
                    && clips(&c.root)
                    && c.root
                        .children
                        .iter()
                        .any(|ch| ch.is("HorizontalLayout") && ch.children_placeholder)
            })
            .map(|c| c.name.as_str())
            .collect();

        file.walk(|element, ancestors| {
            if !element.is("Text") {
                return;
            }
            let Some(parent) = ancestors.last() else {
                return;
            };
            let grandparent = ancestors.len().checked_sub(2).map(|i| ancestors[i]);
            let clipped_layout =
                parent.is("HorizontalLayout") && (clips(parent) || grandparent.is_some_and(clips));
            let clipped_host = parent
                .type_name
                .as_deref()
                .is_some_and(|t| hosts.contains(t));
            if !(clipped_layout || clipped_host) {
                return;
            }
            let elides = element.binding_text("overflow") == Some("elide");
            let wraps = element.binding_text("wrap") == Some("word-wrap");
            if !elides && !wraps {
                findings.push(Finding::new(
                    self,
                    file,
                    element.line,
                    format!(
                        "`{}` inside clipped `{}` needs `overflow: elide` or `wrap: word-wrap`",
                        element.label(),
                        parent.label()
                    ),
                ));
            }
        });
    }
}

fn clips(element: &ElementNode) -> bool {
    element.binding_text("clip") == Some("true")
}

/// `Text` / `TextInput` placed freely in a `Rectangle` / `TouchArea` that
/// positions or aligns itself (`vertical-alignment: center`, `x:`,
/// `width:`) without a height: its height defaults to the text's, so
/// vertical centering does nothing and it sits at the top.
pub struct CenteredTextHeight;

impl Rule for CenteredTextHeight {
    fn name(&self) -> &str {
        "centered-text-height"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            if !(element.is("Rectangle") || element.is("TouchArea")) {
                return;
            }
            for child in &element.children {
                if !(child.is("Text") || child.is("TextInput")) {
                    continue;
                }
                let positioned = child.binding_text("vertical-alignment") == Some("center")
                    || child.binding("x").is_some()
                    || child.binding("width").is_some();
                if positioned && !fills_height(child) && child.binding("y").is_none() {
                    findings.push(Finding::new(
                        self,
                        file,
                        child.line,
                        format!(
                            "`{}` inside `{}` is positioned without `height: 100%` / `parent.height` or `y:`",
                            child.label(),
                            element.label()
                        ),
                    ));
                }
            }
        });
    }
}

/// `Text { text: "..." }` literals containing glyphs that stand in for UI
/// controls (close crosses, chevrons, ...), which should be icons.
pub struct ForbiddenGlyphs {
    glyphs: Vec<char>,
}

impl ForbiddenGlyphs {
    pub fn new(glyphs: impl IntoIterator<Item = char>) -> Self {
        Self {
            glyphs: glyphs.into_iter().collect(),
        }
    }
}

impl Rule for ForbiddenGlyphs {
    fn name(&self) -> &str {
        "ui-glyph-text"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            if !element.is("Text") {
                return;
            }
            let Some(text) = element.binding("text") else {
                return;
            };
            for token in text.tokens.iter().filter(|t| t.kind == TokenKind::String) {
                if let Some(glyph) = token.text.chars().find(|c| self.glyphs.contains(c)) {
                    findings.push(Finding::new(
                        self,
                        file,
                        token.line,
                        format!("text uses UI control glyph `{glyph}` (use an `Icon`)"),
                    ));
                }
            }
        });
    }
}
