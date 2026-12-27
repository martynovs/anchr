(function () {
  const blocks = document.querySelectorAll("pre > code.language-mermaid");
  if (blocks.length === 0) return;

  for (const code of blocks) {
    const pre = code.parentElement;
    const container = document.createElement("div");
    container.className = "mermaid";
    container.textContent = code.textContent;
    pre.replaceWith(container);
  }

  const script = document.createElement("script");
  script.src = "https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.min.js";
  script.onload = function () {
    const darkThemes = new Set(["coal", "navy", "ayu"]);
    const theme = darkThemes.has(document.documentElement.className) ? "dark" : "default";
    window.mermaid.initialize({ startOnLoad: false, theme, securityLevel: "loose" });
    window.mermaid.run({ querySelector: ".mermaid" });
  };
  document.head.appendChild(script);
})();
