# Contributing

## Reporting a problem

Open an [issue](https://github.com/PMota173/folha/issues) with what you did, what happened and what you expected. Say which system and desktop you use (Fedora with GNOME, for example), and add a picture if it is about how something looks. If only one book shows the problem, say which one, but don't attach it unless it is free to share.

If you found a security problem, use "Report a vulnerability" in the [Security tab](https://github.com/PMota173/folha/security) instead of an issue.

For a new feature, open an issue before you write the code, so we can agree on it first.

## Changing the code

Install the packages listed in the [README](README.md#install), then:

```sh
cargo run --release
cargo test
cargo clippy
```

`cargo run` opens your own library and saves your place in it. To try things on another one, take pictures on a hidden screen (it needs `sway`, `grim` and `wtype`). The first command downloads a few public-domain books and invents some reading history:

```sh
tools/sample_reader.py
FOLHA_PROFILE=target/reader tools/shots.sh home 1280x800 retro-82 p:1
```

Read [`AGENTS.md`](AGENTS.md) before a larger change: it says where things are and the rules of the design and the code. Coding agents read it too, and you may use one. You are still responsible for what you send, so read it and test it.

## Sending it

- One subject per pull request, as small as it can be.
- For a visible change, add pictures of before and after, in a light and a dark theme.
- New text in the app needs English, Portuguese and Spanish in `src/words.rs`. The tests tell you what is missing.
- GitHub runs the tests and clippy on every pull request.

Your contribution is published under the [GPL 3](LICENSE), like the rest of folha.
