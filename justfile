# Essential Rust workflow tasks.

crap_excludes := "--exclude '**/tests/**'"
crap_threshold := "30"
cov_floor := "90"

cov_setup := '''mkdir -p tmp
if command -v llvm-profdata >/dev/null 2>&1; then
  export LLVM_COV="$(command -v llvm-cov)"
  export LLVM_PROFDATA="$(command -v llvm-profdata)"
fi'''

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

# Check CRAP score against threshold (no committed config files needed).
crap:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    if [ -z "${REUSE_LCOV:-}" ]; then
        cargo llvm-cov clean
        cargo llvm-cov nextest --no-fail-fast --no-report
        cargo llvm-cov report --lcov --output-path tmp/lcov.info >/dev/null
    fi
    cargo crap --lcov tmp/lcov.info {{ crap_excludes }} --format json --output tmp/crap.json >/dev/null
    BAD=$(jq --argjson t {{ crap_threshold }} '[.entries[] | select(.crap > $t)] | length' tmp/crap.json)
    if [ "$BAD" -gt 0 ]; then
        echo "CRAP gate FAILED: $BAD function(s) above {{ crap_threshold }}"
        jq --argjson t {{ crap_threshold }} \
            '.entries | map(select(.crap > $t)) | sort_by(-.crap) | .[] | {function, file, line, crap, cyclomatic, coverage}' \
            tmp/crap.json
        exit 1
    fi
    echo "CRAP gate PASSED: every function ≤{{ crap_threshold }}"

# Check the per-function line-coverage floor.
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    if [ -z "${REUSE_LCOV:-}" ]; then
        cargo llvm-cov clean
        cargo llvm-cov nextest --no-fail-fast --no-report
        cargo llvm-cov report --lcov --output-path tmp/lcov.info >/dev/null
    fi
    cargo crap --lcov tmp/lcov.info {{ crap_excludes }} --format json --output tmp/crap.json >/dev/null
    UNDER=$(jq --argjson f {{ cov_floor }} -r '[.entries[] | select(.coverage < $f)] | length' tmp/crap.json)
    if [ "$UNDER" -gt 0 ]; then
        echo "Coverage floor FAILED: $UNDER function(s) below {{ cov_floor }}%"
        jq --argjson f {{ cov_floor }} -r '.entries[] | select(.coverage < $f) | "  \(.coverage)%  \(.function)  [\(.file | sub(".*/";""))]"' tmp/crap.json | sort -n
        exit 1
    fi
    echo "Coverage floor PASSED: every function ≥{{ cov_floor }}% line coverage"

# Run the full local quality gate.
gate:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    cargo fmt --all -- --check
    just clippy
    cargo llvm-cov clean
    RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-D warnings" cargo llvm-cov nextest --no-fail-fast --no-report
    cargo llvm-cov report --lcov --output-path tmp/lcov.info
    REUSE_LCOV=1 just crap
    REUSE_LCOV=1 just coverage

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

# Build the Handbook into tmp/handbook using the local anchr binary.
handbook dest="tmp/handbook":
    cargo build --quiet
    PATH="$(pwd)/target/debug:$PATH" mdbook build handbook --dest-dir "$(pwd)/{{ dest }}"

# Serve the Handbook locally for review.
handbook-serve:
    cargo build --quiet
    PATH="$(pwd)/target/debug:$PATH" mdbook serve handbook --open

# Clear temporary files from ./tmp.
tmp:
    @mkdir -p tmp
    @find tmp -maxdepth 1 -type f -delete
