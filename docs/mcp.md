[← Talking](../README.md)

# Talking MCP

Start Talking and open Connections. In the Talking MCP section choose Windows, WSL or Codex and copy the configuration into your client, keeping the client's other entries. The server runs through `native\target\release\talking-bridge.exe --mcp`.

Call `status` and check `connected`. The tools work only while the main app is running.

| Tool | What it does |
| --- | --- |
| `status` | Shows the mode, settings, models, microphone state and whether Talking is busy |
| `update_settings` | Applies changes after you review them. Example: `{"changes":{"wake":"Комета"}}` |
| `set_cursor` | Changes the look of the virtual mouse. Set `source` to `system`, `talking`, `off`, a direct https link, or the full path to a .cur, .ani, .png, .gif, .webp or .svg file up to 2 MB |
| `show_cursor` | Shows the virtual mouse on a monitor for a few seconds. Example: `{"monitor":2}`. The numbers of monitors are in `status` |
| `run_task` | Starts a task in the current environment and returns a `task_id`. Example: `{"text":"What is two plus two?"}` |
| `task_result` | Returns the state and result for a `task_id`. The last 20 tasks are kept in memory |
| `cancel_task` | Stops the current task |
| `new_session` | Starts a new session when the app is idle |
| `list_sources` | Lists the Talking source files that can be edited |
| `read_source` | Reads part of a file by `path`, `start` and `lines`. Line numbers start at one |
| `edit_source` | Proposes replacing one unique fragment, `old`, with `new` in the file at `path` |
| `restore_source` | Proposes restoring the previous version of the file at `path` |

## Controlling Talking itself by voice

In My Computer mode with automatic selection, say the wake word followed by "Show Talking settings", "Change the Talking wake word to Comet" or "In the Talking source code, change the label of the Run button to Start". These requests use the same handlers as MCP, with access to the settings, the status and the source files. They cannot start a nested task. Code fragments and settings the agent needs are sent to the selected model. This toolset is not used for ordinary tasks in Windows and Chrome.

Changes to settings and source files through MCP must be reviewed in the Talking window, even in No confirmations mode. A proposal from an external client is cancelled after 90 seconds without an answer. Settings apply immediately. To apply changes to Rust and TypeScript, close the app, run `native\build.cmd` and start Talking again.
