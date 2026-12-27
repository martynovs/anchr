# JUnit Reference

`anchr` reads JUnit XML from `cargo-nextest`, `dotnet test` (xUnit/NUnit via `JunitXml.TestLogger`), `bun test --reporter=junit`, Playwright's JUnit reporter, and any runner emitting standard `<testsuites>` / `<testsuite>` / `<testcase>` elements.

#### `junit.parsing`

JUnit parsing records passed, failed (`<failure>` or `<error>`), and skipped (`<skipped>`) outcomes, merges multiple files (failure beats pass, ran beats skipped), indexes `classname` suites and parameterized `Method(...)` runs, `bun test` nested `<testsuite>` hierarchies and Playwright `[project] › ` prefixes, matches file-path suites by longest `/` suffix, and flags malformed XML files.
