# What folha is, how it speaks, and what is decided

`AGENTS.md` has the rules for the interface and the code. This file has what they come from. Read it before proposing a feature or writing a text. To change a decision, open an issue that says what is different now.

## What it is

An EPUB reader and bookshelf for Linux, with the look of an e-ink screen. It is for people who read on their computer and want to keep what they read: the place, the highlights, the time.

- **It works on any Linux desktop.** Omarchy is the best case of "follow the system", not a requirement.
- **Everything works with the keyboard, and also with the mouse.** Each screen shows what can be done in it.
- **The reading belongs to the reader.** Plain files on their computer, notes in Markdown, no account and no telemetry.
- **The network is used only when asked:** saving an article, downloading a dictionary or the free classic, asking the AI.

It is not a bookstore, an EPUB editor, a converter or a social network. Syncing between computers may come one day, but not for now.

## How it speaks

The line that introduces it, everywhere, is **"A bookshelf for your Linux desktop"**: "Uma estante de livros para o seu Linux", "Un estante de libros para tu Linux".

Like someone who made the app and is telling you what it does. Plain and calm, a little warm, never selling.

- **Say what the person can do or what happened.** "Press enter to jump to the chapter", not "Navigate effortlessly". What a drawing means only matters if it helps to use it.
- **The name is `folha`,** always in lowercase, even at the start of a sentence.
- **Errors are in the first person and say what to do next,** if there is something to do: "I couldn't download it". Never blame the reader, never show only a code.
- **Hints are the key and a verb or a noun:** `enter opens · / search · esc back`. The way out comes last.
- **Questions name what is lost, and buttons name the action:** "Delete this highlight?", `delete`, never "OK".
- **Short texts in lowercase** in hints, notices and options; a capital letter in titles, questions and full sentences.
- No exclamation marks, no emoji, no "simply", "powerful", "seamless" or "beautiful".
- **Limits are said plainly,** next to the feature and not only in an issue.
- Portuguese is Brazilian, Spanish is neutral, both with "you" (`você`, `tú`). Translate the meaning: a text may have another shape in each language.

One word for each thing:

| English | Portuguese | Spanish | Not |
| --- | --- | --- | --- |
| highlight | destaque | destacado | annotation, mark |
| passage | trecho | pasaje | the chosen text, before it is a highlight |
| note | nota | nota | comment |
| bookmark | marcador | marcador | favorite |
| shelf | estante | estante | collection |
| contents | sumário | índice | TOC |
| summary | resumo | resumen | what the reader writes about a chapter |
| settings | ajustes | ajustes | preferences, configurações |
| the AI | a IA | la IA | the assistant, in texts for the reader |

## What is decided

| Decision | Why |
| --- | --- |
| Two colors per theme, dots instead of gray | It is the look of an e-ink screen, and makes a theme two values that anyone can write |
| The theme follows the system unless one is chosen | It should look at home on the first opening |
| Arrows move everywhere; vim keys are a setting, and the arrows still work with it | Most people don't use vim |
| The reading bar is always visible, unless changed | People should see what they can do without learning it first |
| With the keys, a passage's actions are in the bar; with the mouse, beside the passage | A menu over the text hides the lines to choose next |
| A click on the reading ruler does nothing | It was too easy to lose the place |
| Deleting and discarding ask first; what the same key undoes doesn't | A question for everything is a question nobody reads |
| The settings are a full screen, one group at a time | One long list mixed everything |
| Books live in a normal folder, `~/Books` unless changed | They stay easy to find, copy and open in another reader |
| Notes are Markdown, one file per book, in a folder the reader chooses | They work in Obsidian or in any editor |
| The summary is one free field; questions are the reader's own | The questions that help one person get in the way of another |
| The AI is the one the person already has: Claude Code, Codex or OpenCode. Without one, its keys are not shown | No keys to paste, no service of ours, and nobody is sold anything |
| The AI explains passages without tools; to set folha up it only gets `folha config` | A book can carry text written to fool it |
| The language the AI speaks is written by hand, not picked from a list | No language needs a request or a release |
| Dictionaries are downloaded one by one | Nobody carries four languages they don't read |
| The welcome shows once and can be skipped with one key | It should not stand between a person and a book |
| The Flatpak has no AI | Reaching it needs a permission that undoes the isolation |
| A position is an offset in the text, never a page | It survives another font, size or window |
| GPL 3 | The app stays free in any version of it |
