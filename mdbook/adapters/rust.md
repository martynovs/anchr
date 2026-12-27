# Rust Adapter

The Rust adapter parses `.rs` files with `tree-sitter-rust` and resolves each test to its `cargo-nextest` binary id and module path.

| Location | Binary id | Test name |
|---|---|---|
| Library (`src/lib.rs` and modules) | `<package>` | `module::path::fn` |
| Binary (`src/main.rs`, `src/bin/*`) | `<package>::bin/<name>` | `module::path::fn` |
| Integration test (`tests/*`) | `<package>::<target>` | `module::path::fn` |

#### `adapter.rust.links`

`//`, `///`, and `/* */` markers directly above a `fn` carrying a configured test attribute (`test`, `tokio::test`, or custom `test-attributes`) link the test with its Cargo target and inline `mod` path.

#### `adapter.rust.targets`

Cargo targets are resolved from the nearest `Cargo.toml` (`[lib]`, `[[bin]]`, `[[test]]`, `autobins`, `autotests`) and external `mod <name>;` declarations in target roots.
