# Configuration

`anchr.toml` sits at the project root (or any path passed via `--config <path>`). Every path and glob in the file is resolved relative to `anchr.toml`'s directory.

#### `config.schema`

`anchr.toml` accepts `pages`, optional `baseline`, optional `junit`, flat `sources` globs (with adapter inferred from file extension), and optional `[forge]
url = "https://github.com/martynovs/anchr"   # optional; turns file:line into clickable forge links
branch = "main"                              # optional (defaults to "main"); override with --branch

[[source]]` groups for per-glob options (`case-words`, `test-attributes`, or explicit `adapter`), rejecting unknown keys and globs that match no files.

```toml
pages = ["mdbook/**/*.md"]
baseline = "baseline.txt"                    # optional
carried-by = "carried-by.json"               # optional LikeC4 element -> [req-id] JSON export
junit = ["target/nextest/default/junit.xml"] # optional
sources = [
  "src/**/*.rs",
  "tests/**/*.rs",
  "ui/**/*.test.ts",
  "contracts/**/*.tsp",
  "models/**/*.qnt",
  "models/**/*.tla",
  "models/**/*.cfg",
  "scripts/**/*.mjs",
]

[forge]
url = "https://github.com/martynovs/anchr"   # optional; turns file:line into clickable forge links
branch = "main"                              # optional (defaults to "main"); override with --branch

[[source]]
globs = ["scripts/**/*.sh"]
case-words = ["check_case"]
```
