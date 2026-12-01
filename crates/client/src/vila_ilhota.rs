//! THE ISLET'S SETTLEMENT (owner, 29/11/2026: "as ilhas qnd upadas tem q ter
//! mais cara de ilha msm, ta tipo so uma parede, tem q ter cara de vila
//! depois forte dps castelo"): what stands between the heart's ring and the
//! wall grows with the village level (`territorio::trilha::VILA`):
//!
//! - Camp (1, and a FREE islet: its garrison's camp): tents, campfires,
//!   firewood and crates.
//! - Village (2): wooden houses with thatch, a well, lamp posts, a wooden
//!   watchtower by the gate path.
//! - Fort (3): stone houses with red roofs and lit windows, a stone KEEP
//!   opposite the gate, two stone watchtowers.
//! - Fortress (4): a CASTLE — a bigger dark-stone keep with four turrets
//!   and banners — plus towers round the ring.
//!
//! Drawing only (walk-through): the buildings sit in the band between the
//! claim ring (`RAIO_DO_NUCLEO`) and the wall, off the gate's path. Each
//! building is its own small voxel piece (a mesh's indices are `u16`), in
//! WORLD cells of `BLOCO` like the castle wall, built once per (territory,
//! village level) and cached.

use std::cell::RefCell;
use std::collections::HashMap;

use macroquad::models::Mesh;
use macroquad::prelude::*;
use shared::terreno::{Material, BLOCO};
use shared::territorio as tr;

use crate::vegetacao::{malha, Modelo, Volume, VOX};

thread_local! {
    static VILAS: RefCell<HashMap<(u8, u8), Vec<Mesh>>> = RefCell::new(HashMap::new());
}

/// How far the settlement is drawn from the eye (u).
const ALCANCE: f32 = 260.0;

/// The look shown for territory `k`: its village level, or the garrison's
/// camp (1) when nobody holds it.
pub fn nivel_visivel(k: u8) -> u8 {
    crate::mar_ui::dono_da_ilhota(k)
        .map(|d| d.niveis[tr::trilha::VILA].max(1))
        .unwrap_or(1)
}

/// Draws territory `k`'s settlement on ground height `chao` (its heart's).
pub fn desenha(k: u8, chao: f32) {
    let Some(l) = tr::lugar(k) else {
        return;
    };
    if let Some(o) = crate::mar_cena::olho() {
        if vec2(o.x, o.z).distance(vec2(l.centro.x, l.centro.y)) > ALCANCE {
            return;
        }
    }
    let vila = nivel_visivel(k).min(4);
    VILAS.with(|m| {
        let mut m = m.borrow_mut();
        let malhas = m.entry((k, vila)).or_insert_with(|| {
            pecas(&l, vila)
                .into_iter()
                .filter(|md| !md.idx.is_empty())
                .map(|md| Mesh {
                    vertices: md.verts,
                    indices: md.idx,
                    texture: None,
                })
                .collect()
        });
        let modelo = Mat4::from_translation(vec3(0.0, chao, 0.0)) * Mat4::from_scale(Vec3::splat(BLOCO / VOX));
        for ml in malhas.iter() {
            crate::gpu_estatica::desenha_voxel(ml, modelo, [0.0; 4], Default::default());
        }
    });
}

fn cel(v: f32) -> i32 {
    (v / BLOCO).floor() as i32
}

/// One piece: a volume round world point `p`, `meia` cells each way and
/// `alto` cells up, filled by `f` (given the centre cell).
fn peca(p: ::glam::Vec2, meia: i32, alto: i32, f: impl FnOnce(&mut Volume, i32, i32)) -> Modelo {
    let (cx, cz) = (cel(p.x), cel(p.y));
    let mut v = Volume::novo([cx - meia - 2, -3, cz - meia - 2], [2 * meia + 5, alto + 6, 2 * meia + 5]);
    f(&mut v, cx, cz);
    malha(&v)
}

fn caixa(v: &mut Volume, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32, m: Material) {
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                v.poe(x, y, z, m);
            }
        }
    }
}

/// Merlons on the rim of the square `x0..=x1 × z0..=z1` at height `y`.
fn ameias(v: &mut Volume, x0: i32, x1: i32, z0: i32, z1: i32, y: i32, m: Material) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            let borda = x == x0 || x == x1 || z == z0 || z == z1;
            if borda && (x + z) % 2 == 0 {
                v.poe(x, y, z, m);
            }
        }
    }
}

// ───────────────────────────── the pieces ─────────────────────────────

fn tenda(p: ::glam::Vec2, s: u32) -> Modelo {
    let pano = [Material::PetalaBranca, Material::Terra, Material::FolhaSeca][s as usize % 3];
    // An A-frame: a ridge along x, the cloth sloping down both sides; the
    // ends are open (dark inside) with a pole at each.
    let ao_longo_x = s % 2 == 0;
    peca(p, 4, 6, |v, cx, cz| {
        let (comp, meia) = (3, 3);
        for y in 0..=meia {
            let a = meia - y;
            for t in -comp..=comp {
                for lado in [-a, a] {
                    let (x, z) = if ao_longo_x { (cx + t, cz + lado) } else { (cx + lado, cz + t) };
                    v.poe(x, y, z, pano);
                }
            }
        }
        for t in [-comp, comp] {
            for y in 0..meia {
                for k in -(meia - y - 1)..=(meia - y - 1) {
                    let (x, z) = if ao_longo_x { (cx + t, cz + k) } else { (cx + k, cz + t) };
                    v.poe(x, y, z, Material::RochaEscura);
                }
            }
            let (x, z) = if ao_longo_x { (cx + t, cz) } else { (cx, cz + t) };
            caixa(v, x, x, meia, meia + 1, z, z, Material::Tronco);
        }
    })
}

fn fogueira(p: ::glam::Vec2) -> Modelo {
    peca(p, 2, 3, |v, cx, cz| {
        for (dx, dz) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            v.poe(cx + dx, 0, cz + dz, Material::Rocha);
        }
        v.poe(cx, 0, cz, Material::Tronco);
        v.poe(cx, 1, cz, Material::PetalaVermelha);
        v.poe(cx, 2, cz, Material::PetalaAmarela);
        // Logs to sit on.
        caixa(v, cx - 2, cx + 2, 0, 0, cz + 2, cz + 2, Material::Tronco);
    })
}

fn lenha_e_caixas(p: ::glam::Vec2) -> Modelo {
    peca(p, 3, 3, |v, cx, cz| {
        caixa(v, cx - 2, cx + 1, 0, 0, cz - 1, cz, Material::Tronco);
        caixa(v, cx - 1, cx, 1, 1, cz - 1, cz, Material::Tronco);
        caixa(v, cx + 2, cx + 3, 0, 1, cz + 1, cz + 2, Material::FolhaSeca);
        v.poe(cx + 2, 2, cz + 1, Material::Terra);
    })
}

/// A house: wood and thatch (`pedra` false) or stone with red tiles and lit
/// windows. Its door faces `porta` (the heart).
fn casa(p: ::glam::Vec2, porta: ::glam::Vec2, pedra: bool, s: u32) -> Modelo {
    let (parede, canto, telhado) = if pedra {
        (Material::Calcada, Material::Rocha, Material::PetalaVermelha)
    } else {
        (Material::Tronco, Material::TroncoBranco, Material::FolhaSeca)
    };
    let (hx, hz) = if s % 2 == 0 { (3, 2) } else { (2, 3) };
    let alto = if pedra { 5 } else { 4 };
    let d = porta - p;
    peca(p, 4, alto + 5, |v, cx, cz| {
        let (x0, x1, z0, z1) = (cx - hx, cx + hx, cz - hz, cz + hz);
        caixa(v, x0, x1, -2, -1, z0, z1, Material::Rocha);
        for x in x0..=x1 {
            for z in z0..=z1 {
                let borda = x == x0 || x == x1 || z == z0 || z == z1;
                if !borda {
                    continue;
                }
                let quina = (x == x0 || x == x1) && (z == z0 || z == z1);
                for y in 0..alto {
                    v.poe(x, y, z, if quina { canto } else { parede });
                }
                // Windows mid-wall.
                if pedra && !quina && (x + z) % 3 == 0 {
                    v.poe(x, 2, z, Material::JanelaAcesa);
                }
            }
        }
        // The door, on the wall that faces the heart.
        let (px, pz) = if d.x.abs() > d.y.abs() {
            (if d.x > 0.0 { x1 } else { x0 }, cz)
        } else {
            (cx, if d.y > 0.0 { z1 } else { z0 })
        };
        for y in 0..2 {
            v.poe(px, y, pz, Material::RochaEscura);
        }
        // Gable roof along the long side.
        let ao_longo_x = hx >= hz;
        let meia_curta = if ao_longo_x { hz } else { hx };
        for k in 0..=meia_curta + 1 {
            let y = alto + k;
            let a = meia_curta + 1 - k;
            if ao_longo_x {
                caixa(v, x0 - 1, x1 + 1, y, y, cz - a, cz + a, telhado);
            } else {
                caixa(v, cx - a, cx + a, y, y, z0 - 1, z1 + 1, telhado);
            }
        }
        // A chimney on a stone house.
        if pedra {
            caixa(v, x1 - 1, x1 - 1, alto, alto + meia_curta + 2, z0 + 1, z0 + 1, Material::RochaEscura);
        }
    })
}

fn poco(p: ::glam::Vec2) -> Modelo {
    peca(p, 2, 6, |v, cx, cz| {
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                if x == cx && z == cz {
                    v.poe(x, -1, z, Material::Agua);
                } else {
                    v.poe(x, 0, z, Material::Rocha);
                    v.poe(x, 1, z, Material::Calcada);
                }
            }
        }
        caixa(v, cx - 1, cx - 1, 2, 4, cz, cz, Material::Tronco);
        caixa(v, cx + 1, cx + 1, 2, 4, cz, cz, Material::Tronco);
        caixa(v, cx - 2, cx + 2, 5, 5, cz - 1, cz + 1, Material::FolhaSeca);
    })
}

fn lampiao(p: ::glam::Vec2) -> Modelo {
    peca(p, 1, 6, |v, cx, cz| {
        caixa(v, cx, cx, 0, 4, cz, cz, Material::Tronco);
        v.poe(cx, 5, cz, Material::JanelaAcesa);
        v.poe(cx, 6, cz, Material::RochaEscura);
    })
}

/// A watchtower: wooden on stilts (`pedra` false) or solid stone.
fn torre_de_vigia(p: ::glam::Vec2, pedra: bool) -> Modelo {
    let h = if pedra { 14 } else { 11 };
    peca(p, 3, h + 4, |v, cx, cz| {
        if pedra {
            caixa(v, cx - 2, cx + 2, -2, h - 1, cz - 2, cz + 2, Material::Calcada);
            caixa(v, cx - 3, cx + 3, h, h, cz - 3, cz + 3, Material::Rocha);
            ameias(v, cx - 3, cx + 3, cz - 3, cz + 3, h + 1, Material::Calcada);
            for y in [4, 9] {
                v.poe(cx, y, cz + 2, Material::JanelaAcesa);
                v.poe(cx + 2, y, cz, Material::JanelaAcesa);
            }
        } else {
            for (dx, dz) in [(-2, -2), (2, -2), (-2, 2), (2, 2)] {
                caixa(v, cx + dx, cx + dx, -2, h - 1, cz + dz, cz + dz, Material::Tronco);
            }
            caixa(v, cx - 2, cx + 2, h, h, cz - 2, cz + 2, Material::Tronco);
            ameias(v, cx - 2, cx + 2, cz - 2, cz + 2, h + 1, Material::TroncoBranco);
            for k in 0..3 {
                caixa(v, cx - 1 + k, cx - 1 + k, h + 2 + k.min(1), h + 3, cz - 1 + k, cz - 1 + k, Material::FolhaSeca);
            }
        }
    })
}

/// THE KEEP (Fort) or THE CASTLE (Fortress): a square stone tower, lit
/// windows and a red banner; the castle is bigger, dark stone, with four
/// round-ish turrets, marble trim and red roofs on the turrets.
fn torre_de_menagem(p: ::glam::Vec2, castelo: bool) -> Modelo {
    let (meia, h) = if castelo { (6, 18) } else { (4, 13) };
    let (corpo, friso) = if castelo {
        (Material::CalcadaEscura, Material::Marmore)
    } else {
        (Material::Calcada, Material::Rocha)
    };
    peca(p, meia + 3, h + 12, |v, cx, cz| {
        let (x0, x1, z0, z1) = (cx - meia, cx + meia, cz - meia, cz + meia);
        caixa(v, x0, x1, -2, h - 1, z0, z1, corpo);
        caixa(v, x0 - 1, x1 + 1, h, h, z0 - 1, z1 + 1, friso);
        ameias(v, x0 - 1, x1 + 1, z0 - 1, z1 + 1, h + 1, corpo);
        caixa(v, x0 - 1, x1 + 1, 0, 0, z0 - 1, z1 + 1, friso);
        // Windows in rows, on every face.
        for y in (3..h - 2).step_by(4) {
            for k in (x0 + 2..x1 - 1).step_by(3) {
                v.poe(k, y, z0, Material::JanelaAcesa);
                v.poe(k, y, z1, Material::JanelaAcesa);
            }
            for k in (z0 + 2..z1 - 1).step_by(3) {
                v.poe(x0, y, k, Material::JanelaAcesa);
                v.poe(x1, y, k, Material::JanelaAcesa);
            }
        }
        // The door on every side would be odd: one big gate on the low-z face.
        caixa(v, cx - 1, cx + 1, 0, 3, z0, z0, Material::RochaEscura);
        // The banner pole and cloth.
        caixa(v, cx, cx, h + 1, h + 7, cz, cz, Material::Tronco);
        caixa(v, cx + 1, cx + 3, h + 4, h + 6, cz, cz, Material::PetalaVermelha);
        if castelo {
            for (tx, tz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
                let th = h + 5;
                caixa(v, tx - 2, tx + 2, -2, th - 1, tz - 2, tz + 2, corpo);
                caixa(v, tx - 2, tx + 2, th - 2, th - 2, tz - 2, tz + 2, friso);
                // A pointed red roof.
                for (k, a) in [3, 2, 1, 0].iter().enumerate() {
                    let y = th + k as i32;
                    caixa(v, tx - a, tx + a, y, y, tz - a, tz + a, Material::PetalaVermelha);
                }
                v.poe(tx, th + 2, tz + 2, Material::JanelaAcesa);
            }
        }
    })
}

// ───────────────────────────── the layout ─────────────────────────────

/// Every piece of territory `l` at village level `vila` (1..=4).
pub(crate) fn pecas(l: &tr::Lugar, vila: u8) -> Vec<Modelo> {
    use std::f32::consts::{PI, TAU};
    let c = ::glam::Vec2::new(l.centro.x, l.centro.y);
    let r = tr::raio_da_muralha(l.porte);
    // The band between the claim ring and the wall.
    let rb = tr::RAIO_DO_NUCLEO + (r - tr::RAIO_DO_NUCLEO) * 0.5;
    let portao = tr::angulo_do_segmento(tr::segmento_do_portao(l.fase));
    let fundo = portao + PI;
    let em = |a: f32, rr: f32| c + ::glam::Vec2::from_angle(a) * rr;
    // Angular distance, wrapped.
    let longe = |a: f32, b: f32| {
        let d = (a - b).rem_euclid(TAU);
        d.min(TAU - d)
    };
    let n_casas = match l.porte {
        tr::GRANDE => 10,
        tr::MEDIA => 8,
        tr::FORTE => 7,
        _ => 6,
    };
    let mut out = Vec::new();
    // The ring of homes: off the gate's path, and off the keep's spot from
    // the Fort up.
    let mut i = 0u32;
    for s in 0..n_casas + 3 {
        let a = portao + (s as f32 + 0.5) / (n_casas + 3) as f32 * TAU;
        if longe(a, portao) < 0.55 || (vila >= 3 && longe(a, fundo) < 0.7) {
            continue;
        }
        let p = em(a, rb);
        let semente = l.k as u32 * 31 + s;
        match vila {
            1 => {
                out.push(if i % 3 == 2 { lenha_e_caixas(p) } else { tenda(p, semente) });
                if i % 3 == 0 {
                    out.push(fogueira(em(a + 0.12, rb - 3.0)));
                }
            }
            _ => out.push(casa(p, c, vila >= 3, semente)),
        }
        // Lamp posts between the homes, on the heart side.
        if vila >= 2 && i % 2 == 1 {
            out.push(lampiao(em(a + PI / (n_casas + 3) as f32, rb - 2.8)));
        }
        i += 1;
    }
    match vila {
        1 => {}
        2 => {
            out.push(poco(em(fundo, tr::RAIO_DO_NUCLEO - 4.5)));
            out.push(torre_de_vigia(em(portao + 0.42, rb + 1.0), false));
        }
        _ => {
            let castelo = vila >= 4;
            out.push(poco(em(portao + 0.9, tr::RAIO_DO_NUCLEO - 4.0)));
            out.push(torre_de_menagem(em(fundo, rb + if castelo { 0.5 } else { 0.0 }), castelo));
            for lado in [-1.0f32, 1.0] {
                out.push(torre_de_vigia(em(portao + lado * 0.42, rb + 1.0), true));
            }
            if castelo {
                for lado in [-1.0f32, 1.0] {
                    out.push(torre_de_vigia(em(fundo + lado * 1.35, rb + 1.0), true));
                }
            }
        }
    }
    out
}

/// PREVIEW (`MMO_PREVIA_VILA=1`, debug builds): an islet (`MMO_PREVIA_ILHOTA`,
/// default 3) at every village level, from above and from the gate, to PNGs
/// in `MMO_PREVIA_SAIDA` (default /tmp/tempest-vila).
#[cfg(debug_assertions)]
pub async fn previa_vila() {
    let saida = std::env::var("MMO_PREVIA_SAIDA").unwrap_or_else(|_| "/tmp/tempest-vila".into());
    std::fs::create_dir_all(&saida).unwrap();
    let rt = render_target_ex(1280, 800, RenderTargetParams { depth: true, sample_count: 1 });
    let k: u8 = std::env::var("MMO_PREVIA_ILHOTA").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let l = tr::lugar(k).expect("islet");
    let r = tr::raio_da_muralha(l.porte);
    let c = vec3(l.centro.x, 0.0, l.centro.y);
    let fora = ::glam::Vec2::from_angle(tr::angulo_do_segmento(tr::segmento_do_portao(l.fase)));
    let f3 = vec3(fora.x, 0.0, fora.y);
    for vila in 1..=4u8 {
        let malhas: Vec<Mesh> = pecas(&l, vila)
            .into_iter()
            .map(|md| Mesh { vertices: md.verts, indices: md.idx, texture: None })
            .collect();
        for (vista, de) in [
            ("cima", c + f3 * (r * 0.9) + vec3(0.0, r * 1.5, 0.0)),
            ("portao", c + f3 * (r + 16.0) + vec3(6.0, 10.0, 6.0)),
        ] {
            for _ in 0..3 {
                set_camera(&Camera3D {
                    position: de,
                    target: c,
                    up: Vec3::Y,
                    fovy: 0.9,
                    projection: Projection::Perspective,
                    render_target: Some(rt.clone()),
                    ..Default::default()
                });
                clear_background(Color::new(0.55, 0.72, 0.86, 1.0));
                draw_plane(c, vec2(r + 30.0, r + 30.0), None, Color::new(0.38, 0.6, 0.3, 1.0));
                draw_cylinder(c, 0.15, 0.15, 6.5, None, Color::new(0.4, 0.3, 0.2, 1.0));
                let modelo = Mat4::from_scale(Vec3::splat(BLOCO / VOX));
                for ml in &malhas {
                    crate::gpu_estatica::desenha_voxel(ml, modelo, [0.0; 4], Default::default());
                }
                set_default_camera();
                rt.texture.get_texture_data().export_png(&format!("{saida}/vila-{vila}-{vista}.png"));
                next_frame().await;
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Every level of every territory builds, grows with the level, and no
    /// piece overflows a `u16` mesh.
    #[test]
    fn a_vila_cresce_com_o_nivel_e_cabe_nas_malhas() {
        for k in (0..shared::mar::ilhotas().len() as u8).chain([tr::PRIMEIRO_FORTE]) {
            let Some(l) = tr::lugar(k) else {
                continue;
            };
            let mut antes = 0;
            for vila in 1..=4u8 {
                let pecas = pecas(&l, vila);
                assert!(!pecas.is_empty(), "territory {k} level {vila}");
                let quads: usize = pecas.iter().map(|m| m.idx.len() / 6).sum();
                for m in &pecas {
                    assert!(m.verts.len() < u16::MAX as usize);
                }
                if vila >= 2 {
                    assert!(quads > antes, "territory {k}: level {vila} has more than {}", vila - 1);
                }
                antes = quads;
            }
        }
    }
}
