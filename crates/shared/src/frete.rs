//! FREIGHT (owner, 30/11/2026): "quests of taking goods from one island to
//! another by sailing only, that pay very well and give a lot of XP but leave
//! you open to PvP". Cut on 15/11/2026 with the trade phase; back by his word.
//!
//! The Harbour Captain loads a freight onto the ship's deck; it is delivered
//! by DOCKING at its island, at the helm of one's own ship. It rides in the
//! same place as a treasure (`items::Tesouro` in `NavioData::conves`), so the
//! whole machinery of carried treasure applies unchanged: the ship is MARKED
//! at sea (anyone may attack it, Peaceful or not), sunk by a player the cargo
//! goes to the killer's deck, sunk by the sea it floats for whoever hauls it,
//! and the loaded ship cannot leave its slot. The Island Portal and the trip
//! to the clan's islet refuse a loaded ship: sailing only.

use crate::items::Tesouro;

/// A `Tesouro::chefe` from here on is a freight, and the rest is its
/// destination (`ARQUIPELAGO` index). Far above any boss kind.
pub const BASE: u16 = 50_000;
const MAX_DESTINOS: u16 = 64;

/// Freights a character may LOAD a game day.
pub const POR_DIA: u32 = 6;
/// Deliveries a day paid in full, one's own and captured ones together...
pub const ENTREGAS_CHEIAS: u32 = 10;
/// ...the ones past it pay this share.
pub const PARCELA_ALEM: f32 = 0.2;

/// Gold per unit of distance for a level 60 (the cap) sailor, and the share
/// of it a level 1 gets.
const OURO_POR_UNIDADE: f32 = 5.0;
const PISO_DO_OURO: f32 = 0.3;
/// Share of the carrier's own level in XP: per 1,000 units, and its bounds.
const XP_POR_MIL: f64 = 0.035;
const XP_MIN: f64 = 0.02;
const XP_MAX: f64 = 0.08;

/// A freight from island `origem` to `destino` taken at internal level `nivel`.
pub fn novo(origem: usize, destino: usize, nivel: u32) -> Tesouro {
    Tesouro {
        chefe: BASE + destino as u16,
        nivel: nivel.min(u16::MAX as u32) as u16,
        origem: origem.min(255) as u8,
        ilhas: 0,
    }
}

/// Where the freight goes (`ARQUIPELAGO` index); `None` = not a freight.
pub fn destino(t: &Tesouro) -> Option<usize> {
    let d = t.chefe.checked_sub(BASE)?;
    (d < MAX_DESTINOS).then_some(d as usize)
}

pub fn e_frete(t: &Tesouro) -> bool {
    destino(t).is_some()
}

/// What the cargo is called ("freight to the Grove", "Colossus Chest").
pub fn nome(t: &Tesouro) -> String {
    match destino(t).and_then(|i| crate::terreno::ARQUIPELAGO.get(i)) {
        Some(d) => format!("freight to {}", d.nome),
        None => crate::navio::NOME_DO_COLOSSO.to_string(),
    }
}

/// Sailing distance between two islands' anchorages, in units.
pub fn distancia(de: usize, para: usize) -> Option<f32> {
    let a = crate::mar::vista_da_ilha(de)?;
    let b = crate::mar::vista_da_ilha(para)?;
    (de != para).then(|| a.fundeadouro().distance(b.fundeadouro()))
}

/// The gold of a delivery over `dist` at internal level `nivel`.
pub fn ouro(dist: f32, nivel: u32) -> u64 {
    let k = PISO_DO_OURO + (1.0 - PISO_DO_OURO) * (nivel.min(60) as f32 / 60.0);
    (dist.max(0.0) * OURO_POR_UNIDADE * k / 50.0).round() as u64 * 50
}

/// The XP of a delivery, on the default curve: a share of the level's cost.
pub fn xp(dist: f32, nivel: u32) -> u64 {
    let parte = (dist.max(0.0) as f64 / 1_000.0 * XP_POR_MIL).clamp(XP_MIN, XP_MAX);
    (crate::progressao::custo_do_nivel(nivel.max(1)) as f64 * parte).round() as u64
}

/// The level a delivery is paid at: a captured freight never pays above the
/// level it was loaded at, so low characters cannot feed a high one.
pub fn nivel_pago(t: &Tesouro, meu: u32) -> u32 {
    (t.nivel as u32).min(meu).max(1)
}

/// Is freight `t` delivered by docking at `ilha` (`ARQUIPELAGO` index),
/// having cast off from zone `de`? Only a real crossing: not from the
/// destination itself.
pub fn entrega(t: &Tesouro, ilha: usize, de: &str) -> bool {
    destino(t) == Some(ilha)
        && !de.is_empty()
        && crate::mar::zona_do_indice(ilha).is_some_and(|z| z != de)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn frete_guarda_o_destino_e_nao_se_confunde_com_bau() {
        let f = novo(1, 0, 22);
        assert_eq!(destino(&f), Some(0));
        assert!(e_frete(&f) && nome(&f).starts_with("freight to"));
        let bau = crate::navio::tesouro_novo(10, 12, Some(1));
        assert!(!e_frete(&bau));
        assert_eq!(nome(&bau), crate::navio::NOME_DO_COLOSSO);
    }

    #[test]
    fn so_entrega_no_destino_vindo_de_outra_ilha() {
        let f = novo(1, 0, 22);
        let (bosque, gelo) = (
            crate::mar::zona_do_indice(0).unwrap(),
            crate::mar::zona_do_indice(1).unwrap(),
        );
        assert!(entrega(&f, 0, gelo));
        assert!(!entrega(&f, 1, gelo), "not its island");
        assert!(!entrega(&f, 0, bosque), "cast off from the destination");
        assert!(!entrega(&f, 0, ""), "no crossing known");
    }

    /// Pays with distance and level, and a full day stays inside a bound.
    #[test]
    fn paga_por_distancia_e_nivel_com_teto_no_dia() {
        let mut maior = 0.0f32;
        for a in crate::mar::ilhas() {
            for b in crate::mar::ilhas() {
                if let Some(d) = distancia(a.ilha, b.ilha) {
                    assert!(d > 100.0, "{} - {}: {d}", a.nome, b.nome);
                    maior = maior.max(d);
                    eprintln!("{} - {}: {d:.0} u, {} gold @60, {} gold @22", a.nome, b.nome, ouro(d, 60), ouro(d, 22));
                }
            }
        }
        assert!(ouro(maior, 60) > ouro(maior / 2.0, 60));
        assert!(ouro(maior, 60) > ouro(maior, 20));
        // A whole day on the longest route: well under half a level.
        let dia = POR_DIA as u64 * xp(maior, 40);
        assert!(dia < crate::progressao::custo_do_nivel(40) / 2);
        assert!(ouro(maior, 60) * POR_DIA as u64 <= 120_000, "{}", ouro(maior, 60));
    }

    #[test]
    fn carga_tomada_paga_pelo_menor_nivel() {
        let f = novo(1, 0, 22);
        assert_eq!(nivel_pago(&f, 60), 22);
        assert_eq!(nivel_pago(&f, 10), 10);
    }
}
