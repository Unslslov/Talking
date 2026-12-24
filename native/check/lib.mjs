// Shared by the checks: a private Chromium, a small site and the built interface.
import { chromium } from "playwright-core";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { readFileSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
export { chromium };
export const native = fileURLToPath(new URL("..", import.meta.url));
const KINDS = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".ogg": "audio/ogg",
  ".woff2": "font/woff2",
};
/** Serves pages from an object, or files of a folder. */
export async function site(pages) {
  const server = createServer(async (request, reply) => {
    const path = new URL(request.url, "http://x").pathname;
    try {
      const inside = normalize(path === "/" ? "/index.html" : path);
      const body =
        typeof pages === "string"
          ? await readFile(join(pages, inside))
          : pages[path];
      if (body === undefined) throw Error("no page");
      reply.setHeader("content-type", KINDS[extname(path)] ?? KINDS[".html"]);
      reply.end(body);
    } catch {
      reply.statusCode = 404;
      reply.end();
    }
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return {
    url: `http://127.0.0.1:${server.address().port}`,
    close: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}
/** The settings of a new installation, as the Rust part has them. A setting that
    was added there and forgotten in the window is noticed at once. */
export function defaults() {
  const source = readFileSync(join(native, "src/main.rs"), "utf8");
  const model = /const MODELS[^=]*= \[\s*"([^"]+)"/.exec(source)[1];
  const text = /fn defaults\(\) -> V \{\s*json!\((\{[^}]*\})\)/.exec(source)[1];
  return JSON.parse(text.replace("MODELS[0]", JSON.stringify(model)));
}
