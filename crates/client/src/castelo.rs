//! THE ISLET CASTLE (owner, 30/11/2026: "the islets and their upgrades look
//! awful, it doesn't look like a castle / village; see how Sea of Cubes'
//! castle is and do something in that vibe").
//!
//! Sea of Cubes (`zone14`, `GameSim/Island.cs::ErgueOCastelo`) builds a
//! SQUARE castle on the block grid: a curtain wall with a 2×2 checker of
//! merlons, a stone plinth, a band at mid height and a cap; hollow corner
//! towers and mid-side towers under stepped pointed slate roofs with a
//! finial; a gatehouse of two towers round the gate; inside, paved streets,
//! houses with gable roofs, lit windows and plank doors, a well, market
//! stalls, fenced gardens with hay, and a hall with corner turrets and a
//! keep. Its colours come per block with patterns (bricks in offset rows,
//! slate, iron-banded gate wood). This is that, at Tempest's scale (a cell is
//! `BLOCO`, the same 0.5 u as Sea of Cubes' block), grown by level:
//!
//! - the WALL by its own level (`trilha::MUROS`): palisade of logs, stone
//!   brick, dark brick — one model per wall segment, so each keeps its own
//!   HP and its breach;
//! - the INSIDE by the village level (`trilha::VILA`): a camp of tents, a
//!   village of plank houses, a fort of stone houses and a hall, a fortress
//!   with the hall's turrets and keep.
//!
//! Materials are palette SLOTS here (`cor`), painted with Sea of Cubes' RGB.

use macroquad::prelude::*;
use shared::terreno::{Material, BLOCO};
use shared::territorio as tr;

use crate::vegetacao::{malha_com, Modelo, Volume};

// ─────────────────────────────── palette ───────────────────────────────

/// The slots.
pub mod m {
    use shared::terreno::Material as M;
    pub const ROCHA: M = M::Rocha;
    pub const LAJE: M = M::Calcada;
    pub const LAJE2: M = M::CalcadaEscura;
    pub const TIJOLO: M = M::Arenito;
    pub const TIJOLO2: M = M::Concreto;
    pub const TIJOLO3: M = M::ConcretoEscuro;
    pub const ESCURO: M = M::NeonRosa;
    pub const ESCURO2: M = M::Asfalto;
    pub const ESCURO3: M = M::RochaAbissal;
    pub const ARDOSIA: M = M::CristalAzul;
    pub const ARDOSIA2: M = M::CristalCeu;
    pub const TELHA: M = M::PetalaVermelha;
    pub const TELHA2: M = M::PetalaRosa;
    pub const TRONCO: M = M::Tronco;
    pub const TRONCO2: M = M::Terra;
    pub const NO: M = M::FolhaSeca;
    pub const TABUA: M = M::Marmore;
    pub const TABUA2: M = M::MarmoreSombra;
    pub const PORTAO: M = M::Fruto;
    pub const PORTAO2: M = M::Coral;
    pub const FERRO: M = M::Vidro;
    pub const JANELA: M = M::JanelaAcesa;
    pub const FENO: M = M::Areia;
    pub const SOLO: M = M::Caminho;
    pub const HERA: M = M::Folha;
    pub const HERA2: M = M::FolhaEscura;
    pub const LONA: M = M::PetalaBranca;
    pub const LONA2: M = M::Neve;
    pub const FLOR: M = M::PetalaAmarela;
    pub const FOGO: M = M::NeonAmarelo;
    pub const COUVE: M = M::GramaCuidada;
}

/// Sea of Cubes' colours for each slot (`ClientGame.CorDoBloco`).
pub fn cor(x: Material) -> (u8, u8, u8) {
    match x {
        m::ROCHA => (136, 132, 126),
        m::LAJE => (162, 156, 144),
        m::LAJE2 => (146, 140, 130),
        m::TIJOLO => (158, 148, 134),
        m::TIJOLO2 => (142, 132, 120),
        m::TIJOLO3 => (112, 104, 96),
        m::ESCURO => (96, 50, 46),
        m::ESCURO2 => (74, 68, 74),
        m::ESCURO3 => (62, 56, 62),
        m::ARDOSIA => (70, 84, 108),
        m::ARDOSIA2 => (58, 70, 92),
        m::TELHA => (172, 74, 58),
        m::TELHA2 => (148, 60, 48),
        m::TRONCO => (98, 70, 44),
        m::TRONCO2 => (84, 60, 38),
        m::NO => (66, 46, 30),
        m::TABUA => (172, 138, 92),
        m::TABUA2 => (158, 126, 84),
        m::PORTAO => (104, 70, 42),
        m::PORTAO2 => (88, 60, 36),
        m::FERRO => (60, 60, 66),
        m::JANELA => (255, 214, 120),
        m::FENO => (232, 214, 158),
        m::SOLO => (122, 92, 62),
        m::HERA => (60, 112, 58),
        m::HERA2 => (44, 88, 46),
        m::LONA => (236, 228, 208),
        m::LONA2 => (196, 176, 140),
        m::FLOR => (236, 200, 74),
        m::FOGO => (255, 170, 60),
        m::COUVE => (92, 150, 70),
        outro => outro.rgb(),
    }
}

pub fn malha(v: &Volume) -> Modelo {
    malha_com(v, &cor)
}

/// Bricks in offset rows (Sea of Cubes' `Tijolo`): light, mid and a dark
/// brick now and then. `escuro` = the dark-brick theme.
fn tijolo(x: i32, y: i32, z: i32, escuro: bool) -> Material {
    let t = ((x + z + (y & 1)) >> 1).rem_euclid(1 << 20);
    let (a, b, c) = if escuro {
        (m::ESCURO, m::ESCURO2, m::ESCURO3)
    } else {
        (m::TIJOLO3, m::TIJOLO, m::TIJOLO2)
    };
    if (t * 5 + y * 3).rem_euclid(7) == 0 {
        a
    } else if (t + y) & 1 == 0 {
        b
    } else {
        c
    }
}

/// Logs side by side (palisade), a knot now and then.
fn tora(x: i32, z: i32) -> Material {
    if (x * 5 + z * 3).rem_euclid(7) == 0 {
        m::NO
    } else if (x + z) & 1 == 0 {
        m::TRONCO
    } else {
        m::TRONCO2
    }
}

fn laje(x: i32, z: i32) -> Material {
    if ((x >> 1) + (z >> 1)) & 1 == 0 {
        m::LAJE
    } else {
        m::LAJE2
    }
}

fn ardosia(x: i32, y: i32, z: i32) -> Material {
    if ((x + z + (y & 1)) >> 1) & 1 == 0 {
        m::ARDOSIA
    } else {
        m::ARDOSIA2
    }
}

fn telha(x: i32, y: i32, z: i32) -> Material {
    if ((x + z + (y & 1)) >> 1) & 1 == 0 {
        m::TELHA
    } else {
        m::TELHA2
    }
}

/// Gate wood with iron bands every third row.
fn portao(x: i32, y: i32, z: i32) -> Material {
    if y.rem_euclid(3) == 0 {
        m::FERRO
    } else if (x + z) & 1 == 0 {
        m::PORTAO
    } else {
        m::PORTAO2
    }
}

fn hash(a: i32, b: i32) -> u32 {
    let mut h = (a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663)) as u32;
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^ (h >> 15)
}

// ─────────────────────────────── the frame ───────────────────────────────

/// The castle's frame in world cells: its centre cell and its two axes, the
/// gate's (`fz`, +lz walks out through the gate) and across (`fx`). The gate
/// is always on an axis (`segmento_do_portao`), so these are unit steps.
#[derive(Clone, Copy, Debug)]
pub struct Quadro {
    pub cx: i32,
    pub cz: i32,
    pub fz: (i32, i32),
    pub fx: (i32, i32),
    /// Half side of the wall, in cells.
    pub meio: i32,
    /// Claim ring kept free round the heart, in cells.
    pub nucleo: i32,
}

impl Quadro {
    pub fn de(l: &tr::Lugar) -> Self {
        let a = tr::angulo_do_segmento(tr::segmento_do_portao(l.fase));
        let g = ::glam::Vec2::from_angle(a);
        let fz = (g.x.round() as i32, g.y.round() as i32);
        Self {
            cx: (l.centro.x / BLOCO).floor() as i32,
            cz: (l.centro.y / BLOCO).floor() as i32,
            fz,
            fx: (-fz.1, fz.0),
            meio: (tr::raio_da_muralha(l.porte) / BLOCO).round() as i32,
            nucleo: (tr::RAIO_DO_NUCLEO / BLOCO).ceil() as i32 + 3,
        }
    }

    /// World cell of local `(lx, lz)`.
    pub fn cel(&self, lx: i32, lz: i32) -> (i32, i32) {
        (
            self.cx + lx * self.fx.0 + lz * self.fz.0,
            self.cz + lx * self.fx.1 + lz * self.fz.1,
        )
    }

    /// Local of world cell `(x, z)`.
    pub fn local(&self, x: i32, z: i32) -> (i32, i32) {
        let (dx, dz) = (x - self.cx, z - self.cz);
        (dx * self.fx.0 + dz * self.fx.1, dx * self.fz.0 + dz * self.fz.1)
    }
}

/// A piece being built: a volume over a local rectangle.
pub struct Peca<'a> {
    q: &'a Quadro,
    v: Volume,
}

impl Peca<'_> {
    pub fn nova(q: &Quadro, x0: i32, x1: i32, z0: i32, z1: i32, y0: i32, y1: i32) -> Peca<'_> {
        let (a, b) = (q.cel(x0, z0), q.cel(x1, z1));
        let (mx, mz) = (a.0.min(b.0), a.1.min(b.1));
        let (nx, nz) = (a.0.max(b.0), a.1.max(b.1));
        Peca {
            q,
            v: Volume::novo([mx - 1, y0 - 1, mz - 1], [nx - mx + 3, y1 - y0 + 3, nz - mz + 3]),
        }
    }

    /// Puts slot `f(world x, y, world z)` at local `(lx, y, lz)`.
    pub fn poe(&mut self, lx: i32, y: i32, lz: i32, mat: Material) {
        let (x, z) = self.q.cel(lx, lz);
        self.v.poe(x, y, z, mat);
    }

    pub fn poe_f(&mut self, lx: i32, y: i32, lz: i32, f: &dyn Fn(i32, i32, i32) -> Material) {
        let (x, z) = self.q.cel(lx, lz);
        self.v.poe(x, y, z, f(x, y, z));
    }

    pub fn caixa(&mut self, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32, f: &dyn Fn(i32, i32, i32) -> Material) {
        for lx in x0.min(x1)..=x0.max(x1) {
            for lz in z0.min(z1)..=z0.max(z1) {
                for y in y0..=y1 {
                    self.poe_f(lx, y, lz, f);
                }
            }
        }
    }

    pub fn fim(self) -> Modelo {
        malha(&self.v)
    }
}

fn so(mat: Material) -> impl Fn(i32, i32, i32) -> Material {
    move |_, _, _| mat
}

// ───────────────────────────── shared shapes ─────────────────────────────

/// A stepped pointed roof over local `x0..=x1 × z0..=z1` from height `y`
/// (one cell in per step), with a finial of `ponta` on top.
fn ponta(p: &mut Peca, x0: i32, x1: i32, z0: i32, z1: i32, y: i32, telhado: &dyn Fn(i32, i32, i32) -> Material, ponta: Material) {
    let mut k = 0;
    while x1 - x0 - 2 * k >= 0 && z1 - z0 - 2 * k >= 0 {
        let (a0, a1, b0, b1) = (x0 + k, x1 - k, z0 + k, z1 - k);
        for lx in a0..=a1 {
            for lz in b0..=b1 {
                // Hollow inside: only the rim of each step shows.
                if lx == a0 || lx == a1 || lz == b0 || lz == b1 || a1 - a0 < 2 || b1 - b0 < 2 {
                    p.poe_f(lx, y + k, lz, telhado);
                }
            }
        }
        k += 1;
    }
    let (cx, cz) = ((x0 + x1) / 2, (z0 + z1) / 2);
    p.caixa(cx, cx, y + k, y + k + 1, cz, cz, &so(ponta));
}

/// Merlons on the 2×2 checker over local `x0..=x1 × z0..=z1`, rim only.
fn ameias(p: &mut Peca, x0: i32, x1: i32, z0: i32, z1: i32, y: i32, mat: Material) {
    for lx in x0..=x1 {
        for lz in z0..=z1 {
            let borda = lx == x0 || lx == x1 || lz == z0 || lz == z1;
            if borda && (((lx >> 1) + (lz >> 1)) & 1) == 0 {
                p.caixa(lx, lx, y, y + 1, lz, lz, &so(mat));
            }
        }
    }
}

/// A square tower over local `x0..=x1 × z0..=z1`: plinth, body of `corpo`,
/// a band at mid height, a cap and merlons, slit windows, then a pointed
/// roof. `alto` cells up to the cap.
#[allow(clippy::too_many_arguments)]
fn torre(p: &mut Peca, x0: i32, x1: i32, z0: i32, z1: i32, alto: i32, tema: Tema) {
    let corpo = tema.corpo();
    let meio = alto / 2;
    for lx in x0..=x1 {
        for lz in z0..=z1 {
            let borda = lx == x0 || lx == x1 || lz == z0 || lz == z1;
            for y in -2..=alto {
                if !borda && y > 0 && y < alto {
                    continue;
                }
                let (x, z) = p.q.cel(lx, lz);
                let mat = if y <= 1 {
                    m::ROCHA
                } else if y >= alto - 1 {
                    tema.capa()
                } else if y == meio || y == meio + 1 {
                    tema.cinta()
                } else {
                    corpo(x, y, z)
                };
                p.v.poe(x, y, z, mat);
            }
        }
    }
    // Slit windows lit from inside, on each face's middle.
    let (mx, mz) = ((x0 + x1) / 2, (z0 + z1) / 2);
    for y in [meio - 3, meio + 4] {
        if y > 2 && y < alto - 2 {
            for (lx, lz) in [(mx, z0), (mx, z1), (x0, mz), (x1, mz)] {
                p.caixa(lx, lx, y, y + 1, lz, lz, &so(m::JANELA));
            }
        }
    }
    ameias(p, x0, x1, z0, z1, alto + 1, tema.capa());
    let telhado: &dyn Fn(i32, i32, i32) -> Material = match tema {
        Tema::Madeira => &|x, _, z| if ((x >> 1) + (z >> 1)) & 1 == 0 { m::TABUA } else { m::TABUA2 },
        _ => &ardosia,
    };
    ponta(p, x0 + 1, x1 - 1, z0 + 1, z1 - 1, alto + 1, telhado, tema.capa());
}

/// The look of a wall level (`trilha::MUROS`): 1-3 palisade, 4-7 stone,
/// 8+ dark stone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tema {
    Madeira,
    Pedra,
    Escura,
}

impl Tema {
    pub fn do_nivel(nivel: u8) -> Tema {
        match nivel {
            0..=3 => Tema::Madeira,
            4..=7 => Tema::Pedra,
            _ => Tema::Escura,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }

    fn corpo(self) -> &'static dyn Fn(i32, i32, i32) -> Material {
        match self {
            Tema::Madeira => &|x, _, z| tora(x, z),
            Tema::Pedra => &|x, y, z| tijolo(x, y, z, false),
            Tema::Escura => &|x, y, z| tijolo(x, y, z, true),
        }
    }

    fn capa(self) -> Material {
        match self {
            Tema::Madeira => m::TABUA,
            _ => m::LAJE,
        }
    }

    fn cinta(self) -> Material {
        match self {
            Tema::Madeira => m::TRONCO2,
            _ => m::ROCHA,
        }
    }

    /// The curtain wall's height in cells, to its cap.
    pub fn alto(self) -> i32 {
        match self {
            Tema::Madeira => 10,
            Tema::Pedra => 13,
            Tema::Escura => 15,
        }
    }
}

// ─────────────────────────────── the wall ───────────────────────────────

/// The towers round the wall: (local x0, x1, z0, z1, height, owner segment).
/// Corners at the square's four corners, one in the middle of each side
/// but the gate's, and the gatehouse pair flanking the gate.
pub fn torres_da_muralha(l: &tr::Lugar, tema: Tema) -> Vec<(i32, i32, i32, i32, i32, usize)> {
    let q = Quadro::de(l);
    let n = q.meio;
    let c = (n / 7).clamp(5, 9);
    let alto = tema.alto();
    let dono = |lx: i32, lz: i32| {
        let (x, z) = q.cel(lx, lz);
        let p = ::glam::Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
        tr::segmento_em(l.centro, p)
    };
    let portao = tr::segmento_do_portao(l.fase);
    let mut v = Vec::new();
    for (sx, sz) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        let (lx, lz) = (sx * n, sz * n);
        v.push((lx - c, lx + c, lz - c, lz + c, alto + 9, dono(lx, lz)));
    }
    let lado = c - 2;
    for (lx, lz) in [(0, -n), (-n, 0), (n, 0)] {
        v.push((lx - lado, lx + lado, lz - lado, lz + lado, alto + 6, dono(lx, lz)));
    }
    // The gatehouse: the opening is `ABERTURA` each side of the middle.
    for s in [-1, 1] {
        let x0 = s * (ABERTURA + 1);
        let x1 = s * (ABERTURA + 6);
        v.push((x0.min(x1), x0.max(x1), n - 4, n + 3, alto + 8, portao));
    }
    v
}

/// Half the gate's opening, in cells.
pub const ABERTURA: i32 = 4;

/// THE WALL's model for segment `seg`: the square's cells in that segment's
/// wedge, its towers (each drawn by the one segment that owns it), and on
/// the gate segment the gatehouse with the gate — OPEN (raised, a gap)
/// outside war hours, SHUT (iron-banded planks) in them, a gap with rubble
/// when broken. A broken wall segment is a low line of rubble.
pub fn modelo_da_muralha(l: &tr::Lugar, seg: usize, tema: Tema, e_portao: bool, quebrado: bool, fechado: bool) -> Modelo {
    let q = Quadro::de(l);
    let n = q.meio;
    let esp = (tr::MEIA_ESPESSURA_DO_MURO / BLOCO).round() as i32; // 2
    let alto = tema.alto();
    let torres = torres_da_muralha(l, tema);
    let mut p = Peca::nova(&q, -n - 12, n + 12, -n - 12, n + 12, -3, alto + 32);
    let corpo = tema.corpo();
    let dentro_de = |lx: i32, lz: i32, t: &(i32, i32, i32, i32, i32, usize)| {
        lx >= t.0 && lx <= t.1 && lz >= t.2 && lz <= t.3
    };
    // The wall's cells.
    for lx in -n - esp..=n + esp {
        for lz in -n - esp..=n + esp {
            let d = lx.abs().max(lz.abs());
            if (d - n).abs() >= esp {
                continue;
            }
            let (x, z) = q.cel(lx, lz);
            let pm = ::glam::Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
            if tr::segmento_em(l.centro, pm) != seg {
                continue;
            }
            if torres.iter().any(|t| dentro_de(lx, lz, t)) {
                continue;
            }
            // The gate's opening.
            if e_portao && lz > 0 && lx.abs() <= ABERTURA {
                let lintel = alto - 3;
                for y in lintel..=alto {
                    let m2 = if y >= alto - 1 { tema.capa() } else { corpo(x, y, z) };
                    p.v.poe(x, y, z, m2);
                }
                if quebrado {
                    let h = (hash(x, z) % 3) as i32 - 1;
                    for y in -2..=h {
                        p.v.poe(x, y, z, m::ROCHA);
                    }
                } else if fechado {
                    for y in -2..lintel {
                        p.v.poe(x, y, z, portao(x, y, z));
                    }
                } else {
                    // Raised: the portcullis' teeth under the lintel.
                    if (lx & 1) == 0 {
                        p.v.poe(x, lintel - 1, z, m::FERRO);
                    }
                }
                continue;
            }
            if quebrado && !e_portao {
                let h = (hash(x, z) % 4) as i32 - 1;
                for y in -2..=h {
                    p.v.poe(x, y, z, if y <= 0 { m::ROCHA } else { corpo(x, y, z) });
                }
                continue;
            }
            let meio = alto / 2;
            for y in -2..=alto {
                let mat = if y <= 1 {
                    m::ROCHA
                } else if y >= alto - 1 {
                    tema.capa()
                } else if y == meio || y == meio + 1 {
                    tema.cinta()
                } else {
                    corpo(x, y, z)
                };
                p.v.poe(x, y, z, mat);
            }
            // The crown: merlons on the 2×2 checker (stakes for logs).
            if (((lx >> 1) + (lz >> 1)) & 1) == 0 {
                p.v.poe(x, alto + 1, z, tema.capa());
                p.v.poe(x, alto + 2, z, tema.capa());
            } else if tema == Tema::Madeira && (lx + lz) & 1 == 0 {
                p.v.poe(x, alto + 1, z, m::TRONCO2);
            }
        }
    }
    // My towers.
    for t in torres.iter().filter(|t| t.5 == seg) {
        if quebrado && !e_portao {
            // A breach takes its tower down to a stump.
            p.caixa(t.0, t.1, -2, 3, t.2, t.3, &|x, y, z| if y <= 1 { m::ROCHA } else { corpo(x, y, z) });
            continue;
        }
        torre(&mut p, t.0, t.1, t.2, t.3, t.4, tema);
        // The gatehouse: torches at the gate.
        if e_portao {
            let lx = if t.0 > 0 { t.0 } else { t.1 };
            p.caixa(lx, lx, 4, 4, t.3 + 1, t.3 + 1, &so(m::FOGO));
        }
    }
    p.fim()
}

// ────────────────────────────── the inside ──────────────────────────────

/// A house over local `x0..=x1 × z0..=z1` whose door faces +lx (`porta` = 1)
/// or -lx (-1): plinth, walls of `parede`, a gable roof along z, plank
/// door, lit windows, a chimney.
fn casa(q: &Quadro, x0: i32, x1: i32, z0: i32, z1: i32, porta: i32, pedra: bool) -> Modelo {
    let alto = 7;
    let mut p = Peca::nova(q, x0 - 2, x1 + 2, z0 - 2, z1 + 2, -2, alto + 12);
    let parede: &dyn Fn(i32, i32, i32) -> Material = if pedra {
        &|x, y, z| tijolo(x, y, z, false)
    } else {
        &|x, _, z| if ((x >> 1) + z) & 1 == 0 { m::TABUA } else { m::TABUA2 }
    };
    for lx in x0..=x1 {
        for lz in z0..=z1 {
            let borda = lx == x0 || lx == x1 || lz == z0 || lz == z1;
            for y in -2..=alto {
                if !borda && y > 0 {
                    continue;
                }
                let (x, z) = q.cel(lx, lz);
                let canto = (lx == x0 || lx == x1) && (lz == z0 || lz == z1);
                let mat = if y <= 0 {
                    m::ROCHA
                } else if !pedra && canto {
                    m::TRONCO
                } else {
                    parede(x, y, z)
                };
                p.v.poe(x, y, z, mat);
            }
        }
    }
    // Gable roof along z: each layer one cell in on x, overhanging the ends.
    let telhado: &dyn Fn(i32, i32, i32) -> Material = if pedra { &ardosia } else { &telha };
    let mut k = 0;
    while x0 - 1 + k <= x1 + 1 - k {
        for lz in z0 - 1..=z1 + 1 {
            for lx in [x0 - 1 + k, x1 + 1 - k] {
                p.poe_f(lx, alto + 1 + k, lz, telhado);
            }
        }
        // The gable ends, filled.
        for lx in x0 + k..=x1 - k {
            for lz in [z0, z1] {
                p.poe_f(lx, alto + 1 + k, lz, parede);
            }
        }
        k += 1;
    }
    // Door and windows on the door face; windows on the far face too.
    let (face, fundo) = if porta > 0 { (x1, x0) } else { (x0, x1) };
    let zm = (z0 + z1) / 2;
    p.caixa(face, face, 1, 4, zm, zm + 1, &portao);
    for lz in [z0 + 2, z1 - 2] {
        if (lz - zm).abs() > 2 {
            p.caixa(face, face, 3, 4, lz, lz, &so(m::JANELA));
            p.caixa(fundo, fundo, 3, 4, lz, lz, &so(m::JANELA));
        }
    }
    // A lamp by the door, and the chimney.
    p.caixa(face + porta, face + porta, 0, 3, zm + 3, zm + 3, &so(m::TRONCO2));
    p.poe(face + porta, 4, zm + 3, m::FOGO);
    let cx = x0 + (x1 - x0) / 3;
    p.caixa(cx, cx, alto, alto + (x1 - x0) / 2 + 3, z1 - 2, z1 - 2, &|x, y, z| tijolo(x, y, z, false));
    p.fim()
}

/// A tent over local centre `(lx, lz)`: an A-frame of cloth along z.
fn tenda(q: &Quadro, lx: i32, lz: i32, s: u32) -> Modelo {
    let mut p = Peca::nova(q, lx - 5, lx + 5, lz - 6, lz + 6, -2, 8);
    let pano = if s % 2 == 0 { m::LONA } else { m::LONA2 };
    let meia = 4;
    for y in 0..=meia {
        let a = meia - y;
        for t in -4..=4 {
            for lado in [-a, a] {
                p.poe(lx + lado, y, lz + t, pano);
            }
        }
    }
    for t in [-4, 4] {
        p.caixa(lx, lx, 0, meia + 1, lz + t, lz + t, &so(m::TRONCO));
    }
    p.fim()
}

/// A campfire: stones, logs and the fire.
fn fogueira(q: &Quadro, lx: i32, lz: i32) -> Modelo {
    let mut p = Peca::nova(q, lx - 2, lx + 2, lz - 2, lz + 2, -2, 4);
    for (a, b) in [(-1, -1), (1, -1), (-1, 1), (1, 1), (0, -2), (0, 2), (-2, 0), (2, 0)] {
        p.poe(lx + a, 0, lz + b, m::ROCHA);
    }
    p.caixa(lx, lx, 0, 0, lz - 1, lz + 1, &so(m::TRONCO));
    p.caixa(lx, lx, 1, 2, lz, lz, &so(m::FOGO));
    p.fim()
}

/// Crates, barrels and firewood.
fn caixotes(q: &Quadro, lx: i32, lz: i32) -> Modelo {
    let mut p = Peca::nova(q, lx - 3, lx + 3, lz - 3, lz + 3, -2, 5);
    p.caixa(lx - 2, lx - 1, 0, 1, lz - 2, lz - 1, &|x, _, z| if (x + z) & 1 == 0 { m::TABUA } else { m::TABUA2 });
    p.caixa(lx + 1, lx + 1, 0, 1, lz, lz, &|_, y, _| if y == 1 { m::FERRO } else { m::PORTAO });
    p.caixa(lx - 2, lx + 2, 0, 0, lz + 2, lz + 2, &so(m::TRONCO));
    p.caixa(lx - 1, lx + 1, 1, 1, lz + 2, lz + 2, &so(m::TRONCO2));
    p.fim()
}

/// The well: a stone ring, two posts and a little roof.
fn poco(q: &Quadro, lx: i32, lz: i32, pedra: bool) -> Modelo {
    let mut p = Peca::nova(q, lx - 4, lx + 4, lz - 4, lz + 4, -2, 9);
    for a in -2i32..=2 {
        for b in -2i32..=2 {
            if a.abs() == 2 || b.abs() == 2 {
                p.caixa(lx + a, lx + a, 0, 1, lz + b, lz + b, &so(m::ROCHA));
            }
        }
    }
    p.caixa(lx - 2, lx - 2, 2, 5, lz, lz, &so(m::TRONCO));
    p.caixa(lx + 2, lx + 2, 2, 5, lz, lz, &so(m::TRONCO));
    let telhado: &dyn Fn(i32, i32, i32) -> Material = if pedra { &ardosia } else { &telha };
    p.caixa(lx - 3, lx + 3, 6, 6, lz - 2, lz + 2, telhado);
    p.caixa(lx - 2, lx + 2, 7, 7, lz - 1, lz + 1, telhado);
    p.fim()
}

/// A market stall: four posts, a counter, an awning.
fn barraca(q: &Quadro, lx: i32, lz: i32, s: u32) -> Modelo {
    let mut p = Peca::nova(q, lx - 5, lx + 5, lz - 4, lz + 4, -2, 9);
    for (a, b) in [(-4, -3), (4, -3), (-4, 3), (4, 3)] {
        p.caixa(lx + a, lx + a, 0, 5, lz + b, lz + b, &so(m::TRONCO));
    }
    p.caixa(lx - 3, lx + 3, 0, 1, lz - 3, lz - 2, &|x, _, z| if (x + z) & 1 == 0 { m::TABUA } else { m::TABUA2 });
    let pano: &dyn Fn(i32, i32, i32) -> Material = if s % 2 == 0 {
        &|x, _, _| if (x >> 1) & 1 == 0 { m::TELHA } else { m::TELHA2 }
    } else {
        &|x, _, _| if (x >> 1) & 1 == 0 { m::LONA } else { m::LONA2 }
    };
    p.caixa(lx - 5, lx + 5, 6, 6, lz - 4, lz + 4, pano);
    p.caixa(lx - 4, lx + 4, 7, 7, lz - 3, lz + 3, pano);
    // Goods on the counter.
    p.caixa(lx - 2, lx - 1, 2, 2, lz - 3, lz - 3, &so(m::FLOR));
    p.caixa(lx + 1, lx + 2, 2, 2, lz - 3, lz - 3, &so(m::COUVE));
    p.fim()
}

/// A fenced garden over local `x0..=x1 × z0..=z1`: soil in rows of
/// cabbage, a fence with a gate, hay bales and a barrel.
fn horta(q: &Quadro, x0: i32, x1: i32, z0: i32, z1: i32) -> Modelo {
    let mut p = Peca::nova(q, x0 - 1, x1 + 1, z0 - 1, z1 + 1, -2, 5);
    for lx in x0..=x1 {
        for lz in z0..=z1 {
            let borda = lx == x0 || lx == x1 || lz == z0 || lz == z1;
            if borda {
                let porta = lx == x0 && (lz - (z0 + z1) / 2).abs() <= 1;
                if !porta {
                    p.poe(lx, 0, lz, m::TRONCO2);
                    if (lx + lz) & 1 == 0 {
                        p.poe(lx, 1, lz, m::TRONCO);
                    }
                }
            } else {
                p.poe(lx, -1, lz, m::SOLO);
                if lz & 1 == 0 && lx > x0 + 1 && lx < x1 - 3 {
                    p.poe(lx, 0, lz, m::COUVE);
                }
            }
        }
    }
    p.caixa(x1 - 2, x1 - 1, 0, 1, z0 + 1, z0 + 2, &so(m::FENO));
    p.caixa(x1 - 2, x1 - 1, 0, 0, z0 + 4, z0 + 5, &so(m::FENO));
    p.caixa(x1 - 1, x1 - 1, 0, 1, z1 - 2, z1 - 2, &|_, y, _| if y == 1 { m::FERRO } else { m::PORTAO });
    p.fim()
}

/// A lamp post: wooden post, iron basket, fire.
fn poste(q: &Quadro, lx: i32, lz: i32) -> Modelo {
    let mut p = Peca::nova(q, lx - 1, lx + 1, lz - 1, lz + 1, -2, 7);
    p.caixa(lx, lx, 0, 4, lz, lz, &so(m::TRONCO2));
    p.poe(lx, 5, lz, m::FERRO);
    p.poe(lx, 6, lz, m::FOGO);
    p.fim()
}

/// The streets: paved (`laje`) or beaten sand, a cell under the ground's
/// top so they read as the ground itself.
fn ruas(q: &Quadro, vila: u8) -> Modelo {
    let n = q.meio - 3;
    let k = q.nucleo;
    let mut p = Peca::nova(q, -n, n, -n, n, -2, 1);
    let piso: &dyn Fn(i32, i32, i32) -> Material = match vila {
        1 => &|_, _, _| m::SOLO,
        2 => &|x, _, z| if hash(x, z) % 5 == 0 { m::SOLO } else { m::FENO },
        _ => &|x, _, z| laje(x, z),
    };
    let rua = (if vila >= 3 { 4 } else { 3 }) as i32;
    for lx in -n..=n {
        for lz in -n..=n {
            let r2 = lx * lx + lz * lz;
            // The main street, gate to heart; the cross street; the ring.
            let principal = lx.abs() <= rua && lz >= 0;
            let cruz = lz.abs() <= rua - 1 && lx.abs() >= k - 2;
            let anel = r2 >= (k - 2) * (k - 2) && r2 <= (k + 2) * (k + 2) && vila >= 2;
            if principal || cruz || anel {
                p.poe_f(lx, -1, lz, piso);
            }
        }
    }
    p.fim()
}

/// THE HALL (Fort and up) at the back, over local `x0..=x1 × z0..=z1`:
/// stone walls with a band and merlons, a big iron-banded door on the
/// heart's side, lit windows, a slate roof. From the Fortress up, four
/// corner turrets and the KEEP on top, with a banner.
fn salao(q: &Quadro, x0: i32, x1: i32, z0: i32, z1: i32, castelo: bool) -> Vec<Modelo> {
    let tema = if castelo { Tema::Escura } else { Tema::Pedra };
    let alto = if castelo { 14 } else { 10 };
    let mut v = Vec::new();
    let mut p = Peca::nova(q, x0 - 3, x1 + 3, z0 - 3, z1 + 3, -2, alto + 40);
    let corpo = tema.corpo();
    let meio = alto / 2;
    for lx in x0..=x1 {
        for lz in z0..=z1 {
            let borda = lx == x0 || lx == x1 || lz == z0 || lz == z1;
            for y in -2..=alto {
                if !borda && y > 0 && y < alto {
                    continue;
                }
                let (x, z) = q.cel(lx, lz);
                let mat = if y <= 1 {
                    m::ROCHA
                } else if y >= alto - 1 {
                    m::LAJE
                } else if y == meio || y == meio + 1 {
                    m::ROCHA
                } else {
                    corpo(x, y, z)
                };
                p.v.poe(x, y, z, mat);
            }
        }
    }
    ameias(&mut p, x0, x1, z0, z1, alto + 1, m::LAJE);
    // The door, facing the heart (+lz), and windows along the sides.
    let xm = (x0 + x1) / 2;
    p.caixa(xm - 2, xm + 2, 1, 6, z1, z1, &portao);
    for lx in (x0 + 3..=x1 - 3).step_by(5) {
        if (lx - xm).abs() > 4 {
            p.caixa(lx, lx, meio + 2, meio + 4, z1, z1, &so(m::JANELA));
        }
        p.caixa(lx, lx, meio + 2, meio + 4, z0, z0, &so(m::JANELA));
    }
    for lz in (z0 + 3..=z1 - 3).step_by(5) {
        p.caixa(x0, x0, meio + 2, meio + 4, lz, lz, &so(m::JANELA));
        p.caixa(x1, x1, meio + 2, meio + 4, lz, lz, &so(m::JANELA));
    }
    // Torches by the door.
    for s in [-4, 4] {
        p.caixa(xm + s, xm + s, 4, 4, z1 + 1, z1 + 1, &so(m::FOGO));
    }
    if !castelo {
        // A slate roof inside the merlons.
        ponta(&mut p, x0 + 1, x1 - 1, z0 + 1, z1 - 1, alto + 1, &ardosia, m::LAJE);
        v.push(p.fim());
        return v;
    }
    v.push(p.fim());
    // Corner turrets, overhanging the corners.
    let t = 3;
    for (cx, cz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
        let mut pt = Peca::nova(q, cx - t - 1, cx + t + 1, cz - t - 1, cz + t + 1, -2, alto + 30);
        torre(&mut pt, cx - t, cx + t, cz - t, cz + t, alto + 7, tema);
        v.push(pt.fim());
    }
    // The keep on the roof: walls, a band, merlons, a pointed roof and the
    // banner.
    let k = ((x1 - x0).min(z1 - z0) / 3).max(4);
    let (kx0, kx1, kz0, kz1) = (xm - k, xm + k, (z0 + z1) / 2 - k, (z0 + z1) / 2 + k);
    let mut pk = Peca::nova(q, kx0 - 1, kx1 + 1, kz0 - 1, kz1 + 1, alto, alto + 40);
    let topo = alto + 2 * k + 6;
    for lx in kx0..=kx1 {
        for lz in kz0..=kz1 {
            let borda = lx == kx0 || lx == kx1 || lz == kz0 || lz == kz1;
            for y in alto..=topo {
                if !borda && y < topo {
                    continue;
                }
                let (x, z) = q.cel(lx, lz);
                let mat = if y == (alto + topo) / 2 || y >= topo - 1 { m::LAJE } else { corpo(x, y, z) };
                pk.v.poe(x, y, z, mat);
            }
        }
    }
    for y in [(alto + topo) / 2 - 3, (alto + topo) / 2 + 3] {
        pk.caixa(xm, xm, y, y + 1, kz1, kz1, &so(m::JANELA));
        pk.caixa(xm, xm, y, y + 1, kz0, kz0, &so(m::JANELA));
    }
    ameias(&mut pk, kx0, kx1, kz0, kz1, topo + 1, m::LAJE);
    ponta(&mut pk, kx0 + 1, kx1 - 1, kz0 + 1, kz1 - 1, topo + 1, &ardosia, m::LAJE);
    let tb = topo + (kx1 - kx0) / 2 + 3;
    pk.caixa(xm, xm, tb, tb + 5, (kz0 + kz1) / 2, (kz0 + kz1) / 2, &so(m::TRONCO2));
    pk.caixa(xm + 1, xm + 3, tb + 3, tb + 5, (kz0 + kz1) / 2, (kz0 + kz1) / 2, &so(m::TELHA));
    v.push(pk.fim());
    v
}

/// Every piece inside territory `l` at village level `vila` (1..=4).
pub fn pecas(l: &tr::Lugar, vila: u8) -> Vec<Modelo> {
    let q = Quadro::de(l);
    let n = q.meio - 4; // inside the wall's inner face, with room
    let k = q.nucleo;
    let mut out = vec![ruas(&q, vila)];
    let pedra = vila >= 3;
    // The side strips (|lx| past the heart's ring) and the back strip.
    let largura = n - k - 1;
    let fundo = (-n, -k - 2);
    // Houses (or tents) down both side strips, doors to the street.
    let (casa_w, casa_d) = if largura >= 18 { (9, 12) } else { (7, 10) };
    let mut s = l.k as u32 * 7;
    for lado in [-1, 1] {
        let xa = lado * (k + 2);
        let xb = lado * (k + 2 + casa_w.min(largura - 2));
        let (x0, x1) = (xa.min(xb), xa.max(xb));
        let mut z = -n + 2;
        while z + casa_d < n - 2 {
            // Off the cross street.
            if !(z..=z + casa_d).contains(&0) && !(z..=z + casa_d).contains(&-1) && !(z..=z + casa_d).contains(&1) {
                s += 1;
                match vila {
                    1 => {
                        out.push(tenda(&q, (x0 + x1) / 2, z + casa_d / 2, s));
                        if s % 2 == 0 {
                            out.push(fogueira(&q, (x0 + x1) / 2 - lado * 6, z + casa_d / 2));
                        }
                    }
                    _ => out.push(casa(&q, x0, x1, z, z + casa_d, -lado, pedra)),
                }
                // A second row behind on wide strips.
                if vila >= 3 && largura >= 30 {
                    let xc = lado * (k + 4 + casa_w + 3);
                    let xd = xc + lado * casa_w;
                    out.push(casa(&q, xc.min(xd), xc.max(xd), z, z + casa_d, -lado, pedra));
                }
                if vila >= 2 && s % 2 == 0 {
                    out.push(poste(&q, lado * (k + 1), z + casa_d / 2 + 2));
                }
            }
            z += casa_d + 4;
        }
    }
    // The front: the well and stalls (village up), crates (camp), lamp posts
    // along the main street.
    let zf = (k + n) / 2;
    match vila {
        1 => {
            out.push(caixotes(&q, -k / 2 - 2, zf));
            out.push(fogueira(&q, k / 2 + 3, zf));
        }
        _ => {
            out.push(poco(&q, -k / 2 - 3, zf, pedra));
            out.push(barraca(&q, k / 2 + 4, zf, s));
            if n - k > 22 {
                out.push(barraca(&q, k / 2 + 4, zf + 11, s + 1));
            }
            let mut z = k;
            while z < n - 2 {
                for lx in [-5, 5] {
                    out.push(poste(&q, lx, z));
                }
                z += 8;
            }
        }
    }
    // The back: gardens (village), the hall (fort), the castle (fortress).
    let (z0, z1) = fundo;
    let fundo_d = z1 - z0;
    match vila {
        1 => {
            out.push(caixotes(&q, 0, (z0 + z1) / 2));
            out.push(tenda(&q, -8, (z0 + z1) / 2, s + 3));
            out.push(tenda(&q, 8, (z0 + z1) / 2, s + 4));
        }
        2 => {
            let w = (k - 2).min(14);
            out.push(horta(&q, -w - 2, -3, z0 + 1, z1 - 1));
            out.push(horta(&q, 3, w + 2, z0 + 1, z1 - 1));
        }
        _ => {
            let half = (k + 4).min(n - 2);
            let d = fundo_d.min(2 * half / 2 + 8).max(8);
            out.extend(salao(&q, -half / 2 - 3, half / 2 + 3, z1 - d, z1 - 1, vila >= 4));
            if fundo_d > d + 8 {
                let w = (k - 2).min(12);
                out.push(horta(&q, -n + 2, -n + 2 + w, z0 + 1, z1 - d - 3));
                out.push(horta(&q, n - 2 - w, n - 2, z0 + 1, z1 - d - 3));
            }
        }
    }
    out.into_iter().filter(|m| !m.idx.is_empty()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_quadro_vai_e_volta() {
        for k in 0..shared::mar::ilhotas().len() as u8 {
            let l = tr::lugar(k).unwrap();
            let q = Quadro::de(&l);
            for (a, b) in [(0, 0), (3, -7), (-12, 5)] {
                let (x, z) = q.cel(a, b);
                assert_eq!(q.local(x, z), (a, b));
            }
            // +lz walks out through the gate.
            let (x, z) = q.cel(0, q.meio);
            let p = ::glam::Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
            assert_eq!(tr::segmento_em(l.centro, p), tr::segmento_do_portao(l.fase), "islet {k}");
        }
    }

    /// Every segment builds in every look, the gate open and shut, and no
    /// mesh overflows `u16`.
    #[test]
    fn a_muralha_inteira_cabe_nas_malhas() {
        for k in [0u8, 3, 7, tr::PRIMEIRO_FORTE] {
            let Some(l) = tr::lugar(k) else { continue };
            for tema in [Tema::Madeira, Tema::Pedra, Tema::Escura] {
                for seg in 0..tr::SEGMENTOS_DA_MURALHA {
                    let portao = seg == tr::segmento_do_portao(l.fase);
                    for (quebrado, fechado) in [(false, false), (false, true), (true, false)] {
                        let md = modelo_da_muralha(&l, seg, tema, portao, quebrado, fechado);
                        assert!(!md.idx.is_empty(), "{k} {tema:?} {seg}");
                        assert!(md.verts.len() < u16::MAX as usize, "{k} {tema:?} {seg}: {}", md.verts.len());
                    }
                }
            }
        }
    }
}
