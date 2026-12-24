#!/usr/bin/env python3
"""Makes a home with ~/Books and an invented reader for shots.sh, so that pictures show nothing personal.

  tools/sample_reader.py && FOLHA_PROFILE=target/reader tools/shots.sh ...
"""
import json, pathlib, random, re, shutil, time, zipfile

root = pathlib.Path(__file__).resolve().parent.parent
home = root / "target/reader"
shutil.rmtree(home, ignore_errors=True)
shutil.copytree(pathlib.Path.home() / "Books", home / "Books")
folder = home / ".local/state/folha"
folder.mkdir(parents=True)
# An answer for `claude` that costs nothing and goes nowhere.
fake = home / ".local/bin/claude"
fake.parent.mkdir(parents=True)
fake.write_text("#!/bin/sh\ncat > /dev/null\nsleep 0.3\ncat <<'END'\nO autor diz que complexidade não é o tamanho do sistema, e sim o quanto ele atrapalha quem precisa mexer nele. Um programa grande pode ser simples se cada mudança toca em um lugar só, e um pequeno pode ser complexo se tudo depende de tudo.\n\nIsso importa porque muda o que se mede: em vez de contar linhas, observe quanto tempo leva para entender o que uma alteração vai quebrar.\nEND\n")
fake.chmod(0o755)

random.seed(7)
now = int(time.time())
DAY = 86_400
books = [
    ("Philosophy", "A Philosophy of Software Design", range(4, 12), 9),
    ("Data-Intensive", "Designing Data-Intensive Applications", range(5, 9), 5),
    ("nenhum", "E não sobrou nenhum", range(4, 9), 3),
    ("Word2vec", "The Illustrated Word2vec", range(0, 1), 1),
]
quotes = [
    ("Philosophy", 4, 8.0, "1 Introduction", "The greatest limitation in writing software is our ability to understand the systems we are creating.", "", 19, True),
    ("Philosophy", 5, 15.0, "2 The Nature of Complexity", "Complexity is anything related to the structure of a software system that makes it hard to understand and modify the system.", "definição boa pra usar em review", 17, True),
    ("Philosophy", 7, 22.0, "4 Modules Should Be Deep", "The best modules are those that provide powerful functionality yet have simple interfaces.", "ter menos ferramentas, mais profundas", 12, False),
    ("Data-Intensive", 5, 4.0, "1. Trade-Offs in Data Systems Architecture", "There are no solutions; there are only trade-offs.", "", 2, False),
]
state = {"settings": {"language": 1, "font": 0, "size": 6, "margin": 2, "leading": 2}, "positions": {}, "highlights": {}, "marks": {}}
lines, keys = [], {}
for name, title, chapters, share in books:
    path = next((home / "Books").rglob(f"*{name}*.epub"))
    book = zipfile.ZipFile(path)
    opf = book.read(next(n for n in book.namelist() if n.endswith(".opf"))).decode("utf8", "replace")
    found = re.search(r"<dc:identifier[^>]*>([^<]+)<", opf)
    named = re.search(r"<dc:title[^>]*>([^<]+)<", opf)[1].strip()
    keys[name] = f"{found[1].strip()}|{named}"
    for _ in range(share * 3):
        at = now - random.randrange(0, 22) * DAY
        at = at - at % DAY + 3 * 3600 + random.choice([8, 13, 20, 21, 22]) * 3600 + random.randrange(3600)
        for page in range(random.randrange(5, 26)):
            words, seconds = random.randrange(190, 320), random.uniform(55, 100)
            at += int(seconds)
            if at < now:
                lines.append({"at": at, "book": keys[name], "code": 0, "figures": 0, "from": page * 1500, "to": page * 1500 + 1500, "percent": 30.0, "place": [random.choice(chapters), page * 1500], "seconds": seconds, "title": title, "words": words})
for age, (name, percent) in enumerate({"Philosophy": 30.0, "Data-Intensive": 4.0, "nenhum": 12.0}.items()):
    path = next((home / "Books").rglob(f"*{name}*.epub"))
    # The harness turns the real home into the test's.
    state["positions"][keys[name]] = {"at": now - age * DAY, "chapter": 5, "offset": 0, "percent": percent, "path": str(pathlib.Path.home() / "Books" / path.relative_to(home / "Books"))}
for name, chapter, percent, section, text, note, days, sent in quotes:
    state["highlights"].setdefault(keys[name], []).append({"chapter": chapter, "offset": 900, "len": len(text), "percent": percent, "section": section, "text": text, "note": note, "at": now - days * DAY, "sent": sent})
(folder / "state.json").write_text(json.dumps(state, ensure_ascii=False))
(folder / "reading.jsonl").write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in sorted(lines, key=lambda line: line["at"])))
print(home, len(lines), "pages,", *keys.values(), sep="\n  ")
