// Design-system tooltips for the demo. Controls keep their `title` text; while one is hovered or
// focused the attribute moves into this floating hint so the browser's own popup stays away.
const tip = document.createElement("div");
tip.id = "demo_tip";
tip.setAttribute("role", "tooltip");
tip.hidden = true;
document.body.appendChild(tip);

let target = null;
let held_title = "";
let timer = 0;

function element(tag, text) {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

// A control's own name: its accessible label, its own text (not its children's), or its caption.
function control_name(node) {
  const text_of = (host) => [...(host?.childNodes ?? [])]
    .filter((child) => child.nodeType === Node.TEXT_NODE)
    .map((child) => child.textContent)
    .join(" ")
    .trim();
  const name = node.getAttribute("aria-label") || text_of(node) || node.dataset.caption
    || text_of(node.closest("label")) || "";
  return name.charAt(0).toUpperCase() + name.slice(1);
}

// "Step back (Shift+←)" shows a key chip. Descriptions show a title over muted text: either the
// "Name: description" the title carries, or the control's name over a long title.
function render(text, node) {
  const shortcut = text.match(/^(.*?)\s*\(((?:Shift|Ctrl|Alt|Cmd)\+[^)]+)\)$/);
  const split = text.indexOf(": ");
  const name = control_name(node);
  let parts = null;
  if (split > 0 && split <= 40) parts = [text.slice(0, split), text.slice(split + 2)];
  else if (text.length > 32 && name) parts = [name, text];
  tip.classList.toggle("tip-rich", !shortcut && parts !== null);
  tip.classList.toggle("tip-keys", Boolean(shortcut));
  if (shortcut) tip.replaceChildren(shortcut[1], element("kbd", shortcut[2]));
  else if (parts) {
    const detail = parts[1].charAt(0).toUpperCase() + parts[1].slice(1);
    tip.replaceChildren(parts[0], element("span", detail));
  } else tip.replaceChildren(text);
}

function place() {
  const anchor = target.getBoundingClientRect();
  const box = tip.getBoundingClientRect();
  const below = anchor.top - box.height - 8 < 4;
  const center = anchor.left + anchor.width / 2;
  const left = Math.min(Math.max(8, center - box.width / 2), innerWidth - box.width - 8);
  tip.dataset.side = below ? "bottom" : "top";
  tip.style.left = `${left}px`;
  tip.style.top = `${below ? anchor.bottom + 8 : anchor.top - box.height - 8}px`;
  tip.style.setProperty("--tip-arrow", `${center - left}px`);
}

function hide() {
  clearTimeout(timer);
  if (target === null) return;
  // A title written while the hint was up is newer than the held one.
  if (!target.title) target.title = held_title;
  target.removeAttribute("aria-describedby");
  target = null;
  tip.hidden = true;
}

function show(next, delay) {
  if (next === target) return;
  hide();
  if (next === null || !next.title) return;
  target = next;
  held_title = next.title;
  next.removeAttribute("title");
  timer = setTimeout(() => {
    render(held_title, next);
    next.setAttribute("aria-describedby", tip.id);
    tip.hidden = false;
    place();
  }, delay);
}

document.addEventListener("pointerover", (event) => {
  if (event.pointerType === "touch") return;
  if (target?.contains(event.target)) return;
  show(event.target.closest("[title]"), 300);
});
document.addEventListener("focusin", (event) => {
  if (event.target.matches(":focus-visible")) show(event.target.closest("[title]"), 0);
});
document.addEventListener("focusout", hide);
document.addEventListener("pointerdown", hide);
document.addEventListener("keydown", (event) => { if (event.key === "Escape") hide(); });
addEventListener("scroll", hide, true);
addEventListener("resize", hide);
