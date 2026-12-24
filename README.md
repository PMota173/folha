<div align="center">

<img src="data/dev.pmota.folha.svg" width="96" alt="">

# folha

**A quiet, keyboard-driven EPUB reader for Linux.**<br>
One ink on one paper, in the colors of your [Omarchy](https://omarchy.org) theme.

![Rust](https://img.shields.io/badge/Rust-2024-222?logo=rust&logoColor=white)
![GTK](https://img.shields.io/badge/GTK-4.18+-222?logo=gtk&logoColor=white)
![Linux](https://img.shields.io/badge/for-Linux-222?logo=linux&logoColor=white)

[Features](#features) · [Install](#install) · [Keys](#keys) · [Your data](#your-data) · [Contributing](#contributing)

<img src="docs/demo.gif" alt="Turning a book on the shelf, reading it, and going through its contents, highlights and keys">

</div>

## Why

Most readers are a library manager with a page inside. folha is a shelf and a book. It borrows the calm of e-ink firmware: two colors, dots instead of gray, and every action one key away.

Books on the shelf are as thick as they are long, and a ribbon hangs down to where you stopped. The bar under a book is the book itself, to scale, chapter by chapter.

## Follows your theme

Switch your Omarchy theme and folha follows: the interface, the page, the covers, even the figures inside the books. Anywhere else, it uses the colors of Tokyo Night.

<img src="docs/themes.png" alt="The same shelf in six themes, dark and light">

## Features

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/reading.png" alt="A page of Walden with a highlighted passage">
<h3>Just the page</h3>
Choose the type, size, margins and line spacing with the page in sight. <kbd>z</kbd> hides everything but the text.
</td>
<td width="50%" valign="top">
<img src="docs/contents.png" alt="A table of contents with one square per page">
<h3>Contents you can measure</h3>
One square per page, so you know what a chapter asks of you before you start it.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/library.png" alt="The library with each book's length and progress">
<h3>A library that filters as you type</h3>
Folders become shelves. Each bar shows how long a book is and how far you are.
</td>
<td valign="top">
<img src="docs/highlights.png" alt="Highlights with notes in the margin">
<h3>Highlights with notes in the margin</h3>
Every passage in full, placed where it lives in the book. Copy them as Markdown or send them to Obsidian.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/time.png" alt="A calendar of reading sessions by day and hour">
<h3>Where the time went</h3>
Each session at its day and hour, your pace, and how long is left in the chapter.
</td>
<td valign="top">
<img src="docs/review.png" alt="A month of reading as a printed poster">
<h3>Your month on a poster</h3>
A month or a year of reading on one printed page, saved as a picture with <kbd>g</kbd>.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/figure.png" alt="A pen drawing in Jane Eyre, drawn in the theme's ink">
<h3>Figures in ink</h3>
Drawings take the theme's ink instead of a white box on a dark page. One setting brings the original colors back.
</td>
<td valign="top">
<img src="docs/claude.png" alt="An explanation of a passage below the page">
<h3>Ask about a passage</h3>
Pick a passage and have Claude explain it, translate it or show it in code, without leaving the page. Optional.
</td>
</tr>
</table>

**And also:** footnotes that open below the page, two pages side by side in a wide window, web articles saved as books, an offline English–Portuguese dictionary, summaries in your own words at the end of a chapter, and an interface in English, Portuguese and Spanish.

## Install

You need [Rust](https://rustup.rs), GTK 4.18+ and WebKitGTK 6. On Arch and Omarchy:

```sh
sudo pacman -S --needed rust gtk4 webkitgtk-6.0
git clone https://github.com/PMota173/folha.git
cd folha
./install.sh
```

It installs for your user only, under `~/.local`, and shows up in the app launcher.

Put your `.epub` files in `~/Books`, open **folha** and press <kbd>enter</kbd>. Each subfolder becomes a shelf.

<details>
<summary>Optional extras</summary>

| For | You need |
| --- | --- |
| Saving web articles (<kbd>n</kbd>) | `curl` |
| Explaining and translating passages | the `claude` command from [Claude Code](https://claude.com/claude-code), signed in |
| Sending highlights and summaries to your notes | an [Obsidian](https://obsidian.md) vault; folha uses the one you opened last |

</details>

## Keys

<kbd>?</kbd> while reading shows them all. These are enough to start:

| Key | What it does |
| --- | --- |
| <kbd>j</kbd> <kbd>k</kbd> | next and previous page |
| <kbd>J</kbd> <kbd>K</kbd> | next and previous chapter |
| <kbd>0</kbd> – <kbd>9</kbd> | jump to a tenth of the book; <kbd>backspace</kbd> goes back |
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

The mouse works too: click the margins to turn the page and a note's number to open it.

## Your data

Everything stays in `~/.local/state/folha`:

- `state.json` has your positions, bookmarks, highlights and settings. This is the file to back up.
- `reading.jsonl` has the time spent on each page, one line per visit.

There is no account and no telemetry. folha only goes online when you ask: to save an article, or to send Claude a passage, which goes with some of the text around it and the book's title. The books themselves can't run scripts or reach the network.

## Contributing

Rust and GTK for the app, a little JavaScript inside the page. [`AGENTS.md`](AGENTS.md) has the map of the code, the design rules and how to check a change, for people and for coding agents.

```sh
cargo run --release
cargo test
```

To see a change without touching your own library, make up a reader and photograph the app on an invisible screen. Every picture above was made this way:

```sh
tools/sample_reader.py
FOLHA_PROFILE=target/reader tools/shots.sh home 1280x800 retro-82 p:1
```

## Credits

- Inspired by [CrossPoint](https://github.com/crosspoint-reader/crosspoint-reader), a firmware for small e-ink readers.
- Articles are extracted with Mozilla's [Readability](https://github.com/mozilla/readability) (Apache 2.0).
- The dictionary joins [FreeDict](https://freedict.org) and [Wiktionary](https://www.wiktionary.org); see [its licenses](data/dictionary/README.md).
- [Courier Prime](https://quoteunquoteapps.com/courierprime/) is by Alan Dague-Greene (OFL).
- The books in the pictures are in the public domain, from [Project Gutenberg](https://www.gutenberg.org). The reader is made up.
