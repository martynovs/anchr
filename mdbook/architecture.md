# Architecture

`anchr`'s architecture is modeled in [architecture/anchr.c4](https://github.com/martynovs/anchr/blob/main/architecture/anchr.c4) using LikeC4. Every diagram below is generated from that model via `just architecture` (`likec4 validate` + `likec4 gen mermaid`), and `anchr` parses the same `.c4` file directly with `tree-sitter-likec4` to attach `owner:` tags to each requirement in this book.

## System Context

<!-- generated:begin architecture-index -->
```mermaid
---
title: "System Context"
---
graph LR
  Developer@{ shape: rectangle, label: "Developer / Agent" }
  Ci@{ shape: rectangle, label: "CI Pipeline" }
  Anchr@{ shape: rectangle, label: "anchr" }
  Pages@{ shape: doc, label: "Markdown Pages" }
  Sources@{ shape: doc, label: "Tests & Proofs" }
  Junit@{ shape: doc, label: "JUnit XML" }
  Forge@{ shape: rectangle, label: "Git Forge" }
  Developer -- "`runs check / preview / mdbook`" --> Anchr
  Ci -- "`runs check & publishes book`" --> Anchr
  Developer -. "`defines requirements`" .-> Pages
  Anchr -- "`reads requirements`" --> Pages
  Developer -. "`adds verify markers`" .-> Sources
  Anchr -- "`reads links & owners`" --> Sources
  Ci -. "`uploads test results`" .-> Junit
  Anchr -- "`reads test outcomes`" --> Junit
  Anchr -- "`source file links`" --> Forge
  classDef primary fill:#3b82f6,stroke:#2563eb,color:#eff6ff
  class Developer,Ci,Anchr,Pages,Sources,Junit,Forge primary
  linkStyle 0,1,3,5,7,8 stroke:#8D8D8D
  linkStyle 2,4,6 stroke:#8D8D8D,stroke-dasharray:8 4
```
<!-- generated:end architecture-index -->

## Components

<!-- generated:begin architecture-components -->
```mermaid
---
title: "anchr Components"
---
graph LR
  subgraph Anchr["`anchr`"]
    Anchr.Config@{ shape: rectangle, label: "Config & Globs" }
    Anchr.Page_scanner@{ shape: rectangle, label: "Page Scanner" }
    Anchr.Adapters@{ shape: rectangle, label: "Tree-Sitter Adapters" }
    Anchr.Junit_reader@{ shape: rectangle, label: "JUnit Reader" }
    Anchr.Evaluator@{ shape: rectangle, label: "Evaluator & Checker" }
    Anchr.Outputs@{ shape: rectangle, label: "Outputs (CLI / Preview / mdBook)" }
  end
  Pages@{ shape: doc, label: "Markdown Pages" }
  Sources@{ shape: doc, label: "Tests & Proofs" }
  Junit@{ shape: doc, label: "JUnit XML" }
  Forge@{ shape: rectangle, label: "Git Forge" }
  Anchr.Config -. "`page globs`" .-> Anchr.Page_scanner
  Anchr.Config -. "`source globs & adapters`" .-> Anchr.Adapters
  Anchr.Config -. "`junit globs`" .-> Anchr.Junit_reader
  Anchr.Config -. "`forge URL & branch`" .-> Anchr.Outputs
  Anchr.Page_scanner -. "`requirements`" .-> Anchr.Evaluator
  Anchr.Adapters -. "`links & owners`" .-> Anchr.Evaluator
  Anchr.Junit_reader -. "`test outcomes`" .-> Anchr.Evaluator
  Anchr.Evaluator -. "`evaluated entries`" .-> Anchr.Outputs
  Anchr.Page_scanner -- "`reads requirements`" --> Pages
  Anchr.Adapters -- "`reads links & owners`" --> Sources
  Anchr.Junit_reader -- "`reads test outcomes`" --> Junit
  Anchr.Outputs -- "`source file links`" --> Forge
  classDef primary fill:#3b82f6,stroke:#2563eb,color:#eff6ff
  class Anchr.Config,Anchr.Page_scanner,Anchr.Adapters,Anchr.Junit_reader,Pages,Sources,Anchr.Evaluator,Junit,Anchr.Outputs,Forge primary
  linkStyle 0,1,2,3,4,5,6,7 stroke:#8D8D8D,stroke-dasharray:8 4
  linkStyle 8,9,10,11 stroke:#8D8D8D
```
<!-- generated:end architecture-components -->
