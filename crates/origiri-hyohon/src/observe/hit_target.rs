use super::{Findings, Observation};
use crate::element::POINTER_TYPES;
use crate::frame::Frame;

/// Reports pointer targets smaller than `min` logical px in either
/// dimension (WCAG 2.5.8 uses 24px). Checked on primary frames.
///
/// Targets that are thin by design (window resize edges, splitter grips
/// sitting on a border) are declared with [`HitTarget::exempt`] instead of
/// baselined: the baseline is for problems to fix.
pub struct HitTarget {
    pub min: f32,
    exempt: Vec<String>,
}

impl Default for HitTarget {
    fn default() -> Self {
        Self {
            min: 24.0,
            exempt: Vec::new(),
        }
    }
}

impl HitTarget {
    /// Exempts targets: each entry is an element label (`TableView::grip`)
    /// or a component name (`ResizeEdges`, covering every
    /// `ResizeEdges::...` element).
    pub fn exempt(mut self, entries: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.exempt.extend(entries.into_iter().map(Into::into));
        self
    }
}

impl Observation for HitTarget {
    fn rule(&self) -> &'static str {
        "hit-target"
    }

    fn observe(&mut self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        if !frame.primary {
            return;
        }
        let targets = frame
            .elements
            .iter()
            .filter(|e| !e.is_empty() && POINTER_TYPES.iter().any(|t| e.is_a(t)))
            .filter(|e| !self.exempt.iter().any(|entry| e.is_part_of(entry)));
        for e in targets {
            if e.width < self.min || e.height < self.min {
                findings.report(
                    format!("{}/{}", frame.specimen.name, e.label),
                    format!(
                        "pointer target `{}` is {}x{}, below the {}px minimum",
                        e.label, e.width, e.height, self.min
                    ),
                );
            }
        }
    }
}
