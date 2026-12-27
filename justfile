# Essential Rust workflow tasks.

# List available recipes.
default:
    @just --list

# Install anchr from this tree into ~/.cargo/bin.
install:
    cargo install --path . --locked --force

# Run the CLI, e.g. `just run check`.
run *args:
    @cargo run --quiet -- {{ args }}

# Run tests with nextest.
[positional-arguments]
test *args:
    cargo nextest run "$@"

# Lint all targets (pedantic + strict).
clippy:
    cargo clippy --all-targets -- -D warnings

# Format all code.
fmt:
    cargo fmt --all

# Check the docs build with no warnings.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items

# Show line coverage summary.
coverage:
    cargo llvm-cov nextest --no-fail-fast

# Run the full local quality gate.
gate:
    cargo fmt --all -- --check
    just clippy
    just doc
    RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-D warnings" cargo nextest run --no-fail-fast

# List source files over 30k.
large-files:
    #!/usr/bin/env bash
    set -euo pipefail
    found=$(find src -type f -name '*.rs' -size +30k || true)
    if [ -z "$found" ]; then
        echo "(no source files over 30k)"
    else
        echo "$found" | xargs wc -lc | grep -v ' total$' | sort -rnk2 \
            | awk '{printf "  %6s lines  %7.1f KB  %s\n",$1,$2/1024,$3}'
    fi

# Clear temporary files from ./tmp.
tmp:
    @mkdir -p tmp
    @find tmp -maxdepth 1 -type f -delete
