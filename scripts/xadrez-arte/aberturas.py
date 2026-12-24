#!/usr/bin/env python3
"""Turns the opening tables of lichess-org/chess-openings (CC0) into the list
the app reads: "<uci moves>\\t<name in Portuguese>", sorted by moves.

Usage: aberturas.py <folder with a.tsv ... e.tsv> <out.tsv>   (needs python-chess)
"""
import io
import re
import sys

import chess.pgn

FAMILIAS = {
    "Sicilian Defense": "Defesa Siciliana", "Ruy Lopez": "Ruy López", "French Defense": "Defesa Francesa",
    "Queen's Gambit Declined": "Gambito da Dama Recusado", "Queen's Gambit Accepted": "Gambito da Dama Aceito",
    "Queen's Gambit": "Gambito da Dama", "Italian Game": "Abertura Italiana", "English Opening": "Abertura Inglesa",
    "King's Gambit Accepted": "Gambito do Rei Aceito", "King's Gambit Declined": "Gambito do Rei Recusado",
    "King's Gambit": "Gambito do Rei", "King's Indian Defense": "Defesa Índia do Rei",
    "King's Indian Attack": "Ataque Índio do Rei", "Nimzo-Indian Defense": "Defesa Nimzoíndia",
    "Queen's Pawn Game": "Peão da Dama", "Queen's Indian Defense": "Defesa Índia da Dama",
    "Semi-Slav Defense": "Defesa Semieslava", "Slav Defense": "Defesa Eslava", "Dutch Defense": "Defesa Holandesa",
    "Scotch Game": "Partida Escocesa", "Indian Defense": "Defesa Índia", "Petrov's Defense": "Defesa Petrov",
    "Four Knights Game": "Quatro Cavalos", "Three Knights Opening": "Três Cavalos",
    "Scandinavian Defense": "Defesa Escandinava", "Vienna Game": "Partida Vienense", "Vienna Gambit": "Gambito Vienense",
    "Bishop's Opening": "Abertura do Bispo", "Modern Defense": "Defesa Moderna", "King's Pawn Game": "Peão do Rei",
    "King's Pawn Opening": "Peão do Rei", "King's Knight Opening": "Cavalo do Rei",
    "Pterodactyl Defense": "Defesa Pterodáctilo", "Catalan Opening": "Abertura Catalã",
    "Polish Opening": "Abertura Polonesa", "Bogo-Indian Defense": "Defesa Bogoíndia",
    "Hungarian Opening": "Abertura Húngara", "Center Game": "Partida do Centro", "Latvian Gambit": "Gambito Letão",
    "Latvian Gambit Accepted": "Gambito Letão Aceito", "Old Indian Defense": "Defesa Índia Antiga",
    "Rat Defense": "Defesa do Rato", "English Defense": "Defesa Inglesa", "Lion Defense": "Defesa do Leão",
    "London System": "Sistema Londres", "Danish Gambit": "Gambito Dinamarquês",
    "Danish Gambit Accepted": "Gambito Dinamarquês Aceito", "Elephant Gambit": "Gambito Elefante",
    "Portuguese Opening": "Abertura Portuguesa", "Mexican Defense": "Defesa Mexicana",
    "Kangaroo Defense": "Defesa Canguru", "Hippopotamus Defense": "Defesa Hipopótamo",
    "Amazon Attack": "Ataque da Amazona", "Sodium Attack": "Ataque Sódio",
}
TIPOS = {"Defense": "Defesa", "Opening": "Abertura", "Attack": "Ataque", "Gambit": "Gambito", "Game": "Partida",
         "System": "Sistema", "Variation": "Variante", "Line": "Linha", "Countergambit": "Contragambito",
         "Formation": "Formação"}
INTEIRAS = {"Classical Variation": "Variante Clássica", "Modern Variation": "Variante Moderna",
            "Exchange Variation": "Variante das Trocas", "Advance Variation": "Variante do Avanço",
            "Closed": "Fechada", "Open": "Aberta", "Closed Variation": "Variante Fechada",
            "Open Variation": "Variante Aberta", "Main Line": "Linha Principal", "Two Knights Defense": "Dois Cavalos",
            "Four Knights Variation": "Quatro Cavalos", "Dragon Variation": "Variante do Dragão",
            "Fianchetto Variation": "Variante do Fianqueto", "Giuoco Piano": "Giuoco Piano",
            "Evans Gambit": "Gambito Evans", "Berlin Defense": "Defesa Berlinense",
            "Two Knights Variation": "Dois Cavalos", "Anti-Fried Liver Defense": "Defesa Antifegatello",
            "Orthodox Defense": "Defesa Ortodoxa", "Tartakower Defense": "Defesa Tartakower"}
COMUNS = re.compile(r"\b(Accepted|Declined|Old|Knights?|Pawns?|Bishops?|Queens?|Kings?|Rooks?|Double|Early|with|and|the|of|"
                    r"Closed|Open|Modern|Classical|Exchange|Reversed|Center|Wing|Normal|Main|Quiet|Delayed|Deferred|"
                    r"Anti|English|French|Dutch|Indian|Polish|Swedish|Hungarian|Russian|Scotch|Italian|Spanish|"
                    r"Accelerated|Hyperaccelerated|Dragon|Four|Two|Three|Six|Five|Seven|Big|Little|Symmetrical)\b")


def traduz(parte, familia):
    if parte in (FAMILIAS if familia else INTEIRAS):
        return (FAMILIAS if familia else INTEIRAS)[parte]
    fim = ""
    for en, pt in ((" Accepted", " Aceito"), (" Declined", " Recusado")):
        if parte.endswith(en):
            parte, fim = parte[: -len(en)], pt
    nome, _, tipo = parte.rpartition(" ")
    nome = nome.replace("'s", "")
    if tipo not in TIPOS or not nome or COMUNS.search(nome):
        return None
    return f"{TIPOS[tipo]} {nome}{fim}"


saida = {}
for letra in "abcde":
    for linha in open(f"{sys.argv[1]}/{letra}.tsv", encoding="utf-8").read().splitlines()[1:]:
        _, nome, pgn = linha.split("\t")[:3]
        familia, _, resto = nome.partition(":")
        pt = traduz(familia, True) or familia
        variante = traduz(resto.split(",")[0].strip(), False) if resto else None
        jogo = chess.pgn.read_game(io.StringIO(pgn))
        lances = " ".join(m.uci() for m in jogo.mainline_moves())
        saida.setdefault(lances, f"{pt}: {variante}" if variante else pt)
with open(sys.argv[2], "w", encoding="utf-8") as f:
    f.writelines(f"{l}\t{saida[l]}\n" for l in sorted(saida))
print(len(saida), "openings")
