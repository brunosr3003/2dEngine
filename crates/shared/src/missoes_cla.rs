//! CLAN QUESTS (owner, 28/11/2026): "in the clan, a menu of clan quests:
//! after creating a clan, conquer an islet and everything else the clan
//! involves".
//!
//! A line of milestones that walks a new clan through what the clan system
//! has — the flag, the crew, the islet, its village, walls and guards, the
//! bank, a war, a fort on a main island. Each one is ONE goal of the clan as
//! a whole, read from the clan's real state on the server (`Fatos`): nothing
//! is counted twice and nobody has to "turn it in" at an NPC.
//!
//! The reward is GOLD IN THE CLAN BANK, claimed by the leader or an officer,
//! once per clan. The bank's gold cannot be withdrawn (it pays the islet's
//! upkeep and upgrades), so dissolving a clan and founding another to claim
//! again gives nobody anything to take home.

use serde::{Deserialize, Serialize};

/// One clan quest, as the clan panel shows it.
#[derive(Debug, Clone, Copy)]
pub struct DefMissaoCla {
    pub id: u8,
    pub titulo: &'static str,
    /// What to do, and where — the clan panel's only explanation.
    pub como: &'static str,
    /// Gold paid into the clan bank.
    pub ouro: u64,
    pub meta: Meta,
}

/// What a quest asks of the clan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meta {
    /// The clan exists.
    Fundar,
    /// A flag picked (or an image approved).
    Bandeira,
    /// At least this many members.
    Membros(u32),
    /// Holds an islet.
    Ilhota,
    /// Islet track `trilha` (`territorio::trilha`) at least `nivel`.
    Trilha { trilha: usize, nivel: u8 },
    /// At least this much gold in the clan bank.
    Ouro(u64),
    /// Won at least this many territory wars.
    Vitorias(u32),
    /// Holds a fort on a main island.
    Forte,
}

/// The clan's state the quests read (filled by the server).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fatos {
    pub membros: u32,
    pub bandeira: bool,
    pub ilhota: bool,
    /// The islet's track levels (`territorio::trilha`), empty without one.
    pub niveis: Vec<u8>,
    pub ouro: u64,
    pub vitorias: u32,
    pub forte: bool,
}

/// A quest's progress for the clan panel. Appended to `social::Cla`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MissaoCla {
    pub id: u8,
    pub feito: u64,
    pub alvo: u64,
    /// Already claimed by this clan.
    pub resgatada: bool,
}

impl MissaoCla {
    pub fn pronta(&self) -> bool {
        self.feito >= self.alvo
    }
}

use crate::territorio::trilha;

/// The line, in the order a new clan meets it.
pub const MISSOES: &[DefMissaoCla] = &[
    DefMissaoCla {
        id: 1,
        titulo: "Found the clan",
        como: "Done: you have a clan. Every clan quest pays gold into the clan bank, which pays the islet's upkeep.",
        ouro: 20_000,
        meta: Meta::Fundar,
    },
    DefMissaoCla {
        id: 2,
        titulo: "Raise the banner",
        como: "Pick the clan's flag in Clan › Manage (or upload your own image).",
        ouro: 20_000,
        meta: Meta::Bandeira,
    },
    DefMissaoCla {
        id: 3,
        titulo: "A crew of five",
        como: "Have 5 members: invite players from the Friends list or by name in Clan › Manage.",
        ouro: 50_000,
        meta: Meta::Membros(5),
    },
    DefMissaoCla {
        id: 4,
        titulo: "Plant the flag",
        como: "Hold an islet: sail to a free islet in the open sea (flag on the map), go ashore and claim it at its heart.",
        ouro: 100_000,
        meta: Meta::Ilhota,
    },
    DefMissaoCla {
        id: 5,
        titulo: "From camp to village",
        como: "Upgrade the islet's settlement to Village with the Governor.",
        ouro: 50_000,
        meta: Meta::Trilha { trilha: trilha::VILA, nivel: 2 },
    },
    DefMissaoCla {
        id: 6,
        titulo: "Walls up",
        como: "Build the islet's walls (level 1) with the Governor.",
        ouro: 50_000,
        meta: Meta::Trilha { trilha: trilha::MUROS, nivel: 1 },
    },
    DefMissaoCla {
        id: 7,
        titulo: "Guards on duty",
        como: "Hire the islet's defenders (level 1) with the Governor.",
        ouro: 50_000,
        meta: Meta::Trilha { trilha: trilha::DEFENSORES, nivel: 1 },
    },
    DefMissaoCla {
        id: 8,
        titulo: "Fill the coffers",
        como: "Have 200,000 gold in the clan bank: deposit at the Governor, and the islet's tax adds more.",
        ouro: 30_000,
        meta: Meta::Ouro(200_000),
    },
    DefMissaoCla {
        id: 9,
        titulo: "A crew of ten",
        como: "Have 10 members in the clan.",
        ouro: 100_000,
        meta: Meta::Membros(10),
    },
    DefMissaoCla {
        id: 10,
        titulo: "Hold the line",
        como: "Win a territory war, attacking or defending.",
        ouro: 200_000,
        meta: Meta::Vitorias(1),
    },
    DefMissaoCla {
        id: 11,
        titulo: "A fort on the mainland",
        como: "Hold a clan fort on one of the main islands: claim it at its heart, like an islet.",
        ouro: 300_000,
        meta: Meta::Forte,
    },
];

pub fn def(id: u8) -> Option<&'static DefMissaoCla> {
    MISSOES.iter().find(|d| d.id == id)
}

/// (done, goal) of `d` for a clan in state `f`.
pub fn progresso(d: &DefMissaoCla, f: &Fatos) -> (u64, u64) {
    let sim = |b: bool| (b as u64, 1);
    match d.meta {
        Meta::Fundar => (1, 1),
        Meta::Bandeira => sim(f.bandeira),
        Meta::Membros(n) => ((f.membros as u64).min(n as u64), n as u64),
        Meta::Ilhota => sim(f.ilhota),
        Meta::Trilha { trilha, nivel } => (
            (f.niveis.get(trilha).copied().unwrap_or(0).min(nivel)) as u64,
            nivel as u64,
        ),
        Meta::Ouro(n) => (f.ouro.min(n), n),
        Meta::Vitorias(n) => ((f.vitorias as u64).min(n as u64), n as u64),
        Meta::Forte => sim(f.forte),
    }
}

/// The whole line for the clan panel.
pub fn quadro(f: &Fatos, resgatadas: &[u8]) -> Vec<MissaoCla> {
    MISSOES
        .iter()
        .map(|d| {
            let (feito, alvo) = progresso(d, f);
            MissaoCla {
                id: d.id,
                feito,
                alvo,
                resgatada: resgatadas.contains(&d.id),
            }
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ids_unicos_e_cada_uma_paga() {
        for (i, a) in MISSOES.iter().enumerate() {
            assert!(a.ouro > 0, "{} pays nothing", a.titulo);
            assert!(!a.como.is_empty());
            for b in &MISSOES[i + 1..] {
                assert_ne!(a.id, b.id, "repeated id");
            }
        }
    }

    #[test]
    fn um_cla_novo_so_tem_a_primeira_pronta() {
        let f = Fatos {
            membros: 1,
            ..Default::default()
        };
        let q = quadro(&f, &[]);
        assert!(q[0].pronta());
        assert!(q[1..].iter().all(|m| !m.pronta()), "{q:?}");
    }

    #[test]
    fn a_ilhota_e_as_trilhas_contam_e_o_resgate_fica_marcado() {
        let mut niveis = vec![0u8; crate::territorio::N_TRILHAS];
        niveis[trilha::VILA] = 2;
        niveis[trilha::MUROS] = 3;
        let f = Fatos {
            membros: 6,
            bandeira: true,
            ilhota: true,
            niveis,
            ouro: 250_000,
            vitorias: 0,
            forte: false,
        };
        let q = quadro(&f, &[1, 4]);
        let por = |id: u8| q.iter().find(|m| m.id == id).unwrap().clone();
        for id in [1, 2, 3, 4, 5, 6, 8] {
            assert!(por(id).pronta(), "{id} should be ready: {:?}", por(id));
        }
        for id in [7, 9, 10, 11] {
            assert!(!por(id).pronta(), "{id} should not be ready");
        }
        assert_eq!(por(9).feito, 6, "members count up to the goal");
        assert_eq!(por(6).feito, 1, "a track never shows more than its goal");
        assert!(por(1).resgatada && por(4).resgatada && !por(2).resgatada);
    }
}
