//! `origiri-hyohon-lint`: source-level checks for Slint files, the static
//! companion of `origiri-hyohon`'s runtime observations.
//!
//! - [`exported_components`] lists a library's API (for hyohon coverage).
//! - [`Lint`] runs [`Rule`]s over the syntax tree of every `.slint` file
//!   under some directories; [`rules`] has the built-in ones. Rules see an
//!   owned model ([`syntax`]), not the compiler's types.
//!
//! Everything that needs Slint's (internal, unversioned) compiler goes
//! through the `compiler` module.

mod compiler;
mod lint;
pub mod rules;
pub mod syntax;

pub use compiler::exported_components;
pub use lint::{Finding, Lint, LintReport, Rule};
