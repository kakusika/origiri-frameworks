use std::path::PathBuf;

/// Specimens also compiled ahead of time, so the hyohon parity test can
/// check that the interpreter renders them exactly like generated code.
const PARITY_SPECIMENS: &[&str] = &["action_button", "toggle_group", "app_text_field"];

fn main() {
    let config = origiri_build::configure(slint_build::CompilerConfiguration::new());
    slint_build::compile_with_config("ui/app.slint", config).unwrap();

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let specimens_dir = manifest_dir.join("../crates/origiri/specimens");
    for stem in PARITY_SPECIMENS {
        let input = specimens_dir.join(format!("{stem}.slint"));
        let output = out_dir.join(format!("specimen_{stem}.rs"));
        // Debug info lets `ElementHandle` see ids and types in generated code,
        // so the element trees can be compared too.
        let config = origiri_build::configure(slint_build::CompilerConfiguration::new())
            .with_debug_info(true);
        let deps = slint_build::compile_with_output_path(&input, &output, config).unwrap();
        for dep in deps {
            println!("cargo:rerun-if-changed={}", dep.display());
        }
    }
}
