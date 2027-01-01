<div align="center">

<img src="data/io.github.pmota173.folha.svg" width="96" alt="">

# folha

**A bookshelf for your Linux desktop.**<br>
folha is an EPUB reader with the look of an e-ink screen. Use it with the keyboard or the mouse.

![Rust](https://img.shields.io/badge/Rust-2024-222?logo=rust&logoColor=white)
![GTK](https://img.shields.io/badge/GTK-4.18+-222?logo=gtk&logoColor=white)
![Linux](https://img.shields.io/badge/for-Linux-222?logo=linux&logoColor=white)

[Website](https://pmota173.github.io/folha/) · [Features](#features) · [Install](#install) · [Keys](#keys) · [Your data](#your-data) · [Contributing](#contributing)

<img src="docs/demo.gif" alt="Opening a book from the shelf, highlighting a sentence with the mouse, looking at the contents, trying a font in the settings and changing the theme">

</div>

folha borrows its look from the firmware people write for small e-ink readers, like CrossPoint and CrossInk. Shades of gray become patterns of dots, on the covers as well as in the interface.

The home screen is a shelf with your books on it. Longer books have thicker spines, and a ribbon shows how far you have read. <kbd>enter</kbd> opens the book on the page where you stopped.

## Features

### Themes

Press <kbd>a</kbd> and then <kbd>enter</kbd> to choose one of the 13 themes. The default follows your Omarchy theme or, on other desktops, light and dark mode. Pictures inside the books are redrawn in the theme's colors too, unless you set them to stay in color.

<img src="docs/themes.png" alt="The same shelf in six themes, dark and light">

For a theme of your own, put two colors in `~/.config/folha/theme.toml`:

```toml
background = "#203020"
foreground = "#ffe0a0"
```

### Table of contents

Press <kbd>t</kbd> while reading. Each chapter has a row of squares, one per page, filled in as you read. Very long chapters use one square for a few pages. <kbd>enter</kbd> jumps to the selected chapter.

<img src="docs/contents.png" alt="A table of contents with one square per page, filled in up to where the reader is">

### Reading time

Press <kbd>s</kbd> on the home screen to see the hours you read on each day, your words per minute and the time spent on each book. While reading, the same key shows only the open book. folha also uses your pace to estimate the minutes left in a chapter.

<img src="docs/time.png" alt="A calendar of reading sessions by day and hour">

From there, <kbd>r</kbd> opens a review of the month or year, and <kbd>g</kbd> saves it as a PNG.

<img src="docs/review.png" alt="A month of reading as a printed poster">

### Highlights and notes

Drag over a passage, or press <kbd>v</kbd> to select a sentence. What you can do with it shows beside the mouse, or in the bar below when you use the keys: <kbd>enter</kbd> highlights, <kbd>n</kbd> writes a note and <kbd>y</kbd> copies. On the home screen, <kbd>d</kbd> lists the highlights from all your books. There, <kbd>y</kbd> copies them as Markdown and <kbd>o</kbd> adds them to the book's note in your Obsidian vault, or in any other folder of Markdown files.

<img src="docs/highlights.png" alt="Highlights from several books, one with a note in the margin">

### Other features

- Search in the library and inside a book
- The library by title, recently added, recently read or shuffled
- Footnotes that open below the page
- One page or two side by side
- Font, size, margin and line spacing settings
- Chapter summaries, with your own questions if you want them
- Web articles saved as EPUB
- Offline dictionaries from English to Portuguese, Spanish, French, German and Italian
- [Explanations and translations](docs/claude.png) of a passage by Claude Code, Codex or OpenCode, in any language you ask for
- Interface in English, Portuguese and Spanish

## Install

### Arch and Omarchy

On an up-to-date system:

```sh
curl -LO https://github.com/PMota173/folha/releases/latest/download/folha-x86_64.pkg.tar.zst
sudo pacman -U folha-x86_64.pkg.tar.zst
```

It doesn't update by itself: to update, download the new file and install it again. If you had built folha from the source, delete `~/.local/bin/folha` and `~/.local/share/applications/io.github.pmota173.folha.desktop`, or the old one keeps opening. On Omarchy, also delete `~/.config/omarchy/icons/{papercraft,arcade}/io.github.pmota173.folha.svg.tpl` and `~/.local/share/icons/hicolor/192x192/apps/io.github.pmota173.folha.png`.

### Flatpak

This works on any distribution with [Flatpak](https://flatpak.org/setup/), including Ubuntu 24.04, Linux Mint 22 and Debian 12:

```sh
flatpak install --user https://pmota173.github.io/folha/folha.flatpakref
```

`flatpak update` brings the new versions. folha is small, but the first time Flatpak also downloads the GNOME libraries it needs, several hundred MB, unless another app already brought them.

It is the whole app except for the AI, which can't be reached from inside a Flatpak. A book you open from the file manager stays on the shelf only until you close folha, so drag it into the window if you want to keep it.

If you installed it from the `folha.flatpak` file, it doesn't update. Remove it first and then install it as above. Your reading and settings stay:

```sh
flatpak uninstall --user io.github.pmota173.folha
```

### From the source

You need GTK 4.18 or newer, WebKitGTK 6 and Rust 1.92 or newer. First, the packages of your system:

```sh
# Arch, Omarchy, Manjaro
sudo pacman -S --needed git pkgconf rust gtk4 webkitgtk-6.0

# Fedora 43 or newer
sudo dnf install git cargo gtk4-devel webkitgtk6.0-devel

# Debian 13, Ubuntu 25.10 or newer. Their Rust may be too old: get it from https://rustup.rs
sudo apt install git curl build-essential libgtk-4-dev libwebkitgtk-6.0-dev
```

Ubuntu 24.04, Linux Mint 22 and Debian 12 have an older GTK, so folha doesn't build there. Use the Flatpak.

Then build and install folha:

```sh
git clone https://github.com/PMota173/folha.git
cd folha
./install.sh
```

This installs folha under `~/.local`, for your user only, and adds it to the app launcher. If the terminal doesn't find the `folha` command, add `~/.local/bin` to your `PATH`.

### First steps

Drag `.epub` files into the window, or put them in `~/Books`. Subfolders become sections in the library. You can choose another folder in the settings (<kbd>a</kbd>), and also the one for your Markdown notes.

If you have Claude Code, Codex or OpenCode, "Set up" in the settings opens it in a terminal to set folha up with you. It uses `folha config`, which you can use too:

```sh
folha config              # lists the settings and their options
folha config theme Nord   # the open window changes at once
```

<details>
<summary>Optional dependencies</summary>

| For | You need |
| --- | --- |
| Saving web articles (<kbd>n</kbd>), downloading dictionaries and the free classic | `curl` |
| Explaining and translating passages | [Claude Code](https://claude.com/claude-code), [Codex](https://developers.openai.com/codex/cli) or [OpenCode](https://opencode.ai), signed in |

</details>

## Keys

Every screen shows its keys at the bottom, and you can click them too. While reading, <kbd>?</kbd> lists all of them. The main ones:

| Key | What it does |
| --- | --- |
| <kbd>→</kbd> <kbd>←</kbd> | next and previous page |
| <kbd>shift</kbd> <kbd>→</kbd> <kbd>←</kbd> | next and previous chapter |
| <kbd>0</kbd> to <kbd>9</kbd> | jump to a tenth of the book; <kbd>backspace</kbd> goes back |
| <kbd>t</kbd> | contents |
| <kbd>/</kbd> | search: the library at home, the book while reading |
| <kbd>v</kbd> then <kbd>enter</kbd> | pick a passage and highlight it; <kbd>n</kbd> adds a note |
| <kbd>f</kbd> | notes and links on the page |
| <kbd>w</kbd> | dictionary |
| <kbd>r</kbd> | summary of the chapter |
| <kbd>s</kbd> | reading time |
| <kbd>a</kbd> | settings |
| <kbd>tab</kbd> | another order for the library; while reading, the bar of keys if you hid it in the settings |
| <kbd>z</kbd> | hide or show the footer |
| <kbd>esc</kbd> | back home |

If you are used to vim, turn on "Vim mode" in the settings. Then <kbd>h</kbd> <kbd>j</kbd> <kbd>k</kbd> <kbd>l</kbd> work as arrows too, and the screens show them.

With the mouse, click the margins to turn the page, a footnote number to open the note, or double-click a word to look it up.

## Your data

folha keeps its files in `~/.local/state/folha`:

- `state.json` has your positions, bookmarks, highlights and settings. Back this one up.
- `reading.jsonl` has the time spent on each page, one line per visit.

There is no account and no telemetry. folha goes online only when you save an article, download a dictionary, ask an AI about a passage or, the first time you open it, ask for a free classic from Project Gutenberg. The AI you chose gets the passage, some of the text around it and the book's title. Books can't run scripts or load anything from the network.

## Contributing

The app is Rust and GTK, with some JavaScript for the pages. [`CONTRIBUTING.md`](CONTRIBUTING.md) explains how to report a problem, build folha and test a change.

## Support

folha is free. If you read with it and want to help me spend more time on it, you can [sponsor it on GitHub](https://github.com/sponsors/PMota173).

## Credits

- Inspired by [CrossPoint](https://github.com/crosspoint-reader/crosspoint-reader), a firmware for small e-ink readers.
- Articles are extracted with Mozilla's [Readability](https://github.com/mozilla/readability) (Apache 2.0).
- The dictionaries join [WikDict](https://www.wikdict.com) and [Wiktionary](https://www.wiktionary.org), under [CC BY-SA](data/dictionary/README.md).
- [Courier Prime](https://quoteunquoteapps.com/courierprime/) is by Alan Dague-Greene (OFL).
- The books in the pictures are in the public domain, from [Project Gutenberg](https://www.gutenberg.org). The reading history in them is invented.

## License

[GPL 3](LICENSE).
