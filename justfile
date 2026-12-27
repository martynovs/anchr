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

# Validate architecture/*.c4 with LikeC4 and update Mermaid blocks in mdbook/architecture.md.
# Modes: `just architecture` (update), `check` (verify freshness), `ui` (live viewer), `build` (static UI).
architecture mode="":
    #!/usr/bin/env bash
    set -euo pipefail
    [ -z "{{ mode }}" ] || [ "{{ mode }}" = check ] || [ "{{ mode }}" = ui ] || [ "{{ mode }}" = build ] \
        || { echo "use: just architecture [check|ui|build]" >&2; exit 1; }
    if likec4 --version >/dev/null 2>&1; then
        likec4_cmd=(likec4)
    else
        likec4_cmd=(mise x npm:likec4 -- likec4)
    fi
    if [ "{{ mode }}" = "ui" ]; then
        exec "${likec4_cmd[@]}" start --no-use-dot architecture
    fi
    if [ "{{ mode }}" = "build" ]; then
        rm -rf tmp/architecture-ui
        exec "${likec4_cmd[@]}" build --no-use-dot --no-build-webcomponent architecture -o tmp/architecture-ui
    fi
    "${likec4_cmd[@]}" validate architecture
    rm -rf tmp/architecture && mkdir -p tmp/architecture
    "${likec4_cmd[@]}" gen mermaid --no-use-dot architecture -o tmp/architecture
    page="mdbook/reference/architecture.md"
    for view in index components; do
        mmd="tmp/architecture/${view}.mmd"
        if [ ! -f "$mmd" ]; then
            echo "architecture: missing generated $mmd" >&2
            exit 1
        fi
        begin="<!-- generated:begin architecture-${view} -->"
        end="<!-- generated:end architecture-${view} -->"
        out="tmp/architecture/${view}.page.md"
        awk -v begin="$begin" -v end="$end" -v mmd="$mmd" '
            $0 == begin {
                print
                print "```mermaid"
                while ((getline line < mmd) > 0) print line
                close(mmd)
                print "```"
                skip = 1
                next
            }
            $0 == end { skip = 0; print; next }
            !skip { print }
        ' "$page" > "$out"
        if [ "{{ mode }}" = "check" ]; then
            if ! diff -u "$page" "$out" >/dev/null; then
                echo "architecture: $page block architecture-${view} is stale; run just architecture" >&2
                exit 1
            fi
        else
            mv "$out" "$page"
        fi
    done

# Download the JUnit XML artifact from the latest completed GitHub CI run on the configured
# `[forge].branch` (or an explicit `branch` override, e.g. for a PR).
ci-junit dest="tmp/ci-junit" branch="":
    #!/usr/bin/env bash
    set -euo pipefail
    branch="{{ branch }}"
    if [ -z "$branch" ]; then
        branch=$(awk '
            /^\[forge\]/ { in_forge = 1; next }
            /^\[/ { in_forge = 0 }
            in_forge && /^[[:space:]]*branch[[:space:]]*=/ {
                sub(/^[^=]*=[[:space:]]*"/, ""); sub(/".*$/, ""); print; exit
            }
        ' anchr.toml 2>/dev/null || true)
        branch="${branch:-main}"
    fi
    rm -rf "{{ dest }}" && mkdir -p "{{ dest }}"
    run_id=$(gh run list --workflow ci.yml --branch "$branch" --status completed --limit 1 --json databaseId --jq '.[0].databaseId')
    if [ -z "$run_id" ] || [ "$run_id" = "null" ]; then
        echo "error: no completed ci.yml run found on branch '$branch'" >&2
        exit 1
    fi
    gh run download "$run_id" --name junit --dir "{{ dest }}"

# Build the mdBook into tmp/mdbook using real JUnit XML from the configured (or overridden) branch.
mdbook dest="tmp/mdbook" branch="":
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --quiet
    just ci-junit tmp/ci-junit "{{ branch }}"
    cmd="anchr mdbook --junit $(pwd)/tmp/ci-junit"
    if [ -n "{{ branch }}" ]; then
        cmd="anchr mdbook --branch {{ branch }} --junit $(pwd)/tmp/ci-junit"
    fi
    run_mdbook() {
        PATH="$(pwd)/target/debug:$PATH" \
            MDBOOK_PREPROCESSOR__ANCHR__COMMAND="$cmd" \
            mdbook build mdbook --dest-dir "$(pwd)/{{ dest }}"
    }
    if mdbook-pele --version >/dev/null 2>&1; then
        [ -f mdbook/pele.global.js ] || mdbook-pele install mdbook
        run_mdbook
    else
        mise x github:ld3z/mdbook-pele@0.1.2 -- bash -c '
            set -euo pipefail
            [ -f mdbook/pele.global.js ] || mdbook-pele install mdbook
            PATH="'"$(pwd)"'/target/debug:$PATH" \
                MDBOOK_PREPROCESSOR__ANCHR__COMMAND="'"$cmd"'" \
                mdbook build mdbook --dest-dir "'"$(pwd)/{{ dest }}"'"
        '
    fi

# Serve the mdBook locally using real JUnit XML from the configured (or overridden) branch.
mdbook-serve branch="":
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --quiet
    just ci-junit tmp/ci-junit "{{ branch }}"
    cmd="anchr mdbook --junit $(pwd)/tmp/ci-junit"
    if [ -n "{{ branch }}" ]; then
        cmd="anchr mdbook --branch {{ branch }} --junit $(pwd)/tmp/ci-junit"
    fi
    if mdbook-pele --version >/dev/null 2>&1; then
        [ -f mdbook/pele.global.js ] || mdbook-pele install mdbook
        PATH="$(pwd)/target/debug:$PATH" \
            MDBOOK_PREPROCESSOR__ANCHR__COMMAND="$cmd" \
            mdbook serve mdbook --open
    else
        mise x github:ld3z/mdbook-pele@0.1.2 -- bash -c '
            set -euo pipefail
            [ -f mdbook/pele.global.js ] || mdbook-pele install mdbook
            PATH="'"$(pwd)"'/target/debug:$PATH" \
                MDBOOK_PREPROCESSOR__ANCHR__COMMAND="'"$cmd"'" \
                mdbook serve mdbook --open
        '
    fi

# Clear temporary files from ./tmp.
tmp:
    @mkdir -p tmp
    @find tmp -maxdepth 1 -type f -delete
