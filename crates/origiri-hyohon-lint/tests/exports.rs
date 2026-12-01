use std::collections::HashMap;
use std::path::PathBuf;

#[test]
fn lists_exported_components_only() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/barrel.slint");
    let names = origiri_hyohon_lint::exported_components(&file, &HashMap::new()).unwrap();
    assert_eq!(names, vec!["Button", "Card", "Helper"]);
}

#[test]
fn reports_compile_errors() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let file = dir.join("broken.slint");
    std::fs::write(&file, "export component Broken inherits Nope { }").unwrap();
    let err = origiri_hyohon_lint::exported_components(&file, &HashMap::new()).unwrap_err();
    assert!(err.contains("does not load"), "{err}");
}
