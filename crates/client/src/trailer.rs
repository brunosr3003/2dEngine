//! THE OPENING TRAILER (owner, 01/12/2026: "put a small skippable trailer at
//! the start"; then "play the video itself, it's better than static images —
//! edit it, put captions, sounds and music").
//!
//! The engine has no video decoder, so the video ships as its frames: a cut
//! of the game's own recorder footage (`filme.rs`: the Grove, Kōgen-tō,
//! Abyssia, the naval fleet and a shark fight, a boss, the Magic Island
//! horde, auras), 12.8 s at 20 fps, 768×432 JPEGs packed in
//! `assets/trailer/video.bin`. Each frame is decoded when its time comes into
//! one texture. Over it: letterbox bars, captions in the player's language, a
//! flash on the hits, and a title card. Under it: an original score with the
//! game's own sound effects on the cuts (`assets/trailer/trilha.ogg`). Any
//! tap, click or key skips it.

use macroquad::audio::{load_sound_from_bytes, play_sound, stop_sound, PlaySoundParams};
use macroquad::prelude::*;

const VIDEO: &[u8] = include_bytes!("../../../assets/trailer/video.bin");
const TRILHA: &[u8] = include_bytes!("../../../assets/trailer/trilha.ogg");

/// The title card after the footage, seconds.
const TITULO: f32 = 3.0;

/// (from, to, caption) over the footage.
const LEGENDAS: &[(f32, f32, &str)] = &[
    (0.2, 2.7, "Seven islands to explore"),
    (2.9, 3.9, "Endless hordes"),
    (4.1, 7.5, "Your own ship: naval battles and pirates"),
    (7.7, 9.9, "Colossal bosses"),
    (10.1, 11.3, "Fight together"),
    (11.5, 12.7, "Legendary gear, rare auras"),
];

/// Cuts that land on a hit: a white flash.
const FLASHES: &[f32] = &[4.0, 7.6, 10.0];

/// The packed frames: (fps, [(offset, length)]).
fn indice(v: &[u8]) -> Option<(u32, Vec<(usize, usize)>)> {
    if v.len() < 12 || &v[..4] != b"TVID" {
        return None;
    }
    let u = |i: usize| u32::from_le_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]);
    let (fps, n) = (u(4), u(8) as usize);
    let mut q = Vec::with_capacity(n);
    for k in 0..n {
        let (o, l) = (u(12 + 8 * k) as usize, u(16 + 8 * k) as usize);
        if o + l > v.len() {
            return None;
        }
        q.push((o, l));
    }
    Some((fps, q))
}

fn cobre(t: &Texture2D) {
    let (w, h) = (screen_width(), screen_height());
    let (iw, ih) = (t.width().max(1.0), t.height().max(1.0));
    let escala = (w / iw).max(h / ih);
    let (dw, dh) = (iw * escala, ih * escala);
    draw_texture_ex(
        t,
        (w - dw) * 0.5,
        (h - dh) * 0.5,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(dw, dh)),
            ..Default::default()
        },
    );
}

fn moldura(legenda: Option<(&str, f32)>) {
    use crate::hud_estilo as e;
    let (w, h) = (screen_width(), screen_height());
    let barra = (h * 0.09).min(80.0);
    draw_rectangle(0.0, 0.0, w, barra, BLACK);
    draw_rectangle(0.0, h - barra, w, barra, BLACK);
    if let Some((l, a)) = legenda {
        let mut tam: u16 = 30;
        while tam > 14 && e::medir_forte(l, tam) > w * 0.9 {
            tam -= 1;
        }
        // A soft dark band behind it, so it reads over bright frames.
        let lw = e::medir_forte(l, tam) + 48.0;
        let alto = tam as f32 * 1.7;
        draw_rectangle(w * 0.5 - lw * 0.5, h - barra - 26.0 - alto * 0.72, lw, alto, Color::new(0.0, 0.0, 0.0, 0.45 * a));
        e::texto_centro_forte(w * 0.5, h - barra - 26.0, l, tam, e::alfa(e::OURO, a));
    }
    let pular = "Tap to skip ›";
    let lw = e::medir(pular, 15);
    e::texto(w - lw - 24.0, h - barra * 0.4, pular, 15, e::alfa(e::TEXTO, 0.75));
}

fn titulo(f: f32) {
    use crate::hud_estilo as e;
    let (w, h) = (screen_width(), screen_height());
    clear_background(Color::new(0.02, 0.03, 0.05, 1.0));
    let a = (f * 3.0).min(1.0) * (1.0 - ((f - 0.8) * 5.0).clamp(0.0, 1.0));
    let tam = (w / 9.0).clamp(48.0, 140.0) as u16;
    e::texto_centro_forte(w * 0.5, h * 0.48, "TEMPEST", tam, e::alfa(e::OURO, a));
    e::texto_centro(w * 0.5, h * 0.48 + tam as f32 * 0.6, "Your adventure begins", 20, e::alfa(e::TEXTO, a * 0.9));
}

fn pulou() -> bool {
    is_mouse_button_pressed(MouseButton::Left)
        || touches().iter().any(|t| t.phase == TouchPhase::Started)
        || get_last_key_pressed().is_some()
}

/// Plays the trailer, returning when it ends or is skipped. `MMO_SEM_TRAILER`
/// turns it off (tests, the recorder, benchmarks).
pub async fn tocar() {
    if std::env::var("MMO_SEM_TRAILER").is_ok() {
        return;
    }
    let Some((fps, quadros)) = indice(VIDEO) else {
        return;
    };
    if quadros.is_empty() || fps == 0 {
        return;
    }
    let decodifica = |k: usize| {
        let (o, l) = quadros[k];
        Image::from_file_with_format(&VIDEO[o..o + l], Some(ImageFormat::Jpeg)).ok()
    };
    let Some(primeiro) = decodifica(0) else {
        return;
    };
    let textura = Texture2D::from_image(&primeiro);
    textura.set_filter(FilterMode::Linear);
    let som = load_sound_from_bytes(TRILHA).await.ok();
    // Let the first frame settle (window size, fonts) before the clock.
    next_frame().await;
    if let Some(s) = &som {
        play_sound(s, PlaySoundParams { looped: false, volume: 0.8 });
    }
    let inicio = get_time();
    let filme = quadros.len() as f32 / fps as f32;
    let total = filme + TITULO;
    let mut mostrado = 0usize;
    let mut saindo: Option<f64> = None;
    loop {
        let t = (get_time() - inicio) as f32;
        if saindo.is_none() && pulou() {
            saindo = Some(get_time());
        }
        if t >= total {
            break;
        }
        clear_background(BLACK);
        if t < filme {
            let k = ((t * fps as f32) as usize).min(quadros.len() - 1);
            if k != mostrado {
                if let Some(img) = decodifica(k) {
                    textura.update(&img);
                }
                mostrado = k;
            }
            cobre(&textura);
            for &c in FLASHES {
                let d = t - c;
                if (0.0..0.18).contains(&d) {
                    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(1.0, 1.0, 1.0, 0.5 * (1.0 - d / 0.18)));
                }
            }
            let legenda = LEGENDAS.iter().find(|(a, b, _)| t >= *a && t < *b).map(|(a, b, l)| {
                let alfa = ((t - a) / 0.2).min((b - t) / 0.2).clamp(0.0, 1.0);
                (*l, alfa)
            });
            moldura(legenda);
        } else {
            titulo((t - filme) / TITULO);
            moldura(None);
        }
        // Debug: `MMO_TRAILER_PRINTS=<dir>` saves a frame every second.
        #[cfg(debug_assertions)]
        if let Ok(dir) = std::env::var("MMO_TRAILER_PRINTS") {
            let seg = t as u32;
            if (t - seg as f32) < get_frame_time() {
                let _ = std::fs::create_dir_all(&dir);
                get_screen_data().export_png(&format!("{dir}/trailer-{seg:02}.png"));
            }
        }
        // Skipping fades to black fast, sound and all.
        if let Some(s) = saindo {
            let f = ((get_time() - s) / 0.3) as f32;
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, f.min(1.0)));
            if f >= 1.0 {
                break;
            }
        }
        next_frame().await;
    }
    if let Some(s) = &som {
        stop_sound(s);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// The packed video reads back: 20 fps, a dozen seconds of JPEG frames,
    /// small enough for the app; the captions sit inside the footage.
    #[test]
    fn o_video_empacotado_le_e_cabe() {
        let (fps, q) = indice(VIDEO).expect("TVID");
        assert_eq!(fps, 20);
        let seg = q.len() as f32 / fps as f32;
        assert!((10.0..=16.0).contains(&seg), "{seg} s");
        for &(o, l) in &q {
            assert_eq!(&VIDEO[o..o + 3], &[0xFF, 0xD8, 0xFF]);
            assert!(l < 80_000);
        }
        assert!(VIDEO.len() < 8_000_000);
        assert_eq!(&TRILHA[..4], b"OggS");
        for (a, b, _) in LEGENDAS {
            assert!(a < b && *b <= seg + 0.01);
        }
    }
}
