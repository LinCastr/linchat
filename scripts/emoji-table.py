#!/usr/bin/env python3
"""Writes the emoji table of the app (v2/cliente/assets/emoji/tabela.tsv).

usage: emoji-table.py <gemoji db.json> <Plasma's pt.dict> <output>

Order, categories and :short_names: come from gemoji (MIT); the Portuguese
names and keywords from the CLDR (Unicode License), as KDE ships them.
"""
import json
import struct
import sys
import unicodedata
import zlib

CATEGORIES = [
    ("Pessoas", ["Smileys & Emotion", "People & Body"]),
    ("Natureza", ["Animals & Nature"]),
    ("Comida", ["Food & Drink"]),
    ("Atividades", ["Activities"]),
    ("Viagem", ["Travel & Places"]),
    ("Objetos", ["Objects"]),
    ("Símbolos", ["Symbols"]),
    ("Bandeiras", ["Flags"]),
]

# Words people here search for and the CLDR does not have.
EXTRA = {
    "😂": "kkk", "🤣": "kkk", "💀": "kkk morri", "👍": "joinha curti",
    "🙏": "obrigado por favor", "🤷": "sei la", "🗿": "moai", "🥺": "fofo",
}


def plain(s):
    s = unicodedata.normalize("NFD", s.lower())
    return "".join(c for c in s if not unicodedata.combining(c))


def keywords(path):
    """emoji -> name and keywords. The file is a zlib stream of (length, bytes)
    strings: emoji, name, category (number), count, keywords."""
    data = zlib.decompress(open(path, "rb").read()[4:])
    at = 0

    def number():
        nonlocal at
        (n,) = struct.unpack_from("<I", data, at)
        at += 4
        return n

    def string():
        nonlocal at
        n = number()
        at += n
        return data[at - n : at].decode()

    out = {}
    for _ in range(number()):
        emoji, name = string(), string()
        number()
        out[emoji.replace("\ufe0f", "")] = [name] + [string() for _ in range(number())]
    return out


db, dictionary, output = sys.argv[1:]
words = keywords(dictionary)
emojis = json.load(open(db))
with open(output, "w") as f:
    for name, groups in CATEGORIES:
        f.write(f"#{name}\n")
        for group in groups:
            for e in (e for e in emojis if e.get("category") == group):
                found = {}
                known = words.get(e["emoji"].replace("\ufe0f", ""), [])
                for w in known + [EXTRA.get(e["emoji"], "")]:
                    for part in plain(w).split():
                        found[part] = None
                f.write(f"{e['emoji']}\t{e['aliases'][0]}\t{' '.join(found)}\n")
