# JavaScript & TypeScript Adapter

The JS/TS adapter parses `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, and `.cts` files with `tree-sitter-typescript` (and its TSX grammar for JS/JSX/TSX). In `[[source]]`, it accepts `typescript`, `ts`, `javascript`, `js`, or `mjs`.

#### `adapter.typescript.links`

`// r[verify <id>]` and `/* r[verify <id>] */` markers link `test` and `it` calls (including modifiers such as `.skip`, `.only`, `.fixme`, `.if(...)`, and `.skipIf(...)`) inside arbitrarily nested `describe` and `test.describe` blocks, joining their titles with ` › ` for JUnit evaluation (`bun test`, Playwright, Vitest, Jest, `node:test`).

#### `adapter.typescript.blocks`

In standalone JS or TS verification scripts without a test runner, `// r[verify <id>]` directly above a `{` statement block alone on its line produces a `recorded` link.
