# LikeC4 Adapter

The LikeC4 adapter parses `.c4` architecture models directly with `tree-sitter-likec4` — no intermediate JSON export is needed. Files ending in `.c4` are inferred automatically from `sources` (or selected explicitly via `adapter = "likec4"` / `"c4"` in `[[source]]`).

```toml
sources = [
  "src/**/*.rs",
  "tests/**/*.rs",
  "architecture/**/*.c4",
]
```

## Ownership (`carried-by`) vs. Verification

Unlike test adapters (`rust`, `csharp`, `typescript`) or recorded proof adapters (`quint`, `typespec`, `tla`, `shell`), LikeC4 elements declare **architecture ownership** rather than proof:

- Carrying a requirement does **not** mark it `satisfied` or `recorded`.
- A carried requirement with no linked test remains `unlinked` and is reported alongside its carrying elements.
- Any element referencing a malformed or undefined requirement ID fails `anchr check` at the exact `file:line`.
- Carrying elements appear in `anchr report` (`carried-by <elements>`), `anchr report --json` (`"carried-by": [...]`), and `anchr preview` / `anchr mdbook` cards (`carried by: <elements>`).

#### `adapter.likec4`

The LikeC4 adapter parses `.c4` files with `tree-sitter-likec4` and associates architecture elements (`// r[verify <id>]` above elements/`extend` blocks or `metadata { requirements ... }`) as `carried-by` owners without marking unlinked requirements as satisfied or recorded.

## Linking Elements to Requirements

Two forms are supported and may be combined in the same model. Nested elements resolve to their full dot-separated FQN (e.g. `ledger.api`), and `extend` blocks resolve to their target FQN:

1. **Comment markers** — `// r[verify <id>]` or `/* r[verify <id>] */` on its own line directly above an element or `extend` block (intervening comments allowed; no blank line).
2. **Element metadata** — `metadata { requirements ['id.one', 'id.two'] }` or a single string `metadata { requirements 'id.one' }` inside an element or `extend` block.

```likec4
model {
  ledger = service 'Ledger' {
    // r[verify backend.kept]
    api = service 'Ledger API' {
      metadata {
        requirements ['api.health', 'api.account']
      }
    }

    web = webapp 'Ledger UI' {
      metadata {
        requirements 'ui.render'
      }
    }
  }

  // r[verify api.audit]
  extend ledger.api {
    description 'Extended in another file or block.'
  }
}
```

## Validation Rules

`anchr check` reports findings with exact `file:line` locations for:

| Problem | Finding |
|---|---|
| Requirement ID not defined in `pages` | ``LikeC4 element `<fqn>` names no requirement `<id>` `` |
| Malformed ID in comment or `metadata` | ``malformed requirement id `<id>` ...`` |
| Marker above a blank line, EOF, or relationship (`a -> b`) | `` `r[verify <id>]` is above ..., not a LikeC4 element`` |
| Marker on the same line as code | `` `r[verify <id>]` must sit on a line of its own above the element`` |

## Rendering Diagrams in mdBook

To keep architecture diagrams in sync with the `.c4` model:

1. Add `<!-- generated:begin architecture-<view> -->` and `<!-- generated:end architecture-<view> -->` placeholders to a book page (see [Architecture](../architecture.md)).
2. Run `just architecture` (`likec4 validate` + `likec4 gen mermaid`) to regenerate the fenced `mermaid` blocks, and `just architecture check` in CI to catch stale diagrams.
3. Enable `[preprocessor.pele]` (`mdbook-pele`) in `book.toml` to render the Mermaid views offline in mdBook, or run `just architecture ui` for the interactive LikeC4 viewer.
