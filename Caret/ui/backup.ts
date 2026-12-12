import { invoke } from "@tauri-apps/api/core";
import { Database, LockKeyhole, RefreshCw, RotateCcw, Trash2, X } from "lucide";
import { $, ask, button, el, icon } from "./controls";
import type { Workspace } from "./editor";
import { encodings, fileSize, type Encoding } from "./types";

interface Entry {
  id: string;
  name: string;
  language: string;
  encoding: string;
  date: number;
  size: number;
}

function encoding(name: string): Encoding {
  const legacy: Record<string, Encoding> = {
    "UCS-2 BE BOM": "UTF-16 BE", "UCS-2 LE BOM": "UTF-16 LE", "UTF-8-BOM": "UTF-8 BOM",
  };
  return encodings.find(e => e === name) ?? legacy[name] ?? "UTF-8";
}

export function backups(work: Workspace) {
  const dialog = $<HTMLDialogElement>("#backups");
  const tab = work.current;
  const heading = el("h2");
  heading.append(icon(Database, 20), "Encrypted backups", el("span", "spacer"),
    button("Close", () => dialog.close(), X));
  const uri = el("input");
  uri.value = "mongodb://localhost:27017";
  uri.spellcheck = false;
  uri.type = "text";
  uri.autocomplete = "off";
  const server = el("label", "", "MongoDB connection");
  server.append(uri);
  const password = el("input");
  password.type = "password";
  password.autocomplete = "new-password";
  password.placeholder = "At least 8 characters";
  const secret = el("label", "", "Encryption password");
  secret.append(password);

  const status = el("p", "muted", "Connect to list saved documents.");
  status.setAttribute("role", "status");
  const list = el("div", "entries");
  const actions = el("div", "actions");

  function send<T>(action: string, args = {}) {
    return invoke<T>("backup", { uri: uri.value.trim(), request: { action, ...args } });
  }

  async function run(task: () => Promise<void>) {
    for (const control of dialog.querySelectorAll("button, input")) control.setAttribute("disabled", "");
    status.textContent = "Working…";
    try {
      await task();
    } catch (err) {
      status.textContent = String(err);
    } finally {
      for (const control of dialog.querySelectorAll("button, input")) control.removeAttribute("disabled");
    }
  }

  async function refresh() {
    list.replaceChildren();
    const entries = await send<Entry[]>("list");
    status.textContent = entries.length ? entries.length + " saved" : "Connected. No backups yet.";
    for (const entry of entries) {
      const row = el("div", "entry");
      const info = el("div");
      info.append(el("strong", "", entry.name), el("p", "muted",
        new Date(entry.date).toLocaleString() + " · " + fileSize(entry.size)));
      row.append(info, button("Restore in new tab", () => run(async () => {
        const text = await send<string>("restore", { id: entry.id, password: password.value });
        work.newTab({
          Content: text, FileName: entry.name, IsModified: true,
          AutoDetectLanguage: false, Language: entry.language, EncodingName: encoding(entry.encoding),
          LineEnding: text.includes("\r\n") ? "CRLF" : text.includes("\r") ? "CR" : "LF",
        });
        dialog.close();
      }), RotateCcw), button("Delete backup", async () => {
        const choice = await ask("Delete backup?", entry.name + " · " + new Date(entry.date).toLocaleString(),
          ["Delete", "Cancel"]);
        if (choice === "Delete") await run(async () => {
          await send("delete", { id: entry.id });
          await refresh();
        });
      }, Trash2));
      list.append(row);
    }
  }

  const save = button("Back up current file", () => run(async () => {
    const text = tab.model.getValue().replace(/\r\n?|\n/g, { CRLF: "\r\n", CR: "\r", LF: "\n" }[tab.info.LineEnding]);
    await send("create", { name: tab.info.FileName, path: tab.info.FilePath,
      language: tab.language, encoding: tab.info.EncodingName, text, password: password.value });
    await refresh();
  }), undefined, "primary");
  save.prepend(icon(LockKeyhole));
  const connect = button("Connect and refresh", () => run(refresh));
  connect.prepend(icon(RefreshCw));
  actions.append(connect, save);
  dialog.replaceChildren(heading, el("p", "muted", tab.info.FileName), server, secret, actions, status, list);
  dialog.onclose = () => {
    password.value = "";
    uri.value = "";
    dialog.replaceChildren();
    work.editor.focus();
  };
  dialog.oncancel = e => { if (save.disabled) e.preventDefault(); };
  dialog.showModal();
  password.focus();
}
