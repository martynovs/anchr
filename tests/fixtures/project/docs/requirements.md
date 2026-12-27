# Ledger Service Requirements

This document specifies the verifiable requirements for the Ledger service across its Rust backend, TypeScript frontend, HTTP API contract, formal models, and operational smoke scripts.

> Markers inside fenced code blocks or inline code spans such as `` `r[doc.example]` `` are illustrative only and are ignored by `anchr`.

```markdown
#### `doc.fenced-example`

This marker is inside a fenced code block and must not be treated as a requirement.
```

## Architecture

| Layer | Location | Proof mechanism |
|---|---|---|
| Backend | `src/`, `tests/` | Rust unit & integration tests (`cargo-nextest`) |
| Frontend | `ui/tests/`, `ui/e2e/` | `bun test` and Playwright |
| .NET Worker | `dotnet/` | C# xUnit and NUnit (`dotnet test` JUnit) |
| API Contract | `contracts/api.tsp` | TypeSpec `op` and `model` declarations |
| Formal Models | `models/` | Quint invariants and TLA+ / TLC specs |
| Smoke Scripts | `scripts/` | `.mjs` brace blocks and shell case lines |

## Backend

#### `backend.kept`

The Rust integration test suite executes cleanly and reports passing cases to nextest JUnit.

#### `backend.unit`

Core ledger domain logic in the Rust library crate is covered by unit tests compiled into the library target.

## Frontend

### Status View

#### `ui.render`

The web frontend renders the service status summary without runtime errors.

### Authentication

#### `ui.auth`

The frontend maintains authenticated sessions across token expiry.

#### `ui.auth.refresh`

When an active session token expires, the client refreshes the token transparently before retrying the request.

### End-to-End Flows

#### `ui.e2e.login`

A user can sign in through the browser login form and reach the authenticated view.

## .NET Worker

#### `dotnet.xunit.balance`

The C# xUnit suite verifies that ledger account balances remain consistent across postings.

#### `dotnet.xunit.theory`

Parameterized xUnit `[Theory]` cases verify that all positive ledger amounts are accepted.

#### `dotnet.nunit.settlement`

The C# NUnit suite verifies that end-of-day settlements complete without discrepancy.

#### `dotnet.nunit.nested`

Nested NUnit test fixtures verify deep audit checks under `SettlementTests+Nested`.

## API Contract

#### `api.health`

The HTTP API exposes a `GET` health operation returning a liveness status string.

#### `api.account`

The HTTP API defines the `Account` model carrying an identifier and a 64-bit integer balance.

## Formal Models

### Quint

#### `model.quint.non-negative`

The Quint ledger model enforces the invariant that no account balance ever becomes negative.

### TLA+

#### `model.tla.type-ok`

The TLA+ ledger specification defines the `TypeOK` state invariant constraining `balance` to natural numbers.

#### `model.tla.cfg`

The TLC model-checking configuration binds `SPECIFICATION Spec` and verifies `INVARIANT TypeOK`.

## Operational Scripts

#### `script.mjs.smoke`

The `.mjs` verification script validates expected status output in an isolated proof block.

#### `script.shell.smoke`

The shell smoke script verifies that the compiled binary responds cleanly via a configured case word.
