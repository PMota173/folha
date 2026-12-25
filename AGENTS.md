# Guide for working on folha

An EPUB reader in Rust, GTK 4 and WebKitGTK 6. It should be fast, beautiful and have nothing to spare. `README.md` says what the app does; this is how to work on it. `DECISIONS.md` says what it is, how it speaks and what is already decided: read it before proposing a feature or writing a text. Everything in the repository is in English, except the app's translations.

## Where things are

| Area | Files |
| --- | --- |
| Window, keys and switching screens | `app.rs`, `main.rs`, `window.css` |
| Home and library | `welcome.rs` (the first opening), `home.rs`, `shelf.rs`, `card.rs`, `library.rs` |
| Reading | `reader.rs` (GTK), `reader.js` (pages, selection, links), `page.css` (the text) |
| Lists, searches and sheets | `panel.rs`, `options.rs` (the settings), `quotes.rs`, `form.rs`, `confirm.rs` |
| Reading time | `log.rs` (records), `stats.rs` (interprets), `time.rs`, `poster.rs`, `report.rs` |
| Drawing | `pen.rs`, `dither.rs`, `ruler.rs`, `theme.rs` (colors), `themes.rs` (choosing them) |
| Data | `epub.rs`, `state.rs`, `settings.rs`, `notes.rs` (Markdown notes) |
| Outside the app | `article.rs` and `article.js` (web), `assistant.rs` (Claude, Codex or OpenCode) and `setup.md` (what they are told to set folha up), `dictionary.rs` |
| Texts | `lang.rs`, `words.rs` |

## Lines of work

Several people or agents can work together: each in their own branch or worktree, with small commits. The maintainer decides what goes into `master`.

- **Interface and usability:** `*.css`, `panel.rs`, `home.rs`, `shelf.rs`, `card.rs`, `quotes.rs`, `time.rs`, `poster.rs` and the keys in `reader.rs`.
- **Security:** whatever comes from outside is hostile. Start with `epub.rs` (zip and XML), the `folha://` scheme and `reader.js` (a book must not run scripts or reach the network), `article.rs` (links and `curl`), `assistant.rs` (what goes on the command line) and `notes.rs` (paths inside the notes folder).
- **Voice:** `words.rs`, `setup.md`, `README.md`, `CHANGELOG.md` and the app's page in `data/`, following `DECISIONS.md`.
- **Outreach:** how people find folha, install it and open their first book: `README.md`, the releases, the app's page in `data/` and where to tell people about it. It writes drafts and never posts: the maintainer does. No bought or traded stars and no pretending to be a reader. What it suggests for the app goes through `DECISIONS.md` like anything else.
- **Performance:** `library.rs` and `epub.rs` (opening many books), `reader.js` (`measure`, `findOffset` and `left_from` walk the whole chapter), `shelf.rs` and `dither.rs` (covers).

`app.rs`, `reader.rs`, `reader.js` and `words.rs` belong to everyone: change only the part you need and don't reformat the rest. Security and performance work doesn't change how things look; if it has to, show before and after in pictures.

## Design rules

- One ink on one paper, the theme's two colors. Instead of gray, dots (`Pen`), or opacity on secondary text.
- In the interface, `"Courier Prime", monospace`. Keep the `monospace`: it lets a person's fontconfig rules choose another font. In the book, the chosen font.
- Focus is an inverted block. The chosen option appears `[like this]`.
- What can't be undone asks first, with `confirm.rs`: it shows what would be lost, the button names the action and the focus starts on the safe one. What the same key undoes, like a bookmark, doesn't ask.
- Footers show only keys that work there. `hint` makes each key a link, and `panel::foot` makes the links press it (`App::press`), so a footer is also the buttons of its screen. Every reading key appears in `?`.
- The ruler is the book to scale, and a table of contents' dots tie the name to the number.
- In the code and in hints, moving is always with arrows. `panel::arrow` and `hint` turn them into h, j, k and l for who chose vim: don't match those letters anywhere else.
- Everything works from the keyboard and with the mouse, and each screen says what can be done in it, in half and quarter tiles, in light and dark themes.
- Nothing blocks the interface: heavy work goes in `gio::spawn_blocking`, as in `shelf::load_cover`.

## Code rules

- The smallest change that solves it. No new dependency for a few lines.
- Short comments, only the why. A known limit: `shortcut: <limit>, <when to change it>`.
- Every visible text goes through `tr` or `t!` and gets an `[en, pt, es]` row in `words.rs`. A new file that uses `tr` goes in `SOURCES`, in `lang.rs`. The tests enforce both.
- A position in a book is the offset in the chapter's text, never the page number. Don't change how `units()` counts: saved bookmarks and highlights depend on it.
- `state.json` and `reading.jsonl` are the user's reading. A new format has to open the old one.
- GTK doesn't accept size changes during allocation: use `connect_resized` with `glib::idle_add_local_once`.

## Checking

```
cargo test
cargo clippy          # GitHub refuses warnings
tools/shots.sh name 1600x900 - k:Return s:2 k:f s:.5 p:notes
```

`tools/shots.sh` opens the app in an invisible screen, with a copy of the books and the state, presses keys, clicks and takes pictures into `target/shots/`. The real app isn't touched. Run it without arguments to see the steps; several can run at once. It draws in software, so it can't measure smoothness.

`tools/flatpak.sh` builds the Flatpak. In there, folha reaches only the folders in `io.github.pmota173.folha.yml` and the ones the reader picks in a dialog: writing anywhere else seems to work and is lost, so ask `state::vanishes` first.

`site.yml` publishes the page and, with `tools/flatpak_repo.sh`, the repository that Flatpak updates from, made with the `folha.flatpak` of the latest release and signed with the secret `FLATPAK_KEY`. A release has to have that file when it is published. Never change the key: who already has folha would stop getting updates.

`packaging/PKGBUILD` builds the package for Arch and Omarchy from a published tag. For a release, change `pkgver` and `sha256sums`, run `makepkg` in a clean Arch and attach the result as `folha-x86_64.pkg.tar.zst`, the name the README downloads. The release page starts with what folha is and how to install it, for who just arrived, and then says what changed.

`tools/sample_reader.py` makes up a reader in `target/reader`; with `FOLHA_PROFILE=target/reader`, the pictures don't show anyone's real reading. Always use it when a picture will leave the computer.

`wtype -k` ignores capitals: for `J`, use `t:J`.
