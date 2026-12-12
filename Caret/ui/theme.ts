import { editor } from "monaco-editor";
import type { Theme } from "./types";

const system = matchMedia("(prefers-color-scheme: dark)");

function define(dark: boolean) {
  const pick = (night: string, day: string) => dark ? night : day;
  const surface = pick("#17191F", "#FFFFFF");
  const foreground = pick("#DDE1EB", "#252B38");
  const accent = pick("#A5B4FF", "#4859CE");
  const panel = pick("#22252E", "#F7F8FC");
  const border = pick("#383D49", "#DADDE8");
  const muted = pick("#8B95A9", "#616D80");
  const tokens = [
    ["comment", "8D9BB0", "627186", "italic"],
    ["keyword", "C4A1FF", "8043BA"],
    ["keyword.control", "F895BD", "B22666"],
    ["keyword.type", "72D6D4", "006E71"],
    ["keyword.json", "93C5FF", "215CAE"],
    ["key", "97C6FF", "255EAD"],
    ["string.key.json", "97C6FF", "255EAD"],
    ["string", "A6D98B", "32701E"],
    ["string.escape", "F5BE70", "944F08"],
    ["number", "F6BA85", "A04B13"],
    ["regexp", "F4AAB9", "AC2351"],
    ["type", "77D5D0", "007573"],
    ["type.identifier", "77D5D0", "007573"],
    ["predefined", "89BCFF", "1D58B0"],
    ["function", "89BCFF", "1D58B0"],
    ["delimiter", "B3BDD1", "4E586F"],
    ["operator", "91B6FF", "4051B6"],
    ["tag", "FF99AD", "B12A50"],
    ["attribute.name", "A5C7FF", "305BAD"],
    ["attribute.value", "AADF91", "337122"],
    ["metatag", "F4BB88", "9C4A0B"],
    ["annotation", "F3C47D", "854B09"],
    ["variable", "A1C7FF", "234EA2"],
    ["constant", "FFAE85", "AC421A"],
    ["inserted", "9DD686", "217238"],
    ["deleted", "FE98A9", "BA2543"],
    ["invalid", "FF839B", "BB1734"],
  ];
  editor.defineTheme(dark ? "caret-dark" : "caret-light", {
    base: dark ? "vs-dark" : "vs",
    inherit: true,
    rules: tokens.map(([token, night, day, fontStyle]) => ({
      token, foreground: pick(night, day), fontStyle,
    })),
    colors: {
      "editor.background": surface, "editor.foreground": foreground,
      "editorGutter.background": surface, "editorCursor.foreground": accent,
      "editorLineNumber.foreground": pick("#778197", "#7A8499"),
      "editorLineNumber.activeForeground": accent,
      "editor.lineHighlightBackground": pick("#20232D", "#F3F5FC"),
      "editor.lineHighlightBorder": "#00000000",
      "editor.selectionBackground": pick("#465588AA", "#A7C3FF99"),
      "editor.inactiveSelectionBackground": pick("#434D6A88", "#D9E0F699"),
      "editor.selectionHighlightBackground": pick("#6F89F633", "#B7C6FB66"),
      "editorWhitespace.foreground": pick("#454E62", "#B4BDCD"),
      "editorIndentGuide.background1": pick("#2C303D", "#E7EAF2"),
      "editorIndentGuide.activeBackground1": pick("#50586B", "#BEC6DC"),
      "editorBracketHighlight.foreground1": pick("#F4CD83", "#935213"),
      "editorBracketHighlight.foreground2": pick("#C8A4FF", "#8544B7"),
      "editorBracketHighlight.foreground3": pick("#78C5F9", "#235FAD"),
      "editor.findMatchBackground": pick("#BA7830A0", "#FFBE42AA"),
      "editor.findMatchHighlightBackground": pick("#A58A464D", "#FFDB7877"),
      "editorWidget.background": panel, "editorWidget.foreground": foreground,
      "editorWidget.border": border, "editorSuggestWidget.background": panel,
      "editorSuggestWidget.selectedBackground": pick("#3A4361", "#DFE5FD"),
      "editorHoverWidget.background": panel, "editorHoverWidget.border": border,
      "menu.background": panel, "menu.foreground": foreground, "menu.border": border,
      "input.background": surface, "input.foreground": foreground, "input.border": border,
      "input.placeholderForeground": muted, "focusBorder": accent,
      "list.focusBackground": pick("#353F65", "#DDE4FF"),
      "list.highlightForeground": accent, "scrollbar.shadow": "#00000000",
      "scrollbarSlider.background": pick("#8992A336", "#7B859D39"),
      "scrollbarSlider.hoverBackground": pick("#97A1B46A", "#737E986A"),
      "minimap.background": surface,
    },
  });
}

define(true);
define(false);

export function applyTheme(theme: Theme) {
  const palette = theme === "system" ? system.matches ? "dark" : "light" : theme;
  document.documentElement.dataset.theme = palette;
  editor.setTheme("caret-" + palette);
  for (const button of document.querySelectorAll<HTMLButtonElement>("[data-mode]")) {
    button.setAttribute("aria-pressed", String(button.dataset.mode === theme));
  }
}

export function followSystem(current: () => Theme) {
  system.addEventListener("change", () => {
    if (current() === "system") applyTheme("system");
  });
}
