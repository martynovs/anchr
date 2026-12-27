# Commands

| Command | Purpose | Exit 1 on |
|---|---|---|
| `anchr check` | Validate pages, links, and baseline | Any finding |
| `anchr evidence [--junit <path>...]` | Evaluate links against JUnit and print counts | Any `failed`/`no-evidence` link or malformed JUnit |
| `anchr report [--json] [--junit <path>...]` | Print counts and non-satisfied requirements | Never |
| `anchr baseline` | Write sorted unlinked requirement ids to the baseline file | Never |
| `anchr preview [--out <file>] [--junit <path>...] [--branch <name>]` | Render standalone HTML preview | Never |
| `anchr mdbook [--junit <path>...] [--branch <name>]` | Run as an mdBook preprocessor | Never |

Exit codes: `0` clean, `1` findings or evidence failures, `2` usage, config, or IO error.

#### `cli.junit-paths`

`--junit` accepts explicit file paths, directories (recursively loading all `.xml` files), or globs anywhere on disk across `evidence`, `report`, `preview`, and `mdbook`.

#### `cli.mdbook`

`anchr mdbook` implements the mdBook preprocessor protocol (`supports html` and stdin/stdout JSON chapter transformation) for both `sections` and `items` schemas.
