#!/usr/bin/env python3
"""Draws the title of the chess activity (own art).

python3 logo.py <Lilita One .ttf> <pieces folder> <output.png>
"""
import io
import subprocess
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

FONTE, PECAS, SAIDA = sys.argv[1:4]
E = 2  # drawn at twice the size
L, A = 1000 * E, 620 * E
NOITE, AZUL = (13, 45, 66), (62, 101, 160)


def letras(texto, tam, meio, y, sobe, cor, aperta=0.0):
    """Each letter on its own, a little turned and out of line."""
    f = ImageFont.truetype(FONTE, tam * E)
    camada = Image.new("RGBA", (L, A))
    larguras = [f.getlength(c) * (1 - aperta) for c in texto]
    x = meio * E - sum(larguras) / 2
    for i, (c, w) in enumerate(zip(texto, larguras)):
        t = Image.new("RGBA", (int(w) + 160 * E, int(tam * 1.7) * E))
        ImageDraw.Draw(t).text((80 * E, 20 * E), c, font=f, fill=cor + (255,))
        giro, dy = sobe[i % len(sobe)]
        t = t.rotate(giro, Image.BICUBIC, center=(80 * E + w / 2, tam * 0.7 * E))
        camada.alpha_composite(t, (round(x) - 80 * E, round((y + dy) * E)))
        x += w
    return camada


def peca(nome, lado, x, y, cor, giro=0):
    svg = open(f"{PECAS}/planas/{nome}-b.svg").read()
    png = subprocess.run(["magick", "-background", "none", "-density", str(72 * lado * E / 100), "svg:-", "png:-"],
                         input=svg.encode(), capture_output=True, check=True).stdout
    p = Image.open(io.BytesIO(png)).convert("RGBA").resize((lado * E, lado * E), Image.LANCZOS)
    tinta = Image.new("RGBA", p.size, cor + (255,))
    tinta.putalpha(p.getchannel("A"))
    camada = Image.new("RGBA", (L, A))
    camada.alpha_composite(tinta.rotate(giro, Image.BICUBIC, expand=True), (x * E, y * E))
    return camada


def contorno(alfa, raio, dy=0):
    m = alfa
    passo = 7
    for _ in range(max(1, round(raio * E / (passo // 2)))):
        m = m.filter(ImageFilter.MaxFilter(passo))
    m = m.filter(ImageFilter.GaussianBlur(7 * E)).point(lambda v: 255 if v > 118 else 0).filter(ImageFilter.GaussianBlur(1.1 * E))
    return ImageChops.offset(m, 0, dy * E) if dy else m


def chapa(alfa, cor):
    c = Image.new("RGBA", (L, A), cor + (0,))
    c.putalpha(alfa)
    return c


camadas = [
    letras("XADREZ", 226, 510, 62, ((3, 6), (-2, -2), (2, 3), (-2, 0), (2, 4), (-4, -3)), (255, 255, 255)),
    letras("NA", 106, 340, 306, ((-4, 2), (3, 0)), (207, 214, 255)),
    letras("PRAÇA", 174, 682, 276, ((-3, 4), (2, 0), (-2, 4), (2, 0), (-3, 2)), (166, 165, 238)),
    peca("rei", 196, 104, 284, (255, 255, 255), 5),
]
junto = Image.new("RGBA", (L, A))
for c in camadas:
    junto.alpha_composite(c)
alfa = junto.getchannel("A")
saida = Image.new("RGBA", (L, A))
saida.alpha_composite(chapa(contorno(alfa, 30, 7), NOITE))
saida.alpha_composite(chapa(contorno(alfa, 11, 5), AZUL))
saida.alpha_composite(junto)
saida = saida.crop(saida.getbbox())
saida.resize((saida.width // E, saida.height // E), Image.LANCZOS).save(SAIDA, optimize=True)
