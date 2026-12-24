# folha

An EPUB reader for Linux: simple, in a single tone, with the colors of your Omarchy theme.

- **Language:** it starts in English; Portuguese and Spanish are in the settings (`a`). The texts are in `src/words.rs`.
- **Install:** `./install.sh` (needs Rust, GTK 4.18+ and WebKitGTK 6)
- **Books:** put your `.epub` files in `~/Books`. Each subfolder becomes a shelf.
- **Articles:** on the home screen, `n` saves the article behind a link to the `Artigos` shelf (needs `curl`).
- **Home:** the shelf. A book is as thick as it is long, and its ribbon hangs down to where you stopped; books in outline are the ones on your reading path that you don't have yet. Below are the drawers: `/` library, `d` highlights, `s` time, `n` article and `a` settings.
- **Library:** `/` lists everything by shelf and filters as you type; in a wide window, the card beside it shows the book's cover, chapter ruler, time and highlights.
- **Contents:** `t` while reading shows every chapter with one square per page; `l` opens its sections.
- **Moving around:** `J` and `K` change chapter, `0` to `9` go to a tenth of the book and `backspace` undoes the jump. A click in the margin turns the page.
- **Notes:** clicking a note's number opens it below, without leaving the page; `f` lists the notes and links on the page.
- **Settings:** `a` changes the type and the margins with a sample of the page in sight. A wide window can show two pages side by side.
- **Figures:** drawn in the theme's ink; the settings bring the original colors back.
- **Clean page:** `z` hides the ruler and the footer.
- **Keys:** `?` while reading shows them all.
- **Summary:** at the end of a chapter you read, three sentences of your own (idea, trade-off and where you have seen it before). `r` opens it at any time.
- **Obsidian:** summaries and highlights go to the book's note in `Leituras/`, in the vault you opened last; articles go under "Lidos" in `Trilha.md`. What was already written stays as it was.
- **Time:** `s` shows when you read, your pace and which books it went to; there, `r` opens the review of the month or year, and `g` saves it as a picture.
- **Dictionary:** `w`, or a double click on a word. English to Portuguese, offline.
- **Claude:** after `v`, `e` explains, `t` translates and `c` gives an example. It uses the `claude` command, with your account.
- **Highlights:** `v` picks a passage, `enter` highlights it, `n` highlights it with a note. In `d`, each passage appears with its note in the margin and its place in the book; `y` copies the book's highlights as Markdown.

Positions, bookmarks, highlights and settings are in `~/.local/state/folha/state.json`. That is the file to back up.

The time spent on each page is in `reading.jsonl`, in the same folder. None of this leaves the computer. Only a passage you send to Claude does, with some of the text around it and the book's title.

Articles are extracted with Mozilla's [Readability](https://github.com/mozilla/readability) (Apache 2.0). The dictionary joins FreeDict and Wiktionary; see `data/dictionary/README.md`.

To work on the code, see `AGENTS.md`.
