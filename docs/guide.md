[← Talking](../README.md)

# User guide

## Interface language

Talking starts in English. To switch, open Settings, choose English or Русский under **Language · Язык** and press Save. The interface, messages and the model's answers change at once, and Talking remembers the choice. Text the agent types into programs and websites is not translated.

Entries already in the journal keep their language. The Chrome extension follows the language of Chrome, and the Talking Mic app for Android is in Russian.

## Voice phrases

Voice recognition is set up for Russian speech, whatever the interface language. Say these phrases in Russian:

| Phrase | Say |
| --- | --- |
| Wake word, "DeepSeek" by default | «Дипсик» |
| Stop phrase, "Stop, DeepSeek" by default | «Стоп, Дипсик» |
| "Continue" while the agent is paused | «Продолжай» |
| "Stop" while the agent is paused or asks you to choose an option | «Стоп» |
| "First" / "second" when choosing an option | «Первый» / «второй» |

You can change the wake word and the stop phrase. Both "DeepSeek" and «Дипсик» work in these fields. The other voice commands quoted below are translations, so say them in Russian.

## Basics

Choose an environment in the top bar. In **My Computer** mode Talking picks between Windows and your own Chrome. In **Window** mode you select one window from a list. **Ubuntu** starts a separate virtual machine.

Type a command and press **Ctrl + Enter** or Run. To dictate, press **F8** or the microphone button next to Run, and press it again to finish. Check the text before sending it.

The orb above the input field shows the assistant's state, with the current status below it. If animation effects are turned off in Windows, the status changes instantly. Drag the window by any free spot in the top bar.

## How Talking carries out commands


- **Simple commands without the model.** "Open Calculator" runs right away if the name exactly matches a program in the Start menu and its window is not open yet. Other commands go through the model.
- **Action series.** One model reply can contain up to 8 steps, for example filling in fields and pressing a button. If an element changes, the series stops and the model receives the new state. With a direct connection, a series in Windows runs on the fly: each step starts as soon as the model has written it, while the rest is still arriving. Every step goes through the same checks and confirmations. If a step fails or you step in, the rest of the reply is dropped. The window is examined once, after the last step. Chrome and Harness receive the whole series at once.
- **Persistent connection.** Harness starts once and serves every request in the session. It starts ahead of time when you turn the microphone on, and closes after 10 idle minutes with the microphone off.
- **Recognition during pauses.** Speech is recognized after just 0.3 seconds of silence. The stop phrase and commands that open a known program run as soon as the text is ready. Other commands wait for the pause to end.
- **Live vision.** A separate process keeps watching the selected window at about five frames per second, even while Talking is acting or waiting for the model. When the screen changes, a fresh image goes to the model together with the elements. If the click target changes or a new window appears, the step is cancelled and the model looks again. You can turn this on or off in Settings. It covers only the selected Windows window, not Chrome tabs.
- **Own mouse.** In background mode Talking has a separate virtual mouse for clicking, double-clicking, right-clicking, hovering, scrolling, dragging and typing. It does not touch your pointer or focus, and a Talking label next to it keeps the two apart. Choose its look in Settings: the Windows pointer, the Talking cursor, or your own .cur, .ani, .png, .gif, .webp or .svg file. You can also ask: "Find a cursor with Mita online and use it". Talking finds the image in Chrome, downloads it and applies it. Cursor archives have to be unpacked by hand. Some programs, especially games, ignore background input. Talking then notices that the screen did not change and tries another way. Turn Own mouse off for such programs and for keyboard shortcuts.
- **Refining on the go.** During a task, say "DeepSeek, use Notepad instead", or type the change and press Refine. Talking interrupts the series or the model's reply at once and continues with your correction.
- **Calling the agent.** Say only the wake word during a task. Talking stops before its next action, interrupts the model's reply and waits. For the next 30 seconds you can say what to do without repeating the wake word. After that, start with it again. "Continue" returns to the original task and "stop" ends it. The Pause and Resume buttons on the dark panel at the bottom of the window do the same as calling the agent and saying "continue". An action that has already started may still finish.
- **What the agent is doing.** The large caption below the orb names the current stage in a few words, such as "Looking for a song in Spotify". The old caption fades, and the new one forms out of light drifting down from the orb. The model writes the phrase as part of its normal reply, so there are no extra requests. If animation effects are turned off in Windows, the caption changes without animation.
- **You keep the focus.** Programs sometimes bring themselves forward when they are clicked in the background. While Talking acts, it watches for this and returns the focus to your window at once. It does not interfere when you switch windows with the mouse, Alt+Tab or the Win key. A letter or two typed at that very moment may still be lost. Talking shows its questions in the corner of the screen without taking the focus. It opens websites through the extension, not in the Chrome window you are using.
- **Drawing on the screen.** Ask "Show me where to save a file in Notepad" or "Draw an arrow from this button to that one". Talking draws up to 12 boxes, circles, arrows, lines, texts and freehand paths, one after another, without clicking anything. Your own clicks pass through the drawing.
  - The drawing stays after the task. Say or type "clear the drawing" («убери») to remove it, which works without the model. A new drawing or a new task also removes it.
  - It disappears by itself when the window moves, is minimized or closed, or another window covers it.
  - It also works over a page open in your Chrome: "Show me where the search is on this site". Talking opens that window for viewing only and cannot click or type in it. The drawing disappears when you scroll or switch tabs. A video or a small animation on the page does not remove it. If screenshots are forbidden in Settings, scrolling is not noticed, but switching tabs is.
- **Protection.** Talking asks before paying, sending, deleting, installing or changing access, even in No confirmations mode. It first checks the element's label, the keys, any card number in the text and the model's own assessment. Then it looks at the place: a "Continue" button is harmless in a player, but needs your consent on a payment page or in a delete dialog. These are rules, not a separate supervising model, so mistakes are possible. You can turn this pause off in Settings.
- **Finishing and asking.** Talking ends a task by itself when the work is done. After a failure it first retries or looks for another way. If six attempts in a row fail, an account sign-in is needed or information is missing, a "Your help is needed" window opens. Pick an option, type an answer or say "DeepSeek, …", and the task goes on. If a limit has run out, you can switch to another model right there. The task's questions and confirmations wait as long as you need: silence is not a refusal. The exception is the request to use your mouse, described in [Settings](#settings-and-background-work). Without asking, a task ends only when you stop it or refuse a confirmation.
- **Stopping.** Press Esc twice in any window while a task is running. If you move the mouse during a series of direct input, Talking stops by itself.

## Voice activation

Turn Listen on and say "DeepSeek, what is two plus two". You can also say the wake word alone, wait for the status to show that Talking is listening and begin the command within 8 seconds. After a pause of up to a second, the phrase is recognized and runs in the selected mode. You do not need to press Run. When the task is over, Talking waits for the wake word again, even if its window is minimized.

During a task, the stop phrase interrupts it. The wake word alone pauses the agent. Words right after the wake word, including "DeepSeek, stop", become a refinement.

While Listen is on, the microphone is active. WebRTC VAD detects speech, and Hex with GigaAM recognizes every phrase locally, including conversations nearby. A temporary WAV file is created for recognition. Ordinary phrases without the wake word are not added to the journal or sent to the model. The wake word must come first. After the wake word alone, the next phrase is treated as a command. Talking does not verify who is speaking, so other people or speakers may activate it. Turn Listen off to use F8 dictation.

## Clarifying a voice command

If a recognized command could confuse Excel with WSL in the context of development or Windows, Talking first asks which one you meant, without using the model. For other ambiguous words the model may ask a question while it determines the request type. The window appears before any action, even in No confirmations mode. This check covers voice activation and unedited F8 dictation.

With Listen on, answer the question without the wake word. For "WSL or Excel?" say "first" or "second". Hearing the single word "Excel" again does not count as confirmation. You can also press a button, type your own option or say "stop" to cancel the task. If no options are offered, say a replacement for the unclear fragment. The question waits until you answer. After F8 with Listen off, answer with a button or text. Commands typed by hand are not checked as dictation.

## Settings and background work

Open Settings with the button in the top right corner. You can change the wake word and the stop phrase there or with the pencil button next to Listen. Enter a word or phrase of up to 36 characters exactly as GigaAM hears it. Use F8 to check. Settings are stored in `%LOCALAPPDATA%\Talking\settings.json`. The latest result appears below the input field, and the full history is in the journal, which opens with the list button in the top right corner.

To just talk, pick any environment and ask "What is two plus two?". The answer is saved in the journal. When the main window is not in focus, the answer also appears over the desktop. A short one stays for 8 seconds, a long one for up to a minute, and the time stands still while your mouse is on it. Answers can contain bold text, lists and https links, which open in your browser. The selected model decides what type of request it is. For ordinary conversation Talking does not read new data from windows, but the model remembers what it was given earlier in the session.

**Own mouse** is on by default. Talking finds windows on all monitors by title and process name, and apps among the pinned taskbar shortcuts and in the Start menu. It uses buttons, tabs, checkboxes, lists and fields through UI Automation, and clicks everything else with the virtual mouse. A new or minimized window appears on screen without taking the focus. If an app switches the focus on its own, Talking returns it while it acts.

For keyboard shortcuts and programs that ignore background input, turn Own mouse off. Talking then brings the window forward and uses your shared mouse. It asks for permission once per task, even in No confirmations mode. If you refuse or do not answer within 90 seconds, it continues with its own mouse. Websites open in your own Chrome, and a task with several parts can move between Windows and Chrome. Window mode keeps the work inside a single window.

Restrictions work independently, even in No confirmations mode. For example, with deletion forbidden you can still open RSCode and create an empty tab. Talking checks the type of action, the available element labels, keyboard shortcuts and the model's assessment of the consequences. If the consequences are not stated, it asks the model to clarify before acting. Less obvious actions may be misjudged. Restrictions do not replace Windows access rights. Keep confirmations on when working with important data.

## No confirmations

This separate switch removes Talking's approval requests for new tasks in every mode, including manual ones. The pause before sending and deleting remains unless you turn it off in Settings. The following are allowed automatically:

- actions in Windows, starting apps and direct input
- sending window titles, text and screenshots to the model
- actions in your Chrome
- terminal commands in Ubuntu

Windows system prompts remain. Do not leave this mode on unattended. Both this switch and Listen are off at startup. The switch is locked during a task.

**Ctrl + Alt + F12** stops the task, turns the microphone off and brings confirmations back. Hold the keys until the status changes. The Stop button and the voice stop keep your settings. An action that has already started may still finish.

## Manual run with confirmations

1. Choose an environment and make sure No confirmations is off.
2. Type a task, or press F8 in the Talking window, say the command and press F8 again. Recording is limited to 90 seconds. Hex and GigaAM v3 recognize the temporary WAV file locally. Check the recognized text.
3. Press Run. For example, "Open https://example.com and tell me the heading". Each run starts a new task of up to 350 steps. Stop cancels further steps, but an operation already in progress may finish.
4. Approve only the actions you expect. Running the same text again repeats the task.

## My Computer

Say "Open Calculator" or "See which windows are open". You do not need to select a window by hand. After you agree, the model receives the titles of visible windows and matches from a Start menu search. For each new window, Talking separately asks for access to the names and text of its elements until the task ends. Programs are started from the search results, with a confirmation. Windows itself may switch the focus when a program starts.

Once control is allowed, Talking tries UI Automation first. The agent can take a screenshot of the selected window without a separate confirmation. The image goes to the selected model, and with Harness it may stay in the Harness history. To disable screenshots, turn on the restriction on Windows screenshots in Settings. Some windows do not support PrintWindow and may give a blank frame.

Direct input, used when Own mouse is off, needs a separate confirmation for every action. The window comes to the foreground. Do not use the mouse or keyboard while input is in progress. If the focus moves to another window, the input stops. A refusal ends the task.

## Discord

In My Computer mode Talking opens discord.com in your Chrome. For the desktop client, add "in the Discord app for Windows" to the command.
