# Architecture

`anchr` is a read-only verification pipeline: it never executes test suites, invokes compilers, or mutates source code. Instead, it reads three inputs — Markdown specification pages, source/proof files parsed with `tree-sitter`, and JUnit XML reports produced locally or in CI — and turns them into check findings, CLI/JSON reports, standalone HTML previews, and mdBook requirement cards.

The model lives in [architecture/anchr.c4](https://github.com/martynovs/anchr/blob/main/architecture/anchr.c4) (LikeC4). Each component declares the requirement IDs it is responsible for, for example:

```likec4
adapters = component 'Tree-Sitter Adapters' {
  metadata {
    requirements ['adapter.rust.links', 'adapter.csharp.links']
  }
}
```

Because `anchr.toml` includes `"architecture/**/*.c4"` in `sources`, `anchr` parses that file directly with `tree-sitter-likec4`. Every requirement card in this book (such as [`adapter.rust.links`](../adapters/rust.md#adapter.rust.links)) then shows `owner: anchr.adapters`, `anchr report` lists the owning component alongside any unlinked or failing requirement, and `anchr check` fails if the `.c4` model ever references a renamed or deleted requirement ID.

Developers and agents author requirements in Markdown pages and place `r[verify <id>]` markers above the tests or proofs that back them. CI pipelines run the real test suites (`cargo-nextest`, `dotnet test`, `bun test`, Playwright) and upload JUnit XML artifacts. `anchr` reads those artifacts directly — locally or downloaded from a specific branch in CI — and links every reported test location back to the configured Git forge.

<!-- generated:begin architecture-index -->
```mermaid
---
title: "System Context"
---
graph LR
  Developer@{ shape: rectangle, label: "Developer / Agent" }
  Ci@{ shape: rectangle, label: "CI Pipeline" }
  Anchr@{ shape: rectangle, label: "anchr" }
  Pages@{ shape: doc, label: "Markdown Pages" }
  Sources@{ shape: doc, label: "Tests & Proofs" }
  Junit@{ shape: doc, label: "JUnit XML" }
  Forge@{ shape: rectangle, label: "Git Forge" }
  Developer -- "`runs check / preview / mdbook`" --> Anchr
  Ci -- "`runs check & publishes book`" --> Anchr
  Developer -. "`defines requirements`" .-> Pages
  Anchr -- "`reads requirements`" --> Pages
  Developer -. "`adds verify markers`" .-> Sources
  Anchr -- "`reads links & owners`" --> Sources
  Ci -. "`uploads test results`" .-> Junit
  Anchr -- "`reads test outcomes`" --> Junit
  Anchr -- "`source file links`" --> Forge
  classDef primary fill:#3b82f6,stroke:#2563eb,color:#eff6ff
  class Developer,Ci,Anchr,Pages,Sources,Junit,Forge primary
  linkStyle 0,1,3,5,7,8 stroke:#8D8D8D
  linkStyle 2,4,6 stroke:#8D8D8D,stroke-dasharray:8 4
```
<!-- generated:end architecture-index -->

Inside `anchr`, data flows left to right through six focused components with no cyclic dependencies:

- **Config & Globs** (`src/config.rs`) loads `anchr.toml`, expands globs (including `{a,b}` / `{,x}` brace patterns), infers each source file's language adapter from its extension, and resolves `[forge]` URLs for the configured or overridden `--branch`.
- **Page Scanner** (`src/pages.rs`) scans Markdown pages for heading (`` #### `<id>` ``) and inline (`r[<id>]`) requirement markers while ignoring fenced code blocks, rejecting malformed IDs, duplicates, and markers without a following paragraph.
- **Tree-Sitter Adapters** (`src/adapters/`) parse Rust, C#, JS/TS, Quint, TypeSpec, TLA+, LikeC4, and Shell using bundled `tree-sitter` grammars. Test adapters produce runnable test links matched against JUnit; proof adapters produce `recorded` links; the LikeC4 adapter produces `owner` mappings without marking unlinked requirements as satisfied or recorded.
- **JUnit Reader** (`src/junit.rs`) loads and merges JUnit XML from explicit files, directories, or globs anywhere on disk, normalizing `cargo-nextest` suites, `dotnet test` (xUnit/NUnit) `classname` and parameterized `Method(...)` cases, `bun test` nested suites, Playwright `[project] › ` prefixes, and per-source-group omission checks.
- **Evaluator & Checker** (`src/evaluate.rs`, `src/check.rs`, `src/baseline.rs`) computes leaf and parent requirement states (combining passing tests and recorded proofs as `satisfied`), enforces the baseline ratchet, and validates that every marker and `.c4` owner names a real requirement.
- **Outputs** (`src/cli.rs`, `src/report.rs`, `src/preview.rs`, `src/mdbook.rs`) render CLI findings, text/JSON reports, standalone GFM HTML previews, and mdBook cards with clickable forge links.

<!-- generated:begin architecture-components -->
```mermaid
---
title: "anchr Components"
---
graph LR
  subgraph Anchr["`anchr`"]
    Anchr.Config@{ shape: rectangle, label: "Config & Globs" }
    Anchr.Page_scanner@{ shape: rectangle, label: "Page Scanner" }
    Anchr.Adapters@{ shape: rectangle, label: "Tree-Sitter Adapters" }
    Anchr.Junit_reader@{ shape: rectangle, label: "JUnit Reader" }
    Anchr.Evaluator@{ shape: rectangle, label: "Evaluator & Checker" }
    Anchr.Outputs@{ shape: rectangle, label: "Outputs (CLI / Preview / mdBook)" }
  end
  Pages@{ shape: doc, label: "Markdown Pages" }
  Sources@{ shape: doc, label: "Tests & Proofs" }
  Junit@{ shape: doc, label: "JUnit XML" }
  Forge@{ shape: rectangle, label: "Git Forge" }
  Anchr.Config -. "`page globs`" .-> Anchr.Page_scanner
  Anchr.Config -. "`source globs & adapters`" .-> Anchr.Adapters
  Anchr.Config -. "`junit globs`" .-> Anchr.Junit_reader
  Anchr.Config -. "`forge URL & branch`" .-> Anchr.Outputs
  Anchr.Page_scanner -. "`requirements`" .-> Anchr.Evaluator
  Anchr.Adapters -. "`links & owners`" .-> Anchr.Evaluator
  Anchr.Junit_reader -. "`test outcomes`" .-> Anchr.Evaluator
  Anchr.Evaluator -. "`evaluated entries`" .-> Anchr.Outputs
  Anchr.Page_scanner -- "`reads requirements`" --> Pages
  Anchr.Adapters -- "`reads links & owners`" --> Sources
  Anchr.Junit_reader -- "`reads test outcomes`" --> Junit
  Anchr.Outputs -- "`source file links`" --> Forge
  classDef primary fill:#3b82f6,stroke:#2563eb,color:#eff6ff
  class Anchr.Config,Anchr.Page_scanner,Anchr.Adapters,Anchr.Junit_reader,Pages,Sources,Anchr.Evaluator,Junit,Anchr.Outputs,Forge primary
  linkStyle 0,1,2,3,4,5,6,7 stroke:#8D8D8D,stroke-dasharray:8 4
  linkStyle 8,9,10,11 stroke:#8D8D8D
```
<!-- generated:end architecture-components -->

Both diagrams are generated from [architecture/anchr.c4](https://github.com/martynovs/anchr/blob/main/architecture/anchr.c4) via `just architecture` (`likec4 validate` + `likec4 gen mermaid`) and rendered offline in this book by `mdbook-pele`. You can also explore the [interactive LikeC4 viewer](../c4/) directly in the browser, run `just architecture check` to verify the blocks are up to date, or run `just architecture ui` locally.
