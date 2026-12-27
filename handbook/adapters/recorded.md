# Recorded Proof Adapters

Proofs that no test runner reports are linked with the `recorded` state. Every adapter parses its language with `tree-sitter` and rejects markers above nothing or deleted declarations.

| Adapter | Extensions | Comment | Declaration under marker |
|---|---|---|---|
| `quint` | `.qnt` | `//`, `/* */` | Quint `val` (`val`, `pure val`) |
| `typespec` | `.tsp` | `//`, `/* */` | TypeSpec `op` or `model` (`@decorator`s allowed between) |
| `mjs` | `.mjs` | `//`, `/* */` | Brace block (`{` alone on its line) |
| `tla` | `.tla`, `.cfg` | `\*`, `(* *)` | TLA+ definition (`Name ==` / `Name(...) ==`) or `.cfg` header / TLC directive |
| `shell` | `.sh`, `.bash` | `#` | Command opening with a word listed in `case-words` |

#### `adapter.recorded.quint`

The Quint adapter links `//` markers directly above `val` and `pure val` declarations via `tree-sitter-quint`.

#### `adapter.recorded.typespec`

The TypeSpec adapter links `//` markers above `op` and `model` declarations through intervening decorators via `tree-sitter-typespec`.

#### `adapter.recorded.mjs`

The `.mjs` adapter links `//` markers directly above a standalone `{` statement block via `tree-sitter-typescript`.

#### `adapter.recorded.tla`

The TLA+ adapter links `\*` and `(* *)` markers above `.tla` definitions and in `.cfg` headers or above TLC directives via `tree-sitter-tlaplus`.

#### `adapter.recorded.shell`

The shell adapter links `#` markers directly above commands opening with a configured `case-words` entry via `tree-sitter-bash`.
