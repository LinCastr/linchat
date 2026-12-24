"""The marks of a reviewed move (brilliant, blunder...): a colored disc with a
sign. Writes v2/cliente/assets/xadrez/selos/*.svg.

    python3 scripts/xadrez-arte/selos.py
"""

from pathlib import Path

SAIDA = Path(__file__).resolve().parents[2] / "v2/cliente/assets/xadrez/selos"


def exclama(x):
    return (
        f'<path d="M{x - 1.75} 6.2a1.75 1.75 0 0 1 3.5 0l-.45 7a1.3 1.3 0 0 1-2.6 0z"/>'
        f'<circle cx="{x}" cy="17.6" r="1.75"/>'
    )


def pergunta(x):
    return (
        f'<path d="M{x - 2.9} 8.1a2.95 2.95 0 1 1 4.5 2.5c-1.1.7-1.6 1.2-1.6 2.6" fill="none"'
        ' stroke="#fff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>'
        f'<circle cx="{x}" cy="17.6" r="1.7"/>'
    )


def traco(d):
    return (
        f'<path d="{d}" fill="none" stroke="#fff" stroke-width="2.9"'
        ' stroke-linecap="round" stroke-linejoin="round"/>'
    )


SELOS = {
    "brilhante": ("26c2a3", exclama(8.9) + exclama(15.1)),
    "excelente": ("749bbf", exclama(12)),
    "traicoeiro": ("7b61d9", exclama(7.6) + pergunta(15.2)),
    "livro": (
        "d5a47d",
        '<path d="M11.2 7.9C9.700 6.900 7.600 6.500 5.600 6.700v9.600c2-.2 4.100.2 5.600 1.200z"/>'
        '<path d="M12.800 7.900c1.500-1 3.600-1.400 5.600-1.200v9.600c-2-.2-4.100.2-5.600 1.200z"/>',
    ),
    "melhor": (
        "81b64c",
        '<path d="M12 4.600l2.200 4.700 5.100.6-3.800 3.500 1 5-4.500-2.500-4.500 2.500 1-5-3.800-3.500 5.100-.6z"/>',
    ),
    "otimo": (
        "81b64c",
        '<rect x="5.800" y="10.600" width="2.700" height="7.200" rx=".9"/>'
        '<path d="M9.600 11.300l2.700-5.900c.2-.4.500-.6.900-.6 1.100 0 1.900 1 1.600 2.100l-.7 2.800h3.200'
        'c1.100 0 1.900 1 1.600 2.100l-1.100 4.600c-.2.800-.9 1.400-1.700 1.400H11c-.8 0-1.400-.6-1.400-1.400z"/>',
    ),
    "bom": ("95b776", traco("M7.200 12.600l3.200 3.200 6.500-7")),
    "imprecisao": ("f7c631", pergunta(8.4) + exclama(16.4)),
    "erro": ("ffa459", pergunta(11.900)),
    "perdida": ("ff7769", traco("M8.100 8.100l7.800 7.800M15.900 8.100l-7.800 7.800")),
    "capivarada": (
        "fa412d",
        f'<g transform="translate(1.4 1.4) scale(.88)">{pergunta(7.5)}{pergunta(16.500)}</g>',
    ),
}

SAIDA.mkdir(parents=True, exist_ok=True)
for nome, (cor, sinal) in SELOS.items():
    (SAIDA / f"{nome}.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">'
        f'<circle cx="12" cy="12" r="12" fill="#{cor}"/>'
        f'<g fill="#fff">{sinal}</g></svg>\n'
    )
