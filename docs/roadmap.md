[← Talking](../README.md)

# Roadmap

The goal is a counterpart to Skydive for Windows. Talking does not build its own agent harness: DeepSeek Harness or a direct model connection handles the planning.

[Windows implementation plan](implementation-plan.ru.md) · [Direct MCP workspaces](mcp.md#direct-windows-workspaces) · [Freefall comparison in Russian](freefall.ru.md)

| Area | Available now | Next |
| --- | --- | --- |
| Speed | Direct streaming connection, Windows steps on the fly, waiting for screen changes | A model that accepts a video stream |
| Vision | UI Automation and continuous watching of a Windows window | Images of Chrome tabs, several windows at once |
| Working ahead | Recognition while you speak, a pause at the agent's name, opening programs mid-phrase, a request to the model at a short pause | Carrying out more kinds of steps mid-phrase |
| [Shared plans](guide.md#one-plan-across-apps) | Local resource suggestions, reviewed dependencies, concurrent execution, bounded step repair and saved plan replay | Measure success rates with live models |
| [Parallel window plans](mcp.md#parallel-plans) | [Parallel tasks](guide.md#parallel-window-tasks) in Windows apps, Chrome documents and local folders with individual cancellation | Measure contention with multiple live model requests |
| [Voice in calls](guide.md#voice-in-calls) | WebRTC microphone sessions and selectable virtual cable output | Validate routing with a real cable and call participants |
| [Computer audio](guide.md#computer-audio) | System or per-app captions with optional microphone context, voice Q&A, participation, meeting notes and translation | Compare live call latency and recognition across devices |
| Corrections on the go | Local Windows speech with barge-in in Conversation, voice and text corrections, interruption between Chrome steps, repeated action checks | Editing a single step of a series |
| Hints | Drawing tools and [Show only](guide.md#show-only) for one task in a Windows window or the active Chrome tab and [step-by-step guidance](guide.md#step-by-step) with parameters and conditional execution of [saved walkthroughs](guide.md#save-and-reuse-a-walkthrough) | Measure reuse across app versions and languages |
| Protection | Rules based on the action and the place, a separate check of unclear buttons, a pause before risky steps | A check of the whole plan of a task |
| Installation | Windows x64 installer, optional VB-CABLE, in-app audio check | Signed releases, extension in the Chrome Web Store |
