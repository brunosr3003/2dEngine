//! THE ISLET CASTLE'S PLAN (owner, 30/11/2026), shared so that what the
//! client draws (`client/castelo.rs`) is what the server collides with: the
//! wall's towers and, inside, every building by village level. All in the
//! castle's LOCAL cells (`Quadro`): a cell is `BLOCO`, +lz walks out through
//! the gate, and the gate is always on one of the world's axes.

use crate::terreno::BLOCO;
use crate::territorio as tr;
use glam::Vec2;

/// The castle's frame in world cells: its centre cell and its two axes.
#[derive(Clone, Copy, Debug)]
pub struct Quadro {
    pub cx: i32,
    pub cz: i32,
    /// Toward the gate.
    pub fz: (i32, i32),
    /// Across.
    pub fx: (i32, i32),
    /// Half side of the wall, in cells.
    pub meio: i32,
    /// Claim ring kept free round the heart, in cells.
    pub nucleo: i32,
}

impl Quadro {
    pub fn de(l: &tr::Lugar) -> Self {
        let a = tr::angulo_do_segmento(tr::segmento_do_portao(l.fase));
        let g = Vec2::from_angle(a);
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

    /// Local cell of a world point.
    pub fn local_de(&self, p: Vec2) -> (i32, i32) {
        self.local((p.x / BLOCO).floor() as i32, (p.y / BLOCO).floor() as i32)
    }
}

/// Half the gate's opening, in cells.
pub const ABERTURA: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeTorre {
    Canto,
    Meio,
    Guarita,
}

/// A tower of the wall over local `x0..=x1 × z0..=z1`, drawn by segment
/// `dono`.
#[derive(Clone, Copy, Debug)]
pub struct Torre {
    pub x0: i32,
    pub x1: i32,
    pub z0: i32,
    pub z1: i32,
    pub dono: usize,
    pub tipo: TipoDeTorre,
}

/// The wall's towers: one on each corner, one mid-side on the three sides
/// without the gate, and the gatehouse pair flanking the gate.
pub fn torres(l: &tr::Lugar) -> Vec<Torre> {
    let q = Quadro::de(l);
    let n = q.meio;
    let c = (n / 7).clamp(5, 9);
    let dono = |lx: i32, lz: i32| {
        let (x, z) = q.cel(lx, lz);
        let p = Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
        tr::segmento_em(l.centro, p)
    };
    let portao = tr::segmento_do_portao(l.fase);
    let mut v = Vec::new();
    for (sx, sz) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        let (lx, lz) = (sx * n, sz * n);
        v.push(Torre { x0: lx - c, x1: lx + c, z0: lz - c, z1: lz + c, dono: dono(lx, lz), tipo: TipoDeTorre::Canto });
    }
    let lado = c - 2;
    for (lx, lz) in [(0, -n), (-n, 0), (n, 0)] {
        v.push(Torre { x0: lx - lado, x1: lx + lado, z0: lz - lado, z1: lz + lado, dono: dono(lx, lz), tipo: TipoDeTorre::Meio });
    }
    for s in [-1, 1] {
        let (a, b) = (s * (ABERTURA + 1), s * (ABERTURA + 6));
        v.push(Torre { x0: a.min(b), x1: a.max(b), z0: n - 4, z1: n + 3, dono: portao, tipo: TipoDeTorre::Guarita });
    }
    v
}

/// What stands inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Tenda,
    Fogueira,
    Caixotes,
    /// Door facing +lx (1) or -lx (-1); stone (Fort up) or planks.
    Casa { porta: i32, pedra: bool },
    Poco { pedra: bool },
    Barraca,
    Horta,
    Poste,
    /// The hall; with turrets and keep at the Fortress.
    Salao { castelo: bool },
}

impl Tipo {
    /// Does it stop a walker? Houses, the hall, the well, tents and crates;
    /// not stalls (posts), gardens (walk-in), lamps or fires.
    pub fn solido(self) -> bool {
        matches!(self, Tipo::Casa { .. } | Tipo::Salao { .. } | Tipo::Poco { .. } | Tipo::Tenda | Tipo::Caixotes)
    }
}

/// One building over local `x0..=x1 × z0..=z1` (its footprint); `s` varies
/// its look.
#[derive(Clone, Copy, Debug)]
pub struct Predio {
    pub tipo: Tipo,
    pub x0: i32,
    pub x1: i32,
    pub z0: i32,
    pub z1: i32,
    pub s: u32,
}

impl Predio {
    fn em(tipo: Tipo, lx: i32, lz: i32, mx: i32, mz: i32, s: u32) -> Self {
        Self { tipo, x0: lx - mx, x1: lx + mx, z0: lz - mz, z1: lz + mz, s }
    }

    fn ret(tipo: Tipo, x0: i32, x1: i32, z0: i32, z1: i32, s: u32) -> Self {
        Self { tipo, x0: x0.min(x1), x1: x0.max(x1), z0: z0.min(z1), z1: z0.max(z1), s }
    }

    pub fn centro(&self) -> (i32, i32) {
        ((self.x0 + self.x1) / 2, (self.z0 + self.z1) / 2)
    }
}

/// Everything inside territory `l` at village level `vila` (1..=4).
pub fn planta(l: &tr::Lugar, vila: u8) -> Vec<Predio> {
    let q = Quadro::de(l);
    let n = q.meio - 4;
    let k = q.nucleo;
    let mut out = Vec::new();
    let pedra = vila >= 3;
    let largura = n - k - 1;
    let (casa_w, casa_d) = if largura >= 18 { (9, 12) } else { (7, 10) };
    let mut s = l.k as u32 * 7;
    // Down both side strips, off the cross street: houses (tents at camp),
    // doors to the street.
    for lado in [-1, 1] {
        let xa = lado * (k + 2);
        let xb = lado * (k + 2 + casa_w.min(largura - 2));
        let (x0, x1) = (xa.min(xb), xa.max(xb));
        let mut z = -n + 2;
        while z + casa_d < n - 2 {
            if !(z - 1..=z + casa_d + 1).contains(&0) {
                s += 1;
                let zm = z + casa_d / 2;
                match vila {
                    1 => {
                        out.push(Predio::em(Tipo::Tenda, (x0 + x1) / 2, zm, 4, 4, s));
                        if s % 2 == 0 {
                            out.push(Predio::em(Tipo::Fogueira, (x0 + x1) / 2 - lado * 6, zm, 2, 2, s));
                        }
                    }
                    _ => out.push(Predio::ret(Tipo::Casa { porta: -lado, pedra }, x0, x1, z, z + casa_d, s)),
                }
                if vila >= 3 && largura >= 30 {
                    let xc = lado * (k + 4 + casa_w + 3);
                    let xd = xc + lado * casa_w;
                    out.push(Predio::ret(Tipo::Casa { porta: -lado, pedra }, xc, xd, z, z + casa_d, s + 100));
                }
                if vila >= 2 && s % 2 == 0 {
                    out.push(Predio::em(Tipo::Poste, lado * (k + 1), zm + 2, 0, 0, s));
                }
            }
            z += casa_d + 4;
        }
    }
    // The front: well and stalls, or crates and a fire at camp; lamp posts
    // along the main street.
    let zf = (k + n) / 2;
    match vila {
        1 => {
            out.push(Predio::em(Tipo::Caixotes, -k / 2 - 2, zf, 2, 2, s));
            out.push(Predio::em(Tipo::Fogueira, k / 2 + 3, zf, 2, 2, s));
        }
        _ => {
            out.push(Predio::em(Tipo::Poco { pedra }, -k / 2 - 3, zf, 2, 2, s));
            out.push(Predio::em(Tipo::Barraca, k / 2 + 4, zf, 4, 3, s));
            if n - k > 22 {
                out.push(Predio::em(Tipo::Barraca, k / 2 + 4, zf + 11, 4, 3, s + 1));
            }
            let mut z = k;
            while z < n - 2 {
                for lx in [-5, 5] {
                    out.push(Predio::em(Tipo::Poste, lx, z, 0, 0, s));
                }
                z += 8;
            }
        }
    }
    // The back: crates and tents, gardens, the hall.
    let (z0, z1) = (-n, -k - 2);
    let fundo_d = z1 - z0;
    match vila {
        1 => {
            out.push(Predio::em(Tipo::Caixotes, 0, (z0 + z1) / 2, 2, 2, s));
            out.push(Predio::em(Tipo::Tenda, -8, (z0 + z1) / 2, 4, 4, s + 3));
            out.push(Predio::em(Tipo::Tenda, 8, (z0 + z1) / 2, 4, 4, s + 4));
        }
        2 => {
            let w = (k - 2).min(14);
            out.push(Predio::ret(Tipo::Horta, -w - 2, -3, z0 + 1, z1 - 1, s));
            out.push(Predio::ret(Tipo::Horta, 3, w + 2, z0 + 1, z1 - 1, s));
        }
        _ => {
            let half = (k + 4).min(n - 2);
            let d = fundo_d.min(half + 8).max(8);
            out.push(Predio::ret(Tipo::Salao { castelo: vila >= 4 }, -half / 2 - 3, half / 2 + 3, z1 - d, z1 - 1, s));
            if fundo_d > d + 8 {
                let w = (k - 2).min(12);
                out.push(Predio::ret(Tipo::Horta, -n + 2, -n + 2 + w, z0 + 1, z1 - d - 3, s));
                out.push(Predio::ret(Tipo::Horta, n - 2 - w, n - 2, z0 + 1, z1 - d - 3, s));
            }
        }
    }
    out
}

/// The solid footprints of territory `l` (village `vila`, towers when it has
/// walls), in local cells, grown by the hall's turrets.
fn solidos(l: &tr::Lugar, vila: u8, muros: bool) -> Vec<(i32, i32, i32, i32)> {
    let mut v: Vec<(i32, i32, i32, i32)> = planta(l, vila)
        .into_iter()
        .filter(|p| p.tipo.solido())
        .map(|p| match p.tipo {
            Tipo::Salao { castelo: true } => (p.x0 - 3, p.x1 + 3, p.z0 - 3, p.z1 + 3),
            _ => (p.x0, p.x1, p.z0, p.z1),
        })
        .collect();
    if muros {
        v.extend(torres(l).into_iter().map(|t| (t.x0, t.x1, t.z0, t.z1)));
    }
    v
}

/// Is world point `p` inside a solid building or tower of territory `l`?
pub fn dentro_de_predio(l: &tr::Lugar, vila: u8, muros: bool, p: Vec2) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Cache = HashMap<(u8, u8, bool), Vec<(i32, i32, i32, i32)>>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let q = Quadro::de(l);
    let (lx, lz) = q.local_de(p);
    if lx.abs() > q.meio + 12 || lz.abs() > q.meio + 12 {
        return false;
    }
    let mut c = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let lista = c.entry((l.k, vila.clamp(1, 4), muros)).or_insert_with(|| solidos(l, vila.clamp(1, 4), muros));
    lista.iter().any(|&(x0, x1, z0, z1)| lx >= x0 && lx <= x1 && lz >= z0 && lz <= z1)
}

/// Does a step from `de` to `para` walk INTO a building or tower? Stepping
/// out of one (someone caught inside when it rose) is always allowed.
pub fn predio_barra(l: &tr::Lugar, vila: u8, muros: bool, de: Vec2, para: Vec2) -> bool {
    dentro_de_predio(l, vila, muros, para) && !dentro_de_predio(l, vila, muros, de)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_quadro_vai_e_volta_e_o_portao_fica_em_mais_lz() {
        for k in 0..crate::mar::ilhotas().len() as u8 {
            let l = tr::lugar(k).unwrap();
            let q = Quadro::de(&l);
            for (a, b) in [(0, 0), (3, -7), (-12, 5)] {
                let (x, z) = q.cel(a, b);
                assert_eq!(q.local(x, z), (a, b));
            }
            let (x, z) = q.cel(0, q.meio);
            let p = Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
            assert_eq!(tr::segmento_em(l.centro, p), tr::segmento_do_portao(l.fase), "islet {k}");
        }
    }

    /// Every sea islet's dock sits on land with the sea right ahead, out of
    /// the castle; its portal stays clear of the buildings.
    #[test]
    fn o_cais_fica_na_praia_e_o_portal_livre() {
        for k in 0..crate::mar::ilhotas().len() as u8 {
            let l = tr::lugar(k).unwrap();
            let c = tr::pos_do_cais(&l);
            let dir = Vec2::from_angle(tr::angulo_do_segmento(tr::segmento_do_portao(l.fase)));
            assert!(crate::mar::altura(c.x, c.y) > crate::terreno::NIVEL_DO_MAR, "islet {k}: dock in the water");
            let frente = c + dir * 3.0;
            assert!(crate::mar::altura(frente.x, frente.y) <= crate::terreno::NIVEL_DO_MAR, "islet {k}: no sea ahead");
            assert!(tr::norma_do_castelo(c - l.centro) > tr::raio_da_muralha(l.porte), "islet {k}: dock inside");
            for vila in 1..=4 {
                assert!(!dentro_de_predio(&l, vila, true, tr::pos_do_portal_da_ilhota(l.centro)), "islet {k}");
            }
        }
    }

    /// The heart's ring and the main street stay free at every level, so
    /// the claim, the Governor and the way in are never walled off; and a
    /// house does block.
    #[test]
    fn o_coracao_e_a_rua_ficam_livres() {
        for k in (0..crate::mar::ilhotas().len() as u8).chain([tr::PRIMEIRO_FORTE]) {
            let Some(l) = tr::lugar(k) else { continue };
            let q = Quadro::de(&l);
            for vila in 1..=4u8 {
                for lz in -q.nucleo + 4..q.meio - 3 {
                    let (x, z) = q.cel(0, lz);
                    let p = Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
                    assert!(!dentro_de_predio(&l, vila, true, p), "{k} level {vila}: street blocked at lz {lz}");
                }
                for p in [tr::pos_do_governador(l.centro), l.centro] {
                    assert!(!dentro_de_predio(&l, vila, true, p), "{k} level {vila}: the heart is blocked");
                }
            }
            let casa = planta(&l, 3).into_iter().find(|p| matches!(p.tipo, Tipo::Casa { .. })).unwrap();
            let (cx, cz) = casa.centro();
            let (x, z) = q.cel(cx, cz);
            let dentro = Vec2::new((x as f32 + 0.5) * BLOCO, (z as f32 + 0.5) * BLOCO);
            assert!(dentro_de_predio(&l, 3, false, dentro));
        }
    }
}
