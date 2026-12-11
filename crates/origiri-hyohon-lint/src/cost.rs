//! What an app compiles to, held to a recorded baseline.

use std::fmt;
use std::path::{Path, PathBuf};

/// Set to rewrite a [`CostBaseline`] file with the counts measured now.
pub const UPDATE_COST_ENV: &str = "HYOHON_UPDATE_COST";

/// What one instance of a component creates (see [`crate::compiled_cost`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    pub items: usize,
    pub properties: usize,
    pub bindings: usize,
    pub two_way_bindings: usize,
    pub change_callbacks: usize,
    pub animations: usize,
}

impl Cost {
    /// `(name, value)` of every count, in file order.
    fn fields(&self) -> [(&'static str, usize); 6] {
        [
            ("items", self.items),
            ("properties", self.properties),
            ("bindings", self.bindings),
            ("two_way_bindings", self.two_way_bindings),
            ("change_callbacks", self.change_callbacks),
            ("animations", self.animations),
        ]
    }

    fn parse(text: &str) -> Option<Self> {
        let mut cost = Cost::default();
        for pair in text.split_whitespace() {
            let (name, value) = pair.split_once('=')?;
            let value = value.parse().ok()?;
            match name {
                "items" => cost.items = value,
                "properties" => cost.properties = value,
                "bindings" => cost.bindings = value,
                "two_way_bindings" => cost.two_way_bindings = value,
                "change_callbacks" => cost.change_callbacks = value,
                "animations" => cost.animations = value,
                _ => return None,
            }
        }
        Some(cost)
    }
}

impl std::ops::AddAssign for Cost {
    fn add_assign(&mut self, other: Self) {
        self.items += other.items;
        self.properties += other.properties;
        self.bindings += other.bindings;
        self.two_way_bindings += other.two_way_bindings;
        self.change_callbacks += other.change_callbacks;
        self.animations += other.animations;
    }
}

impl fmt::Display for Cost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields = self.fields();
        for (i, (name, value)) in fields.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{name}={value}")?;
        }
        Ok(())
    }
}

/// A file of recorded costs, one `Name: items=.. properties=.. ...` line per
/// component; `#` lines are notes (the reasons for past rises) and are kept
/// when the file is rewritten.
///
/// It is a ratchet: any count that differs from the file fails, a fall as
/// much as a rise, so the file always holds the current cost and every rise
/// is a reviewed diff. A rise above `review` (a fraction: 0.005 = 0.5%) is
/// flagged as one that calls for a redesign rather than a new baseline.
pub struct CostBaseline {
    path: PathBuf,
    review: f64,
}

impl CostBaseline {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            review: 0.005,
        }
    }

    /// The rise, as a fraction of the recorded count, above which a change
    /// should be redesigned rather than recorded.
    pub fn review_above(mut self, fraction: f64) -> Self {
        self.review = fraction;
        self
    }

    /// Compares `measured` with the file (or rewrites the file when
    /// [`UPDATE_COST_ENV`] is set). Panics with every difference.
    #[track_caller]
    pub fn assert(&self, measured: &[(String, Cost)]) {
        if std::env::var_os(UPDATE_COST_ENV).is_some() {
            self.write(measured);
            return;
        }
        let recorded = read(&self.path);
        let mut problems = Vec::new();
        for (name, cost) in measured {
            let Some(old) = recorded.iter().find(|(n, _)| n == name).map(|(_, c)| c) else {
                problems.push(format!("{name}: not recorded ({cost})"));
                continue;
            };
            for ((field, new), (_, was)) in cost.fields().into_iter().zip(old.fields()) {
                if new == was {
                    continue;
                }
                let change = (new as f64 - was as f64) / (was.max(1) as f64);
                let note = if change > self.review {
                    " -- above the review line: redesign rather than record"
                } else if change > 0.0 {
                    " -- a rise: record it with a `#` note saying why"
                } else {
                    " -- a fall: record it"
                };
                problems.push(format!(
                    "{name}.{field}: {was} -> {new} ({:+.2}%){note}",
                    change * 100.0
                ));
            }
        }
        for (name, _) in &recorded {
            if !measured.iter().any(|(n, _)| n == name) {
                problems.push(format!("{name}: recorded but no longer measured"));
            }
        }
        assert!(
            problems.is_empty(),
            "compiled cost differs from {}:\n{}\n(rewrite it with {UPDATE_COST_ENV}=1)",
            self.path.display(),
            problems.join("\n")
        );
    }

    fn write(&self, measured: &[(String, Cost)]) {
        let notes: Vec<String> = std::fs::read_to_string(&self.path)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with('#'))
            .map(str::to_string)
            .collect();
        let mut out = notes.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        for (name, cost) in measured {
            out.push_str(&format!("{name}: {cost}\n"));
        }
        std::fs::write(&self.path, out).unwrap_or_else(|e| panic!("{}: {e}", self.path.display()));
    }
}

/// The `(name, cost)` lines of a baseline file (none if it is missing).
fn read(path: &Path) -> Vec<(String, Cost)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let (name, counts) = line.split_once(':')?;
            Some((name.trim().to_string(), Cost::parse(counts)?))
        })
        .collect()
}
