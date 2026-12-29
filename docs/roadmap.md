[← Talking](../README.md)

# Roadmap

The goal is a counterpart to Skydive for Windows. Talking does not build its own agent harness: DeepSeek Harness or a direct model connection handles the planning.

[Proposed Windows implementation plan and acceptance tests (in Russian)](implementation-plan.ru.md)

| Area | Available now | Next |
| --- | --- | --- |
| Speed | Direct streaming connection, Windows steps on the fly, waiting for screen changes | A model that accepts a video stream |
| Vision | UI Automation and continuous watching of a Windows window | Images of Chrome tabs, several windows at once |
| Working ahead | Recognition while you speak, a pause at the agent's name, opening programs mid-phrase, a request to the model at a short pause | Carrying out more kinds of steps mid-phrase |
| Corrections on the go | Voice and text corrections, interruption between Chrome steps, repeated action checks | Editing a single step of a series |
| Hints | Drawing tools and [Show only](guide.md#show-only) for one task in a Windows window or the active Chrome tab and [step-by-step guidance](guide.md#step-by-step) with [saved walkthroughs](guide.md#save-and-reuse-a-walkthrough) | Measure reuse across app versions and languages |
| Protection | Rules based on the action and the place, a separate check of unclear buttons, a pause before risky steps | A check of the whole plan of a task |
| Installation | Optional components, an in-app check | A ready-made installer, the extension in the Chrome Web Store |
