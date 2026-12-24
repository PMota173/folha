#!/usr/bin/env python3
"""Makes a home with public-domain books and an invented reader for shots.sh, so that pictures show nothing personal.

  tools/sample_reader.py && FOLHA_PROFILE=target/reader tools/shots.sh ...

The books come from a mirror of Project Gutenberg and stay in target/books.
"""
import html, html.parser, json, pathlib, random, re, shutil, time, urllib.request, zipfile

MIRROR = "https://gutenberg.pglaf.org/cache/epub/{0}/pg{0}-images-3.epub"
# Number at Project Gutenberg, folder, days since it was open, and share of the reading time.
BOOKS = {
    "walden": (205, "", 0, 7), "pride": (1342, "", 1, 6), "sherlock": (1661, "", 3, 4), "moby": (2701, "", 6, 3),
    "eyre": (1260, "", 9, 2), "alice": (11, "", None, 0), "war": (132, "", None, 0), "meditations": (2680, "", None, 0),
    "frankenstein": (84, "", None, 0), "disobedience": (71, "Articles", None, 0), "proposal": (1080, "Articles", None, 0),
    "sense": (147, "Articles", None, 0),
}
# The first of each book is also where it was left.
QUOTES = [
    ("pride", "Chapter V", "I could easily forgive _his_ pride, if he had not mortified _mine_.", "", 2),
    ("pride", "Chapter XI", "I declare, after all, there is no enjoyment like reading!", "says Miss Bingley, about to yawn", 6),
    ("walden", "Where I Lived, and What I Lived For", "I went to the woods because I wished to live deliberately, to front only the essential facts of life, and see if I could not learn what it had to teach, and not, when I came to die, discover that I had not lived.", "read again every January", 4),
    ("walden", "Where I Lived, and What I Lived For", "Our life is frittered away by detail.", "", 4),
    ("sherlock", "I. A Scandal in Bohemia", "You see, but you do not observe.", "count the steps at home", 9),
    ("moby", "Chapter 12. Biographical", "It is not down in any map; true places never are.", "", 13),
    ("eyre", "Chapter XXIII", "I am no bird; and no net ensnares me", "", 16),
]
ANSWER = """Thoreau is explaining an experiment, not an escape. By stripping life down to food, shelter and time, he hopes to find out which parts of it are essential and which are only habit.

The fear in the last clause drives the whole passage: reaching the end and finding out that the years went to things he never chose."""

root = pathlib.Path(__file__).resolve().parent.parent
home, store = root / "target/reader", root / "target/books"
shutil.rmtree(home, ignore_errors=True)
store.mkdir(parents=True, exist_ok=True)
folder = home / ".local/state/folha"
folder.mkdir(parents=True)
# An answer for `claude` that costs nothing and goes nowhere.
fake = home / ".local/bin/claude"
fake.parent.mkdir(parents=True)
fake.write_text(f"#!/bin/sh\ncat > /dev/null\nsleep 0.3\ncat <<'END'\n{ANSWER}\nEND\n")
fake.chmod(0o755)


class Body(html.parser.HTMLParser):
    """The text as `units` in reader.js counts it."""
    text, inside, quiet = "", False, 0

    def handle_starttag(self, tag, attrs):
        self.inside |= tag == "body"
        self.quiet += tag in ("script", "style")
        if self.inside and tag in ("img", "svg"):
            self.text += "\0"

    def handle_startendtag(self, tag, attrs):
        if self.inside and tag in ("img", "svg"):
            self.text += "\0"

    def handle_endtag(self, tag):
        self.quiet -= tag in ("script", "style")

    def handle_data(self, data):
        if self.inside and not self.quiet:
            self.text += data


def read(path):
    """Key, title and the text of each file of the spine."""
    book = zipfile.ZipFile(path)
    name = next(n for n in book.namelist() if n.endswith(".opf"))
    opf = book.read(name).decode()
    tag = lambda tag: html.unescape(re.search(rf"<dc:{tag}[^>]*>([^<]+)<", opf)[1]).strip()
    items = {re.search(r'\bid="([^"]+)"', item)[1]: re.search(r'href="([^"]+)"', item)[1] for item in re.findall(r"<item [^>]+>", opf)}
    texts = []
    for item in re.findall(r'<itemref[^>]*idref="([^"]+)"', opf):
        body = Body()
        body.feed(book.read(str(pathlib.PurePosixPath(name).parent / items[item])).decode())
        texts.append(body.text)
    return f"{tag('identifier')}|{tag('title')}", tag("title"), texts


random.seed(7)
now, DAY = int(time.time()), 86_400
midnight = int(time.mktime((*time.localtime()[:3], 0, 0, 0, 0, 0, -1)))
state = {"settings": {"size": 6, "margin": 2}, "positions": {}, "highlights": {}, "marks": {}}
lines, known = [], {}
for name, (number, shelf, age, share) in BOOKS.items():
    kept = store / f"{number}.epub"
    if not kept.exists():
        kept.write_bytes(urllib.request.urlopen(MIRROR.format(number), timeout=60).read())
        time.sleep(1)
    path = home / "Books" / shelf / f"{name}.epub"
    path.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy(kept, path)
    key, title, texts = known[name] = read(path)
    whole = sum(map(len, texts))
    for of, section, text, note, days in QUOTES:
        if of != name:
            continue
        pattern = r"\s+".join(re.escape(word).replace("_", "") for word in text.split())
        chapter, found = next((i, found) for i, body in enumerate(texts) if (found := re.search(pattern, body)))
        percent = (sum(map(len, texts[:chapter])) + found.start()) / whole * 100
        place = {"chapter": chapter, "offset": found.start(), "percent": percent}
        state["highlights"].setdefault(key, []).append(
            {**place, "len": len(found[0]), "section": section, "text": found[0], "note": note, "at": now - days * DAY, "sent": False})
        # The harness turns the real home into the test's.
        state["positions"].setdefault(key, {**place, "at": now - age * DAY, "path": str(pathlib.Path.home() / "Books" / shelf / path.name)})
    if not share:
        continue
    last = state["positions"][key]["chapter"]
    for _ in range(share * 3):
        at = midnight - random.randrange(0, 24) * DAY + random.choice([7, 13, 20, 21, 22]) * 3600 + random.randrange(3600)
        for page in range(random.randrange(8, 32)):
            words, seconds = random.randrange(190, 320), random.uniform(50, 90)
            at += int(seconds)
            if at < now:
                lines.append({"at": at, "book": key, "code": 0, "figures": 0, "from": page * 1500, "to": page * 1500 + 1500, "percent": 30.0,
                              "place": [random.randint(max(0, last - 5), last), page * 1500], "seconds": seconds, "title": title, "words": words})
for saved in state["highlights"].values():
    saved.sort(key=lambda highlight: highlight["percent"])
state["last"] = state["positions"][known["walden"][0]]["path"]
(folder / "state.json").write_text(json.dumps(state, ensure_ascii=False))
(folder / "reading.jsonl").write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in sorted(lines, key=lambda line: line["at"])))
print(home, f"{len(known)} books, {len(lines)} pages", sep="\n")
