# anchr

`anchr` links requirements written in Markdown pages to the tests and proofs that verify them, and reads JUnit XML to report which requirements ran and passed. It never runs tests itself.

## Install

With [mise](https://mise.jdx.dev):

```toml
[tools]
"github:martynovs/anchr" = "0.3.0"
```

Or from source: `cargo build --release`.

## Markers

**Requirement** — either a level 4–6 heading `` #### `<id>` `` (renders cleanly with `#anchor` links in GitHub, GitLab, and VS Code) or `r[<id>]` directly before a Markdown paragraph (dotted lowercase `[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)*`, unique across pages, ignored inside fenced code blocks):

```markdown
#### `gate.junit`

The default nextest profile writes `junit.xml`.
```

A **case** is a requirement whose parent id is also defined (e.g. `gate.junit.empty` under `gate.junit`). Parents take the worst state of their cases and cannot be linked directly.

**Link** — `r[verify <id>]` in a comment on its own line directly above the test or declaration (no blank line between; markers inside strings are ignored; markers above nothing fail `anchr check`):

```rust
// r[verify gate.junit]
#[test]
fn default_profile_writes_junit() {}
```

## Config (`anchr.toml`)

Paths and globs are relative to the config file's directory (`--config <path>` overrides it). Empty globs and unknown keys are errors (exit 2). Adapters are inferred from each file's extension (`.rs`, `.cs`, `.js`/`.jsx`/`.mjs`/`.cjs`/`.ts`/`.tsx`/`.mts`/`.cts`, `.qnt`, `.tla`/`.cfg`, `.tsp`, `.c4`, `.sh`/`.bash`); use `[[source]]` only when a group needs `case-words`, custom `test-attributes`, per-group `junit`, or an explicit `adapter` override.

```toml
pages = ["docs/**/*.md"]
baseline = "baseline.txt"                    # optional
junit = ["target/nextest/default/junit.xml"] # optional; default JUnit reports when --junit is omitted
sources = [
  "crates/*/src/**/*.rs",
  "crates/*/tests/**/*.rs",
  "web/**/*.test.ts",
  "e2e/**/*.spec.ts",
  "specs/**/*.qnt",
  "specs/**/*.tla",
  "specs/**/*.cfg",
  "api/**/*.tsp",
  "scripts/**/*.mjs",
]

# Optional per-glob overrides (e.g. shell case words or custom Rust test attributes):
[[source]]
globs = ["scripts/**/*.sh"]
case-words = ["check_case"]
```

## Commands

| Command | Does | Fails (exit 1) on |
|---|---|---|
| `anchr check` | validates pages, links, and baseline | any finding |
| `anchr evidence [--junit <path>...]` | evaluates links against JUnit files, directories, or globs and prints counts | any `failed`/`no-evidence` link or malformed JUnit |
| `anchr report [--json] [--junit <path>...]` | prints counts and non-satisfied requirements (or JSON) | never |
| `anchr baseline` | writes sorted unlinked requirement ids to the baseline file | never |
| `anchr preview [--out <file>] [--junit <path>...] [--branch <name>]` | renders a standalone HTML preview with status badges and forge source links | never |
| `anchr mdbook [--junit <path>...] [--branch <name>]` | mdBook preprocessor (`[preprocessor.anchr] command = "anchr mdbook"`) | never |

Exit codes: `0` clean, `1` findings/failures, `2` usage/config/IO error (including `evidence` with no JUnit).

The **baseline** is a ratchet (one id per line; missing file = empty): unlinked requirements not in it fail `check`, and baselined ids that are now linked fail `check` until removed.

## States

Worst first: `failed` → `no-evidence` → `unlinked` → `not-evaluated` → `recorded` → `satisfied` (a passing test plus a recorded proof reads `satisfied`; `recorded` applies only when recorded proofs are all a requirement has). Counts cover leaf requirements (those with no cases).

| State | Means |
|---|---|
| `satisfied` | every linked test ran in JUnit and passed |
| `failed` | a linked test failed or errored |
| `no-evidence` | suite is in JUnit but the test is missing, or a JUnit file is malformed |
| `not-evaluated` | suite not in JUnit, test skipped/ignored, or no JUnit given |
| `recorded` | linked to a non-runner proof (never fails `evidence`) |
| `unlinked` | no marker names the requirement |

## Adapters

| Adapter | Comment | Matches | Evaluation |
|---|---|---|---|
| `rust` | `//`, `///`, `/* */` | `fn` with `test-attributes` (via Cargo targets & `mod` tree) | JUnit (`cargo-nextest`) |
| `csharp` (`cs`, `c#`) | `//`, `///`, `/* */` | method with `Fact`/`Theory`/`Test`/`TestCase`/`TestMethod` (or `test-attributes`) | JUnit (`dotnet test` — xUnit, NUnit, MSTest) |
| `typescript` (`js`, `javascript`, `ts`, `mjs`) | `//`, `/* */` | `test`/`it` inside `describe`/`test.describe`, or standalone `{` block | JUnit (`bun test`, Playwright, Vitest, Jest) or `recorded` for `{` blocks |
| `quint` | `//`, `/* */` | `val` (`val`, `pure val`) | `recorded` |
| `typespec` | `//`, `/* */` | `op` or `model` (`@decorator`s allowed between) | `recorded` |
| `likec4` (`c4`) | `//`, `/* */`, `metadata { requirements ... }` | LikeC4 element or `extend` block (nested FQN) | `owner` (architecture ownership) |
| `tla` | `\*`, `(* *)` | `Name ==` / `Name ≜` in `.tla`; header/directives in `.cfg` | `recorded` |
| `shell` | `#` | command opening with a configured `case-words` entry | `recorded` |

## Development

```console
just gate   # fmt --check, strict clippy, nextest, CRAP ≤30, coverage ≥90%
```

## License

[MIT](LICENSE)
