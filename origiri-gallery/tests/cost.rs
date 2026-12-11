//! What the gallery app compiles to (items, properties, bindings, ...),
//! held to `cost.baseline`. Any change fails: a fall is recorded, a rise is
//! recorded with a `#` note saying why -- or redesigned when it crosses the
//! review line (0.5% in one change; 1% since the last review note).

use std::path::PathBuf;

use origiri_hyohon_lint::{CostBaseline, compiled_cost};

#[test]
fn app_cost_matches_the_baseline() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cost = compiled_cost(&root.join("ui/app.slint"), &origiri_build::library_paths())
        .unwrap_or_else(|e| panic!("{e}"));
    CostBaseline::new(root.join("tests/cost.baseline"))
        .review_above(0.005)
        .assert(&cost);
}
