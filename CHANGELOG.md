# Changelog

## Unreleased

- In some books, changing the text size only changed the margins: their text had a fixed size. Thanks to Colossse for telling.
- Books in Hebrew and Arabic, and in vertical Japanese, showed only the first page of each chapter. Now all the pages can be read. Vertical text is shown across for now.
- Books whose pages are drawings that fill the page were blank with the figures in the theme's ink.
- A click inside a chosen passage closes its menu too, and the menu no longer appears while a sheet is open.
- `shift →` and `shift ←` follow the contents. In books with many chapters in one file, such as those from Project Gutenberg, they skipped dozens at once.
- Books with all the chapters under their title in the contents are divided into those chapters.
- At some window widths, the keys below the page broke into a second line, and the page changed size while you read.
- Search finds words as you type them: `didn't` finds “didn’t”, and `voce` finds “você”. In the library too.
- When your books folder is on a disk that isn't connected, or changed its name, folha says so instead of "no books yet".
- With no books, `esc` didn't leave the library.
- In the Flatpak, folders with accents in their names showed as codes.
- In the Flatpak, notes sent to a folder it can't reach could seem saved and be lost. Now folha asks for a folder.
- Leaving a very long book before it opened, and opening another, could for a moment take the first one's place in the text as the second one's.

## 0.2.3

- In the library, `tab` changes the order: by title, recently added, recently read or shuffled. `r` shuffles again.
- The AI can explain and translate in any language: write yours in "AI language", in the settings.
- folha follows edits to your Omarchy theme's colors while it is open, not only theme switches. Thanks to @sabb4th.
- When a page doesn't come, folha says so after ten seconds, instead of staying blank.
- In the Flatpak, dragging a book from a folder folha can't see gave an error in some file managers. Now a window opens in that folder for you to choose the book.
- In the Flatpak, books could open as a blank page where the keys did nothing. It happened on computers with some web fonts, or with a font cache left by Chrome or Brave.
- After one book, another could show the first one's cover and pictures, if their files had the same names.
- Books added at the same time could spoil each other's copy. The original files were never touched.
- Security: a book made for it could put its own pictures in the books opened after it, until folha was closed.

## 0.2.2

- While you choose a passage with the keys, what you can do with it is in the bar below. The menu that covered the next lines now shows only for the mouse.
- Security: a small book made to swell when it is read, or with a gigantic cover, could take all the memory and close folha every time it started. Now such a book shows as an error, and such a cover is left out. Only covers in PNG, JPEG, GIF or WebP are shown.
- Security: a page could leave files in your downloads folder while you saved it as an article.
- Security: a book could connect to a server when you opened it, which told its author when you did.
- folha starts and goes back to the home screen faster if you have a long reading history.
- The contents of a book open sooner when the same file appears in it many times.

## 0.2.1

- folha is also a Flatpak, so it runs on Ubuntu 24.04, Linux Mint 22 and Debian 12 too. It has everything but the AI, and shares your reading and settings with a folha installed the other way.

## 0.2.0

The first public version.

- Read EPUB books on a page with two colors, with search, contents, bookmarks and footnotes that open in place.
- Keep your books on a shelf. Drop an EPUB on the window to add it, or save a web article as a book.
- Highlight passages, write notes and chapter summaries, and send them to a folder of Markdown files.
- See how long you read, at what hours and at what pace, with a review of each month and year.
- Look up English words in a dictionary for Portuguese, Spanish, French, German or Italian, downloaded only if you want it.
- Ask Claude, Codex or OpenCode to explain or translate a passage, if you have one of them installed.
- Pick one of 13 themes, make your own, or follow the system. On Omarchy, folha follows its theme.
- Use the keyboard, with arrows or vim keys, or the mouse. Each screen shows what you can do in it.
- The app is in English, Portuguese and Spanish.

It needs GTK 4.18 or newer, so it can't be built on Ubuntu 24.04, Linux Mint 22 or Debian 12.
