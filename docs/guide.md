[← Talking](../README.md)

# User guide

## Interface language

Talking starts in English. To switch, open Settings, choose English or Русский under **Language · Язык** and press Save. The interface, messages and the model's answers change at once, and Talking remembers the choice. Text the agent types into programs and websites is not translated.

Entries already in the journal keep their language. The Chrome extension follows the language of Chrome, and the Talking Mic app for Android is in Russian.

## Task statistics

After a task finishes, fails or stops, the journal shows elapsed time, model request attempts, frames observed locally and images included in requests. Retries count separately. Expand the summary to see the purpose of each request, its connection, time to first text and total duration. Concurrent requests can overlap.

Token totals include only explicit provider totals available when the task ends. A partial total shows how many requests reported usage. Harness context updates and estimated prompt sizes are excluded. The context indicator still shows session usage. A local task without requests uses zero model tokens.

## Voice phrases

Speak English or Russian, whatever the interface language:

| To | Say in English | Say in Russian |
| --- | --- | --- |
| Call the agent | "DeepSeek" | «Дипсик» |
| Stop the task | "Stop, DeepSeek" | «Стоп, Дипсик» |
| Continue a paused task | "Continue", "Go on" | «Продолжай», «Дальше» |
| End a paused task or cancel a choice | "Stop", "Cancel" | «Стоп», «Отмена» |
| Choose an option | "First", "Option two" | «Первый», «второй» |

You can change the wake word and the stop phrase. In these fields "DeepSeek" and «Дипсик» mean the same.

## Speech recognition

Speech is recognized on your computer by [GigaAM v4](https://github.com/salute-developers/GigaAM), a model for Russian and English. Its files are downloaded once: open **Connections** and press **Download** under Voice. A stopped download can be continued later. Talking checks the files and keeps them in `%LOCALAPPDATA%\Talking\speech`.

If the download is blocked on your network, get these two files in another way, put them in that folder and press Download:

- [gigaam-v4-rnnt-stream-int8.tar](https://huggingface.co/Tdhdcd/gigaam-v4-rnnt-stream-int8-onnx/blob/main/gigaam-v4-rnnt-stream-int8.tar), the model
- [onnxruntime_directml-1.24.4-cp312-cp312-win_amd64.whl](https://pypi.org/project/onnxruntime-directml/1.24.4/#files), the ONNX Runtime library

To use another model, for example a newer GigaAM, enter it under **Another model** and press Use. This can be a link to a `.tar` archive, a link to a Hugging Face repository, or a folder or archive on your disk. It must contain `frontend.onnx`, `step.onnx`, `decoder.onnx` and `joint.onnx`, made by the streaming ONNX export of GigaAM for an RNN-T model, and `pieces.txt` with one word piece per line. Models of other families, such as Whisper, work [through Hex](#hex). Talking tries the new model first and keeps the current one if it does not work. It cannot check who made the files, so take models only from sources you trust. **Return to GigaAM v4** brings the standard model back.

Under **Speech recognition** in Settings, choose where the built-in model runs. **Automatic** tries the processor and the video card once and keeps the faster one. For short phrases that is often the processor. A video card needs DirectX 12. If it fails, recognition moves to the processor. To repeat the comparison, delete `device.txt` in the folder of the model. If ONNX Runtime does not start at all, install [Microsoft Visual C++ Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe). The memory is freed 10 minutes after the last use, once the microphone is off.

### Hex

[Hex](https://github.com/anomalyco/hex) is a separate free program that runs Whisper, Parakeet, Nemotron and other models, which is useful for other languages. To use it:

1. Install [Hex for Windows](https://github.com/anomalyco/hex/releases), or put `hex.exe` in a `bin` folder in the project root.
2. In Connections, choose **Hex** under Recognition.
3. Select a model and the language of your speech, and press Use. Hex downloads the model, and Talking switches to it when it is ready.

Talking starts Hex in the background by itself, and everything stays on your computer. Hex reads only whole phrases, so there is no text while you speak: the agent pauses at its name and commands start after a pause of about 0.3 seconds plus the time of recognition. Built-in phrases such as "Continue" and "First" are known in English and Russian only. To go back, choose **Built in** under Recognition.

## Basics

Choose an environment in the top bar. In **My Computer** mode Talking picks between Windows and your own Chrome. In **Window** mode you select one window from a list. Identical entries show a window handle after #. Refresh keeps the selected window if its handle and process still match. If it disappears, select a window again. **Ubuntu** starts a separate virtual machine.

Type a command and press **Ctrl + Enter** or Run. To dictate, press **F8** or the microphone button next to Run, and press it again to finish. Check the text before sending it.

The orb above the input field shows the assistant's state, with the current status below it. If animation effects are turned off in Windows, the status changes instantly. Drag the window by any free spot in the top bar.

## Show only

Turn on **Show only** above the input for one task. In **Window**, select the program you want help with. In **My Computer**, the target is the active website in [Chrome](chrome.md). For example, ask “Where is the Save button?” Leave the target visible. Ubuntu is unavailable while this switch is on.

Talking sends the model the window title and visible control names from Windows UI Automation. This mode does not request screenshots. It can ask one question, give instructions or draw a box and arrow over a visible control. It cannot click, type, scroll, launch programs, switch windows or save lessons. Auto does not change those limits. If the target is covered, reveal it yourself. Say “clear drawing” or type it to remove the marks locally.

Corrections during a task stay in Show only. Once the task ends, including cancellation or an error, the switch turns off. Turn it on again for another hint. The next ordinary command can perform actions.

### Step by step

Enable **Show only**, then **Step by step**. Ask for a sequence, for example “Walk me through opening the options and enabling notifications.” Read the hint, then perform the highlighted action yourself. Talking checks the visible controls locally and requests the next hint after a stable change. It can read selection, toggle and expansion states when the app exposes them. The model receives the current controls and earlier hints. Each new hint can incur a model request.

If the next hint does not appear, press **Next**, type “next” or say it while listening is on. Talking asks what changed if the result is unclear. **Stop** ends the task and clears its marks. Clearing a drawing alone leaves the task running.

Keep the same visible window and title. Changing the Chrome tab, document or scroll position can end the walkthrough. Each step waits up to two minutes. A task allows up to 24 model turns including clarifications and retries. Guidance leaves the clicks to you. Saving requires an explicit choice after the walkthrough.

### Save and reuse a walkthrough

After a successful **Step by step** task, open **Save steps?** below the input or open the journal. Review the labels and the app or site. If the sequence worked and contains no private information, choose **Yes, check and save** before starting another task. A separate model request checks the proposed labels and destination. If it fails or rejects them, nothing is saved.

The offer is limited to 2–8 unambiguous controls with short labels and visible changes after every step. Corrections, text fields and many sensitive or dynamic labels exclude a sequence. Saved entries share the local lessons file. They contain control roles, names, available states and the app name or website host. They omit the task, field values, screenshots, page contents, coordinates and executable actions. The limit is 40 saved walkthroughs.

Select the window or make the website active, then open **Settings → Memory → Show steps**. Talking looks for each control locally, without a model request. You perform each action. If the app or website differs, the control is missing or ambiguous, or its recorded state changed, the walkthrough stops. Check the final result yourself. Choose **Forget** to delete the entry. Saved sequences are excluded from ordinary model prompts.

Open **Run settings** on a saved Windows walkthrough to configure individual steps. Enter the exact accessible name of a writable field to fill before clicking. Save the settings and enter a fresh value for each run. Talking requests separate confirmation and reads the field back. Do not enter secrets. The walkthrough stores the field name only.

For conditional steps, enter an exact label under **Only if visible**. If the label is absent, Talking skips both the input and click and jumps to a later step or finishes. For example, require “Advanced” before changing an optional setting. **Show steps** still demonstrates the original sequence.

To have Talking click, turn off **Show only** and choose **Run steps** in Memory. Each step requires a button confirmation even in Auto. Talking checks the window, control identity, location and recorded state again after approval. It uses accessible controls and writes only the values configured for this run. It never falls back to coordinates or repeats a click. Within four seconds the interface must change and the next ordinary click target must appear. Conditional steps and steps with parameters resolve their targets when they run. The final change does not prove that the underlying operation succeeded. Check the result before starting again. Large interfaces with more than 450 accessibility nodes are excluded.

## How Talking carries out commands


- **Simple commands without the model.** "Open Calculator" runs right away if the name exactly matches a program in the Start menu and its window is not open yet. Other commands go through the model.
- **Action series.** One model reply may propose up to eight actions. Talking can fill several fields and then perform one more action, such as a click. It reads back each field before continuing. Update the Chrome extension together with Talking so it can confirm each value. When a field fails verification, remaining steps are discarded. After any action other than filling a field, Talking reads the interface again before deciding what to do next. If an expected new label is missing after a click, Talking checks once more without clicking again. A visible change alone cannot prove that a transaction succeeded.
- **Repeated actions.** When the model proposes the same action on an unchanged set of controls, Talking waits one second and looks again. If the model still proposes the same action, Talking stops. A delayed menu can appear during the wait. If Talking cannot confirm a submission, check the result before starting another task. The guard can also stop a deliberate second submission to the same destination within a task.
- **Persistent connection.** Harness starts once and serves every request in the session. It starts ahead of time when you turn the microphone on, and closes after 10 idle minutes with the microphone off.
- **Listening while you speak.** Words appear in the caption as you say them, about 0.3 seconds behind your voice. Talking does not wait for the end of the phrase:
  - When it hears its name during a task, the agent makes no further step and listens to the rest, while its thought goes on. If the phrase was not for Talking, the task goes on.
  - In No confirmations mode, "Open Notepad and write a shopping list" opens Notepad while you are still talking.
  - After 0.3 seconds of silence the whole phrase is read again, more precisely. The stop phrase and commands that open a known program run at this moment. With a direct connection, any other command goes to the model right away. If you add something, that reply is dropped and the full command is sent.
- **Live vision.** A separate process keeps watching the selected window at about five frames per second, even while Talking is acting or waiting for the model. When the screen changes, a fresh image goes to the model together with the elements. If the click target changes or a new window appears, the step is cancelled and the model looks again. You can turn this on or off in Settings. It covers only the selected Windows window, not Chrome tabs.
- **Own mouse.** In background mode Talking has a separate virtual mouse for clicking, double-clicking, right-clicking, hovering, scrolling, dragging and typing. It sends input to the target window without moving your pointer. Some applications can still take focus. A Talking label identifies the virtual pointer. Choose its look in Settings: the Windows pointer, the Talking cursor, or your own: a whole set of cursors in a .zip, .rar or .7z archive, or one .cur, .ani, .png, .gif, .webp or .svg file. From a set Talking takes the arrow, the hand for clicks, the text cursor for typing, the one for dragging, and the busy one while the model thinks, all with their own animation. If the archive has several variants, choose one next to the preview. You can also ask: "Find a cursor with Mita online and use it", or give a link to the page of a set. Talking downloads the archive through your Chrome and puts on the whole set. For .rar and .7z it uses the tar of Windows 11 or an installed 7-Zip. Say "Show me your cursor on monitor 2", and it stays there for a few seconds. Some programs, especially games, ignore background input. Talking then notices that the screen did not change and tries another way. Turn Own mouse off for such programs and for keyboard shortcuts.
- **Refining on the go.** During a task, say "DeepSeek, use Notepad instead", or type the change and press Refine. Talking interrupts the series or the model's reply at once and continues with your correction.
- **Calling the agent.** Say only the wake word during a task. Talking stops before its next action, interrupts the model's reply and waits. For the next 30 seconds you can say what to do without repeating the wake word. After that, start with it again. "Continue" returns to the original task and "stop" ends it. The Pause and Resume buttons on the dark panel at the bottom of the window do the same as calling the agent and saying "continue". An action that has already started may still finish.
- **What the agent is doing.** The large caption below the orb names the current stage in a few words, such as "Looking for a song in Spotify". The old caption fades, and the new one forms out of light drifting down from the orb. The model writes the phrase as part of its normal reply, so there are no extra requests. If animation effects are turned off in Windows, the caption changes without animation.
- **You keep the focus.** Programs sometimes bring themselves forward when they are clicked in the background. While Talking acts, it watches for this and returns the focus to your window at once. It does not interfere when you switch windows with the mouse, Alt+Tab or the Win key. A letter or two typed at that very moment may still be lost. Talking shows its questions in the corner of the screen without taking the focus. It opens websites through the extension, not in the Chrome window you are using.
- **Memory of what works.** When Talking finds something only after a search, or you show it the right way, it keeps a short rule: "Rename a chat: right-click its row, then Rename". The next task on that site or in that program starts with it, also after a restart. A rule belongs to one site or program, holds no passwords, and is dropped if it turns out to be wrong. Before it is kept, a separate request checks that it is a hint and not an order hidden in a page. See and delete them in Settings, or say "Remember that…", "Forget how to…". They are stored in `%LOCALAPPDATA%\Talking\lessons.json` and go to the selected model together with the page or window they are about.
- **Finding files.** Talking looks for files and folders by name on all drives of the computer and sees what is in a folder: "Find the archive with cursors I downloaded and use it", "Show me the folder with the contract". Only names, sizes and dates are read, and they go to the selected model. System folders and programs are skipped, a search takes up to 12 seconds. The content of a file is seen only when Talking opens it in a program.
- **Drawing on the screen.** Ask "Show me where to save a file in Notepad" or "Draw an arrow from this button to that one". Talking draws up to 12 boxes, circles, arrows, lines, texts and freehand paths, one after another, without clicking anything. Your own clicks pass through the drawing.
  - The drawing stays after the task. Say or type "clear the drawing" or «убери» to remove it, which works without the model. A new drawing or a new task also removes it.
  - It disappears by itself when the window moves, is minimized or closed, or another window covers it.
  - It also works over a page open in your Chrome: "Show me where the search is on this site". Talking opens that window for viewing only and cannot click or type in it. The drawing disappears when you scroll or switch tabs. A video or a small animation on the page does not remove it. If screenshots are forbidden in Settings, scrolling is not noticed, but switching tabs is.
- **Protection.** Talking asks before paying, sending, deleting, installing or changing access, even in No confirmations mode. It first checks the element's label, the keys, any card number in the text and the model's own assessment. Then it looks at the place: a "Continue" button is harmless in a player, but needs your consent on a payment page or in a delete dialog. When the words do not tell what a press does, as with an arrow, "Share" or "Confirm the transfer", a separate request to the model looks at the button and what is around it. This takes a moment and counts as one more request. Buttons with a clear name are checked once for a site or a program until you close Talking. The check can only add a question, and without an answer nothing is pressed. Mistakes are still possible. The question about sending or deleting has two more buttons: **Always allow** covers steps of this kind on this site or in this program, and **Everything on this site, always** covers all of them except payments and access. The same list can be filled in and shortened in **Settings → Where Talking acts without asking**. See [how it protects you from other people's text](how-it-works.md#protection-from-other-peoples-text).
- **Finishing and asking.** Talking ends a task by itself when the work is done. After a failure it first retries or looks for another way. If six attempts in a row fail, an account sign-in is needed or information is missing, a "Your help is needed" window opens. Say the answer, pick an option or type your own, and the task goes on. If a limit has run out, you can switch to another model right there. The task's questions and confirmations wait as long as you need: silence is not a refusal. The exception is the request to use your mouse, described in [Settings](#settings-and-background-work). Without asking, a task ends only when you stop it or refuse a confirmation.
- **Stopping.** Press Esc twice in any window while a task is running. If you move the mouse during a series of direct input, Talking stops by itself.

## Voice activation

Turn Listen on and say "DeepSeek, what is two plus two". You can also say the wake word alone, wait for the status to show that Talking is listening and begin the command within 8 seconds. After a pause of up to a second, the phrase is recognized and runs in the selected mode. You do not need to press Run. When the task is over, Talking waits for the wake word again, even if its window is minimized.

Your stop word ends the task at once, in any phrase and in any place of it: "no, wait, stop, that is not what I meant". It works in a typed message too. Choose the word in Settings, for example just "stop". If it is a phrase, such as the default "Stop, DeepSeek", all of it has to be said.

Everything else that you say during a task is understood by a separate request to the model, so the agent keeps thinking and acting. A "yes", an "okay" or a talk nearby costs it nothing. A question is answered right away. Only a real change reaches the agent: it drops its current thought if that has become wrong, or takes the change at the next step. The wake word alone pauses the agent. Through Harness this takes one more process in WSL while a task runs with the microphone on.

While Listen is on, the microphone is active. WebRTC VAD detects speech, and GigaAM recognizes every phrase locally, including conversations nearby. The sound stays in memory and is not saved. Ordinary phrases without the wake word are not shown, added to the journal or sent to the model. The wake word must come first. After the wake word alone, the next phrase is treated as a command. Talking does not verify who is speaking, so other people or speakers may activate it. Turn Listen off to use F8 dictation.

Say “Дипсик, очисти ответ” with your configured wake word or “Очисти ответ” in Conversation to clear the latest reply. Earlier journal entries remain. This command does not approve an action or erase conversation history on a model server.

## Computer audio

On Windows build 20348 or later, open **Settings → Voice → Computer audio**. Install a local speech model first. Get permission from participants before capturing a call.

1. Choose **Selected apps** and check up to four entries, or choose **All computer audio except Talking**. Refresh the list after starting a call. Selection follows the window process and its children, so multiple tabs or windows can share a source. Sound produced by a separate service may require the all-audio option.
2. Choose a conversation mode. **Observer** is the default. It keeps captions local until you manually send a question. For automatic modes, review the selected model and allow automatic sharing for this session. This can incur model usage costs.
3. To combine your microphone with computer audio, first enable **Conversation** on the main screen and select **Include Conversation microphone** in Voice settings. While linked, ordinary microphone speech becomes captions instead of starting tasks. The stop phrase ends the linked session. Without linking, microphone commands and Conversation keep their usual behavior.
4. Click **Start captions**. The source is independent of the automation target. App captions are labeled by process, system playback has one mixed label and microphone speech has a separate label. Headphones help prevent a microphone from picking up playback. With the built-in recognizer, enable **Group voices within each audio source** for session-only speaker numbers. On first use Talking downloads the WeSpeaker model (about 26 MB). Short or overlapping speech can be unlabeled or assigned incorrectly. Numbers are estimates, never proof of identity.
   To share visual context, select a window and explicitly enable frame sharing for the selected model. Talking samples that window about once a second into a short memory buffer. Each manual or automatic request can include one nearby frame (within two seconds of speech). If no suitable frame is available, the request uses text only. Keep private information out of that window.
5. Read the transcript and results in Voice settings or click **View captions** in the main window. To send a question manually, enter it and click **Send captions and question to model**.
6. Click **Stop and clear** or the main window's stop button for computer audio. Ctrl + Alt + F12 also ends capture. Closing a selected window ends the session. If Conversation was already on, it resumes its usual handling of nearby speech after capture ends. Turn it off when finished.

| Mode | When the selected model receives captions | Output |
| --- | --- | --- |
| Observer | Manual questions only | Captions and any requested answer |
| Assistant | Say the wake word and ask a question through the linked microphone | Answer in context, optionally spoken |
| Participant | After a pause or an explicit call from the linked microphone | A short contribution if useful. The model may keep silent. Optional voice playback |
| Secretary | After four segments or five seconds of quiet, with a cooldown between updates | Rolling notes with decisions, assignments and dates |
| Translator | As new segments arrive, grouped if a request is running | Translation into the interface language |

Automatic requests include up to 20 recent segments and the previous automatic response. The secretary's summary may cover earlier parts of the conversation. Replies only go to the local UI and optional Windows speaker output. Talking does not inject audio into another app's microphone. These requests cannot dispatch computer actions. Stopping clears local captions and responses, but cannot recall a request already sent to a provider. Check the provider's retention settings before sharing sensitive material.

### Reproducing the two-speaker check

Use [LibriSpeech dev-clean](https://www.openslr.org/12/) (CC BY 4.0, V. Panayotov, G. Chen, D. Povey and S. Khudanpur). Convert these FLACs to 16 kHz mono PCM16 WAV without trimming.

| File | LibriSpeech segment |
| --- | --- |
| a1.wav | 2277-149896-0026 |
| b1.wav | 2035-147960-0008 |
| a2.wav | 2277-149896-0005 |
| b2.wav | 2035-147960-0014 |

Put the four files and the verified wespeaker.onnx model in a directory and set TALKING_SPEAKER_TEST to its path. From native run `cargo test --locked --bin talking alternating_caption_stream -- --ignored`. It feeds one stream in 20 ms chunks with a second of silence between turns through the caption detector and speaker model. The expected labels are 1, 2, 1, 2. This tests alternating readers. A conference with noise, overlap and codecs needs its own check.

## Conversation

Turn on **Conversation** to talk without the wake word. Listen does not have to be on: these are two separate switches, and the microphone works while at least one of them is on. Every phrase continues the conversation: a new request, a question, an answer to Talking or a change to the running task. You can speak while Talking works. Its answers appear on the screen.

For simultaneous listening and playback, enable **Speak replies in Conversation** in Voice settings. Use headphones. Talking reads completed voice replies (up to 4,000 characters) along with hints and clarifying questions through a local Windows voice at the app volume. Text generation still uses your selected model. Start speaking to interrupt, press Esc once, or choose **Stop speaking** to keep listening silently. Interruption latency depends on speech recognition. Matching transcripts are filtered during playback and briefly afterwards. This filter cannot remove all speaker feedback. Keep Auto off when using loudspeakers. Approval prompts still require a button.

The microphone hears everything around, so the model decides what was meant for Talking and leaves the rest unanswered. A conversation lasts until you turn it off, or say "Thanks" or "That's all". After a start of Talking it is off, like the microphone. "Wait" or "enough" pauses a running task, and saying it again or your stop word ends it.

While a conversation is open, the text of what is heard nearby goes to the selected model. Turn it off when others are talking around you. The sound itself never leaves your computer.

## Clarifying a voice command

If a recognized command could confuse Excel with WSL in the context of development or Windows, Talking first asks which one you meant, without using the model. For other ambiguous words the model may ask a question while it determines the request type. The window appears before any action, even in No confirmations mode. This check covers voice activation and unedited F8 dictation.

Just say the answer: the name of an option, "first" or "second", or anything else in your own words. The wake word is not needed. If the task was given by voice and the microphone is off, Talking turns it on for this answer only. It turns off after the answer, when you start typing, or after 40 seconds of silence, and **Answer by voice** turns it on again. If you would rather not speak, press an option or type your own. Say "stop" to cancel the task. The question waits until you answer. Commands typed by hand are not checked as dictation.

For "WSL or Excel?" say "first" or "second". Hearing the single word "Excel" again does not count as confirmation. Confirmations such as "Send the message?" are answered only with a button, because anyone nearby could say "yes".

## Settings and background work

Open Settings with the button in the top right corner. A click outside the window, the cross or Esc closes them. If something is changed and not saved, Talking asks whether to save it. You can change the wake word and the stop phrase there or with the pencil button next to Listen. Enter a word or phrase of up to 36 characters exactly as Talking hears it. Use F8 to check. Settings are stored in `%LOCALAPPDATA%\Talking\settings.json`. If some of them cannot be read, Talking uses the usual values for those and keeps the previous file as `settings.old.json`. The latest result appears below the input field, and the full history is in the journal, which opens with the list button in the top right corner.

To just talk, pick any environment and ask "What is two plus two?". The answer is saved in the journal. When the main window is not in focus, the answer also appears over the desktop. A short one stays for 8 seconds, a long one for up to a minute, and the time stands still while your mouse is on it. Answers can contain bold text, lists and https links, which open in your browser. The selected model decides what type of request it is. For ordinary conversation Talking does not read new data from windows, but the model remembers what it was given earlier in the session.

**Own mouse** is on by default. Talking finds windows on all monitors by title and process name, and apps among the pinned taskbar shortcuts and in the Start menu. It uses buttons, tabs, checkboxes, lists and fields through UI Automation, and can try the virtual mouse for other targets. A new or minimized window appears on screen without taking the focus. If an app switches the focus on its own, Talking returns it while it acts.

A background click sends Windows messages to the control at a point. In a disposable Word document, Talking placed the caret between two words and inserted text while another window stayed active. An app that requires hardware input or keyboard focus may ignore these messages. Each numbered [MCP pointer](mcp.md#cursor-gestures) has its own position. Moving the marker sends no input. Through window_action an agent can request a click, hover, scroll, drag or text selection at that position, or address a supported control directly.

In Chrome, the extension can read the page's document object model (DOM). It can identify a search field by its label even after a layout change. A control drawn inside a canvas may have no individual DOM element. Desktop Word uses the Windows input paths described above.

For keyboard shortcuts and programs that ignore background input, turn Own mouse off. Talking then brings the window forward and uses your shared mouse. It asks for permission once per task, even in No confirmations mode. If you refuse or do not answer within 90 seconds, it continues with its own mouse. Websites open in your own Chrome, and a task with several parts can move between Windows and Chrome. Window mode keeps the work inside a single window.

**Look** changes the theme of the whole app. There are three more besides the standard look. Ask Talking to make one, for example "Make a theme like a sunset over the sea", or [write it yourself](themes.md). Ctrl + Alt + T in the main window brings the standard look back.

**Sounds** sets how loud Talking is. It answers to everything you click, and plays when a task starts and ends. What the agent does during a task is silent. All the way to the left is silence.

Settings, Connections, the model, the microphone and confirmations can be opened and changed while Talking works. The running task takes the changes from its next step: a new ban works at once, and another model goes on with the same task. Only the environment and a new session wait until the task ends.

Restrictions work independently, even in No confirmations mode. For example, with deletion forbidden you can still open RSCode and create an empty tab. Talking checks the type of action, the available element labels, keyboard shortcuts and the model's assessment of the consequences. If the consequences are not stated, it asks the model to clarify before acting. Less obvious actions may be misjudged. Restrictions do not replace Windows access rights. Keep confirmations on when working with important data.

## No confirmations

This separate switch removes Talking's approval requests for new tasks in every mode, including manual ones. Questions before sending, paying and deleting remain unless you turn them off in Settings. The following are allowed automatically:

- actions in Windows, starting apps and direct input
- sending window titles, text and screenshots to the model
- actions in your Chrome
- terminal commands in Ubuntu

Windows system prompts remain. Do not leave this mode on unattended. Both this switch and Listen are off at startup. The switch is locked during a task.

**Ctrl + Alt + F12** stops the task, turns the microphone off and brings confirmations back. Hold the keys until the status changes. The Stop button and the voice stop keep your settings. An action that has already started may still finish.

## Manual run with confirmations

1. Choose an environment and make sure No confirmations is off.
2. Type a task, or press F8 in the Talking window, say the command and press F8 again. Recording is limited to 90 seconds. The words appear as you speak. Check the final text.
3. Press Run. For example, "Open https://example.com and tell me the heading". Each run starts a new task of up to 350 steps. Stop cancels further steps, but an operation already in progress may finish.
4. Approve only the actions you expect. Running the same text again repeats the task.

## My Computer

Say "Open Calculator" or "See which windows are open". You do not need to select a window by hand. After you agree, the model receives the titles of visible windows and matches from a Start menu search. For each new window, Talking separately asks for access to the names and text of its elements until the task ends. Programs are started from the search results, with a confirmation. Windows itself may switch the focus when a program starts.

Once control is allowed, Talking tries UI Automation first. The agent can take a screenshot of the selected window without a separate confirmation. The image goes to the selected model, and with Harness it may stay in the Harness history. To disable screenshots, turn on the restriction on Windows screenshots in Settings. Some windows do not support PrintWindow and may give a blank frame.

Direct input, used when Own mouse is off, needs a separate confirmation for every action. The window comes to the foreground. Do not use the mouse or keyboard while input is in progress. If the focus moves to another window, the input stops. A refusal ends the task.

## Discord

In My Computer mode Talking opens discord.com in your Chrome. For the desktop client, add "in the Discord app for Windows" to the command.

## Parallel window tasks

1. Select **Window** and turn off **Show only**. In the first selector choose **Window**, **Chrome tab** or **Files**. Select a visible window, an open tab, or enter an absolute local folder path such as `C:\Work\Notes`.
2. Type a task of up to 2,000 characters and click **Run in parallel**. Review the target and model before approving. Keep secrets out of the selected resources and instructions.
3. Pick another resource and repeat. For example, ask one planner to summarize a Chrome page while another finds meeting notes and writes a summary to a new file. They do not receive each other's observations or answers.
4. The list shows each task and its verified step count. Matching window titles also show the handle. Use **Stop** on one row to cancel only that task. Double Esc or Ctrl+Alt+F12 cancels all tasks. Completed replies and errors appear in the journal. Stopping cannot undo a dispatched action.

Model requests can overlap and may incur separate charges. Approvals appear one at a time. Every write requires confirmation even in Auto. Each task has up to 12 steps. The ordinary Run button is unavailable while parallel tasks are active. Each resource can belong to only one task at a time.

- **Window** uses accessible controls in a single window. The planner can read labels, fill fields and click controls with an expected new label.
- **Chrome tab** requires the [Chrome extension](chrome.md) version 1.15.0. It can read the page text and controls, fill fields and click within the selected document. A reload or document replacement invalidates the task. Clicks do not get retried. Chrome commands use the bridge one at a time.
- **Files** lists or filters up to 100 names and sizes directly inside the chosen folder. Each file read requires separate consent to send its content to the model. Supported inputs are UTF-8 TXT, MD, JSON, CSV and LOG files, up to 32 KiB each and 64 KiB total. The planner can propose a new TXT or MD file of up to 8,000 UTF-8 bytes. Review its name and text before creation. Talking reads it back and never replaces an existing file. Subfolders, linked paths and network drives are excluded.

## One plan across apps

Use **Window → + Add to plan** to pin up to six windows, Chrome documents or local folders. Change the selector and repeat for each resource. To remove an item, click its chip. Only pinned resources go into a shared plan. An example request is “Compare the totals in the report window and the Chrome dashboard. Save the differences as a new summary.md in the selected folder.”

For a local shortlist, enter a request such as “Compare Word with Example and save a report in Downloads” and click **Suggest resources**. Talking checks window titles, app names, Chrome tab titles and domains, the folder field, Downloads, Documents and Desktop. Quote paths containing spaces, for example "C:\Reports 2026". It keeps manual selections and skips duplicate labels. Review the numbered resources, remove extra entries and add missing ones. Suggestions do not start a job.

To update a numbered shared plan, choose a pending step during review or execution. Change its instruction or remove it. Running and completed steps are locked. Check dependent steps before approving the revised plan. For example, say “Дипсик, измени четвёртый шаг, сохрани в DOCX, а пятый вообще убери”. Use the configured wake word and an unlinked microphone.

Choose **Build plan**. The first approval allows the model to receive your request and the resource names, including window titles, site origins and folder paths. Review the proposed steps and their dependencies before authorizing execution. The planner can propose up to eight steps. Each step stays within one selected resource. Access to page content, window controls and files still uses the individual approval prompts.

Independent steps on different resources can run concurrently. Steps using the same resource run one at a time. A step receives only the answers from its listed predecessors. The final model call combines the successful answers. If a step fails, its dependents are skipped and the journal shows the failure and the available results. If the final model call fails, the journal retains the individual answers.

**Repair** is available before the first operation of a step if a file name is taken, a Chrome control is missing or a window click lacks an expected label. Review what goes to the model, then approve the proposed instruction separately. The resource and dependencies stay fixed. Completed answers are reused. Talking allows one replacement per step and two per run. Declining a repair stops the plan. Refused actions and uncertain writes are never retried by the planner.

After all steps succeed, **Save plan** keeps the instructions, dependencies and resource names locally in %LOCALAPPDATA%\Talking\plans.json (up to 20 plans). This file is plain text. Requests and step instructions can contain private information. Screens, step results and approvals are excluded. **Saved plans** → **Load plan** finds current windows and tabs by name and site. For ambiguous or missing matches, add the remaining resources in order. Removing a resource during replay clears its following slots too. Check paths and replace old folders if needed. **Replay plan** asks for fresh approval and repeats the work, including any approved writes. **Delete plan** removes the selected entry from the library. Files created by a run remain in place.

A shared plan runs on its own. Finish independent tasks and disconnect MCP workspaces before starting it. **Stop** cancels the entire plan, including pending steps. Changes already made remain in place. Each planning, execution and summary request can incur a separate charge.

## Compatibility with foreground input

In the controls settings, list executable names separated by commas, for example `winword.exe, editor.exe`. With **Own mouse** enabled in Computer mode, Talking can request shared input for a pointer or keyboard action in a listed program. Approval allows one action and brings that window forward. A refusal stops the action. Window workspaces keep their background controls. Approved foreground pointing uses absolute Windows SendInput motion packets across the virtual desktop. Talking checks the resulting cursor position before pressing a button. It releases the button if a drag loses focus or crosses an obscured point. Apps requiring physical hardware events can still reject Windows synthetic input. Background Word input and foreground input use separate paths.

## Voice in calls

Talking-Setup.exe installs Talking for the current Windows x64 user. The optional virtual microphone component runs the original VB-CABLE installer. If you skip it, open **Settings → Voice → Set up Discord or Zoom → Install VB-CABLE** later. The same package is already on disk. Approve Windows elevation, click **Install Driver** in the vendor window and restart Windows when convenient. Setup never restarts the PC itself. Uninstalling Talking leaves the shared driver and your profile in place.

[VB-CABLE by VB-Audio](https://www.vb-cable.com/) is donationware. Please support the developer by donating or purchasing a license. Check [distribution and professional licensing](https://vb-audio.com/Services/licensing.htm) before organizational deployment.

Use **Check devices** to see Windows defaults. If needed, restore your normal microphone and headphones in Windows sound settings. Talking does not change Windows defaults. It detects the driver service, checks both endpoints and compares the boot identifier after an installation it initiated when available. Leave calls before using **Play test phrase**. This sends actual speech to the cable and measures the returning signal locally. Any program already listening to the cable can hear it.

In **Settings → Voice**, choose **Find virtual cables**. For VB-CABLE choose **CABLE Input** in Talking and **CABLE Output** as the microphone in Discord or Zoom. Keep headphones as the call playback device and a physical microphone as the Windows default input. Obtain consent from participants before sharing or transcribing.

Choose a mode and click **Apply voice routing**.

- **Talking only** routes synthesized replies to the selected cable.
- **My microphone only** forwards the Windows default microphone and suppresses synthesized speech.
- **My microphone and Talking** sends both streams to the same playback endpoint. Windows mixes them locally.

The two level controls adjust microphone and assistant gain independently. Synthesized speech changes take effect on the next reply. The microphone meter shows the local level after applying the microphone slider. Confirm actual reception with a participant.

Microphone sharing requires WebView2 access to the microphone and the selected playback device. It runs continuously until stopped, including when you close settings. A device change stops microphone forwarding. Stop sharing before changing modes. The local microphone route does not require OpenAI.

**OpenAI Realtime** is an independent paid voice conversation. Set `OPENAI_API_KEY` for the Talking process and restart it. Use **Connect microphone to OpenAI** to start a WebRTC session. The microphone streams directly to OpenAI. Desktop captions and planner context are separate. Playback is local by default. To route replies to a cable, select it and check the Realtime routing option before connecting. WebView2 must expose the same named playback device and support output selection. If selection fails the session stops.

**Stop voice sharing** stops microphone forwarding, ends Realtime and restores local speech output. Ctrl+Alt+F12 also stops desktop audio capture. Closing the settings panel alone leaves sharing active.
