r[backend.kept]
The Rust backend integration test passes.

r[backend.unit]
The Rust backend library unit test passes.

r[ui.render]
The frontend renders the status summary.

r[ui.auth]
Frontend authentication flows.

r[ui.auth.refresh]
The frontend refreshes an expired session token.

r[ui.e2e.login]
Playwright verifies signing in from the login form.

r[api.health]
The HTTP API exposes a health endpoint.

r[api.account]
The HTTP API defines the Account model.

r[model.quint.non-negative]
The Quint model proves balances never go negative.

r[model.tla.type-ok]
The TLA+ model defines the TypeOK invariant.

r[model.tla.cfg]
The TLC configuration checks the specification.

r[script.mjs.smoke]
The `.mjs` proof block verifies CLI output shape.

r[script.shell.smoke]
The shell smoke script verifies the binary case.
