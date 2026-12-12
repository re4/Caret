import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  AlignLeft, Braces, CaseSensitive, ChevronDown, Clock3, CodeXml, Copy,
  Database, Ellipsis, FileCode2, FilePlus2, FileText, FolderOpen, Hash,
  Languages, Minus, Monitor, Moon, PanelLeft, Plus, Printer, Redo2, Replace,
  Save, Search, Square, Sun, Undo2, WrapText, X, type IconNode,
} from "lucide";
import { $, ask, button, dismiss, el, icon, menu, notify, type Item, type Menu } from "./controls";
import { backups } from "./backup";
import { Tab, Workspace } from "./editor";
import { languageList, languageName, fromName } from "./languages";
import { applyTheme, followSystem } from "./theme";
import { encodings, endings, fileName, fileSize, type Startup, type Theme } from "./types";
import "./app.css";

const app = getCurrentWindow();
const title = "Caret";

function fileIcon(id: string) {
  const group: Record<string, [IconNode, string]> = {
    javascript: [Braces, "amber"], typescript: [Braces, "blue"], json: [Braces, "amber"],
    jsx: [CodeXml, "amber"], tsx: [CodeXml, "blue"],
    rust: [FileCode2, "orange"], python: [FileCode2, "blue"], html: [CodeXml, "orange"],
    xml: [CodeXml, "green"], markdown: [Hash, "blue"], css: [Hash, "violet"],
    plaintext: [FileText, "muted"], toml: [AlignLeft, "green"], sql: [Database, "blue"],
  };
  const [shape, color] = group[id] ?? [FileCode2, "green"];
  const svg = icon(shape);
  svg.classList.add(color);
  return svg;
}

async function start({ session: s, version, warnings }: Startup) {
  const work = new Workspace(s);
  const ed = work.editor;
  const focus = () => ed.focus();
  const command = (id: string) => () => {
    focus();
    ed.trigger("caret", id, null);
  };
  const show = (anchor: HTMLElement | MouseEvent, rows: Menu, search?: string) =>
    menu(anchor, rows, focus, search);
  const action = (label: string, run: Item["run"], keys?: string, glyph?: IconNode): Item =>
    ({ label, run, keys, glyph });

  const create = () => work.newTab();
  const open = () => work.open();
  const save = () => work.save();
  const saveAs = () => work.save(work.current, true);
  const saveAll = async () => {
    for (const t of work.tabs) if (t.dirty && !await work.save(t)) break;
  };
  const close = () => work.close([work.current]);
  const find = command("actions.find");
  const replace = command("editor.action.startFindReplaceAction");
  const goto = command("editor.action.gotoLine");
  const commands = command("editor.action.quickCommand");
  const print = () => {
    const page = $("#print");
    page.textContent = work.current.model.getValue();
    window.print();
    page.textContent = "";
  };
  const recentItems = (): Menu => [
    ...s.Recent.map(path => ({ label: path, detail: path, run: () => work.open([path]), glyph: Clock3 })),
    null, { label: "Clear recent files", run: () => { s.Recent = []; render(); }, disabled: !s.Recent.length },
  ];
  const showRecent = () => show($("#recent-actions"), recentItems());
  const recentFromMenu = () => show($("#file-menu"), recentItems(), "Filter recent files");
  const tabItems = (tab: Tab): Menu => {
    const i = work.tabs.indexOf(tab);
    const path = tab.info.FilePath;
    return [
      action("Close", () => work.close([tab]), "Ctrl+W", X),
      action("Close others", () => work.close(work.tabs.filter(t => t !== tab))),
      action("Close to the left", () => work.close(work.tabs.slice(0, i))),
      action("Close to the right", () => work.close(work.tabs.slice(i + 1))),
      null,
      { label: "Copy path", run: () => navigator.clipboard.writeText(path!), disabled: !path, glyph: Copy },
      { label: "Show in Explorer", run: () => invoke("reveal_file", { path }), disabled: !path, glyph: FolderOpen },
    ];
  };

  function showLanguages(anchor: HTMLElement) {
    const choose = (id?: string) => {
      work.current.setLanguage(id);
      render();
    };
    show(anchor, [
      { label: "Auto detect", checked: work.current.auto, run: () => choose() },
      { label: "Plain Text", checked: !work.current.auto && work.current.language === "plaintext",
        run: () => choose("plaintext") }, null,
      ...languageList.filter(([id]) => id !== "plaintext").map(([id, label]) => ({
        label, checked: !work.current.auto && work.current.language === id, run: () => choose(id),
      })),
    ], "Choose a language");
  }
  const language = button("Plain Text", () => showLanguages(language));
  language.title = "Change language (Ctrl+K)";
  const encoding = button("UTF-8", () => show(encoding, encodings.map(name => ({
    label: name, checked: work.current.info.EncodingName === name,
    run: () => { work.current.info.EncodingName = name; status(); },
  }))));
  encoding.title = "Save with encoding";
  const ending = button("CRLF", () => show(ending, endings.map(name => ({
    label: name, checked: work.current.info.LineEnding === name,
    run: () => { work.current.info.LineEnding = name; work.showEndings(); status(); },
  }))));
  ending.title = "Line endings";
  const position = button("Ln 1, Col 1", goto);
  position.title = "Go to line (Ctrl+G)";
  const stats = el("span", "stats");
  const selected = el("span", "selected");
  const zoom = button("100%", () => work.zoom(0));
  zoom.title = "Reset zoom (Ctrl+0)";
  const wrap = button("Word wrap (Alt+Z)", () => toggle("WordWrap"), WrapText);
  $("#status-left").append(position, selected, stats);
  $("#status-right").append(wrap, language, encoding, ending, zoom);

  type Flag = "ShowSidebar" | "WordWrap" | "ShowWhiteSpace" | "ShowEndOfLine" |
    "ShowLineNumbers" | "ShowIndentGuide" | "ShowMinimap" | "AlwaysOnTop";
  function toggle(key: Flag) {
    s[key] = !s[key];
    if (key === "AlwaysOnTop") void app.setAlwaysOnTop(s[key]).catch(notify);
    work.configure();
    render();
    focus();
  }
  const flag = (label: string, key: Flag, keys?: string): Item =>
    ({ label, checked: s[key], run: () => toggle(key), keys });

  const checkUpdates = async () => {
    const latest = await invoke<string | null>("check_updates");
    if (!latest) return notify("Caret " + version + " is up to date.");
    if (await ask("Caret " + latest + " is available", "Installed version " + version,
      ["Cancel", "View releases"]) === "View releases") await invoke("open_releases");
  };
  const menus: Record<string, () => Menu> = {
    File: () => [
      action("New file", create, "Ctrl+N", FilePlus2), action("Open file…", open, "Ctrl+O", FolderOpen),
      action("Open recent…", recentFromMenu, undefined, Clock3), null,
      action("Save", save, "Ctrl+S", Save), action("Save as…", saveAs, "Ctrl+Shift+S"),
      action("Save all", saveAll, "Ctrl+Alt+S"), null,
      action("Backup manager…", () => backups(work), "Ctrl+B", Database),
      action("Print…", print, "Ctrl+P", Printer), null,
      action("Close tab", close, "Ctrl+W"), action("Close all tabs", () => work.close([...work.tabs])),
      action("Exit", () => app.close(), "Alt+F4"),
    ],
    Edit: () => [
      action("Undo", command("undo"), "Ctrl+Z", Undo2), action("Redo", command("redo"), "Ctrl+Y", Redo2), null,
      action("Cut", command("editor.action.clipboardCutAction"), "Ctrl+X"),
      action("Copy", command("editor.action.clipboardCopyAction"), "Ctrl+C", Copy),
      action("Paste", command("editor.action.clipboardPasteAction"), "Ctrl+V"),
      action("Select all", command("editor.action.selectAll"), "Ctrl+A"), null,
      action("Duplicate line", command("editor.action.copyLinesDownAction"), "Ctrl+D"),
      action("Move line up", command("editor.action.moveLinesUpAction"), "Alt+↑"),
      action("Move line down", command("editor.action.moveLinesDownAction"), "Alt+↓"),
      action("Toggle comment", command("editor.action.commentLine"), "Ctrl+/"), null,
      action("Uppercase", command("editor.action.transformToUppercase"), "Ctrl+Shift+U", CaseSensitive),
      action("Lowercase", command("editor.action.transformToLowercase"), "Ctrl+U"),
      action("Trim trailing whitespace", command("editor.action.trimTrailingWhitespace")),
      action("Indent with spaces", command("editor.action.indentationToSpaces")),
      action("Indent with tabs", command("editor.action.indentationToTabs")),
    ],
    Search: () => [
      action("Find…", find, "Ctrl+F", Search), action("Replace…", replace, "Ctrl+H", Replace),
      action("Find next", command("editor.action.nextMatchFindAction"), "F3"),
      action("Find previous", command("editor.action.previousMatchFindAction"), "Shift+F3"),
      null, action("Go to line…", goto, "Ctrl+G"), action("Editor commands…", commands, "F1"),
    ],
    View: () => [
      flag("File sidebar", "ShowSidebar", "Ctrl+Shift+E"), flag("Word wrap", "WordWrap", "Alt+Z"),
      flag("Line numbers", "ShowLineNumbers"), flag("Indent guides", "ShowIndentGuide"),
      flag("Whitespace", "ShowWhiteSpace"), flag("Line endings", "ShowEndOfLine"),
      flag("Minimap", "ShowMinimap"), flag("Always on top", "AlwaysOnTop"), null,
      action("Fold all", command("editor.foldAll")), action("Unfold all", command("editor.unfoldAll")),
      null, action("Zoom in", () => work.zoom(1), "Ctrl++"),
      action("Zoom out", () => work.zoom(-1), "Ctrl+−"), action("Reset zoom", () => work.zoom(0), "Ctrl+0"),
    ],
    Language: () => [],
    Help: () => [
      action("Editor commands…", commands, "F1"), action("Check for updates", checkUpdates),
      action("GitHub releases", () => invoke("open_releases")), null,
      action("About Caret", () => ask("Caret " + version, "Text and code editor for Windows\nBuilt with Rust, Tauri and Monaco Editor\nGPL-3.0")),
    ],
  };
  for (const [label, items] of Object.entries(menus)) {
    const b = button(label, () => label === "Language" ? showLanguages(b) : show(b, items()));
    b.id = label.toLowerCase() + "-menu";
    b.setAttribute("aria-haspopup", "menu");
    b.onpointerenter = () => {
      if ($("nav").querySelector("[aria-expanded=true]") && !b.hasAttribute("aria-expanded")) b.click();
    };
    $("nav").append(b);
  }

  function theme(mode: Theme, label: string, glyph: IconNode) {
    const b = button(label + " theme", () => {
      s.Theme = mode;
      applyTheme(mode);
      focus();
    }, glyph);
    b.dataset.mode = mode;
    $("#themes").append(b);
  }
  theme("light", "Light", Sun);
  theme("dark", "Dark", Moon);
  theme("system", "System", Monitor);
  applyTheme(s.Theme);
  followSystem(() => s.Theme);

  const maximize = button("Maximize", () => app.toggleMaximize(), Square);
  const syncMaximize = async () => {
    const maximized = await app.isMaximized();
    maximize.title = maximized ? "Restore" : "Maximize";
    maximize.setAttribute("aria-label", maximize.title);
    maximize.replaceChildren(icon(maximized ? Copy : Square, 13));
  };
  $("#controls").append(button("Minimize", () => app.minimize(), Minus), maximize,
    button("Close window", () => app.close(), X, "exit"));
  window.addEventListener("resize", syncMaximize);
  void syncMaximize();

  const sidebar = button("Toggle file sidebar (Ctrl+Shift+E)", () => toggle("ShowSidebar"), PanelLeft);
  $("#sidebar-toggle").append(sidebar);
  $("#add").append(button("New file (Ctrl+N)", create, Plus));
  $("#tools").append(button("Open file (Ctrl+O)", open, FolderOpen),
    button("Save (Ctrl+S)", save, Save), button("Find (Ctrl+F)", find, Search));
  $("#file-actions").append(button("New file", create, Plus), button("Open file", open, FolderOpen));
  $("#recent-actions").append(button("Manage recent files", showRecent, Ellipsis));
  for (const [label, run, keys, shape] of [
    ["Open file", open, "Ctrl+O", FolderOpen],
    ["Choose language", () => language.click(), "Ctrl+K", Languages],
    ["Editor commands", commands, "F1", CodeXml],
  ] as const) {
    const b = button(label, run);
    b.prepend(icon(shape, 17));
    b.append(el("kbd", "", keys));
    $("#shortcuts").append(b);
  }

  const strip = $("#tabs");
  strip.onwheel = e => { strip.scrollLeft += e.deltaY; };
  function tabButton(t: Tab, inSidebar: boolean) {
    const row = el("div", inSidebar ? "file-row" : "tab");
    row.classList.toggle("active", work.current === t);
    const select = button(t.info.FileName, () => work.select(t));
    select.title = t.info.FilePath ?? t.info.FileName;
    select.replaceChildren(fileIcon(t.language), el("span", "truncate", t.info.FileName));
    if (!inSidebar) {
      select.setAttribute("role", "tab");
      select.setAttribute("aria-selected", String(work.current === t));
    }
    row.append(select, button("Close " + t.info.FileName, () => work.close([t]), X, "close-tab"));
    row.onauxclick = e => { if (e.button === 1) void work.close([t]); };
    row.oncontextmenu = e => { e.preventDefault(); show(e, tabItems(t)); };
    row.classList.toggle("dirty", t.dirty);
    return row;
  }

  let currentTitle = "";
  function render() {
    $("aside").hidden = !s.ShowSidebar;
    sidebar.setAttribute("aria-pressed", String(s.ShowSidebar));
    strip.replaceChildren(...work.tabs.map(t => tabButton(t, false)));
    strip.querySelector(".active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    $("#files").replaceChildren(...work.tabs.map(t => tabButton(t, true)));
    const recent = $("#recent");
    recent.replaceChildren();
    for (const path of s.Recent) {
      const name = fileName(path);
      const b = button(name, () => work.open([path]));
      b.replaceChildren(fileIcon(fromName(name) ?? "plaintext"), el("span", "truncate", name));
      b.title = path;
      recent.append(b);
    }
    if (!s.Recent.length) recent.append(el("p", "muted", "No recent files"));
    wrap.setAttribute("aria-pressed", String(s.WordWrap));
    status();
  }

  function status() {
    const tab = work.current;
    const { model, info } = tab;
    const windowTitle = (tab.dirty ? "• " : "") + (info.FilePath || info.FileName) + " — " + title;
    if (windowTitle !== currentTitle) {
      currentTitle = windowTitle;
      void app.setTitle(currentTitle);
    }
    for (const row of document.querySelectorAll(".tab.active, .file-row.active")) {
      row.classList.toggle("dirty", tab.dirty);
      if (row.getAttribute("data-lang") !== tab.language) {
        row.setAttribute("data-lang", tab.language);
        row.querySelector("svg")?.replaceWith(fileIcon(tab.language));
      }
    }
    const pos = ed.getPosition();
    if (pos) position.textContent = "Ln " + pos.lineNumber + ", Col " + pos.column;
    const selectedChars = (ed.getSelections() ?? []).reduce((n, range) => n + model.getValueLengthInRange(range), 0);
    selected.textContent = selectedChars ? selectedChars.toLocaleString() + " selected" : "";
    const lines = model.getLineCount();
    stats.textContent = model.getValueLength().toLocaleString() + " chars  ·  " +
      lines.toLocaleString() + (lines === 1 ? " line" : " lines") +
      (tab.large ? "  ·  Large file" : info.FileSize ? "  ·  " + fileSize(info.FileSize) : "");
    if (language.dataset.lang !== tab.language) {
      language.dataset.lang = tab.language;
      language.replaceChildren(icon(CodeXml, 14), languageName(tab.language), icon(ChevronDown, 12));
    }
    encoding.textContent = info.EncodingName;
    ending.textContent = info.LineEnding;
    zoom.textContent = Math.round(tab.fontSize / 14 * 100) + "%";
    $("#welcome").hidden = !!(info.FilePath || model.getValueLength() || !tab.auto || tab.dirty);
  }
  work.onRender = render;
  work.onStatus = status;
  render();
  if (warnings.length) notify(warnings.join("\n"));

  const shortcuts: Record<string, Item["run"]> = {
    n: create, o: open, s: save, "shift+s": saveAs, "alt+s": saveAll, w: close,
    b: () => backups(work), p: print, k: () => language.click(), "shift+e": () => toggle("ShowSidebar"),
    d: command("editor.action.copyLinesDownAction"), u: command("editor.action.transformToLowercase"),
    "shift+u": command("editor.action.transformToUppercase"), g: goto,
    tab: () => work.cycle(1), "shift+tab": () => work.cycle(-1),
    "=": () => work.zoom(1), "shift++": () => work.zoom(1), "+": () => work.zoom(1),
    "-": () => work.zoom(-1), "0": () => work.zoom(0),
  };
  window.addEventListener("keydown", e => {
    if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) e.preventDefault();
    if (document.querySelector("dialog[open]") || e.isComposing) return;
    const key = (e.altKey ? "alt+" : "") + (e.shiftKey ? "shift+" : "") + e.key.toLowerCase();
    const run = e.ctrlKey ? shortcuts[key] : key === "alt+z" ? () => toggle("WordWrap") : undefined;
    if (!run) return;
    e.preventDefault();
    e.stopPropagation();
    dismiss();
    void Promise.resolve(run()).catch(notify);
  }, true);

  let closing = false;
  await app.onCloseRequested(async e => {
    e.preventDefault();
    if (closing || work.tabs.some(t => t.saving)) return;
    closing = true;
    document.body.inert = true;
    try {
      await invoke("finish", { session: work.snapshot() });
    } catch (err) {
      document.body.inert = false;
      closing = false;
      await ask("Could not save the session", String(err));
      focus();
    }
  });
  await app.onDragDropEvent(e => {
    $("#drop").hidden = e.payload.type !== "enter" && e.payload.type !== "over";
    if (e.payload.type === "drop") void work.open(e.payload.paths);
  });
  const pending = async () => work.open(await invoke<string[]>("take_paths"));
  await app.listen("open-pending", pending);
  await pending();
  focus();
}

invoke<Startup>("startup").then(start).catch(err => {
  notify("Could not start Caret. " + err);
  console.error(err);
});
