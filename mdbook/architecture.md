# Architecture

`anchr`'s architecture is modeled in [architecture/anchr.c4](https://github.com/martynovs/anchr/blob/main/architecture/anchr.c4) using LikeC4. Every diagram below is generated from that model via `just architecture` (`likec4 validate` + `likec4 gen mermaid`), and `anchr` parses the same `.c4` file directly with `tree-sitter-likec4` to attach `carried by:` ownership to each requirement in this book.

## System Context

<!-- generated:begin architecture-system -->
```mermaid
---
title: "System Context"
---
graph TB
  Developer@{ icon: "fa:user", shape: rounded, label: "Developer / Agent" }
  Ci@{ shape: rectangle, label: "CI Pipeline" }
  Anchr@{ shape: rectangle, label: "anchr" }
  Forge@{ shape: rectangle, label: "Git Forge" }
  Pages@{ shape: doc, label: "Markdown Pages" }
  Sources@{ shape: doc, label: "Tests & Proofs" }
  Junit@{ shape: doc, label: "JUnit XML" }
  Developer -. "`defines requirements`" .-> Pages
  Developer -. "`adds verify markers`" .-> Sources
  Ci -. "`uploads test results`" .-> Junit
  Anchr -- "`source file links`" --> Forge
  Anchr -- "`[...]`" --> Pages
  Anchr -- "`[...]`" --> Sources
  Anchr -- "`[...]`" --> Junit
  classDef primary fill:#3b82f6,stroke:#2563eb,color:#eff6ff
  class Ci,Anchr,Forge,Pages,Sources,Junit primary
  linkStyle 0,1,2 stroke:#8D8D8D,stroke-dasharray:8 4
  linkStyle 3,4,5,6 stroke:#8D8D8D
```
<!-- generated:end architecture-system -->

## Components

<!-- generated:begin architecture-components -->
```mermaid
---
title: "anchr Components"
---
graph TB
  subgraph Anchr["`anchr`"]
    Anchr.Page_scanner@{ shape: rectangle, label: "Page Scanner" }
    Anchr.Adapters@{ shape: rectangle, label: "Tree-Sitter Adapters" }
    Anchr.Junit_reader@{ shape: rectangle, label: "JUnit Reader" }
    Anchr.Config@{ shape: rectangle, label: "Config & Globs" }
    Anchr.Evaluator@{ shape: rectangle, label: "Evaluator & Checker" }
    Anchr.Outputs@{ shape: rectangle, label: "Outputs (CLI / Preview / mdBook)" }
  end
  Pages@{ shape: doc, label: "Markdown Pages" }
  Sources@{ shape: doc, label: "Tests & Proofs" }
  Junit@{ shape: doc, label: "JUnit XML" }
  Forge@{ shape: rectangle, label: "Git Forge" }
  Anchr.Page_scanner -. "`requirements`" .-> Anchr.Evaluator
  Anchr.Adapters -. "`links & carried-by`" .-> Anchr.Evaluator
  Anchr.Junit_reader -. "`test outcomes`" .-> Anchr.Evaluator
  Anchr.Evaluator -. "`evaluated entries`" .-> Anchr.Outputs
  Anchr.Config -- "`selects pages`" --> Pages
  Anchr.Config -- "`selects sources`" --> Sources
  Anchr.Config -- "`selects reports`" --> Junit
  Anchr.Page_scanner -- "`extracts requirements`" --> Pages
  Anchr.Adapters -- "`extracts links & carries`" --> Sources
  Anchr.Junit_reader -- "`parses test outcomes`" --> Junit
  Anchr.Outputs -- "`source file links`" --> Forge
  classDef primary fill:#3b82f6,stroke:#2563eb,color:#eff6ff
  class Anchr.Page_scanner,Anchr.Adapters,Anchr.Junit_reader,Anchr.Config,Anchr.Evaluator,Pages,Sources,Junit,Anchr.Outputs,Forge primary
  linkStyle 0,1,2,3 stroke:#8D8D8D,stroke-dasharray:8 4
  linkStyle 4,5,6,7,8,9,10 stroke:#8D8D8D
```
<!-- generated:end architecture-components -->
