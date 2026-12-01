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
use shared::terreno::BLOCO;
use shared::territorio as tr;

use crate::vegetacao::VOX;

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
            crate::castelo::pecas(&l, vila)
                .into_iter()
                .filter(|md| !md.idx.is_empty())
                .map(|md| Mesh {
                    vertices: md.verts,
                    indices: md.idx,
                    texture: None,
                })
                .collect()
        });
        // A hair up, so the streets (a cell under the top) never fight the
        // ground for the same plane.
        let modelo = Mat4::from_translation(vec3(0.0, chao + 0.08, 0.0)) * Mat4::from_scale(Vec3::splat(BLOCO / VOX));
        for ml in malhas.iter() {
            crate::gpu_estatica::desenha_voxel(ml, modelo, [0.0; 4], Default::default());
        }
    });
}

/// PREVIEW (`MMO_PREVIA_VILA=1`, debug builds): an islet (`MMO_PREVIA_ILHOTA`,
/// default 3) at every village level with its wall at a matching level,
/// from above, from the gate (open; shut on the last), and close, to PNGs
/// in `MMO_PREVIA_SAIDA` (default /tmp/tempest-vila).
#[cfg(debug_assertions)]
pub async fn previa_vila() {
    use crate::castelo::{modelo_da_muralha, pecas, Tema};
    let saida = std::env::var("MMO_PREVIA_SAIDA").unwrap_or_else(|_| "/tmp/tempest-vila".into());
    std::fs::create_dir_all(&saida).unwrap();
    let rt = render_target_ex(1280, 800, RenderTargetParams { depth: true, sample_count: 1 });
    let k: u8 = std::env::var("MMO_PREVIA_ILHOTA").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let l = tr::lugar(k).expect("islet");
    let r = tr::raio_da_muralha(l.porte);
    let c = vec3(l.centro.x, 0.0, l.centro.y);
    let portao = tr::segmento_do_portao(l.fase);
    let fora = ::glam::Vec2::from_angle(tr::angulo_do_segmento(portao));
    let f3 = vec3(fora.x, 0.0, fora.y);
    let lado = vec3(-fora.y, 0.0, fora.x);
    for vila in 1..=4u8 {
        let muro = [2u8, 3, 5, 9][vila as usize - 1];
        let fechado = vila == 4;
        let mut malhas: Vec<Mesh> = pecas(&l, vila)
            .into_iter()
            .map(|md| Mesh { vertices: md.verts, indices: md.idx, texture: None })
            .collect();
        for seg in 0..tr::SEGMENTOS_DA_MURALHA {
            let md = modelo_da_muralha(&l, seg, Tema::do_nivel(muro), seg == portao, false, fechado && seg == portao);
            malhas.push(Mesh { vertices: md.verts, indices: md.idx, texture: None });
        }
        for (vista, de, alvo) in [
            ("cima", c + f3 * (r * 1.6) + lado * (r * 0.6) + vec3(0.0, r * 1.5, 0.0), c),
            ("portao", c + f3 * (r + 22.0) + lado * 9.0 + vec3(0.0, 7.0, 0.0), c + f3 * r + vec3(0.0, 4.0, 0.0)),
            ("dentro", c + f3 * (r * 0.45) + lado * (r * 0.3) + vec3(0.0, 5.0, 0.0), c - f3 * (r * 0.6) + vec3(0.0, 4.0, 0.0)),
        ] {
            for _ in 0..3 {
                set_camera(&Camera3D {
                    position: de,
                    target: alvo,
                    up: Vec3::Y,
                    fovy: 0.9,
                    projection: Projection::Perspective,
                    render_target: Some(rt.clone()),
                    ..Default::default()
                });
                clear_background(Color::new(0.55, 0.72, 0.86, 1.0));
                draw_plane(c, vec2(r * 2.2, r * 2.2), None, Color::new(0.41, 0.66, 0.30, 1.0));
                draw_cylinder(c, 0.12, 0.12, 6.5, None, Color::new(0.36, 0.25, 0.15, 1.0));
                let modelo = Mat4::from_translation(vec3(0.0, 0.08, 0.0)) * Mat4::from_scale(Vec3::splat(BLOCO / VOX));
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
                let pecas = crate::castelo::pecas(&l, vila);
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
