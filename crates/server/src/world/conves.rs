//! THE WALKABLE DECK, server side (docs/NAVEGACAO.md, "Convés andável",
//! 17/11/2026).
//!
//! The ship is its own entity at sea (`NavioEnt`): position, heading,
//! velocity and the hull as its `Health`, owned by its captain. The players
//! aboard are ordinary player entities whose place is kept in DECK space
//! (`Session::conves`); their world `Position` is `ship × local`, rebuilt
//! every tick (`mover_navios_e_conves`), so everything land combat reads —
//! cones, projectiles, areas, targets, the area of interest — keeps working
//! on world positions without knowing about ships.
//!
//! - The HELM: at the wheel the captain's stick, route and AUTO pilot steer
//!   the ship through `Leme::governa`, as sailing always did; off it the
//!   stick walks the body on deck and the ship follows the live route and
//!   stops at its end (`world.rs`, the input loop).
//! - CREW: a party member close by boards ("Board <name>'s ship"); their
//!   own ship is stowed. Docking lands everyone aboard at that port; sinking
//!   sends everyone to the dock. An absent captain gets two minutes to
//!   reconnect before the autonomous hull returns the crew safely.

use super::*;
use shared::conves as cv;
use shared::navio as nv;


/// Aboard a ship: whose, where on deck (units, `shared::conves`), and at the
/// helm or not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ABordo {
    pub navio: hecs::Entity,
    pub navio_eid: EntityId,
    pub capitao: SessionId,
    pub local: Vec2,
    pub leme: bool,
    /// HOSTILE BOARDING (naval PvP): I jumped onto a defeated enemy hull. I
    /// stand on that ship, but I am not its captain's crew: my own hull (if
    /// any) is still mine and the ship's owner still commands the wreck.
    pub hostil: bool,
}

/// ASHORE on a territory islet (docs/TERRITORIOS.md, phase 2): the islet,
/// and my own ship anchored off it (`None` when I came as someone's crew).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmTerra {
    pub ilhota: u8,
    pub navio: Option<hecs::Entity>,
}

/// The ship entity's own data. Its hull is the entity's `Health`.
#[derive(Debug, Clone, Copy)]
pub struct NavioEnt {
    pub dono: SessionId,
    pub item: u16,
    pub classe: usize,
    /// The bow's unit direction (the captain's `Leme`).
    pub rumo: Vec2,
    /// Zero-hull state: the wreck remains boardable until this simulation
    /// time. Zero means the ship is sailing normally.
    pub derrotado_ate: f32,
    /// Natural drift while defeated; helm input never changes it.
    pub deriva: Vec2,
    /// The generated PvP reward can be claimed only once.
    pub saqueado: bool,
    /// When the captain left this hull (0 = under direct command).
    pub autonomo_desde: f32,
    /// Next defensive broadside while under automatic command.
    pub proximo_tiro_autonomo: f32,
}

impl NavioEnt {
    pub fn derrotado(&self, agora: f32) -> bool {
        self.derrotado_ate > 0.0 && agora < self.derrotado_ate
    }
}

/// What a sea mob needs of the ship a player stands on.
#[derive(Debug, Clone, Copy)]
pub struct AlvoNoMar {
    pub centro: Vec2,
    pub rumo: Vec2,
    pub vel: Vec2,
    pub classe: usize,
}

/// The point of a ship's hull (its deck's outline, a box `meia_boca` ×
/// `meio_comp`) nearest `p`: what a sea mob measures its bite against, so a
/// shark at the side reaches the ship whoever it picked aboard.
pub fn casco_mais_perto(a: &AlvoNoMar, p: Vec2) -> Vec2 {
    let l = cv::para_local(a.centro, a.rumo, p);
    let q = Vec2::new(
        l.x.clamp(-cv::meia_boca(a.classe), cv::meia_boca(a.classe)),
        l.y.clamp(-cv::meio_comp(a.classe), cv::meio_comp(a.classe)),
    );
    cv::do_mundo(a.centro, a.rumo, q)
}

impl GameWorld {
    /// The ship this session stands on, and its captain.
    pub(crate) fn navio_de(&self, sid: SessionId) -> Option<(hecs::Entity, SessionId)> {
        self.sessions
            .get(&sid)?
            .conves
            .map(|c| (c.navio, c.capitao))
    }

    /// Who commands the hull this session is on (itself when not aboard). A
    /// hostile boarder keeps their own command: the wreck under their feet is
    /// only the battlefield.
    pub(crate) fn capitao_de(&self, sid: SessionId) -> SessionId {
        self.sessions
            .get(&sid)
            .and_then(|s| s.conves)
            .filter(|c| !c.hostil)
            .map_or(sid, |c| c.capitao)
    }

    /// The HULL's position: the ship this session stands on, else its body.
    pub(crate) fn pos_do_casco(&self, sid: SessionId) -> Option<Vec2> {
        match self.navio_de(sid) {
            Some((e, _)) => self
                .ecs
                .get::<&Position>(e)
                .ok()
                .map(|p| p.0)
                .or_else(|| self.pos_do_jogador(sid)),
            None => self.pos_do_jogador(sid),
        }
    }

    /// The hull's velocity (its entity's), or the body's.
    pub(crate) fn vel_do_casco(&self, sid: SessionId) -> Vec2 {
        let e = self
            .navio_de(sid)
            .map(|(e, _)| e)
            .or_else(|| self.sessions.get(&sid).and_then(|s| s.entity));
        e.and_then(|e| self.ecs.get::<&Velocity>(e).ok().map(|v| v.0))
            .unwrap_or(Vec2::ZERO)
    }

    /// The crew of `capitao`'s ship (not counting the captain). Hostile
    /// boarders stand on the same planks but are not crew.
    pub(crate) fn tripulacao_de(&self, capitao: SessionId) -> Vec<SessionId> {
        self.sessions
            .iter()
            .filter(|(id, s)| {
                **id != capitao && s.conves.is_some_and(|c| !c.hostil && c.capitao == capitao)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// Sea mobs' view of every player aboard: the ship under them.
    pub(crate) fn alvos_no_mar(&self) -> HashMap<EntityId, AlvoNoMar> {
        let mut m = HashMap::new();
        if !self.no_mar() {
            return m;
        }
        for s in self.sessions.values() {
            let Some(c) = s.conves else { continue };
            let Ok(n) = self.ecs.get::<&NavioEnt>(c.navio) else {
                continue;
            };
            let Some(centro) = self.ecs.get::<&Position>(c.navio).ok().map(|p| p.0) else {
                continue;
            };
            let vel = self
                .ecs
                .get::<&Velocity>(c.navio)
                .map_or(Vec2::ZERO, |v| v.0);
            m.insert(
                s.entity_id,
                AlvoNoMar {
                    centro,
                    rumo: n.rumo,
                    vel,
                    classe: n.classe,
                },
            );
        }
        m
    }

    /// SAIL OUT on my own ship: it is spawned where the body floats, the
    /// body at the wheel (or at `local`, a reconnect). `false` without a
    /// seaworthy ship.
    pub(crate) fn lancar_navio(&mut self, sid: SessionId, local: Option<Vec2>) -> bool {
        let Some((item, d)) = self.navio_equipado(sid) else {
            return false;
        };
        if !nv::pode_zarpar(&d) {
            return false;
        }
        let Some(corpo) = self.pos_do_jogador(sid) else {
            return false;
        };
        let p = self.agua_no_mar(corpo);
        let classe = nv::classe_do_navio(item, &d);
        // Bow out to sea: away from the nearest island.
        let rumo = match self.sessions.get(&sid).and_then(|s| s.leme_do_mar.rumo()) {
            Some(r) => r,
            None => shared::mar::ilhas()
                .iter()
                .min_by(|a, b| a.centro.distance(p).total_cmp(&b.centro.distance(p)))
                .and_then(|i| (p - i.centro).try_normalize())
                .unwrap_or(Vec2::Y),
        };
        let eid = self.alloc_entity_id();
        let total = nv::casco_total(item, &d) as i32;
        let e = self.ecs.spawn((
            NetId(eid),
            Position(p),
            Velocity(Vec2::ZERO),
            EntityKind::Navio(item),
            Health {
                current: d.casco as i32,
                max: total.max(1),
            },
            NavioEnt {
                dono: sid,
                item,
                classe,
                rumo,
                derrotado_ate: 0.0,
                deriva: Vec2::ZERO,
                saqueado: false,
                autonomo_desde: 0.0,
                proximo_tiro_autonomo: 0.0,
            },
        ));
        let lugar = local
            .map(|l| cv::ponto_livre(classe, l))
            .unwrap_or_else(|| cv::leme(classe));
        if let Some(s) = self.sessions.get_mut(&sid) {
            if !s.leme_do_mar.pronto {
                s.leme_do_mar.proa = rumo.y.atan2(rumo.x);
                s.leme_do_mar.pronto = true;
            }
            s.leme_do_mar.vel = 0.0;
            s.conves = Some(ABordo {
                navio: e,
                navio_eid: eid,
                capitao: sid,
                local: lugar,
                leme: local.is_none(),
                hostil: false,
            });
        }
        self.por_no_conves(sid);
        true
    }

    /// The body's world position from its deck place, now.
    pub(crate) fn por_no_conves(&mut self, sid: SessionId) {
        let Some(s) = self.sessions.get(&sid) else {
            return;
        };
        let (Some(c), Some(corpo)) = (s.conves, s.entity) else {
            return;
        };
        let Some(p) = self.ecs.get::<&Position>(c.navio).ok().map(|p| p.0) else {
            return;
        };
        let rumo = self
            .ecs
            .get::<&NavioEnt>(c.navio)
            .map_or(Vec2::Y, |n| n.rumo);
        if let Ok(mut q) = self.ecs.get::<&mut Position>(corpo) {
            q.0 = cv::do_mundo(p, rumo, c.local);
        }
    }

    /// Moves the ship under `sid` (and everyone on it) to `p` — tests, and
    /// the "no port is open" drift.
    pub(crate) fn por_navio_em(&mut self, sid: SessionId, p: Vec2) {
        match self.navio_de(sid) {
            Some((e, _)) => {
                if let Ok(mut q) = self.ecs.get::<&mut Position>(e) {
                    q.0 = p;
                }
                let a_bordo: Vec<SessionId> = self
                    .sessions
                    .iter()
                    .filter(|(_, s)| s.conves.is_some_and(|c| c.navio == e))
                    .map(|(id, _)| *id)
                    .collect();
                for s in a_bordo {
                    self.por_no_conves(s);
                }
            }
            None => {
                if let Some(e) = self.sessions.get(&sid).and_then(|s| s.entity) {
                    if let Ok(mut q) = self.ecs.get::<&mut Position>(e) {
                        q.0 = p;
                    }
                }
            }
        }
    }

    fn saindo_da_zona(&self, s: &Session) -> bool {
        self.zona_de_saida.contains_key(&s.name)
    }

    pub(crate) fn despachar_navio(&mut self, e: hecs::Entity) {
        if let Ok(n) = self.ecs.get::<&NetId>(e).map(|n| n.0) {
            self.removed_this_tick.push(n);
        }
        let _ = self.ecs.despawn(e);
    }

    /// THE DECK'S BOOKKEEPING, each tick at sea (start of `tick_mar`):
    /// ships whose captain left go; crew whose ship went are put ashore at
    /// the nearest dock; everyone at sea not aboard sails out on their own
    /// ship (login, arrival) or, without one, is washed ashore; the hull
    /// rides on the ship entity's `Health`.
    pub(crate) fn tick_conves(&mut self) {
        if !self.no_mar() {
            for s in self.sessions.values_mut() {
                s.conves = None;
                s.em_terra = None;
                s.conves_enviado.clear();
            }
            return;
        }
        // TERRITORIES: the held islets — loaded at sea every 30 s, and sent
        // to each client once (then on every change).
        self.tick_territorios();
        self.tick_tomadas(shared::TICK_DT);
        // TERRITORIES (diagnostics, 20/11/2026): who is ashore, where, and
        // with what input, every 2 s.
        if self.tick % (shared::TICK_RATE_HZ as u32 * 2) == 0 {
            for s in self.sessions.values().filter(|s| s.em_terra.is_some()) {
                let p = s.entity.and_then(|e| self.ecs.get::<&Position>(e).ok().map(|p| p.0));
                let v = s.entity.and_then(|e| self.ecs.get::<&Velocity>(e).ok().map(|v| v.0));
                tracing::info!(
                    "em terra: {} pos={p:?} vel={v:?} conves={} rota_vazia={} hurt={} downed={} carry={:?}",
                    s.name,
                    s.conves.is_some(),
                    s.rota.vazia(),
                    s.hurt_until > self.sim_time_s,
                    s.downed,
                    s.carrying,
                );
            }
        }
        // 1. A captain away leaves the hull under automatic command for two
        // minutes. Leaving the sea process is different: the entity goes at once.
        let navios: Vec<(hecs::Entity, SessionId)> = self
            .ecs
            .query::<&NavioEnt>()
            .iter()
            .map(|(e, n)| (e, n.dono))
            .collect();
        for (e, dono) in navios {
            let (fica, saindo, existe) =
                self.sessions.get(&dono).map_or((false, false, false), |s| {
                    (
                        s.logged_in
                            && s.entity.is_some()
                            && !self.saindo_da_zona(s)
                            && (s.conves.is_some_and(|c| c.navio == e && c.capitao == dono)
                                // Ashore on an islet: the ship waits at anchor.
                                || s.em_terra.is_some_and(|t| t.navio == Some(e))),
                        self.saindo_da_zona(s),
                        true,
                    )
                });
            if fica {
                let retomou = self
                    .ecs
                    .get::<&NavioEnt>(e)
                    .is_ok_and(|n| n.autonomo_desde > 0.0);
                if retomou {
                    if let Ok(mut n) = self.ecs.get::<&mut NavioEnt>(e) {
                        n.autonomo_desde = 0.0;
                        n.proximo_tiro_autonomo = 0.0;
                    }
                    if let Some(s) = self.sessions.get_mut(&dono) {
                        s.rota.limpa();
                    }
                }
                continue;
            }
            if !existe || saindo {
                self.despachar_navio(e);
                continue;
            }
            let agora = self.sim_time_s;
            let comecou = self
                .ecs
                .get::<&NavioEnt>(e)
                .is_ok_and(|n| n.autonomo_desde <= 0.0);
            if comecou {
                if let Ok(mut n) = self.ecs.get::<&mut NavioEnt>(e) {
                    n.autonomo_desde = agora.max(0.001);
                    n.proximo_tiro_autonomo = agora;
                }
                if let Ok(mut v) = self.ecs.get::<&mut Velocity>(e) {
                    v.0 = Vec2::ZERO;
                }
                self.prepara_retorno_autonomo(e, dono);
            }
            let venceu = self.ecs.get::<&NavioEnt>(e).is_ok_and(|n| {
                n.autonomo_desde > 0.0 && agora - n.autonomo_desde >= nv::AUTONOMIA_NAVAL_S
            });
            if venceu {
                self.despachar_navio(e);
            }
        }
        // 2. Aboard a ship that is gone: ashore.
        let orfaos: Vec<SessionId> = self
            .sessions
            .iter()
            .filter(|(_, s)| s.conves.is_some_and(|c| !self.ecs.contains(c.navio)))
            .map(|(id, _)| *id)
            .collect();
        for sid in orfaos {
            if let Some(s) = self.sessions.get_mut(&sid) {
                s.conves = None;
            }
            let saindo = self
                .sessions
                .get(&sid)
                .is_some_and(|s| self.saindo_da_zona(s));
            if !saindo {
                self.levar_ao_cais(
                    sid,
                    "Your captain left the sea. You are put ashore at the nearest dock.",
                );
            }
        }
        // 3. At sea and not aboard: sail out (login, arrival), else ashore.
        let soltos: Vec<SessionId> = self
            .sessions
            .iter()
            .filter(|(_, s)| {
                s.logged_in
                    && s.entity.is_some()
                    && s.conves.is_none()
                    && s.em_terra.is_none()
                    && !self.zona_de_saida.contains_key(&s.name)
            })
            .map(|(id, _)| *id)
            .collect();
        let tenta_o_cais = self.tick % 30 == 0;
        for sid in soltos {
            // Arrived standing on an islet (the trip to the clan's islet, a
            // relog ashore): ashore, no ship.
            let pos = self.sessions.get(&sid).and_then(|s| s.entity).and_then(|e| self.ecs.get::<&Position>(e).ok().map(|p| p.0));
            if let Some(k) = pos.filter(|p| shared::mar::chao_de_ilhota(*p)).and_then(shared::mar::indice_da_ilhota) {
                if let Some(s) = self.sessions.get_mut(&sid) {
                    s.em_terra = Some(EmTerra { ilhota: k as u8, navio: None });
                    let _ = s.handle.to_client.send(ServerMessage::EmTerra { ilhota: Some(k as u8) });
                }
                continue;
            }
            if !self.lancar_navio(sid, None) && tenta_o_cais {
                // At sea without a ship that floats (unequipped out there, a
                // hull that sank): the sea washes them ashore.
                self.levar_ao_cais(
                    sid,
                    "Without a ship that floats, the sea washes you ashore at the nearest dock.",
                );
            }
        }
        // 4. The hull on the entity (what the others see on the wire), and
        // its class (a new hull built at sea).
        let cascos: Vec<(hecs::Entity, i32, i32, u16, usize)> = self
            .sessions
            .iter()
            .filter_map(|(id, s)| {
                let c = s.conves.filter(|c| c.capitao == *id)?;
                let item = s.equipment.navio.filter(|i| shared::item_id::e_navio(*i))?;
                let d = nv::dados(s.equipment.navio_inst.as_ref(), item);
                Some((
                    c.navio,
                    d.casco as i32,
                    nv::casco_total(item, &d) as i32,
                    item,
                    nv::classe_do_navio(item, &d),
                ))
            })
            .collect();
        for (e, casco, total, item, classe) in cascos {
            if let Ok(mut h) = self.ecs.get::<&mut Health>(e) {
                h.current = casco;
                h.max = total.max(1);
            }
            let mudou = self
                .ecs
                .get::<&NavioEnt>(e)
                .is_ok_and(|n| n.item != item || n.classe != classe);
            if mudou {
                if let Ok(mut n) = self.ecs.get::<&mut NavioEnt>(e) {
                    n.item = item;
                    n.classe = classe;
                }
                if let Ok(mut k) = self.ecs.get::<&mut EntityKind>(e) {
                    *k = EntityKind::Navio(item);
                }
            }
        }
    }

    fn prepara_retorno_autonomo(&mut self, e: hecs::Entity, dono: SessionId) {
        let Some(p) = self.ecs.get::<&Position>(e).ok().map(|p| p.0) else {
            return;
        };
        let barrado = self.sessions.get(&dono).is_some_and(|s| self.pk_barrado(s));
        let mut ilhas = shared::mar::ilhas().iter().collect::<Vec<_>>();
        ilhas.sort_by(|a, b| {
            a.fundeadouro()
                .distance(p)
                .total_cmp(&b.fundeadouro().distance(p))
        });
        let rota = ilhas.into_iter().find_map(|i| {
            let destino = i.fundeadouro();
            super::navio::caminho_no_mar_com(p, destino, barrado).map(|r| (r, destino))
        });
        if let Some(s) = self.sessions.get_mut(&dono) {
            if let Some((r, destino)) = rota {
                s.rota =
                    shared::terreno::SeguidorDeRota::nova(r, destino).com_folga(nv::FOLGA_DA_ROTA);
                s.travado_desde = None;
            } else {
                s.rota.limpa();
            }
        }
        let avisar: Vec<SessionId> = self
            .sessions
            .iter()
            .filter(|(id, s)| **id != dono && s.logged_in && s.conves.is_some_and(|c| c.navio == e))
            .map(|(id, _)| *id)
            .collect();
        for sid in avisar {
            self.avisa_missao(
                sid,
                "The captain is away: the ship will defend itself and return to a dock in two minutes."
                    .into(),
            );
        }
    }

    pub(crate) fn tick_navios_autonomos(&mut self) {
        let agora = self.sim_time_s;
        let navios: Vec<(hecs::Entity, SessionId, Vec2, Vec2, f32, bool)> = self
            .ecs
            .query::<(&Position, &NavioEnt)>()
            .iter()
            .filter(|(_, (_, n))| n.autonomo_desde > 0.0)
            .map(|(e, (p, n))| {
                (
                    e,
                    n.dono,
                    p.0,
                    n.rumo,
                    n.proximo_tiro_autonomo,
                    n.derrotado(agora),
                )
            })
            .collect();
        for (e, dono, p, rumo, proximo, derrotado) in navios {
            if derrotado {
                if let Ok(mut v) = self.ecs.get::<&mut Velocity>(e) {
                    v.0 = Vec2::ZERO;
                }
                continue;
            }
            let vel = if let Some(s) = self.sessions.get_mut(&dono) {
                let (v, giro, arranque) = Self::manobra_no_mar(s);
                let dir = if s.rota.vazia() {
                    None
                } else {
                    nv::direcao_na_rota(&mut s.rota, &s.leme_do_mar, p, v, giro, arranque)
                };
                let dir = dir.unwrap_or(Vec2::ZERO);
                let quer = dir.length().min(1.0)
                    * Self::velocidade_no_mar(s, agora)
                    * nv::AUTONOMIA_VELOCIDADE;
                s.leme_do_mar
                    .governa(dir, quer, v, giro, arranque, shared::TICK_DT)
            } else {
                Vec2::ZERO
            };
            if let Ok(mut v) = self.ecs.get::<&mut Velocity>(e) {
                v.0 = vel;
            }
            if agora >= proximo {
                let disparou = self.bordada_autonoma(e, dono, p, rumo);
                if let Ok(mut n) = self.ecs.get::<&mut NavioEnt>(e) {
                    n.proximo_tiro_autonomo = agora
                        + if disparou {
                            nv::HABILIDADES[0].espera_s
                        } else {
                            0.5
                        };
                }
            }
        }
    }

    fn bordada_autonoma(&mut self, e: hecs::Entity, dono: SessionId, de: Vec2, rumo: Vec2) -> bool {
        let agora = self.sim_time_s;
        let Some(dono_eid) = self.sessions.get(&dono).map(|s| s.entity_id) else {
            return false;
        };
        let agressores: Vec<EntityId> = self
            .sessions
            .get(&dono)
            .map(|s| {
                s.agressores
                    .iter()
                    .filter(|(_, ate)| **ate > agora)
                    .map(|(id, _)| *id)
                    .collect()
            })
            .unwrap_or_default();
        let alvo = self
            .sessions
            .values()
            .filter(|s| agressores.contains(&s.entity_id))
            .filter_map(|s| {
                let p = self.pos_do_casco(s.handle.id)?;
                let dist = de.distance(p);
                (dist <= nv::HABILIDADES[0].alcance
                    && nv::no_costado(de, rumo, p)
                    && !self.in_safe_zone(p)
                    && self.can_damage_player(dono_eid, s.entity_id))
                .then_some((dist, s.handle.id, s.entity_id, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, alvo_sid, alvo_eid, p)) = alvo else {
            return false;
        };
        let Some((item, dados)) = self.navio_equipado(dono) else {
            return false;
        };
        let nivel = self.nivel_de_sid(dono);
        let hab = &nv::HABILIDADES[0];
        let dano =
            (nv::dano_do_canhao(hab, nivel, item, &dados) / nv::LEQUE_DA_BORDADA as i32).max(1);
        let mira = nv::mira_com_avanco_da_skill(hab, de, p, self.vel_do_casco(alvo_sid));
        let base = (mira - de).y.atan2((mira - de).x);
        let alcance = de.distance(mira);
        for ab in nv::aberturas_do_leque() {
            let (sin, cos) = (base + ab).sin_cos();
            let m = de + Vec2::new(cos, sin) * alcance;
            self.disparar_bala(dono_eid, alvo_eid, de, m, dano, false, false);
            for s in self.sessions.values().filter(|s| s.logged_in) {
                let _ = s.handle.to_client.send(ServerMessage::SkillImpactFx {
                    skill_id: nv::id_de_skill(hab.id),
                    caster_eid: dono_eid,
                    caster_pos: de,
                    target_pos: m,
                    tier: 0,
                });
            }
        }
        let _ = e;
        true
    }

    /// THE SHIPS SAIL AND THE DECKS RIDE ALONG (right after the bodies'
    /// pass, which skips everyone aboard). Each ship moves on its velocity
    /// (set by its captain's helm, `world.rs`) against the coast
    /// (`mover_raspando`; a PK captain's peaceful waters are coast too);
    /// then each body aboard takes its deck step (`shared::conves::mover`:
    /// the rails are walls) and its world position is `ship × local`.
    pub(crate) fn mover_navios_e_conves(
        &mut self,
        dt: f32,
        barreira: &HashMap<hecs::Entity, (bool, Option<Vec2>)>,
    ) {
        if !self.no_mar() {
            return;
        }
        let mut bateu = Vec::new();
        let agora = self.sim_time_s;
        let navios: Vec<(hecs::Entity, Vec2, Vec2, SessionId, bool)> = self
            .ecs
            .query::<(&Position, &Velocity, &NavioEnt)>()
            .iter()
            .map(|(e, (p, v, n))| {
                let derrotado = n.derrotado(agora);
                (
                    e,
                    p.0,
                    if derrotado { n.deriva } else { v.0 },
                    n.dono,
                    derrotado,
                )
            })
            .collect();
        // Where each deck was before it sailed: a body something else moved
        // this tick (a leap, a blink, a knockback by position) is read back
        // into deck space against it.
        let antes: HashMap<hecs::Entity, (Vec2, Vec2)> = self
            .ecs
            .query::<(&Position, &NavioEnt)>()
            .iter()
            .map(|(e, (p, n))| (e, (p.0, n.rumo)))
            .collect();
        for (e, pos, vel, dono, derrotado) in navios {
            let (barrado, empurra) = barreira.get(&e).copied().unwrap_or((false, None));
            // A defeated hull only drifts: helm input and pushes never change it.
            let v = if derrotado {
                vel
            } else {
                empurra.unwrap_or(vel)
            };
            let livre = |x: f32, z: f32| shared::mar::navegavel(x, z);
            let fechada = |x: f32, z: f32| {
                shared::mar::navegavel(x, z) && !shared::mar::aguas_pacificas(Vec2::new(x, z))
            };
            let novo = if barrado {
                let p = nv::mover_raspando(&fechada, pos, v, dt, nv::RAIO_DO_CASCO);
                let sem = nv::mover_raspando(&livre, pos, v, dt, nv::RAIO_DO_CASCO);
                if sem.distance(p) > 1e-3 && shared::mar::aguas_pacificas(sem) {
                    bateu.push(e);
                }
                p
            } else {
                nv::mover_raspando(&livre, pos, v, dt, nv::RAIO_DO_CASCO)
            };
            // THE COAST'S PUSH: a hull nosed onto land eases back out to
            // sea (never inside a harbour corridor: the docks are land).
            let novo = match antes.get(&e).zip(self.ecs.get::<&NavioEnt>(e).ok().map(|n| n.classe)) {
                Some((&(_, rumo), classe)) if !shared::mar::no_corredor(novo) => {
                    let d = nv::empurrao_da_costa(novo, rumo, classe, &livre);
                    let q = novo + d * nv::EMPURRAO_DA_COSTA * dt;
                    if d != Vec2::ZERO && livre(q.x, q.y) {
                        q
                    } else {
                        novo
                    }
                }
                _ => novo,
            };
            let rumo = (!derrotado)
                .then(|| self.sessions.get(&dono).and_then(|s| s.leme_do_mar.rumo()))
                .flatten();
            if let Ok(mut q) = self.ecs.get::<&mut Position>(e) {
                q.0 = novo;
            }
            if let (Some(r), Ok(mut n)) = (rumo, self.ecs.get::<&mut NavioEnt>(e)) {
                n.rumo = r;
            }
        }
        for e in bateu {
            self.avisa_barreira(e);
        }
        // The bodies aboard.
        let a_bordo: Vec<(SessionId, ABordo, hecs::Entity)> = self
            .sessions
            .iter()
            .filter(|(_, s)| !self.zona_de_saida.contains_key(&s.name))
            .filter_map(|(id, s)| Some((*id, s.conves?, s.entity?)))
            .collect();
        for (sid, c, corpo) in a_bordo {
            let Some(centro) = self.ecs.get::<&Position>(c.navio).ok().map(|p| p.0) else {
                continue;
            };
            let Some((rumo, classe)) = self
                .ecs
                .get::<&NavioEnt>(c.navio)
                .ok()
                .map(|n| (n.rumo, n.classe))
            else {
                continue;
            };
            let passo = self.ecs.get::<&Velocity>(corpo).map_or(Vec2::ZERO, |v| v.0);
            let mut base = c.local;
            if let (Some((c0, r0)), Some(agora)) = (
                antes.get(&c.navio),
                self.ecs.get::<&Position>(corpo).ok().map(|p| p.0),
            ) {
                if agora.distance(cv::do_mundo(*c0, *r0, c.local)) > 0.05 {
                    // Moved off its deck place by something else: where it
                    // landed on the deck (off the rail = the nearest plank).
                    base = cv::ponto_livre(classe, cv::para_local(*c0, *r0, agora));
                }
            }
            let local = if c.leme {
                cv::leme(classe)
            } else {
                cv::mover(classe, base, cv::dir_local(rumo, passo) * dt)
            };
            if let Some(s) = self.sessions.get_mut(&sid) {
                if let Some(cc) = s.conves.as_mut() {
                    cc.local = local;
                }
            }
            if let Ok(mut q) = self.ecs.get::<&mut Position>(corpo) {
                q.0 = cv::do_mundo(centro, rumo, local);
            }
        }
    }

    /// The deck rows each client should know (`ServerMessage::Conves`):
    /// everyone aboard within its area of interest; only what changed.
    pub(crate) fn enviar_conves(&mut self) {
        if !self.no_mar() {
            return;
        }
        let linhas: Vec<(shared::conves::NoConves, Vec2)> = self
            .sessions
            .values()
            .filter_map(|s| {
                let c = s.conves?;
                let p = s
                    .entity
                    .and_then(|e| self.ecs.get::<&Position>(e).ok().map(|p| p.0))?;
                Some((
                    cv::NoConves::novo(s.entity_id, c.navio_eid, c.local, c.leme),
                    p,
                ))
            })
            .collect();
        let raio = AOI_RADIUS + 2.0;
        let centros: HashMap<SessionId, Vec2> = self
            .sessions
            .keys()
            .filter_map(|id| Some((*id, self.pos_do_jogador(*id)?)))
            .collect();
        for (sid, s) in self.sessions.iter_mut() {
            let Some(eu) = centros.get(sid) else { continue };
            let mut lista = Vec::new();
            let mut vistos = std::collections::HashSet::new();
            for (n, p) in &linhas {
                if p.distance(*eu) > raio {
                    continue;
                }
                vistos.insert(n.id);
                if s.conves_enviado.get(&n.id) != Some(n) {
                    s.conves_enviado.insert(n.id, *n);
                    lista.push(*n);
                }
            }
            let saiu: Vec<EntityId> = s
                .conves_enviado
                .keys()
                .filter(|id| !vistos.contains(id))
                .copied()
                .collect();
            for id in saiu {
                s.conves_enviado.remove(&id);
                lista.push(cv::NoConves {
                    id,
                    navio: EntityId(0),
                    local: [0, 0],
                    leme: false,
                });
            }
            if !lista.is_empty() {
                let _ = s.handle.to_client.send(ServerMessage::Conves { lista });
            }
        }
    }

    /// TAKE or LEAVE the helm (`PedidoNavio::Leme`). Only the captain, and
    /// only near the wheel to take it.
    pub(crate) fn pegar_leme(&mut self, sid: SessionId, pegar: bool) {
        let Some(c) = self.sessions.get(&sid).and_then(|s| s.conves) else {
            return;
        };
        if c.capitao != sid {
            if pegar {
                self.avisa_missao(sid, "Only the captain takes the helm.".into());
            }
            return;
        }
        if pegar && !c.leme {
            let classe = self.ecs.get::<&NavioEnt>(c.navio).map_or(0, |n| n.classe);
            if c.local.distance(cv::roda(classe)) > cv::ALCANCE_DO_LEME {
                self.avisa_missao(sid, "Walk to the ship's wheel to take the helm.".into());
                return;
            }
        }
        if let Some(s) = self.sessions.get_mut(&sid) {
            if let Some(cc) = s.conves.as_mut() {
                if cc.leme && !pegar {
                    // Stepping back: just aft of the wheel, a free spot.
                    let classe = self.ecs.get::<&NavioEnt>(cc.navio).map_or(0, |n| n.classe);
                    cc.local = cv::ponto_livre(classe, cv::leme(classe) + Vec2::new(0.7, 0.0));
                }
                cc.leme = pegar;
            }
            // The pilot only flies the ship from the helm.
            if !pegar {
                s.piloto = Default::default();
            }
        }
        self.por_no_conves(sid);
    }

    /// BOARD another ship (`PedidoNavio::Embarcar`). Party members board
    /// cooperatively as crew; anyone else may board a DEFEATED or abandoned
    /// hull within boarding range (naval PvP). Their own ship stays nearby
    /// under automatic command. `capitao` = my OWN entity: back to my ship.
    /// TERRITORIES (docs/TERRITORIOS.md, phase 2): STEP ASHORE from the deck
    /// onto the territory islet beside it. The ship must lie nearly still;
    /// the body lands on the nearest dry ground (`mar::praia_perto`). A
    /// captain leaves the ship at anchor (it waits, `tick_conves`); crew
    /// simply step off.
    pub(crate) fn desembarcar(&mut self, sid: SessionId) {
        if !self.no_mar() {
            return;
        }
        let Some(s) = self.sessions.get(&sid) else {
            return;
        };
        let (Some(c), Some(corpo)) = (s.conves, s.entity) else {
            return;
        };
        if c.hostil {
            return;
        }
        if c.capitao == sid && !self.tripulacao_de(sid).is_empty() {
            // The crew would be left on a ship nobody can sail.
            self.avisa_missao(sid, "Your crew is aboard: they go ashore first.".into());
            return;
        }
        let Some(aqui) = self.ecs.get::<&Position>(corpo).ok().map(|p| p.0) else {
            return;
        };
        // From the body, else from anywhere along the hull (a ship nosed
        // into the beach, the captain still at the wheel: owner, 20/11/2026,
        // "não tô conseguindo andar na terra").
        let do_casco = || {
            let centro = self.ecs.get::<&Position>(c.navio).ok()?.0;
            let classe = self.ecs.get::<&NavioEnt>(c.navio).ok()?.classe;
            shared::mar::praia_perto_de(
                centro,
                shared::mar::ALCANCE_DO_DESEMBARQUE + cv::meio_comp(classe),
            )
        };
        let Some(praia) = shared::mar::praia_perto(aqui).or_else(do_casco) else {
            tracing::info!("desembarque: {} longe da praia em {aqui}", self.nome_de(sid));
            self.avisa_missao(sid, "Too far from the shore.".into());
            return;
        };
        tracing::info!("desembarque: {} {aqui} -> praia {praia}", self.nome_de(sid));
        let Some(ilhota) = shared::mar::indice_da_ilhota(praia) else {
            return;
        };
        let capitao = c.capitao == sid;
        if capitao {
            if let Ok(mut v) = self.ecs.get::<&mut Velocity>(c.navio) {
                v.0 = Vec2::ZERO;
            }
        }
        if let Ok(mut p) = self.ecs.get::<&mut Position>(corpo) {
            p.0 = praia;
        }
        if let Some(s) = self.sessions.get_mut(&sid) {
            s.conves = None;
            s.em_terra = Some(EmTerra {
                ilhota: ilhota as u8,
                navio: capitao.then_some(c.navio),
            });
            s.rota.limpa();
            if capitao {
                s.leme_do_mar.vel = 0.0;
            }
            let _ = s.handle.to_client.send(ServerMessage::EmTerra {
                ilhota: Some(ilhota as u8),
            });
        }
        let nome = shared::mar::ilhotas()[ilhota].nome;
        self.send_chat_to(sid, &format!("You go ashore on {nome}."));
    }

    /// TERRITORIES: from the islet's shore BACK ABOARD — my anchored ship if
    /// it is near, else a party ship near; with neither, my own ship is
    /// launched off the shore if I stand by the water.
    pub(crate) fn voltar_do_desembarque(&mut self, sid: SessionId) {
        if !self.no_mar() {
            return;
        }
        let Some(s) = self.sessions.get(&sid) else {
            return;
        };
        let (Some(t), Some(corpo), grupo) = (s.em_terra, s.entity, s.party_id) else {
            return;
        };
        let Some(aqui) = self.ecs.get::<&Position>(corpo).ok().map(|p| p.0) else {
            return;
        };
        // The ships I may step onto: mine, or a party member's.
        let navios: Vec<(hecs::Entity, EntityId, SessionId, usize, Vec2, Vec2)> = self
            .ecs
            .query::<(&NetId, &Position, &NavioEnt)>()
            .iter()
            .filter(|(e, (_, _, n))| {
                Some(*e) == t.navio
                    || (n.dono != sid
                        && grupo.is_some()
                        && self.sessions.get(&n.dono).is_some_and(|d| d.party_id == grupo))
            })
            .map(|(e, (net, p, n))| (e, net.0, n.dono, n.classe, p.0, n.rumo))
            .collect();
        let perto = navios
            .into_iter()
            .map(|x| {
                let alvo = AlvoNoMar {
                    centro: x.4,
                    rumo: x.5,
                    vel: Vec2::ZERO,
                    classe: x.3,
                };
                (casco_mais_perto(&alvo, aqui).distance(aqui), x)
            })
            .filter(|(d, _)| *d <= shared::mar::ALCANCE_DO_DESEMBARQUE)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, x)| x);
        let Some((navio, navio_eid, dono, classe, centro, rumo)) = perto else {
            // No ship beside me: launch mine, if I stand by the water.
            if t.navio.is_none() {
                let agua = self.agua_no_mar(aqui);
                if agua.distance(aqui) <= shared::mar::ALCANCE_DO_DESEMBARQUE {
                    if let Some(s) = self.sessions.get_mut(&sid) {
                        s.em_terra = None;
                        let _ = s.handle.to_client.send(ServerMessage::EmTerra { ilhota: None });
                    }
                    if self.lancar_navio(sid, None) {
                        return;
                    }
                    if let Some(s) = self.sessions.get_mut(&sid) {
                        s.em_terra = Some(t);
                    }
                }
            }
            self.avisa_missao(sid, "Walk up to your ship to board it.".into());
            return;
        };
        let local = cv::ponto_livre(classe, cv::para_local(centro, rumo, aqui));
        if let Some(s) = self.sessions.get_mut(&sid) {
            s.em_terra = None;
            s.rota.limpa();
            s.conves = Some(ABordo {
                navio,
                navio_eid,
                capitao: dono,
                local,
                leme: false,
                hostil: false,
            });
            let _ = s.handle.to_client.send(ServerMessage::EmTerra { ilhota: None });
        }
        self.por_no_conves(sid);
    }

    /// DIED ASHORE (owner, 20/11/2026: a sea death goes back to the ship,
    /// the respawn delay growing): with my ship still at anchor I come back
    /// at its wheel (`conves` kept through the naval respawn); as someone's
    /// crew, ashore just ends and the respawn sails out on my own ship.
    pub(crate) fn morte_em_terra(&mut self, sid: SessionId) {
        let Some(t) = self.sessions.get(&sid).and_then(|s| s.em_terra) else {
            return;
        };
        let navio = t.navio.filter(|e| self.ecs.contains(*e)).and_then(|e| {
            let eid = self.ecs.get::<&NetId>(e).ok()?.0;
            let classe = self.ecs.get::<&NavioEnt>(e).ok()?.classe;
            Some((e, eid, classe))
        });
        let Some((e, navio_eid, classe)) = navio else {
            self.largar_terra(sid);
            return;
        };
        if let Some(s) = self.sessions.get_mut(&sid) {
            s.em_terra = None;
            s.conves = Some(ABordo {
                navio: e,
                navio_eid,
                capitao: sid,
                local: cv::leme(classe),
                leme: true,
                hostil: false,
            });
            let _ = s.handle.to_client.send(ServerMessage::EmTerra { ilhota: None });
        }
    }

    /// Ashore → the anchored ship has no captain left at sea (a teleport,
    /// crew): it goes with them.
    pub(crate) fn largar_terra(&mut self, sid: SessionId) {
        let Some(t) = self.sessions.get_mut(&sid).and_then(|s| s.em_terra.take()) else {
            return;
        };
        if let Some(s) = self.sessions.get(&sid) {
            let _ = s.handle.to_client.send(ServerMessage::EmTerra { ilhota: None });
        }
        if let Some(e) = t.navio.filter(|e| self.ecs.contains(*e)) {
            self.despachar_navio(e);
        }
    }

    pub(crate) fn embarcar_no_navio(&mut self, sid: SessionId, capitao: EntityId) {
        if !self.no_mar() {
            return;
        }
        let Some(eu) = self.sessions.get(&sid) else {
            return;
        };
        let (meu_eid, meu_grupo, minha) = (eu.entity_id, eu.party_id, eu.conves);
        if capitao == meu_eid {
            self.voltar_ao_meu_navio(sid);
            return;
        }
        // `capitao` = the captain's body, or the ship itself (the client
        // knows the ship).
        let por_capitao = self
            .sessions
            .iter()
            .find(|(id, s)| {
                s.entity_id == capitao
                    || s.conves
                        .is_some_and(|c| c.navio_eid == capitao && c.capitao == **id)
            })
            .and_then(|(id, s)| s.conves.filter(|c| c.capitao == *id).map(|c| (*id, c)));
        let por_casco = self
            .ecs
            .query::<(&NetId, &NavioEnt)>()
            .iter()
            .find(|(_, (net, _))| net.0 == capitao)
            .map(|(navio, (net, n))| {
                (
                    n.dono,
                    ABordo {
                        navio,
                        navio_eid: net.0,
                        capitao: n.dono,
                        local: cv::leme(n.classe),
                        leme: false,
                        hostil: false,
                    },
                )
            });
        let Some((alvo_sid, alvo)) = por_capitao.or(por_casco) else {
            return;
        };
        if alvo_sid == sid {
            self.voltar_ao_meu_navio(sid);
            return;
        }
        if minha.is_some_and(|c| c.navio == alvo.navio) {
            return;
        }
        if minha.is_some_and(|c| c.capitao == sid) && !self.tripulacao_de(sid).is_empty() {
            self.avisa_missao(sid, "Your own crew is aboard: you can't leave them.".into());
            return;
        }
        let (Some(aqui), Some(la)) = (
            self.pos_do_casco(sid),
            self.ecs.get::<&Position>(alvo.navio).ok().map(|p| p.0),
        ) else {
            return;
        };
        let alvo_derrotado = self
            .ecs
            .get::<&NavioEnt>(alvo.navio)
            .is_ok_and(|n| n.derrotado(self.sim_time_s));
        let mesmo_grupo = meu_grupo.is_some()
            && self.sessions.get(&alvo_sid).and_then(|s| s.party_id) == meu_grupo;
        let hostil = !mesmo_grupo;
        if hostil && !alvo_derrotado {
            self.avisa_missao(
                sid,
                "Only your party can board a ship that is still sailing.".into(),
            );
            return;
        }
        let alcance = if hostil {
            nv::ABORDAGEM_ALCANCE
        } else {
            cv::ALCANCE_DO_EMBARQUE
        };
        if aqui.distance(la) > alcance {
            self.avisa_missao(
                sid,
                if hostil {
                    "Sail alongside the defeated ship to board it.".into()
                } else {
                    "Sail alongside your party's ship to board it.".into()
                },
            );
            return;
        }
        if hostil {
            if self.in_safe_zone(la) {
                self.avisa_missao(sid, "You cannot board in the safe zone.".into());
                return;
            }
            let dono_eid = self
                .sessions
                .get(&alvo_sid)
                .map_or(meu_eid, |s| s.entity_id);
            if !self.can_damage_player(meu_eid, dono_eid) {
                self.avisa_missao(sid, "You cannot board that ship now.".into());
                return;
            }
        }
        let Some((item, dados)) = self.navio_equipado(alvo_sid) else {
            return;
        };
        let ocupantes = self
            .sessions
            .values()
            .filter(|s| s.conves.is_some_and(|c| c.navio == alvo.navio))
            .count();
        if ocupantes >= nv::capacidade_do_navio(item, &dados) {
            self.avisa_missao(sid, "That ship is full.".into());
            return;
        }
        // A party member joins the other crew and stows their hull. A hostile
        // captain is only boarding temporarily, so their hull stays at sea
        // under automatic command.
        if !hostil {
            if let Some(c) = minha.filter(|c| c.capitao == sid) {
                self.despachar_navio(c.navio);
            }
        }
        let classe = self
            .ecs
            .get::<&NavioEnt>(alvo.navio)
            .map_or(0, |n| n.classe);
        let n = self
            .sessions
            .values()
            .filter(|s| s.conves.is_some_and(|c| c.navio == alvo.navio && !c.hostil))
            .count()
            .saturating_sub(1);
        if let Some(s) = self.sessions.get_mut(&sid) {
            s.conves = Some(ABordo {
                navio: alvo.navio,
                navio_eid: alvo.navio_eid,
                capitao: alvo_sid,
                local: if hostil {
                    cv::lugar_da_tripulacao(classe, ocupantes)
                } else {
                    cv::lugar_da_tripulacao(classe, n)
                },
                leme: false,
                hostil,
            });
            s.leme_do_mar = Default::default();
            s.piloto = Default::default();
            s.rota.limpa();
            if hostil {
                s.reparando_vela_ate = 0.0;
                s.reparando_navio = None;
                s.saqueando_navio_ate = 0.0;
                s.saqueando_navio = None;
            }
        }
        self.por_no_conves(sid);
        let (meu_nome, nome) = (self.nome_de(sid), self.nome_de(alvo_sid));
        if hostil {
            self.avisa_missao(sid, format!("You board {nome}'s defeated ship."));
            self.avisa_missao(alvo_sid, format!("{meu_nome} boarded your wreck!"));
        } else {
            self.avisa_missao(sid, format!("You board {nome}'s ship."));
            self.avisa_missao(alvo_sid, format!("{meu_nome} came aboard."));
        }
    }

    /// Back to the captain's own hull. A hostile boarder normally left it at
    /// sea under automatic command; ordinary crew still launches their
    /// stowed hull alongside the ship they are leaving.
    fn voltar_ao_meu_navio(&mut self, sid: SessionId) {
        let Some(c) = self.sessions.get(&sid).and_then(|s| s.conves) else {
            return;
        };
        if c.capitao == sid {
            return;
        }
        let proprio = self
            .ecs
            .query::<(&NetId, &NavioEnt, &Position)>()
            .iter()
            .find(|(e, (_, n, _))| n.dono == sid && *e != c.navio)
            .map(|(e, (net, n, p))| (e, net.0, n.classe, n.derrotado(self.sim_time_s), p.0));
        if let Some((navio, navio_eid, classe, derrotado, pos)) = proprio {
            let aqui = self.ecs.get::<&Position>(c.navio).ok().map_or(pos, |p| p.0);
            if derrotado {
                self.avisa_missao(
                    sid,
                    "Your own ship is a wreck and cannot receive you.".into(),
                );
                return;
            }
            if aqui.distance(pos) > cv::ALCANCE_DO_EMBARQUE {
                self.avisa_missao(sid, "Sail alongside your own ship to return aboard.".into());
                return;
            }
            if let Ok(mut n) = self.ecs.get::<&mut NavioEnt>(navio) {
                n.autonomo_desde = 0.0;
                n.proximo_tiro_autonomo = 0.0;
            }
            if let Some(s) = self.sessions.get_mut(&sid) {
                s.conves = Some(ABordo {
                    navio,
                    navio_eid,
                    capitao: sid,
                    local: cv::leme(classe),
                    leme: true,
                    hostil: false,
                });
                s.rota.limpa();
                s.leme_do_mar = Default::default();
            }
            self.por_no_conves(sid);
            self.avisa_missao(sid, "You return to your own ship.".into());
            return;
        }
        let Some(la) = self.ecs.get::<&Position>(c.navio).ok().map(|p| p.0) else {
            return;
        };
        let (rumo, classe) = self
            .ecs
            .get::<&NavioEnt>(c.navio)
            .map_or((Vec2::Y, 0), |n| (n.rumo, n.classe));
        let lado = cv::do_mundo(la, rumo, Vec2::new(cv::meia_boca(classe) * 2.0 + 4.0, 0.0));
        let antes = self
            .sessions
            .get(&sid)
            .and_then(|s| s.entity)
            .and_then(|e| self.ecs.get::<&Position>(e).ok().map(|p| p.0));
        if let Some(s) = self.sessions.get_mut(&sid) {
            s.conves = None;
        }
        self.por_navio_em(sid, lado);
        if !self.lancar_navio(sid, None) {
            // No seaworthy ship: stay aboard.
            if let (Some(p), Some(e)) = (antes, self.sessions.get(&sid).and_then(|s| s.entity)) {
                if let Ok(mut q) = self.ecs.get::<&mut Position>(e) {
                    q.0 = p;
                }
            }
            if let Some(s) = self.sessions.get_mut(&sid) {
                s.conves = Some(c);
            }
            self.avisa_missao(
                sid,
                "Your own ship can't sail: it needs a repair at a dock.".into(),
            );
        }
    }

    /// Ashore at the nearest dock this character may land at (the one it
    /// sailed from first), with `aviso`. If no island is up it stays at sea,
    /// drifting to an anchorage — a `TrocarZona` to a dead host is the one
    /// outcome that cannot happen.
    pub(crate) fn levar_ao_cais(&mut self, sid: SessionId, aviso: &str) -> bool {
        let Some(eu) = self.pos_do_casco(sid) else {
            return false;
        };
        let volta = self
            .sessions
            .get(&sid)
            .map(|s| s.zona_volta.clone())
            .unwrap_or_default();
        let mut ordem: Vec<usize> = shared::mar::ilhas().iter().map(|v| v.ilha).collect();
        ordem.sort_by(|a, b| {
            let chave = |i: &usize| {
                let v = shared::mar::vista_da_ilha(*i).expect("island of the sea");
                (v.zona != volta, v.fundeadouro().distance(eu))
            };
            let (ka, kb) = (chave(a), chave(b));
            ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
        });
        let indice = self
            .sessions
            .get(&sid)
            .and_then(|s| crate::quests::indice_da_historia(&s.quests));
        for i in ordem {
            if !shared::viagem::liberada(i, indice) {
                continue;
            }
            let Some((dest, chegada)) = Self::porto_da_ilha(i) else {
                continue;
            };
            if self.mandar_para_zona(sid, dest.zona, chegada, Some(aviso), Some(dest.nome)) {
                if let Some(s) = self.sessions.get_mut(&sid) {
                    s.zona_volta.clear();
                    s.conves = None;
                }
                return true;
            }
        }
        // Only a captain's ship drifts; a body without one stays put.
        if self.navio_de(sid).is_some_and(|(_, c)| c == sid) {
            let porto = self.agua_no_mar(super::navio::fundeadouro_padrao());
            self.por_navio_em(sid, porto);
            self.avisa_missao(sid, "No port is open: you drift to an anchorage.".into());
        }
        false
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use shared::navio::PedidoNavio;
    use shared::protocol::InputFrame;

    fn mundo() -> (GameWorld, SessionId, mpsc::UnboundedReceiver<ServerMessage>) {
        crate::economy::init_vazia_para_testes();
        let mut w = GameWorld::new(HashMap::new());
        w.zona = shared::mar::ZONA.into();
        w.ilha = Some(shared::terreno::Ilha::da_ilha(&shared::mar::DEF));
        w.safe_zones.clear();
        w.diretorio = Some(crate::canais::Diretorio::para_teste(&[
            "ilha_inicial",
            "ilha_gelo",
            "ilha_deserto",
        ]));
        let (sid, rx) = marujo(&mut w, 47_470, 4_700, "Marujo", shared::mar::ninhos()[0]);
        (w, sid, rx)
    }

    fn marujo(
        w: &mut GameWorld,
        porta: u16,
        eid: u32,
        nome: &str,
        p: Vec2,
    ) -> (SessionId, mpsc::UnboundedReceiver<ServerMessage>) {
        let sid = SessionId(([127, 0, 0, 1], porta).into());
        let (tx, rx) = mpsc::unbounded_channel();
        w.on_connect(SessionHandle {
            id: sid,
            to_client: tx,
        });
        let e = w.ecs.spawn((
            NetId(EntityId(eid)),
            Position(p),
            Velocity(Vec2::ZERO),
            EntityKind::Player,
            Health {
                current: 100,
                max: 100,
            },
            PlayerTag {
                name: nome.into(),
                player_id: PlayerId(eid as u64),
                attack_anim_pending: None,
                combo_step_pending: None,
            },
            shared::Solido,
        ));
        let s = w.sessions.get_mut(&sid).unwrap();
        s.logged_in = true;
        s.entity = Some(e);
        s.entity_id = EntityId(eid);
        s.name = nome.into();
        s.inventory = vec![shared::InventorySlot::default(); shared::INVENTORY_SLOTS];
        super::super::navio::dar_chalupa(s);
        (sid, rx)
    }

    fn com_casco(w: &mut GameWorld, sid: SessionId, item: u16) {
        w.sessions.get_mut(&sid).unwrap().equipment.set(
            shared::EquipSlot::Navio,
            Some(item),
            Some(nv::instancia_nova(item)),
        );
    }

    fn anda(w: &mut GameWorld, sid: SessionId, dir: Vec2, segundos: f32) {
        let n = (segundos / shared::TICK_DT).round() as u32;
        for k in 0..n {
            for (id, s) in w.sessions.iter_mut() {
                let d = if *id == sid { dir } else { Vec2::ZERO };
                s.pending_input = Some(InputFrame {
                    seq: k,
                    tick: k,
                    move_dir: d,
                    aim: Vec2::ZERO,
                    buttons: 0,
                });
            }
            w.step(shared::TICK_DT);
        }
    }

    fn corpo(w: &GameWorld, sid: SessionId) -> Vec2 {
        w.pos_do_jogador(sid).unwrap()
    }

    fn conves(w: &GameWorld, sid: SessionId) -> ABordo {
        w.sessions[&sid].conves.expect("aboard")
    }

    fn trocou(rx: &mut mpsc::UnboundedReceiver<ServerMessage>) -> Option<String> {
        let mut z = None;
        while let Ok(m) = rx.try_recv() {
            if let ServerMessage::TrocarZona { zona, .. } = m {
                z = Some(zona);
            }
        }
        z
    }

    /// TERRITORIES, phase 2 (docs/TERRITORIOS.md): beside a territory
    /// islet with the ship still, the captain steps ashore, walks the land
    /// (not the water), the ship waits at anchor (never autonomous, never
    /// relaunched), and back by the ship the captain boards it again. Dying
    /// ashore takes the anchored ship with it.
    #[test]
    fn desembarca_na_ilhota_anda_e_volta_ao_navio() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[0];
        // Open water off the islet whose deck edge reaches its shore.
        let (agua, terra) = (0..72)
            .find_map(|k| {
                let d = Vec2::from_angle(k as f32 / 72.0 * std::f32::consts::TAU);
                let mut r = ilha.raio * 0.6;
                while r < ilha.raio + 40.0 {
                    let q = ilha.centro + d * r;
                    if shared::mar::navegavel(q.x, q.y) {
                        let casco = q + d * (nv::RAIO_DO_CASCO + 1.0);
                        let praia = shared::mar::praia_perto(q)?;
                        return Some((casco, praia));
                    }
                    r += 1.0;
                }
                None
            })
            .expect("water beside the islet's shore");
        w.por_navio_em(sid, agua);
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        let c = conves(&w, sid);
        let (rumo, classe) = {
            let n = w.ecs.get::<&NavioEnt>(c.navio).unwrap();
            (n.rumo, n.classe)
        };
        let local = cv::ponto_livre(classe, cv::para_local(agua, rumo, terra));
        w.sessions.get_mut(&sid).unwrap().conves.as_mut().unwrap().local = local;
        w.por_no_conves(sid);
        assert!(
            shared::mar::praia_perto(corpo(&w, sid)).is_some(),
            "the deck's edge is within reach of the shore"
        );
        let navio = c.navio;
        w.handle_navio(sid, PedidoNavio::Desembarcar);
        let s = &w.sessions[&sid];
        assert!(s.conves.is_none(), "off the deck");
        assert_eq!(s.em_terra.map(|t| t.navio), Some(Some(navio)));
        assert!(shared::mar::chao_de_ilhota(corpo(&w, sid)), "on the islet's ground");
        // Walk inland: the land's rules, a body on the ground.
        let antes = corpo(&w, sid);
        let dentro = (ilha.centro - antes).normalize();
        anda(&mut w, sid, dentro, 2.0);
        let depois = corpo(&w, sid);
        assert!(
            depois.distance(ilha.centro) < antes.distance(ilha.centro) - 2.0,
            "walked inland: {antes} -> {depois}"
        );
        assert!(shared::mar::altura(depois.x, depois.y) > shared::terreno::NIVEL_DO_MAR);
        // Long enough for the autonomous clock: the ship just waits.
        anda(&mut w, sid, Vec2::ZERO, 5.0);
        let s = &w.sessions[&sid];
        assert!(s.conves.is_none() && s.em_terra.is_some(), "still ashore");
        assert!(w.ecs.contains(navio), "the anchored ship is still there");
        assert_eq!(w.ecs.get::<&NavioEnt>(navio).unwrap().autonomo_desde, 0.0);
        assert_eq!(w.ecs.query::<&NavioEnt>().iter().count(), 1, "no second ship launched");
        // Back to the ship and aboard.
        anda(&mut w, sid, -dentro, 2.5);
        w.handle_navio(sid, PedidoNavio::VoltarAoNavio);
        let s = &w.sessions[&sid];
        assert!(s.em_terra.is_none(), "not ashore any more");
        assert_eq!(s.conves.map(|c| c.navio), Some(navio), "back on my ship");
        // Ashore again, then dead ashore: the anchored ship goes with me.
        w.handle_navio(sid, PedidoNavio::Desembarcar);
        assert!(w.sessions[&sid].em_terra.is_some());
        w.largar_terra(sid);
        assert!(w.sessions[&sid].em_terra.is_none());
        assert!(!w.ecs.contains(navio), "the anchored ship left with its captain");
    }

    /// On EVERY islet, from every side: step ashore and the body walks
    /// inland (owner, 20/11/2026: "não tô conseguindo andar na terra").
    #[test]
    fn em_toda_ilhota_da_pra_andar_em_terra() {
        let mut falhas = Vec::new();
        for (k, ilha) in shared::mar::ilhotas().iter().enumerate() {
            for lado in 0..8 {
                let d = Vec2::from_angle(lado as f32 / 8.0 * std::f32::consts::TAU);
                let mut achou = None;
                let mut r = ilha.raio * 0.6;
                while r < ilha.raio + 40.0 {
                    let q = ilha.centro + d * r;
                    if shared::mar::navegavel(q.x, q.y) {
                        achou = shared::mar::praia_perto(q)
                            .map(|praia| (q + d * (nv::RAIO_DO_CASCO + 1.0), praia));
                        break;
                    }
                    r += 1.0;
                }
                let Some((agua, terra)) = achou else {
                    falhas.push(format!("{} lado {lado}: no water by the shore", ilha.nome));
                    continue;
                };
                let (mut w, sid, _rx) = mundo();
                w.step(shared::TICK_DT);
                w.por_navio_em(sid, agua);
                w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
                let c = conves(&w, sid);
                let (rumo, classe) = {
                    let n = w.ecs.get::<&NavioEnt>(c.navio).unwrap();
                    (n.rumo, n.classe)
                };
                let local = cv::ponto_livre(classe, cv::para_local(agua, rumo, terra));
                w.sessions.get_mut(&sid).unwrap().conves.as_mut().unwrap().local = local;
                w.por_no_conves(sid);
                w.handle_navio(sid, PedidoNavio::Desembarcar);
                if w.sessions[&sid].em_terra.is_none() {
                    falhas.push(format!("{} lado {lado}: could not go ashore", ilha.nome));
                    continue;
                }
                let antes = corpo(&w, sid);
                let dentro = (ilha.centro - antes).normalize();
                anda(&mut w, sid, dentro, 2.0);
                let depois = corpo(&w, sid);
                let andou = antes.distance(depois);
                if andou < 2.0 || w.sessions[&sid].em_terra.is_none() {
                    falhas.push(format!(
                        "{} (#{k}) lado {lado}: walked {andou:.2} from {antes} (h {:.2}), ashore={}",
                        ilha.nome,
                        shared::mar::altura(antes.x, antes.y),
                        w.sessions[&sid].em_terra.is_some()
                    ));
                }
            }
        }
        assert!(falhas.is_empty(), "{} stuck:\n{}", falhas.len(), falhas.join("\n"));
    }

    /// The owner's case (20/11/2026): the ship nosed against the beach, the
    /// captain still at the WHEEL, far from the rail. Going ashore works
    /// from the hull's reach, at once, without leaving the helm first.
    #[test]
    fn desembarca_direto_do_leme_com_o_navio_na_praia() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[1];
        let agua = (0..72)
            .find_map(|k| {
                let d = Vec2::from_angle(k as f32 / 72.0 * std::f32::consts::TAU);
                let mut r = ilha.raio * 0.6;
                while r < ilha.raio + 40.0 {
                    let q = ilha.centro + d * r;
                    if shared::mar::navegavel(q.x, q.y) {
                        return Some(q + d * (nv::RAIO_DO_CASCO + 1.0));
                    }
                    r += 1.0;
                }
                None
            })
            .expect("water off the islet");
        w.por_navio_em(sid, agua);
        assert!(conves(&w, sid).leme, "still at the wheel");
        w.handle_navio(sid, PedidoNavio::Desembarcar);
        let s = &w.sessions[&sid];
        assert!(s.em_terra.is_some() && s.conves.is_none(), "ashore from the wheel");
        assert!(shared::mar::chao_de_ilhota(corpo(&w, sid)));
        let antes = corpo(&w, sid);
        anda(&mut w, sid, (ilha.centro - antes).normalize(), 2.0);
        assert!(corpo(&w, sid).distance(antes) > 2.0, "and walks");
    }

    /// TERRITORIES, phase 3: the sea's claim rules (ashore, at the heart,
    /// in a clan, the islet free, the clan without one), the list every
    /// client gets on arrival, and a claim's outcome reaching everyone.
    #[test]
    fn as_regras_da_ocupacao_no_mar() {
        use shared::territorio::Dono;
        let (mut w, sid, mut rx) = mundo();
        w.step(shared::TICK_DT);
        let chegou = |rx: &mut mpsc::UnboundedReceiver<ServerMessage>| {
            let mut ultima = None;
            while let Ok(m) = rx.try_recv() {
                if let ServerMessage::Territorios { lista } = m {
                    ultima = Some(lista);
                }
            }
            ultima
        };
        assert_eq!(chegou(&mut rx), Some(vec![]), "the list arrives with the sea");
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 7;
            s.cla_tag = "MAR".into();
        }
        assert!(w.pode_reivindicar(sid).is_err(), "not ashore");
        let ilha = &shared::mar::ilhotas()[0];
        let corpo_e = w.sessions[&sid].entity.unwrap();
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: 0, navio: None });
        }
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro;
        // The free islet's garrison must fall first.
        w.manter_defensores();
        assert!(w.pode_reivindicar(sid).is_err(), "the garrison stands");
        let soldados: Vec<_> = w.defensores[&0].iter().filter_map(|v| v.corpo.map(|c| c.0)).collect();
        for e in soldados {
            w.ecs.get::<&mut EnemyTag>(e).unwrap().dead = true;
        }
        assert_eq!(w.pode_reivindicar(sid), Ok(0));
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro + Vec2::X * 20.0;
        assert!(w.pode_reivindicar(sid).is_err(), "away from the heart");
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro;
        w.sessions.get_mut(&sid).unwrap().cla_id = 0;
        assert!(w.pode_reivindicar(sid).is_err(), "no clan");
        w.sessions.get_mut(&sid).unwrap().cla_id = 7;
        let dono = |ilhota: u8, cla_id: i64| Dono {
            ilhota,
            cla_id,
            tag: "X".into(),
            cla: "X".into(),
            niveis: shared::territorio::NIVEIS_INICIAIS,
            ..Default::default()
        };
        w.territorios.insert(0, dono(0, 9));
        assert!(w.pode_reivindicar(sid).is_err(), "held by another clan");
        w.territorios.clear();
        w.territorios.insert(5, dono(5, 7));
        assert!(w.pode_reivindicar(sid).is_err(), "my clan already holds one");
        w.territorios.clear();
        // The database said yes: everyone at sea learns it.
        let novo = Dono {
            ilhota: 0,
            cla_id: 7,
            tag: "MAR".into(),
            cla: "Mares".into(),
            niveis: shared::territorio::NIVEIS_INICIAIS,
            ..Default::default()
        };
        w.on_reivindicacao(sid, Ok(novo.clone()));
        assert_eq!(w.territorios.get(&0), Some(&novo));
        assert_eq!(chegou(&mut rx), Some(vec![novo]));
        // A reload where the clan is gone (dissolved elsewhere) frees it.
        w.on_territorios(vec![]);
        assert!(w.territorios.is_empty());
        assert_eq!(chegou(&mut rx), Some(vec![]));
    }

    /// DIED ASHORE with the ship at anchor: back at its wheel, the ship kept.
    #[test]
    fn morrer_em_terra_volta_pro_navio_ancorado() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let navio = conves(&w, sid).navio;
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: 0, navio: Some(navio) });
        }
        w.morte_em_terra(sid);
        let s = &w.sessions[&sid];
        assert!(s.em_terra.is_none());
        let c = s.conves.expect("back aboard");
        assert!(c.navio == navio && c.leme && c.capitao == sid);
        assert!(w.ecs.contains(navio), "the ship stays");
    }

    /// THE SIEGE'S SHIPS (owner, 20/11/2026): an anchored ship broken to 0
    /// while its captain fights ashore BURNS as a wreck (the captain stays
    /// ashore); dying ashore then comes back on the wreck; when the wreck
    /// sinks with the captain alive ashore, they stay ashore, stranded,
    /// with no ship (falling then is the real death and the dock).
    #[test]
    fn o_navio_ancorado_queima_afunda_e_o_capitao_fica_na_ilha() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let navio = conves(&w, sid).navio;
        let ilha = &shared::mar::ilhotas()[0];
        let corpo_e = w.sessions[&sid].entity.unwrap();
        let em_terra = |w: &mut GameWorld| {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: 0, navio: Some(navio) });
            w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro;
        };
        em_terra(&mut w);
        // Broken to 0 at anchor: a burning wreck, the captain still ashore.
        w.dano_no_casco(sid, 1_000_000, None);
        assert!(w.ecs.get::<&NavioEnt>(navio).unwrap().derrotado_ate > 0.0, "it burns");
        assert!(w.sessions[&sid].em_terra.is_some(), "the captain stays ashore");
        // Dying ashore while it burns: back on the wreck.
        w.morte_em_terra(sid);
        assert_eq!(w.sessions[&sid].conves.map(|c| c.navio), Some(navio));
        // Ashore again; the wreck's time runs out.
        em_terra(&mut w);
        w.afundar_derrotado(sid, true);
        let s = &w.sessions[&sid];
        assert!(!w.ecs.contains(navio), "the wreck went down");
        assert_eq!(s.em_terra.map(|t| t.navio), Some(None), "stranded, no ship");
        assert!(s.conves.is_none());
        assert_eq!(corpo(&w, sid), ilha.centro, "still on the islet");
        let (_, d) = w.navio_equipado(sid).unwrap();
        assert!(d.avariado, "the ship needs the dock's repair");
        // A tick later nobody relaunched or washed them away.
        w.step(shared::TICK_DT);
        assert!(w.sessions[&sid].em_terra.is_some() && w.sessions[&sid].conves.is_none());
    }

    /// THE CLAIM TAKES TWO MINUTES (owner, 20/11/2026): only the clan in the
    /// ring runs the clock; an outsider pauses it; no clan member cancels it;
    /// two minutes held make the islet the clan's.
    #[test]
    fn tomar_a_ilhota_leva_dois_minutos_so_com_o_cla() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[0];
        let (outro, _rx2) = marujo(&mut w, 47_471, 4_701, "Intruso", Vec2::new(0.0, 0.0));
        w.step(shared::TICK_DT);
        let corpo_e = w.sessions[&sid].entity.unwrap();
        let por = |w: &mut GameWorld, quem: SessionId, p: Vec2| {
            let e = w.sessions[&quem].entity.unwrap();
            let s = w.sessions.get_mut(&quem).unwrap();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: 0, navio: None });
            w.ecs.get::<&mut Position>(e).unwrap().0 = p;
        };
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 7;
            s.cla_tag = "MAR".into();
        }
        por(&mut w, sid, ilha.centro);
        // A free islet has its GARRISON: no claim while it stands.
        w.manter_defensores();
        assert!(w.guarnicao_viva(0));
        assert_eq!(w.pode_reivindicar(sid), Err("Defeat the islet's garrison first."));
        w.handle_navio(sid, PedidoNavio::ReivindicarIlhota);
        assert!(!w.tomadas.contains_key(&0), "refused while the garrison stands");
        for v in &w.defensores[&0] {
            w.ecs.get::<&mut EnemyTag>(v.corpo.unwrap().0).unwrap().dead = true;
        }
        assert!(!w.guarnicao_viva(0));
        w.handle_navio(sid, PedidoNavio::ReivindicarIlhota);
        assert!(w.tomadas.contains_key(&0), "the claim starts");
        assert!(w.territorios.is_empty(), "not yet");
        let segue = |w: &mut GameWorld, s: f32| {
            for _ in 0..(s / shared::TICK_DT) as u32 {
                w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro;
                w.tick_tomadas(shared::TICK_DT);
            }
        };
        segue(&mut w, 60.0);
        let feito = w.tomadas[&0].feito_s;
        assert!((59.0..=61.0).contains(&feito), "{feito}");
        // An outsider in the ring: paused.
        por(&mut w, outro, ilha.centro + Vec2::X * 3.0);
        segue(&mut w, 30.0);
        assert!(w.tomadas[&0].contestada);
        assert!((w.tomadas[&0].feito_s - feito).abs() < 0.5, "paused while contested");
        // The outsider leaves: it runs again and completes.
        por(&mut w, outro, ilha.centro + Vec2::X * 40.0);
        segue(&mut w, 61.0);
        assert!(!w.tomadas.contains_key(&0), "done");
        assert_eq!(w.territorios.get(&0).map(|d| d.cla_id), Some(7));
        // A new claim with no clan member left in the ring is cancelled.
        w.territorios.clear();
        w.handle_navio(sid, PedidoNavio::ReivindicarIlhota);
        assert!(w.tomadas.contains_key(&0));
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro + Vec2::X * 30.0;
        w.tick_tomadas(shared::TICK_DT);
        assert!(!w.tomadas.contains_key(&0), "cancelled");
        assert!(w.territorios.is_empty());
    }

    /// PHASE 4: the Governor and the Farmer stand on a held islet (and go
    /// when it is freed); upgrades are paid by the right NPC, under the cap.
    /// THE ISLET CHEST: anyone by it gives from the bag; only the leader or
    /// the islet's owner takes; an upgrade draws on the chest first and the
    /// bag pays the rest.
    #[test]
    fn bau_da_ilha_recebe_doacao_e_paga_a_melhoria() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[0];
        let nome = w.sessions[&sid].name.clone();
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 7;
            s.cla_tag = "MAR".into();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: 0, navio: None });
            s.gold = 0;
            s.inventory.clear();
        }
        w.territorios.insert(
            0,
            tr::Dono {
                ilhota: 0,
                cla_id: 7,
                tag: "MAR".into(),
                cla: "Mares".into(),
                niveis: tr::NIVEIS_INICIAIS,
                lider: "Outro".into(),
                dono: "Outro".into(),
                ..Default::default()
            },
        );
        w.step(shared::TICK_DT);
        let corpo_e = w.sessions[&sid].entity.unwrap();
        let por = |w: &mut GameWorld, p: Vec2| w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = p;
        // The village's materials and gold, in the bag; given at the chest.
        let (mats, ouro) = tr::custo(trilha::VILA, 2);
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            for (item, q) in &mats {
                s.inventory.push(shared::InventorySlot { item_id: *item, qty: *q, instance: None });
            }
            s.gold = ouro;
        }
        // Away from the chest: nothing.
        por(&mut w, ilha.centro + Vec2::new(0.0, 15.0));
        w.handle_navio(sid, PedidoNavio::DoarBau { item: shared::item_id::GOLD, qtd: 10 });
        assert!(w.territorios[&0].bau.is_empty());
        por(&mut w, tr::pos_do_bau(ilha.centro));
        for (item, q) in &mats {
            w.handle_navio(sid, PedidoNavio::DoarBau { item: *item, qtd: *q });
        }
        w.handle_navio(sid, PedidoNavio::DoarBau { item: shared::item_id::GOLD, qtd: ouro as u32 });
        assert_eq!(w.sessions[&sid].gold, 0, "the gold went into the chest");
        assert_eq!(w.territorios[&0].no_bau(shared::item_id::GOLD), ouro);
        for (item, q) in &mats {
            assert_eq!(w.territorios[&0].no_bau(*item), *q as u64);
        }
        // Not the leader nor the owner: cannot take.
        w.handle_navio(sid, PedidoNavio::TirarBau { item: shared::item_id::GOLD, qtd: 1 });
        assert_eq!(w.sessions[&sid].gold, 0);
        // The upgrade with an empty bag: the chest pays all of it.
        por(&mut w, tr::pos_do_governador(ilha.centro));
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::VILA as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::VILA], 2, "paid by the chest");
        assert!(w.territorios[&0].bau.is_empty(), "the chest spent: {:?}", w.territorios[&0].bau);
        // Named owner: may take.
        w.territorios.get_mut(&0).unwrap().dono = nome;
        w.territorios.get_mut(&0).unwrap().bau = vec![(shared::item_id::GOLD, 500)];
        por(&mut w, tr::pos_do_bau(ilha.centro));
        w.handle_navio(sid, PedidoNavio::TirarBau { item: shared::item_id::GOLD, qtd: 200 });
        assert_eq!(w.sessions[&sid].gold, 200);
        assert_eq!(w.territorios[&0].no_bau(shared::item_id::GOLD), 300);
    }

    #[test]
    fn governador_e_fazendeiro_melhoram_a_ilha() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[0];
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 7;
            s.cla_tag = "MAR".into();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: 0, navio: None });
            s.gold = 100_000_000;
        }
        w.territorios.insert(
            0,
            tr::Dono { ilhota: 0, cla_id: 7, tag: "MAR".into(), cla: "Mares".into(), niveis: tr::NIVEIS_INICIAIS, ..Default::default() },
        );
        w.step(shared::TICK_DT);
        assert!(w.npcs_das_ilhotas.contains_key(&0), "the NPCs stand there");
        // ...and reach the clients: the snapshot only sends what has a
        // `Velocity`.
        for e in &w.npcs_das_ilhotas[&0] {
            assert!(
                w.ecs.get::<&Velocity>(*e).is_ok(),
                "an islet NPC without Velocity is never sent to the client"
            );
        }
        let corpo_e = w.sessions[&sid].entity.unwrap();
        let por = |w: &mut GameWorld, p: Vec2| w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = p;
        let dar = |w: &mut GameWorld, t: usize, n: u8| {
            for (item, q) in tr::custo(t, n).0 {
                let s = w.sessions.get_mut(&sid).unwrap();
                s.inventory.push(shared::InventorySlot { item_id: item, qty: q, instance: None });
            }
        };
        // Away from the Governor: nothing.
        por(&mut w, ilha.centro + Vec2::new(0.0, 15.0));
        dar(&mut w, trilha::VILA, 2);
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::VILA as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::VILA], 1);
        // By the Governor: the village grows, paid.
        por(&mut w, tr::pos_do_governador(ilha.centro));
        let ouro = w.sessions[&sid].gold;
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::VILA as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::VILA], 2);
        assert_eq!(w.sessions[&sid].gold, ouro - tr::ouro_da_vila(2));
        // Walls now have a cap; without materials it is refused, with them it rises.
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::MUROS as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::MUROS], 0, "no materials");
        dar(&mut w, trilha::MUROS, 1);
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::MUROS as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::MUROS], 1);
        // A Farmer's track at the Governor: nothing; at the Farmer: yes.
        dar(&mut w, trilha::MADEIRA, 1);
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::MADEIRA as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::MADEIRA], 0);
        por(&mut w, tr::pos_do_fazendeiro(ilha.centro));
        w.handle_navio(sid, PedidoNavio::MelhorarIlha { trilha: trilha::MADEIRA as u8 });
        assert_eq!(w.territorios[&0].niveis[trilha::MADEIRA], 1);
        // Freed: the NPCs go.
        w.territorios.clear();
        w.step(shared::TICK_DT);
        assert!(w.npcs_das_ilhotas.is_empty());
    }

    /// PHASE 4.3: walls, gate and cannons stand by their levels; the wall
    /// stops outsiders (the gate lets the clan through, a breach anyone);
    /// damage only lands in the siege window and from outside the clan.
    #[test]
    fn muros_portao_e_canhoes_barram_e_so_apanham_no_cerco() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[3];
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::VILA] = 2;
        niveis[trilha::MUROS] = 2;
        niveis[trilha::PORTOES] = 1;
        niveis[trilha::CANHOES] = 1;
        w.territorios.insert(3, tr::Dono { ilhota: 3, cla_id: 7, tag: "MAR".into(), cla: "Mares".into(), niveis, ..Default::default() });
        w.manter_estruturas();
        let es = &w.estruturas[&3];
        assert_eq!(es.muros.iter().flatten().count(), tr::SEGMENTOS_DA_MURALHA - 1);
        assert!(es.portao.is_some());
        assert_eq!(es.canhoes.len(), tr::canhoes_do_porte(ilha.porte));
        let r = tr::raio_da_muralha(ilha.porte);
        let gate = tr::segmento_do_portao(ilha.fase);
        let muro = (gate + 4) % tr::SEGMENTOS_DA_MURALHA;
        let passo = |seg: usize| {
            let d = Vec2::from_angle(tr::angulo_do_segmento(seg));
            (ilha.centro + d * (r - 2.0), ilha.centro + d * r)
        };
        let (de, para) = passo(muro);
        assert!(w.muralha_barra(3, 9, de, para), "an outsider cannot cross the wall");
        assert!(w.muralha_barra(3, 7, de, para), "nor can the clan, through stone");
        let (gde, gpara) = passo(gate);
        // The gate: open to everyone outside war hours, shut to everyone in
        // them (the clan uses its passage).
        assert!(!w.muralha_barra(3, 9, gde, gpara), "no war: the gate is open");
        assert!(!w.muralha_barra(3, 7, gde, gpara));
        w.cercos_abertos.insert(3);
        assert!(w.muralha_barra(3, 9, gde, gpara), "war: shut to outsiders");
        assert!(w.muralha_barra(3, 7, gde, gpara), "and to the clan, which uses its passage");
        w.cercos_abertos.remove(&3);
        // A breach lets anyone through.
        let e_muro = w.estruturas[&3].muros[muro].unwrap();
        w.ecs.get::<&mut Health>(e_muro).unwrap().current = 0;
        assert!(!w.muralha_barra(3, 9, de, para));
        w.ecs.get::<&mut Health>(e_muro).unwrap().current = tr::hp_do_muro(2);
        // Damage: no siege, no; siege open, outsiders yes, the clan no.
        let tag = *w.ecs.get::<&super::super::territorios::EstruturaTag>(e_muro).unwrap();
        let eu = w.sessions[&sid].entity_id;
        w.sessions.get_mut(&sid).unwrap().cla_id = 9;
        assert!(!w.pode_ferir_estrutura(eu, tag), "no siege");
        w.cercos_abertos.insert(3);
        assert!(w.pode_ferir_estrutura(eu, tag), "siege, an outsider");
        w.sessions.get_mut(&sid).unwrap().cla_id = 7;
        assert!(!w.pode_ferir_estrutura(eu, tag), "the holding clan never");
        // An upgrade raises the HP.
        w.territorios.get_mut(&3).unwrap().niveis[trilha::MUROS] = 3;
        w.manter_estruturas();
        assert_eq!(w.ecs.get::<&Health>(e_muro).unwrap().max, tr::hp_do_muro(3));
        // Freed: all gone.
        w.territorios.clear();
        w.manter_estruturas();
        assert!(w.estruturas.is_empty() && !w.ecs.contains(e_muro));
    }

    /// PHASE 4.4: an islet's defenders stand by its defence level, ignore
    /// whoever just walks or gathers there, hunt its invaders, are never
    /// hurt by the holding clan, and come back a minute after falling.
    #[test]
    fn defensores_so_atacam_invasores_e_voltam() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let k = 6u8;
        let ilha = &shared::mar::ilhotas()[k as usize];
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::DEFENSORES] = 1;
        w.territorios.insert(k, tr::Dono { ilhota: k, cla_id: 7, tag: "MAR".into(), cla: "Mares".into(), niveis, ..Default::default() });
        w.manter_defensores();
        let total = tr::quantos_defensores(ilha.porte, 1);
        let vagas = &w.defensores[&k];
        assert_eq!(vagas.iter().filter(|v| v.corpo.is_some()).count(), total);
        let (guarda, nivel) = vagas[0].corpo.unwrap();
        assert_eq!(nivel, tr::nivel_dos_defensores(ilha.nivel.0, 1, 1));
        // An outsider (clan 9) ashore right by the guard, doing nothing hostile.
        let pos_guarda = w.ecs.get::<&Position>(guarda).unwrap().0;
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 9;
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: k, navio: None });
        }
        let corpo_e = w.sessions[&sid].entity.unwrap();
        let eu = w.sessions[&sid].entity_id;
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = pos_guarda + Vec2::X * 2.5;
        anda(&mut w, sid, Vec2::ZERO, 2.0);
        assert_eq!(w.ecs.get::<&EnemyTag>(guarda).unwrap().ai_target, None, "gathering is not invading");
        // Hitting a guard makes them an invader: the guards turn on them.
        let guarda_id = w.ecs.get::<&NetId>(guarda).unwrap().0;
        w.marcar_invasor(eu, guarda, guarda_id);
        assert!(w.invasores[&k].contains_key(&eu));
        anda(&mut w, sid, Vec2::ZERO, 1.0);
        assert_eq!(w.ecs.get::<&EnemyTag>(guarda).unwrap().ai_target, Some(eu), "the invader is hunted");
        // The holding clan never hurts its own guards, nor becomes an invader.
        w.sessions.get_mut(&sid).unwrap().cla_id = 7;
        assert!(w.mesmo_cla_da_ilhota(eu, k));
        // A fallen guard: its slot waits a minute, then refills.
        w.ecs.get::<&mut EnemyTag>(guarda).unwrap().dead = true;
        w.manter_defensores();
        assert!(w.defensores[&k][0].corpo.is_none());
        w.sim_time_s += 61.0;
        w.manter_defensores();
        assert!(w.defensores[&k][0].corpo.is_some_and(|(e, _)| e != guarda));
        // Freed: the clan's guards give way to the islet's GARRISON, which
        // also hunts only whoever strikes it, and whose fallen take
        // `GUARNICAO_VOLTA_S` to come back.
        w.territorios.clear();
        w.invasores.clear();
        w.manter_defensores();
        let (n, nivel_g) = tr::guarnicao(ilha.porte, ilha.nivel.0);
        let vagas = &w.defensores[&k];
        assert_eq!(vagas.iter().filter(|v| v.corpo.is_some()).count(), n);
        assert!(vagas.iter().all(|v| v.corpo.is_some_and(|(_, nv)| nv == nivel_g)));
        assert!(w.guarnicao_viva(k));
        let (soldado, _) = vagas[0].corpo.unwrap();
        w.sessions.get_mut(&sid).unwrap().cla_id = 9;
        let pos_s = w.ecs.get::<&Position>(soldado).unwrap().0;
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = pos_s + Vec2::X * 2.5;
        anda(&mut w, sid, Vec2::ZERO, 2.0);
        assert_eq!(w.ecs.get::<&EnemyTag>(soldado).unwrap().ai_target, None, "the garrison leaves passers-by alone");
        let soldado_id = w.ecs.get::<&NetId>(soldado).unwrap().0;
        w.marcar_invasor(eu, soldado, soldado_id);
        anda(&mut w, sid, Vec2::ZERO, 1.0);
        assert_eq!(w.ecs.get::<&EnemyTag>(soldado).unwrap().ai_target, Some(eu), "it hits back");
        w.ecs.get::<&mut EnemyTag>(soldado).unwrap().dead = true;
        w.manter_defensores();
        w.sim_time_s += 61.0;
        w.manter_defensores();
        assert!(w.defensores[&k][0].corpo.is_none(), "a minute is not enough for the garrison");
        w.sim_time_s += tr::GUARNICAO_VOLTA_S;
        w.manter_defensores();
        assert!(w.defensores[&k][0].corpo.is_some());
    }

    /// PHASE 4.5: an islet's standing cannons fire at an enemy ship in
    /// reach — any outsider in the siege window, only an invader outside it
    /// — and the ball takes hull off the ship it lands on.
    #[test]
    fn os_canhoes_da_ilha_atiram_no_navio_inimigo() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let k = 6u8;
        let ilha = &shared::mar::ilhotas()[k as usize];
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::VILA] = 2;
        niveis[trilha::CANHOES] = 2;
        w.territorios.insert(k, tr::Dono { ilhota: k, cla_id: 7, tag: "MAR".into(), cla: "Mares".into(), niveis, ..Default::default() });
        w.manter_estruturas();
        let canhao = w.estruturas[&k].canhoes[0];
        let pos_c = w.ecs.get::<&Position>(canhao).unwrap().0;
        // My ship (clan 9) in reach, out at sea off that cannon.
        let fora = (pos_c - ilha.centro).normalize();
        let agua = w.agua_no_mar(pos_c + fora * 20.0);
        w.por_navio_em(sid, agua);
        w.sessions.get_mut(&sid).unwrap().cla_id = 9;
        let casco = |w: &GameWorld| w.navio_equipado(sid).unwrap().1.casco;
        let antes = casco(&w);
        // No siege, not an invader: the cannons hold.
        for _ in 0..60 {
            w.tick_canhoes_das_ilhas();
            w.sim_time_s += 0.1;
        }
        assert_eq!(casco(&w), antes, "peace: no fire");
        // Siege open: they fire, and the balls land on the hull.
        w.cercos_abertos.insert(k);
        for _ in 0..80 {
            w.tick_canhoes_das_ilhas();
            w.sim_time_s += 0.1;
        }
        assert!(casco(&w) < antes, "under siege the cannons hit: {} -> {}", antes, casco(&w));
        // A broken cannon is silent.
        let depois = casco(&w);
        for c in w.estruturas[&k].canhoes.clone() {
            w.ecs.get::<&mut Health>(c).unwrap().current = 0;
        }
        for _ in 0..80 {
            w.tick_canhoes_das_ilhas();
            w.sim_time_s += 0.1;
        }
        // (balls already in the air may still land)
        let fim = casco(&w);
        for _ in 0..80 {
            w.tick_canhoes_das_ilhas();
            w.sim_time_s += 0.1;
        }
        assert_eq!(casco(&w), fim, "broken cannons stay silent");
        let _ = depois;
    }

    /// PHASE 4.6: on a held islet the Farmer's level raises the yield and
    /// a tenth goes to the bank (here: off the gatherer's share); on a free
    /// islet nothing changes.
    #[test]
    fn a_coleta_na_ilhota_rende_mais_e_paga_a_taxa() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, _sid, _rx) = mundo();
        let mut drops = vec![(shared::item_id::WOOD_T1, 100u32)];
        w.recurso_da_ilhota(2, 0, &mut drops, None);
        assert_eq!(drops[0].1, 100, "free islet: untouched");
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::MADEIRA] = 2;
        w.territorios.insert(2, tr::Dono { ilhota: 2, cla_id: 7, tag: "MAR".into(), cla: "Mares".into(), niveis, ..Default::default() });
        let mut drops = vec![(shared::item_id::WOOD_T1, 100u32)];
        w.recurso_da_ilhota(2, 0, &mut drops, None);
        assert_eq!(drops[0].1, 135, "x1.5 then minus a tenth");
    }

    /// PHASE 5: a declared war opens at its time; the attacker holding the
    /// ring two minutes CONQUERS the held islet (shielded, war over); a war
    /// runs on past its end while an attacker stands in the ring, and
    /// closes — structures whole again — once none does.
    #[test]
    fn a_guerra_abre_prorroga_e_a_conquista_troca_o_dono() {
        use shared::territorio::{self as tr, trilha, Guerra};
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let k = 4u8;
        let ilha = &shared::mar::ilhotas()[k as usize];
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::VILA] = 2;
        niveis[trilha::MUROS] = 1;
        w.territorios.insert(k, tr::Dono { ilhota: k, cla_id: 7, tag: "DEF".into(), cla: "Defs".into(), niveis, ..Default::default() });
        w.manter_estruturas();
        let agora = super::super::territorios::agora_unix();
        let guerra = |id: i64, inicio: i64, fim: i64| Guerra {
            id, ilhota: k, atacante_id: 9, atacante_tag: "ATK".into(), atacante: "Atks".into(), inicio, fim,
        };
        // Not yet.
        w.guerras = vec![guerra(1, agora + 3600, agora + 7200)];
        w.tick_guerras();
        assert!(!w.cercos_abertos.contains(&k), "before its time");
        // Its time: the siege opens; the attacker (clan 9) starts the claim.
        w.guerras = vec![guerra(1, agora - 10, agora + 3600)];
        w.tick_guerras();
        assert!(w.cercos_abertos.contains(&k));
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 9;
            s.cla_tag = "ATK".into();
            s.conves = None;
            s.em_terra = Some(EmTerra { ilhota: k, navio: None });
        }
        let corpo_e = w.sessions[&sid].entity.unwrap();
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro;
        w.handle_navio(sid, PedidoNavio::ReivindicarIlhota);
        assert!(w.tomadas.contains_key(&k), "the attacker may claim a held islet in its war");
        for _ in 0..((tr::TEMPO_DE_TOMADA_S + 1.0) / shared::TICK_DT) as u32 {
            w.tick_tomadas(shared::TICK_DT);
        }
        assert_eq!(w.territorios[&k].cla_id, 9, "conquered");
        assert!(w.territorios[&k].escudo_ate > agora, "shielded");
        assert!(w.guerras.is_empty() && !w.cercos_abertos.contains(&k), "the war is over");
        // A second war: past its end with an attacker in the ring it runs on…
        w.territorios.get_mut(&k).unwrap().cla_id = 7;
        w.guerras = vec![guerra(2, agora - 7200, agora - 60)];
        w.tick_guerras();
        assert!(w.cercos_abertos.contains(&k), "overtime while an attacker holds the ring");
        // …and closes once none does, the walls whole again.
        let muro = w.estruturas[&k].muros.iter().flatten().next().copied().unwrap();
        w.ecs.get::<&mut Health>(muro).unwrap().current = 0;
        w.ecs.get::<&mut Position>(corpo_e).unwrap().0 = ilha.centro + Vec2::X * 30.0;
        w.tick_guerras();
        assert!(!w.cercos_abertos.contains(&k) && w.guerras.is_empty());
        let h = *w.ecs.get::<&Health>(muro).unwrap();
        assert_eq!(h.current, h.max, "repaired after the war");
    }

    /// PHASE 5: upkeep a week behind leaves the defences at half: half the
    /// wall HP, half the guards.
    #[test]
    fn manutencao_atrasada_enfraquece_as_defesas() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, _sid, _rx) = mundo();
        let k = 6u8;
        let ilha = &shared::mar::ilhotas()[k as usize];
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::VILA] = 2;
        niveis[trilha::MUROS] = 2;
        niveis[trilha::DEFENSORES] = 2;
        w.territorios.insert(k, tr::Dono { ilhota: k, cla_id: 7, niveis, ..Default::default() });
        w.manter_estruturas();
        w.manter_defensores();
        let muro = w.estruturas[&k].muros.iter().flatten().next().copied().unwrap();
        assert_eq!(w.ecs.get::<&Health>(muro).unwrap().max, tr::hp_do_muro(2));
        let guardas = w.defensores[&k].len();
        w.territorios.get_mut(&k).unwrap().atrasos = 1;
        w.manter_estruturas();
        w.manter_defensores();
        assert_eq!(w.ecs.get::<&Health>(muro).unwrap().max, tr::hp_do_muro(2) / 2);
        assert_eq!(w.defensores[&k].len(), guardas / 2);
        assert_eq!(guardas, tr::quantos_defensores(ilha.porte, 2));
    }

    /// THE TERRITORY'S PASSIVES: a member of a clan with an islet gets XP,
    /// drop, gathering and gold by its size and village level.
    #[test]
    fn as_passivas_do_territorio_valem_pro_membro() {
        use shared::territorio as tr;
        let (mut w, sid, _rx) = mundo();
        let sem = w.sessions[&sid].bonus_economia();
        w.sessions.get_mut(&sid).unwrap().territorio_do_cla = Some((tr::GRANDE, 4));
        let com = w.sessions[&sid].bonus_economia();
        assert!((com.xp - sem.xp - 0.16).abs() < 1e-4);
        assert!((com.drop - sem.drop - 0.16).abs() < 1e-4);
        assert!((com.minerio - sem.minerio - 0.20).abs() < 1e-4);
        assert!((com.ouro - sem.ouro - 0.20).abs() < 1e-4);
    }

    /// THE ISLET AS A BASE: arriving at sea standing on an islet is being
    /// ashore (no ship launched); the trip to the clan's islet lands by its
    /// Governor and waits its cooldown; the Governor repairs the hull free,
    /// but not during its war.
    #[test]
    fn a_ilha_do_cla_e_base_viagem_e_reparo() {
        use shared::territorio as tr;
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let k = 1u8;
        let ilha = &shared::mar::ilhotas()[k as usize];
        let corpo = w.sessions[&sid].entity.unwrap();
        // Arrival ON the islet: ashore, no ship.
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.conves = None;
            s.em_terra = None;
        }
        w.ecs.get::<&mut Position>(corpo).unwrap().0 = tr::chegada_na_ilhota(ilha.centro);
        assert!(shared::mar::chao_de_ilhota(tr::chegada_na_ilhota(ilha.centro)), "the landing is solid ground");
        w.step(shared::TICK_DT);
        let t = w.sessions[&sid].em_terra.expect("ashore");
        assert_eq!((t.ilhota, t.navio), (k, None));
        // The trip: my clan holds islet 1; I stand on islet 0.
        w.territorios.insert(k, tr::Dono { ilhota: k, cla_id: 7, ..Default::default() });
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 7;
            s.ilhota_do_cla = Some(k);
            s.em_terra = Some(EmTerra { ilhota: 0, navio: None });
        }
        w.ecs.get::<&mut Position>(corpo).unwrap().0 = shared::mar::ilhotas()[0].centro;
        w.handle_navio(sid, PedidoNavio::IrParaIlhaDoCla);
        assert_eq!(w.ecs.get::<&Position>(corpo).unwrap().0, tr::chegada_na_ilhota(ilha.centro));
        assert_eq!(w.sessions[&sid].em_terra.unwrap().ilhota, k);
        // Cooldown: a second trip from elsewhere is refused.
        w.ecs.get::<&mut Position>(corpo).unwrap().0 = shared::mar::ilhotas()[0].centro;
        w.handle_navio(sid, PedidoNavio::IrParaIlhaDoCla);
        assert_eq!(w.ecs.get::<&Position>(corpo).unwrap().0, shared::mar::ilhotas()[0].centro, "cooldown");
        // FREE REPAIR at my Governor.
        w.ecs.get::<&mut Position>(corpo).unwrap().0 = tr::pos_do_governador(ilha.centro);
        w.sessions.get_mut(&sid).unwrap().em_terra = Some(EmTerra { ilhota: k, navio: None });
        let (id, mut d) = w.navio_equipado(sid).expect("a ship");
        d.casco = 1;
        w.guarda_navio(sid, d);
        let cobre = crate::craft::tem(&w.sessions[&sid].inventory, shared::item_id::COPPER);
        w.handle_navio(sid, PedidoNavio::Reparar);
        let (_, d) = w.navio_equipado(sid).unwrap();
        assert_eq!(d.casco, nv::casco_total(id, &d), "repaired");
        assert_eq!(crate::craft::tem(&w.sessions[&sid].inventory, shared::item_id::COPPER), cobre, "free");
        // During its war: not free (and not at the dock: refused).
        let mut d2 = d.clone();
        d2.casco = 1;
        w.guarda_navio(sid, d2);
        w.guerras.push(tr::Guerra { id: 9, ilhota: k, ..Default::default() });
        w.guerras_abertas.insert(9);
        w.handle_navio(sid, PedidoNavio::Reparar);
        assert_eq!(w.navio_equipado(sid).unwrap().1.casco, 1, "no free repair in its war");
    }

    /// PHASE 6: a main island's clan FORT — claimed on foot at its heart in
    /// the island's own process; a clan holds one islet AND one fort; the
    /// fort has its Governor only; the sea does not run it.
    #[test]
    fn o_forte_da_ilha_principal_se_toma_a_pe() {
        use shared::territorio as tr;
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        w.zona = "ilha_inicial".into();
        let f = tr::lugares_da_zona("ilha_inicial")[0];
        assert!(tr::e_forte(f.k) && w.tem_forte());
        let corpo = w.sessions[&sid].entity.unwrap();
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.cla_id = 7;
            s.cla_tag = "MAR".into();
            s.conves = None;
            s.em_terra = None;
        }
        // The clan already holds a SEA islet: the fort is still open to it.
        w.territorios.insert(3, tr::Dono { ilhota: 3, cla_id: 7, ..Default::default() });
        // Away from the fort: nothing to claim.
        w.ecs.get::<&mut Position>(corpo).unwrap().0 = f.centro + Vec2::X * (f.raio + 30.0);
        assert!(w.pode_reivindicar(sid).is_err());
        w.ecs.get::<&mut Position>(corpo).unwrap().0 = f.centro;
        assert_eq!(w.pode_reivindicar(sid), Ok(f.k));
        w.handle_navio(sid, PedidoNavio::ReivindicarIlhota);
        assert!(w.tomadas.contains_key(&f.k), "the claim starts on foot");
        for _ in 0..((tr::TEMPO_DE_TOMADA_S + 1.0) / shared::TICK_DT) as u32 {
            w.ecs.get::<&mut Position>(corpo).unwrap().0 = f.centro;
            w.tick_tomadas(shared::TICK_DT);
        }
        assert_eq!(w.territorios.get(&f.k).map(|d| d.cla_id), Some(7), "the fort is the clan's");
        // The island runs it: the Governor and the chest (no Farmer).
        w.step(shared::TICK_DT);
        assert_eq!(w.npcs_das_ilhotas.get(&f.k).map(|v| v.len()), Some(2));
        assert!(!w.npcs_das_ilhotas.contains_key(&3), "the sea islet is not this process's");
        // One fort per clan: holding another one, this one is refused.
        let mut outro = w.territorios.remove(&f.k).unwrap();
        outro.ilhota = tr::PRIMEIRO_FORTE + 1;
        w.territorios.insert(outro.ilhota, outro);
        assert!(w.pode_reivindicar(sid).is_err(), "one main-island fort per clan");
        // And the sea does not run the forts it hears of.
        w.zona = shared::mar::ZONA.into();
        assert!(!w.e_daqui(f.k) && w.e_daqui(3));
    }

    /// PHASE 6: a fort's war opens in its island's process, not at sea (and
    /// a sea islet's war not on an island).
    #[test]
    fn a_guerra_do_forte_abre_na_propria_ilha() {
        use shared::territorio as tr;
        let (mut w, _sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let f = tr::lugares_da_zona("ilha_inicial")[0];
        let agora = super::territorios::agora_unix();
        for k in [f.k, 3] {
            w.territorios.insert(k, tr::Dono { ilhota: k, cla_id: 7, ..Default::default() });
        }
        w.guerras = vec![
            tr::Guerra { id: 1, ilhota: f.k, atacante_id: 9, inicio: agora - 60, fim: agora + 3600, ..Default::default() },
            tr::Guerra { id: 2, ilhota: 3, atacante_id: 9, inicio: agora - 60, fim: agora + 3600, ..Default::default() },
        ];
        w.tick_guerras();
        assert!(w.guerras_abertas.contains(&2) && !w.guerras_abertas.contains(&1), "the sea opens its islet's war only");
        w.guerras_abertas.clear();
        w.cercos_abertos.clear();
        w.zona = "ilha_inicial".into();
        w.tick_guerras();
        assert!(w.guerras_abertas.contains(&1) && !w.guerras_abertas.contains(&2), "the island opens its fort's war only");
        assert!(w.cercos_abertos.contains(&f.k));
        assert_eq!(tr::janela_da_guerra_min(f.porte), 90);
    }

    /// PHASE 6: a held fort gets walls, a gate and guards on its island (no
    /// cannons); its war is the clans' — the clanless neither strike it nor
    /// become invaders, nor contest its ring; and 3% of the island's
    /// gathering and drops is its tax.
    #[test]
    fn o_forte_tem_muralha_e_guarda_e_cobra_taxa() {
        use shared::territorio::{self as tr, trilha};
        let (mut w, sid, _rx) = mundo();
        let (sem_cla, _rx2) = marujo(&mut w, 47_471, 4_701, "Andarilho", Vec2::ZERO);
        w.step(shared::TICK_DT);
        w.zona = "ilha_inicial".into();
        let f = tr::lugares_da_zona("ilha_inicial")[0];
        let mut niveis = tr::NIVEIS_INICIAIS;
        niveis[trilha::VILA] = 2;
        niveis[trilha::MUROS] = 2;
        niveis[trilha::PORTOES] = 2;
        niveis[trilha::DEFENSORES] = 2;
        niveis[trilha::CANHOES] = 2;
        w.territorios.insert(f.k, tr::Dono { ilhota: f.k, cla_id: 7, niveis, ..Default::default() });
        w.sessions.get_mut(&sid).unwrap().cla_id = 9;
        w.manter_estruturas();
        w.manter_defensores();
        let es = &w.estruturas[&f.k];
        assert_eq!(es.muros.iter().flatten().count(), tr::SEGMENTOS_DA_MURALHA - 1);
        assert!(es.portao.is_some());
        assert!(es.canhoes.is_empty(), "no cannons at a fort");
        assert_eq!(w.defensores[&f.k].len(), tr::quantos_defensores(tr::FORTE, 2));
        let muro = es.muros.iter().flatten().next().copied().unwrap();
        let tag = *w.ecs.get::<&super::territorios::EstruturaTag>(muro).unwrap();
        // The siege is open: a clan member may strike; the clanless may not.
        w.cercos_abertos.insert(f.k);
        let eu = w.sessions[&sid].entity_id;
        let andarilho = w.sessions[&sem_cla].entity_id;
        assert!(w.pode_ferir_estrutura(eu, tag));
        assert!(!w.pode_ferir_estrutura(andarilho, tag), "the clanless are out of the fort war");
        let corpo_muro = w.ecs.get::<&NetId>(muro).unwrap().0;
        w.marcar_invasor(andarilho, muro, corpo_muro);
        assert!(!w.invasores.get(&f.k).is_some_and(|m| m.contains_key(&andarilho)));
        w.marcar_invasor(eu, muro, corpo_muro);
        assert!(w.invasores[&f.k].contains_key(&eu), "a clan attacker is an invader");
        // THE TAX: ~3% of a big gold drop.
        let mut drops = vec![(shared::item_id::GOLD, 100_000u32), (shared::item_id::SCALE, 1)];
        w.taxa_do_forte(&mut drops, None);
        let levou = 100_000 - drops[0].1;
        assert!((2_900..=3_100).contains(&levou), "{levou}");
        // At sea nothing of the sort.
        w.zona = shared::mar::ZONA.into();
        let mut drops = vec![(shared::item_id::GOLD, 100_000u32)];
        w.taxa_do_forte(&mut drops, None);
        assert_eq!(drops[0].1, 100_000);
    }

    /// THE COAST'S PUSH (owner, 20/11/2026): a hull with its bow buried in
    /// an islet's beach eases back out until its whole outline floats.
    #[test]
    fn a_costa_empurra_o_casco_de_volta_pro_mar() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let ilha = &shared::mar::ilhotas()[2];
        let (agua, para_dentro) = (0..72)
            .find_map(|k| {
                let d = Vec2::from_angle(k as f32 / 72.0 * std::f32::consts::TAU);
                let mut r = ilha.raio * 0.6;
                while r < ilha.raio + 40.0 {
                    let q = ilha.centro + d * r;
                    if shared::mar::navegavel(q.x, q.y) {
                        return Some((q + d * 0.5, -d));
                    }
                    r += 0.5;
                }
                None
            })
            .expect("water at the islet's edge");
        w.por_navio_em(sid, agua);
        let navio = conves(&w, sid).navio;
        let classe = w.ecs.get::<&NavioEnt>(navio).unwrap().classe;
        w.ecs.get::<&mut NavioEnt>(navio).unwrap().rumo = para_dentro;
        w.sessions.get_mut(&sid).unwrap().leme_do_mar.proa = para_dentro.y.atan2(para_dentro.x);
        let livre = |x: f32, z: f32| shared::mar::navegavel(x, z);
        let em_terra = |w: &GameWorld| {
            let p = w.ecs.get::<&Position>(navio).unwrap().0;
            let r = w.ecs.get::<&NavioEnt>(navio).unwrap().rumo;
            nv::empurrao_da_costa(p, r, classe, &livre) != Vec2::ZERO
        };
        assert!(em_terra(&w), "the bow starts on the beach");
        let antes = w.ecs.get::<&Position>(navio).unwrap().0;
        anda(&mut w, sid, Vec2::ZERO, 3.0);
        let depois = w.ecs.get::<&Position>(navio).unwrap().0;
        assert!(!em_terra(&w), "the whole hull floats again: {antes} -> {depois}");
        assert!(depois.distance(ilha.centro) > antes.distance(ilha.centro), "pushed out to sea");
    }

    /// Arriving at sea puts the captain on its own ship's deck, at the
    /// wheel: the ship is an entity with the hull as its health.
    #[test]
    fn ao_chegar_o_navio_nasce_com_o_capitao_no_leme() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let c = conves(&w, sid);
        assert!(c.leme && c.capitao == sid);
        let n = w.ecs.get::<&NavioEnt>(c.navio).map(|n| *n).unwrap();
        assert_eq!(n.dono, sid);
        let h = w.ecs.get::<&Health>(c.navio).map(|h| *h).unwrap();
        assert_eq!(h.current, w.navio_equipado(sid).unwrap().1.casco as i32);
        let centro = w.pos_do_casco(sid).unwrap();
        assert!(corpo(&w, sid).distance(cv::do_mundo(centro, n.rumo, cv::leme(0))) < 1e-3);
    }

    /// A PLAYER ON DECK MOVES WITH THE SHIP: off the helm, standing still,
    /// the body keeps its deck place while the ship coasts.
    #[test]
    fn quem_esta_no_conves_anda_com_o_navio() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        anda(&mut w, sid, Vec2::new(1.0, 0.3), 2.0);
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        assert!(!conves(&w, sid).leme);
        anda(&mut w, sid, Vec2::ZERO, 0.1);
        let local0 = conves(&w, sid).local;
        let navio0 = w.pos_do_casco(sid).unwrap();
        anda(&mut w, sid, Vec2::ZERO, 0.4);
        let navio1 = w.pos_do_casco(sid).unwrap();
        assert!(
            navio1.distance(navio0) > 0.5,
            "the ship should coast: {navio0} → {navio1}"
        );
        let c = conves(&w, sid);
        assert!(c.local.distance(local0) < 1e-4, "the body slid on deck");
        let rumo = w.ecs.get::<&NavioEnt>(c.navio).unwrap().rumo;
        assert!(
            corpo(&w, sid).distance(cv::do_mundo(navio1, rumo, c.local)) < 1e-3,
            "the body is not where the deck is"
        );
    }

    /// THE RAILS ARE WALLS AND THE MASTS BLOCK, on every class: walking any
    /// way for seconds never takes the body off the deck.
    #[test]
    fn ninguem_sai_do_conves_andando() {
        for item in [
            shared::item_id::NAVIO_CHALUPA,
            shared::item_id::NAVIO_ESCUNA,
            shared::item_id::NAVIO_GALEAO,
            shared::item_id::NAVIO_NAU,
        ] {
            let (mut w, sid, _rx) = mundo();
            com_casco(&mut w, sid, item);
            w.step(shared::TICK_DT);
            w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
            let classe = nv::classe(item);
            for k in 0..8 {
                let a = k as f32 / 8.0 * std::f32::consts::TAU;
                anda(&mut w, sid, Vec2::new(a.cos(), a.sin()), 1.5);
                let c = conves(&w, sid);
                assert!(
                    cv::cabe(classe, c.local),
                    "class {classe}: off the deck at {}",
                    c.local
                );
                let rumo = w.ecs.get::<&NavioEnt>(c.navio).unwrap().rumo;
                let l = cv::para_local(w.pos_do_casco(sid).unwrap(), rumo, corpo(&w, sid));
                assert!(
                    l.x.abs() <= cv::meia_boca(classe) && l.y.abs() <= cv::meio_comp(classe),
                    "class {classe}: body off the hull {l}"
                );
            }
            let mastro = cv::mastros(classe).next().unwrap();
            let mut p = mastro - Vec2::new(0.0, 1.2);
            for _ in 0..60 {
                p = cv::mover(classe, p, Vec2::new(0.0, 0.05));
            }
            assert!(p.distance(mastro) >= cv::RAIO_DO_MASTRO + cv::RAIO_DO_CORPO - 1e-3);
        }
    }

    /// THE HELM: at it the stick steers the ship and the body stays at the
    /// wheel; off it the stick walks the body and the ship comes to a stop;
    /// it can only be taken near the wheel, and only by the captain.
    #[test]
    fn o_leme_pega_e_solta() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let antes = w.pos_do_casco(sid).unwrap();
        anda(&mut w, sid, Vec2::new(0.0, 1.0), 1.5);
        let c = conves(&w, sid);
        assert!(
            w.pos_do_casco(sid).unwrap().distance(antes) > 4.0,
            "the helm did not sail"
        );
        assert_eq!(c.local, cv::leme(0), "the helmsman left the wheel");
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        let local = conves(&w, sid).local;
        anda(&mut w, sid, Vec2::new(0.0, 1.0), 3.0);
        let c = conves(&w, sid);
        assert!(
            c.local.distance(local) > 1.0,
            "off the helm the stick should walk the body"
        );
        assert!(
            w.vel_do_casco(sid).length() < 0.05,
            "with no route the ship should lie still"
        );
        w.handle_navio(sid, PedidoNavio::Leme { pegar: true });
        let longe = conves(&w, sid).local.distance(cv::roda(0)) > cv::ALCANCE_DO_LEME;
        assert_eq!(conves(&w, sid).leme, !longe);
        w.sessions
            .get_mut(&sid)
            .unwrap()
            .conves
            .as_mut()
            .unwrap()
            .local = cv::leme(0);
        w.handle_navio(sid, PedidoNavio::Leme { pegar: true });
        assert!(conves(&w, sid).leme);
    }

    /// OFF THE HELM THE SHIP FOLLOWS THE ROUTE AND STOPS AT ITS END.
    #[test]
    fn fora_do_leme_o_navio_segue_a_rota_e_para() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let de = w.pos_do_casco(sid).unwrap();
        let para = (0..32)
            .map(|k| {
                let a = k as f32 / 32.0 * std::f32::consts::TAU;
                de + Vec2::new(a.cos(), a.sin()) * 40.0
            })
            .find(|p| super::super::navio::caminho_no_mar(de, *p).is_some_and(|r| r.len() <= 2))
            .expect("open water around the nest");
        w.handle_mover_para(sid, para);
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        anda(&mut w, sid, Vec2::ZERO, 12.0);
        let fim = w.pos_do_casco(sid).unwrap();
        assert!(
            fim.distance(para) < 4.0,
            "the ship stopped at {fim}, {} from its destination",
            fim.distance(para)
        );
        assert!(
            w.vel_do_casco(sid).length() < 0.2,
            "it did not stop: {}",
            w.vel_do_casco(sid)
        );
        assert!(!conves(&w, sid).leme);
    }

    /// REGRESSION (owner, 17/11/2026: "leaving the helm stops the ship"):
    /// with a course set, letting go of the wheel and WALKING the deck with
    /// the stick (input through the network handler, which used to clear the
    /// route on any stick) — and a `PararRota` from the land's auto — leave
    /// the ship sailing its route; it stops only at the end.
    #[test]
    fn sair_do_leme_e_andar_nao_para_o_navio() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        let de = w.pos_do_casco(sid).unwrap();
        let para = (0..32)
            .map(|k| {
                let a = k as f32 / 32.0 * std::f32::consts::TAU;
                de + Vec2::new(a.cos(), a.sin()) * 60.0
            })
            .find(|p| super::super::navio::caminho_no_mar(de, *p).is_some_and(|r| r.len() <= 2))
            .expect("open water around the nest");
        w.handle_mover_para(sid, para);
        // Under way at the helm first.
        for k in 0..30u32 {
            w.on_message(
                sid,
                ClientMessage::Input {
                    input: InputFrame {
                        seq: k,
                        tick: k,
                        move_dir: Vec2::ZERO,
                        aim: Vec2::ZERO,
                        buttons: 0,
                    },
                },
            );
            w.step(shared::TICK_DT);
        }
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        w.on_message(sid, ClientMessage::PararRota);
        let mut parado_no_meio = 0;
        let mut fim = de;
        for k in 30..(30 + 14 * 30u32) {
            // Walking about on deck the whole way.
            let a = k as f32 * 0.05;
            w.on_message(
                sid,
                ClientMessage::Input {
                    input: InputFrame {
                        seq: k,
                        tick: k,
                        move_dir: Vec2::new(a.cos(), a.sin()),
                        aim: Vec2::ZERO,
                        buttons: 0,
                    },
                },
            );
            w.step(shared::TICK_DT);
            fim = w.pos_do_casco(sid).unwrap();
            if fim.distance(para) > 6.0 && w.vel_do_casco(sid).length() < 0.5 && k > 60 {
                parado_no_meio += 1;
            }
        }
        assert!(!conves(&w, sid).leme);
        assert_eq!(
            parado_no_meio, 0,
            "the ship stopped before the end of its route"
        );
        assert!(
            fim.distance(para) < 4.0,
            "the ship ended {} from its destination",
            fim.distance(para)
        );
        assert!(
            w.vel_do_casco(sid).length() < 0.2,
            "it did not stop at the end"
        );
    }

    /// PETS STAY HOME: at sea no pet body exists for a player with one.
    #[test]
    fn no_mar_o_pet_fica_guardado() {
        let (mut w, sid, _rx) = mundo();
        let id = shared::item_id::pet_no_grau(shared::item_id::PET_BASE, 2);
        w.sessions.get_mut(&sid).unwrap().equipment.pet = Some(id);
        for _ in 0..5 {
            w.step(shared::TICK_DT);
        }
        assert!(conves(&w, sid).capitao == sid);
        assert_eq!(
            w.ecs.query::<&super::super::pets::PetTag>().iter().count(),
            0,
            "a pet walks on the water"
        );
        // Ashore (another zone), it comes back.
        w.zona = "ilha_inicial".into();
        w.step(shared::TICK_DT);
        assert_eq!(
            w.ecs.query::<&super::super::pets::PetTag>().iter().count(),
            1,
            "the pet did not come back on land"
        );
    }

    /// MELEE FROM THE RAIL HITS A SURFACED MOB.
    #[test]
    fn o_golpe_da_amurada_acerta_o_bicho() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        let c = conves(&w, sid);
        let hw = cv::meia_largura_andavel(0, 0.0).unwrap();
        w.sessions
            .get_mut(&sid)
            .unwrap()
            .conves
            .as_mut()
            .unwrap()
            .local = Vec2::new(hw, 0.0);
        w.por_no_conves(sid);
        let rumo = w.ecs.get::<&NavioEnt>(c.navio).unwrap().rumo;
        let centro = w.pos_do_casco(sid).unwrap();
        let onde = cv::do_mundo(centro, rumo, Vec2::new(cv::meia_boca(0) + 0.6, 0.0));
        w.place_enemy(onde, super::super::navio::TUBARAO, 0.0);
        let mut bicho = None;
        for (_, (n, t, h)) in w.ecs.query_mut::<(&NetId, &mut EnemyTag, &mut Health)>() {
            *h = Health {
                current: 5_000,
                max: 5_000,
            };
            t.dead = false;
            t.spawn_grace_until = 0.0;
            t.stunned_until = 1e9;
            bicho = Some(n.0);
        }
        let bicho = bicho.unwrap();
        w.sessions.get_mut(&sid).unwrap().target = Some(bicho);
        anda(&mut w, sid, Vec2::ZERO, 2.0);
        let vida = w
            .ecs
            .query::<(&NetId, &Health)>()
            .iter()
            .find(|(_, (n, _))| n.0 == bicho)
            .map(|(_, (_, h))| h.current)
            .unwrap();
        assert!(vida < 5_000, "the sword from the rail never landed");
        let (_, d) = w.navio_equipado(sid).unwrap();
        assert_eq!(d.casco, nv::casco_total(shared::item_id::NAVIO_CHALUPA, &d));
    }

    fn em_grupo(w: &mut GameWorld, a: SessionId, b: SessionId) {
        w.sessions.get_mut(&a).unwrap().party_id = Some(9);
        w.sessions.get_mut(&b).unwrap().party_id = Some(9);
    }

    /// CREW BOARD, WALK, AND COME ASHORE WITH THE CAPTAIN WHEN IT DOCKS.
    #[test]
    fn a_tripulacao_embarca_e_desce_no_cais() {
        let (mut w, sid, mut rx) = mundo();
        let cais = shared::mar::vista_da_zona("ilha_inicial")
            .unwrap()
            .fundeadouro();
        w.por_navio_em(sid, cais);
        let (b, mut rx_b) = marujo(&mut w, 47_471, 4_701, "Grumete", cais + Vec2::new(6.0, 0.0));
        w.step(shared::TICK_DT);
        let navio_a = conves(&w, sid).navio;
        let navio_b = conves(&w, b).navio;
        assert_ne!(navio_a, navio_b, "each sails out on their own ship");
        let eid_a = conves(&w, sid).navio_eid;
        let capitao = w.sessions[&sid].entity_id;
        w.handle_navio(b, PedidoNavio::Embarcar { capitao });
        assert_eq!(conves(&w, b).navio, navio_b, "boarded without a party");
        em_grupo(&mut w, sid, b);
        w.handle_navio(b, PedidoNavio::Embarcar { capitao });
        let c = conves(&w, b);
        assert_eq!((c.navio, c.capitao, c.navio_eid), (navio_a, sid, eid_a));
        assert!(!w.ecs.contains(navio_b), "the crew's own ship is stowed");
        anda(&mut w, b, Vec2::new(1.0, 0.0), 0.5);
        assert!(cv::cabe(0, conves(&w, b).local));
        w.handle_navio(b, PedidoNavio::Leme { pegar: true });
        assert!(!conves(&w, b).leme);
        w.handle_navio(sid, PedidoNavio::Atracar { ilha: 0 });
        assert_eq!(trocou(&mut rx).as_deref(), Some("ilha_inicial"));
        assert_eq!(
            trocou(&mut rx_b).as_deref(),
            Some("ilha_inicial"),
            "the crew stayed at sea"
        );
    }

    /// SINKING SENDS EVERYONE ABOARD TO THE DOCK — but only when the defeated
    /// wreck is actually given up (or its timer runs out).
    #[test]
    fn afundar_leva_todo_mundo_ao_cais() {
        let (mut w, sid, mut rx) = mundo();
        let (b, mut rx_b) = marujo(
            &mut w,
            47_472,
            4_702,
            "Grumete",
            shared::mar::ninhos()[0] + Vec2::new(5.0, 0.0),
        );
        w.step(shared::TICK_DT);
        em_grupo(&mut w, sid, b);
        let capitao = w.sessions[&sid].entity_id;
        w.handle_navio(b, PedidoNavio::Embarcar { capitao });
        assert_eq!(conves(&w, b).capitao, sid);
        w.dano_no_casco(sid, 100_000, None);
        assert!(
            !w.navio_equipado(sid).unwrap().1.avariado,
            "zero hull is a boardable wreck first"
        );
        assert!(
            trocou(&mut rx).is_none(),
            "the captain stays aboard the wreck"
        );
        w.handle_navio(sid, PedidoNavio::Afundar);
        assert!(w.navio_equipado(sid).unwrap().1.avariado);
        assert!(trocou(&mut rx).is_some(), "the captain goes ashore");
        assert!(trocou(&mut rx_b).is_some(), "the crew goes ashore");
    }

    /// HOSTILE BOARDING: a player in a PK mode can board a defeated stranger's
    /// wreck, keeps their own command while standing on it, and can claim the
    /// generated salvage once.
    #[test]
    fn abordagem_hostil_saqueia_o_destroc_uma_vez() {
        let (mut w, sid, _rx) = mundo();
        let longe = *shared::mar::ninhos()
            .iter()
            .find(|n| !shared::mar::aguas_pacificas(**n) && !shared::mar::sem_lei(**n))
            .expect("a nest in PvP waters");
        let (b, mut rx_b) = marujo(&mut w, 47_472, 4_702, "Pirata", longe + Vec2::new(5.0, 0.0));
        w.step(shared::TICK_DT);
        w.por_navio_em(sid, longe);
        w.por_navio_em(b, longe + Vec2::new(5.0, 0.0));
        let navio_do_pirata = conves(&w, b).navio;
        let navio_do_marujo = conves(&w, sid).navio;
        w.dano_no_casco(sid, 100_000, None);
        w.sessions.get_mut(&b).unwrap().pk_modo = shared::pk::LIVRE;
        let capitao = w.sessions[&sid].entity_id;
        w.handle_navio(b, PedidoNavio::Embarcar { capitao });
        let c = conves(&w, b);
        let avisos: Vec<String> = std::iter::from_fn(|| rx_b.try_recv().ok())
            .filter_map(|m| match m {
                ServerMessage::Chat { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            c.navio, navio_do_marujo,
            "the pirate is on the wreck: {avisos:?}"
        );
        assert!(c.hostil, "but not as crew");
        assert_eq!(w.capitao_de(b), b, "a boarder keeps their own command");
        assert!(w.tripulacao_de(sid).is_empty(), "boarders are not crew");
        assert!(
            w.ecs.contains(navio_do_pirata),
            "the pirate's own ship must remain at sea while they board"
        );
        w.tick_mar();
        assert!(
            w.ecs
                .get::<&NavioEnt>(navio_do_pirata)
                .unwrap()
                .autonomo_desde
                > 0.0,
            "the empty hull did not enter automatic command"
        );

        let ouro_antes = w.sessions[&b].gold;
        w.handle_navio(b, PedidoNavio::Saquear);
        assert!(w.sessions[&b].saqueando_navio.is_some());
        w.sim_time_s += nv::SAQUE_NAVAL_S + 0.1;
        w.tick_mar();
        assert!(w.sessions[&b].gold > ouro_antes);
        assert!(
            crate::craft::tem(&w.sessions[&b].inventory, shared::item_id::NAVAL_TOKEN)
                >= nv::SAQUE_TOKEN_MIN
        );
        assert!(w.ecs.get::<&NavioEnt>(navio_do_marujo).unwrap().saqueado);
        w.handle_navio(b, PedidoNavio::Saquear);
        assert!(
            w.sessions[&b].saqueando_navio.is_none(),
            "a claimed wreck cannot be looted again"
        );
        let meu_navio_eid = w.ecs.get::<&NetId>(navio_do_pirata).unwrap().0;
        let perto = w.ecs.get::<&Position>(navio_do_marujo).unwrap().0 + Vec2::new(3.0, 0.0);
        w.ecs.get::<&mut Position>(navio_do_pirata).unwrap().0 = perto;
        w.handle_navio(
            b,
            PedidoNavio::Embarcar {
                capitao: meu_navio_eid,
            },
        );
        assert_eq!(conves(&w, b).navio, navio_do_pirata);
        assert_eq!(
            w.ecs
                .get::<&NavioEnt>(navio_do_pirata)
                .unwrap()
                .autonomo_desde,
            0.0,
            "taking the helm did not stop automatic command"
        );
    }

    /// A disconnected captain gets a two-minute grace while the hull returns
    /// automatically; only after that is the crew put ashore.
    #[test]
    fn sem_o_capitao_a_tripulacao_vai_ao_cais() {
        let (mut w, sid, _rx) = mundo();
        let (b, mut rx_b) = marujo(
            &mut w,
            47_473,
            4_703,
            "Grumete",
            shared::mar::ninhos()[0] + Vec2::new(5.0, 0.0),
        );
        w.step(shared::TICK_DT);
        em_grupo(&mut w, sid, b);
        let capitao = w.sessions[&sid].entity_id;
        w.handle_navio(b, PedidoNavio::Embarcar { capitao });
        w.sessions.get_mut(&sid).unwrap().logged_in = false;
        w.step(shared::TICK_DT);
        assert!(
            trocou(&mut rx_b).is_none(),
            "the reconnect grace was skipped"
        );
        w.sim_time_s += nv::AUTONOMIA_NAVAL_S + 0.1;
        w.step(shared::TICK_DT);
        assert!(
            trocou(&mut rx_b).is_some(),
            "the crew was left at sea without a ship"
        );
    }

    /// RECONNECT: a character saved at sea comes back on its own deck.
    #[test]
    fn ao_reconectar_volta_ao_conves() {
        let (mut w, sid, _rx) = mundo();
        w.step(shared::TICK_DT);
        anda(&mut w, sid, Vec2::new(0.0, 1.0), 1.0);
        let salvo = corpo(&w, sid);
        let (mut w2, sid2, _rx2) = mundo();
        w2.por_navio_em(sid2, salvo);
        w2.step(shared::TICK_DT);
        let c = conves(&w2, sid2);
        assert!(c.leme && c.capitao == sid2);
        let p = w2.pos_do_casco(sid2).unwrap();
        assert!(p.distance(salvo) < 3.0);
        assert!(shared::mar::navegavel(p.x, p.y));
    }

    /// THE WIRE: a body on deck sends its STEP's velocity, never the ship's
    /// added (the i8 holds), and the deck rows go out only when they change.
    #[test]
    fn o_orcamento_do_fio_aguenta() {
        let (mut w, sid, mut rx) = mundo();
        com_casco(&mut w, sid, shared::item_id::NAVIO_NAU);
        w.step(shared::TICK_DT);
        anda(&mut w, sid, Vec2::new(0.0, 1.0), 4.0);
        w.handle_navio(sid, PedidoNavio::Leme { pegar: false });
        while rx.try_recv().is_ok() {}
        let e = w.sessions[&sid].entity.unwrap();
        for k in 0..30 {
            w.sessions.get_mut(&sid).unwrap().pending_input = Some(InputFrame {
                seq: k,
                tick: k,
                move_dir: Vec2::new(0.0, -1.0),
                aim: Vec2::ZERO,
                buttons: buttons::SPRINT,
            });
            w.step(shared::TICK_DT);
            let v = w.ecs.get::<&Velocity>(e).unwrap().0;
            assert!(
                v.length() <= nv::TETO_DO_FIO,
                "the body's wire velocity {v} passes the i8"
            );
        }
        let mut linhas = 0;
        while let Ok(m) = rx.try_recv() {
            if let ServerMessage::Conves { lista } = m {
                linhas += lista.len();
            }
        }
        assert!(
            linhas > 0 && linhas <= 30,
            "deck rows: {linhas} in 30 ticks for one walker"
        );
        anda(&mut w, sid, Vec2::ZERO, 0.3);
        while rx.try_recv().is_ok() {}
        anda(&mut w, sid, Vec2::ZERO, 0.5);
        let mut parado = 0;
        while let Ok(m) = rx.try_recv() {
            if let ServerMessage::Conves { lista } = m {
                parado += lista.len();
            }
        }
        assert_eq!(parado, 0, "a still deck keeps sending rows");
    }
}
