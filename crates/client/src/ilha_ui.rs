//! TERRITORIES, phase 4 (docs/TERRITORIOS.md): the GOVERNOR's and the
//! FARMER's panels on a held islet. The Governor raises the village and
//! its defences (walls, gates, cannons, defenders); the Farmer the islet's
//! resources (lumber, quarry, energy). Each row: the level and its cap, the
//! next level's materials (what I have / what it needs) and gold, Upgrade.
//! The server checks everything again and writes it (`PedidoNavio::
//! MelhorarIlha`).

use crate::hud_estilo as e;
use crate::ui::Toque as _;
use macroquad::prelude::*;
use shared::navio::PedidoNavio;
use shared::territorio as tr;

#[derive(Default)]
pub struct IlhaUi {
    /// Open on (islet, the Governor's panel?).
    pub aberto: Option<(u8, bool)>,
    /// Tapped the Governor (true) or the Farmer from afar: the panel opens
    /// on arrival. (which, until when)
    indo: Option<(bool, f64)>,
    /// Where the open panel was drawn last frame: a tap there is the
    /// panel's, not the world's (it walked the character, 28/11/2026).
    ret: Option<Rect>,
    /// THE ISLET CHEST's panel, open on (islet).
    pub bau: Option<u8>,
    /// Tapped the chest from afar: it opens on arrival (until when).
    indo_ao_bau: Option<f64>,
}

/// By a held territory's CHEST (anyone's — anyone may donate): its index.
fn bau_perto(w: &crate::world::World) -> Option<u8> {
    let l = crate::mar_ui::lugar_aqui(w)?;
    crate::mar_ui::dono_da_ilhota(l.k)?;
    let eu = w.ents.get(&w.self_id?)?;
    let p = ::glam::Vec2::new(eu.render_pos.x, eu.render_pos.y);
    (p.distance(tr::pos_do_bau(l.centro)) <= tr::ALCANCE_DO_NPC).then_some(l.k)
}

/// What can be given to the chest: everything an upgrade asks for, and gold.
fn doaveis() -> Vec<u16> {
    let mut v = vec![shared::item_id::GOLD];
    for t in 0..tr::N_TRILHAS {
        for n in 1..=10 {
            for (item, _) in tr::custo(t, n).0 {
                if !v.contains(&item) {
                    v.push(item);
                }
            }
        }
    }
    v
}

/// Ashore at an islet's dock.
fn no_cais(w: &crate::world::World) -> bool {
    let Some(l) = crate::mar_ui::lugar_aqui(w) else {
        return false;
    };
    if tr::e_forte(l.k) {
        return false;
    }
    let Some(eu) = w.self_id.and_then(|id| w.ents.get(&id)) else {
        return false;
    };
    let p = ::glam::Vec2::new(eu.render_pos.x, eu.render_pos.y);
    p.distance(tr::pos_do_cais(&l)) <= tr::ALCANCE_DO_CAIS
}

/// At the portal of an islet my clan holds.
pub fn no_portal_do_cla(w: &crate::world::World) -> bool {
    let Some(l) = crate::mar_ui::lugar_aqui(w) else {
        return false;
    };
    let Some(dono) = crate::mar_ui::dono_da_ilhota(l.k) else {
        return false;
    };
    if dono.tag.is_empty() || Some(dono.tag.as_str()) != crate::mapa::minha_tag_de_cla().as_deref() {
        return false;
    }
    let Some(eu) = w.self_id.and_then(|id| w.ents.get(&id)) else {
        return false;
    };
    let p = ::glam::Vec2::new(eu.render_pos.x, eu.render_pos.y);
    p.distance(tr::pos_do_portal_da_ilhota(l.centro)) <= tr::ALCANCE_DO_CAIS
}

/// The button by the islet portal ("Island Portal"); `true` when tapped.
pub fn botao_do_portal(z: &crate::hud_layout::Zonas, w: &crate::world::World) -> bool {
    if !no_portal_do_cla(w) {
        return false;
    }
    crate::ui::botao(ret_da_pilula(z), "Island Portal", true)
}

/// Does my clan hold an islet (the travel menu's "Clan islet" row)?
pub fn meu_cla_tem_ilhota() -> bool {
    let Some(minha) = crate::mapa::minha_tag_de_cla() else {
        return false;
    };
    (0..shared::mar::ilhotas().len() as u8)
        .any(|k| crate::mar_ui::dono_da_ilhota(k).is_some_and(|d| !d.tag.is_empty() && d.tag == minha))
}

/// By my clan's gate while it is shut (war hours): `Some(inside?)`.
fn no_meu_portao(w: &crate::world::World) -> Option<bool> {
    let l = crate::mar_ui::lugar_aqui(w)?;
    let dono = crate::mar_ui::dono_da_ilhota(l.k)?;
    if dono.tag.is_empty() || Some(dono.tag.as_str()) != crate::mapa::minha_tag_de_cla().as_deref() {
        return None;
    }
    if !crate::mar_ui::em_guerra(l.k) {
        return None;
    }
    let eu = w.ents.get(&w.self_id?)?;
    let p = ::glam::Vec2::new(eu.render_pos.x, eu.render_pos.y);
    let g = tr::pos_do_segmento(l.centro, l.porte, tr::segmento_do_portao(l.fase));
    (p.distance(g) <= tr::ALCANCE_DO_PORTAO)
        .then(|| tr::norma_do_castelo(p - l.centro) < tr::raio_da_muralha(l.porte))
}

/// The held islet of MY clan whose Governor or Farmer I stand by:
/// (islet, Governor?).
fn npc_perto(w: &crate::world::World) -> Option<(u8, bool)> {
    let l = crate::mar_ui::lugar_aqui(w)?;
    let eu = w.ents.get(&w.self_id?)?;
    let p = ::glam::Vec2::new(eu.render_pos.x, eu.render_pos.y);
    let k = l.k;
    let dono = crate::mar_ui::dono_da_ilhota(k)?;
    if dono.tag.is_empty() || Some(dono.tag.as_str()) != crate::mapa::minha_tag_de_cla().as_deref() {
        return None;
    }
    let c = l.centro;
    if p.distance(tr::pos_do_governador(c)) <= tr::ALCANCE_DO_NPC {
        Some((k, true))
    } else if !tr::e_forte(k) && p.distance(tr::pos_do_fazendeiro(c)) <= tr::ALCANCE_DO_NPC {
        // (A main-island fort has no Farmer.)
        Some((k, false))
    } else {
        None
    }
}

/// The held islet of ANOTHER clan whose Governor I stand by.
fn governador_inimigo_perto(w: &crate::world::World) -> Option<u8> {
    let l = crate::mar_ui::lugar_aqui(w)?;
    let eu = w.ents.get(&w.self_id?)?;
    let p = ::glam::Vec2::new(eu.render_pos.x, eu.render_pos.y);
    let dono = crate::mar_ui::dono_da_ilhota(l.k)?;
    if !dono.tag.is_empty() && Some(dono.tag.as_str()) == crate::mapa::minha_tag_de_cla().as_deref() {
        return None;
    }
    (p.distance(tr::pos_do_governador(l.centro)) <= tr::ALCANCE_DO_NPC).then_some(l.k)
}

/// Where the pill goes: over the helm toggle — and clear of the chat box.
/// It sat ON the chat's row, and the tap opened the chat instead (owner,
/// 28/11/2026: "I can't click those buttons").
fn ret_da_pilula(z: &crate::hud_layout::Zonas) -> Rect {
    let leme = crate::mar_ui::retangulo_do_leme(z);
    let mut r = Rect::new(leme.x - 60.0 * z.s, leme.y - 52.0 * z.s, leme.w + 120.0 * z.s, 42.0 * z.s);
    let c = z.chat;
    let cruza = r.x < c.x + c.w && c.x < r.x + r.w && r.y < c.y + c.h && c.y < r.y + r.h;
    if cruza {
        r.y = c.y - r.h - 8.0 * z.s;
    }
    r
}

impl IlhaUi {
    /// TAPPED the Governor (`gov`) or the Farmer, like any other NPC (owner,
    /// 28/11/2026: "better to drop the Governor button and have it open by
    /// clicking him"). By him: the panel opens. Far: `true` — the caller
    /// walks there and the panel opens on arrival.
    /// TAPPED the islet chest: by it, the panel opens; far, `true` (walk).
    pub fn tocou_no_bau(&mut self, w: &crate::world::World) -> bool {
        self.aberto = None;
        match bau_perto(w) {
            Some(k) => {
                self.bau = Some(k);
                self.indo_ao_bau = None;
                false
            }
            None => {
                self.indo_ao_bau = Some(get_time() + 15.0);
                true
            }
        }
    }

    pub fn tocou_no_npc(&mut self, w: &crate::world::World, gov: bool) -> bool {
        self.bau = None;
        match npc_perto(w) {
            Some((k, g)) if g == gov => {
                self.aberto = Some((k, gov));
                self.indo = None;
                false
            }
            _ => {
                self.indo = Some((gov, get_time() + 15.0));
                true
            }
        }
    }

    /// Each frame at sea or on a fort's island: opens the panel on arriving
    /// at the tapped NPC, closes it on walking away. The only pill left is
    /// by an ENEMY Governor (plunder / declare war).
    pub fn pilula(&mut self, z: &crate::hud_layout::Zonas, w: &crate::world::World) -> Option<PedidoNavio> {
        // At an islet's DOCK (any islet): summon my ship and board it.
        if no_cais(w) {
            let r = ret_da_pilula(z);
            if crate::ui::botao(r, "Summon my ship", true) {
                return Some(PedidoNavio::InvocarNavio);
            }
            return None;
        }
        // By my clan's SHUT gate (war hours): the clan's passage.
        if let Some(dentro) = no_meu_portao(w) {
            let r = ret_da_pilula(z);
            let rotulo = if dentro { "Leave through the gate" } else { "Enter through the gate" };
            if crate::ui::botao(r, rotulo, true) {
                return Some(PedidoNavio::AtravessarPortao);
            }
            return None;
        }
        // By an ENEMY islet's Governor: plunder its bank (the server allows
        // it only in that islet's siege window).
        if self.aberto.is_none() && npc_perto(w).is_none() {
            if let Some(k) = governador_inimigo_perto(w) {
                // In its war: plunder; no war declared: declare one.
                let guerra = crate::mar_ui::guerra_da_ilhota(k);
                let em_guerra = guerra.as_ref().is_some_and(|g| crate::mar_ui::agora_unix() >= g.inicio);
                let (rotulo, pedido) = match (&guerra, em_guerra) {
                    (_, true) => ("Plunder bank", PedidoNavio::SaquearBanco),
                    (None, false) => ("Declare war", PedidoNavio::DeclararGuerra),
                    (Some(_), false) => return None,
                };
                let r = ret_da_pilula(z);
                if crate::ui::botao(r, rotulo, true) {
                    return Some(pedido);
                }
                return None;
            }
        }
        // The chest: opens on arrival, closes on walking away.
        let no_bau = bau_perto(w);
        if let Some(ate) = self.indo_ao_bau {
            if get_time() > ate {
                self.indo_ao_bau = None;
            } else if let Some(k) = no_bau {
                self.bau = Some(k);
                self.aberto = None;
                self.indo_ao_bau = None;
            }
        }
        if self.bau.is_some() && no_bau != self.bau {
            self.bau = None;
        }
        let perto = npc_perto(w);
        if self.aberto.is_some() && perto != self.aberto {
            self.aberto = None;
        }
        let Some((k, gov)) = perto else {
            return None;
        };
        if let Some((quem, ate)) = self.indo {
            if get_time() > ate {
                self.indo = None;
            } else if quem == gov && self.aberto.is_none() {
                self.aberto = Some((k, gov));
                self.indo = None;
            }
        }
        None
    }

    /// Is the tap on the open panel? (`main::ui_pega_em`)
    pub fn pega_mouse(&self, m: Vec2) -> bool {
        (self.aberto.is_some() || self.bau.is_some()) && self.ret.is_some_and(|r| r.contains(m))
    }

    /// The open panel. Returns the upgrade asked for.
    pub fn desenha(
        &mut self,
        conta: &dyn Fn(u16) -> u64,
        nome: &dyn Fn(u16) -> String,
        ouro: u64,
        eu: &str,
    ) -> Option<PedidoNavio> {
        if let Some(k) = self.bau {
            return self.desenha_bau(k, conta, nome, ouro, eu);
        }
        let Some((k, gov)) = self.aberto else {
            self.ret = None;
            return None;
        };
        let ilha = tr::lugar(k)?;
        let dono = crate::mar_ui::dono_da_ilhota(k)?;
        let (sw, sh) = (screen_width(), screen_height());
        let s = (sh.min(sw) / 800.0).clamp(0.75, 1.5);
        // (A fort has no cannons: no ships come there.)
        let trilhas: Vec<usize> = (0..tr::N_TRILHAS)
            .filter(|t| tr::do_governador(*t) == gov)
            .filter(|t| !(*t == tr::trilha::CANHOES && tr::canhoes_do_porte(ilha.porte) == 0))
            .collect();
        let linha = 64.0 * s;
        let w = (760.0 * s).min(sw - 24.0);
        let extra = if gov { 2.0 * linha } else { 0.0 };
        let h = 120.0 * s + linha * trilhas.len() as f32 + extra;
        let p = Rect::new((sw - w) / 2.0, (sh - h) / 2.0, w, h);
        self.ret = Some(p);
        e::painel_destaque(p, e::OURO);
        let titulo = format!(
            "{} · {}",
            shared::idioma::tr(if gov { "Governor" } else { "Farmer" }),
            ilha.nome
        );
        e::texto_forte(p.x + 20.0 * s, p.y + 34.0 * s, &titulo, 22, e::OURO);
        let vila = dono.niveis[tr::trilha::VILA];
        let sub = format!(
            "{} islet · {} · Owner: {} · the islet chest pays first, your bag the rest",
            shared::idioma::tr(tr::nome_do_porte(ilha.porte)),
            shared::idioma::tr(tr::NOMES_DA_VILA[(vila as usize).clamp(1, 4) - 1]),
            dono.dono
        );
        e::texto_ajustado(&sub, p.x + 20.0 * s, p.y + 60.0 * s, p.w - 90.0 * s, 14, e::SUAVE);
        if crate::ui::botao(Rect::new(p.x + p.w - 52.0 * s, p.y + 12.0 * s, 36.0 * s, 32.0 * s), "x", true) {
            self.aberto = None;
            return None;
        }
        let mut pedido = None;
        // THE ISLET AS A BASE: the Governor repairs the clan's ships, free
        // (not during the islet's war; the server checks).
        if gov {
            let r = Rect::new(p.x + p.w - 52.0 * s - 190.0 * s, p.y + 12.0 * s, 180.0 * s, 32.0 * s);
            if crate::ui::botao(r, "Repair ship (free)", true) && r.toca(Vec2::from(mouse_position())) {
                pedido = Some(PedidoNavio::Reparar);
            }
        }
        for (n, t) in trilhas.iter().copied().enumerate() {
            let y = p.y + 84.0 * s + n as f32 * linha;
            let atual = dono.niveis[t];
            let teto = tr::teto(t, ilha.porte, vila);
            e::texto_forte(p.x + 20.0 * s, y + 22.0 * s, tr::NOMES_DAS_TRILHAS[t], 17, e::TEXTO);
            let nivel = if t == tr::trilha::VILA {
                shared::idioma::tr(tr::NOMES_DA_VILA[(atual as usize).clamp(1, 4) - 1]).into_owned()
            } else {
                format!("Lv {atual} / {teto}")
            };
            e::texto(p.x + 20.0 * s, y + 44.0 * s, &nivel, 13, e::SUAVE);
            let bw = 130.0 * s;
            let br = Rect::new(p.x + p.w - bw - 20.0 * s, y + 8.0 * s, bw, 40.0 * s);
            if atual >= teto {
                let motivo = if teto == 0 {
                    "Needs a Village"
                } else if t != tr::trilha::VILA && teto < tr::trilha_maxima(ilha.porte) {
                    "Grow the village"
                } else {
                    "Maximum"
                };
                e::texto_ajustado(motivo, br.x, br.y + 26.0 * s, bw, 13, e::SUAVE);
                continue;
            }
            let (mats, gold) = tr::custo(t, atual + 1);
            // The chest counts with the bag: it pays first.
            let ouro_total = ouro + dono.no_bau(shared::item_id::GOLD);
            let mut ok = ouro_total >= gold;
            let ic = 26.0 * s;
            let mut x = p.x + 180.0 * s;
            for (item, q) in &mats {
                let tem = conta(*item) + dono.no_bau(*item);
                ok &= tem >= *q as u64;
                crate::icones::icone(*item, Rect::new(x, y + 12.0 * s, ic, ic), None, None);
                e::texto(
                    x + ic + 4.0 * s,
                    y + 30.0 * s,
                    &format!("{}/{}", tem.min(*q as u64), q),
                    12,
                    if tem >= *q as u64 { e::VERDE } else { e::VERMELHO },
                );
                x += ic + 92.0 * s;
            }
            e::texto(
                x,
                y + 30.0 * s,
                &format!("{gold} gold"),
                12,
                if ouro_total >= gold { e::VERDE } else { e::VERMELHO },
            );
            if crate::ui::botao(br, "Upgrade", ok) && br.toca(Vec2::from(mouse_position())) {
                pedido = Some(PedidoNavio::MelhorarIlha { trilha: t as u8 });
            }
        }
        // THE WAR TIME (phase 5): the defender picks Saturday or Sunday,
        // 14h-22h (Brasília); a declared war shows here.
        if gov {
            let y = p.y + 84.0 * s + trilhas.len() as f32 * linha;
            let (dia, hora) = dono.agenda;
            let nome_dia = if dia == 0 { "Sunday" } else { "Saturday" };
            e::texto_forte(p.x + 20.0 * s, y + 22.0 * s, "War time", 17, e::TEXTO);
            let mut info = format!("{} {:02}:00", shared::idioma::tr(nome_dia), hora);
            if let Some(g) = crate::mar_ui::guerra_da_ilhota(k) {
                let quem = if g.atacante_tag.is_empty() { g.atacante.clone() } else { format!("[{}] {}", g.atacante_tag, g.atacante) };
                info = format!("{info} · war declared by {quem}");
            }
            e::texto(p.x + 20.0 * s, y + 44.0 * s, &info, 13, e::SUAVE);
            // The 18 slots in order: Sat 14..22, Sun 14..22.
            let slots: Vec<(u8, u8)> = [6u8, 0u8]
                .iter()
                .flat_map(|d| (tr::HORA_MIN..=tr::HORA_MAX).map(move |h| (*d, h)))
                .collect();
            let atual = slots.iter().position(|x| *x == (if dia == 0 { 0 } else { 6 }, hora)).unwrap_or(6);
            let bw = 44.0 * s;
            let menos = Rect::new(p.x + p.w - 2.0 * bw - 30.0 * s, y + 8.0 * s, bw, 40.0 * s);
            let mais = Rect::new(p.x + p.w - bw - 20.0 * s, y + 8.0 * s, bw, 40.0 * s);
            let m = Vec2::from(mouse_position());
            if crate::ui::botao(menos, "<", true) && menos.toca(m) {
                let (d, h) = slots[(atual + slots.len() - 1) % slots.len()];
                pedido = Some(PedidoNavio::AgendarGuerra { dia: d, hora: h });
            }
            if crate::ui::botao(mais, ">", true) && mais.toca(m) {
                let (d, h) = slots[(atual + 1) % slots.len()];
                pedido = Some(PedidoNavio::AgendarGuerra { dia: d, hora: h });
            }
            // THE WEEKLY UPKEEP: paid Monday from the clan bank's gold.
            let y = y + linha;
            let taxa = tr::manutencao_semanal(&dono.niveis);
            e::texto_forte(p.x + 20.0 * s, y + 22.0 * s, "Upkeep", 17, e::TEXTO);
            let (info, cor) = if dono.atrasos > 0 {
                (format!("{taxa} gold/week · UNPAID: defences at half, freed next week"), e::VERMELHO)
            } else {
                (format!("{taxa} gold/week, from the clan bank every Monday"), e::SUAVE)
            };
            e::texto_ajustado(&info, p.x + 20.0 * s, y + 44.0 * s, p.w - 300.0 * s, 13, cor);
            let bw = 110.0 * s;
            for (n, (rotulo, qtd)) in [("+100k", 100_000u32), ("+1M", 1_000_000u32)].iter().enumerate() {
                let r = Rect::new(p.x + p.w - (2 - n) as f32 * (bw + 8.0 * s) - 12.0 * s, y + 8.0 * s, bw, 40.0 * s);
                if crate::ui::botao(r, rotulo, ouro >= *qtd as u64) && r.toca(m) {
                    pedido = Some(PedidoNavio::DepositarOuro { qtd: *qtd });
                }
            }
        }
        pedido
    }

    /// THE ISLET CHEST's panel: what it holds (the leader or the islet's
    /// owner takes), and what I can give from my bag (anyone).
    fn desenha_bau(
        &mut self,
        k: u8,
        conta: &dyn Fn(u16) -> u64,
        nome: &dyn Fn(u16) -> String,
        ouro: u64,
        eu: &str,
    ) -> Option<PedidoNavio> {
        let ilha = tr::lugar(k)?;
        let dono = crate::mar_ui::dono_da_ilhota(k)?;
        let (sw, sh) = (screen_width(), screen_height());
        let s = (sh.min(sw) / 800.0).clamp(0.75, 1.5);
        let w = (900.0 * s).min(sw - 24.0);
        let h = (560.0 * s).min(sh - 24.0);
        let p = Rect::new((sw - w) / 2.0, (sh - h) / 2.0, w, h);
        self.ret = Some(p);
        e::painel_destaque(p, e::OURO);
        let titulo = format!("{} · {}", shared::idioma::tr("Islet Chest"), ilha.nome);
        e::texto_forte(p.x + 20.0 * s, p.y + 34.0 * s, &titulo, 22, e::OURO);
        let pode = dono.pode_tirar_do_bau(eu);
        let sub = format!(
            "Owner: {} · Leader: {}. Anyone can donate; only they take out. Upgrades use the chest first.",
            dono.dono, dono.lider
        );
        e::texto_ajustado(&sub, p.x + 20.0 * s, p.y + 60.0 * s, p.w - 90.0 * s, 13, e::SUAVE);
        if crate::ui::botao(Rect::new(p.x + p.w - 52.0 * s, p.y + 12.0 * s, 36.0 * s, 32.0 * s), "x", true) {
            self.bau = None;
            return None;
        }
        let m = Vec2::from(mouse_position());
        let mut pedido = None;
        let col_w = (p.w - 60.0 * s) / 2.0;
        let rh = 40.0 * s;
        let topo = p.y + 100.0 * s;
        let ic = 28.0 * s;
        let mil = |v: u64| crate::bolsa::milhar(v);
        // ── left: in the chest ──
        let xa = p.x + 20.0 * s;
        e::texto_forte(xa, topo - 8.0 * s, "In the chest", 16, e::TEXTO);
        if dono.bau.is_empty() {
            e::texto_ajustado("Empty. Donate from your bag on the right.", xa, topo + 24.0 * s, col_w, 13, e::SUAVE);
        }
        let cabem = ((p.y + p.h - topo - 20.0 * s) / rh).floor().max(1.0) as usize;
        for (n, (item, q)) in dono.bau.iter().take(cabem).enumerate() {
            let y = topo + n as f32 * rh;
            crate::icones::icone(*item, Rect::new(xa, y + 4.0 * s, ic, ic), None, None);
            let rotulo = if *item == shared::item_id::GOLD { shared::idioma::tr("Gold").into_owned() } else { nome(*item) };
            e::texto_ajustado(&rotulo, xa + ic + 8.0 * s, y + 24.0 * s, col_w * 0.45, 14, e::TEXTO);
            e::texto(xa + col_w * 0.55, y + 24.0 * s, &mil(*q), 14, e::OURO);
            if pode {
                let b = Rect::new(xa + col_w - 84.0 * s, y + 4.0 * s, 84.0 * s, 32.0 * s);
                let leva = (*q).min(if *item == shared::item_id::GOLD { 10_000_000 } else { 10_000 }) as u32;
                if crate::ui::botao(b, "Take", true) && b.toca(m) {
                    pedido = Some(PedidoNavio::TirarBau { item: *item, qtd: leva });
                }
            }
        }
        // ── right: donate from my bag ──
        let xb = p.x + 40.0 * s + col_w;
        e::texto_forte(xb, topo - 8.0 * s, "Donate from your bag", 16, e::TEXTO);
        let meus: Vec<(u16, u64)> = doaveis()
            .into_iter()
            .map(|i| (i, if i == shared::item_id::GOLD { ouro } else { conta(i) }))
            .filter(|(_, q)| *q > 0)
            .collect();
        if meus.is_empty() {
            e::texto_ajustado(
                "Nothing an upgrade uses in your bag (wood, steel, darksteel, copper, planks or gold).",
                xb,
                topo + 24.0 * s,
                col_w,
                13,
                e::SUAVE,
            );
        }
        for (n, (item, tem)) in meus.iter().take(cabem).enumerate() {
            let y = topo + n as f32 * rh;
            crate::icones::icone(*item, Rect::new(xb, y + 4.0 * s, ic, ic), None, None);
            let rotulo = if *item == shared::item_id::GOLD { shared::idioma::tr("Gold").into_owned() } else { nome(*item) };
            e::texto_ajustado(&rotulo, xb + ic + 8.0 * s, y + 24.0 * s, col_w * 0.40, 14, e::TEXTO);
            e::texto(xb + col_w * 0.48, y + 24.0 * s, &mil(*tem), 14, e::SUAVE);
            let passo = if *item == shared::item_id::GOLD { 100_000 } else { 100 };
            let b1 = Rect::new(xb + col_w - 176.0 * s, y + 4.0 * s, 84.0 * s, 32.0 * s);
            let b2 = Rect::new(xb + col_w - 86.0 * s, y + 4.0 * s, 84.0 * s, 32.0 * s);
            let um = (*tem).min(passo) as u32;
            let rot1 = if *item == shared::item_id::GOLD { "+100k" } else { "+100" };
            if crate::ui::botao(b1, rot1, true) && b1.toca(m) {
                pedido = Some(PedidoNavio::DoarBau { item: *item, qtd: um });
            }
            if crate::ui::botao(b2, "All", true) && b2.toca(m) {
                pedido = Some(PedidoNavio::DoarBau { item: *item, qtd: (*tem).min(u32::MAX as u64) as u32 });
            }
        }
        pedido
    }
}
