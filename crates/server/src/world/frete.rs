//! FREIGHT, server side (`shared::frete`, owner 30/11/2026): load at the
//! Harbour Captain, deliver by docking at the island, PvP while carrying.
//! The cargo rides as the deck's `Tesouro`, so marking, capture, floating
//! and the locked Ship slot come from the treasure machinery in `navio.rs`.

use super::*;
use shared::frete;
use shared::navio::PedidoNavio;

impl GameWorld {
    /// The freight on my deck, if the deck carries one.
    pub(crate) fn frete_no_conves(&self, sid: SessionId) -> Option<shared::items::Tesouro> {
        self.navio_equipado(sid)
            .and_then(|(_, d)| d.conves)
            .filter(frete::e_frete)
    }

    /// "Freight only travels by sea": the Island Portal and the islet trip
    /// refuse a loaded ship. `true` = refused (and the player is told).
    pub(crate) fn recusa_viagem_com_frete(&mut self, sid: SessionId) -> bool {
        let Some(t) = self.frete_no_conves(sid) else {
            return false;
        };
        self.avisa_missao(
            sid,
            format!(
                "Your ship carries {}: freight only travels by sea. Set sail at the Harbour Captain.",
                frete::nome(&t)
            ),
        );
        true
    }

    pub(crate) fn handle_frete(&mut self, sid: SessionId, pedido: PedidoNavio) {
        match pedido {
            PedidoNavio::PegarFrete { ilha } => self.pegar_frete(sid, ilha as usize),
            PedidoNavio::AbandonarFrete => self.abandonar_frete(sid),
            _ => {}
        }
    }

    fn pegar_frete(&mut self, sid: SessionId, ilha: usize) {
        if self.tutorial_mode || self.dungeon_mode || self.no_mar() {
            return;
        }
        if !self.perto_do_capitao_do_porto(sid) {
            self.avisa_missao(sid, "Freight is loaded at the Harbour Captain.".into());
            return;
        }
        let Some(aqui) = shared::mar::vista_da_zona(&self.zona) else {
            self.avisa_missao(sid, "This island has no dock on the open sea.".into());
            return;
        };
        let Some(dest) = shared::mar::vista_da_ilha(ilha).filter(|v| v.ilha != aqui.ilha) else {
            self.avisa_missao(sid, "No freight goes there from this dock.".into());
            return;
        };
        let Some(s) = self.sessions.get(&sid) else {
            return;
        };
        if s.instancia != 0 || s.downed {
            return;
        }
        let indice = crate::quests::indice_da_historia(&s.quests);
        if !shared::viagem::liberada(ilha, indice) {
            self.avisa_missao(sid, format!("You haven't unlocked {} yet: follow the story.", dest.nome));
            return;
        }
        let hoje = shared::dungeon::dia((now_ms() / 1000) as i64);
        // The story's freight step never stops on the daily count.
        let da_historia = crate::quests::passo_atual(&s.quests)
            .and_then(|c| shared::quests::quest_by_id(c.quest_id))
            .is_some_and(|d| {
                d.obj_kind == shared::quests::objective_kind::TUTORIAL
                    && matches!(
                        d.obj_target,
                        shared::quests::tutorial::FRETE_PEGAR
                            | shared::quests::tutorial::FRETE_ENTREGAR
                    )
            });
        if !da_historia && s.diario.fretes_hoje(hoje) >= frete::POR_DIA {
            self.avisa_missao(
                sid,
                format!("You have loaded {} freights today: come back tomorrow.", frete::POR_DIA),
            );
            return;
        }
        let nivel = shared::level_of_xp_with_mult(s.xp, crate::economy::xp_multiplier());
        let Some((_, mut d)) = self.navio_equipado(sid) else {
            self.avisa_missao(sid, "You have no ship. Put one in the Ship slot of your equipment.".into());
            return;
        };
        if d.conves.is_some() {
            self.avisa_missao(sid, "Your deck is already loaded.".into());
            return;
        }
        let t = frete::novo(aqui.ilha, ilha, nivel);
        d.conves = Some(t);
        self.guarda_navio(sid, d);
        if let Some(s) = self.sessions.get_mut(&sid) {
            if !da_historia {
                s.diario.registrar_frete(hoje);
            }
            crate::telemetria::conta_de(&s.name, "frete_pego", dest.zona, 1);
        }
        self.save_pending = true;
        self.envia_estado_navio(sid);
        self.avisa_missao(
            sid,
            format!(
                "Freight for {} on deck. Sail there and dock: until then ANY player at sea may attack you.",
                dest.nome
            ),
        );
        self.passo_de_tutorial(sid, shared::quests::tutorial::FRETE_PEGAR);
    }

    fn abandonar_frete(&mut self, sid: SessionId) {
        if self.no_mar() {
            return;
        }
        let Some((_, mut d)) = self.navio_equipado(sid) else {
            return;
        };
        if !d.conves.as_ref().is_some_and(frete::e_frete) {
            return;
        }
        d.conves = None;
        self.guarda_navio(sid, d);
        self.save_pending = true;
        self.envia_estado_navio(sid);
        self.avisa_missao(sid, "Freight left at the dock.".into());
    }

    /// Docking at `ilha`: delivers the freight on the captain's deck if this
    /// is its island and they sailed here from another one. Pays gold and XP
    /// (a captured freight at the lower of the two levels). `true` = paid.
    pub(crate) fn entregar_frete(&mut self, sid: SessionId, ilha: usize) -> bool {
        if self.capitao_de(sid) != sid {
            return false;
        }
        let Some((_, mut d)) = self.navio_equipado(sid) else {
            return false;
        };
        let Some(t) = d.conves.filter(frete::e_frete) else {
            return false;
        };
        let de = self
            .sessions
            .get(&sid)
            .map(|s| s.zona_volta.clone())
            .unwrap_or_default();
        if !frete::entrega(&t, ilha, &de) {
            return false;
        }
        let dist = frete::distancia(t.origem as usize, ilha)
            .or_else(|| {
                let origem = shared::mar::vista_da_zona(&de)?.ilha;
                frete::distancia(origem, ilha)
            })
            .unwrap_or(0.0);
        d.conves = None;
        self.guarda_navio(sid, d);
        let xpmult = crate::economy::xp_multiplier();
        let hoje = shared::dungeon::dia((now_ms() / 1000) as i64);
        let Some(s) = self.sessions.get_mut(&sid) else {
            return false;
        };
        let meu = shared::level_of_xp_with_mult(s.xp, xpmult);
        let nivel = frete::nivel_pago(&t, meu);
        let parte = s.diario.registrar_entrega(hoje);
        let ouro = (frete::ouro(dist, nivel) as f32 * parte).round() as u64;
        let xp = (frete::xp(dist, nivel) as f32 * parte).round() as u64;
        s.gold = s.gold.saturating_add(ouro);
        s.inventory_dirty = true;
        s.grant_xp(xp.saturating_mul(xpmult) / shared::constants::DEFAULT_XP_MULTIPLIER);
        crate::telemetria::conta_de(&s.name, "frete_entregue", nivel, 1);
        crate::telemetria::conta_de(&s.name, "ouro_fonte", "frete", ouro as i64);
        let nome = shared::terreno::ARQUIPELAGO.get(ilha).map_or("", |d| d.nome);
        let _ = s.handle.to_client.send(ServerMessage::Chat {
            from: "SYS".into(),
            text: format!("Freight delivered at {nome}: {ouro} gold and {xp} XP."),
        });
        self.save_pending = true;
        self.passo_de_tutorial(sid, shared::quests::tutorial::FRETE_ENTREGAR);
        true
    }
}

/// The deck's cargo by name, for the treasure messages ("Colossus Chest",
/// "freight to the Grove").
pub(crate) fn nome_da_carga(t: &shared::items::Tesouro) -> String {
    frete::nome(t)
}
