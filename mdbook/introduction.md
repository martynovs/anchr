# Introduction

`anchr` links requirements written in Markdown pages to the tests and formal proofs that verify them, and reads JUnit XML to report which requirements ran and passed.

`anchr` never runs tests itself. Instead, it reads the JUnit reports your CI already produces — whether locally or downloaded to any artifact directory — and evaluates them against the requirement markers in your docs and the `r[verify <id>]` links in your source files.

## What `anchr` checks

- **`anchr check`** verifies pages, links, and the optional baseline without needing JUnit.
- **`anchr evidence`** adds JUnit XML reports and fails on any `failed` or `no-evidence` link.
- **`anchr report`** prints counts and non-satisfied requirements as text or JSON.
- **`anchr preview`** renders a standalone HTML page with interactive state filters and test links.
- **`anchr mdbook`** runs as an mdBook preprocessor, turning requirement markers in your handbook into live status cards.
