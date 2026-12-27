# mdBook Plugin

`anchr mdbook` is a built-in [mdBook](https://rust-lang.github.io/mdBook/) preprocessor that replaces requirement markers (`` #### `<id>` `` or `r[<id>]`) and their paragraphs with live status cards showing evaluation badges, linked test/proof locations (clickable to your git forge), and architecture owners.

#### `cli.mdbook`

`anchr mdbook` implements the mdBook preprocessor protocol (`supports html` and stdin/stdout JSON chapter transformation) for both `sections` and `items` schemas.

## Setup (`book.toml`)

Register `anchr mdbook` as a preprocessor in your book's `book.toml`:

```toml
[preprocessor.anchr]
command = "anchr mdbook"
config = "../anchr.toml" # path to anchr.toml relative to book.toml
```

You can also list default JUnit paths directly in `book.toml`:

```toml
[preprocessor.anchr]
command = "anchr mdbook"
config = "../anchr.toml"
junit = ["../target/nextest/default/junit.xml"]
```

## Passing JUnit Reports and PR Branches

When building locally or in CI with downloaded artifacts, override the preprocessor command via `MDBOOK_PREPROCESSOR__ANCHR__COMMAND`:

```bash
# Evaluate against a directory of downloaded CI JUnit XML files:
MDBOOK_PREPROCESSOR__ANCHR__COMMAND="anchr mdbook --junit $PWD/tmp/ci-junit" \
  mdbook build mdbook

# Build evidence for a specific PR branch (links source files to that branch):
MDBOOK_PREPROCESSOR__ANCHR__COMMAND="anchr mdbook --branch feat/my-pr --junit $PWD/tmp/ci-junit" \
  mdbook build mdbook
```

`--junit` is repeatable and accepts individual `.xml` files, directories (loaded recursively), or globs anywhere on disk.

## Forge Links and Theming

- Configure `[forge]` in `anchr.toml` (`url`, `branch`, optional `kind`) to turn `file:line` labels on every card into clickable links to GitHub, GitLab, Codeberg/Gitea, or Bitbucket.
- Card styles adapt automatically to mdBook's active theme using `--quote-bg`, `--quote-border`, `--fg`, and `--links`, so cards look native in both light and dark themes (`navy`, `coal`, `ayu`, `light`, `rust`).

## Publishing from GitHub Actions

In CI, upload your runner's JUnit XML from the test job, download it in the Pages job, and pass it to `anchr mdbook`:

```yaml
- name: Build mdBook
  run: |
    PATH="$PWD/target/debug:$PATH" \
      MDBOOK_PREPROCESSOR__ANCHR__COMMAND="anchr mdbook --junit $PWD/tmp/ci-junit" \
      mdbook build mdbook --dest-dir "$PWD/tmp/mdbook"
```
