[← Talking](../README.md)

# Themes

A theme changes how all of Talking looks: the main window, answers and questions over the desktop, drawings on the screen, the virtual pointer, the orb, icons, model coins and sounds. It is a folder with a few text files. You do not need to build the app.

![Three themes: Daylight, Terminal and Ember](images/themes.jpg)

## Choosing a theme

Open **Settings** and pick one under **Look**. It is shown at once and stays after you press Save. **Install .zip** adds a theme from an archive.

If a theme makes the window unusable, press **Ctrl + Alt + T** in it. The standard look comes back and is saved.

## Asking the agent

Say or type what you want: "Make a theme like a night city in the rain", "Make the background warmer and the buttons square", "Put the standard look back". Talking writes the files itself, puts the theme on at once, reads what is wrong with it and corrects that. It can take your picture by its full path or an https link.

A theme made this way is an ordinary folder in `%LOCALAPPDATA%\Talking\themes`, so you can go on by hand. When the agent changes your theme, the last version of its three files stays in the folder `previous` inside it. Bundled themes are never changed: the agent works on a copy.

## Making your own

1. In Settings press **New theme**. Talking creates a folder in `%LOCALAPPDATA%\Talking\themes` and opens it.
2. Press Save, so the theme stays on.
3. Edit the files in any editor. Every time you save one, all windows change at once.

Mistakes, such as an unknown name, a missing file or a line of the shader that does not compile, are shown under Look in Settings and in the journal. The rest of the theme still works.

The project has three examples in [`themes`](../themes):

| Theme                               | What it shows                                        |
| ----------------------------------- | ---------------------------------------------------- |
| [Ember](../themes/ember/theme.json) | Three colours, and everything else follows from them |
| [Daylight](../themes/daylight)      | Printed paper: ink lines, hard shadows, its own orb  |
| [Terminal](../themes/terminal)      | Its own font, corners, icon, styles and shader       |

## Files

```text
my-theme/
  theme.json    values, required
  theme.css     any CSS, optional
  orb.glsl      your own orb, optional
  img/…         pictures, fonts and videos, optional
```

The name of the folder is the id of the theme: small Latin letters, digits, `-` and `_`, up to 40 characters. A theme can take up to 24 MB. Pictures can be svg, png, jpg, webp, gif or avif, fonts woff2, woff, ttf or otf, videos webm or mp4, sounds ogg, mp3 or wav. Other files are skipped.

To share a theme, pack its folder into a .zip.

## theme.json

Everything except `name` can be left out.

```json
{
  "name": "Night train",
  "author": "You",
  "colors": { "bg": "#0d1117", "fg": "#e6edf3", "accent": "#58a6ff" },
  "style": { "font": "\"Segoe UI\", sans-serif", "button-radius": 8 },
  "orb": {
    "colors": ["#4060ff", "#3ab8ff", "#d982ff", "#eee6ff"],
    "speed": 0.7
  },
  "icons": { "mic": "img/mic.svg" },
  "coins": [["#fff1cc", "#d3a13b", "#46300c"]]
}
```

### colors and style

Both hold values from the tables below. The split is only for your convenience. A value is anything CSS accepts for that place, and a plain number means pixels.

Start with the base colours. The parts of the window follow them, so three colours are enough for a whole theme. A part that you set yourself does not follow.

**Base**

| Name       | What it is                          |
| ---------- | ----------------------------------- |
| `bg`       | Background                          |
| `panel`    | Panels and answers over the desktop |
| `soft`     | Fields and buttons                  |
| `soft-2`   | The same under the mouse            |
| `line`     | Thin lines                          |
| `fg`       | Text                                |
| `muted`    | Less important text                 |
| `ink`      | The main button                     |
| `ink-text` | Text on it                          |
| `accent`   | Accent                              |
| `good`     | Success                             |
| `bad`      | Errors                              |
| `warn`     | Warnings                            |
| `scheme`   | `dark` or `light`                   |
| `font`     | Font                                |
| `mono`     | Font of code                        |

**Main window**

| Name                    | What it is                         |
| ----------------------- | ---------------------------------- |
| `window`                | Background of the main window      |
| `backdrop`              | Glow over it                       |
| `top`                   | The top bar                        |
| `top-fg`                | Its text                           |
| `top-icon`              | The icon of New session            |
| `nav-line`              | Border of the environment switch   |
| `nav`                   | Its background                     |
| `tab-fg`                | Text of the chosen environment     |
| `tab`                   | Its background                     |
| `tab-line`              | Its outline                        |
| `tab-icon`              | Its icon                           |
| `frame`                 | Minimize, maximize and close       |
| `close`                 | Close under the mouse              |
| `close-fg`              | Its cross                          |
| `option`                | Items of open lists                |
| `ink-hover`             | The main button under the mouse    |
| `switch-off`            | A switch that is off               |
| `knob`                  | Its knob                           |
| `switch`                | A switch that is on                |
| `switch-warn`           | No confirmations that is on        |
| `orb`                   | The orb when WebGL does not work   |
| `orb-shadow`            | Its glow                           |
| `caption`               | The large caption                  |
| `subtitle`              | The line below it                  |
| `composer-line`         | Border of the command field        |
| `composer`              | The command field                  |
| `composer-shadow`       | Its shadow                         |
| `composer-focus`        | Its border while you type          |
| `composer-focus-shadow` | Its shadow while you type          |
| `caret`                 | The text cursor                    |
| `record-fg`             | Icon of the microphone             |
| `record`                | Its button                         |
| `record-hover`          | The same under the mouse           |
| `record-live`           | The button while recording         |
| `record-live-fg`        | Its icon while recording           |
| `send`                  | The Run button                     |
| `send-fg`               | Its text                           |
| `send-hover`            | The same under the mouse           |
| `chips`                 | Text below the command field       |
| `card`                  | The latest result                  |
| `hint`                  | The line at the bottom             |
| `drawer`                | The journal                        |
| `drawer-shadow`         | Its shadow                         |
| `scrollbar`             | Scrollbars                         |
| `dock`                  | The bar with Pause and Stop        |
| `dock-fg`               | Its text                           |
| `dock-line`             | Its border                         |
| `dock-shadow`           | Its shadow                         |
| `dock-hover`            | Its buttons under the mouse        |
| `dock-muted`            | Its status                         |
| `pulse`                 | The dot while working              |
| `pulse-paused`          | The dot while paused               |
| `dialog`                | Settings and questions             |
| `dialog-shadow`         | Their shadow                       |
| `shade`                 | What covers the window behind them |

**Sizes of text**

| Name            | What it is            |
| --------------- | --------------------- |
| `choice-size`   | Buttons of a question |
| `question-size` | Text of a question    |
| `answer-size`   | Text over the desktop |

**Corners**

| Name              | What it is                          |
| ----------------- | ----------------------------------- |
| `button-radius`   | Buttons                             |
| `field-radius`    | Fields                              |
| `composer-radius` | The command field                   |
| `card-radius`     | The latest result                   |
| `panel-radius`    | Settings, questions and the journal |
| `nav-radius`      | The environment switch              |
| `dock-radius`     | The bar with Pause and Stop         |

**Drawings and the pointer**

| Name               | What it is           |
| ------------------ | -------------------- |
| `mark-violet`      | Violet drawings      |
| `mark-red`         | Red drawings         |
| `mark-green`       | Green drawings       |
| `mark-yellow`      | Yellow drawings      |
| `mark-label`       | Background of labels |
| `mark-fg`          | Text of labels       |
| `pointer`          | The Talking pointer  |
| `pointer-label`    | Its label            |
| `pointer-label-fg` | Text of the label    |

The standard values are in [`tokens.css`](../native/ui/tokens.css).

For a light theme set `"scheme": "light"`. It switches scrollbars and lists of Windows, and makes the shadows softer.

The agent names the colours of drawings in its answers: "the red box". Keep `mark-red` red.

### orb

| Name     | Meaning                                                                            |
| -------- | ---------------------------------------------------------------------------------- |
| `colors` | Four colours of light in the glass. Without them the orb takes the hue of `accent` |
| `core`   | The dark colour inside                                                             |
| `speed`  | How fast it moves, 1 is usual, 0 stops it                                          |
| `vapor`  | `false` turns off the mist in which the words appear                               |
| `image`  | A picture or a video in place of the orb                                           |
| `hidden` | `true` leaves the place empty                                                      |

### icons

The name is that of a [Lucide](https://lucide.dev/icons) icon, the value is your file. An svg is painted in the colour of the text, other pictures are shown as they are. Talking uses `box`, `chevron-down`, `copy`, `list`, `mic`, `minus`, `monitor`, `panels-top-left`, `pause`, `pencil`, `play`, `plug`, `qr-code`, `refresh-cw`, `settings`, `sliders-horizontal`, `square`, `square-pen`, `trash-2` and `x`.

### coins

A list of metals for the coins of models. Each is three colours: light, middle and dark.

### sounds

A file of yours in place of a standard sound, or `false` for silence. Files can be ogg, mp3 or wav. How loud they are is up to the user, in Settings.

```json
"sounds": { "done": "bell.ogg", "chip": false }
```

| Name                           | When                                                    |
| ------------------------------ | ------------------------------------------------------- |
| `launch`                       | The window appears. The animation lasts 2.8 seconds     |
| `run`, `done`, `error`, `stop` | A task has started, finished, failed or was stopped     |
| `ask`                          | The agent waits for permission or an answer             |
| `mode`                         | The environment is switched                             |
| `on`, `off`, `select`          | A switch is turned, a choice is made in a list          |
| `open`, `close`                | Settings and other windows inside the app               |
| `press`, `focus`               | Any other button, a field that is clicked               |
| `stack`                        | The list of models opens                                |
| `coin`, `chip`                 | A model is chosen, a coin goes by in the list of models |

## theme.css

It is applied after the standard styles and wins over them whatever the selector is, so `!important` is not needed. Files of the theme are used by name:

```css
@font-face {
  font-family: "Mine";
  src: url("img/mine.woff2");
}
html[data-window="main"] body {
  background: url("img/back.webp") center / cover;
}
html[data-mood="work"] .composer {
  border-color: var(--warn);
}
```

| Selector                      | When                                                   |
| ----------------------------- | ------------------------------------------------------ |
| `html[data-window="main"]`    | The main window                                        |
| `html[data-window="overlay"]` | Answers and questions over the desktop                 |
| `html[data-window="hints"]`   | Drawings and the pointer over the screen               |
| `html[data-mood="…"]`         | In the main window: `idle`, `listen`, `work` or `wait` |

The markup is in [`index.html`](../native/index.html), [`overlay.html`](../native/overlay.html) and [`hints.html`](../native/hints.html), and the standard styles are in [`native/ui`](../native/ui). Names of elements may change between versions, while the values above are meant to stay. Prefer values where they are enough.

## orb.glsl

A fragment shader for WebGL 2 that replaces the orb and the mist. Write `main` and your own functions. The beginning is added for you:

```glsl
uniform vec2 size, center;  // the canvas and the middle of the orb, in pixels
uniform float radius;       // of the orb, in pixels
uniform float clock;        // time, faster while the agent works
uniform float time;         // seconds that always go at the same speed
uniform float opening;      // from 0 to 1 when the window appears
uniform float flow;         // how busy the agent is, from 0 to 1
uniform float listen;       // 1 while the microphone hears you
uniform float plume;        // from 0 to 1 while the words change
uniform float headline;     // the height of the caption, in radii from the centre
uniform float day;          // 1 in a light theme, otherwise 0
uniform vec3 violet, ice, lilac, pearl, core;  // colours of the theme
out vec4 color;             // multiply the colour by the alpha yourself
```

`gl_FragCoord` counts from the bottom, and `center` from the top. This gives a point in radii of the orb:

```glsl
vec2 p = (vec2(gl_FragCoord.x, size.y - gl_FragCoord.y) - center) / radius;
```

A small shader is in [the Terminal theme](../themes/terminal/orb.glsl), and the standard one is in [`light.ts`](../native/ui/light.ts). It runs on the video card all the time while the window is open, so keep it light.

## What a theme cannot do

- **Run code or go online.** Scripts are skipped, and the page may not load anything from the network.
- **Hide a question.** The text of a confirmation and its buttons stay visible, keep their words and are at least 12 pixels high. The rules are in [`guard.css`](../native/ui/guard.css).

A theme still decides on colours and fonts, so a careless or a hostile one can make a question hard to read. Install themes from people you trust.
