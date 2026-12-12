import { Check, Search, X, createElement, type IconNode } from "lucide";

export const $ = <T extends HTMLElement = HTMLElement>(selector: string) =>
  document.querySelector<T>(selector)!;

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = "") {
  const element = document.createElement(tag);
  element.className = cls;
  element.textContent = text;
  return element;
}

export const icon = (shape: IconNode, size = 16) => createElement(shape, {
  width: size, height: size, "stroke-width": 1.8, "aria-hidden": "true",
});

type Action = () => unknown;
export function button(label: string, action: Action, shape?: IconNode, cls = "") {
  const b = el("button", cls, shape ? "" : label);
  b.type = "button";
  if (shape) {
    b.title = label;
    b.setAttribute("aria-label", label);
    b.append(icon(shape));
  }
  b.onclick = () => { void Promise.resolve(action()).catch(notify); };
  return b;
}

let timer: number;
export function notify(message: unknown) {
  const toast = $("#toast");
  toast.textContent = String(message);
  toast.hidden = false;
  toast.onclick = () => { toast.hidden = true; };
  clearTimeout(timer);
  timer = window.setTimeout(() => { toast.hidden = true; }, 6000);
}

export function ask(title: string, text: string, options = ["OK"]) {
  const dialog = $<HTMLDialogElement>("#prompt");
  const actions = el("div", "actions");
  const close = (choice: string) => () => dialog.close(choice);
  options.forEach((label, index) => {
    actions.append(button(label, close(label), undefined, index === options.length - 1 ? "primary" : ""));
  });
  dialog.replaceChildren(el("h2", "", title), el("p", "", text), actions);
  dialog.returnValue = "";
  dialog.showModal();
  actions.querySelector<HTMLButtonElement>("button:last-child")?.focus();
  return new Promise<string>(resolve => {
    dialog.onclose = () => resolve(dialog.returnValue);
  });
}

export type Item = {
  label: string;
  run: Action;
  keys?: string;
  checked?: boolean;
  glyph?: IconNode;
  disabled?: boolean;
  detail?: string;
};
export type Menu = (Item | null)[];

const popup = $("#popup");
let owner: HTMLElement | undefined;
let restore: (() => void) | undefined;
export function dismiss() {
  popup.hidden = true;
  popup.replaceChildren();
  owner?.removeAttribute("aria-expanded");
  owner = undefined;
  restore?.();
  restore = undefined;
}

export function menu(anchor: HTMLElement | MouseEvent, items: Menu, returnFocus: () => void,
                     filter?: string) {
  const toggle = anchor === owner;
  dismiss();
  if (toggle) return;
  restore = returnFocus;
  const rect = anchor instanceof MouseEvent ? {
    left: anchor.clientX, top: anchor.clientY, bottom: anchor.clientY,
  } : anchor.getBoundingClientRect();
  if (anchor instanceof HTMLElement) {
    owner = anchor;
    owner.setAttribute("aria-expanded", "true");
  }
  const list = el("div", "menu-list");
  const search = el("input");
  function draw() {
    const query = search.value.trim().toLowerCase();
    list.replaceChildren();
    for (const item of items) {
      if (!item) {
        if (!query) list.append(el("hr"));
        continue;
      }
      if (!item.label.toLowerCase().includes(query)) continue;
      const b = button(item.label, () => {
        dismiss();
        return item.run();
      });
      b.setAttribute("role", item.checked == null ? "menuitem" : "menuitemradio");
      b.disabled = !!item.disabled;
      if (item.checked != null) b.setAttribute("aria-checked", String(item.checked));
      const mark = el("span", "mark");
      if (item.checked) mark.append(icon(Check, 15));
      else if (item.glyph) mark.append(icon(item.glyph, 15));
      b.replaceChildren(mark, el("span", "truncate", item.label));
      if (item.keys) b.append(el("kbd", "", item.keys));
      if (item.detail) b.title = item.detail;
      list.append(b);
    }
    if (!list.childElementCount) list.append(el("p", "muted", "No matches"));
    list.scrollTop = 0;
  }
  if (filter) {
    search.placeholder = filter;
    search.setAttribute("aria-label", filter);
    search.oninput = draw;
    const field = el("label", "filter");
    field.append(icon(Search), search, button("Close", dismiss, X));
    popup.append(field);
  }
  popup.append(list);
  draw();
  popup.hidden = false;
  popup.style.left = Math.max(5, Math.min(rect.left, innerWidth - popup.offsetWidth - 6)) + "px";
  const above = rect.top > innerHeight / 2 && rect.bottom + popup.offsetHeight > innerHeight;
  popup.style.top = above ? "auto" : Math.min(rect.bottom + 4, innerHeight - popup.offsetHeight - 5) + "px";
  popup.style.bottom = above ? innerHeight - rect.top + 4 + "px" : "auto";
  if (filter) search.focus();
  else list.querySelector<HTMLButtonElement>("button:enabled")?.focus({ preventScroll: true });
  popup.onkeydown = e => {
    const choices = [...list.querySelectorAll<HTMLButtonElement>("button:enabled")];
    const i = choices.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape" || e.key === "Tab") dismiss();
    else if (e.key === "ArrowDown") choices[(i + 1) % choices.length]?.focus();
    else if (e.key === "ArrowUp") choices[i > 0 ? i - 1 : choices.length - 1]?.focus();
    else if (e.key === "Enter" && document.activeElement === search) choices[0]?.click();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
}

document.addEventListener("pointerdown", e => {
  const target = e.target as Node;
  if (!popup.hidden && !popup.contains(target) && !owner?.contains(target)) dismiss();
}, true);
window.addEventListener("blur", dismiss);
window.addEventListener("resize", dismiss);
