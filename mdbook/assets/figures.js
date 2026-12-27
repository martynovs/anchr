(() => {
  const dialog = document.createElement("dialog");
  dialog.className = "figure-viewer";
  dialog.setAttribute("aria-label", "Figure fullscreen");
  dialog.innerHTML = `<div class="figure-tools"><button type="button" data-action="in" aria-label="Zoom in">+</button>
    <button type="button" data-action="out" aria-label="Zoom out">−</button>
    <button type="button" data-action="fit">Fit (0)</button>
    <button type="button" data-action="close" aria-label="Close figure">✕</button></div>
    <div class="figure-stage" tabindex="0" aria-label="Drag or use arrow keys to move, plus and minus to zoom"></div>`;
  document.body.append(dialog);
  const stage = dialog.querySelector(".figure-stage");
  let button, copy, scale = 1, x = 0, y = 0, drag;
  function paint() { copy.style.transform = `translate(${x}px, ${y}px) scale(${scale})`; }
  function fit() { scale = 1; x = 0; y = 0; paint(); }
  function zoom(factor) { scale = Math.max(0.1, Math.min(20, scale * factor)); paint(); }
  function close() {
    dialog.close();
    stage.replaceChildren();
    drag = undefined;
    button?.focus();
  }
  function open(figure, control) {
    button = control;
    copy = figure.cloneNode(true);
    copy.removeAttribute("data-figure-probe");
    // Fragment references inside an SVG must resolve to the copy, including repeated figures on a page.
    if (copy.tagName.toLowerCase() === "svg") {
      const ids = new Map();
      for (const element of [copy, ...copy.querySelectorAll("[id]")]) {
        if (element.id) { ids.set(element.id, `fullscreen-${element.id}`); element.id = ids.get(element.id); }
      }
      for (const element of [copy, ...copy.querySelectorAll("*")]) {
        for (const attribute of [...element.attributes]) {
          let value = attribute.value;
          for (const [id, replacement] of ids) {
            value = value.replaceAll(`url(#${id})`, `url(#${replacement})`);
            if (value === `#${id}`) value = `#${replacement}`;
          }
          if (value !== attribute.value) element.setAttribute(attribute.name, value);
        }
      }
    }
    stage.replaceChildren(copy);
    dialog.showModal();
    fit();
    stage.focus();
  }
  dialog.addEventListener("cancel", (event) => { event.preventDefault(); close(); });
  dialog.addEventListener("click", (event) => {
    const action = event.target.closest("[data-action]")?.dataset.action;
    if (action === "close") close();
    if (action === "fit") fit();
    if (action === "in") zoom(1.25);
    if (action === "out") zoom(0.8);
  });
  dialog.addEventListener("keydown", (event) => {
    if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); close(); return; }
    const moves = { ArrowLeft: [40, 0], ArrowRight: [-40, 0], ArrowUp: [0, 40], ArrowDown: [0, -40] };
    if (event.key === "+" || event.key === "=") zoom(1.25);
    else if (event.key === "-") zoom(0.8);
    else if (event.key === "0") fit();
    else if (moves[event.key]) { x += moves[event.key][0]; y += moves[event.key][1]; paint(); }
    else return;
    event.preventDefault();
    event.stopPropagation();
  });
  stage.addEventListener("wheel", (event) => { event.preventDefault(); zoom(event.deltaY < 0 ? 1.15 : 1 / 1.15); }, { passive: false });
  stage.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    drag = { x: event.clientX - x, y: event.clientY - y };
    stage.setPointerCapture(event.pointerId);
  });
  stage.addEventListener("pointermove", (event) => {
    if (!drag) return;
    x = event.clientX - drag.x;
    y = event.clientY - drag.y;
    paint();
  });
  stage.addEventListener("pointerup", () => { drag = undefined; });
  stage.addEventListener("pointercancel", () => { drag = undefined; });
  function frame() {
    for (const label of document.querySelectorAll("main label.checkbox-label")) {
      const image = label.querySelector("img");
      if (image && /\.svg(?:[?#]|$)/i.test(image.getAttribute("src") ?? "")) label.replaceWith(image);
    }
    for (const figure of document.querySelectorAll("main svg, main img")) {
      if (figure.closest("button, a, .figure-frame") || figure.parentElement.closest("svg")) continue;
      if (figure.tagName.toLowerCase() === "img" && !/\.svg(?:[?#]|$)/i.test(figure.getAttribute("src") ?? "")) continue;
      const wrapper = document.createElement("div");
      wrapper.className = "figure-frame";
      const control = document.createElement("button");
      control.className = "figure-open";
      control.type = "button";
      control.setAttribute("aria-label", "Open figure fullscreen");
      control.textContent = "⛶";
      figure.replaceWith(wrapper);
      wrapper.append(figure, control);
      figure.addEventListener("click", () => open(figure, control));
      control.addEventListener("click", () => open(figure, control));
    }
  }
  new MutationObserver(frame).observe(document.querySelector("main"), { childList: true, subtree: true });
  frame();
})();
