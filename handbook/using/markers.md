# Markers

Requirements live in Markdown pages; verification links live in source comments directly above the tests or proofs that verify them.

## Requirement markers

A requirement is defined either by a level 4–6 monospace heading (`` #### `<id>` ``, which renders cleanly with permalink anchors in GitHub, GitLab, and VS Code) or by `r[<id>]` on its own line directly before a paragraph.

#### `markers.id-grammar`

Requirement ids are dotted lowercase identifiers matching `[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)*` and are unique across all configured pages.

#### `markers.pages`

Pages recognise both `r[<id>]` and level 4–6 `` #### `<id>` `` headings before a paragraph, ignore markers inside fenced code blocks or inline code spans, and report markers above no paragraph.

## Cases

A **case** is a requirement whose parent id (dropping the last `.segment`) is also defined. A parent requirement takes the worst state of its cases and cannot be linked directly.

## Link markers

A link is a comment containing `r[verify <id>]` on its own line directly above a test or recorded proof declaration. A blank line between the marker and its target, a trailing marker on a code line, or a marker above nothing fails `anchr check`.
