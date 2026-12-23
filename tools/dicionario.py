#!/usr/bin/env python3
"""Builds data/dicionario/en-pt.zip from FreeDict and the Portuguese Wiktionary.

Usage: dicionario.py eng-por.tei pt-extract.jsonl.gz out.zip
One line per word: word, tab, meanings separated by " | ". A line "word<tab>=lemma" points to another word.
"""
import gzip, json, re, sys, zipfile
import xml.etree.ElementTree as ET

tei, wiktionary, out = sys.argv[1:]
words, forms = {}, {}

def clean(text):
    return re.sub(r"\s+", " ", text.replace("|", "/")).strip(" .;")

def add(word, meaning, kind=""):
    word, meaning = clean(word).lower(), clean(meaning)
    if not word or not meaning or len(word) > 40 or len(meaning) > 220:
        return
    meanings = words.setdefault(word, [])
    text = f"({kind}) {meaning}" if kind else meaning
    known = " ".join(meanings).lower()
    if meaning.lower() not in known and len(meanings) < 6:
        meanings.append(text)

KINDS = {"noun": "s.", "verb": "v.", "adj": "adj.", "adv": "adv.", "prep": "prep.", "conj": "conj.", "pron": "pron."}
with gzip.open(wiktionary, "rt") as lines:
    for line in lines:
        if '"lang_code": "en"' not in line and '"lang_code":"en"' not in line:
            continue
        entry = json.loads(line)
        if entry.get("lang_code") != "en" or not entry.get("word"):
            continue
        word = entry["word"]
        for sense in entry.get("senses", []):
            for target in sense.get("form_of", []) or []:
                if target.get("word"):
                    forms.setdefault(word.lower(), target["word"].lower())
            if not sense.get("form_of"):
                for gloss in sense.get("glosses", [])[:1]:
                    add(word, gloss, KINDS.get(entry.get("pos"), ""))
        for form in entry.get("forms", []):
            text = form.get("form", "")
            if re.fullmatch(r"[A-Za-z'-]{2,40}", text) and text.lower() != word.lower():
                forms.setdefault(text.lower(), word.lower())

ns = {"t": "http://www.tei-c.org/ns/1.0"}
for entry in ET.parse(tei).getroot().iter("{http://www.tei-c.org/ns/1.0}entry"):
    quotes = [q.text for q in entry.iterfind(".//t:cit[@type='trans']/t:quote", ns) if q.text]
    for orth in entry.iterfind("./t:form/t:orth", ns):
        if quotes and orth.text:
            add(orth.text, ", ".join(dict.fromkeys(clean(q) for q in quotes)))

# Common in technical books and missing from both.
for word, meaning in {
    "trade-off": "compromisso, troca: ganhar numa coisa abrindo mão de outra", "nonobvious": "que não é óbvio",
    "overexposure": "exposição excessiva", "conjoined": "unido, ligado de forma inseparável", "caller": "quem chama (uma função)",
    "substring": "trecho de um texto (string)", "wrapper": "invólucro, camada que envolve outra", "overhead": "custo extra, sobrecarga",
    "boilerplate": "código repetitivo, exigido mas sem conteúdo próprio", "workaround": "solução de contorno", "throughput": "vazão, taxa de processamento",
    "snippet": "trecho curto de código", "retry": "tentar de novo; nova tentativa", "startup": "empresa iniciante; inicialização",
    "tactical": "tático", "iteration": "iteração, repetição", "retrieve": "buscar, recuperar", "invest": "investir", "tend": "tender a; cuidar de",
    "would": "verbo auxiliar: faria, iria (condicional)", "cannot": "não pode, não consegue", "specialized": "especializado", "unimportant": "sem importância",
    "embedding": "vetor que representa o significado de um texto ou item", "scalability": "escalabilidade", "latency": "latência, tempo de resposta",
}.items():
    add(word, meaning)
for form, lemma in {
    "been": "be", "was": "be", "were": "be", "driven": "drive", "drove": "drive", "understood": "understand", "built": "build", "thrown": "throw",
    "threw": "throw", "written": "write", "wrote": "write", "chosen": "choose", "chose": "choose", "hidden": "hide", "hid": "hide", "broken": "break",
    "broke": "break", "taken": "take", "took": "take", "given": "give", "gave": "give", "known": "know", "knew": "know", "shown": "show", "held": "hold",
    "kept": "keep", "led": "lead", "left": "leave", "made": "make", "meant": "mean", "met": "meet", "paid": "pay", "ran": "run", "said": "say",
    "sought": "seek", "sent": "send", "spent": "spend", "thought": "think", "taught": "teach", "told": "tell", "found": "find", "felt": "feel",
    "dealt": "deal", "fell": "fall", "fallen": "fall", "grew": "grow", "grown": "grow", "began": "begin", "begun": "begin", "brought": "bring",
    "bought": "buy", "caught": "catch", "went": "go", "gone": "go", "arose": "arise", "arisen": "arise", "bound": "bind", "tradeoff": "trade-off",
}.items():
    forms.setdefault(form, lemma)
lines = [f"{word}\t{' | '.join(meanings)}" for word, meanings in words.items()]
lines += [f"{form}\t={lemma}" for form, lemma in forms.items() if form not in words and lemma in words]
info = zipfile.ZipInfo("en-pt.tsv", (2026, 1, 1, 0, 0, 0))
info.compress_type = zipfile.ZIP_DEFLATED
with zipfile.ZipFile(out, "w") as archive:
    archive.writestr(info, "\n".join(sorted(lines)) + "\n", compresslevel=9)
print(len(words), "palavras,", len(lines) - len(words), "formas")
