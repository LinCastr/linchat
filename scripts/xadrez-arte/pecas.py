#!/usr/bin/env python3
"""Draws the three sets of chess pieces (own art): python3 pecas.py <output folder>."""
import pathlib
import sys

# --- Simple figures: the flat set and the classic one ------------------------------

BASE = '<path d="M27 76Q27 74 29 74H71Q73 74 73 76L76 85H24Z"/>'
ARO = '<path fill="{aro}" d="M24 85H76V88Q76 90 74 90H26Q24 90 24 88Z"/>'

PECAS = {
    "peao": '<circle cx="50" cy="38" r="15.500"/><path d="M43 48C42 60 37 67 33 75H67C63 67 58 60 57 48Z"/>' + BASE,
    "torre": '<path d="M27 20Q27 18 29 18H37Q39 18 39 20V26H45V20Q45 18 47 18H53Q55 18 55 20V26H61V20Q61 18 63 18H71Q73 18 73 20V34L66 42L68 75H32L34 42L27 34Z"/>' + BASE,
    "bispo": '<path d="M53 13C64 24 70 38 66 50C64 56 60 58 59 61C61 67 65 71 68 75H32C35 71 39 67 41 61C40 58 36 56 34 50C30 36 38 23 47 13Q50 10 53 13Z"/>'
    '<path fill="none" stroke="{corte}" stroke-width="4.500" stroke-linecap="round" d="M57 27L48 42"/>' + BASE,
    "dama": '<path d="M16 28Q18 24 22 27L35 41L46 16Q50 10 54 16L65 41L78 27Q82 24 84 28Q85 30 84 32L68 60Q66 66 71 75H29Q34 66 32 60L16 32Q15 30 16 28Z"/>' + BASE,
    "rei": '<path d="M46 9Q46 7 48 7H52Q54 7 54 9V14H59Q61 14 61 16V20Q61 22 59 22H54V31C62 25 80 26 80 41C80 51 70 57 68 63Q67 69 71 75H29Q33 69 32 63C30 57 20 51 20 41C20 26 38 25 46 31V22H41Q39 22 39 20V16Q39 14 41 14H46Z"/>'
    + BASE,
    "cavalo": '<path d="M36 12Q37 9 40 11L49 18C67 19 78 36 75 57C74 65 71 70 70 75H33C31 63 41 57 45 48C39 51 34 52 31 56Q28 60 24 57L19 51Q17 48 19 45C24 39 27 32 32 26L36 21Z"/>'
    '<circle fill="{corte}" cx="42" cy="31" r="3"/>' + BASE,
}

# --- Tournament figures, with collars and a wide foot ------------------------------

PE = '<path d="M29 77h42q3 0 3 3v2h3q4 0 4 4v3q0 3-3 3H22q-3 0-3-3v-3q0-4 4-4h3v-2q0-3 3-3z"/>'
GOLA = '<rect x="35" y="{y}" width="30" height="7" rx="3.5"/>'


def saia(y):
    """The flared body between the collar and the base."""
    return f'<path d="M41 {y}C41 {y + (77 - y) * .55} 35 69 31 77H69C65 69 59 {y + (77 - y) * .55} 59 {y}Z"/>'


TORNEIO = {
    "peao": saia(50) + '<circle cx="50" cy="32" r="14"/>' + GOLA.format(y=45) + PE,
    "torre": '<path d="M35 42L32 77H68L65 42Z"/>'
    '<path d="M27 20q0-3 3-3h6q2 0 2 2v5h7v-5q0-2 2-2h6q2 0 2 2v5h7v-5q0-2 2-2h6q3 0 3 3v14q0 8-8 8H35q-8 0-8-8z"/>' + PE,
    "bispo": saia(56)
    + '<path d="M50 19C61 27 68 36 65 46C63 53 57 55 50 55C43 55 37 53 35 46C32 36 39 27 50 19Z"/>'
    '<circle cx="50" cy="15" r="5.5"/>' + GOLA.format(y=52) + PE
    + '<path class="d" d="M50 32v13M43.500 38.500h13"/>',
    "dama": '<path d="M31 58C38 66 34 71 30 77H70C66 71 62 66 69 58Z"/>'
    '<path d="M19 31L30 60H70L81 31L67 44L64 23L50 40L36 23L33 44Z"/>'
    '<circle cx="18" cy="28" r="5"/><circle cx="35.500" cy="20" r="5"/><circle cx="64.500" cy="20" r="5"/><circle cx="82" cy="28" r="5"/>'
    '<rect x="28" y="57" width="44" height="7" rx="3.5"/>' + PE,
    "rei": '<path d="M46 9h8v6h6v8h-6v9h-8v-9h-6v-8h6z"/>'
    '<path d="M31 58C38 66 34 71 30 77H70C66 71 62 66 69 58Z"/>'
    '<path d="M50 41C46 29 21 25 21 42C21 51 28 54 30 60H70C72 54 79 51 79 42C79 25 54 29 50 41Z"/>'
    '<rect x="28" y="57" width="44" height="7" rx="3.5"/>' + PE,
    "cavalo": '<path d="M34 77C31 63 42 58 46 48C41 52 36 52 32 55C29 59 23 59 20 54C18 50 19 47 22 44C27 38 28 32 32 26'
    'C34 23 36 21 39 19L37 10C43 11 48 14 51 18C68 21 77 37 75 57C74 66 72 71 70 77Z"/>' + PE
    + '<circle class="p" cx="39" cy="31" r="2.600"/><path class="d" d="M56 24C66 30 70 43 68 58"/>',
}


def svg(corpo, defs=""):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{defs}{corpo}</svg>\n'


def plana(corpo, cor):
    """One color, like cut paper, over a darker rim."""
    figura, aro, corte = {"b": ("#f7f5ee", "#b9b4a4", "#a39d8b"), "p": ("#2b3038", "#14171c", "#626b78")}[cor]
    return svg(f'<g fill="{figura}">{(corpo + ARO).format(aro=aro, corte=corte)}</g>')


def classica(corpo, cor):
    """Dark outline around the whole figure and a shade down one side."""
    luz, sombra, linha = {"b": ("#fbfbfa", "#d8d5cf", "#45413c"), "p": ("#625f5b", "#4a4744", "#211f1d")}[cor]
    pe = ARO.replace('fill="{aro}" ', "")
    cheia = (corpo + pe).replace("{corte}", linha)
    so_forma = "".join(p + ">" for p in cheia.split(">") if p and "fill=" not in p)
    detalhe = "".join(p + ">" for p in cheia.split(">") if "fill=" in p)
    return svg(
        f'<g fill="{linha}" stroke="{linha}" stroke-width="7" stroke-linejoin="round">{so_forma}</g>'
        f'<g fill="{sombra}">{so_forma}</g>'
        f'<g clip-path="url(#f)" fill="{luz}"><g transform="translate(-9 -3)">{so_forma}</g></g>{detalhe}'
        f'<path d="M25 85.500H75" stroke="{linha}" stroke-width="2.200"/>',
        f'<defs><clipPath id="f">{so_forma}</clipPath></defs>',
    )


def torneio(corpo, cor):
    """Soft light from above."""
    topo, pe, contorno, detalhe = {"b": ("#ffffff", "#d9d6cf", "#57534c", "#8d877c"), "p": ("#6b6764", "#3a3735", "#1e1c1b", "#a39d98")}[cor]
    corpo = corpo.replace('class="d"', f'fill="none" stroke="{detalhe}" stroke-width="3"')
    corpo = corpo.replace('class="p"', f'fill="{contorno if cor == "b" else detalhe}" stroke="none"')
    return svg(
        f'<g fill="url(#g)" stroke="{contorno}" stroke-width="3.200" stroke-linejoin="round" stroke-linecap="round">{corpo}</g>',
        '<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="100" gradientUnits="userSpaceOnUse">'
        f'<stop offset=".1" stop-color="{topo}"/><stop offset=".95" stop-color="{pe}"/></linearGradient></defs>',
    )


def cena(*partes):
    """Several drawings side by side: (svg, x, y, size, mirrored)."""
    dentro = ""
    for i, (desenho, x, y, tam, espelha) in enumerate(partes):
        desenho = desenho.replace('id="f"', f'id="f{i}"').replace("url(#f)", f"url(#f{i})")
        giro = f"translate({x + tam if espelha else x} {y}) scale({-tam / 100 if espelha else tam / 100} {tam / 100})"
        dentro += f'<g transform="{giro}">{desenho[desenho.index(">") + 1:desenho.rindex("</svg>")]}</g>'
    return svg(dentro)


def ilustracoes(pasta):
    """The three drawings of the first screen."""
    pasta.mkdir(parents=True, exist_ok=True)
    cavalo, peao = PECAS["cavalo"], PECAS["peao"]
    (pasta / "amigos.svg").write_text(cena((classica(cavalo, "p"), 38, 8, 64, False), (classica(cavalo, "b"), -2, 24, 70, True)))
    (pasta / "computador.svg").write_text(svg(
        '<path d="M50 16V8" stroke="#8b93a7" stroke-width="5" stroke-linecap="round"/><circle cx="50" cy="8" r="6" fill="#f0b232"/>'
        '<rect x="4" y="38" width="10" height="24" rx="5" fill="#8b93a7"/><rect x="86" y="38" width="10" height="24" rx="5" fill="#8b93a7"/>'
        '<rect x="12" y="16" width="76" height="66" rx="16" fill="#c9cfdd"/><path d="M12 64V66Q12 82 28 82H72Q88 82 88 66V64Q88 74 72 74H28Q12 74 12 64Z" fill="#9aa2b6"/>'
        '<rect x="21" y="25" width="58" height="42" rx="9" fill="#2f3650"/>'
        '<circle cx="38" cy="43" r="5.500" fill="#8ea2ff"/><circle cx="62" cy="43" r="5.500" fill="#8ea2ff"/>'
        '<path d="M39 55Q50 63 61 55" stroke="#8ea2ff" stroke-width="4" fill="none" stroke-linecap="round"/>'
        '<path d="M36 82H64L68 94H32Z" fill="#9aa2b6"/>'))
    casas = "".join(f'<rect x="{8 + 21 * i}" y="{12 + 21 * j}" width="21" height="21" fill="{"#e3e6f6" if (i + j) % 2 == 0 else "#6c77c4"}"/>' for i in range(4) for j in range(4))
    tabuleiro = svg(f'<rect x="3" y="7" width="94" height="94" rx="9" fill="#3c4470"/>{casas}')
    (pasta / "partidas.svg").write_text(cena((tabuleiro, 0, 4, 94, False), (classica(peao, "b"), 4, 18, 58, False), (classica(peao, "p"), 42, -4, 58, False)))


def main():
    ilustracoes(pathlib.Path(sys.argv[1]).parent / "xadrez")
    for conjunto, figuras, desenha in (("classicas", PECAS, classica), ("planas", PECAS, plana), ("torneio", TORNEIO, torneio)):
        pasta = pathlib.Path(sys.argv[1]) / conjunto
        pasta.mkdir(parents=True, exist_ok=True)
        for nome, corpo in figuras.items():
            for cor in "bp":
                (pasta / f"{nome}-{cor}.svg").write_text(desenha(corpo, cor))


if __name__ == "__main__":
    main()
