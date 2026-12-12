import { languages, typescript } from "monaco-editor";
import { language as rust } from "monaco-editor/languages/definitions/rust/rust";
import { language as js, conf as jsConfig } from "monaco-editor/languages/definitions/javascript/javascript";
import { language as ts, conf as tsConfig } from "monaco-editor/languages/definitions/typescript/typescript";

self.MonacoEnvironment = {
  getWorker(_, label) {
    const workers: Record<string, string> = {
      javascript: "ts", typescript: "ts", json: "json", css: "css",
      less: "css", scss: "css", html: "html", handlebars: "html", razor: "html",
    };
    const kind = workers[label] ?? "editor";
    return new Worker("./" + kind + ".js", { type: "module", name: label });
  },
};

for (const defaults of [typescript.typescriptDefaults, typescript.javascriptDefaults]) {
  defaults.setCompilerOptions({
    ...defaults.getCompilerOptions(),
    target: typescript.ScriptTarget.ESNext,
    module: typescript.ModuleKind.ESNext,
    jsx: typescript.JsxEmit.Preserve,
    allowNonTsExtensions: true,
  });
  // A standalone file has no project dependencies or tsconfig.
  defaults.setDiagnosticsOptions({ noSemanticValidation: true });
}

// Extend the normal code states only. The original string, raw string,
// template expression, regex and nested comment states remain intact.
const callable: languages.IMonarchLanguageRule = [
  /[a-z_$][\w$]*(?=\s*(?:<[^<>\n]+>)?\s*\()/,
  { cases: { "@keywords": "keyword", "@default": "function" } },
];
languages.setMonarchTokensProvider("rust", {
  ...rust,
  tokenizer: {
    ...rust.tokenizer,
    root: [
      [/(?:br|cr)(#*)"/, { token: "string.quote", next: "@stringraw.$1" }],
      [/(?:b|c)"/, "string.quote", "@string"],
      [/'[a-zA-Z_]\w*(?![\w'])/, "annotation"],
      [/[a-zA-Z_]\w*!(?!=)/, "predefined"],
      [/\b(?:match|if|else|loop|for|in|while|return|break|continue|await|yield)\b/, "keyword.control"],
      [/\b(?:i128|u128|usize|isize|bool|char|str|f32|f64)\b/, "keyword.type"],
      [/[A-Z][a-zA-Z0-9_]*/, "type.identifier"],
      callable,
      ...rust.tokenizer.root,
    ],
  },
});
for (const [id, base, react, config] of [
  ["typescript", ts, "tsx", tsConfig], ["javascript", js, "jsx", jsConfig],
] as const) {
  const grammar: languages.IMonarchLanguage = {
    ...base,
    tokenizer: {
      ...base.tokenizer,
      common: [
        [/\b(?:if|else|while|for|of|return|break|continue|switch|case|catch|throw|await|yield)\b/, "keyword.control"],
        [/\b(?:using|accessor)\b/, "keyword"],
        [/@[a-zA-Z_$][\w$]*/, "annotation"],
        callable,
        ...base.tokenizer.common,
      ],
    },
  };
  languages.setMonarchTokensProvider(id, grammar);

  // Keep JSX out of ordinary .ts files, where <T> is a type parameter.
  languages.register({ id: react, aliases: [react.toUpperCase()], extensions: ["." + react] });
  languages.setLanguageConfiguration(react, config);
  const tag: languages.IMonarchLanguageRule = [
    /<(?:[A-Za-z_$][\w$.:-]*)?(?=\s*\/?>|\s+[A-Za-z_{])(?!>\s*\()/, "tag", "@jsxTag",
  ];
  languages.setMonarchTokensProvider(react, {
    ...grammar,
    tokenizer: {
      ...grammar.tokenizer,
      common: [tag, ...grammar.tokenizer.common],
      jsxTag: [
        [/\/>/, "tag", "@pop"],
        [/>/, { token: "tag", switchTo: "@jsxText" }],
        [/\{/, "delimiter.bracket", "@bracketCounting"],
        [/"[^"]*"|'[^']*'/, "attribute.value"],
        [/[\w$:-]+/, "attribute.name"], [/=/, "delimiter"], [/\s+/, ""],
      ],
      jsxText: [
        [/<\/[\w$.:-]*\s*>/, "tag", "@pop"], tag,
        [/\{/, "delimiter.bracket", "@bracketCounting"],
        [/[^<{]+/, ""],
      ],
    },
  });
}

// Three formats supported by Caret that aren't included in Monaco's registry.
languages.register({ id: "toml", aliases: ["TOML"], extensions: [".toml"], filenames: ["Cargo.lock"] });
languages.setLanguageConfiguration("toml", { comments: { lineComment: "#" } });
languages.setMonarchTokensProvider("toml", {
  tokenizer: {
    root: [
      [/#.*$/, "comment"],
      [/^\s*\[\[?[^#\]]+\]\]?/, "type.identifier"],
      [/(?:[\w.-]+|"[^"]*"|'[^']*')(?=\s*=)/, "key"],
      [/"""/, "string", "@multi"],
      [/'''/, "string", "@literal"],
      [/"(?:[^"\\]|\\.)*"|'[^']*'/, "string"],
      [/\b(true|false|nan|inf)\b/, "keyword"],
      [/[+-]?\d[\w.:+-]*/, "number"],
      [/[=,.]/, "delimiter"],
    ],
    multi: [[/"""/, "string", "@pop"], [/\\./, "string.escape"], [/./, "string"]],
    literal: [[/'''/, "string", "@pop"], [/./, "string"]],
  },
});

languages.register({ id: "diff", aliases: ["Diff"], extensions: [".patch", ".diff"] });
languages.setMonarchTokensProvider("diff", {
  tokenizer: { root: [
    [/^(diff |index |@@|--- |\+\+\+ ).*/, "keyword"],
    [/^\+.*/, "inserted"], [/^-.*/, "deleted"], [/.+/, ""],
  ] },
});
languages.register({ id: "latex", aliases: ["LaTeX"], extensions: [".tex", ".latex", ".sty", ".cls"] });
languages.setLanguageConfiguration("latex", { comments: { lineComment: "%" } });
languages.setMonarchTokensProvider("latex", {
  tokenizer: { root: [
    [/%.*/, "comment"], [/\\[a-zA-Z@]+\*?|\\./, "keyword"],
    [/\$[^$]*\$/, "string"], [/[{}\[\]]/, "delimiter"],
  ] },
});

const aliases = new Map<string, string>();
const suffixes = new Map<string, string>();
const titles = new Map<string, string>();
for (const lang of languages.getLanguages()) {
  titles.set(lang.id, lang.aliases?.[0] ?? lang.id);
  for (const name of [lang.id, ...lang.aliases ?? []]) aliases.set(name.toLowerCase(), lang.id);
  for (const suffix of [...lang.extensions ?? [], ...lang.filenames ?? []]) {
    suffixes.set(suffix.toLowerCase(), lang.id);
  }
}
titles.set("plaintext", "Plain Text");
titles.set("shell", "Shell");
for (const [id, exts] of Object.entries({
  plaintext: "txt log text",
  typescript: "ts mts cts", javascript: "js mjs cjs", tsx: "tsx", jsx: "jsx",
  xml: "resx nuspec fsproj vbproj xaml svg", html: "vue svelte shtml",
  php: "phtml php3 php4 php5", json: "json jsonc webmanifest",
  python: "py pyw pyx pyi", yaml: "yml yaml", ini: "cfg conf env",
  shell: "sh bash zsh ksh fish bashrc zshrc", powershell: "ps1 psm1 psd1",
  sql: "sql", scss: "scss sass", fsharp: "fs fsi fsx", rust: "rs",
})) {
  for (const ext of exts.split(" ")) suffixes.set("." + ext, id);
}

// Labels stored in older sessions and MongoDB backups.
for (const [label, id] of Object.entries({
  "Normal Text": "plaintext", "C / C++": "cpp", "VB.NET": "vb", "Batch": "bat",
  "JavaScript / TypeScript": "javascript", "XML / XAML": "xml", "CSS / SCSS": "css",
  "Shell / Bash": "shell", "ShellScript": "shell", "TSQL": "sql",
  "Diff / Patch": "diff", "TeX / LaTeX": "latex",
})) aliases.set(label.toLowerCase(), id);

export const languageList = [...titles].sort((a,b) => a[1].localeCompare(b[1]));
export const languageName = (id: string) => titles.get(id) ?? "Plain Text";
export const languageId = (label: string) => aliases.get(label.toLowerCase());

export function fromName(name: string): string | undefined {
  name = name.toLowerCase();
  if (/^(dockerfile|containerfile)(\.|$)/.test(name)) return "dockerfile";
  return suffixes.get(name) ?? suffixes.get(name.slice(name.lastIndexOf(".")));
}
