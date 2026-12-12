import { editor, Range, Uri } from "monaco-editor";
import { invoke } from "@tauri-apps/api/core";
import { $, ask, notify } from "./controls";
import { fromName, languageId } from "./languages";
import type { DocumentInfo, Encoding, Ending, Session, TabState } from "./types";

const largeLimit = 10 * 1024 * 1024;
let sequence = 0;

export class Tab {
  model: editor.ITextModel;
  info: DocumentInfo;
  fontSize: number;
  auto: boolean;
  view: editor.ICodeEditorViewState | null = null;
  position: { CaretOffset: number; ScrollOffsetX: number; ScrollOffsetY: number };
  savedVersion: number;
  savedEncoding: Encoding;
  savedEnding: Ending;
  detection?: number;
  saving = false;

  constructor(data: Partial<TabState>, changed: () => void) {
    this.info = {
      FileName: data.FileName || "Untitled", FilePath: data.FilePath ?? null,
      FileSize: data.FileSize ?? 0, EncodingName: data.EncodingName ?? "UTF-8",
      LineEnding: data.LineEnding ?? "CRLF",
    };
    this.position = {
      CaretOffset: data.CaretOffset ?? 0,
      ScrollOffsetX: data.ScrollOffsetX ?? 0,
      ScrollOffsetY: data.ScrollOffsetY ?? 0,
    };
    this.fontSize = Math.max(6, Math.min(72, data.FontSize || 14));
    this.auto = data.AutoDetectLanguage ?? true;
    const detected = fromName(this.info.FileName);
    const id = this.auto ? detected : languageId(data.Language ?? "");
    const uri = Uri.from({ scheme: "file", path: "/caret/" + ++sequence + "/" + this.info.FileName });
    this.model = editor.createModel(data.Content ?? "", this.large ? "plaintext" : id ?? "plaintext", uri);
    this.savedVersion = data.IsModified ? -1 : this.model.getAlternativeVersionId();
    this.savedEncoding = this.info.EncodingName;
    this.savedEnding = this.info.LineEnding;
    this.model.onDidChangeContent(() => {
      this.detect();
      changed();
    });
    this.model.onDidChangeLanguage(changed);
    if (this.auto && !detected) this.detect();
  }

  get language() { return this.model.getLanguageId(); }
  get large() { return this.info.FileSize > largeLimit || (this.model?.getValueLength() ?? 0) > largeLimit; }
  get dirty() {
    return this.model.getAlternativeVersionId() !== this.savedVersion ||
      this.info.EncodingName !== this.savedEncoding || this.info.LineEnding !== this.savedEnding;
  }

  detect() {
    clearTimeout(this.detection);
    if (!this.auto || this.large) return;
    const id = fromName(this.info.FileName);
    if (id) {
      if (this.language !== id) editor.setModelLanguage(this.model, id);
      return;
    }
    this.detection = window.setTimeout(async () => {
      const version = this.model.getVersionId();
      const end = this.model.getPositionAt(4096);
      const sample = this.model.getValueInRange(new Range(1, 1, end.lineNumber, end.column));
      const inferred = await invoke<string | null>("detect_language", { sample });
      if (!this.model.isDisposed() && this.auto && !fromName(this.info.FileName)
        && this.model.getVersionId() === version && (inferred ?? "plaintext") !== this.language) {
        editor.setModelLanguage(this.model, inferred ?? "plaintext");
      }
    }, 350);
  }

  setLanguage(id?: string) {
    clearTimeout(this.detection);
    this.auto = !id;
    if (id) editor.setModelLanguage(this.model, id);
    else this.detect();
  }

  snapshot(): TabState {
    return { ...this.info, ...this.position,
      IsModified: this.dirty, Language: this.language, AutoDetectLanguage: this.auto,
      FontSize: this.fontSize, Content: this.dirty || !this.info.FilePath ? this.model.getValue() : undefined,
    };
  }

  dispose() {
    clearTimeout(this.detection);
    this.model.dispose();
  }
}

export class Workspace {
  tabs: Tab[] = [];
  current!: Tab;
  onRender = () => {};
  onStatus = () => {};
  readonly editor = editor.create($("#editor"), {
    automaticLayout: true, model: null, ariaLabel: "Document",
    fontFamily: '"Cascadia Mono", "Cascadia Code", Consolas, monospace',
    fontLigatures: false, fontSize: 14, lineHeight: 1.55, padding: { top: 14, bottom: 18 },
    lineNumbersMinChars: 4, lineDecorationsWidth: 14,
    scrollBeyondLastLine: false, smoothScrolling: true,
    cursorSmoothCaretAnimation: "explicit", cursorBlinking: "smooth",
    renderLineHighlight: "all", renderLineHighlightOnlyWhenFocus: false,
    roundedSelection: true, bracketPairColorization: { enabled: true },
    links: false, colorDecorators: true, stickyScroll: { enabled: false },
    folding: true, foldingHighlight: true, showFoldingControls: "mouseover",
    renderControlCharacters: true, unicodeHighlight: { ambiguousCharacters: false },
    minimap: { enabled: false }, scrollbar: { verticalScrollbarSize: 11, horizontalScrollbarSize: 11 },
    // Keep fixed context menus in the document where Monaco installs its theme variables.
    fixedOverflowWidgets: true, useShadowDOM: false, tabSize: 4, insertSpaces: true,
    find: { addExtraSpaceOnTop: false, loop: true },
  });
  private marks = this.editor.createDecorationsCollection();
  private frame = 0;

  constructor(public settings: Session) {
    this.editor.onDidChangeCursorSelection(() => this.onStatus());
    this.editor.onDidScrollChange(() => this.showEndings());
    this.editor.onDidLayoutChange(() => this.showEndings());
    $("#editor").addEventListener("wheel", e => {
      if (e.ctrlKey) {
        e.preventDefault();
        e.stopPropagation();
        this.zoom(-Math.sign(e.deltaY));
      }
    }, { passive: false, capture: true });
    this.tabs = settings.Tabs.map(data => this.create(data));
    settings.Tabs = [];
    if (this.tabs.length) this.select(this.tabs[settings.ActiveTabIndex] ?? this.tabs[0]);
    else this.newTab();
  }

  create(data: Partial<TabState>) {
    const tab = new Tab(data, () => {
      if (this.current === tab) {
        this.onStatus();
        this.showEndings();
      }
    });
    return tab;
  }

  newTab(data: Partial<TabState> = {}) {
    if (!data.FileName) {
      let i = 1;
      while (this.tabs.some(t => t.info.FileName === "Untitled " + i)) i++;
      data.FileName = "Untitled " + i;
    }
    const tab = this.create(data);
    this.tabs.push(tab);
    this.select(tab);
  }

  remember() {
    const t = this.current;
    if (!t || t.model.isDisposed()) return;
    t.view = this.editor.saveViewState();
    const pos = this.editor.getPosition();
    if (pos) t.position.CaretOffset = t.model.getOffsetAt(pos);
    t.position.ScrollOffsetY = this.editor.getScrollTop();
    t.position.ScrollOffsetX = this.editor.getScrollLeft();
  }

  select(tab: Tab) {
    if (this.current !== tab) {
      this.remember();
      this.current = tab;
      this.editor.setModel(tab.model);
      this.configure();
      if (tab.view) this.editor.restoreViewState(tab.view);
      else {
        this.editor.setPosition(tab.model.getPositionAt(tab.position.CaretOffset));
        this.editor.setScrollPosition({ scrollTop: tab.position.ScrollOffsetY, scrollLeft: tab.position.ScrollOffsetX });
      }
    }
    this.onRender();
    this.editor.focus();
  }

  configure() {
    const s = this.settings;
    this.editor.updateOptions({
      fontSize: this.current.fontSize,
      wordWrap: s.WordWrap ? "on" : "off", lineNumbers: s.ShowLineNumbers ? "on" : "off",
      renderWhitespace: s.ShowWhiteSpace ? "all" : "none",
      guides: { indentation: s.ShowIndentGuide, highlightActiveIndentation: s.ShowIndentGuide },
      minimap: { enabled: s.ShowMinimap && !this.current.large, renderCharacters: false },
    });
    this.showEndings();
  }

  showEndings() {
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      if (!this.settings.ShowEndOfLine || !this.current) return this.marks.clear();
      const { model, info } = this.current;
      const decorations: editor.IModelDeltaDecoration[] = [];
      const content = { LF: "↓", CR: "←", CRLF: "↵" }[info.LineEnding];
      for (const visible of this.editor.getVisibleRanges()) {
        const end = Math.min(model.getLineCount() - 1, visible.endLineNumber);
        for (let i = visible.startLineNumber; i <= end; i++) {
          const col = model.getLineMaxColumn(i);
          decorations.push({ range: new Range(i, col, i, col),
            options: { after: { content, inlineClassName: "end-mark" }, showIfCollapsed: true } });
        }
      }
      this.marks.set(decorations);
    });
  }

  zoom(delta: number) {
    this.current.fontSize = delta ? Math.max(6, Math.min(72, this.current.fontSize + delta)) : 14;
    this.configure();
    this.onStatus();
  }

  cycle(step: number) {
    this.select(this.tabs[(this.tabs.indexOf(this.current) + step + this.tabs.length) % this.tabs.length]);
  }

  recent(path: string) {
    this.settings.Recent = [path, ...this.settings.Recent.filter(p => p.toLowerCase() !== path.toLowerCase())].slice(0, 15);
  }

  async open(paths?: string[]) {
    if (!paths) paths = await invoke<string[]>("pick_files");
    for (const path of paths) {
      try {
        const find = (name: string) => this.tabs.find(t => t.info.FilePath?.toLowerCase() === name.toLowerCase());
        let tab = find(path);
        if (!tab) {
          const data = await invoke<(DocumentInfo & { Content: string }) | { directory: string }>(
            "open_file", { path });
          if ("directory" in data) {
            await this.open(await invoke<string[]>("pick_files", { directory: data.directory }));
            continue;
          }
          tab = find(data.FilePath!);
          if (!tab) {
            tab = this.create(data);
            const first = this.tabs[0];
            if (this.tabs.length === 1 && !first.info.FilePath && !first.dirty && !first.model.getValueLength()) {
              this.tabs.pop()?.dispose();
            }
            this.tabs.push(tab);
          }
        }
        this.recent(tab.info.FilePath!);
        this.select(tab);
      } catch (err) { notify(err); }
    }
  }

  async save(tab = this.current, saveAs = false) {
    if (tab.saving) return false;
    tab.saving = true;
    try {
      const version = tab.model.getAlternativeVersionId();
      const document = { ...tab.info, Content: tab.model.getValue() };
      const otherPaths = this.tabs.flatMap(t => t !== tab && t.info.FilePath ? [t.info.FilePath] : []);
      const saved = await invoke<Pick<DocumentInfo, "FileName" | "FilePath" | "FileSize"> | null>(
        "save_file", { document, saveAs, otherPaths });
      if (!saved) return false;
      Object.assign(tab.info, saved);
      tab.savedVersion = version;
      tab.savedEncoding = document.EncodingName;
      tab.savedEnding = document.LineEnding;
      tab.detect();
      this.recent(saved.FilePath!);
      this.onRender();
      return !tab.dirty;
    } catch (err) {
      notify(err);
      return false;
    } finally { tab.saving = false; }
  }

  async close(targets: Tab[]) {
    for (const tab of targets) {
      const index = this.tabs.indexOf(tab);
      if (index < 0 || tab.saving) return;
      if (tab.dirty) {
        this.select(tab);
        const answer = await ask("Save changes?", tab.info.FileName + " has unsaved changes.",
          ["Cancel", "Discard", "Save"]);
        if (answer === "Save") {
          if (!await this.save(tab)) return;
        } else if (answer !== "Discard") return;
      }
      this.tabs.splice(index, 1);
      if (!this.tabs.length) this.newTab();
      else if (tab === this.current) this.select(this.tabs[Math.min(index, this.tabs.length - 1)]);
      else this.onRender();
      tab.dispose();
    }
  }

  snapshot() {
    this.remember();
    return { ...this.settings, ActiveTabIndex: this.tabs.indexOf(this.current),
      Tabs: this.tabs.map(t => t.snapshot()) };
  }
}
