"use strict";

const $ = selector => document.querySelector(selector);
const $$ = selector => document.querySelectorAll(selector);
const root = document.documentElement;
const menu = $("#menu");
const navigation = $("#navigation");

function showMenu(open) {
  menu.setAttribute("aria-expanded", String(open));
  navigation.classList.toggle("open", open);
  menu.querySelector("use").setAttribute("href", open ? "#close" : "#bars");
}

menu.addEventListener("click", event => {
  const open = !navigation.classList.contains("open");
  showMenu(open);
  if (open && event.detail === 0) navigation.querySelector("a").focus();
});
document.addEventListener("click", event => {
  if (!menu.contains(event.target)) showMenu(false);
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && navigation.classList.contains("open")) {
    showMenu(false);
    menu.focus();
  }
});
$(".topbar").addEventListener("focusout", event => {
  if (!$(".topbar").contains(event.relatedTarget)) showMenu(false);
});
matchMedia("(max-width: 735px)").addEventListener("change", () => showMenu(false));

// Open a linked FAQ before the browser scrolls to its summary.
function revealAnswer() {
  const answer = document.getElementById(location.hash.slice(1));
  if (answer instanceof HTMLDetailsElement) answer.open = true;
}
window.addEventListener("hashchange", revealAnswer);
revealAnswer();
for (const link of $$('a[href^="#"]')) {
  link.addEventListener("click", () => {
    if (link.hash === location.hash) revealAnswer();
  });
}

const shots = {
  editor: "showing TypeScript with the file sidebar, highlighted code and minimap",
  search: "finding and replacing a function name in a Rust file",
  languages: "with a JSON file open and the language picker visible",
};
const views = [...$$("[data-view]")];
const viewer = $("#viewer");
const preview = $("#preview");
const zoom = $("#zoom-area");
const zoomButton = $("#zoom-button");
let current = 0;

function setZoom(enabled, x = .5, y = .5) {
  zoom.classList.toggle("zoomed", enabled);
  zoomButton.setAttribute("aria-label", enabled ? "Zoom out" : "Zoom in");
  zoom.tabIndex = enabled ? 0 : -1;
  if (enabled) {
    zoom.scrollTo(zoom.scrollWidth * x - zoom.clientWidth / 2, zoom.scrollHeight * y - zoom.clientHeight / 2);
  }
}

function showShot(index) {
  current = (index + views.length) % views.length;
  const active = views[current];
  const name = active.dataset.view;
  const label = active.textContent.trim();
  const theme = root.dataset.theme;
  const path = "images/" + name + "-" + theme + ".png";
  for (const view of views) view.setAttribute("aria-pressed", String(view === active));
  preview.href = path;
  preview.setAttribute("aria-label", "Enlarge screenshot of " + label);
  $("#view-title").textContent = label;
  setZoom(false);
  for (const image of [$("#screenshot"), $("#expanded")]) {
    image.alt = "Caret in " + theme + " mode " + shots[name] + ".";
    image.src = path;
  }
}
views.forEach((button, index) => button.addEventListener("click", () => showShot(index)));

function applyTheme(mode) {
  root.dataset.theme = mode;
  const dark = mode === "dark";
  $('meta[name="theme-color"]').content = dark ? "#080d25" : "#c2e7ff";
  for (const button of $$("[data-mode]")) {
    button.setAttribute("aria-pressed", String(button.dataset.mode === mode));
  }
  for (const button of $$(".flip")) {
    const label = dark ? "Try light mode" : "Try dark mode";
    button.setAttribute("aria-label", label);
    button.querySelector("span").textContent = label;
    button.querySelector("use").setAttribute("href", dark ? "#sun" : "#moon");
  }
  showShot(current);
}

function changeTheme(mode) {
  applyTheme(mode);
  try { localStorage.setItem("caret-theme", mode); } catch { /* Private browsing */ }
}

applyTheme(root.dataset.theme);
for (const button of $$("[data-mode]")) {
  button.addEventListener("click", () => changeTheme(button.dataset.mode));
}
for (const button of $$(".flip")) {
  button.addEventListener("click", () => changeTheme(root.dataset.theme === "dark" ? "light" : "dark"));
}

preview.addEventListener("click", event => {
  if (event.ctrlKey || event.metaKey || event.shiftKey || !viewer.showModal) return;
  event.preventDefault();
  viewer.showModal();
  // On phones, open at a readable scale with the relevant tool in view.
  if (window.innerWidth <= 560) {
    const center = { editor: .43, search: .71, languages: .88 };
    setZoom(true, center[views[current].dataset.view], 0);
  }
});
$("#prev").addEventListener("click", () => showShot(current - 1));
$("#next").addEventListener("click", () => showShot(current + 1));
viewer.addEventListener("keydown", event => {
  if (zoom.classList.contains("zoomed")) return;
  if (event.key === "ArrowLeft") showShot(current - 1);
  if (event.key === "ArrowRight") showShot(current + 1);
});
viewer.addEventListener("close", () => setZoom(false));
zoomButton.addEventListener("click", () => {
  setZoom(!zoom.classList.contains("zoomed"));
  if (zoom.classList.contains("zoomed")) zoom.focus({ preventScroll: true });
});
$("#expanded").addEventListener("click", event => {
  const image = event.currentTarget;
  const x = event.offsetX / image.width;
  const y = event.offsetY / image.height;
  setZoom(!zoom.classList.contains("zoomed"), x, y);
});

const groups = $$(".key-guide button");
function chooseGroup(selected) {
  for (const button of groups) {
    const active = button === selected;
    button.setAttribute("aria-pressed", String(active));
    document.getElementById(button.getAttribute("aria-controls")).hidden = !active;
  }
}
for (const button of groups) button.addEventListener("click", () => chooseGroup(button));
chooseGroup(groups[0]);

// Caret 1.3.0 language picker, with FreeMarker delimiter variants grouped.
const languages = [
  "ABAP", "AES", "Apex", "ATS", "Azure CLI", "Batch", "Bicep", "C", "C#", "C++",
  "CameLIGO", "Clojure", "CoffeeScript", "CSP", "CSS", "Cypher", "Dart", "DAX",
  "Diff", "Dockerfile", "ECL", "Elixir", "F#", "Flow9", "FreeMarker2", "Go", "GraphQL",
  "Handlebars", "HTML", "INI", "Java", "JavaScript", "JSON", "JSX", "Julia", "Kotlin",
  "LaTeX", "Less", "Lexon", "Liquid", "Lua", "Markdown", "MDX", "MIPS", "Modula-3",
  "MySQL", "Objective-C", "Pascal", "PascaLIGO", "Perl", "PHP", "PLA", "PostgreSQL",
  "PowerShell", "PQ", "Protobuf", "Pug", "Python", "Q#", "R", "Razor", "Redis",
  "Redshift", "reStructuredText", "Ruby", "Rust", "Sass", "Scala", "Scheme", "Shell",
  "Small Basic", "Solidity", "SPARQL", "SQL", "StructuredText", "SystemVerilog",
  "Swift", "Tcl", "Terraform", "TOML", "TSX", "Twig", "TypeScript", "TypeSpec", "V",
  "Visual Basic", "WebGPU Shading Language", "XML", "YAML",
];
const query = $("#query");
function filterLanguages() {
  const term = query.value.trim().toLowerCase();
  const matches = languages.filter(name => name.toLowerCase().includes(term));
  $("#results").textContent = matches.length
    ? matches.length + " of " + languages.length + " languages and formats"
    : "No matches. Try another language name.";
  const list = $("#language-list ul");
  list.replaceChildren(...matches.map(name => {
    const item = document.createElement("li");
    item.textContent = name;
    return item;
  }));
  list.scrollTop = 0;
}
query.addEventListener("input", filterLanguages);
$("#browse").addEventListener("click", () => {
  query.value = "";
  filterLanguages();
  $("#language-list").showModal();
});

for (const dialog of $$("dialog")) {
  dialog.addEventListener("click", event => {
    if (event.target !== dialog) return;
    const rect = dialog.getBoundingClientRect();
    if (event.clientX < rect.left || event.clientX > rect.right ||
        event.clientY < rect.top || event.clientY > rect.bottom) dialog.close();
  });
}
