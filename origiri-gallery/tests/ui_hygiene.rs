use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use origiri_gallery::{AppWindow, gallery, snapshot};
use slint::{ComponentHandle, Model};

const SPACING_PROPS: &[&str] = &[
    "padding",
    "padding-left",
    "padding-right",
    "padding-top",
    "padding-bottom",
    "spacing",
];

fn collect_slint_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read directory {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("failed to read entry in {}: {e}", dir.display()));
        let path = entry.path();
        if path.is_dir() {
            collect_slint_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("slint") {
            out.push(path);
        }
    }
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Returns `true` if `code` assigns a watched spacing/padding property to an
/// expression containing a non-zero `px` literal.
fn line_has_raw_px_spacing(code: &str) -> bool {
    let bytes = code.as_bytes();
    for &prop in SPACING_PROPS {
        let mut search_from = 0;
        while let Some(rel_idx) = code[search_from..].find(prop) {
            let start = search_from + rel_idx;
            let end = start + prop.len();
            search_from = end;

            // Ensure `prop` is a standalone property name (not `cell-spacing`, etc.).
            if start > 0 && is_ident_char(bytes[start - 1]) {
                continue;
            }
            if end < bytes.len() && is_ident_char(bytes[end]) {
                continue;
            }

            let after_prop = code[end..].trim_start();
            let Some(rhs) = after_prop.strip_prefix(':') else {
                continue;
            };
            let expr = rhs.split(';').next().unwrap_or(rhs);
            if expr_has_nonzero_px(expr) {
                return true;
            }
        }
    }
    false
}

/// Returns `true` if `expr` contains a numeric `px` literal whose value is non-zero.
fn expr_has_nonzero_px(expr: &str) -> bool {
    let bytes = expr.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let num_start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if expr[i..].starts_with("px") {
                let after_px = i + 2;
                if after_px == bytes.len() || !is_ident_char(bytes[after_px]) {
                    let val: f64 = expr[num_start..i].parse().unwrap_or(1.0);
                    if val != 0.0 {
                        return true;
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

#[test]
fn slint_spacing_and_padding_use_tokens() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .expect("origiri-gallery must live inside workspace root");

    let scan_dirs = [
        manifest_dir.join("ui"),
        workspace_root.join("crates/origiri/ui/widgets"),
    ];

    let mut files = Vec::new();
    for dir in &scan_dirs {
        assert!(dir.is_dir(), "expected UI directory at {}", dir.display());
        collect_slint_files(dir, &mut files);
    }
    files.sort();
    assert!(!files.is_empty(), "expected .slint files to scan");

    let mut violations = Vec::new();
    for path in files {
        let content = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let rel = path.strip_prefix(workspace_root).unwrap_or(&path);

        for (idx, raw_line) in content.lines().enumerate() {
            if raw_line.contains("// lint-allow:") {
                continue;
            }
            let code = raw_line.split("//").next().unwrap_or("");
            if line_has_raw_px_spacing(code) {
                violations.push(format!("{}:{}: {}", rel.display(), idx + 1, raw_line.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Found unapproved raw `px` padding/spacing literals (use `Tokens.spacing-*` or `// lint-allow: <reason>`):\n{}",
        violations.join("\n")
    );
}

#[test]
fn headless_render_and_layout_invariants() {
    let window = snapshot::init_software_platform().expect("init software platform");
    let app = AppWindow::new().expect("create AppWindow");
    let _ctx = gallery::setup_app(&app);
    app.show().expect("show AppWindow");

    let sizes: &[(u32, u32, &str)] = &[
        (1040, 760, "desktop"),
        (640, 760, "narrow"),
    ];

    for &(width, height, label) in sizes {
        for tab in 0..=6 {
            app.set_current_tab(tab);
            let buffer = snapshot::render_settled_frame(&window, width, height);

            assert_eq!(
                buffer.len(),
                (width as usize) * (height as usize),
                "unexpected buffer length on tab {tab} ({label})"
            );

            let mut distinct = HashSet::new();
            for px in &buffer {
                distinct.insert((px.r, px.g, px.b));
                if distinct.len() >= 16 {
                    break;
                }
            }
            assert!(
                distinct.len() >= 8,
                "tab {tab} ({label} {width}x{height}) rendered blank or near-blank ({} distinct colors)",
                distinct.len()
            );

            if tab == 2 {
                let cells = app.get_pane_cells();
                assert!(
                    cells.row_count() > 0,
                    "pane_cells must be populated on PanePage ({label})"
                );
                for (i, cell) in cells.iter().enumerate() {
                    assert!(
                        cell.width > 0.0 && cell.height > 0.0,
                        "pane_cells[{i}] ({label}) has non-positive size: {}x{}",
                        cell.width,
                        cell.height
                    );
                    assert!(
                        cell.x >= 0.0 && cell.y >= 0.0,
                        "pane_cells[{i}] ({label}) has negative origin: ({}, {})",
                        cell.x,
                        cell.y
                    );
                    assert!(
                        cell.x + cell.width <= (width as f32) + 1.0
                            && cell.y + cell.height <= (height as f32) + 1.0,
                        "pane_cells[{i}] ({label}) exceeds viewport {width}x{height}: rect=({}, {}, {}, {})",
                        cell.x,
                        cell.y,
                        cell.width,
                        cell.height
                    );
                }
            }
        }
    }
}
