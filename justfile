# Essential Rust workflow tasks adopted from wrq.

crap_excludes := "--exclude '**/tests/**'"
crap_threshold := shell("v=$(sed -nE 's/^threshold[[:space:]]*=[[:space:]]*([0-9]+).*/\\1/p' .cargo-crap.toml 2>/dev/null | head -n1); echo ${v:-30}")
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

# Check the docs build with no warnings.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items

# Generate a CRAP report.
crap:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    cargo llvm-cov --lcov --output-path tmp/lcov.info
    cargo crap --lcov tmp/lcov.info {{ crap_excludes }}

# Gate CRAP against the committed baseline.
crap-ci:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    if [ -z "${REUSE_LCOV:-}" ]; then
        cargo llvm-cov --lcov --output-path tmp/lcov.info
    fi
    cargo crap --lcov tmp/lcov.info {{ crap_excludes }} \
        --baseline .cargo-crap.json --format json --output tmp/crap-delta.json
    BAD=$(jq --argjson t {{ crap_threshold }} \
        '[.entries[] | select(.status == "regressed" or (.status == "new" and .crap > $t))] | length' \
        tmp/crap-delta.json)
    if [ "$BAD" -gt 0 ]; then
        echo "CRAP gate FAILED: $BAD offending entries (regressed or new-over-threshold)"
        jq --argjson t {{ crap_threshold }} \
            '.entries | map(select(.status == "regressed" or (.status == "new" and .crap > $t))) | sort_by(-.crap) | .[] | {status, function, file, line, crap, cyclomatic, coverage}' \
            tmp/crap-delta.json
        exit 1
    fi
    echo "CRAP gate PASSED: no regressions, no new over-threshold functions"

# Regenerate the committed CRAP baseline.
crap-baseline:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    cargo llvm-cov --lcov --output-path tmp/lcov.info
    cargo crap --lcov tmp/lcov.info {{ crap_excludes }} \
        --format json --output tmp/crap-full.json
    WS_ROOT="$(pwd)"
    jq --argjson t {{ crap_threshold }} --arg ws "$WS_ROOT/" \
        '.entries |= (map(select(.crap > $t)) | map(.file |= sub("^" + $ws; "")))
         | if has("diagnostics") then
               .diagnostics.lcov_only.examples |= map(sub("^" + $ws; ""))
             | .diagnostics.source_only.examples |= map(sub("^" + $ws; ""))
           else . end' \
        tmp/crap-full.json > .cargo-crap.json
    echo "Wrote .cargo-crap.json with $(jq '.entries | length' .cargo-crap.json) over-threshold entries"

# Check the per-function coverage floor.
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ cov_setup }}
    if [ -z "${REUSE_LCOV:-}" ]; then
        cargo llvm-cov clean
        cargo llvm-cov nextest --no-fail-fast --no-report
        cargo llvm-cov report --lcov --output-path tmp/lcov.info >/dev/null
    fi
    cargo crap --lcov tmp/lcov.info {{ crap_excludes }} --format json --output tmp/crap-now.json >/dev/null
    UNDER=$(jq --argjson f {{ cov_floor }} -r '[.entries[]|select(.coverage<$f)]|length' tmp/crap-now.json)
    if [ "$UNDER" -gt 0 ]; then
        echo "Coverage floor FAILED: $UNDER function(s) below {{ cov_floor }}%"
        jq --argjson f {{ cov_floor }} -r '.entries[]|select(.coverage<$f)|"  \(.coverage)%  \(.function)  [\(.file|sub(".*/";""))]"' tmp/crap-now.json | sort -n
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
    just doc
    cargo llvm-cov clean
    RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-D warnings" cargo llvm-cov nextest --no-fail-fast --no-report
    cargo llvm-cov report --lcov --output-path tmp/lcov.info
    REUSE_LCOV=1 just crap-ci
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

# Clear temporary files from ./tmp.
tmp:
    @mkdir -p tmp
    @find tmp -maxdepth 1 -type f -delete
