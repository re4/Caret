import { build } from "esbuild";
import { copyFile, mkdir, readFile, writeFile } from "node:fs/promises";

await mkdir("dist", { recursive: true });
const vs = "node_modules/monaco-editor/esm/vs";
await build({
  entryPoints: {
    app: "ui/app.ts",
    editor: vs + "/editor/editor.worker.js",
    ts: vs + "/languages/features/typescript/ts.worker.js",
    html: vs + "/languages/features/html/html.worker.js",
    css: vs + "/languages/features/css/css.worker.js",
    json: vs + "/languages/features/json/json.worker.js",
  },
  outdir: "dist",
  bundle: true,
  minify: true,
  legalComments: "eof",
  format: "esm",
  target: "es2022",
  loader: { ".ttf": "dataurl" },
  logLevel: "info",
});
await copyFile("ui/index.html", "dist/index.html");
await copyFile("App.ico", "dist/App.ico");
const licenses = [
  "monaco-editor/LICENSE", "monaco-editor/ThirdPartyNotices.txt",
  "lucide/LICENSE", "@tauri-apps/api/LICENSE-MIT",
  "dompurify/LICENSE", "marked/LICENSE.md", "@vscode/diff/LICENSE",
];
const notices = await Promise.all(licenses.map(async name =>
  name + "\n\n" + await readFile("node_modules/" + name, "utf8")
));
await writeFile("dist/notices.txt", notices.join("\n\n"));
