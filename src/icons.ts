const SVG_NS = "http://www.w3.org/2000/svg";

function makeSvg(size: number, body: string, viewBox = "0 0 24 24"): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", viewBox);
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.9");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = body;
  return svg;
}

export const icons = {
  prev: (size = 22) =>
    makeSvg(
      size,
      `<path d="M18 5L8 12l10 7V5z" fill="currentColor" stroke="none"/><path d="M6 5v14"/>`
    ),
  playPause: (size = 24) =>
    makeSvg(
      size,
      `<path d="M5 6l8 6-8 6V6z" fill="currentColor" stroke="none"/><path d="M16 6v12"/><path d="M20 6v12"/>`
    ),
  next: (size = 22) =>
    makeSvg(
      size,
      `<path d="M6 5l10 7-10 7V5z" fill="currentColor" stroke="none"/><path d="M18 5v14"/>`
    ),
  bluetooth: (size = 16) =>
    makeSvg(size, `<path d="M7 7l10 10-5 5V2l5 5L7 17"/>`),
  aux: (size = 16) =>
    makeSvg(
      size,
      `<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none"/>`
    ),
  usb: (size = 16) =>
    makeSvg(
      size,
      `<path d="M12 21V5"/><path d="M9 8l3-3 3 3"/><path d="M12 16l-4-3V10"/><circle cx="8" cy="9" r="1.4" fill="currentColor" stroke="none"/><path d="M12 13l4-3V8"/><rect x="14.7" y="5.7" width="2.6" height="2.6" rx="0.4" fill="currentColor" stroke="none"/>`
    ),
  settings: (size = 20) =>
    makeSvg(
      size,
      `<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/>`
    ),
  close: (size = 20) =>
    makeSvg(size, `<path d="M18 6L6 18"/><path d="M6 6l12 12"/>`),
  minus: (size = 20) => makeSvg(size, `<path d="M5 12h14"/>`),
  plus: (size = 20) => makeSvg(size, `<path d="M12 5v14"/><path d="M5 12h14"/>`),
  themeDot: (size = 14) =>
    makeSvg(
      size,
      `<circle cx="12" cy="12" r="5" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="9"/>`
    ),
};
