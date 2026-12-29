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
| `task_result` | Returns the state and result for a `task_id`. Completed jobs include `metrics` with elapsed milliseconds, captured frames, images sent, reported tokens (null if unavailable), number of requests with usage (`known`) and per-request timing (`calls`). The last 20 tasks are kept in memory |
| `cancel_task` | Stops the current task |
| `new_session` | Starts a new session when the app is idle |
| `list_sources` | Lists the Talking source files that can be edited |
| `search_sources` | Finds a text in all of them and returns the file, the line number and the line |
| `read_source` | Reads part of a file by `path`, `start` and `lines`. Line numbers start at one |
| `edit_source` | Proposes replacing one unique fragment, `old`, with `new` in the file at `path` |
| `restore_source` | Proposes restoring the previous version of the file at `path` |

## Controlling Talking itself by voice

In My Computer mode with automatic selection, say the wake word followed by "Show Talking settings", "Change the Talking wake word to Comet" or "In the Talking source code, change the label of the Run button to Start". These requests use the same handlers as MCP, with access to the settings, the status, the themes and the source files. They cannot start a nested task. Code fragments and settings the agent needs are sent to the selected model. This toolset is not used for ordinary tasks in Windows and Chrome.

Changes to settings and source files through MCP must be reviewed in the Talking window, even in No confirmations mode. A theme that you ask Talking itself for is put on right away, because it is easy to change back. An external client needs your approval for it, unless No confirmations is on. A proposal from an external client is cancelled after 90 seconds without an answer. Settings apply immediately. To apply changes to Rust and TypeScript, close the app, run `native\build.cmd` and start Talking again.

When `status.guide` is true, the next accepted task, including one submitted through `run_task`, is restricted to [Show only](guide.md#show-only). The user controls that switch in the main window. Check the current status before submitting a new task. With `status.walk` enabled, [Step by step](guide.md#step-by-step) waits for the user. A positive `status.guideStep` is the current hint number while waiting. Use `cancel_task` to end the walkthrough. Guidance requests have `purpose: "guide"` in the task metrics.
