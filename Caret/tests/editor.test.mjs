// Exercise the same embedded assets as the desktop app in an isolated Edge context.
// Only the native IPC transport is stubbed. The Monaco models and workers are real.
import { test } from "node:test";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { fileURLToPath } from "node:url";
import { readFile } from "node:fs/promises";

const dist = new URL("../dist/", import.meta.url);
const config = JSON.parse(await readFile(new URL("../tauri.conf.json", import.meta.url)));
const source = [
  "import type { User } from './types';",
  "",
  "interface Project {",
  "  readonly name: string;",
  "  owner?: User;",
  "}",
  "",
  "// Filter out inactive workspaces",
  "export async function loadProjects(limit = 12): Promise<Project[]> {",
  "  const response = await fetch('/api/projects');",
  "  const projects = await response.json() as Project[];",
  "  return projects.filter(p => p.owner?.active ?? false).slice(0, limit);",
  "}",
].join("\n");

async function setup(t) {
  const browser = await chromium.launch({ channel: process.env.CARET_BROWSER || "msedge", headless: true });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 1120, height: 680 } });
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", msg => { if (msg.type() === "error") errors.push(msg.text()); });
  t.after(() => assert.deepEqual(errors, []));
  await page.route("**/*", async route => {
    const url = new URL(route.request().url());
    const file = url.pathname.slice(1);
    if (url.host !== "caret.test" || !/^[\w.]+$/.test(file)) return route.abort();
    if (file === "favicon.ico") return route.fulfill({ status: 204 });
    await route.fulfill({ path: fileURLToPath(new URL(file, dist)),
      headers: { "content-security-policy": config.app.security.csp } });
  });
  await page.addInitScript(({ source }) => {
    const handlers = new Map();
    window.dropFiles = paths => handlers.get("tauri://drag-drop")({ payload: { paths, position: { x: 0, y: 0 } } });
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "main" } },
      transformCallback: f => f,
      invoke: async (cmd, args) => {
        switch (cmd) {
          case "startup": return { version: "test", warnings: [], session: {
            Tabs: [], ActiveTabIndex: 0, Recent: [], Theme: "dark", ShowLineNumbers: true,
            ShowIndentGuide: true, ShowSidebar: false, ShowMinimap: false,
          } };
          case "plugin:event|listen": handlers.set(args.event, args.handler); return 1;
          case "plugin:window|close": return handlers.get("tauri://close-requested")({});
          case "plugin:window|is_maximized": return false;
          case "take_paths": return [];
          case "pick_files": return ["projects.ts", "main.rs", "Cargo.toml"];
          case "open_file": return {
            FileName: args.path, FilePath: "C:/" + args.path,
            Content: args.path.endsWith(".ts") ? source : args.path.endsWith(".rs")
              ? "fn main() {\n    println!(\"Hello\");\n}" : "[package]\nname = \"caret\"",
            EncodingName: "UTF-8", LineEnding: "LF", FileSize: 417,
          };
          case "save_file": {
            window.saved = args.document;
            if (!window.destination) return null;
            return { FileName: window.destination, FilePath: "C:/" + window.destination,
              FileSize: args.document.Content.length };
          }
          case "detect_language": return args.sample.includes("fn ") ? "rust" : null;
          case "finish": window.session = args.session; break;
        }
      },
    };
  }, { source });
  await page.goto("http://caret.test/index.html");
  await page.waitForSelector(".tab.active");
  return page;
}

async function capture(page, name) {
  if (process.env.CARET_CAPTURE)
    await page.screenshot({ path: process.env.CARET_CAPTURE + "/" + name + ".png" });
}

test("theme, highlighted tabs, per-tab zoom, search and narrow layout", async t => {
  const page = await setup(t);
  await capture(page, "start");
  await page.keyboard.press("Control+o");
  await page.waitForSelector('#status-right [data-lang="toml"]');
  assert.equal(await page.locator(".tab").count(), 3);
  await page.getByRole("tab", { name: "main.rs" }).click();
  await page.waitForSelector('#status-right [data-lang="rust"]');
  await page.keyboard.press("Control+=");
  assert.equal(await page.locator("#status-right button:last-child").innerText(), "107%");
  await page.getByRole("tab", { name: "projects.ts" }).click();
  assert.equal(await page.locator("#status-right button:last-child").innerText(), "100%");
  await page.waitForSelector('#status-right [data-lang="typescript"]');
  await page.waitForFunction(() => new Set(Array.from(document.querySelectorAll(".view-line span"),
    span => getComputedStyle(span).color)).size >= 5);
  const keywordColor = () => page.locator(".view-line").first().locator("span").evaluateAll(spans =>
    getComputedStyle(spans.find(s => s.textContent === "import") ?? spans.at(-1)).color);
  const dark = await keywordColor();
  await capture(page, "dark");
  await page.getByTitle("Light theme").click();
  assert.equal(await page.locator("html").getAttribute("data-theme"), "light");
  assert.notEqual(await keywordColor(), dark);
  await page.keyboard.press("Control+Shift+e");
  await capture(page, "light");
  await page.keyboard.press("Control+f");
  await page.waitForSelector(".find-widget.visible");
  await page.keyboard.press("Escape");
  await page.getByTitle("System theme").click();
  await page.emulateMedia({ colorScheme: "dark" });
  await page.waitForSelector('html[data-theme="dark"]');
  await page.setViewportSize({ width: 620, height: 400 });
  await page.getByText("View", { exact: true }).first().click();
  await capture(page, "small");
  assert.ok(await page.locator("header, footer, #strip").evaluateAll(rows =>
    rows.every(row => row.scrollWidth <= row.clientWidth)));
  await page.keyboard.press("Escape");
  await page.getByTitle("Close window").click();
  await page.waitForFunction(() => !!window.session);
  const state = await page.evaluate(() => window.session);
  assert.equal(state.Theme, "system");
  assert.ok(state.ShowSidebar);
  assert.equal(state.Tabs[1].FontSize, 15);
  assert.equal(state.Tabs[0].Content, undefined);
});

test("editor context menus and submenus stay readable over code in both themes", async t => {
  const page = await setup(t);
  await page.keyboard.press("Control+o");
  await page.getByRole("tab", { name: "projects.ts" }).click();

  function luminance(color) {
    assert.match(color, /^rgb\(/, "menu colors must be opaque: " + color);
    const [r, g, b] = color.match(/\d+/g).map(value => {
      const c = Number(value) / 255;
      return c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4;
    });
    return .2126 * r + .7152 * g + .0722 * b;
  }

  async function checkItem(item, highlighted = false) {
    const [background, ...labels] = await item.evaluate((row, highlighted) => [
      getComputedStyle(highlighted ? row : row.closest(".monaco-menu").parentElement).backgroundColor,
      getComputedStyle(row.querySelector(".action-label")).color,
      getComputedStyle(row.querySelector(".keybinding")).color,
    ], highlighted);
    const bg = luminance(background);
    for (const label of labels) {
      const fg = luminance(label);
      const contrast = (Math.max(fg, bg) + .05) / (Math.min(fg, bg) + .05);
      assert.ok(contrast >= 4.5, label + " on " + background);
    }
    return background;
  }

  const menus = page.locator(".monaco-menu");
  const firstItem = menu => menu.locator(".action-menu-item").first();
  const panels = [];
  for (const theme of ["Dark", "Light"]) {
    await page.getByTitle(theme + " theme").click();
    await page.locator("#editor").click({ button: "right", position: { x: 130, y: 25 } });
    const item = firstItem(menus.first());
    const panel = await checkItem(item);
    panels.push(panel);
    await item.hover();
    assert.notEqual(await checkItem(item, true), panel);
    await menus.first().locator(".monaco-submenu-item").first().hover();
    assert.equal(await checkItem(firstItem(menus.nth(1))), panel);
    await capture(page, "context-menu-" + theme.toLowerCase());
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await menus.first().waitFor({ state: "hidden" });
  }
  assert.notEqual(panels[0], panels[1]);
});

test("draft survival, cancel Save As, language overrides and close prompts", async t => {
  const page = await setup(t);
  await page.keyboard.insertText("fn test() {}");
  await page.waitForSelector('#status-right [data-lang="rust"]');
  await page.keyboard.press("Control+d");
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+k");
  await page.getByPlaceholder("Choose a language").fill("python");
  await page.keyboard.press("Enter");
  await page.waitForSelector('#status-right [data-lang="python"]');
  await page.keyboard.press("Control+w");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  assert.equal(await page.evaluate(() => window.saved.Content), "fn test() {}");
  assert.equal(await page.locator(".tab.dirty").count(), 1);
  await page.keyboard.press("Control+n");
  assert.equal(await page.locator(".tab").count(), 2);
  await page.keyboard.press("Control+Tab");
  await page.waitForSelector(".tab.active.dirty");
  await page.getByTitle("Close window").click();
  await page.waitForFunction(() => !!window.session);
  const state = await page.evaluate(() => window.session);
  assert.equal(state.Tabs[0].Content, "fn test() {}");
  assert.equal(state.Tabs[0].AutoDetectLanguage, false);
  assert.equal(state.Tabs[0].Language, "python");
  assert.equal(state.ActiveTabIndex, 0);
});

test("Save As applies TSX syntax and persists encoding and line endings", async t => {
  const page = await setup(t);
  await page.keyboard.insertText('export const Hello = () => <Card title="Hello">{name}</Card>;');
  await page.getByTitle("Save with encoding").click();
  await page.getByRole("menuitemradio", { name: "UTF-16 BE" }).click();
  await page.getByTitle("Line endings").click();
  await page.getByRole("menuitemradio", { name: "LF", exact: true }).click();
  await page.evaluate(() => { window.destination = "hello.tsx"; });
  await page.keyboard.press("Control+Shift+s");
  await page.waitForSelector('#status-right [data-lang="tsx"]');
  assert.equal(await page.locator(".tab.dirty").count(), 0);
  const doc = await page.evaluate(() => window.saved);
  assert.equal(doc.EncodingName, "UTF-16 BE");
  assert.equal(doc.LineEnding, "LF");
  await page.waitForFunction(() => [...document.querySelectorAll(".view-line span")]
    .some(span => span.textContent === "<Card" && getComputedStyle(span).color === "rgb(255, 153, 173)"));
  await page.keyboard.press("Control+k");
  assert.ok(await page.locator(".menu-list [role=menuitemradio]").count() > 80);
  await page.keyboard.press("Escape");
  await page.evaluate(() => window.dropFiles(["main.rs", "main.rs"]));
  await page.waitForSelector('#status-right [data-lang="rust"]');
  assert.equal(await page.locator(".tab").count(), 2);
  await page.getByText("View", { exact: true }).first().click();
  await page.getByText("Line endings", { exact: true }).click();
  await page.waitForSelector(".end-mark");
  await page.getByRole("tab", { name: "main.rs" }).click({ button: "right" });
  await page.getByText("Close others", { exact: true }).click();
  assert.equal(await page.locator(".tab").count(), 1);
});

test("closing after a failed session write leaves the draft editable", async t => {
  const page = await setup(t);
  await page.evaluate(() => {
    const original = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = (command, args) => command === "finish"
      ? Promise.reject("No space left") : original(command, args);
  });
  await page.keyboard.insertText("draft");
  await page.getByTitle("Close window").click();
  await page.getByText("No space left").waitFor();
  await page.getByRole("button", { name: "OK" }).click();
  await page.keyboard.insertText(" 2");
  await page.keyboard.press("Control+s");
  assert.equal(await page.evaluate(() => window.saved.Content), "draft 2");
});
