use super::{Findings, Observation, Suite};
use crate::element::ElementSnapshot;
use crate::frame::Frame;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Declared vertical padding symmetry: in every frame where all matching
/// visible items fit within a matching container (i.e. the container is not
/// scrolled or clipping its items), the gap between the container's top edge
/// and the topmost item's top edge must match the gap between the bottommost
/// item's bottom edge and the container's bottom edge (within `tolerance`).
///
/// Selectors match an element's qualified id or its type (see
/// [`ElementSnapshot::matches`]). A declaration that matched no container/item
/// pair in the whole run is reported.
///
/// ```
/// use origiri_hyohon::observe::SymmetricPadding;
///
/// let padding = SymmetricPadding::default()
///     .vertical("MenuColumn", ["MenuColumn::row"]);
/// ```
pub struct SymmetricPadding {
    /// Allowed difference between the top and bottom gaps, logical px.
    pub tolerance: f32,
    rules: Vec<Rule>,
}

struct Rule {
    container: String,
    items: Vec<String>,
    /// Container/item groups checked so far.
    matched: AtomicUsize,
}

impl Default for SymmetricPadding {
    fn default() -> Self {
        Self {
            tolerance: 1.0,
            rules: Vec::new(),
        }
    }
}

impl SymmetricPadding {
    /// `items` inside `container` have equal top and bottom gaps.
    pub fn vertical(
        mut self,
        container: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.rules.push(Rule {
            container: container.into(),
            items: items.into_iter().map(Into::into).collect(),
            matched: AtomicUsize::new(0),
        });
        self
    }
}

fn shown(element: &ElementSnapshot) -> bool {
    !element.is_empty() && element.opacity > 0.0
}

impl Observation for SymmetricPadding {
    fn rule(&self) -> &'static str {
        "symmetric-padding"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        const EPS: f32 = 0.01;
        for rule in &self.rules {
            let containers = frame
                .elements
                .iter()
                .filter(|e| shown(e) && e.matches(&rule.container));
            for container in containers {
                let mut min_y = f32::INFINITY;
                let mut max_bottom = f32::NEG_INFINITY;
                let mut count = 0usize;

                for item in frame.elements.iter().filter(|e| {
                    !std::ptr::eq(*e, container)
                        && shown(e)
                        && rule.items.iter().any(|s| e.matches(s))
                        && e.x >= container.x - EPS
                        && e.right() <= container.right() + EPS
                        && e.y < container.bottom()
                        && e.bottom() > container.y
                }) {
                    min_y = min_y.min(item.y);
                    max_bottom = max_bottom.max(item.bottom());
                    count += 1;
                }

                if count == 0 {
                    continue;
                }

                rule.matched.fetch_add(1, Ordering::Relaxed);

                // Skip scrolled/clipped containers where items extend past the
                // container's top or bottom edge.
                if min_y < container.y - EPS || max_bottom > container.bottom() + EPS {
                    continue;
                }
                let top = min_y - container.y;
                let bottom = container.bottom() - max_bottom;
                if (top - bottom).abs() > self.tolerance {
                    findings.report(
                        frame.key_for(&container.label),
                        format!(
                            "`{}`: vertical padding is asymmetric (top gap {top}, bottom gap {bottom})",
                            container.label,
                        ),
                    );
                }
            }
        }
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        if suite.filtered {
            return;
        }
        for rule in self
            .rules
            .iter()
            .filter(|r| r.matched.load(Ordering::Relaxed) == 0)
        {
            let items = rule.items.join(", ");
            findings.report(
                format!("unmatched/{} > {items}", rule.container),
                format!(
                    "no frame shows `{}` containing any of `{items}`",
                    rule.container
                ),
            );
        }
    }
}
