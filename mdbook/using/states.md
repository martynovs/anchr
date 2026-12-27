# States and Baseline

Every requirement evaluates to one state per run. A requirement takes the worst state of its links; a parent requirement takes the worst state of its cases.

Worst first: `failed` → `no-evidence` → `unlinked` → `not-evaluated` → `recorded` → `satisfied` (a passing test alongside a recorded proof reads `satisfied`; `recorded` applies only when recorded proofs are all a requirement has).

| State | Meaning |
|---|---|
| `satisfied` | Every linked test ran in JUnit and passed |
| `failed` | A linked test failed or errored |
| `no-evidence` | Suite is in JUnit but the test is missing, or a JUnit file is malformed |
| `not-evaluated` | Suite not in JUnit, test skipped/ignored, or no JUnit given |
| `recorded` | Linked to a non-runner proof (counted on evidence line, never fails `evidence`) |
| `unlinked` | No marker names the requirement |

#### `eval.states`

Evaluation assigns each requirement the worst state of its links or cases, always marks recorded proof links as `recorded`, and counts only leaf requirements (those with no cases).

#### `check.baseline`

The baseline is a ratchet: unlinked requirements absent from it fail `anchr check`, and baselined ids that become linked or name a parent with cases fail `anchr check` until removed.
