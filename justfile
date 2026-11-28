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

# Run UI hygiene lint/layout tests and workspace typecheck.
ui-check:
    cargo test -p origiri-gallery --test ui_hygiene
    cargo check --workspace
