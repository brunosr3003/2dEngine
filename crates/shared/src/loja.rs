//! Loja de cash e montarias (docs/LOJA.md, docs/MONTARIAS.md).
//!
//! Fonte UNICA do catalogo: pacotes de TP (dinheiro de verdade), montarias,
//! skins e consumiveis (TP). O servidor valida tudo por aqui; o cliente so'
//! desenha.

use serde::{Deserialize, Serialize};

/// Velocidade de movimento montado, sobre a do personagem a pe'. E' o piso: a
/// montaria CINZA vale isto, e a cor sobe daí (`montarias::velocidade`).
/// Antes era a mesma pra toda montaria.
/// O piso de quem esta' montado sem montaria equipada (nao deveria existir).
/// Acompanha o grau 1 — ver `montarias::velocidade`, que explica por que o
/// numero tem que bater o sprint.
pub const VEL_MONTADO: f32 = 1.8;
/// Quanto demora pra montar (cancela com golpe, skill ou dano).
pub const MONTAR_S: f32 = 1.0;
/// Sem atacar nem apanhar por isto antes de poder montar.
pub const SEM_COMBATE_PRA_MONTAR_S: f32 = 3.0;
pub const FIRMEZA_MAX: f32 = 100.0;
pub const QUEDA_MONTARIA_MS: u64 = 5_000;

pub fn perda_de_firmeza(dano: i32, hp_max: i32) -> f32 {
    if dano <= 0 {
        return 0.0;
    }
    (100.0 * dano as f32 / hp_max.max(1) as f32).max(15.0)
}

#[cfg(test)]
mod testes_firmeza {
    use super::*;
    #[test]
    fn firmeza_depende_do_dano_real_e_golpes_pequenos_tambem_derrubam() {
        assert_eq!(perda_de_firmeza(0, 100), 0.0);
        assert_eq!(perda_de_firmeza(1, 1000), 15.0);
        assert_eq!(perda_de_firmeza(300, 1000), 30.0);
        let mut firmeza = FIRMEZA_MAX;
        for _ in 0..7 {
            firmeza = (firmeza - perda_de_firmeza(1, 1000)).max(0.0);
        }
        assert_eq!(firmeza, 0.0);
    }
}
/// Velocidade de andar. Montado vale o multiplicador da MONTARIA — que sai da
/// cor dela (`montarias::velocidade`) — multiplicado pelo sprint, inclusive
/// durante ataques montados. `montado` = `None` quando esta' a pe'.
pub fn velocidade_de_andar(base: f32, montado: Option<f32>, sprint_mult: f32) -> f32 {
    // Os dois MULTIPLICAM. Antes a montaria SUBSTITUIA o sprint: montado, o
    // botao de correr nao fazia nada, e a montaria de grau 1 (1,80) mal batia
    // o sprint a pe' (1,65). O dono decidiu o contrario — "pode sim ter
    // sprint montado" —, entao esporear e' mais rapido que correr a pe',
    // gastando o mesmo folego.
    base * montado.unwrap_or(1.0) * sprint_mult
}

/// O multiplicador da montaria equipada, pra quem esta' montado. `None` = a
/// pe'. Montado sem montaria equipada nao existe, mas se acontecer o piso
/// vale, em vez de virar velocidade de tartaruga.
pub fn mult_de_montaria(montado: bool, equipada: Option<u16>) -> Option<f32> {
    if !montado {
        return None;
    }
    Some(
        equipada
            .and_then(crate::montarias::de_item)
            .map_or(VEL_MONTADO, |(_, grau)| crate::montarias::velocidade(grau)),
    )
}

pub fn mult_de_montaria_evoluida(
    montado: bool,
    equipada: Option<u16>,
    inst: Option<&crate::items::ItemInstance>,
) -> Option<f32> {
    if !montado {
        return None;
    }
    Some(
        equipada
            .and_then(crate::montarias::de_item)
            .map_or(VEL_MONTADO, |(_, grau)| {
                crate::montarias::velocidade_da_instancia(grau, inst)
            }),
    )
}

/// O instante da ultima luta (golpe, skill ou pancada) desmonta quem montou
/// antes dele. `desde` = quando montou (ou comecou a subir).
pub fn luta_desmonta(ultima_luta: f32, desde: f32) -> bool {
    ultima_luta > 0.0 && ultima_luta >= desde
}

/// Pode comecar a montar depois de `ultima_luta`, agora?
pub fn pode_montar_apos_luta(ultima_luta: f32, agora: f32) -> bool {
    ultima_luta <= 0.0 || agora - ultima_luta >= SEM_COMBATE_PRA_MONTAR_S
}

/// Pedido de loja com id maior que isto e' recusado (cabe no banco).
pub const PEDIDO_ID_MAX: usize = 64;

/// Pacote de TP vendido por dinheiro de verdade (centavos de real).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacoteTp {
    pub id: u16,
    pub nome: &'static str,
    pub tp: u64,
    /// TP a mais, ja' somada em `total`.
    pub bonus: u64,
    pub centavos: u32,
}

impl PacoteTp {
    pub fn total(&self) -> u64 {
        self.tp + self.bonus
    }
}

/// Valores iniciais ⚠️ (docs/LOJA.md).
pub const PACOTES: [PacoteTp; 4] = [
    PacoteTp {
        id: 1,
        nome: "Handful of TP",
        tp: 100,
        bonus: 0,
        centavos: 490,
    },
    PacoteTp {
        id: 2,
        nome: "TP pouch",
        tp: 500,
        bonus: 50,
        centavos: 2490,
    },
    PacoteTp {
        id: 3,
        nome: "TP Chest",
        tp: 1000,
        bonus: 200,
        centavos: 4990,
    },
    PacoteTp {
        id: 4,
        nome: "TP Hoard",
        tp: 2000,
        bonus: 600,
        centavos: 9990,
    },
];

/// Consumivel repetivel que entrega uma das quatro chaves de craft. A cor e'
/// rolada ao abrir; as probabilidades somam 100%.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BauCraft {
    pub id: u16,
    pub nome: &'static str,
    pub preco_tp: u64,
    pub descricao: &'static str,
    /// Cinza, verde, azul e roxa, em pontos percentuais.
    pub chances_cor: [u8; 4],
}

pub const BAUS_CRAFT: [BauCraft; 1] = [BauCraft {
    id: 1,
    nome: "Summoning Scroll: Keys",
    preco_tp: 120,
    descricao: "Abra na bolsa para invocar 1 chave aleatória de craft.",
    chances_cor: [55, 28, 12, 5],
}];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PergaminhoMontaria {
    pub id: u16,
    pub nome: &'static str,
    pub preco_tp: u64,
}

pub const PERGAMINHOS_MONTARIA: [PergaminhoMontaria; 1] = [PergaminhoMontaria {
    id: 1,
    nome: "Summoning Scroll: Mount",
    preco_tp: 500,
}];

/// Plain items sold for TP (`Produto::Item`), delivered to the bag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemDaLoja {
    pub id: u16,
    pub item_id: u16,
    pub nome: &'static str,
    pub descricao: &'static str,
    pub preco_tp: u64,
}

pub const ITENS_DA_LOJA: [ItemDaLoja; 9] = [
    ItemDaLoja {
        id: 1,
        item_id: crate::item_id::AMULETO_DE_PROTECAO,
        nome: "Ward Charm",
        descricao: "Refining to +6 or +7, a failure spends the charm and the piece survives.",
        preco_tp: 150,
    },
    // SHIP COSMETICS (docs/NAVEGACAO.md, naval phase 2): used from the bag,
    // they dress the ship in the Ship slot. Also stocked by the Naval
    // Quartermaster for Naval Tokens.
    navio_cosmetico(2, 0),
    navio_cosmetico(3, 1),
    navio_cosmetico(4, 2),
    navio_cosmetico(5, 3),
    navio_cosmetico(6, 4),
    figura_de_proa(7, 0),
    figura_de_proa(8, 1),
    figura_de_proa(9, 2),
];

const fn navio_cosmetico(id: u16, i: usize) -> ItemDaLoja {
    let v = crate::navio::VELAS[i];
    ItemDaLoja {
        id,
        item_id: v.item,
        nome: v.nome,
        descricao: "Sail colour for your ship. Use it from the bag on the ship in the Ship slot.",
        preco_tp: v.preco_tp,
    }
}

const fn figura_de_proa(id: u16, i: usize) -> ItemDaLoja {
    let f = crate::navio::FIGURAS[i];
    ItemDaLoja {
        id,
        item_id: f.0,
        nome: f.1,
        descricao:
            "A figurehead for your ship's bow. Use it from the bag on the ship in the Ship slot.",
        preco_tp: f.2,
    }
}

/// The TP shop's ship cosmetics (sails and figureheads).
pub fn cosmeticos_de_navio() -> impl Iterator<Item = &'static ItemDaLoja> {
    ITENS_DA_LOJA
        .iter()
        .filter(|x| crate::navio::cosmetico(x.item_id).is_some())
}

pub fn item_da_loja(id: u16) -> Option<&'static ItemDaLoja> {
    ITENS_DA_LOJA.iter().find(|x| x.id == id)
}

pub fn pergaminho_montaria(id: u16) -> Option<&'static PergaminhoMontaria> {
    PERGAMINHOS_MONTARIA.iter().find(|p| p.id == id)
}

/// Sorteia o ITEM de montaria (especie + cor). A montaria virou item de
/// bolsa como o pet, entao o pergaminho entrega um id, nao uma posse.
pub fn rolar_montaria(id: u16, r_especie: f32, r_grau: f32) -> Option<u16> {
    pergaminho_montaria(id)?;
    let (base, grau) = crate::montarias::rolar(r_especie, r_grau);
    Some(crate::item_id::montaria_no_grau(base, grau))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PergaminhoTomo {
    pub id: u16,
    pub nome: &'static str,
    pub preco_tp: u64,
    /// Verde, Roxo e Lendário, em pontos percentuais.
    pub chances: [u8; 3],
}

pub const PERGAMINHOS_TOMO: [PergaminhoTomo; 1] = [PergaminhoTomo {
    id: 1,
    nome: "Summoning Scroll: Tomes",
    preco_tp: 150,
    chances: [75, 20, 5],
}];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PergaminhoPet {
    pub id: u16,
    pub nome: &'static str,
    pub preco_tp: u64,
}

/// O pergaminho de pet (docs/PETS.md). O grau e a especie sao sorteados ao
/// ABRIR, por `pets::rolar` — a compra so' entrega o pergaminho na bolsa.
pub const PERGAMINHOS_PET: [PergaminhoPet; 1] = [PergaminhoPet {
    id: 1,
    nome: "Summoning Scroll: Pet",
    preco_tp: 250,
}];

/// Consumivel de PET vendido por TP (docs/PETS.md): Ração, Removedor e as
/// cinco skills. Todos entregues na bolsa e NEGOCIAVEIS — quem farma compra
/// no mercado por gold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemDePet {
    pub id: u16,
    pub item_id: u16,
    pub nome: &'static str,
    pub descricao: &'static str,
    pub preco_tp: u64,
}

/// Racao, removedor e pedra. As skills entram depois, do catalogo de `pets`.
const FIXOS: [ItemDePet; 3] = [
    ItemDePet {
        id: 1,
        item_id: crate::item_id::RACAO_DE_PET,
        nome: "Pet Feed",
        descricao: "Alimenta o pet por 2 h. Com fome ele não ganha experiência.",
        preco_tp: 30,
    },
    ItemDePet {
        id: 2,
        item_id: crate::item_id::REMOVEDOR_DE_SKILL_PET,
        nome: "Skill Remover",
        descricao: "Tira todas as skills do pet e devolve os slots.",
        preco_tp: 200,
    },
    ItemDePet {
        id: 3,
        item_id: crate::item_id::PEDRA_DE_AFINIDADE,
        nome: "Affinity Stone",
        descricao: "Sorteia de novo os atributos do pet ou da montaria equipada.",
        preco_tp: 250,
    },
];

/// A lista inteira: os dois fixos e uma linha por skill, com id seguindo.
pub fn itens_de_pet() -> Vec<ItemDePet> {
    let mut v = FIXOS.to_vec();
    for (i, sk) in crate::pets::todas_as_skills().iter().enumerate() {
        // The SPD skill is retired; skipping it keeps every other id.
        if sk.item_id == crate::item_id::SKILL_PET_ATRIBUTO[crate::stat_idx::SPD] {
            continue;
        }
        v.push(ItemDePet {
            id: FIXOS.len() as u16 + 1 + i as u16,
            item_id: sk.item_id,
            nome: sk.nome,
            descricao: sk.descricao,
            preco_tp: sk.preco_tp,
        });
    }
    v
}

pub fn item_de_pet(id: u16) -> Option<ItemDePet> {
    itens_de_pet().into_iter().find(|x| x.id == id)
}

pub fn pergaminho_pet(id: u16) -> Option<&'static PergaminhoPet> {
    PERGAMINHOS_PET.iter().find(|p| p.id == id)
}

pub fn pergaminho_tomo(id: u16) -> Option<&'static PergaminhoTomo> {
    PERGAMINHOS_TOMO.iter().find(|p| p.id == id)
}

/// Sorteia a habilidade (1..=12) e o grau do tomo. O estoque resultante
/// continua sendo do personagem e da habilidade, não um item da bolsa.
pub fn rolar_tomo(id: u16, r_skill: f32, r_grau: f32) -> Option<(u32, crate::skills::GrauTomo)> {
    let p = pergaminho_tomo(id)?;
    let skill_id = ((r_skill.clamp(0.0, 0.999_999) * crate::skills::SKILL_COUNT as f32) as u32) + 1;
    let alvo = (r_grau.clamp(0.0, 0.999_999) * 100.0) as u16;
    let mut soma = 0u16;
    for (i, chance) in p.chances.iter().enumerate() {
        soma += *chance as u16;
        if alvo < soma {
            return Some((skill_id, crate::skills::GrauTomo::TODOS[i]));
        }
    }
    Some((skill_id, crate::skills::GrauTomo::Lendario))
}

/// Quantos prêmios a abertura entrega. Dez pagos recebem um bônus; qualquer
/// outro lote é recusado para o cliente não inventar multiplicadores.
pub const fn premios_da_abertura(pagos: u8) -> Option<usize> {
    match pagos {
        1 => Some(1),
        10 => Some(11),
        _ => None,
    }
}

/// Moeda do jogo comprada com TP: entregue na hora no personagem (o ouro no
/// saldo; cobre e darksteel na carteira). Repetivel. Valores iniciais ⚠️
/// (docs/LOJA.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacoteMoeda {
    pub id: u16,
    pub nome: &'static str,
    /// `item_id::GOLD`, `COPPER` ou `DARKSTEEL`.
    pub item_id: u16,
    pub qtd: u32,
    pub preco_tp: u64,
}

pub const MOEDAS: [PacoteMoeda; 3] = [
    PacoteMoeda {
        id: 1,
        nome: "Sack of Gold",
        item_id: crate::item_id::GOLD,
        qtd: 10_000,
        preco_tp: 50,
    },
    PacoteMoeda {
        id: 2,
        nome: "Sack of Copper",
        item_id: crate::item_id::COPPER,
        qtd: 20_000,
        preco_tp: 40,
    },
    PacoteMoeda {
        id: 3,
        nome: "Darksteel Bars",
        item_id: crate::item_id::DARKSTEEL,
        qtd: 2_000,
        preco_tp: 60,
    },
];

pub fn moeda(id: u16) -> Option<&'static PacoteMoeda> {
    MOEDAS.iter().find(|m| m.id == id)
}

/// Energia comprada com TP. Nao e' item de bolsa: cai direto no saldo de
/// evolucao do personagem, o mesmo que paga tier de habilidade e ponto de
/// atributo. Repetivel. Valores iniciais ⚠️ (docs/LOJA.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacoteEnergia {
    pub id: u16,
    pub nome: &'static str,
    pub qtd: u64,
    pub preco_tp: u64,
}

impl PacoteEnergia {
    /// TP por 1.000 de Energia — e' assim que o pacote maior se justifica.
    pub fn tp_por_mil(&self) -> f32 {
        if self.qtd == 0 {
            return 0.0;
        }
        self.preco_tp as f32 * 1_000.0 / self.qtd as f32
    }
}

pub const ENERGIAS: [PacoteEnergia; 3] = [
    PacoteEnergia {
        id: 1,
        nome: "Energy Spark",
        qtd: 2_000,
        preco_tp: 40,
    },
    PacoteEnergia {
        id: 2,
        nome: "Energy Crystal",
        qtd: 12_000,
        preco_tp: 200,
    },
    PacoteEnergia {
        id: 3,
        nome: "Energy Core",
        qtd: 70_000,
        preco_tp: 1_000,
    },
];

/// Um lote de passes da Ilha Mágica, comprável com TP.
///
/// O dono: "tem que ter como comprar ticket de entrada de Ilha Mágica na loja
/// de cash, que vai poder usar quando quiser, somando as entradas grátis; no
/// caso será um item mesmo".
///
/// ITEM DE BOLSA, e não saldo: o passe já existe como item
/// (`item_id::PASSE_MAGICO`) e a entrada já o conta da bolsa
/// (`world::passes_de`). Inventar um saldo paralelo criaria duas contagens
/// para a mesma coisa — e a que o jogador vê é a da bolsa.
///
/// A SOMA COM AS GRÁTIS JÁ EXISTE e não precisou de nada: `entrar_na_magica`
/// gasta a cota do dia antes do item, e o painel mostra `grátis + passes`.
/// Ver `a_entrada_de_graca_sai_antes_do_passe`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacotePasse {
    pub id: u16,
    pub nome: &'static str,
    /// Quantos passes o lote entrega na bolsa.
    pub qtd: u32,
    pub preco_tp: u64,
}

impl PacotePasse {
    /// TP por passe — é assim que o lote maior se justifica.
    pub fn tp_por_passe(&self) -> f32 {
        self.preco_tp as f32 / self.qtd.max(1) as f32
    }
}

/// Preços iniciais ⚠️ — calibrados contra o que já existe na loja (tomo 150,
/// pet 250, montaria 500). Cada passe são 30 minutos de bônus em dobro, e
/// ainda há 3 grátis por dia: caro demais e ninguém compra, barato demais e a
/// cota de graça perde o sentido.
pub const PASSES: [PacotePasse; 3] = [
    PacotePasse {
        id: 1,
        nome: "Magic Island Pass",
        qtd: 1,
        preco_tp: 50,
    },
    PacotePasse {
        id: 2,
        nome: "Handful of Passes",
        qtd: 5,
        preco_tp: 225,
    },
    PacotePasse {
        id: 3,
        nome: "Pouch of Passes",
        qtd: 12,
        preco_tp: 500,
    },
];

pub fn passe(id: u16) -> Option<&'static PacotePasse> {
    PASSES.iter().find(|p| p.id == id)
}

pub fn energia(id: u16) -> Option<&'static PacoteEnergia> {
    ENERGIAS.iter().find(|e| e.id == id)
}

pub fn pacote(id: u16) -> Option<&'static PacoteTp> {
    PACOTES.iter().find(|p| p.id == id)
}

/// The odds of a summoning scroll, shown before it is bought (Apple's
/// guideline 3.1.1 and Google Play's policy for randomized items): the same
/// tables the server draws from. `None` for anything that is not random.
pub fn chances_texto(pr: Produto) -> Option<String> {
    let v: Vec<u8> = match pr {
        Produto::BauCraft(id) => bau_craft(id)?.chances_cor.to_vec(),
        Produto::PergaminhoTomo(id) => PERGAMINHOS_TOMO.iter().find(|p| p.id == id)?.chances.to_vec(),
        Produto::PergaminhoMontaria(id) => {
            pergaminho_montaria(id)?;
            crate::montarias::CHANCES_DO_PERGAMINHO.to_vec()
        }
        Produto::PergaminhoPet(id) => {
            PERGAMINHOS_PET.iter().find(|p| p.id == id)?;
            crate::pets::CHANCES_DO_PERGAMINHO.to_vec()
        }
        _ => return None,
    };
    let partes: Vec<String> = v.iter().enumerate().map(|(i, c)| format!("T{} {c}%", i + 1)).collect();
    Some(format!("Odds: {}", partes.join(" · ")))
}

pub fn bau_craft(id: u16) -> Option<&'static BauCraft> {
    BAUS_CRAFT.iter().find(|b| b.id == id)
}

/// Rola o conteudo do bau com dois valores em [0, 1): um para a cor e outro
/// para a familia (Escama, Garra, Chifre ou Couro).
pub fn rolar_bau_craft(id: u16, r_cor: f32, r_tipo: f32) -> Option<(u16, u8)> {
    let b = bau_craft(id)?;
    let alvo = (r_cor.clamp(0.0, 0.999_999) * 100.0) as u16;
    let mut soma = 0u16;
    let mut cor = 4u8;
    for (i, chance) in b.chances_cor.iter().enumerate() {
        soma += *chance as u16;
        if alvo < soma {
            cor = i as u8 + 1;
            break;
        }
    }
    let tipo = ((r_tipo.clamp(0.0, 0.999_999) * 4.0) as usize).min(3);
    Some((
        crate::item_id::chave_na_cor(crate::item_id::CHAVES[tipo], cor),
        cor,
    ))
}

/// O que se compra na loja.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Produto {
    Tp(u16),
    BauCraft(u16),
    /// Ouro, cobre ou darksteel (`MOEDAS`). Anexado no fim do enum.
    Moeda(u16),
    /// Pergaminho repetível; a montaria só é sorteada ao abrir na bolsa.
    PergaminhoMontaria(u16),
    /// Pergaminho repetível; sorteia um tomo para uma das doze habilidades.
    PergaminhoTomo(u16),
    /// Energia repetível; cai no saldo de evolução, não na bolsa.
    Energia(u16),
    /// Pergaminho repetível; sorteia espécie e grau de um pet coletor.
    PergaminhoPet(u16),
    /// Ração, removedor ou skill de pet (`itens_de_pet`).
    ItemDePet(u16),
    /// Uma SKIN de aparência (roupa ou chapéu, `shared::aparencia`). O `u16`
    /// é o próprio id da skin.
    ///
    /// Ela chega como item de bolsa e **destrava ao ser usada**, como o tomo:
    /// o item some e o direito fica no guarda-roupa do personagem. Sem isso,
    /// vestir e revender manteria a aparência de graça.
    Skin(u16),
    /// Um lote de passes da Ilha Mágica (`PASSES`). Chega como ITEM de bolsa
    /// e soma com a cota grátis do dia — ver `PacotePasse`.
    ///
    /// NO FIM DO ENUM, e isso não é estética: o postcard é POSICIONAL, então
    /// a variante carrega o índice dela no fio. Inserir no meio desloca o
    /// discriminante de tudo o que vem depois — eu tinha posto antes de
    /// `Skin`, e um cliente antigo comprando uma skin receberia um passe.
    /// Variante nova entra no fim, sempre.
    PasseMagico(u16),
    /// A plain item from `ITENS_DA_LOJA` (the Ward Charm). At the END, like
    /// every new variant: postcard is positional.
    Item(u16),
}

impl Produto {
    /// Codigo guardado no banco ("tp:2", "montaria:1", "skin:102").
    pub fn codigo(&self) -> String {
        match self {
            Produto::Tp(i) => format!("tp:{i}"),
            Produto::BauCraft(i) => format!("bau-craft:{i}"),
            Produto::Moeda(i) => format!("moeda:{i}"),
            Produto::PergaminhoMontaria(i) => format!("pergaminho-montaria:{i}"),
            Produto::PergaminhoTomo(i) => format!("pergaminho-tomo:{i}"),
            Produto::Energia(i) => format!("energia:{i}"),
            Produto::PergaminhoPet(i) => format!("pergaminho-pet:{i}"),
            Produto::ItemDePet(i) => format!("item-pet:{i}"),
            Produto::PasseMagico(i) => format!("passe-magico:{i}"),
            Produto::Skin(i) => format!("skin:{i}"),
            Produto::Item(i) => format!("item:{i}"),
        }
    }

    pub fn de_codigo(c: &str) -> Option<Produto> {
        let (tipo, id) = c.split_once(':')?;
        let id: u16 = id.parse().ok()?;
        let p = match tipo {
            "tp" => Produto::Tp(id),
            "bau-craft" => Produto::BauCraft(id),
            "moeda" => Produto::Moeda(id),
            "pergaminho-montaria" => Produto::PergaminhoMontaria(id),
            "pergaminho-tomo" => Produto::PergaminhoTomo(id),
            "energia" => Produto::Energia(id),
            "passe-magico" => Produto::PasseMagico(id),
            "pergaminho-pet" => Produto::PergaminhoPet(id),
            "item-pet" => Produto::ItemDePet(id),
            "skin" => Produto::Skin(id),
            "item" => Produto::Item(id),
            _ => return None,
        };
        p.existe().then_some(p)
    }

    pub fn existe(&self) -> bool {
        match *self {
            Produto::Tp(i) => pacote(i).is_some(),
            Produto::BauCraft(i) => bau_craft(i).is_some(),
            Produto::Moeda(i) => moeda(i).is_some(),
            Produto::PergaminhoMontaria(i) => pergaminho_montaria(i).is_some(),
            Produto::PergaminhoTomo(i) => pergaminho_tomo(i).is_some(),
            Produto::Energia(i) => energia(i).is_some(),
            Produto::PergaminhoPet(i) => pergaminho_pet(i).is_some(),
            Produto::ItemDePet(i) => item_de_pet(i).is_some(),
            Produto::PasseMagico(i) => passe(i).is_some(),
            Produto::Skin(i) => crate::aparencia::nome_da_skin(i).is_some(),
            Produto::Item(i) => item_da_loja(i).is_some(),
        }
    }

    pub fn nome(&self) -> String {
        match *self {
            Produto::Tp(i) => {
                pacote(i).map_or("?".into(), |p| format!("{} ({} TP)", p.nome, p.total()))
            }
            Produto::BauCraft(i) => bau_craft(i).map_or("?".into(), |b| b.nome.to_string()),
            Produto::Moeda(i) => moeda(i).map_or("?".into(), |m| m.nome.to_string()),
            Produto::PergaminhoMontaria(i) => {
                pergaminho_montaria(i).map_or("?".into(), |p| p.nome.to_string())
            }
            Produto::PergaminhoTomo(i) => {
                pergaminho_tomo(i).map_or("?".into(), |p| p.nome.to_string())
            }
            Produto::Energia(i) => energia(i).map_or("?".into(), |e| e.nome.to_string()),
            Produto::PergaminhoPet(i) => {
                pergaminho_pet(i).map_or("?".into(), |p| p.nome.to_string())
            }
            Produto::ItemDePet(i) => item_de_pet(i).map_or("?".into(), |p| p.nome.to_string()),
            Produto::PasseMagico(i) => passe(i).map_or("?".into(), |p| p.nome.to_string()),
            Produto::Skin(i) => crate::aparencia::nome_da_skin(i).unwrap_or("?").to_string(),
            Produto::Item(i) => item_da_loja(i).map_or("?".into(), |x| x.nome.to_string()),
        }
    }

    /// Preco em TP (montaria e skin). Pacote de TP nao tem preco em TP.
    pub fn preco_tp(&self) -> Option<u64> {
        match *self {
            Produto::Tp(_) => None,
            Produto::BauCraft(i) => bau_craft(i).map(|b| b.preco_tp),
            Produto::Moeda(i) => moeda(i).map(|m| m.preco_tp),
            Produto::PergaminhoMontaria(i) => pergaminho_montaria(i).map(|p| p.preco_tp),
            Produto::PergaminhoTomo(i) => pergaminho_tomo(i).map(|p| p.preco_tp),
            Produto::Energia(i) => energia(i).map(|e| e.preco_tp),
            Produto::PergaminhoPet(i) => pergaminho_pet(i).map(|p| p.preco_tp),
            Produto::ItemDePet(i) => item_de_pet(i).map(|p| p.preco_tp),
            Produto::PasseMagico(i) => passe(i).map(|p| p.preco_tp),
            Produto::Skin(i) => crate::aparencia::preco_da_skin(i),
            Produto::Item(i) => item_da_loja(i).map(|x| x.preco_tp),
        }
    }
}

/// "R$ 24,90".
/// The price in reais, punctuated for the language in use.
///
/// This is NOT a phrase for the dictionary. The two separators swap round
/// together — Portuguese writes R$ 1.234,56 and English R$ 1,234.56 — and a
/// dictionary entry cannot reach the thousands separator, which sits inside
/// the number. Translating only the decimal one is how this briefly came out
/// as `R$ 1.234.56`, with the same mark meaning both things.
///
/// The currency stays R$ in both: the price is in reais whoever is reading.
pub fn preco_brl(centavos: u32) -> String {
    // A regra dos dois separadores mora em `idioma::separadores`, e nao aqui:
    // `bolsa::milhar` e `morte::milhar` tinham a propria copia, com o ponto
    // fixo, e por isso o ingles mostrava "power 2.708".
    let (_, decimal) = crate::idioma::separadores();
    let c = centavos % 100;
    let r = crate::idioma::milhar((centavos / 100) as u64);
    format!("R$ {r}{decimal}{c:02}")
}

/// banco; o banco confere de novo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecusaCompra {
    ProdutoInvalido,
    SemSaldo,
}

impl RecusaCompra {
    pub fn texto(&self) -> &'static str {
        match self {
            RecusaCompra::ProdutoInvalido => "Product unavailable.",
            RecusaCompra::SemSaldo => "Not enough TP.",
        }
    }
}

/// Um id de pedido aceitavel: 8..=64 chars [A-Za-z0-9_-].
pub fn pedido_valido(id: &str) -> bool {
    (8..=PEDIDO_ID_MAX).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

// ─────────────────────────────── rede ───────────────────────────────

/// Cliente -> servidor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PedidoLoja {
    /// Saldo, posses e historico.
    Estado,
    /// Pacote de TP por dinheiro. `pedido` e' gerado pelo cliente e faz o
    /// clique duplo / reenvio valer uma compra so'.
    ComprarTp {
        pacote: u16,
        pedido: String,
    },
    /// Mesma compra de `ComprarTp`, mas a aprovacao e' o Google Play Billing
    /// real (Android): o cliente manda o `purchase_token` que a Billing
    /// Library devolveu. O servidor calcula o `product_id` esperado a
    /// partir de `pacote` (nunca confia no que o cliente mandaria) e confere
    /// na Android Publisher API antes de creditar (docs/LOJA.md). Variante
    /// separada em vez de um campo a mais em `ComprarTp` pra nao quebrar
    /// quem ja' constroi esse literal (cliente simulado, bots de teste).
    ComprarTpGooglePlay {
        pacote: u16,
        pedido: String,
        purchase_token: String,
    },
    /// Item de TP, `vezes` de uma vez. Tudo na loja e' repetivel, e comprar
    /// dez pergaminhos era tocar dez vezes no mesmo botao e confirmar dez
    /// vezes — pedido do dono em 20/09/2026.
    ///
    /// O LOTE e' um pedido so': um `pedido` (id de idempotencia), uma
    /// transacao, um debito. Dez pedidos separados podiam falhar no meio e
    /// deixar o jogador sem saber quantos entraram.
    ComprarItem {
        produto: Produto,
        /// 1..=`LOTE_MAX`. O servidor clampa — cliente velho nao manda e o
        /// serde cai em 1.
        #[serde(default = "um")]
        vezes: u16,
        pedido: String,
    },
    Montar,
    Desmontar,
    /// FLASH OFFERS (docs/OFERTAS_RELAMPAGO.md): "which are open for me?".
    /// The server opens the next one the character's level unlocks (at most
    /// one per check) and answers `AvisoLoja::OfertasRelampago`. Only a client
    /// that can actually pay (Android today) sends it, so the hour never runs
    /// out on a PC that can't buy.
    OfertasRelampago,
    /// Buy an open flash offer through Google Play. The server recomputes the
    /// Play product from the offer row (never trusts the client), checks the
    /// token, refuses an expired or already bought offer, credits TP + items.
    ComprarOfertaGooglePlay {
        /// The offer the player tapped; empty when the client no longer knows
        /// it (a purchase approved late or recovered at login) — the server
        /// then finds the account's unbought offer on `produto`.
        oferta: String,
        /// Google Play product id the purchase was made on.
        produto: String,
        pedido: String,
        purchase_token: String,
    },
    /// Buy an open flash offer on a server with SIMULATED payments (test
    /// server): approved at once, nobody is charged. Refused anywhere a real
    /// provider is configured.
    ComprarOfertaSimulada {
        oferta: String,
        pedido: String,
    },
    /// TP pack bought from a PC build (Windows/Mac/Linux): paid on the Asaas
    /// checkout when the server has it. `ComprarTp` (iOS, older clients)
    /// keeps the server's own provider — simulated on the test server, and
    /// never an outside checkout on the iPhone. Appended.
    ComprarTpNoPc {
        pacote: u16,
        pedido: String,
    },
    /// The iPhone: a TP pack paid through the App Store. `jws` is StoreKit
    /// 2's signed transaction; the server checks Apple's signature and the
    /// product (`tp_pacote_<pacote>`) itself.
    ComprarTpAppStore {
        pacote: u16,
        pedido: String,
        jws: String,
    },
    /// The iPhone: a flash offer paid through the App Store (same fields as
    /// `ComprarOfertaGooglePlay`, the JWS in place of the purchase token).
    ComprarOfertaAppStore {
        oferta: String,
        produto: String,
        pedido: String,
        jws: String,
    },
}

/// Mail ("Entregas") origin of anything bought with real money: it waits
/// there with no expiry date until the player takes it.
pub const MOTIVO_CORREIO_LOJA: u8 = 4;

/// One flash offer open for this account, as the client shows it. Everything
/// comes from the `ofertas_relampago` table — prices and contents change in
/// the database, not in code.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OfertaRelampago {
    pub id: String,
    /// English title; `titulo_pt` when the player picked Portuguese.
    pub titulo: String,
    pub titulo_pt: Option<String>,
    /// Google Play product id (`oferta_099`…), launched by the billing flow.
    pub produto_play: String,
    /// Same number in BRL and USD (owner: 1 to 1): 99 = R$ 0,99 / US$ 0.99.
    pub preco_centavos: u32,
    /// "Worth" price shown crossed out, if any.
    pub valor_de_centavos: Option<u32>,
    /// TP credited: at least what the price buys in the TP shop, never under
    /// 400 (`pacotes_bonus::tp_da_oferta`, owner 15/11/2026), on top of the
    /// bonus below. The server already applied the rule.
    pub tp: u32,
    /// Energy added to the skill-progress balance.
    pub energia: u64,
    /// (item_id, quantity) delivered to the bag (darksteel, summon scrolls…).
    pub itens: Vec<(u16, u32)>,
    /// Seconds left before it closes.
    pub segundos: u32,
    /// Opened by THIS check: the client pops it on screen.
    pub nova: bool,
    /// BONUS PACKS (`pacotes_bonus`): gold added to the character.
    #[serde(default)]
    pub ouro: u64,
    /// Gear built for this player when the pack opened (blue, at his
    /// level): exactly what the purchase delivers.
    #[serde(default)]
    pub pecas: Vec<(u16, crate::items::ItemInstance)>,
    /// (power now, power with the pack's gear on), the sheet's maths.
    #[serde(default)]
    pub poder: Option<(i32, i32)>,
    /// `pacotes_bonus::Gatilho::chave` of a triggered pack, "" otherwise.
    #[serde(default)]
    pub gatilho: String,
}

/// Prêmio já decidido pelo servidor, usado na revelação animada do cliente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PremioInvocacao {
    Chave {
        item_id: u16,
        cor: u8,
    },
    /// Montaria: o item_id ja' diz especie e cor.
    Montaria {
        item_id: u16,
    },
    Tomo {
        skill_id: u32,
        grau: crate::skills::GrauTomo,
        quantidade: u16,
    },
    /// Pet coletor: o item_id ja' diz especie e grau.
    Pet {
        item_id: u16,
    },
}

/// Maximo de unidades num lote. Noventa e nove porque o preco total tem que
/// caber na cabeca do jogador antes de ele confirmar — lote de mil e' pedido
/// que se faz sem querer.
pub const LOTE_MAX: u16 = 99;

fn um() -> u16 {
    1
}

/// `vezes` valido pra um lote: pelo menos 1, no maximo `LOTE_MAX`.
pub fn lote(vezes: u16) -> u16 {
    vezes.clamp(1, LOTE_MAX)
}

/// Desconto do lote: (a partir de quantas unidades, quantos % de abatimento).
/// Da maior faixa pra menor — `desconto_pct` pega a primeira que couber.
///
/// As faixas casam com os atalhos da janela (1x / 10x / 50x): quem toca em
/// "10x" ve' o desconto mudar, que e' o que ensina a regra sem texto.
pub const DESCONTO_DO_LOTE: [(u16, u64); 4] = [(50, 20), (25, 15), (10, 10), (5, 5)];

/// Quantos % de desconto `vezes` unidades rendem.
pub fn desconto_pct(vezes: u16) -> u64 {
    let n = lote(vezes);
    DESCONTO_DO_LOTE
        .iter()
        .find(|(minimo, _)| n >= *minimo)
        .map_or(0, |(_, pct)| *pct)
}

/// Preco TOTAL de `vezes` unidades de `unitario`, com o desconto do lote.
///
/// A divisao inteira TRUNCA, e isso e' de proposito: a sobra fica com o
/// jogador. Arredondar pra cima seria cobrar por um TP que o desconto disse
/// que ele nao ia pagar.
pub fn preco_do_lote(unitario: u64, vezes: u16) -> u64 {
    let cheio = unitario.saturating_mul(lote(vezes) as u64);
    cheio * (100 - desconto_pct(vezes)) / 100
}

/// Pode comprar `vezes` unidades? Tudo na loja hoje e' repetivel (pergaminho,
/// moeda, Energia, item de pet): so' o saldo decide. Montaria e skin sairam
/// daqui — a montaria virou item de bolsa e vem do pergaminho
/// (docs/MONTARIAS.md), e a skin deixou de existir: a cor da montaria E' a
/// variacao dela.
///
/// Devolve o preco TOTAL do lote, ja' com desconto.
pub fn pode_comprar(produto: Produto, vezes: u16, saldo: u64) -> Result<u64, RecusaCompra> {
    let preco = produto.preco_tp().ok_or(RecusaCompra::ProdutoInvalido)?;
    let total = preco_do_lote(preco, vezes);
    if saldo < total {
        return Err(RecusaCompra::SemSaldo);
    }
    Ok(total)
}

/// Uma linha do historico de compras.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompraNet {
    pub produto: String,
    /// "R$ 24,90" ou "500 TP".
    pub valor: String,
    /// pendente / creditado / entregue / recusado.
    pub status: String,
    pub quando_unix: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EstadoLoja {
    /// Banco central ligado.
    pub ligada: bool,
    /// Pagamento simulado (auto-aprovado).
    pub simulado: bool,
    pub tp: u64,
    pub historico: Vec<CompraNet>,
}

/// Servidor -> cliente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AvisoLoja {
    Estado(EstadoLoja),
    Resultado {
        ok: bool,
        texto: String,
    },
    /// Montando: o cavaleiro sobe em `segundos` (0 = cancelou).
    Montando {
        segundos: f32,
    },
    MontariaCombate {
        firmeza: u8,
        bloqueio_segundos: f32,
    },
    Invocacao {
        premio: PremioInvocacao,
    },
    /// Abertura em lote: dez pergaminhos pagos, onze prêmios entregues.
    Invocacoes {
        premios: Vec<PremioInvocacao>,
    },
    /// Open flash offers of this account (may be empty).
    OfertasRelampago(Vec<OfertaRelampago>),
    /// PC (Asaas): open this checkout link in the browser; the TP arrive
    /// once the payment confirms. Appended.
    AbrirPagamento {
        url: String,
    },
    /// iPhone: the App Store purchase `pedido` (`as-<transaction id>`) is
    /// credited — the app may now finish the StoreKit transaction. Never
    /// sent when it was refused: the transaction stays unfinished and is
    /// re-sent at the next launch. Appended.
    AppStoreConcluida {
        pedido: String,
    },
}

#[cfg(test)]
mod tests {
    /// Every summoning scroll shows odds that add up to 100%.
    #[test]
    fn todo_pergaminho_mostra_chances_que_somam_cem() {
        for pr in [
            Produto::BauCraft(1),
            Produto::PergaminhoTomo(1),
            Produto::PergaminhoMontaria(PERGAMINHOS_MONTARIA[0].id),
            Produto::PergaminhoPet(1),
        ] {
            let t = chances_texto(pr).expect("chances");
            let soma: u32 = t
                .split('·')
                .map(|p| p.trim().trim_end_matches('%').rsplit(' ').next().unwrap().parse::<u32>().unwrap())
                .sum();
            assert_eq!(soma, 100, "{t}");
        }
        assert!(chances_texto(Produto::Tp(1)).is_none());
    }

    #[test]
    fn moeda_se_compra_com_tp_de_novo_e_de_novo() {
        for m in MOEDAS.iter() {
            let p = Produto::Moeda(m.id);
            assert_eq!(Produto::de_codigo(&p.codigo()), Some(p));
            assert_eq!(pode_comprar(p, 1, m.preco_tp), Ok(m.preco_tp));
        }
        assert_eq!(
            pode_comprar(Produto::Moeda(1), 1, 10),
            Err(RecusaCompra::SemSaldo)
        );
    }

    /// O desconto do lote: nunca cobra mais, nunca zera, e quanto maior o
    /// lote menor o preco POR UNIDADE. Sem a ultima, o desconto podia
    /// inverter numa faixa e comprar mais sairia mais caro por peca.
    #[test]
    fn o_desconto_do_lote_so_barateia() {
        // As faixas estao em ordem decrescente — `desconto_pct` pega a
        // primeira que couber, e fora de ordem ela pegaria a errada.
        for par in DESCONTO_DO_LOTE.windows(2) {
            assert!(
                par[0].0 > par[1].0,
                "faixas fora de ordem: {DESCONTO_DO_LOTE:?}"
            );
            assert!(par[0].1 > par[1].1, "% fora de ordem: {DESCONTO_DO_LOTE:?}");
        }
        assert!(
            DESCONTO_DO_LOTE.iter().all(|(_, p)| *p < 100),
            "100% seria de graca"
        );

        let unit = 500u64;
        let mut anterior = f64::MAX;
        for vezes in 1..=LOTE_MAX {
            let total = preco_do_lote(unit, vezes);
            let cheio = unit * vezes as u64;
            assert!(total <= cheio, "{vezes}x cobrou MAIS que o cheio");
            assert!(total > 0, "{vezes}x saiu de graca");
            // Por unidade, nunca sobe.
            let por_peca = total as f64 / vezes as f64;
            assert!(
                por_peca <= anterior + 1e-9,
                "{vezes}x ficou mais caro por peca ({por_peca:.2} depois de {anterior:.2})"
            );
            anterior = por_peca;
            // E o abatimento e' exatamente o da faixa (truncado pra baixo).
            assert_eq!(total, cheio * (100 - desconto_pct(vezes)) / 100);
        }

        // As faixas onde o desconto muda, uma a uma.
        assert_eq!(desconto_pct(1), 0);
        assert_eq!(desconto_pct(4), 0);
        assert_eq!(desconto_pct(5), 5);
        assert_eq!(desconto_pct(9), 5);
        assert_eq!(desconto_pct(10), 10);
        assert_eq!(desconto_pct(25), 15);
        assert_eq!(desconto_pct(50), 20);
        assert_eq!(desconto_pct(LOTE_MAX), 20);
        // O clamp vale aqui tambem: cliente pode mandar o que quiser.
        assert_eq!(desconto_pct(0), 0);
        assert_eq!(desconto_pct(u16::MAX), 20);

        // A sobra da divisao fica com o JOGADOR, nunca contra ele.
        assert_eq!(preco_do_lote(3, 10), 27, "30 −10% = 27");
        assert_eq!(preco_do_lote(1, 5), 4, "5 −5% = 4,75 → 4");
    }

    /// O LOTE cobra o TOTAL (ja' com desconto), e o saldo tem que cobrir esse
    /// total — nao o unitario. Cobrar unitario e entregar dez era o jeito
    /// obvio de a loja virar fabrica de TP.
    #[test]
    fn o_lote_cobra_o_total_e_nao_o_unitario() {
        let p = Produto::Moeda(MOEDAS[0].id);
        let unit = MOEDAS[0].preco_tp;
        for vezes in [1u16, 2, 10, LOTE_MAX] {
            let total = preco_do_lote(unit, vezes);
            assert!(total >= unit, "{vezes}x saiu mais barato que UMA unidade");
            assert_eq!(pode_comprar(p, vezes, total), Ok(total), "{vezes}x");
            // Um TP a menos que o total ja' recusa.
            assert_eq!(
                pode_comprar(p, vezes, total - 1),
                Err(RecusaCompra::SemSaldo),
                "{vezes}x com um a menos"
            );
        }
        // O clamp: 0 vale 1, e acima do teto para no teto. O cliente pode
        // mandar qualquer coisa — quem decide e' o servidor.
        assert_eq!(lote(0), 1);
        assert_eq!(lote(1), 1);
        assert_eq!(lote(LOTE_MAX), LOTE_MAX);
        assert_eq!(lote(u16::MAX), LOTE_MAX);
        assert_eq!(pode_comprar(p, 0, unit), Ok(unit), "0 cobra como 1");
        let teto = preco_do_lote(unit, LOTE_MAX);
        assert_eq!(
            pode_comprar(p, u16::MAX, teto),
            Ok(teto),
            "acima do teto cobra o teto"
        );
    }

    use super::*;
    use crate::item_id;

    #[test]
    fn catalogo_consistente() {
        let mut ids = std::collections::HashSet::new();
        for p in PACOTES {
            assert!(ids.insert(("tp", p.id)));
            assert!(p.centavos > 0 && p.tp > 0);
        }
        // Maior pacote rende mais TP por real.
        for par in PACOTES.windows(2) {
            let a = par[0].total() as f64 / par[0].centavos as f64;
            let b = par[1].total() as f64 / par[1].centavos as f64;
            assert!(
                b >= a,
                "pacote {} rende menos que o {}",
                par[1].id,
                par[0].id
            );
        }
        for b in BAUS_CRAFT {
            assert!(ids.insert(("b", b.id)));
            assert!(b.preco_tp > 0);
            assert_eq!(b.chances_cor.iter().map(|n| *n as u16).sum::<u16>(), 100);
        }
        for p in PERGAMINHOS_MONTARIA {
            assert!(ids.insert(("pm", p.id)));
            assert!(p.preco_tp > 0);
        }
        for p in PERGAMINHOS_TOMO {
            assert!(ids.insert(("pt", p.id)));
            assert!(p.preco_tp > 0);
            assert_eq!(p.chances.iter().map(|n| *n as u16).sum::<u16>(), 100);
        }
        for e in ENERGIAS {
            assert!(ids.insert(("e", e.id)));
            assert!(e.preco_tp > 0 && e.qtd > 0);
        }
        // Pacote maior tem que render mais Energia por TP, senao nao existe
        // motivo pra comprar o grande.
        for par in ENERGIAS.windows(2) {
            assert!(par[1].qtd > par[0].qtd, "{} nao cresce", par[1].nome);
            assert!(
                par[1].tp_por_mil() < par[0].tp_por_mil(),
                "{} nao rende mais por TP que {}",
                par[1].nome,
                par[0].nome
            );
        }
        assert!(VEL_MONTADO > crate::SPRINT_SPEED_MULT && VEL_MONTADO <= 2.0);
    }

    /// Energia comprada tem que pagar evolucao e atributo — e' o mesmo saldo.
    #[test]
    fn pacote_de_energia_paga_tier_e_ponto_de_atributo() {
        let menor = ENERGIAS[0];
        assert!(
            menor.qtd >= crate::skills::custo_de_evolucao(1).unwrap().energia,
            "o pacote mais barato nao cobre nem o primeiro tier"
        );
        // O maior banca uma rodada inteira de atributos de um personagem novo.
        let maior = ENERGIAS[ENERGIAS.len() - 1];
        assert!(maior.qtd >= crate::custo_energia_de_varios(0, 60));
        assert_eq!(
            pode_comprar(Produto::Energia(1), 1, 39),
            Err(RecusaCompra::SemSaldo)
        );
        assert_eq!(pode_comprar(Produto::Energia(1), 1, 40), Ok(40));
        assert_eq!(
            pode_comprar(Produto::Energia(99), 1, 9_999),
            Err(RecusaCompra::ProdutoInvalido)
        );
    }

    #[test]
    fn codigo_ida_e_volta() {
        for p in [
            Produto::Tp(2),
            Produto::BauCraft(1),
            Produto::PergaminhoMontaria(1),
            Produto::PergaminhoTomo(1),
            Produto::Energia(2),
        ] {
            assert_eq!(Produto::de_codigo(&p.codigo()), Some(p));
        }
        assert_eq!(Produto::de_codigo("energia:99"), None);
        assert_eq!(Produto::de_codigo("skin:101"), None, "skin nao existe mais");
        assert_eq!(
            Produto::de_codigo("montaria:1"),
            None,
            "montaria virou item"
        );
        assert_eq!(Produto::de_codigo("lixo"), None);
    }

    /// So' o saldo decide. Montaria e skin sairam da loja: a montaria vem do
    /// pergaminho, como item de bolsa (docs/MONTARIAS.md).
    #[test]
    fn regras_de_compra() {
        assert_eq!(
            pode_comprar(Produto::Tp(1), 1, 9999),
            Err(RecusaCompra::ProdutoInvalido),
            "pacote de TP nao se compra COM TP"
        );
        assert_eq!(
            pode_comprar(Produto::PergaminhoMontaria(1), 1, 499),
            Err(RecusaCompra::SemSaldo)
        );
        assert_eq!(
            pode_comprar(Produto::PergaminhoMontaria(1), 1, 500),
            Ok(500)
        );
        assert_eq!(
            pode_comprar(Produto::PergaminhoPet(99), 1, 9999),
            Err(RecusaCompra::ProdutoInvalido)
        );
    }

    #[test]
    fn bau_de_craft_da_qualquer_familia_e_cor() {
        let esperadas = [
            (item_id::SCALE, 1),
            (item_id::CLAW + 1, 2),
            (item_id::HORN + 2, 3),
            (item_id::HIDE + 3, 4),
        ];
        for ((item, cor), (esperado, cor_esperada)) in [
            rolar_bau_craft(1, 0.00, 0.00).unwrap(),
            rolar_bau_craft(1, 0.56, 0.26).unwrap(),
            rolar_bau_craft(1, 0.84, 0.51).unwrap(),
            rolar_bau_craft(1, 0.99, 0.99).unwrap(),
        ]
        .into_iter()
        .zip(esperadas)
        {
            assert_eq!((item, cor), (esperado, cor_esperada));
        }
        assert_eq!(rolar_bau_craft(999, 0.0, 0.0), None);
    }

    #[test]
    fn pergaminho_de_tomo_sorteia_habilidade_e_grau() {
        use crate::skills::GrauTomo;
        assert_eq!(rolar_tomo(1, 0.00, 0.00), Some((1, GrauTomo::Verde)));
        assert_eq!(rolar_tomo(1, 0.99, 0.749), Some((12, GrauTomo::Verde)));
        assert_eq!(rolar_tomo(1, 0.40, 0.75), Some((5, GrauTomo::Roxo)));
        assert_eq!(rolar_tomo(1, 0.40, 0.95), Some((5, GrauTomo::Lendario)));
        assert_eq!(rolar_tomo(999, 0.0, 0.0), None);
        assert_eq!(premios_da_abertura(1), Some(1));
        assert_eq!(premios_da_abertura(10), Some(11));
        assert_eq!(premios_da_abertura(11), None);
    }

    #[test]
    fn montado_corre_mais_e_pode_esporear_e_luta_desmonta() {
        assert_eq!(velocidade_de_andar(3.0, None, 1.0), 3.0);
        assert_eq!(velocidade_de_andar(3.0, None, 1.65), 3.0 * 1.65);
        assert_eq!(
            velocidade_de_andar(3.0, Some(VEL_MONTADO), 1.0),
            3.0 * VEL_MONTADO,
            "montado parado de esporas e' so' a montaria"
        );
        // ESPOREAR: o sprint multiplica a montaria (o dono decidiu em
        // 22/09/2026). Antes a montaria substituia o sprint e o botao de
        // correr nao fazia nada em cima do bicho.
        assert_eq!(
            velocidade_de_andar(3.0, Some(VEL_MONTADO), 1.65),
            3.0 * VEL_MONTADO * 1.65,
            "montado esporeado soma o sprint"
        );
        assert!(
            velocidade_de_andar(3.0, Some(VEL_MONTADO), 1.65)
                > velocidade_de_andar(3.0, None, 1.65),
            "esporear tem que ser mais rapido que correr a pe'"
        );
        // A COR da montaria equipada e' que manda no multiplicador.
        let cinza = crate::item_id::montaria_no_grau(crate::item_id::MONTARIA_BASE, 1);
        let laranja = crate::item_id::montaria_no_grau(crate::item_id::MONTARIA_BASE, 5);
        assert_eq!(
            mult_de_montaria(false, Some(laranja)),
            None,
            "a pe' e' a pe'"
        );
        assert_eq!(mult_de_montaria(true, Some(cinza)), Some(VEL_MONTADO));
        assert_eq!(
            mult_de_montaria(true, Some(laranja)),
            Some(crate::montarias::velocidade(5))
        );
        assert!(
            mult_de_montaria(true, Some(laranja)) > mult_de_montaria(true, Some(cinza)),
            "a cor melhor tem que correr mais"
        );
        // Montado sem montaria equipada (nao deveria acontecer) cai no piso.
        assert_eq!(mult_de_montaria(true, None), Some(VEL_MONTADO));
        // Montou no segundo 10: golpe antes nao desmonta, golpe depois sim.
        assert!(!luta_desmonta(9.0, 10.0));
        assert!(luta_desmonta(10.0, 10.0));
        assert!(luta_desmonta(12.5, 10.0));
        assert!(!luta_desmonta(0.0, 10.0), "quem nunca lutou nao desmonta");
        assert!(pode_montar_apos_luta(0.0, 1.0));
        assert!(!pode_montar_apos_luta(10.0, 12.0));
        assert!(pode_montar_apos_luta(10.0, 13.0));
    }

    #[test]
    fn textos_e_ids() {
        // Os DOIS separadores viram juntos: traduzir so' o decimal deixava
        // `R$ 1.234.56`, com o mesmo sinal valendo milhar e centavo.
        crate::idioma::definir(crate::idioma::Idioma::En);
        assert_eq!(preco_brl(490), "R$ 4.90");
        assert_eq!(preco_brl(9990), "R$ 99.90");
        assert_eq!(preco_brl(123456), "R$ 1,234.56");
        crate::idioma::definir(crate::idioma::Idioma::Pt);
        assert_eq!(preco_brl(490), "R$ 4,90");
        assert_eq!(preco_brl(123456), "R$ 1.234,56");
        crate::idioma::definir(crate::idioma::Idioma::En);
        assert!(pedido_valido("a1b2c3d4-xyz"));
        assert!(!pedido_valido("curto"));
        assert!(!pedido_valido("com espaço aqui"));
    }
    /// O PASSE É COMPRÁVEL, E O LOTE MAIOR VALE MAIS A PENA.
    ///
    /// O dono: "tem que ter como comprar ticket de entrada de Ilha Mágica na
    /// loja de cash". Um catálogo em que o lote grande sai mais caro por
    /// unidade é uma armadilha: o jogador paga mais por comprar mais.
    #[test]
    fn o_passe_da_ilha_magica_esta_na_loja() {
        for pk in PASSES {
            let pr = Produto::PasseMagico(pk.id);
            assert!(pr.existe(), "o passe {} não existe no catálogo", pk.id);
            assert_eq!(pr.preco_tp(), Some(pk.preco_tp));
            assert_eq!(pr.nome(), pk.nome);
            // Ida e volta pelo código guardado no banco: sem isso o pedido
            // gravado hoje vira "produto desconhecido" no histórico amanhã.
            assert_eq!(
                Produto::de_codigo(&pr.codigo()),
                Some(pr),
                "o código '{}' não volta pro mesmo produto",
                pr.codigo()
            );
            assert!(pk.qtd >= 1, "lote de passe sem passe nenhum");
        }
        // O maior lote tem que ser o melhor negócio por passe.
        let mut por_passe: Vec<f32> = PASSES.iter().map(|p| p.tp_por_passe()).collect();
        let melhor = por_passe.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            (PASSES.last().unwrap().tp_por_passe() - melhor).abs() < 1e-3,
            "o lote maior não é o melhor por passe: {por_passe:?}"
        );
        por_passe.dedup();
        assert!(
            por_passe.len() > 1,
            "todos os lotes têm o mesmo preço unitário"
        );
    }

    /// PRODUTO NOVO NÃO PODE COLIDIR COM OS ANTIGOS NO BANCO.
    ///
    /// O código é a chave guardada em `loja_pedidos`. Dois produtos com o
    /// mesmo código fariam o histórico de compras mostrar a coisa errada — e
    /// pior, um reembolso devolveria outro item.
    #[test]
    fn nenhum_produto_divide_codigo_com_outro() {
        let mut todos: Vec<Produto> = Vec::new();
        todos.extend(PACOTES.iter().map(|p| Produto::Tp(p.id)));
        todos.extend(BAUS_CRAFT.iter().map(|b| Produto::BauCraft(b.id)));
        todos.extend(MOEDAS.iter().map(|m| Produto::Moeda(m.id)));
        todos.extend(ENERGIAS.iter().map(|e| Produto::Energia(e.id)));
        todos.extend(PASSES.iter().map(|p| Produto::PasseMagico(p.id)));
        let mut codigos: Vec<String> = todos.iter().map(Produto::codigo).collect();
        codigos.sort();
        let antes = codigos.len();
        codigos.dedup();
        assert_eq!(antes, codigos.len(), "dois produtos com o mesmo código");
    }

    /// O LUGAR DE CADA PRODUTO NO FIO É FIXO.
    ///
    /// Postcard é POSICIONAL: a variante viaja como o índice dela no enum,
    /// não como o nome. Inserir uma variante no meio desloca tudo o que vem
    /// depois — e a falha é silenciosa e cara: o cliente antigo pede uma
    /// skin, o servidor entende outro produto, debita o TP e entrega a coisa
    /// errada.
    ///
    /// Eu fiz exatamente isso ao acrescentar `PasseMagico` antes de `Skin`.
    /// Este teste trava a ordem: variante nova entra no FIM, e quem mudar a
    /// ordem de propósito tem que subir o `PROTOCOL_VERSION` e mexer aqui.
    #[test]
    fn a_ordem_dos_produtos_no_fio_nao_muda() {
        let esperado: &[(u8, Produto)] = &[
            (0, Produto::Tp(1)),
            (1, Produto::BauCraft(1)),
            (2, Produto::Moeda(1)),
            (3, Produto::PergaminhoMontaria(1)),
            (4, Produto::PergaminhoTomo(1)),
            (5, Produto::Energia(1)),
            (6, Produto::PergaminhoPet(1)),
            (7, Produto::ItemDePet(1)),
            (8, Produto::Skin(1)),
            (9, Produto::PasseMagico(1)),
            (10, Produto::Item(1)),
        ];
        for (indice, pr) in esperado {
            let bytes = postcard::to_allocvec(pr).expect("codifica");
            assert_eq!(
                bytes[0], *indice,
                "{pr:?} saiu na posição {} e não na {indice}",
                bytes[0]
            );
        }
        // E o CÓDIGO do banco também não pode mudar: é a chave de
        // `loja_pedidos`, e um histórico antigo tem que continuar legível.
        assert_eq!(Produto::PasseMagico(2).codigo(), "passe-magico:2");
        assert_eq!(Produto::Skin(2).codigo(), "skin:2");
    }
}
