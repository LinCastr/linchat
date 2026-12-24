"""Renders the square behind the chess game (own art).

blender -b --factory-startup -P praca.py -- <output.png> [width] [samples]
"""
import math
import random
import sys

import bpy
from mathutils import Vector, noise

args = sys.argv[sys.argv.index("--") + 1:]
SAIDA = args[0]
LARGO = int(args[1]) if len(args) > 1 else 2400
AMOSTRAS = int(args[2]) if len(args) > 2 else 160
R = random.Random(47)

bpy.ops.wm.read_factory_settings(use_empty=True)
cena = bpy.context.scene


def srgb(h):
    c = [(h >> s & 255) / 255 for s in (16, 8, 0)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c) + (1.0,)


def material(nome, a, b=None, escala=3.0, aspero=0.9, relevo=0.0, brilho=0.0):
    """Two colors mixed by noise, with an optional grainy bump."""
    m = bpy.data.materials.new(nome)
    m.use_nodes = True
    n, l = m.node_tree.nodes, m.node_tree.links
    p = n["Principled BSDF"]
    p.inputs["Roughness"].default_value = aspero
    p.inputs["Specular IOR Level"].default_value = 0.15
    p.inputs["Base Color"].default_value = srgb(a)
    if brilho:
        p.inputs["Emission Color"].default_value = srgb(a)
        p.inputs["Emission Strength"].default_value = brilho
    if b is not None:
        co = n.new("ShaderNodeTexCoord")
        ru = n.new("ShaderNodeTexNoise")
        ru.inputs["Scale"].default_value = escala
        ru.inputs["Detail"].default_value = 5
        ra = n.new("ShaderNodeValToRGB")
        ra.color_ramp.elements[0].position, ra.color_ramp.elements[1].position = 0.38, 0.62
        ra.color_ramp.elements[0].color, ra.color_ramp.elements[1].color = srgb(a), srgb(b)
        l.new(co.outputs["Object"], ru.inputs["Vector"])
        l.new(ru.outputs["Fac"], ra.inputs["Fac"])
        l.new(ra.outputs["Color"], p.inputs["Base Color"])
        if relevo:
            r2 = n.new("ShaderNodeTexNoise")
            r2.inputs["Scale"].default_value = escala * 9
            bu = n.new("ShaderNodeBump")
            bu.inputs["Strength"].default_value = relevo
            bu.inputs["Distance"].default_value = 0.12
            l.new(co.outputs["Object"], r2.inputs["Vector"])
            l.new(r2.outputs["Fac"], bu.inputs["Height"])
            l.new(bu.outputs["Normal"], p.inputs["Normal"])
    return m


GRAMA = material("grama", 0x2E4C52, 0x456B68, 0.16, relevo=0.3)
FOLHA = [
    material("verde", 0x3A6A60, 0x5A8C78, 1.1, relevo=0.28),
    material("oliva", 0x55715E, 0x7D9174, 1.1, relevo=0.28),
    material("mata", 0x2A4C5A, 0x3E6A72, 1.1, relevo=0.28),
]
IPE_AMARELO = material("ipe amarelo", 0xE9A820, 0xFFD54A, 1.6, relevo=0.45)
IPE_ROSA = material("ipe rosa", 0xB8569B, 0xE58CC4, 1.6, relevo=0.45)
TRONCO = material("tronco", 0x5A3F38, 0x7A5648, 4.0)
CAMINHO = material("caminho", 0x8A8794, 0xA5A0AA, 1.2, relevo=0.3)
MEIO_FIO = material("meio-fio", 0xB9B6C2)
PEDRA = material("pedra", 0x7D7F96, 0x9FA0B2, 1.5, relevo=0.3)
CONCRETO = material("concreto", 0xB9B4AE, 0xCFCAC2, 3.0, relevo=0.2)
MADEIRA = material("madeira", 0xB5673A, 0xCB7F4B, 5.0)
FERRO = material("ferro", 0x2C3A44)
AGUA = material("agua", 0x2B3B5C, 0x3F5680, 0.35, aspero=0.1)
VITORIA = material("vitoria-regia", 0x5FA35A, 0x83BF69, 3.0)
FLOR = [material("flor " + str(i), c) for i, c in enumerate((0xF7F1DF, 0xF08FB0, 0xF6C945, 0xA98BE0))]
CLARA, ESCURA = material("casa clara", 0xE4E8F0), material("casa escura", 0x3A4560)
LUZ = material("lampada", 0xFFD98A, brilho=12.0)
TIJOLO = material("tijolo", 0xA9594A, 0xC0705A, 3.0)


def poe(obj, mat, liso=False):
    obj.data.materials.append(mat)
    if liso:
        for f in obj.data.polygons:
            f.use_smooth = True
    return obj


def bola(em, raio, mat, escala=(1, 1, 1), sub=4, baguncado=0.12, liso=True):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=sub, radius=raio, location=em)
    o = bpy.context.object
    o.scale = escala
    o.rotation_euler.z = R.uniform(0, 6)
    semente = Vector((R.uniform(0, 99), R.uniform(0, 99), R.uniform(0, 99)))
    for v in o.data.vertices:
        d = noise.noise(v.co / raio * 1.3 + semente) * baguncado + noise.noise(v.co / raio * 5 + semente) * baguncado * 0.35
        v.co *= 1 + d
    return poe(o, mat, liso)


def cilindro(em, raio, alto, mat, topo=None, lados=14, rot=(0, 0, 0)):
    bpy.ops.mesh.primitive_cone_add(vertices=lados, radius1=raio, radius2=raio if topo is None else topo, depth=alto,
                                    location=em, rotation=rot)
    return poe(bpy.context.object, mat, lados > 10)


def caixa(em, tam, mat, rot=(0, 0, 0), canto=0.03):
    bpy.ops.mesh.primitive_cube_add(size=1, location=em, rotation=rot)
    o = bpy.context.object
    o.scale = tam
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    b = o.modifiers.new("canto", "BEVEL")
    b.width, b.segments = canto, 2
    return poe(o, mat)


MOLDES = {}


def copia(chave, faz, em, escala, rot=(0, 0, 0)):
    """Thousands of small things share one mesh; `bpy.ops` for each is slow."""
    if chave not in MOLDES:
        o = faz()
        MOLDES[chave] = o.data
        bpy.data.objects.remove(o)
    o = bpy.data.objects.new(chave[0], MOLDES[chave])
    o.location, o.scale, o.rotation_euler = em, escala, rot
    cena.collection.objects.link(o)
    return o


def fio(em, raio, alto, mat, topo=0.0, rot=(0, 0, 0)):
    copia(("fio", topo, mat.name), lambda: cilindro((0, 0, 0), 1, 1, mat, topo, 4), em, (raio, raio, alto), rot)


def copa(x, y, raio, mat, alto=2.2):
    cilindro((x, y, alto / 2), raio * 0.13, alto, TRONCO, raio * 0.09, 9)
    bola((x, y, alto + raio * 0.62), raio, mat, (1, 1, 0.86), 5, 0.1)


def ipe(x, y, raio, mat, alto=2.8):
    """Several tufts of flowers over a bent trunk, and petals on the grass."""
    cilindro((x, y, alto / 2), raio * 0.12, alto, TRONCO, raio * 0.07, 9, (0.06, 0.05, 0))
    for i in range(11):
        a, d = i * 2.4, raio * (0.72 if i else 0.0) * math.sqrt((i % 6 + 1) / 6)
        z = alto + raio * (0.75 - 0.09 * (i % 6))
        bola((x + math.cos(a) * d, y + math.sin(a) * d, z), raio * R.uniform(0.44, 0.6), mat, (1, 1, 0.8), 4, 0.24)
    for _ in range(170):
        a, d = R.uniform(0, 6.28), raio * 1.75 * math.sqrt(R.random())
        petala(x + math.cos(a) * d, y + math.sin(a) * d, mat)


def petala(x, y, mat):
    def faz():
        bpy.ops.mesh.primitive_circle_add(vertices=5, radius=1, fill_type="NGON")
        return poe(bpy.context.object, mat)
    t = R.uniform(0.035, 0.075)
    copia(("petala", mat.name), faz, (x, y, 0.09), (t, t, t), (R.uniform(-0.5, 0.5), R.uniform(-0.5, 0.5), R.uniform(0, 6)))


def pinheiro(x, y, t):
    cilindro((x, y, t * 0.3), t * 0.09, t * 0.6, TRONCO, lados=8)
    for i in range(4):
        cilindro((x, y, t * (0.75 + 0.48 * i)), t * (0.82 - 0.18 * i), t * 0.8, FOLHA[2], 0.0, 9, (0, 0, R.uniform(0, 3)))


def moita(x, y, t, mat):
    for i in range(4):
        a = i * 1.7 + R.random()
        bola((x + math.cos(a) * t * 0.5, y + math.sin(a) * t * 0.5, t * 0.4), t * R.uniform(0.5, 0.75), mat, (1, 1, 0.85), 3, 0.35)


def capim(x, y, t, mat):
    for _ in range(9):
        a = R.uniform(0, 6.28)
        fio((x + math.cos(a) * t * 0.2, y + math.sin(a) * t * 0.2, t * 0.45), t * 0.07, t, mat,
            rot=(math.sin(a) * -0.5, math.cos(a) * 0.5, 0))


def pedra(x, y, t):
    bola((x, y, t * 0.25), t, PEDRA, (1.2, 0.9, 0.7), 2, 0.4, liso=False)


def fita(pontos, largura, z, mat, nome):
    """A smooth band over the grass that follows the points."""
    c = bpy.data.curves.new(nome, "CURVE")
    c.dimensions = "2D"
    s = c.splines.new("NURBS")
    s.points.add(len(pontos) - 1)
    for q, (x, y) in zip(s.points, pontos):
        q.co = (x, y, 0, 1)
    s.use_endpoint_u = True
    s.order_u = 4
    s.resolution_u = 24
    c.extrude = largura / 2
    c.twist_mode = "Z_UP"
    o = bpy.data.objects.new(nome, c)
    cena.collection.objects.link(o)
    # An extruded 2D curve stands up; rebuild it lying on the ground instead.
    dep = bpy.context.evaluated_depsgraph_get()
    linha = [v.co.copy() for v in o.evaluated_get(dep).to_mesh().vertices if v.co.z > 0]
    bpy.data.objects.remove(o)
    vs, fs = [], []
    for i, p in enumerate(linha):
        d = (linha[min(i + 1, len(linha) - 1)] - linha[max(i - 1, 0)]).normalized()
        n = Vector((-d.y, d.x, 0)) * (largura / 2 + noise.noise(p * 0.8) * 0.06)
        vs += [(p.x - n.x, p.y - n.y, z), (p.x + n.x, p.y + n.y, z)]
        if i:
            fs.append((2 * i - 2, 2 * i - 1, 2 * i + 1, 2 * i))
    m = bpy.data.meshes.new(nome)
    m.from_pydata(vs, [], fs)
    ob = bpy.data.objects.new(nome, m)
    cena.collection.objects.link(ob)
    return poe(ob, mat)


def banco(x, y, giro):
    def em(dx, dy, z):
        c, s = math.cos(giro), math.sin(giro)
        return (x + dx * c - dy * s, y + dx * s + dy * c, z)
    for i in range(4):
        caixa(em(0, -0.36 + i * 0.2, 0.62), (2.3, 0.15, 0.08), MADEIRA, (0, 0, giro))
    for i in range(3):
        caixa(em(0, 0.42 + i * 0.07, 0.84 + i * 0.21), (2.3, 0.07, 0.15), MADEIRA, (-0.3, 0, giro))
    for lado in (-0.9, 0.9):
        caixa(em(lado, 0, 0.3), (0.1, 0.75, 0.6), FERRO, (0, 0, giro))
        caixa(em(lado, 0.46, 0.8), (0.08, 0.08, 0.95), FERRO, (-0.3, 0, giro))


def mesa(x, y, giro, jogo=()):
    """Concrete chess table with four stools."""
    cilindro((x, y, 0.42), 0.26, 0.84, CONCRETO, 0.2)
    cilindro((x, y, 0.9), 0.98, 0.13, CONCRETO, lados=40)
    c, s = math.cos(giro), math.sin(giro)
    casa = 0.155
    for i in range(8):
        for j in range(8):
            dx, dy = (i - 3.5) * casa, (j - 3.5) * casa
            caixa((x + dx * c - dy * s, y + dx * s + dy * c, 0.972), (casa, casa, 0.02), CLARA if (i + j) % 2 else ESCURA, (0, 0, giro), 0.002)
    for i, j, mat, t in jogo:
        dx, dy = (i - 3.5) * casa, (j - 3.5) * casa
        px, py = x + dx * c - dy * s, y + dx * s + dy * c
        cilindro((px, py, 0.98 + t / 2), 0.055, t, mat, 0.028, 12)
        bola((px, py, 0.98 + t), 0.045, mat, sub=2, baguncado=0)
    for k in range(4):
        a = giro + k * math.pi / 2
        ex, ey = x + math.cos(a) * 1.5, y + math.sin(a) * 1.5
        cilindro((ex, ey, 0.24), 0.2, 0.48, CONCRETO, 0.17)
        cilindro((ex, ey, 0.52), 0.36, 0.1, CONCRETO, lados=28)


def poste(x, y):
    cilindro((x, y, 0.15), 0.2, 0.3, FERRO)
    cilindro((x, y, 1.8), 0.06, 3.4, FERRO)
    bola((x, y, 3.65), 0.27, LUZ, sub=3, baguncado=0)
    cilindro((x, y, 3.95), 0.3, 0.2, FERRO, 0.04)
    l = bpy.data.lights.new("poste", "POINT")
    l.energy, l.color, l.shadow_soft_size = 1250, (1.0, 0.62, 0.27), 0.3
    o = bpy.data.objects.new("poste", l)
    o.location = (x, y, 3.2)
    cena.collection.objects.link(o)


def pomba(x, y, giro, mat):
    c, s = math.cos(giro), math.sin(giro)
    b = bola((x, y, 0.13), 0.12, mat, (1.6, 0.9, 0.9), 3, 0.02)
    b.rotation_euler = (0, -0.25, giro)
    bola((x + c * 0.17, y + s * 0.17, 0.27), 0.065, mat, sub=2, baguncado=0)
    cilindro((x - c * 0.22, y - s * 0.22, 0.1), 0.07, 0.2, mat, 0.03, 6, (0, -1.4, giro))


# --- The place ------------------------------------------------------------------

bpy.ops.mesh.primitive_grid_add(x_subdivisions=160, y_subdivisions=120, size=1)
chao = bpy.context.object
chao.scale = (90, 60, 1)
bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
poe(chao, GRAMA, True)

LAGO = Vector((13.2, -6.6))
for v in chao.data.vertices:
    p = v.co
    v.co.z = noise.noise(Vector((p.x * 0.16, p.y * 0.16, 0))) * 0.05
    d = math.hypot((p.x - LAGO.x) / 1.5, p.y - LAGO.y)
    if d < 4.2:
        v.co.z -= 0.9 * min(1.0, (4.2 - d) / 1.2)

fita([(-13.6, -14), (-10.6, -8), (-10.8, -4.4), (-8.4, -1.2), (-4.0, 1.2), (0.5, 3.6), (4.5, 7.5), (6.0, 14)], 1.95, 0.052, MEIO_FIO, "borda")
fita([(-13.6, -14), (-10.6, -8), (-10.8, -4.4), (-8.4, -1.2), (-4.0, 1.2), (0.5, 3.6), (4.5, 7.5), (6.0, 14)], 1.6, 0.075, CAMINHO, "caminho")

bpy.ops.mesh.primitive_plane_add(size=1, location=(LAGO.x, LAGO.y, -0.22))
bpy.context.object.scale = (16, 11, 1)
poe(bpy.context.object, AGUA)
for x, y, t in ((11.3, -5.0, 0.55), (12.4, -5.9, 0.4), (14.6, -5.1, 0.62), (10.6, -6.4, 0.36)):
    bpy.ops.mesh.primitive_cylinder_add(vertices=28, radius=t, depth=0.05, location=(x, y, -0.18))
    poe(bpy.context.object, VITORIA)
    bola((x + 0.1, y, -0.05), t * 0.24, FLOR[1], sub=2, baguncado=0.3)
for i in range(26):
    a = i / 26 * 6.283
    x, y = LAGO.x + math.cos(a) * 6.45, LAGO.y + math.sin(a) * 4.3
    pedra(x + R.uniform(-0.2, 0.2), y + R.uniform(-0.2, 0.2), R.uniform(0.25, 0.62))
    if i % 2:
        capim(x + R.uniform(-0.5, 0.5), y + 0.5, R.uniform(0.7, 1.25), FOLHA[R.choice((0, 2))])

mesa(-13.9, 0.9, 0.35, ((2, 1, CLARA, 0.2), (4, 1, CLARA, 0.14), (3, 3, CLARA, 0.14), (5, 0, CLARA, 0.26), (4, 4, ESCURA, 0.14), (2, 6, ESCURA, 0.2), (5, 6, ESCURA, 0.14), (3, 7, ESCURA, 0.26), (6, 6, ESCURA, 0.14)))
mesa(9.4, 2.9, 0.1, ((3, 1, CLARA, 0.26), (4, 3, CLARA, 0.14), (3, 6, ESCURA, 0.26), (4, 5, ESCURA, 0.14)))
banco(-13.0, -4.3, 1.15)
banco(-5.8, 4.4, 0.45)
poste(-8.0, -5.2)
poste(-6.9, 2.4)
poste(6.0, 5.4)
poste(16.6, -0.6)
poste(-16.2, -1.0)

ipe(-17.3, 3.6, 2.5, IPE_AMARELO)
ipe(15.8, 1.6, 2.6, IPE_ROSA)
ipe(-9.6, 8.6, 2.1, IPE_ROSA)
ipe(8.0, 10.6, 2.2, IPE_AMARELO)
copa(-19.8, -3.2, 2.9, FOLHA[0])
copa(-16.6, -7.6, 2.3, FOLHA[1])
copa(-18.8, -10.2, 2.6, FOLHA[0])
copa(-15.0, 7.4, 2.2, FOLHA[0])
copa(-3.4, 11.4, 2.3, FOLHA[0])
copa(1.8, 13.8, 2.1, FOLHA[1])
copa(12.6, 8.2, 2.5, FOLHA[0])
copa(18.6, 6.6, 2.7, FOLHA[1])
copa(20.4, -1.8, 2.4, FOLHA[0])
for x, y, t in ((-21, 8, 2.2), (-12.6, 12, 2.0), (-7, 15, 2.3), (12.4, 13, 2.2), (17, 11.6, 2.4), (22, 11, 2.3), (19.6, 2.9, 1.7), (-23, 1, 2.0), (-18, 13, 2.4)):
    pinheiro(x, y, t)
for x in range(-26, 30, 3):
    copa(x + R.uniform(-1, 1), 18 + R.uniform(-1, 2), R.uniform(2.0, 2.8), FOLHA[R.randrange(3)])

for x, y, t, k in ((-11.6, 3.6, 0.75, 2), (-15.9, -1.6, 0.6, 1), (-8.4, 5.9, 0.7, 0), (-17.4, -4.9, 0.65, 2), (6.7, 8.2, 0.7, 2), (11.8, 4.9, 0.6, 1), (13.4, 3.2, 0.8, 0), (17.9, -0.9, 0.9, 2), (8.0, -8.3, 0.6, 1), (19.4, -4.6, 0.8, 0), (-12.4, -9.4, 0.7, 0), (-1.2, 7.7, 0.6, 1), (3.6, 10.0, 0.6, 0)):
    moita(x, y, t, FOLHA[k])
for x, y, t in ((-11.4, -1.4, 0.45), (-10.9, -1.9, 0.28), (-14.8, 4.2, 0.5), (7.6, -4.6, 0.36), (12.2, 0.6, 0.5), (12.8, 0.2, 0.3), (-4.2, 6.6, 0.4)):
    pedra(x, y, t)
for _ in range(330):
    x, y = R.uniform(-22, 22), R.uniform(-11, 12)
    if math.hypot((x - LAGO.x) / 1.5, y - LAGO.y) > 4.6 and abs(x) > 4.5:
        capim(x, y, R.uniform(0.16, 0.36), FOLHA[R.randrange(3)])
for _ in range(130):
    x, y = R.choice(((-14.5, -2.6), (10.5, 0.2), (-10.8, 5.0), (16.2, -1.9), (-7.4, -7.6)))
    x, y = x + R.gauss(0, 0.8), y + R.gauss(0, 0.6)
    fio((x, y, 0.13), 0.015, 0.26, FOLHA[0], 1.0)
    m, t = FLOR[R.randrange(4)], R.uniform(0.06, 0.1)
    copia(("flor", m.name), lambda m=m: bola((0, 0, 0), 1, m, (1, 1, 1), 2, 0.2), (x, y, 0.28), (t, t, t * 0.6))
BRANCA, CINZA = material("pomba clara", 0xE8E6EC), material("pomba", 0x6B7086)
for x, y, g in ((-9.7, -3.2, 0.4), (-9.0, -2.3, 2.5), (-10.4, -2.4, 4.0), (-8.4, -3.4, 1.2), (-10.6, -6.4, 5.2)):
    pomba(x, y, g, BRANCA if g == 4.0 else CINZA)

# --- Night, with a full moon -------------------------------------------------------------

sol = bpy.data.lights.new("sol", "SUN")
sol.energy, sol.angle, sol.color = 1.15, 0.06, (0.55, 0.66, 1.0)
o = bpy.data.objects.new("sol", sol)
o.rotation_euler = (math.radians(48), math.radians(12), math.radians(-52))
cena.collection.objects.link(o)
mundo = bpy.data.worlds.new("ceu")
mundo.use_nodes = True
mundo.node_tree.nodes["Background"].inputs[0].default_value = srgb(0x4A5AA8)
mundo.node_tree.nodes["Background"].inputs[1].default_value = 0.42
cena.world = mundo

cam = bpy.data.cameras.new("camera")
cam.lens = 37
c = bpy.data.objects.new("camera", cam)
c.location = (0, -27.5, 25)
c.rotation_euler = ((Vector((0, 0.2, 0)) - c.location).to_track_quat("-Z", "Y")).to_euler()
cena.collection.objects.link(c)
cena.camera = c

cena.render.engine = "CYCLES"
cena.cycles.samples = AMOSTRAS
cena.cycles.use_denoising = True
cena.cycles.max_bounces = 5
cena.render.threads_mode, cena.render.threads = "FIXED", 10
cena.render.resolution_x, cena.render.resolution_y = LARGO, round(LARGO / 1.9)
cena.view_settings.view_transform = "Standard"
cena.render.filepath = SAIDA
bpy.ops.render.render(write_still=True)

# The night closes over the far trees and in the corners, down to the colors of the app.
import numpy as np  # noqa: E402

img = bpy.data.images.load(SAIDA)
w, h = img.size
px = np.empty(w * h * 4, dtype=np.float32)
img.pixels.foreach_get(px)
px = px.reshape(h, w, 4)
y, x = np.mgrid[0:h, 0:w].astype(np.float32)
y, x = y / h, x / w * 2 - 1
longe = np.clip((y - 0.42) / 0.62, 0, 1) ** 1.25 * 0.72
canto = np.clip(np.hypot(x * 0.8, y * 2 - 1) - 0.62, 0, 1) * 0.62
nevoa = np.clip(longe + canto, 0, 0.8)[..., None]
noite = np.array([0.085, 0.088, 0.125], dtype=np.float32)
px[..., :3] = px[..., :3] * (1 - nevoa) + (px[..., :3] * 0.25 + noite * 0.8) * nevoa
img.pixels.foreach_set(px.ravel())
img.save()
