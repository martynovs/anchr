# Recorded Proof Adapters

Proofs that no test runner reports are linked with the `recorded` state. Every adapter parses its language with `tree-sitter` and rejects markers above nothing or deleted declarations.

| Adapter | Extensions | Comment | Declaration under marker |
|---|---|---|---|
| `quint` | `.qnt` | `//`, `/* */` | Quint `val` (`val`, `pure val`) |
| `typespec` | `.tsp` | `//`, `/* */` | TypeSpec `op` or `model` (`@decorator`s allowed between) |
| `likec4` | `.c4` | `//`, `/* */`, `metadata { requirements ... }` | LikeC4 element or `extend` block (records `carried-by` ownership) |
| `tla` | `.tla`, `.cfg` | `\*`, `(* *)` | TLA+ definition (`Name ==` / `Name ≜`) or `.cfg` header / TLC directive |
| `shell` | `.sh`, `.bash` | `#` | Command opening with a word listed in `case-words` |

#### `adapter.recorded.quint`

The Quint adapter links `//` markers directly above `val` and `pure val` declarations via `tree-sitter-quint`.

#### `adapter.recorded.typespec`

The TypeSpec adapter links `//` markers above `op` and `model` declarations through intervening decorators via `tree-sitter-typespec`.

#### `adapter.recorded.tla`

The TLA+ adapter links `\*` and `(* *)` markers above `.tla` definitions and in `.cfg` headers or above TLC directives via `tree-sitter-tlaplus`.

#### `adapter.recorded.shell`

The shell adapter links `#` markers directly above commands opening with a configured `case-words` entry via `tree-sitter-bash`.

#### `adapter.likec4`

The LikeC4 adapter parses `.c4` files with `tree-sitter-likec4` and associates architecture elements (`// r[verify <id>]` above elements/`extend` blocks or `metadata { requirements ... }`) as `carried-by` owners without marking unlinked requirements as satisfied or recorded.
