#!/usr/bin/env python3
"""Builds a dictionary from English for folha, out of WikDict and Wiktionary (both CC BY-SA).

Usage: dictionary.py CODE WIKDICT.sqlite3 WIKTIONARY.jsonl FRENCH.jsonl OUT_FOLDER

WIKDICT     en-CODE.sqlite3 from https://download.wikdict.com/dictionaries/sqlite/2/
WIKTIONARY  the English words of the Wiktionary written in CODE, from https://kaikki.org
FRENCH      the same from the French one, which knows the most inflected forms

One line per word: word, tab, meanings separated by " | ". A meaning "=lemma" points to another word.
Prints the row for data/dictionary/list.tsv: code, bytes, words, SHA-256.
"""
import hashlib, json, pathlib, re, sqlite3, sys, zipfile

code, wikdict, wiktionary, french, out = sys.argv[1:]
KINDS = {
    "pt": ("s.", "v.", "adj.", "adv."), "es": ("s.", "v.", "adj.", "adv."), "fr": ("n.", "v.", "adj.", "adv."),
    "de": ("Subst.", "V.", "Adj.", "Adv."), "it": ("s.", "v.", "agg.", "avv."),
}[code]
KINDS = dict(zip(("noun", "verb", "adj", "adv"), KINDS)) | dict(zip(("Noun", "Verb", "Adjective", "Adverb"), KINDS))
words, forms = {}, {}


def clean(text):
    return re.sub(r"\s+", " ", text.replace("|", "/").replace("\u200b", "")).strip(" .;")


def is_word(word):
    return re.fullmatch(r"[^\W\d_](?:[\w' -]{0,38}\w)?", word) is not None


def add(word, meaning, kind):
    word, meaning = clean(word).lower(), clean(meaning)
    meanings = words.setdefault(word, []) if is_word(word) else None
    if meanings is None or not meaning or len(meaning) > 220 or len(meanings) >= 6:
        return
    if not any(meaning.lower() in known.lower() for known in meanings):
        meanings.append(f"({KINDS[kind]}) {meaning}" if kind in KINDS else meaning)


def read(file):
    with open(file) as lines:
        for line in lines:
            entry = json.loads(line)
            if entry.get("word"):
                yield entry


# The translations first: short, and the best known sense on top.
rows = sqlite3.connect(f"file:{wikdict}?mode=ro", uri=True).execute(
    "SELECT written_rep, lexentry, trans_list FROM translation WHERE is_good OR score >= 10 ORDER BY written_rep, score DESC, sense_num"
)
given = set()
# Names last, and only where there is no word written like them: "Set" isn't what "set" means.
for word, entry, translations in sorted(rows, key=lambda row: row[0] != row[0].lower()):
    if word != word.lower() and word.lower() in words:
        continue
    kind = next((kind for kind in KINDS if f"__{kind}__" in (entry or "")), "")
    new = [text for text in translations.split(" | ") if (word, kind, text.lower()) not in given and "+ comp" not in text][:5]
    given.update((word, kind, text.lower()) for text in new)
    add(word, ", ".join(new), kind)

for entry in read(wiktionary):
    for sense in entry.get("senses", []):
        if not sense.get("form_of") and sense.get("glosses"):
            add(entry["word"], sense["glosses"][-1], entry.get("pos"))

for file in (wiktionary, french):
    for entry in read(file):
        for sense in entry.get("senses", []):
            for lemma in sense.get("form_of") or []:
                forms.setdefault(entry["word"].lower(), clean(lemma.get("word", "")).lower())
        for form in entry.get("forms", []):
            if re.fullmatch(r"[A-Za-z'-]{2,40}", form.get("form", "")):
                forms.setdefault(form["form"].lower(), entry["word"].lower())

words = {word: meanings for word, meanings in words.items() if meanings}
entries = {word: list(meanings) for word, meanings in words.items()}
for form, lemma in forms.items():
    if lemma in words and lemma != form and is_word(form):
        entries.setdefault(form, []).append(f"={lemma}")
lines = [f"{word}\t{' | '.join(meanings)}" for word, meanings in entries.items()]
info = zipfile.ZipInfo(f"en-{code}.tsv", (2026, 1, 1, 0, 0, 0))
info.compress_type = zipfile.ZIP_DEFLATED
file = pathlib.Path(out) / f"en-{code}.zip"
with zipfile.ZipFile(file, "w") as archive:
    archive.writestr(info, "\n".join(sorted(lines)) + "\n", compresslevel=9)
data = file.read_bytes()
print(code, len(data), len(words), hashlib.sha256(data).hexdigest(), sep="\t")
