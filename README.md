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

folha is inspired by the firmware people write for small e-ink readers, like CrossPoint and CrossInk. Everything has a key, and everything is drawn in the two main colors of your theme, with dotted patterns where other apps use gray.

Your books stand on a shelf. The longer a book is, the thicker its spine, and a ribbon shows how far you have read. Press <kbd>enter</kbd> and you are back on the page where you stopped.

## Features

### The whole book takes your theme

Covers, diagrams and drawings are redrawn in the theme's two colors, so a dark page has no white boxes in it. If you prefer the original pictures, there is a setting for that. There are 13 themes. The automatic one follows your Omarchy theme or, on other desktops, the light or dark mode.

<img src="docs/themes.png" alt="The same shelf in six themes, dark and light">

<details>
<summary>Make your own theme</summary>

Write two colors in `~/.config/folha/theme.toml`:

```toml
background = "#203020"
foreground = "#ffe0a0"
```

To choose a theme, press <kbd>a</kbd> and then <kbd>enter</kbd>.

</details>

### Chapters drawn to scale

In the table of contents, each square is a page. You can see what you have read, what is left, and whether the next chapter fits before bed. While you read, the ruler at the bottom does the same for the whole book and estimates the minutes left in the chapter.

<img src="docs/contents.png" alt="A table of contents with one square per page, filled in up to where the reader is">

### A record of your reading

folha keeps track of when you read, for how long and how fast, and which books took the time. At the end of the month or the year, it fits on a poster you can save as an image.

<table>
<tr>
<td width="50%"><img src="docs/time.png" alt="A calendar of reading sessions by day and hour"></td>
<td width="50%"><img src="docs/review.png" alt="A month of reading as a printed poster"></td>
</tr>
</table>

### Highlights you can take with you

All your highlights are on one screen, with your notes beside them. Copy them as Markdown, or send them to a folder of notes such as an Obsidian vault, where each book gets its own file. folha only adds to a note, so you can write in it too.

<img src="docs/highlights.png" alt="Highlights from several books, one with a note in the margin">

### And also

**On the page**

- Footnotes open below the text, so you keep your place
- A wide window shows two pages side by side
- Font, size, margins and line spacing change while you look at the page

**When you want to understand more**

- An English to Portuguese dictionary that works offline
- Claude, Codex or OpenCode can [explain or translate a passage](docs/claude.png), if you have one of them
- A summary for each chapter, free or answering questions you wrote yourself

**Around the books**

- Web articles saved as books, on the same shelf
- A [library](docs/library.png) you filter by typing a title, author or folder
- An interface in English, Portuguese or Spanish, starting with your system's language

## Install

You need [Rust](https://rustup.rs), GTK 4.18+ and WebKitGTK 6. On Arch and Omarchy:

```sh
sudo pacman -S --needed rust gtk4 webkitgtk-6.0
git clone https://github.com/PMota173/folha.git
cd folha
./install.sh
```

This installs folha under `~/.local`, for your user only, and adds it to the app launcher.

Drag `.epub` files into the window, or put them in `~/Books`. Subfolders become sections in the library. You can choose another folder in the settings (<kbd>a</kbd>), and also the one for your Markdown notes.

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
