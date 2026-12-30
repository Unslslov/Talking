[← Talking](../README.md)

# Talking MCP

Start Talking and open Connections. In the Talking MCP section choose Windows, WSL or Codex and copy the configuration into your client, keeping the client's other entries. The server runs through `native\target\release\talking-bridge.exe --mcp`.

Call `status` and check `connected`. The tools work only while the main app is running.

| Tool | What it does |
| --- | --- |
| `status` | Shows the mode, settings, models, microphone state and whether Talking is busy |
| `update_settings` | Applies changes after you review them. Example: `{"changes":{"wake":"Комета"}}` |
| `set_cursor` | Changes the look of the virtual mouse. Set `source` to `system`, `talking`, `off`, a direct https link, or a full path. It may be a whole set (a .zip, .rar or .7z archive up to 30 MB, or a folder with .ani and .cur files) or one .cur, .ani, .png, .gif, .webp or .svg file. If the set has several variants, name one in `set`. `{"source":"file","set":"…"}` changes the variant of the set that is already installed |
| `show_cursor` | Shows the virtual mouse on a monitor for a few seconds. Example: `{"monitor":2}`. The numbers of monitors are in `status` |
| `list_themes` | Lists the looks of Talking and tells which one is on |
| `read_theme` | Returns the files of a theme by its `id` and the guide to making themes. An empty `id` returns only the guide |
| `wear_theme` | Puts on a theme by its `id`. `dark` is the standard look |
| `save_theme` | Creates a theme or changes yours and puts it on at once. Example: `{"name":"Night city","theme":{"colors":{"bg":"#0b1020","accent":"#ffb454"}}}`. `css`, `shader`, `pictures` and `id` are optional. `wrong` in the answer lists mistakes |
| `run_task` | Starts a task in the current environment and returns a `task_id`. Example: `{"text":"What is two plus two?"}` |
| `task_result` | Returns the state and result for a `task_id`. Completed jobs include `metrics` with elapsed milliseconds, captured frames, images sent, reported tokens (null if unavailable), number of requests with usage (`known`) and per-request timing (`calls`). Completed jobs also include `action_checks` and `needs_review`. The last 20 tasks are kept in memory |
| `cancel_task` | Stops the current task |
| `new_session` | Starts a new session when the app is idle |
| `list_sources` | Lists the Talking source files that can be edited |
| `search_sources` | Finds a text in all of them and returns the file, the line number and the line |
| `read_source` | Reads part of a file by `path`, `start` and `lines`. Line numbers start at one |
| `edit_source` | Proposes replacing one unique fragment, `old`, with `new` in the file at `path` |
| `restore_source` | Proposes restoring the previous version of the file at `path` |

## Direct Windows workspaces

Restart the desktop app and reconnect the MCP client after upgrading both executables. These calls use the local named pipe and Windows UI Automation. Direct operations stay local. Only `plan_window` requests window planning from the selected model. The separate `run_task` command still uses the selected environment and one task at a time.

| Tool | Arguments and result |
| --- | --- |
| `list_windows` | Returns visible windows with handle `h`, process `pid`, `name` and monitor. |
| `create_workspace` | Pass integer `h` and `pid` from the same row. Returns `workspace`. One window can be bound once. |
| `list_workspaces` | Lists this bridge connection's bindings, pointer IDs, numbers and positions. |
| `inspect_window` | Pass `workspace`. Returns a `revision`, title, window bounds, minimized state and up to 110 visible controls from a bounded scan. Each control has an `element` ID, role, name, supported actions, available state, runtime ID and bounds. Password fields are excluded. |
| `watch_window` | Pass `workspace`, `revision` and optional `timeout_ms` (0–10000, default 3000). Polls locally every 200 ms plus scan time. Returns the current observation with `changed` and `revision`. A timeout with no change keeps the revision. |
| `create_cursor` | Pass `workspace`, `x` and `y`. Returns `cursor` and its visible number. |
| `move_cursor` | Pass `workspace`, `cursor`, `x` and `y`. The pointer follows its window and hides behind other windows. Moving this visual marker sends no mouse input. |
| `destroy_cursor` | Pass `workspace` and `cursor`. |
| `window_action` | Pass `workspace`, `revision` and `action`. Use `click` or `fill` with `element` and optionally `cursor` to point at the target. Fill requires `text`. Use `minimize` or `restore` without an element. |
| `close_workspace` | Pass `workspace` to release the window and its pointers. |
| `list_tasks` | Returns recent Talking task IDs and states, newest first. Direct window operations return synchronously and do not create planner jobs. |

Window bounds use Windows desktop coordinates. Controls and virtual pointers use physical pixels relative to the window's top left. A pointer is a numbered overlay. Use a control ID for accessible controls or send a reviewed gesture at the current cursor position inside the client area. A workspace is a window binding, not an isolated virtual machine. Different MCP processes can monitor different windows concurrently. One bridge processes requests in order. A maximum of 16 workspaces and eight pointers per workspace is supported.

### Parallel plans

Call `plan_window` with `{"workspace":"…","text":"Open options"}`. Pass the returned object unchanged to `window_plan_status` on the same connection. It returns `state` (`running`, `done` or `error`), a verified step count in `steps`, and the final reply or error in `text`. Keep the connection open. Only the latest ticket for each workspace is valid.

Each plan requests consent before sending the task, visible control metadata and step history to the selected model. Keep secrets out of the task and window. Requests can cost money. A plan may read the window, click an identified control with an expected new label, or fill a field and verify its value. Every write needs separate approval. An uncertain write ends the plan. If the window changes while the model prepares its final answer, Talking can request a fresh answer once. Further writes are blocked during that refresh. There are at most 12 writes.

Start plans on different windows before polling them. Model requests can overlap. Approval prompts appear one at a time. While a plan owns a workspace, direct actions and additional plans there are blocked. Close the workspace to revoke it. Inspect again after planning to obtain a fresh revision.

### Cursor gestures

Pass workspace, revision, cursor and action to window_action. The cursor belongs to that window. Use point for a left click, double for a double click, right for a context click and hover for a mouse move. Scroll takes dy from −30 through −1 (up) or 1 through 30 (down). Drag takes x2 and y2 in the same window and leaves the cursor at the endpoint. To select text, position the cursor at the beginning of the text and drag across it. For example, preview a drag with the following arguments.

~~~json
{"workspace":"…","revision":"…","cursor":"…","action":"drag","x2":260,"y2":94,"dry_run":true}
~~~

Each entry in `task_result.action_checks` reports the mode, action, outcome and evidence category without the typed value or expected label. A `verified` result confirms only the stated criterion. For example, exit code zero confirms command completion but cannot prove delivery to another person. An `observed` change may be unrelated. An `unconfirmed` action lacks sufficient evidence. Entries can also report `error` or `skipped`. A finished task may have `needs_review` set when a write failed or its effect is uncertain. Inspect the target before repeating any uncertain action.

Talking checks the pointer, window geometry, receiving child window and accessibility snapshot again after approval. It sends background Windows messages. The application may ignore them or take focus. Custom drawings can change without an accessibility update. For a drag inside a standard Windows EDIT or WinForms TextBox with fewer than 65,535 UTF-16 code units, Talking maps both points to insertion positions and sets the selection once. It checks the resulting range without reading the selected text. A nonempty match yields `verified` unless an explicit `expect` takes precedence. For other controls, including RichEdit, the drag still uses mouse messages. When available, Talking compares the vertical scrollbar position before and after a wheel event and checks the direction. Custom controls may provide no observable selection or scroll position. The cursor positions are independent, while selection, focus and mouse capture are shared within the application.

### Example

After inspecting a window, substitute the returned workspace, revision and element. Preview the step first.

```json
{"workspace":"…","revision":"…","action":"click","element":1002,"dry_run":true,"expect":"Apply options"}
```

A preview checks the current target without consuming its revision. Remove `dry_run` to request approval. Every real action requires review in Talking, including when Auto is on. The control is checked again after approval. Reinspect after each attempted write, including a refusal. A stale revision cannot be replayed.

An optional `expect` names a control that should appear. Talking checks for it for up to 1.8 seconds plus scan time. The result `verified` confirms this observation, a checked text selection or the requested window state. `changed` means the UI changed without a specific postcondition. `unconfirmed` and `unavailable` require inspection before deciding what to do next. Never retry a submission solely because its outcome is uncertain.

The standard confirmation setting applies to window discovery and binding. A binding permits repeated reads of the window, including content changes in that window. Use **Disconnect MCP workspaces**, double Esc or Ctrl + Alt + F12 to revoke bindings. Idle bindings expire after 15 minutes. A clean bridge shutdown releases its own bindings. Show only and running planner tasks block direct inspection and actions. Applications without accessible controls may return an empty list.

## Controlling Talking itself by voice

In My Computer mode with automatic selection, say the wake word followed by "Show Talking settings", "Change the Talking wake word to Comet" or "In the Talking source code, change the label of the Run button to Start". These requests use the same handlers as MCP, with access to the settings, the status, the themes and the source files. They cannot start a nested task. Code fragments and settings the agent needs are sent to the selected model. This toolset is not used for ordinary tasks in Windows and Chrome.

Changes to settings and source files through MCP must be reviewed in the Talking window, even in No confirmations mode. A theme that you ask Talking itself for is put on right away, because it is easy to change back. An external client needs your approval for it, unless No confirmations is on. A proposal from an external client is cancelled after 90 seconds without an answer. Settings apply immediately. To apply changes to Rust and TypeScript, close the app, run `native\build.cmd` and start Talking again.

When `status.guide` is true, the next accepted task, including one submitted through `run_task`, is restricted to [Show only](guide.md#show-only). The user controls that switch in the main window. Check the current status before submitting a new task. With both guide and walk enabled, [Step by step](guide.md#step-by-step) waits for the user. When walk is true and guide is false, the user is running saved steps with per-click confirmation. Only the local Memory panel can start this mode. A positive `status.guideStep` is the current hint number while waiting. Use `cancel_task` to end the walkthrough. Guidance requests have `purpose: "guide"` in the task metrics.
