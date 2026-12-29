import { listen } from "@tauri-apps/api/event";
type Pointer = { x: number; y: number; n: number };
const colors = ["#6240cc", "#00746a", "#b44321", "#195bac", "#a72e78"];
void listen<Pointer[]>("agents", ({ payload }) => {
  document.body.replaceChildren(
    ...payload.map(({ x, y, n }) => {
      const node = document.createElement("div");
      node.style.left = String(x * 100) + "%";
      node.style.top = String(y * 100) + "%";
      node.style.setProperty("--ink", colors[n % colors.length]);
      node.innerHTML =
        '<svg width="24" height="28" viewBox="0 0 24 28"><path d="M1 1v21l6-5 4 9 4-2-4-9h9z" fill="var(--ink)" stroke="white" stroke-width="2"/></svg>';
      const label = document.createElement("b");
      label.textContent = "MCP " + n;
      node.append(label);
      return node;
    }),
  );
});
