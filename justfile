# Development tasks.
default:
    @just --list

#[ Documentation ]

# Generate and update all derived documentation across the workspace.
docs:
    tomet export .
    tomet format -i .

# Check that all documents parse, format cleanly, and match export targets.
docs-check:
    tomet check .
    tomet format --check .
    tomet export --check .
    @if [ -f .writ.tmt ] && command -v twrit >/dev/null 2>&1; then \
        twrit check .; \
    fi

#[ UI & Gallery ]

# Render offscreen PNG snapshots of all gallery tabs.
gallery-snapshots out_dir="/tmp/origiri-gallery-snapshots":
    cargo run -p origiri-gallery -- --snapshot {{out_dir}}

# Update golden VRT snapshots (gallery tabs and hyohon specimens).
update-snapshots:
    ORIGIRI_UPDATE_SNAPSHOTS=1 cargo test -p origiri-gallery --test ui_hygiene golden_snapshots_match
    HYOHON_UPDATE=1 cargo test -p origiri-gallery --test hyohon

# Run the hyohon specimen suite; `filter` limits it to matching specimen names.
specimens filter="":
    HYOHON_FILTER={{filter}} cargo test -p origiri-gallery --test hyohon

# Accept the current hyohon findings into origiri-gallery/tests/hyohon.baseline.
update-specimen-baseline:
    HYOHON_UPDATE_BASELINE=1 cargo test -p origiri-gallery --test hyohon

# Run UI hygiene lint/layout tests and workspace typecheck.
ui-check:
    cargo test -p origiri-gallery --test lint --test ui_hygiene --test dialogs
    cargo test -p origiri-gallery --test hyohon
    cargo test -p origiri-hyohon -p origiri-hyohon-lint
    cargo check --workspace
