//! `origiri-hyohon-lint`: source-level checks for Slint files, the static
//! companion of `origiri-hyohon`'s runtime observations.
//!
//! - [`exported_components`] lists a library's API (for hyohon coverage).
//! - [`compiled_cost`] counts what an app compiles to (items, properties,
//!   bindings, ...); [`CostBaseline`] holds those counts to a recorded file.
//! - [`Lint`] runs [`Rule`]s over the syntax tree of every `.slint` file
//!   under some directories; [`rules`] has the built-in ones. Rules see an
//!   owned model ([`syntax`]), not the compiler's types.
//!
//! Everything that needs Slint's (internal, unversioned) compiler goes
//! through the `compiler` module.

mod compiler;
mod cost;
mod lint;
pub mod rules;
pub mod syntax;

pub use compiler::{compiled_cost, exported_components};
pub use cost::{Cost, CostBaseline, UPDATE_COST_ENV};
pub use lint::{Finding, Lint, LintReport, Rule};
