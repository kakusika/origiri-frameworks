use std::collections::HashMap;
use std::path::PathBuf;

use origiri_hyohon_lint::{Cost, CostBaseline, compiled_cost};

fn app() -> Vec<(String, Cost)> {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cost/app.slint");
    compiled_cost(&file, &HashMap::new()).unwrap()
}

#[test]
fn counts_one_instance_with_each_template_once() {
    let cost = app();
    assert_eq!(cost.len(), 1);
    assert_eq!(cost[0].0, "App");
    // The window, the frame, and the repeated rectangle counted once.
    assert_eq!(cost[0].1.items, 3, "{}", cost[0].1);
    assert!(cost[0].1.bindings > 0);
}

#[test]
fn baseline_fails_on_any_difference() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cost-baseline");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cost.txt");
    let measured = app();
    let cost = measured[0].1;
    std::fs::write(&file, format!("# a note\nApp: {cost}\n")).unwrap();
    CostBaseline::new(&file).assert(&measured);

    let mut lower = cost;
    lower.items -= 1;
    std::fs::write(&file, format!("# a note\nApp: {lower}\n")).unwrap();
    let rise = std::panic::catch_unwind(|| CostBaseline::new(&file).assert(&measured)).unwrap_err();
    let message = rise.downcast_ref::<String>().unwrap();
    assert!(message.contains("App.items"), "{message}");
    assert!(message.contains("above the review line"), "{message}");
}
