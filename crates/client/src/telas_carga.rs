//! THE LOADING SCREENS (owner, 01/12/2026: "give more will to play in the
//! loadings, show prints and scenes like the ones the recorder takes, showing
//! there are bosses, PvP, that the game is dynamic"). 38% of new players left
//! on the very first story step, so the first minutes are what sells the game.
//!
//! Scenes rendered by the game's own recorder (`filme.rs`, `MMO_FILME`), kept
//! as JPEG in `assets/telas/`, shown full screen with a slow zoom, a
//! crossfade every few seconds, a line on what the game has, a tip, and the
//! progress bar.

use macroquad::prelude::*;
use std::cell::RefCell;

/// Seconds each scene stays.
const POR_CENA: f64 = 4.5;
/// Crossfade seconds.
const FUSAO: f64 = 0.8;

/// (image, the line it sells).
const CENAS: &[(&[u8], &str)] = &[
    (include_bytes!("../../../assets/telas/chefe.jpg"), "Bring down colossal bosses with your party"),
    (include_bytes!("../../../assets/telas/mar.jpg"), "Sail your own ship: naval battles, freight and pirates"),
    (include_bytes!("../../../assets/telas/bosque.jpg"), "Seven islands to explore, from forests to the abyss"),
    (include_bytes!("../../../assets/telas/auras.jpg"), "Forge legendary gear and shine with rare auras"),
    (include_bytes!("../../../assets/telas/kogen.jpg"), "From medieval villages to a neon city"),
    (include_bytes!("../../../assets/telas/magica.jpg"), "The Magic Island: hordes, treasure and fast XP"),
    (include_bytes!("../../../assets/telas/geleira.jpg"), "Every island has its own monsters, bosses and dungeons"),
    (include_bytes!("../../../assets/telas/abissal.jpg"), "Dive into the abyss for the rarest drops"),
];

const DICAS: &[&str] = &[
    "Tip: drag a skill UP to make it cast on its own",
    "Tip: COMBAT fights for you; GATHER chops and mines for you",
    "Tip: dailies pay Experience, Fortune and Luck Potions",
    "Tip: freight pays the most gold — and pirates know it",
    "Tip: no piece of gear has a level to wear",
    "Tip: salvage what you don't wear: it's worth materials",
];

thread_local! {
    static TEXTURAS: RefCell<Option<Vec<Option<Texture2D>>>> = const { RefCell::new(None) };
}

fn texturas() -> Vec<Option<Texture2D>> {
    TEXTURAS.with(|t| {
        t.borrow_mut()
            .get_or_insert_with(|| {
                CENAS
                    .iter()
                    .map(|(bytes, _)| {
                        let tx = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Jpeg));
                        tx.set_filter(FilterMode::Linear);
                        Some(tx)
                    })
                    .collect()
            })
            .clone()
    })
}

/// Draws image `t` covering the screen, zoomed by `zoom`, with alpha `a`.
fn cobre(t: &Texture2D, zoom: f32, a: f32) {
    let (w, h) = (screen_width(), screen_height());
    let (iw, ih) = (t.width().max(1.0), t.height().max(1.0));
    let escala = (w / iw).max(h / ih) * zoom;
    let (dw, dh) = (iw * escala, ih * escala);
    draw_texture_ex(
        t,
        (w - dw) * 0.5,
        (h - dh) * 0.5,
        Color::new(1.0, 1.0, 1.0, a),
        DrawTextureParams {
            dest_size: Some(vec2(dw, dh)),
            ..Default::default()
        },
    );
}

/// The loading screen. `desde` = when it started (the scene order starts
/// there, varied per load); `progresso` 0..1 (`None` = no bar); `estado` a
/// short line over the bar ("Loading…", "Connecting…").
pub fn desenha(desde: f64, progresso: Option<f32>, estado: &str) {
    use crate::hud_estilo as e;
    let agora = get_time();
    let (w, h) = (screen_width(), screen_height());
    clear_background(Color::new(0.03, 0.04, 0.06, 1.0));
    let tx = texturas();
    let n = CENAS.len();
    // Each load starts on another scene.
    let base = (desde * 7.0) as usize;
    let t = (agora - desde).max(0.0);
    let k = (t / POR_CENA) as usize;
    let dentro = t - k as f64 * POR_CENA;
    let atual = (base + k) % n;
    let zoom = |d: f64| 1.0 + 0.05 * (d / (POR_CENA + FUSAO)) as f32;
    if let Some(Some(img)) = tx.get(atual) {
        cobre(img, zoom(dentro + FUSAO), 1.0);
    }
    // The next one fades in over the last `FUSAO` seconds.
    if dentro > POR_CENA - FUSAO {
        let a = ((dentro - (POR_CENA - FUSAO)) / FUSAO) as f32;
        if let Some(Some(img)) = tx.get((atual + 1) % n) {
            cobre(img, zoom(dentro - (POR_CENA - FUSAO)), a);
        }
    }
    // A dark band at the bottom for the text and the bar.
    let faixa = h * 0.30;
    // One quad with the gradient in its vertices: no banding.
    let topo = h - faixa;
    let v = |x: f32, y: f32, a: u8| macroquad::models::Vertex::new(x, y, 0.0, 0.0, 0.0, Color::from_rgba(0, 0, 0, a));
    draw_mesh(&macroquad::models::Mesh {
        vertices: vec![v(0.0, topo, 0), v(w, topo, 0), v(w, h, 205), v(0.0, h, 205)],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    });
    let s = e::fator_texto();
    // Which line shows: the current scene's, crossfading with the next.
    let linha = CENAS[if dentro > POR_CENA - FUSAO * 0.5 { (atual + 1) % n } else { atual }].1;
    // Shrunk until it fits the screen's width (a phone held upright).
    let mut tam: u16 = 26;
    while tam > 13 && e::medir_forte(linha, tam) > w * 0.92 {
        tam -= 1;
    }
    e::texto_centro_forte(w * 0.5, h - 112.0 * s, linha, tam, e::OURO);
    let dica = DICAS[(base + k / 2) % DICAS.len()];
    e::texto_centro(w * 0.5, h - 80.0 * s, dica, 15, Color::new(0.92, 0.9, 0.84, 0.9));
    let bw = (w * 0.42).clamp(220.0, 520.0);
    if let Some(p) = progresso {
        let barra = Rect::new(w * 0.5 - bw * 0.5, h - 46.0 * s, bw, 8.0 * s.max(1.0));
        crate::ui::barra(barra, p.clamp(0.0, 1.0));
    }
    e::texto_centro(w * 0.5, h - 22.0 * s, estado, 14, e::alfa(e::SUAVE, 0.9));
}

/// PREVIEW (`MMO_PREVIA_CARGA=1`, debug): the loading screen at a few
/// moments (mid-scene and mid-crossfade), to `MMO_PREVIA_SAIDA`.
#[cfg(debug_assertions)]
pub async fn previa() {
    let saida = std::env::var("MMO_PREVIA_SAIDA").unwrap_or_else(|_| "/tmp/tempest-carga".into());
    std::fs::create_dir_all(&saida).unwrap();
    for (k, atras) in [1.0f64, 4.2, 6.5].into_iter().enumerate() {
        for i in 0..3 {
            desenha(get_time() - atras, Some(0.6), "Loading…");
            if i == 2 {
                get_screen_data().export_png(&format!("{saida}/carga-{k}.png"));
            }
            next_frame().await;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Every scene is a real JPEG, small enough to ship in the app.
    #[test]
    fn as_cenas_sao_jpeg_e_pequenas() {
        let mut total = 0;
        for (bytes, linha) in CENAS {
            assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "{linha}: not a JPEG");
            assert!(bytes.len() < 400_000, "{linha}: {} bytes", bytes.len());
            total += bytes.len();
        }
        assert!(total < 2_500_000, "{total} bytes of loading scenes");
        assert!(!DICAS.is_empty());
    }
}
