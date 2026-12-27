# TypeScript Adapter

The TypeScript adapter parses `.ts`, `.tsx`, `.mts`, and `.cts` files with `tree-sitter-typescript` for both `bun test` and Playwright suites.

#### `adapter.typescript.links`

`// r[verify <id>]` and `/* r[verify <id>] */` markers link `test` and `it` calls (including modifiers such as `.skip`, `.only`, `.fixme`, `.if(...)`, and `.skipIf(...)`) inside arbitrarily nested `describe` and `test.describe` blocks, joining their titles with ` › `.
