<div align="center">

<img src="data/dev.pmota.folha.svg" width="96" alt="">

# folha

**An EPUB reader for Linux that you drive from the keyboard.**<br>
It uses two colors. Pick one of 13 themes, make your own, or let it follow the system.

![Rust](https://img.shields.io/badge/Rust-2024-222?logo=rust&logoColor=white)
![GTK](https://img.shields.io/badge/GTK-4.18+-222?logo=gtk&logoColor=white)
![Linux](https://img.shields.io/badge/for-Linux-222?logo=linux&logoColor=white)

[Features](#features) · [Install](#install) · [Keys](#keys) · [Your data](#your-data) · [Contributing](#contributing)

<img src="docs/demo.gif" alt="Turning a book on the shelf, reading it, and going through its contents, highlights and keys">

</div>

## What it is

folha is inspired by the firmware people write for small e-ink readers, like CrossPoint and CrossInk. It uses only the two main colors of your theme, dotted patterns where other apps use gray, and a key for everything.

Your books stand on a shelf. The longer a book is, the thicker its spine, and a ribbon shows how far you have read. Press <kbd>enter</kbd> and you are back on the page where you stopped.

## Themes

Press `a` and then `enter` to see the themes. Covers and the pictures inside the books take the theme's colors too. The automatic one follows your Omarchy theme or, on other desktops, the light or dark mode. For your own, write two colors in `~/.config/folha/theme.toml`:

```toml
background = "#203020"
foreground = "#ffe0a0"
```

<img src="docs/themes.png" alt="The same shelf in six themes, dark and light">

## Features

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/reading.png" alt="A page of Walden with a highlighted passage">
<h3>Reading</h3>
Pick the font, size, margins and line spacing while looking at the page. <kbd>z</kbd> hides the footer if you want only the text.
</td>
<td width="50%" valign="top">
<img src="docs/contents.png" alt="A table of contents with one square per page">
<h3>Contents and progress</h3>
See what you have read, what is left, and which chapters are long. Press <kbd>enter</kbd> to jump to one.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/library.png" alt="The library with each book's length and progress">
<h3>Library</h3>
Type to filter by title, author or folder. Each book shows its length and how far you got.
</td>
<td valign="top">
<img src="docs/highlights.png" alt="Highlights with notes in the margin">
<h3>Highlights and notes</h3>
All your highlights in one place, with your notes beside them. Copy them as Markdown or save them in a notes folder, such as an Obsidian vault.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/time.png" alt="A calendar of reading sessions by day and hour">
<h3>Reading time</h3>
When you read, for how long, how fast, and which books took the time. It also estimates how much is left in the chapter.
</td>
<td valign="top">
<img src="docs/review.png" alt="A month of reading as a printed poster">
<h3>Monthly and yearly review</h3>
Your month or year of reading on one page. <kbd>g</kbd> saves it as an image.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/figure.png" alt="A pen drawing in Jane Eyre, drawn in the theme's ink">
<h3>Pictures</h3>
Diagrams and drawings are redrawn in the theme colors, so a dark page has no white boxes. You can switch back to the original colors in the settings.
</td>
<td valign="top">
<img src="docs/claude.png" alt="An explanation of a passage below the page">
<h3>Explanations</h3>
Select a passage and ask Claude, Codex or OpenCode to explain it, translate it or give an example. Without any of them installed, the keys are not there.
</td>
</tr>
</table>

Other things it does:

- Opens footnotes below the page, so you don't lose your place
- Shows two pages side by side in a wide window
- Saves web articles as books
- Looks English words up offline, in Portuguese, Spanish, French, German or Italian. You download only the dictionaries you want, 1 to 3 MB each
- Keeps a summary of each chapter, free or answering questions you write yourself, and can ask for one when you finish
- Speaks English, Portuguese and Spanish

## Install

You need [Rust](https://rustup.rs), GTK 4.18+ and WebKitGTK 6. On Arch and Omarchy:

```sh
sudo pacman -S --needed rust gtk4 webkitgtk-6.0
git clone https://github.com/PMota173/folha.git
cd folha
./install.sh
```

This installs folha under `~/.local`, for your user only, and adds it to the app launcher.

Drag `.epub` files into the window, or put them in `~/Books`. Subfolders become sections in the library. You can choose another folder in the settings (`a`).

Highlights and summaries can also go to a folder of Markdown notes, one for each book. Choose it in the same place. folha only adds to a note, so you can write in them too.

If you have Claude Code, Codex or OpenCode, the last row of the settings opens it in a terminal to set folha up with you. It uses `folha config`, which you can use too:

```sh
folha config              # lists the settings and their options
folha config theme Nord   # the open window changes at once
```

<details>
<summary>Optional dependencies</summary>

| For | You need |
| --- | --- |
| Saving web articles (<kbd>n</kbd>) | `curl` |
| Explaining and translating passages | [Claude Code](https://claude.com/claude-code), [Codex](https://developers.openai.com/codex/cli) or [OpenCode](https://opencode.ai), signed in |

</details>

## Keys

Press <kbd>?</kbd> while reading to see all of them. The main ones:

| Key | What it does |
| --- | --- |
| <kbd>j</kbd> <kbd>k</kbd> | next and previous page |
| <kbd>J</kbd> <kbd>K</kbd> | next and previous chapter |
| <kbd>0</kbd> to <kbd>9</kbd> | jump to a tenth of the book; <kbd>backspace</kbd> goes back |
| <kbd>t</kbd> | contents |
| <kbd>/</kbd> | search: the library at home, the book while reading |
| <kbd>v</kbd> then <kbd>enter</kbd> | pick a passage and highlight it; <kbd>n</kbd> adds a note |
| <kbd>f</kbd> | notes and links on the page |
| <kbd>w</kbd> | dictionary |
| <kbd>r</kbd> | summary of the chapter |
| <kbd>s</kbd> | reading time |
| <kbd>a</kbd> | settings |
| <kbd>z</kbd> | hide or show the footer |
| <kbd>esc</kbd> | back home |

You can also use the mouse: click the margins to turn the page, or a footnote number to open the note.

## Your data

folha keeps its files in `~/.local/state/folha`:

- `state.json` has your positions, bookmarks, highlights and settings. Back this one up.
- `reading.jsonl` has the time spent on each page, one line per visit.

There is no account and no telemetry. folha goes online only when you save an article, download a dictionary or ask an AI about a passage. The AI you chose gets the passage, some of the text around it and the book's title. Books can't run scripts or load anything from the network.

## Contributing

The app is Rust and GTK, with some JavaScript for the pages. Read [`AGENTS.md`](AGENTS.md) first: it explains where things are, the design rules and how to test a change. It works for people and for coding agents.

```sh
cargo run --release
cargo test
```

You can take screenshots without touching your own library. This downloads a few public-domain books, invents some reading history and runs the app on a hidden screen (it needs `sway`, `grim` and `wtype`):

```sh
tools/sample_reader.py
FOLHA_PROFILE=target/reader tools/shots.sh home 1280x800 retro-82 p:1
```

## Credits

- Inspired by [CrossPoint](https://github.com/crosspoint-reader/crosspoint-reader), a firmware for small e-ink readers.
- Articles are extracted with Mozilla's [Readability](https://github.com/mozilla/readability) (Apache 2.0).
- The dictionaries join [WikDict](https://www.wikdict.com) and [Wiktionary](https://www.wiktionary.org), under [CC BY-SA](data/dictionary/README.md).
- [Courier Prime](https://quoteunquoteapps.com/courierprime/) is by Alan Dague-Greene (OFL).
- The books in the pictures are in the public domain, from [Project Gutenberg](https://www.gutenberg.org). The reading history in them is invented.
