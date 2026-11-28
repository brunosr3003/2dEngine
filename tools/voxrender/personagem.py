#!/usr/bin/env python3
"""ROSTOS, CABELOS e CHAPEUS do jogador, cada um no seu arquivo.

O `npcs.py` monta a cabeca inteira numa peca so': pele, olhos, cabelo, barba e
chapeu saem fundidos em `cabeca`. Isso serve pro NPC, que nunca muda. Nao serve
pro jogador, que escolhe cada parte.

Aqui a cabeca sai em TRES arquivos que o cliente empilha (`render3d::Vestimenta`):

    rostos/rosto_NN.vox    objeto `cabeca`  — substitui a cabeca do corpo
    cabelos/cabelo_NN.vox  objeto `cabelo`  — vai POR CIMA, na junta da cabeca
    chapeus/<nome>.vox     objeto `cabelo`  — o mesmo slot; chapeu ganha

# A regra que faz isso funcionar

**O rosto nao tem couro cabeludo.** Se `rosto_02.vox` trouxesse cabeleira
junto, escolher `cabelo_03` poria DOIS cabelos na cabeca. O rosto e' pele,
olhos, nariz, boca, orelha e (no maximo) barba; o cabelo inteiro mora no
arquivo de cabelo.

**A cor nao esta' aqui.** O rosto escreve nos indices 249-252 e o cabelo nos
245-248 — as faixas que o SHADER tinge (`vox::faixa_de`). O que este gerador
escreve na paleta e' so' rascunho: quem manda na cor final e' o tom de pele e
a cor de cabelo que o jogador escolheu. E' por isso que ha' 3 rostos e nao 12.

Uso:  python3 tools/voxrender/personagem.py
"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import molde_corpo as M        # noqa: E402
import npcs as N               # noqa: E402
import chapeus as C            # noqa: E402

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
DEST = os.path.join(RAIZ, "assets", "vox", "personagem")
PELE, CAB, F = M.PELE, M.CABELO, N.F
cx = N.cx


def rosto(o):
    """So' a cabeca: pele, olhos, nariz, boca, orelha e barba. SEM cabelo."""
    h = cx(14, 17, 10, 13, 33, 33, PELE[2])            # pescoco
    h.update(cx(12, 19, 8, 15, 34, 41, PELE[1]))       # a cabeca, 8x8x8
    # olhos
    h[(13, F, 38)] = N.OLHO_BR; h[(14, F, 38)] = N.OLHO
    h[(17, F, 38)] = N.OLHO;    h[(18, F, 38)] = N.OLHO_BR
    # sobrancelha: entra na faixa do CABELO, pra acompanhar a cor escolhida
    for x in (13, 14, 17, 18): h[(x, F, 39)] = CAB[2]
    h[(15, 16, 37)] = PELE[1]; h[(16, 16, 37)] = PELE[1]   # nariz
    h[(15, F, 35)] = N.BOCA; h[(16, F, 35)] = N.BOCA
    for y in (11, 12):                                      # orelhas
        for z in (37, 38): h[(12, y, z)] = PELE[2]; h[(19, y, z)] = PELE[2]
    if o.get("rugas"):
        for (x, z) in ((13, 37), (18, 37), (14, 40), (17, 40)): h[(x, F, z)] = PELE[2]
    if o.get("barba"):
        for x in range(13, 19): h[(x, F, 36)] = CAB[1]      # bigode
        h[(15, F, 36)] = PELE[2]; h[(16, F, 36)] = PELE[2]
        for x in range(12, 20): h[(x, F, 34)] = CAB[1]; h[(x, F, 35)] = CAB[1]
        h[(15, F, 35)] = N.BOCA; h[(16, F, 35)] = N.BOCA
        for y in range(11, 15):
            for z in (34, 35, 36): h[(12, y, z)] = CAB[1]; h[(19, y, z)] = CAB[1]
    elif o.get("bigode"):
        for x in range(13, 19): h[(x, F, 36)] = CAB[1]
        h[(12, F, 35)] = CAB[1]; h[(19, F, 35)] = CAB[1]
    return h


def cabelo(o):
    """So' o cabelo — uma CASCA UM VOXEL FORA do cranio.

    A primeira versao escrevia o cabelo NA superficie da cabeca (topo em
    z=41, nuca em y=8, laterais em x=12/19) — que sao exatamente as camadas
    que a cabeca ja' ocupa. Duas malhas no mesmo plano: a placa de video nao
    tem como decidir qual fica na frente, e o dono viu o cabelo piscando
    entre a cor do cabelo e a da pele.

    A regra que conserta, e que o `docs/ARTE_DO_PERSONAGEM.md` ja' pedia pros
    chapeus: **a casca fica um voxel mais larga que a cabeca em toda volta,
    pra as faces dela nunca pousarem nas faces da cabeca.**

    Cabeca: x 12-19, y 8-15, z 34-41. A casca: x 11/20, y 7, z 42.
    """
    c = {}
    if o.get("careca"):
        # Careca nao e' ausencia de cabelo: e' uma coroa baixa, por fora.
        c.update(cx(11, 20, 7, 7, 35, 38, CAB[2]))
        for z in range(35, 39):
            c[(11, 8, z)] = CAB[2]; c[(20, 8, z)] = CAB[2]
        return c
    # topo: uma camada ACIMA do crânio
    c.update(cx(11, 20, 7, 16, 42, 42, CAB[1]))
    # nuca: uma camada ATRAS
    c.update(cx(11, 20, 7, 7, 35, 42, CAB[1]))
    # laterais: uma coluna de cada lado, por fora
    for y in range(7, 14):
        c[(11, y, 41)] = CAB[1]; c[(20, y, 41)] = CAB[1]
    for y in range(7, 12):
        for z in (38, 39, 40):
            c[(11, y, z)] = CAB[2]; c[(20, y, z)] = CAB[2]
    if o.get("coque"):
        # Atras da nuca, mais pra fora ainda — nao encosta no cranio.
        c.update(cx(14, 17, 5, 6, 39, 42, CAB[1]))
        c.update(cx(15, 16, 4, 4, 40, 41, CAB[2]))
    if o.get("trancas"):
        for z in range(30, 39):
            c[(11, 8, z)] = CAB[2]; c[(20, 8, z)] = CAB[2]
    return c


def sem_cabeca(pecas, cabeca):
    """Tira da peca todo voxel que a CABECA ja' ocupa.

    A cabeca e' macica, entao voxel de chapeu dentro dela e' invisivel — mas
    NAO e' inofensivo: quando os dois estao na mesma malha nao ha' conflito,
    e quando estao em malhas separadas (que e' o caso agora) as faces
    coincidentes brigam. Tirar e' de graca visualmente e acaba com a briga.

    Os chapeus vem do `npcs.py`, onde cabeca e chapeu saiam no MESMO dicionario
    e um simplesmente sobrescrevia o outro. Separados, eles precisam disto.
    """
    return {k: v for k, v in pecas.items() if k not in cabeca}


# (arquivo, opcoes). Tres de cada, como o dono pediu — "tres variacoes mais
# simples de graca, depois criamos coisas mais legais pagas".
ROSTOS = [
    ("rosto_01", {}),                          # liso
    ("rosto_02", {"barba": True}),             # barbado
    ("rosto_03", {"rugas": True, "bigode": True}),  # veterano
]
CABELOS = [
    ("cabelo_01", {}),                # solto
    ("cabelo_02", {"coque": True}),   # coque
    ("cabelo_03", {"trancas": True}), # trancas
]


def grava(pasta, nome, objeto, voxels, paleta):
    if not voxels:
        raise SystemExit(f"{nome}: vazio — o gerador nao escreveu voxel nenhum")
    fora = [p for p in voxels if not (0 <= p[0] < M.W and 0 <= p[1] < M.D and 0 <= p[2] < M.H)]
    if fora:
        raise SystemExit(f"{nome}: {len(fora)} voxels fora da tela {M.W}x{M.D}x{M.H}: {fora[:3]}")
    d = os.path.join(DEST, pasta)
    os.makedirs(d, exist_ok=True)
    caminho = os.path.join(d, f"{nome}.vox")
    with open(caminho, "wb") as f:
        f.write(M.arquivo_cena([(objeto, voxels)], paleta=paleta, camada=objeto))
    print(f"{pasta}/{nome}.vox: {len(voxels)} voxels, objeto '{objeto}'")


# ── as ROUPAS ────────────────────────────────────────────────────────────
#
# Uma skin de roupa sao as DEZ pecas do corpo: cada uma SUBSTITUI a do
# piratinha (`render3d::Vestimenta`). Sai do `npcs.py`, que ja' monta torso,
# bracos e pernas com casaco, colete, ombreira e bota — e' o mesmo corpo, com
# outra roupa.
#
# A pele (maos, pescoco) fica na faixa 249-252 pra o tom escolhido continuar
# valendo: uma roupa que assasse a cor da mao daria mao branca em personagem
# de pele escura.
#
# Each outfit carries its OWN colours (the third field). They all used to be
# written with the bare `N.paleta()`, where the cloth entries (CAMISA, DET,
# CHAPEU...) are (0, 0, 0): every outfit came out black. The order and file
# names match `shared::aparencia::ROUPAS`.
ROUPAS = [
    ("aventureiro", {"colete": True, "manga_arregacada": True},
     {N.CAMISA: (226, 214, 182), N.CAMISA_ESC: (196, 182, 150), N.MANGA: (226, 214, 182),
      N.MANGA_ESC: (196, 182, 150), N.CALCA: (98, 78, 58), N.CALCA_ESC: (76, 60, 44),
      N.BOTA: (112, 74, 44), N.CINTO: (70, 46, 30), N.DET: (126, 88, 52)}),
    ("mercenario", {"casaco": True, "ombreiras": True, "luvas": True},
     {N.CAMISA: (150, 148, 144), N.CAMISA_ESC: (120, 118, 114), N.MANGA: (128, 40, 36),
      N.MANGA_ESC: (98, 30, 28), N.CALCA: (60, 58, 62), N.CALCA_ESC: (44, 42, 46),
      N.BOTA: (40, 34, 32), N.CINTO: (58, 40, 30), N.DET: (128, 40, 36), N.DET2: (84, 26, 24)}),
    ("andarilho", {"tunica": True, "capa": True, "bolsa": True},
     {N.CAMISA: (172, 160, 116), N.CAMISA_ESC: (146, 134, 94), N.MANGA: (172, 160, 116),
      N.MANGA_ESC: (146, 134, 94), N.CALCA: (110, 92, 66), N.CALCA_ESC: (88, 72, 50),
      N.BOTA: (96, 66, 42), N.CINTO: (76, 52, 34), N.CHAPEU: (92, 110, 88),
      N.CHAPEU_ESC: (68, 82, 64), N.DET: (120, 86, 54), N.DET2: (90, 62, 38)}),
    ("capitao", {"casaco": True, "ombreiras": True, "peitoral": True, "capa": True},
     {N.CAMISA: (236, 234, 226), N.CAMISA_ESC: (206, 204, 196), N.MANGA: (36, 52, 98),
      N.MANGA_ESC: (26, 38, 74), N.CALCA: (30, 40, 72), N.CALCA_ESC: (22, 30, 56),
      N.BOTA: (30, 26, 28), N.CINTO: (40, 30, 26), N.DET: (36, 52, 98), N.DET2: (214, 176, 72),
      N.CHAPEU: (150, 30, 40), N.CHAPEU_ESC: (110, 20, 30)}),
    ("marinheiro", {"listras": True, "lenco_pescoco": True, "manga_arregacada": True},
     {N.CAMISA: (240, 240, 236), N.CAMISA_ESC: (44, 66, 130), N.MANGA: (240, 240, 236),
      N.MANGA_ESC: (210, 210, 206), N.CALCA: (186, 166, 124), N.CALCA_ESC: (156, 138, 100),
      N.BOTA: (70, 50, 36), N.CINTO: (60, 44, 32), N.DET: (190, 44, 44)}),
    ("explorador", {"bolsa": True, "pergaminho_cinto": True, "manga_arregacada": True, "luvas": True},
     {N.CAMISA: (196, 176, 124), N.CAMISA_ESC: (166, 148, 100), N.MANGA: (196, 176, 124),
      N.MANGA_ESC: (166, 148, 100), N.CALCA: (104, 100, 64), N.CALCA_ESC: (82, 78, 48),
      N.BOTA: (104, 70, 44), N.CINTO: (82, 56, 36), N.DET: (130, 90, 56), N.DET2: (98, 66, 40)}),
    ("corsario", {"casaco": True, "lenco_pescoco": True},
     {N.CAMISA: (44, 40, 46), N.CAMISA_ESC: (32, 28, 34), N.MANGA: (156, 30, 42),
      N.MANGA_ESC: (118, 22, 32), N.CALCA: (36, 32, 38), N.CALCA_ESC: (26, 22, 28),
      N.BOTA: (34, 28, 28), N.CINTO: (120, 82, 40), N.DET: (156, 30, 42), N.DET2: (226, 184, 72)}),
    ("arcanista", {"capa": True, "saia": True, "livro_cinto": True, "fita": True, "frascos": True},
     {N.CAMISA: (98, 66, 164), N.CAMISA_ESC: (76, 50, 132), N.MANGA: (98, 66, 164),
      N.MANGA_ESC: (76, 50, 132), N.CALCA: (74, 46, 126), N.CALCA_ESC: (56, 34, 98),
      N.BOTA: (52, 40, 60), N.CINTO: (60, 40, 30), N.DET: (226, 190, 80), N.DET2: (140, 36, 50),
      N.CHAPEU: (60, 36, 110), N.CHAPEU_ESC: (42, 24, 80),
      N.VIDRO1: (90, 200, 230), N.VIDRO2: (220, 90, 200), N.VIDRO3: (120, 220, 110)}),
    ("cavaleiro", {"peitoral": True, "cota": True, "ombreiras": True, "capa": True, "luvas": True},
     {N.CAMISA: (52, 76, 150), N.CAMISA_ESC: (40, 58, 118), N.MANGA: (140, 146, 158),
      N.MANGA_ESC: (110, 116, 128), N.CALCA: (120, 124, 134), N.CALCA_ESC: (96, 100, 110),
      N.BOTA: (150, 156, 168), N.CINTO: (70, 50, 34), N.DET: (226, 190, 80), N.DET2: (150, 156, 168),
      N.CHAPEU: (44, 66, 140), N.CHAPEU_ESC: (30, 46, 104),
      N.METAL: (196, 202, 212), N.METAL_ESC: (140, 146, 158)}),
    ("nomade", {"tunica": True, "capa": True, "lenco_pescoco": True, "bolsa": True, "listras": True,
                "saia": True},
     {N.CAMISA: (228, 208, 164), N.CAMISA_ESC: (176, 96, 52), N.MANGA: (228, 208, 164),
      N.MANGA_ESC: (200, 178, 134), N.CALCA: (192, 160, 112), N.CALCA_ESC: (164, 132, 88),
      N.BOTA: (140, 100, 62), N.CINTO: (120, 60, 36), N.DET: (204, 96, 44), N.DET2: (150, 70, 34),
      N.CHAPEU: (214, 184, 134), N.CHAPEU_ESC: (180, 150, 104)}),
    # ── the second batch (28/11/2026): six more, all paid ──
    ("ronin", {"tunica": True, "saia": True, "ombreiras": True},
     {N.CAMISA: (44, 54, 108), N.CAMISA_ESC: (32, 40, 84), N.MANGA: (44, 54, 108),
      N.MANGA_ESC: (32, 40, 84), N.CALCA: (36, 34, 42), N.CALCA_ESC: (26, 24, 30),
      N.BOTA: (30, 28, 30), N.CINTO: (170, 34, 38), N.DET: (60, 56, 64), N.DET2: (40, 38, 44),
      N.METAL: (60, 56, 64), N.METAL_ESC: (40, 38, 44),
      N.AVENTAL: (190, 40, 44), N.AVENTAL_ESC: (136, 26, 30)}),
    ("almirante", {"casaco": True, "ombreiras": True, "luvas": True, "lenco_pescoco": True},
     {N.CAMISA: (236, 236, 232), N.CAMISA_ESC: (206, 206, 202), N.MANGA: (240, 238, 230),
      N.MANGA_ESC: (208, 206, 198), N.CALCA: (34, 44, 86), N.CALCA_ESC: (24, 32, 64),
      N.BOTA: (28, 26, 30), N.CINTO: (200, 160, 60), N.DET: (240, 238, 230), N.DET2: (232, 190, 70),
      N.METAL: (236, 196, 84), N.METAL_ESC: (190, 146, 52),
      N.VIDRO1: (200, 40, 50), N.VIDRO2: (60, 110, 220)}),
    ("geada", {"casaco": True, "capa": True, "luvas": True},
     {N.CAMISA: (150, 196, 224), N.CAMISA_ESC: (112, 158, 192), N.MANGA: (96, 150, 196),
      N.MANGA_ESC: (70, 118, 164), N.CALCA: (70, 96, 130), N.CALCA_ESC: (52, 74, 104),
      N.BOTA: (236, 240, 244), N.CINTO: (60, 70, 90), N.DET: (96, 150, 196), N.DET2: (244, 246, 250),
      N.CHAPEU: (228, 240, 250), N.CHAPEU_ESC: (186, 208, 228),
      N.AVENTAL: (246, 248, 252), N.AVENTAL_ESC: (210, 222, 236)}),
    ("brasa", {"sem_manga": True, "peitoral": True, "ombreiras": True, "luvas": True},
     {N.CAMISA: (60, 30, 30), N.CAMISA_ESC: (40, 20, 22), N.MANGA: (60, 30, 30),
      N.MANGA_ESC: (40, 20, 22), N.CALCA: (48, 40, 44), N.CALCA_ESC: (32, 26, 30),
      N.BOTA: (36, 28, 30), N.CINTO: (120, 40, 26), N.DET: (150, 44, 30), N.DET2: (96, 28, 22),
      N.METAL: (62, 54, 58), N.METAL_ESC: (38, 32, 36), N.VIDRO2: (255, 140, 40)}),
    ("bruxo", {"tunica": True, "capa": True, "saia": True, "livro_cinto": True, "fita": True},
     {N.CAMISA: (40, 36, 52), N.CAMISA_ESC: (28, 24, 38), N.MANGA: (40, 36, 52),
      N.MANGA_ESC: (28, 24, 38), N.CALCA: (30, 28, 42), N.CALCA_ESC: (20, 18, 30),
      N.BOTA: (24, 22, 30), N.CINTO: (30, 110, 110), N.DET: (60, 220, 200), N.DET2: (30, 130, 126),
      N.CHAPEU: (34, 30, 46), N.CHAPEU_ESC: (22, 20, 32), N.VIDRO1: (90, 240, 220)}),
    ("bucaneiro", {"colete": True, "listras": True, "lenco_pescoco": True, "bolsa": True,
                   "manga_arregacada": True},
     {N.CAMISA: (232, 232, 220), N.CAMISA_ESC: (40, 130, 100), N.MANGA: (232, 232, 220),
      N.MANGA_ESC: (200, 200, 188), N.CALCA: (52, 60, 70), N.CALCA_ESC: (38, 44, 52),
      N.BOTA: (76, 52, 36), N.CINTO: (190, 150, 60), N.DET: (30, 120, 92), N.DET2: (20, 86, 66)}),
]


# Details an outfit adds to the TORSO on top of the `npcs.py` options — the
# options are shared with the NPCs, and these belong to one outfit only.
def _ronin(t):
    t.update(cx(11, 20, 9, 14, 22, 23, N.AVENTAL))                 # the wide obi
    t.update(cx(21, 21, 12, 13, 20, 23, N.AVENTAL_ESC))            # its knot at the hip
    t[(21, 13, 19)] = N.AVENTAL_ESC


def _almirante(t):
    for (x, z, c) in ((12, 29, N.OURO), (13, 29, N.VIDRO1), (12, 28, N.VIDRO2), (13, 28, N.OURO)):
        t[(x, 15, z)] = c                                          # medals
    for q, c in list(t.items()):
        if q[2] == 12 and c == N.DET:
            t[q] = N.DET2                                          # gold hem


def _geada(t):
    t.update({q: N.AVENTAL for q in C.anel(11, 20, 8, 15, 31, 32, N.AVENTAL)})   # fur collar
    for q, c in list(t.items()):
        if q[2] in (12, 13) and c in (N.DET, N.CHAPEU_ESC):
            t[q] = N.AVENTAL if (q[0] + q[1]) % 2 else N.AVENTAL_ESC            # fur hem


def _brasa(t):
    for (x, z) in ((13, 30), (14, 29), (14, 28), (15, 27), (16, 27), (17, 26), (17, 25),
                   (18, 24), (12, 25), (13, 24), (18, 29)):
        t[(x, 15, z)] = N.VIDRO2                                   # lava cracks in the plate


def _bruxo(t):
    for x in (14, 15, 16, 17):
        t[(x, 8, 27)] = N.VIDRO1; t[(x, 8, 20)] = N.VIDRO1         # the sigil on the cape
    for z in range(21, 27):
        t[(13, 8, z)] = N.VIDRO1; t[(18, 8, z)] = N.VIDRO1
    for (x, z) in ((15, 22), (16, 23), (15, 24), (16, 25)):
        t[(x, 8, z)] = N.VIDRO1
    for x in range(10, 22, 2):
        t[(x, 8, 10)] = N.VIDRO1                                   # glowing hem


EXTRAS = {"ronin": _ronin, "almirante": _almirante, "geada": _geada, "brasa": _brasa,
          "bruxo": _bruxo}


def roupa(o):
    """As dez pecas, com a roupa por cima. So' o que o rig desenha."""
    pecas = {
        "torso": N.torso(o),
        "braco_d": N.braco(20, 23, o), "antebraco_d": N.antebraco(20, 23, o, "d"),
        "braco_e": N.braco(8, 11, o),  "antebraco_e": N.antebraco(8, 11, o, "e"),
        "coxa_d": N.coxa(17, 20, o),   "canela_d": N.canela(17, 20, o),
        "coxa_e": N.coxa(11, 14, o),   "canela_e": N.canela(11, 14, o),
    }
    return {k: v for k, v in pecas.items() if v}


def confere_sem_sobreposicao(cabecas, pecas, nome):
    for rn, cab in cabecas.items():
        ov = set(pecas) & set(cab)
        if ov:
            raise SystemExit(
                f"{nome} sobrepoe {len(ov)} voxels de {rn} (ex.: {sorted(ov)[:3]}) — "
                "isso pisca na tela; a casca tem que ficar um voxel por fora"
            )


def main():
    # A paleta e' RASCUNHO: o shader troca 245-252 no desenho. Mas ela tem que
    # existir e ser legivel, pra o arquivo abrir no MagicaVoxel pra retoque.
    p = N.paleta()
    cabecas = {}
    for nome, o in ROSTOS:
        v = rosto(o)
        cabecas[nome] = v
        grava("rostos", nome, "cabeca", v, p)
    for nome, o in CABELOS:
        v = cabelo(o)
        confere_sem_sobreposicao(cabecas, v, f"cabelos/{nome}")
        grava("cabelos", nome, "cabelo", v, p)
    # Os chapeus ja' estao prontos no `npcs.py` — oito formas, cor propria.
    # Os chapeus ja' existem no `npcs.py`, mas foram desenhados pra sair na
    # MESMA malha da cabeca, onde sobrepor nao custa nada. Separados, o que
    # afunda no cranio tem que sair.
    uma_cabeca = next(iter(cabecas.values()))
    for nome, fn in C.CHAPEUS.items():
        v, cores = fn()
        v = sem_cabeca(v, uma_cabeca)
        confere_sem_sobreposicao(cabecas, v, f"chapeus/{nome}")
        grava("chapeus", nome, "cabelo", v, {**p, **cores})
    # As roupas: um arquivo com as NOVE pecas do corpo (a cabeca vem do rosto).
    for nome, o, cores in ROUPAS:
        pecas = roupa(o)
        if nome in EXTRAS:
            EXTRAS[nome](pecas["torso"])
        for k, v in pecas.items():
            fora = [q for q in v if not (0 <= q[0] < M.W and 0 <= q[1] < M.D and 0 <= q[2] < M.H)]
            if fora:
                raise SystemExit(f"{nome}/{k}: {len(fora)} voxels fora da tela")
        d = os.path.join(DEST, "skins")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, f"{nome}.vox"), "wb") as f:
            f.write(M.arquivo_cena(list(pecas.items()), paleta={**p, **cores}, camada="corpo"))
        print(f"skins/{nome}.vox: {len(pecas)} pecas, {sum(len(v) for v in pecas.values())} voxels")


if __name__ == "__main__":
    main()
