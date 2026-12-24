#!/usr/bin/env python3
"""
Build the data files of Lettera's thesaurus (Italian and English synonyms).

The app ships these files (src-tauri/resources/thesaurus/) and reads them from
Rust (crates/lettera-thesaurus) the first time the thesaurus is
opened: nothing is downloaded at runtime and the user's text never leaves the
machine. This script turns the pinned sources below into those files; run it
again only to move to newer sources, and commit what it writes.

Sources (each verified against its SHA-256 before use):
  - Italian synonyms: Italian Wiktionary, the "Sinonimi" section ({{-sin-}}) of
    the Italian entry of every page. CC BY-SA 4.0.
  - Italian inflections: Morph-it! 0.4.8 by Marco Baroni and Eros Zanchetta,
    CC BY-SA 2.0 (also LGPL), plus the inflected-form pages of the same
    Wiktionary dump ("prima persona plurale dell'indicativo imperfetto di
    cantare"), which conjugate about 11,000 verbs Morph-it! may lack.
  - English: Open English WordNet 2025, CC BY 4.0, derived from Princeton
    WordNet (WordNet License).
  - Ordering only: word frequencies from wordfreq (data CC BY-SA 4.0).
  - More Italian synonyms: the Italian thesaurus for MyThes of LibreOffice
    (LibreItalia), GPL-3.0-only, kept in a file of its own.

The derived files keep the licences of their sources: it.syn, it.morph and
it-mythes.syn are share-alike data, distributed as separate files next to the
app (NOTICE.md lists them), never compiled into the binary.

File format. Every file is Brotli-compressed UTF-8 text. The first line is a
header, "lettera-thesaurus <TAB> 1 <TAB> <kind> <TAB> <lang>", and the other
lines are sorted by the bytes of their first field, so the app can bisect them.

  <lang>.syn   key TAB group TAB group ...
               key: the headword in lower case.
               group: "pos|labels|words". pos is one of n (noun), v (verb),
               a (adjective), r (adverb), o (other) or - (unknown); labels and
               words are ";"-separated, most relevant first. A word starting
               with "^" is a broader term rather than a synonym (English only,
               when a sense has few synonyms of its own).
  it.morph     The second line is "T TAB tag TAB tag ...", the Morph-it! tags
               (e.g. "VER:ind+impf+1+p"). Then one line per lemma:
               lemma TAB form form ..., each form written as
               "<tag index>.<cut>.<suffix>" (indexes in base 36): the form is
               the lemma with its last <cut> characters replaced by <suffix>.
               The forms of one tag are listed most frequent first, so the
               first one is the form to generate.
  en.morph     form TAB lemma TAB pos, the irregular forms of WordNet's
               exception lists (pos: n, v, a, r).

Usage:
  python3 -m venv .venv && .venv/bin/pip install wordfreq==3.1.1 brotli
  .venv/bin/python scripts/thesaurus/build.py [--cache DIR]
"""

import argparse
import bz2
import collections
import hashlib
import re
import sys
import tarfile
import unicodedata
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

import brotli
import wordfreq

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
OUT = REPO / "src-tauri" / "resources" / "thesaurus"

SOURCES = {
    "wiktionary": (
        "https://dumps.wikimedia.org/itwiktionary/20261001/itwiktionary-20261001-pages-articles.xml.bz2",
        "a7a334de675ab98eef6948cd029248f20ebc185773a8984f392f2bb2d793237e",
    ),
    "morphit": (
        "https://docs.sslmit.unibo.it/lib/exe/fetch.php?media=resources:morph-it.tgz",
        "b137343dc095e038ebfaef7c743185e85ec35f5322a1b8629b600e6e898c7024",
    ),
    "oewn": (
        "https://github.com/globalwordnet/english-wordnet/releases/download/2025-edition/english-wordnet-2025.zip",
        "73355e48f8117a24ca9ebc23ed75b35434e6cd21cc9dd3984e80aff5a5f63636",
    ),
    # LibreOffice/dictionaries at a fixed commit (2022-11-07, version 5.1.1).
    "mythes": (
        "https://raw.githubusercontent.com/LibreOffice/dictionaries/"
        "2ee18117fc1d481e7cc58ebf0d498d761357be82/it_IT/th_it_IT_v2.dat",
        "96af44562d73ec56dbaacce04588f6a3b7569d581542d9518f64b7c5b1926bcf",
    ),
}
WORDFREQ_VERSION = "3.1.1"

HEADER = "lettera-thesaurus\t1\t{kind}\t{lang}"

# Labels that mark a register or a derived sense: such groups are still shown,
# after the plain ones.
MARKED_LABELS = {
    "fig", "est", "letterario", "antico", "raro", "regionale", "gergale",
    "familiare", "popolare", "spregiativo", "dispregiativo", "dialettale",
    "poetico", "obsoleto", "arcaico", "scherzoso", "volgare", "burocratico",
    "eufemismo", "ironico", "uso letterario", "per antonomasia", "disusato",
}
TEMPLATE_LABELS = {
    "fig": "fig", "est": "est", "lett": "letterario", "raro": "raro",
    "spreg": "spregiativo", "pop": "popolare", "fam": "familiare",
    "antiq": "antico", "disus": "disusato", "scherz": "scherzoso",
}
MAX_WORDS = 24
MAX_PHRASE_WORDS = 4


# ── Helpers ───────────────────────────────────────────────────────────────


def fetch(name, cache):
    """Downloads a source once into the cache and checks its SHA-256."""
    url, sha = SOURCES[name]
    path = cache / (name + "-" + url.rsplit("/", 1)[-1].split("=")[-1].replace(":", "_"))
    if not path.exists():
        print(f"  downloading {url}", file=sys.stderr)
        req = urllib.request.Request(url, headers={"User-Agent": "LetteraThesaurusBuild/1"})
        with urllib.request.urlopen(req) as r, open(path.with_suffix(".part"), "wb") as f:
            while chunk := r.read(1 << 20):
                f.write(chunk)
        path.with_suffix(".part").rename(path)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != sha:
        sys.exit(f"{path.name}: SHA-256 {digest} does not match the pinned {sha}")
    return path


def nfc(s):
    return unicodedata.normalize("NFC", s)


def clean_field(s):
    """Keeps a value from breaking the line format."""
    return re.sub(r"[\t|;\n\r^]", " ", s).strip()


def zipf(word, lang):
    return wordfreq.zipf_frequency(word, lang)


def rank_words(words, lang):
    """Most useful first: frequent words, then the source's own order; a phrase
    counts a little less than a single word, so it does not crowd them out."""
    def score(iw):
        i, w = iw
        return zipf(w, lang) - 0.15 * i - 0.8 * (len(w.split()) - 1)
    return [w for _, w in sorted(enumerate(words), key=score, reverse=True)]


def check_line(name, line):
    """The Rust reader trusts the format: a malformed line stops the build."""
    fields = line.split("\t")
    ok = len(fields) >= 2 and fields[0] and fields[0] == fields[0].strip()
    if name.endswith(".syn"):
        ok = ok and all(g.count("|") == 2 and g.rsplit("|", 1)[1] for g in fields[1:])
    elif name == "it.morph":
        ok = ok and len(fields) == 2 and all(re.fullmatch(r"[0-9a-z]+\.[0-9a-z]+\.\S*", f) for f in fields[1].split(" "))
    else:
        ok = ok and len(fields) == 3
    if not ok:
        sys.exit(f"{name}: malformed line {line[:120]!r}")


def write(name, kind, lang, lines, preamble=()):
    # By the first field, as the app bisects them, then by the whole line, so
    # that the same sources always give the same file.
    lines = sorted(set(lines), key=lambda l: (l.split("\t", 1)[0].encode(), l.encode()))
    for line in lines:
        check_line(name, line)
    text = "\n".join([HEADER.format(kind=kind, lang=lang), *preamble, *lines]) + "\n"
    data = brotli.compress(text.encode(), quality=11, lgwin=24)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / name).write_bytes(data)
    print(f"  {name}: {len(lines)} lines, {len(text.encode()) / 1e6:.2f} MB raw, "
          f"{len(data) / 1e6:.2f} MB compressed", file=sys.stderr)


# ── Italian Wiktionary ────────────────────────────────────────────────────

LANG_H = re.compile(r"^==\s*\{\{-([a-z\-]+)-\}\}\s*==\s*$", re.M)
SECTION = re.compile(r"^\{\{-([a-z ]+)-(?:\|it)?\}\}\s*$", re.M)
LINK = re.compile(r"\[\[([^\]|#]+)(?:#[^\]|]*)?(?:\|([^\]]+))?\]\]")
TEMPLATE = re.compile(r"\{\{([^{}]*)\}\}")
POS_SECTIONS = {
    "sost": "n", "nome": "n", "loc nom": "n", "agg": "a", "adj": "a",
    "loc agg": "a", "agg num": "a", "verb": "v", "loc verb": "v",
    "avv": "r", "loc avv": "r",
}
FORM_SECTIONS = {"sost form", "agg form", "verb form", "adj form"}
SIN_POS_HEADERS = {
    "aggettivo": "a", "sostantivo": "n", "nome": "n", "verbo": "v",
    "avverbio": "r", "locuzione": "o", "interiezione": "o",
    "preposizione": "o", "congiunzione": "o", "pronome": "o",
}


def strip_markup(s):
    s = re.sub(r"<!--.*?-->", "", s)
    s = re.sub(r"<ref[^>]*/>|<ref[^>]*>.*?</ref>", "", s)
    s = re.sub(r"<[^>]+>", "", s)
    return s


# "prima persona singolare … di", "plurale di", "participio passato di":
# the description of an inflected form, not a sense.
FORM_DESCRIPTION = re.compile(
    r"\b(prima|seconda|terza) persona\b|\bparticipio (presente|passato)\b|\bgerundio\b"
    r"|\b(maschile |femminile )?(singolare |plurale )di\b|\b(plurale|femminile) di\b"
)


def parse_sin_line(line, pos):
    """One bullet of a Sinonimi section → (pos, labels, words) or None.

    `pos` is the part of speech carried over from an earlier
    '''(aggettivo)''' header; the bullet may set a new one."""
    labels = []
    # The text before the first synonym is where editors put headers.
    lead = LINK.split(line, maxsplit=1)[0]
    if FORM_DESCRIPTION.search(lead.lower()):
        # "(prima persona singolare … di calciare)": synonyms of an inflected
        # form, which the app reaches through the lemma. Some pages write it
        # without the bold, or without the opening parenthesis («suono»).
        return "skip", None
    # A part of speech in parentheses, bold, italic or plain: "(sostantivo)".
    m = re.match(r"\s*(?:''+)?\s*\(([^)]*)\)\s*(?:''+)?\s*", line)
    if m:
        header = m.group(1).lower().strip(" .")
        first = header.split()[0] if header else ""
        if first in SIN_POS_HEADERS and len(header.split()) <= 2:
            pos = SIN_POS_HEADERS[first]
            line = line[m.end():]
        elif line.lstrip().startswith("'''"):
            # A bold header that is no part of speech describes a form too.
            return "skip", None
    for t in TEMPLATE.findall(line):
        parts = [p.strip() for p in t.split("|")]
        head = parts[0].lower()
        if head in ("term", "glossa") and len(parts) > 1:
            labels.append(parts[1])
        elif head in TEMPLATE_LABELS:
            labels.append(TEMPLATE_LABELS[head])
    line = TEMPLATE.sub(" ", line)
    line = line.replace("'''", "").replace("''", "")
    # Unbalanced parentheses: a label that started on the line before, or one
    # that never closes. Neither part is a synonym.
    if ")" in line and ("(" not in line or line.index(")") < line.index("(")):
        line = line[line.index(")") + 1:]
    if line.count("(") > line.count(")"):
        line = line[: line.rindex("(")]
    leading = True
    words = []
    for chunk in re.split(r"[,;]|\.\s", line):
        chunk = chunk.strip()
        while True:
            m = re.match(r"\(([^()]*)\)\s*", chunk)
            if not m:
                break
            if leading:
                labels.extend(x.strip() for x in m.group(1).split(",") if x.strip())
            chunk = chunk[m.end():]
        chunk = re.sub(r"\([^()]*\)", " ", chunk).strip(" .:")
        if not chunk:
            continue
        leading = False
        links = LINK.findall(chunk)
        rest = LINK.sub("", chunk).strip()
        if links and not rest:
            words.extend((b or a).strip() for a, b in links)
        else:
            words.append(LINK.sub(lambda m: m.group(2) or m.group(1), chunk))
    clean = []
    for w in words:
        w = re.sub(r"\s+", " ", w).strip(" '\"“”«».:")
        if (not w or len(w.split()) > MAX_PHRASE_WORDS or re.search(r"[0-9()\[\]{}<>=|:\"?!]", w)
                or re.search(r"\b(ecc|es|per es|ad es|etc)\b", w) or w.startswith("-")):
            continue
        clean.append(nfc(w))
    labels = [clean_field(nfc(l)).strip(" .:") for l in labels]
    labels = [l for l in labels if l and len(l) <= 40]
    return pos, (labels, list(dict.fromkeys(clean)))


def parse_sin(block):
    groups = []
    pos = None
    for raw in strip_markup(block).split("\n"):
        line = raw.strip()
        if not line.startswith("*"):
            continue
        line = line.lstrip("*:# ").strip()
        new_pos, parsed = parse_sin_line(line, None if pos == "skip" else pos)
        if new_pos == "skip":
            pos = "skip"
            continue
        # A bullet with no header of its own after the synonyms of a form may
        # continue them ("colpisco, spingo") or go back to the headword
        # ("perdita, sconfitta"): italian_lines tells them apart.
        after_form = pos == "skip" and new_pos is None
        if not after_form:
            pos = new_pos
        if not parsed or not parsed[1]:
            continue
        groups.append({"pos": None if after_form else pos, "labels": parsed[0], "words": parsed[1],
                       "after_form": after_form})
    return groups


VERB_FORM = re.compile(
    r"(prima|seconda|terza) persona (singolare|plurale) (?:del(?:l')?\s*)?"
    r"(indicativo|congiuntivo|condizionale|imperativo)\s*(presente|imperfetto|passato remoto|futuro)?"
)
MOOD = {"indicativo": "ind", "congiuntivo": "sub", "condizionale": "cond", "imperativo": "impr"}
TENSE = {"presente": "pres", "imperfetto": "impf", "passato remoto": "past", "futuro": "fut", None: "pres"}
PERSON = {"prima": "1", "seconda": "2", "terza": "3"}
NUMBER = {"singolare": "s", "plurale": "p"}


def form_tags(gloss, kind, form, lemma):
    """Morph-it! tags for the gloss of an inflected-form page, or []."""
    g = gloss.lower()
    if kind == "verb form":
        m = VERB_FORM.search(g)
        if m:
            p, n, mood, tense = m.groups()
            return [f"VER:{MOOD[mood]}+{TENSE[tense]}+{PERSON[p]}+{NUMBER[n]}"]
        m = re.search(r"participio (presente|passato)\s*(maschile|femminile)?\s*(singolare|plurale)?", g)
        if m:
            tense = "pres" if m.group(1) == "presente" else "past"
            num = NUMBER.get(m.group(3), "s")
            genders = {"maschile": ["m"], "femminile": ["f"]}.get(m.group(2), ["m", "f"] if tense == "pres" else ["m"])
            return [f"VER:part+{tense}+{num}+{g_}" for g_ in genders]
        if "gerundio" in g:
            return ["VER:ger+pres"]
        return []
    m = re.search(r"(maschile|femminile)?\s*(singolare|plurale)?\s*di\b", g)
    if not m or not (m.group(1) or m.group(2)):
        return []
    num = NUMBER.get(m.group(2), "s")
    if kind == "sost form":
        return [f"NOUN-?:{num}"] if num == "p" else []
    gender = {"maschile": "m", "femminile": "f"}.get(m.group(1))
    if not gender:
        # "plurale di stanco": the ending says which plural it is.
        if lemma.endswith("o") and form.endswith(("e", "he")):
            gender = "f"
        elif lemma.endswith("o"):
            gender = "m"
    genders = [gender] if gender else ["m", "f"]
    return [f"ADJ:pos+{g_}+{num}" for g_ in genders]


def read_wiktionary(path):
    """→ (synonyms {headword: [group]}, page POS {headword: set}, forms [(form, lemma, tag)])."""
    synonyms, page_pos, forms = {}, {}, []
    ns = None
    with bz2.open(path, "rb") as f:
        for _, el in ET.iterparse(f, events=("end",)):
            tag = el.tag.rsplit("}", 1)[-1]
            if ns is None and "}" in el.tag:
                ns = el.tag.split("}")[0] + "}"
            if tag != "page":
                continue
            title = el.findtext(ns + "title")
            text = el.findtext(f"{ns}revision/{ns}text") or ""
            is_article = el.findtext(ns + "ns") == "0"
            el.clear()
            if not is_article or "{{-it-}}" not in text:
                continue
            parts = LANG_H.split(text)
            for i in range(1, len(parts), 2):
                if parts[i] != "it":
                    continue
                secs = SECTION.split(parts[i + 1])
                kinds = set()
                for j in range(1, len(secs), 2):
                    kind = secs[j].strip()
                    body = secs[j + 1]
                    if kind in POS_SECTIONS:
                        kinds.add(POS_SECTIONS[kind])
                    elif kind in FORM_SECTIONS:
                        kinds.add("form")
                        for line in body.split("\n"):
                            if not line.startswith("#") or line.startswith("#*"):
                                continue
                            links = LINK.findall(line)
                            if not links:
                                continue
                            lemma = nfc(links[-1][0].strip())
                            gloss = LINK.sub(lambda m: m.group(2) or m.group(1), TEMPLATE.sub("", line)).lstrip("# ")
                            for t in form_tags(gloss, kind, title, lemma):
                                forms.append((nfc(title).lower(), lemma.lower(), t))
                    elif kind == "sin":
                        groups = parse_sin(body)
                        if groups:
                            synonyms[nfc(title)] = groups
                page_pos[nfc(title)] = kinds
    return synonyms, page_pos, forms


# ── Morph-it! ─────────────────────────────────────────────────────────────


def read_morphit(path):
    with tarfile.open(path) as tar:
        member = next(m for m in tar.getmembers() if m.name.endswith(".txt") and "morph-it_" in m.name)
        raw = tar.extractfile(member).read().decode("latin-1")
    rows = []
    for line in raw.splitlines():
        parts = line.split("\t")
        if len(parts) == 3 and " " not in parts[0]:
            rows.append((nfc(parts[0]).lower(), nfc(parts[1]).lower(), parts[2]))
    return rows


MORPH_POS = {"VER": "v", "AUX": "v", "MOD": "v", "CAU": "v", "NOUN": "n", "ADJ": "a", "ADV": "r"}


def lemma_pos(rows):
    """{lemma: set of pos} from the lemma rows of the morphology."""
    out = collections.defaultdict(set)
    for form, lemma, tag in rows:
        p = MORPH_POS.get(tag.split(":")[0].split("-")[0])
        if p:
            out[lemma].add(p)
    return out


def build_morph(rows):
    tags = sorted({t for _, _, t in rows})
    tag_id = {t: i for i, t in enumerate(tags)}
    by_lemma = collections.defaultdict(lambda: collections.defaultdict(list))
    for form, lemma, tag in rows:
        if re.search(r"\s", form) or not re.fullmatch(r"[\w'’-]+", lemma):
            continue  # "caldarrosta" → "caldarroste arrosto": not a single form
        if form not in by_lemma[lemma][tag]:
            by_lemma[lemma][tag].append(form)
    lines = []
    for lemma, per_tag in by_lemma.items():
        encoded = []
        for tag, forms in per_tag.items():
            # "affermarono" before "affermaron": the first form is the one
            # the app generates.
            for form in sorted(forms, key=lambda f: -zipf(f, "it")):
                k = 0
                while k < min(len(form), len(lemma)) and form[k] == lemma[k]:
                    k += 1
                encoded.append(f"{base36(tag_id[tag])}.{base36(len(lemma) - k)}.{form[k:]}")
        lines.append(lemma + "\t" + " ".join(encoded))
    return tags, lines


def base36(n):
    digits = "0123456789abcdefghijklmnopqrstuvwxyz"
    s = ""
    while True:
        n, r = divmod(n, 36)
        s = digits[r] + s
        if n == 0:
            return s


# ── Italian groups ────────────────────────────────────────────────────────


def infer_pos(group, page_kinds, lemma_pos_map):
    if group["pos"]:
        return group["pos"]
    content = page_kinds - {"form"}
    if len(content) == 1:
        return next(iter(content))
    votes = collections.Counter()
    for w in group["words"]:
        head = w.split()[0].lower()
        # Sorted: set order changes from run to run, and ties would too.
        for p in sorted(lemma_pos_map.get(w.lower(), ()) or (
            lemma_pos_map.get(head, ()) if head.endswith(("are", "ere", "ire", "rsi")) else ()
        )):
            if not content or p in content:
                votes[p] += 1
    return votes.most_common(1)[0][0] if votes else "-"


def inflected_forms(rows):
    """The forms that are never a lemma: "esausta", "colpisco", "dipendenti"."""
    lemmas = {lemma for _, lemma, _ in rows}
    return {form for form, _, _ in rows if form not in lemmas}


def conjugated_forms(rows):
    """The forms that are only ever a conjugated verb with a person ("batto",
    "sentì"): never a lemma, an infinitive, a participle or a noun."""
    tags = collections.defaultdict(set)
    lemmas = set()
    for form, lemma, tag in rows:
        tags[form].add(tag)
        lemmas.add(lemma)
    finite = re.compile(r"^(VER|AUX|MOD|CAU|ASP):(ind|sub|cond|impr)\+")
    return {f for f, t in tags.items() if f not in lemmas and all(finite.match(x) for x in t)}


def mostly_conjugated(words, conjugated):
    """A group of conjugated forms ("batto, strimpello, percuoto") whose header
    the parser could not read: they are synonyms of a form of a verb, not of
    the headword. (A form page's own synonyms are inflected on purpose, and
    are not checked.)"""
    single = [w.lower() for w in words if " " not in w]
    forms = [w for w in single if w in conjugated]
    return len(forms) >= 2 and len(forms) * 10 >= len(single) * 6


def italian_lines(synonyms, page_pos, lemma_pos_map, lemmas_of_form, conjugated, inflected):
    lower = {}
    for title in synonyms:
        key = title.lower()
        # "Bello" (a surname) must not shadow "bello".
        if key not in lower or title == key:
            lower[key] = title
    neighbours = {k: {w.lower() for g in synonyms[t] for w in g["words"]} for k, t in lower.items()}
    lines = []
    for key, title in lower.items():
        kinds = page_pos.get(title, set())
        if kinds and kinds <= {"form"} and any(l in lower for l in lemmas_of_form.get(key, ())):
            continue  # an inflected form: the app looks up its lemma instead
        scored = []
        form_page = bool(kinds) and kinds <= {"form"}
        for i, g in enumerate(synonyms[title]):
            words = [w for w in g["words"] if w.lower() != key]
            if not words or (not form_page and mostly_conjugated(words, conjugated)):
                continue
            # After the synonyms of a form, a bullet with no header still
            # belongs to that form if it lists inflected words.
            if g.get("after_form") and any(w.lower() in inflected for w in words if " " not in w):
                continue
            reciprocal = sum(1 for w in words if key in neighbours.get(w.lower(), ()))
            marked = any(l.lower().rstrip(".") in MARKED_LABELS for l in g["labels"])
            score = min(reciprocal, 3) - (1.5 if marked else 0) - 0.05 * i
            pos = infer_pos(g, kinds, lemma_pos_map)
            words = rank_words(words, "it")[:MAX_WORDS]
            scored.append((score, f"{pos}|{';'.join(g['labels'])}|{';'.join(clean_field(w) for w in words)}"))
        if scored:
            scored.sort(key=lambda s: -s[0])
            lines.append(clean_field(key) + "\t" + "\t".join(s for _, s in scored))
    return lines


MYTHES_POS = {"s": "n", "agg": "a", "v": "v", "avv": "r"}


def mythes_lines(path):
    lines = path.read_text(encoding="utf-8").split("\n")[1:]
    out, i = [], 0
    while i < len(lines):
        if not lines[i].strip():
            i += 1
            continue
        head, count = lines[i].rsplit("|", 1)
        groups = []
        for sense in lines[i + 1 : i + 1 + int(count)]:
            label, *words = sense.split("|")
            m = re.match(r"\((\w+)\.?\s*([^)]*)\)", label)
            pos = MYTHES_POS.get(m.group(1), "o") if m else "-"
            gloss = m.group(2).strip() if m and m.group(1) not in ("s",) else (m.group(2).split(".", 1)[-1].strip() if m else "")
            words = [clean_field(nfc(w)) for w in words if w and w.lower() != head.lower()]
            if words:
                groups.append(f"{pos}|{clean_field(gloss)}|{';'.join(rank_words(words, 'it')[:MAX_WORDS])}")
        if groups:
            out.append(clean_field(nfc(head).lower()) + "\t" + "\t".join(groups))
        i += 1 + int(count)
    return out


# ── English (Open English WordNet) ────────────────────────────────────────

WN_POS = {"noun": "n", "verb": "v", "adj": "a", "adv": "r"}


def read_oewn(path):
    files = {}
    with zipfile.ZipFile(path) as z:
        for name in z.namelist():
            base = name.rsplit("/", 1)[-1]
            if base.startswith(("data.", "index.")) or base.endswith(".exc"):
                files[base] = z.read(name).decode("utf-8")
    synsets = {}
    for pos in WN_POS:
        for line in files[f"data.{pos}"].splitlines():
            if line.startswith(" ") or len(line.split()) < 4:
                continue
            head, _, gloss = line.partition("|")
            p = head.split()
            n_words = int(p[3], 16)
            words = [re.sub(r"\([a-z]+\)$", "", p[4 + 2 * i]).replace("_", " ") for i in range(n_words)]
            k = 4 + 2 * n_words
            pointers = []
            for i in range(int(p[k])):
                symbol, offset, ppos, _ = p[k + 1 + 4 * i : k + 5 + 4 * i]
                pointers.append((symbol, offset + ppos.replace("s", "a")))
            # The first clause of the definition, without its examples.
            short = re.split(r";\s*\"|;", gloss.strip())[0].strip()
            if len(short) > 70:
                short = short[:67].rsplit(" ", 1)[0] + "…"
            synsets[p[0] + p[2].replace("s", "a")] = (words, pointers, short)
    index = []
    for pos, c in WN_POS.items():
        for line in files[f"index.{pos}"].splitlines():
            if line.startswith(" "):
                continue
            p = line.split()
            n_synsets, n_ptr = int(p[2]), int(p[3])
            offsets = p[4 + n_ptr + 2 : 4 + n_ptr + 2 + n_synsets]
            index.append((p[0].replace("_", " "), c, [o + c for o in offsets]))
    # The licence heads every data file ("  1 This software and database…").
    license_lines = []
    for line in files["data.noun"].splitlines():
        if not line.startswith("  "):
            break
        license_lines.append(re.sub(r"^\s*\d+ ?", "", line).rstrip())
    exceptions = []
    for pos, c in WN_POS.items():
        for line in files.get(f"{pos}.exc", "").splitlines():
            p = line.split()
            for lemma in p[1:]:
                exceptions.append(f"{p[0].replace('_', ' ')}\t{lemma.replace('_', ' ')}\t{c}")
    return synsets, index, exceptions, "\n".join(license_lines).strip()


def english_lines(synsets, index):
    per_key = collections.defaultdict(list)
    for lemma, c, offsets in index:
        # Long technical compounds ("abdominal aortic aneurysm") are not what a
        # writer looks up, and would double the size of the file.
        if re.search(r"\d", lemma) or (re.search(r"[ \-]", lemma) and zipf(lemma, "en") < 2.5):
            continue
        groups = []
        for off in offsets[:12]:
            if off not in synsets:
                continue
            words, pointers, gloss = synsets[off]
            if not any(w.lower() == lemma and not w[:1].isupper() for w in words):
                continue  # only a proper noun here ("Bank", "Hague")
            own = [w for w in words if w.lower() != lemma]
            near = []
            for symbol, target in pointers:
                if symbol == "&" and target in synsets:  # similar adjectives
                    near.extend(synsets[target][0])
            broader = []
            if len(own) + len(near) < 3:
                for symbol, target in pointers:
                    if symbol in ("@", "@i") and target in synsets:
                        broader.extend(synsets[target][0])
                        break
            ranked = rank_words(list(dict.fromkeys(own)), "en") + rank_words(
                [w for w in dict.fromkeys(near) if w.lower() != lemma and w not in own], "en")
            ranked = ranked[:MAX_WORDS]
            ranked += ["^" + w for w in rank_words(list(dict.fromkeys(broader)), "en")[:6] if w.lower() != lemma]
            if ranked:
                groups.append(f"{c}|{clean_field(gloss)}|{';'.join(w if w.startswith('^') else clean_field(w) for w in ranked)}")
        if groups:
            per_key[clean_field(lemma.lower())].extend(groups)
    return [k + "\t" + "\t".join(v) for k, v in per_key.items()]


# ── Main ──────────────────────────────────────────────────────────────────


NOTICE = """# Thesaurus data

These files are read by Lettera's thesaurus. They are data, not code, and each
keeps the licence of the source it was built from (scripts/thesaurus/build.py).

| File | Source | Licence |
|---|---|---|
| it.syn | Italian Wiktionary (dump {wikt_date}), "Sinonimi" sections — https://it.wiktionary.org | CC BY-SA 4.0 — https://creativecommons.org/licenses/by-sa/4.0/ |
| it.morph | Morph-it! 0.4.8, Marco Baroni and Eros Zanchetta — https://docs.sslmit.unibo.it/doku.php?id=resources:morph-it ; inflected-form pages of the Italian Wiktionary | CC BY-SA 2.0 (Morph-it!; also LGPL) — https://creativecommons.org/licenses/by-sa/2.0/ ; CC BY-SA 4.0 (Wiktionary) |
| en.syn, en.morph | Open English WordNet 2025 — https://en-word.net ; based on Princeton WordNet | CC BY 4.0 — https://creativecommons.org/licenses/by/4.0/ ; WordNet License (below) |
| it-mythes.syn | Italian thesaurus for MyThes 5.1.1 (LibreOffice / LibreItalia), https://github.com/LibreOffice/dictionaries | GPL-3.0-only |

Word order within each sense uses frequencies from wordfreq {wordfreq} by Robyn Speer
(https://github.com/rspeer/wordfreq), whose data is CC BY-SA 4.0.

it.syn, it.morph, it-mythes.syn are adaptations of share-alike material and are
distributed under the same licences.

## Open English WordNet and Princeton WordNet licence

{wordnet_license}
"""


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cache", type=Path, default=HERE / "cache", help="where the sources are downloaded")
    args = ap.parse_args()
    import importlib.metadata
    if importlib.metadata.version("wordfreq") != WORDFREQ_VERSION:
        sys.exit(f"wordfreq {WORDFREQ_VERSION} is required, so that the order is reproducible")
    args.cache.mkdir(parents=True, exist_ok=True)

    print("Italian Wiktionary…", file=sys.stderr)
    synonyms, page_pos, wikt_forms = read_wiktionary(fetch("wiktionary", args.cache))
    print("Morph-it!…", file=sys.stderr)
    morph_rows = read_morphit(fetch("morphit", args.cache))
    # Wiktionary's own forms only fill in what Morph-it! lacks for a lemma and tag.
    known = {(l, t) for _, l, t in morph_rows}
    noun_gender = {}
    for _, l, t in morph_rows:
        if t.startswith("NOUN-") and t.endswith(":s"):
            noun_gender.setdefault(l, t.split(":")[0])
    extra = []
    for form, lemma, tag in wikt_forms:
        if tag.startswith("NOUN-?"):
            tag = tag.replace("NOUN-?", noun_gender.get(lemma, "NOUN-?"))
        if (lemma, tag) not in known:
            extra.append((form, lemma, tag))
    rows = morph_rows + extra
    print(f"  {len(morph_rows)} Morph-it! forms, {len(extra)} more from Wiktionary", file=sys.stderr)
    lemma_pos_map = lemma_pos(rows)

    lemmas_of_form = collections.defaultdict(set)
    for form, lemma, _ in rows:
        lemmas_of_form[form].add(lemma)
    write("it.syn", "syn", "it", italian_lines(synonyms, page_pos, lemma_pos_map, lemmas_of_form, conjugated_forms(rows),
                                         inflected_forms(rows)))
    tags, morph_lines = build_morph(rows)
    write("it.morph", "morph", "it", morph_lines, preamble=["T\t" + "\t".join(tags)])

    print("Open English WordNet…", file=sys.stderr)
    synsets, index, exceptions, wordnet_license = read_oewn(fetch("oewn", args.cache))
    write("en.syn", "syn", "en", english_lines(synsets, index))
    write("en.morph", "morph", "en", exceptions)

    print("MyThes…", file=sys.stderr)
    write("it-mythes.syn", "syn", "it", mythes_lines(fetch("mythes", args.cache)))
    (OUT / "NOTICE.md").write_text(NOTICE.format(
        wikt_date=SOURCES["wiktionary"][0].split("/")[-2], wordfreq=WORDFREQ_VERSION,
        wordnet_license=wordnet_license))


if __name__ == "__main__":
    main()
