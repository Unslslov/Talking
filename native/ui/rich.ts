import { invoke } from "@tauri-apps/api/core";
/** A link opens in the browser, never inside Talking. */
function link(url: string, name: string) {
  const a = document.createElement("a");
  // A name that looks like an address must not hide a different one.
  a.textContent = /^\S+\.\S+$/.test(name) ? url : name;
  a.title = url;
  a.tabIndex = 0;
  a.setAttribute("role", "link");
  const open = () => void invoke("command", { op: "link", args: { url } });
  a.onclick = open;
  a.onkeydown = (e) => {
    if (e.key === "Enter") open();
  };
  return a;
}
const MARK =
  /\*\*(\S(?:.*?\S)?)\*\*|\[([^\]\n]+)\]\((https:\/\/[^\s()<>"]+(?:\([^\s()<>"]*\)[^\s()<>"]*)*)\)|(https:\/\/[^\s<>"]+)/g;
function line(text: string): Node[] {
  const out: Node[] = [];
  let from = 0;
  for (const m of text.matchAll(MARK)) {
    let end = m.index + m[0].length;
    let node: Node;
    if (m[1]) {
      node = document.createElement("b");
      (node as HTMLElement).append(...line(m[1]));
    } else if (m[3]) node = link(m[3], m[2]);
    else {
      // The point at the end belongs to the sentence.
      let url = m[4].replace(/[.,;:!?'»”*]+$/, "");
      if (url.endsWith(")") && !url.includes("(")) url = url.slice(0, -1);
      end = m.index + url.length;
      node = link(url, url);
    }
    out.push(document.createTextNode(text.slice(from, m.index)), node);
    from = end;
  }
  out.push(document.createTextNode(text.slice(from)));
  return out;
}
/**
 * Bold text, lists and https links as DOM nodes. The answer may repeat text of
 * a web page, so nothing of it is ever read as HTML.
 */
export function rich(text: string) {
  const out = document.createDocumentFragment();
  let list: HTMLElement | null = null;
  let plain: string[] = [];
  const flush = () => {
    const value = plain.join("\n").replace(/^\n+|\n+$/g, "");
    if (value) {
      const p = document.createElement("p");
      p.append(...line(value));
      out.append(p);
    }
    plain = [];
  };
  for (const row of text.replace(/\r/g, "").split("\n")) {
    const item = /^\s*(?:([-*•])|(\d{1,3})[.)])\s+(.+)$/.exec(row);
    if (!item) {
      // An empty line between items does not end the list.
      if (list && !row.trim()) continue;
      list = null;
      plain.push(row);
      continue;
    }
    flush();
    const tag = item[1] ? "UL" : "OL";
    if ((list as HTMLElement | null)?.tagName !== tag) {
      list = document.createElement(tag);
      if (item[2]) (list as HTMLOListElement).start = Number(item[2]);
      out.append(list);
    }
    const li = document.createElement("li");
    li.append(...line(item[3]));
    list!.append(li);
  }
  flush();
  return out;
}
/** The same answer in one plain line. */
export const flat = (text: string) => {
  const box = document.createElement("div");
  box.append(rich(text));
  return [...box.querySelectorAll("p, li")]
    .map((n) => n.textContent)
    .join(" · ");
};
