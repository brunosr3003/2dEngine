//! A HISTORIA: a linha de missoes principal do arquipelago.
//!
//! Nao se aceita nem se abandona. Todo personagem recebe o primeiro passo ao
//! entrar no mundo, e o servidor passa pro seguinte assim que um termina — de
//! ponto-chave em ponto-chave: falar com alguem da vila ou do porto, subir num
//! mirante, cacar o bicho da vez, quebrar pedra, criar e refinar a primeira
//! peca, atravessar pra proxima ilha. So' TRAVA por nivel ("Alcance o nivel
//! 20 pra continuar") e, na troca de ilha, pela rota estar no ar.
//!
//! Sao quatro capitulos escritos, um por ilha, e depois as CRONICAS DA
//! TEMPESTADE: capitulos gerados pelo indice, sem fim, com uma trava a cada
//! cinco niveis ate' o teto.
//!
//! O estado do jogador e' so' o INDICE do passo atual (uma linha marcadora em
//! `character_quests`) mais a linha do passo em andamento — os concluidos nao
//! viram linha, entao a historia infinita nao engorda o banco.
//!
//! Tudo aqui e' funcao pura: cliente e servidor chegam no mesmo passo pelo
//! mesmo indice, e o cliente desenha o rastreador e o menu sem mensagem nova.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::constants::item_id;
use crate::construcao::Papel;
use crate::quests::{
    alvo_de_coleta, alvo_de_mob, mob_kind, momento, objective_kind, quest_source, tutorial as tut,
    QuestDef,
};

/// Giver das missoes da historia. Nao e' NPC nenhum: fora de toda faixa de
/// giver real, pra ninguem oferecer.
pub const GIVER_HISTORIA: u16 = 131;
/// Linha marcadora em `character_quests`: `progress` = indice do passo atual.
pub const ID_MARCO: u16 = 699;
/// Status da linha marcadora (nao e' ativa, pronta nem entregue).
pub const STATUS_MARCO: u8 = 3;
/// Primeiro id dos passos escritos (seguidos, um por passo).
pub const PRIMEIRO_ID: u16 = 700;
/// O passo que manda criar a primeira peca. O ANTERIOR e' quem entrega a chave
/// que torna isso possivel — toda receita de equipamento comeca com uma chave,
/// e chave so' cai de chefe. Os dois andam juntos: ver o teste
/// `a_chave_vem_no_passo_antes_do_craft`.
pub const PASSO_DO_CRAFT: u16 = 707;

/// Passos da historia que SAIRAM da lista, e o passo que assume no lugar.
///
/// 15/11/2026: o dono tirou a Minha Ilha do jogo ("eu quero tirar o myisland
/// do jogo e as quests dele tbm"), e com ela a escritura (718) e o tutorial
/// da ilha (799-802). O progresso salvo e' o INDICE do passo atual mais a
/// linha do passo em andamento, que guarda o ID. Quem esta' com a linha num
/// destes ids teria um passo fantasma: `garantir_historia` descartaria a
/// linha e o marcador, que conta posicoes numa lista que encolheu, cairia
/// alguns passos A FRENTE (quem estava no 802 pularia o barco pra Geleira).
/// Por isso cada removido aponta pro passo que veio logo depois dele — a
/// trava de nivel antes do barco — e o servidor troca a linha ao carregar.
///
/// Os ids nao voltam a ser usados: um passo novo com um destes ids herdaria
/// quem a troca ja' moveu.
pub const PASSOS_REMOVIDOS: &[(u16, u16)] = &[
    (718, TRAVA_DO_BARCO),
    (799, TRAVA_DO_BARCO),
    (800, TRAVA_DO_BARCO),
    (801, TRAVA_DO_BARCO),
    (802, TRAVA_DO_BARCO),
];

/// O passo que assume no lugar de um passo removido (`PASSOS_REMOVIDOS`).
pub fn sucessor_do_removido(id: u16) -> Option<u16> {
    PASSOS_REMOVIDOS
        .iter()
        .find(|(velho, _)| *velho == id)
        .map(|(_, novo)| *novo)
}
/// Faixa dos passos TUTORIAIS: entram no meio do capitulo I sem renumerar os
/// outros (ver `id_do_passo`, que anda pela POSICAO na lista).
pub const PRIMEIRO_ID_TUTORIAL: u16 = 790;
pub const ULTIMO_ID_TUTORIAL: u16 = 809;
/// The sea's tutorial steps (30/11/2026), past the full 790-809 range.
pub const IDS_DO_MAR: std::ops::RangeInclusive<u16> = 935..=949;
/// Trava de nivel antes do barco pra Geleira. Entrou depois da numeracao
/// seguida e usa um id livre da faixa de tutorial: renumerar a historia
/// moveria o progresso salvo de quem ja' joga.
pub const TRAVA_DO_BARCO: u16 = 803;
/// THE SLOOP (docs/NAVEGACAO.md, owner 15/11/2026): the step that takes the
/// player off the first island ("Bound for the Glacier") also gives the
/// first ship. The server grants it on completion (`dar_chalupa`), not as
/// `reward_item`, so a character that already has a ship gets none.
pub const PASSO_DA_CHALUPA: u16 = 719;
/// The step whose completion hands out a spare grey piece, so the SALVAGE
/// step right after it always has something to salvage.
pub const PASSO_DA_PECA_DE_TREINO: u16 = 729;
/// Primeiro id das cronicas. Ate' `u16::MAX` sao 55.536 passos de epilogo —
/// mais de nove mil capitulos.
pub const PRIMEIRO_ID_DO_EPILOGO: u16 = 10_000;
/// Passos por capitulo das cronicas.
pub const PASSOS_POR_CRONICA: u32 = 6;

/// Pontos-chave de uma ilha (`obj_target` de `objective_kind::LUGAR`).
pub mod ponto {
    /// Praca da cidade.
    pub const CIDADE: u16 = 1;
    /// Saida da cidade, na estrada do porto.
    pub const SAIDA: u16 = 2;
    /// Patio do porto.
    pub const PORTO: u16 = 3;
    /// Ponta do cais.
    pub const CAIS: u16 = 4;
    /// O ponto mais alto da ilha (longe da cidade).
    pub const MIRANTE: u16 = 5;
    /// A terra firme mais distante da cidade.
    pub const COSTA: u16 = 6;

    /// Quao perto do ponto conta como chegar.
    pub fn raio(p: u16) -> f32 {
        match p {
            CIDADE => 12.0,
            SAIDA => 10.0,
            PORTO => 16.0,
            CAIS => 6.0,
            MIRANTE => 26.0,
            COSTA => 22.0,
            _ => 10.0,
        }
    }

    pub fn nome(p: u16) -> &'static str {
        match p {
            CIDADE => "the square",
            SAIDA => "the way out of the city",
            PORTO => "the port",
            CAIS => "the end of the quay",
            MIRANTE => "the lookout",
            COSTA => "the distant coast",
            40..=44 => crate::planalto::NOMES[(p - 40) as usize],
            80..=88 => crate::kogen::NOMES_DOS_PONTOS[(p - 80) as usize],
            90..=95 => crate::abissal::NOMES_DOS_PONTOS[(p - 90) as usize],
            _ => "the place",
        }
    }
}

/// Um capitulo escrito: uma ilha, uma faixa de ids.
#[derive(Debug, Clone, Copy)]
pub struct Capitulo {
    pub nome: &'static str,
    /// Indice em `terreno::ARQUIPELAGO`.
    pub ilha: usize,
    pub primeiro: u16,
    pub ultimo: u16,
}

pub const CAPITULOS: &[Capitulo] = &[
    Capitulo {
        nome: "I · The Lighthouse of the Grove",
        ilha: 0,
        primeiro: 700,
        ultimo: 719,
    },
    Capitulo {
        nome: "II · The Frozen Lighthouse",
        ilha: 1,
        primeiro: 720,
        ultimo: 737,
    },
    Capitulo {
        nome: "III · Sands That Scream",
        ilha: 2,
        primeiro: 738,
        ultimo: 752,
    },
    Capitulo {
        nome: "IV · The Heart of the Storm",
        ilha: 3,
        primeiro: 753,
        ultimo: 870,
    },
    // Skyreach, levels 60-80 (02/10/2026): after chapter IV's oath.
    Capitulo {
        nome: "V · The City Above the Storm",
        ilha: 4,
        primeiro: 871,
        ultimo: 888,
    },
    // Kōgen-tō, levels 80-100 (03/10/2026): the flying bus out of Skyreach.
    Capitulo {
        nome: "VI · The City That Never Sleeps",
        ilha: 5,
        primeiro: 950,
        ultimo: 980,
    },
    Capitulo {
        nome: "VII · The Kingdom Beneath the Sea",
        ilha: 6,
        primeiro: 981,
        ultimo: 999,
    },
];

// ─────────────────────────── construtores ───────────────────────────

const fn base(id: u16, title: &'static str, desc: &'static str, gold: u32, xp: u64) -> QuestDef {
    QuestDef {
        id,
        title,
        desc,
        reward_cobre: gold,
        reward_xp: xp,
        source: quest_source::HISTORIA,
        giver: GIVER_HISTORIA,
        ..crate::quests::quest_vazia()
    }
}

#[allow(clippy::too_many_arguments)]
const fn falar(
    id: u16,
    title: &'static str,
    desc: &'static str,
    papel: Papel,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::TALK,
        obj_target: papel as u16,
        obj_count: 1,
        reward_item: item,
        reward_item_qty: qtd,
        ..base(id, title, desc, gold, xp)
    }
}

/// Conversa que entrega DOIS itens. Existe por causa da chave: a faixa cinza
/// pede 1 chave + 30 + 10 + 10 + 200 darksteel + 300 cobre, e a chave e' o
/// UNICO desses que nao se farma na ilha (so' cai de chefe). Sem entregar a
/// chave em algum passo, o "crie seu primeiro equipamento" era um pedido
/// impossivel — ver docs/HISTORIA.md.
#[allow(clippy::too_many_arguments)]
const fn falar_com_dois(
    id: u16,
    title: &'static str,
    desc: &'static str,
    papel: Papel,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
    item2: u16,
    qtd2: u16,
) -> QuestDef {
    QuestDef {
        reward_item2: item2,
        reward_item2_qty: qtd2,
        ..falar(id, title, desc, papel, gold, xp, item, qtd)
    }
}

const fn ir(
    id: u16,
    title: &'static str,
    desc: &'static str,
    p: u16,
    gold: u32,
    xp: u64,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::LUGAR,
        obj_target: p,
        obj_count: 1,
        ..base(id, title, desc, gold, xp)
    }
}

/// Caca: missao de area. No XP potion: those come from the dailies only.
#[allow(clippy::too_many_arguments)]
const fn cacar(
    id: u16,
    title: &'static str,
    desc: &'static str,
    alvo: u16,
    n: u32,
    gold: u32,
    xp: u64,
    pocao: u16,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::KILL,
        obj_target: alvo,
        obj_count: n,
        reward_item: pocao,
        reward_item_qty: 3,
        ..base(id, title, desc, gold, xp)
    }
}

/// Quebrar pedra: missao de area, paga material da cor da faixa.
#[allow(clippy::too_many_arguments)]
const fn coletar(
    id: u16,
    title: &'static str,
    desc: &'static str,
    n: u32,
    gold: u32,
    xp: u64,
    material: u16,
    qtd: u16,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::GATHER,
        obj_target: alvo_de_coleta::PEDRA,
        obj_count: n,
        reward_item: material,
        reward_item_qty: qtd,
        ..base(id, title, desc, gold, xp)
    }
}

/// Cacar com recompensa escolhida (instead of the default potion).
#[allow(clippy::too_many_arguments)]
const fn cacar_com(
    id: u16,
    title: &'static str,
    desc: &'static str,
    alvo: u16,
    n: u32,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
    item2: u16,
    qtd2: u16,
) -> QuestDef {
    QuestDef {
        reward_item: item,
        reward_item_qty: qtd,
        reward_item2: item2,
        reward_item2_qty: qtd2,
        ..cacar(id, title, desc, alvo, n, gold, xp, 0)
    }
}

/// Coletar (pedra OU arvore, `alvo_de_coleta`) com recompensa escolhida.
#[allow(clippy::too_many_arguments)]
const fn coletar_com(
    id: u16,
    title: &'static str,
    desc: &'static str,
    alvo: u16,
    n: u32,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
    item2: u16,
    qtd2: u16,
) -> QuestDef {
    QuestDef {
        obj_target: alvo,
        reward_item2: item2,
        reward_item2_qty: qtd2,
        ..coletar(id, title, desc, n, gold, xp, item, qtd)
    }
}

/// Vencer a dungeon `conteudo` (`shared::dungeon::CONTEUDOS`). O servidor so'
/// conta a vitoria DAQUELA dungeon; o toque no rastreador abre o painel.
#[allow(clippy::too_many_arguments)]
const fn dungeon(
    id: u16,
    title: &'static str,
    desc: &'static str,
    conteudo: u16,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::DUNGEON,
        obj_target: conteudo,
        obj_count: 1,
        reward_item: item,
        reward_item_qty: qtd,
        ..base(id, title, desc, gold, xp)
    }
}

const fn criar(id: u16, title: &'static str, desc: &'static str, gold: u32, xp: u64) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::CRAFT,
        obj_target: 0,
        obj_count: 1,
        ..base(id, title, desc, gold, xp)
    }
}

/// Ter `n` de `item` na bolsa (`objective_kind::TER`) — o passo de RECURSO de
/// uma chave de Porão. Nao consome: quem ja' chega com o material passa na
/// hora, e o craft seguinte e' que gasta.
///
/// A recompensa DEVOLVE o mesmo `n` de `item`, sempre (o construtor forca):
/// e' o padrao dos passos 834-836, em que a historia paga a receita da chave
/// da historia. O jogador prova que junta o material, o craft come o que ele
/// juntou, e ele sai do passo com o mesmo tanto que tinha — nenhum outro gasto
/// no meio (refino, venda) vira parede antes do craft.
#[allow(clippy::too_many_arguments)]
const fn ter(
    id: u16,
    title: &'static str,
    desc: &'static str,
    item: u16,
    n: u16,
    gold: u32,
    xp: u64,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::TER,
        obj_target: item,
        obj_count: n as u32,
        reward_item: item,
        reward_item_qty: n,
        ..base(id, title, desc, gold, xp)
    }
}

/// Criar a chave `chave` no Craft: o passo que fecha a preparacao de um Porão.
const fn criar_chave(
    id: u16,
    title: &'static str,
    desc: &'static str,
    chave: u16,
    gold: u32,
    xp: u64,
) -> QuestDef {
    QuestDef {
        obj_target: chave,
        ..criar(id, title, desc, gold, xp)
    }
}

const fn refinar(
    id: u16,
    title: &'static str,
    desc: &'static str,
    vezes: u32,
    gold: u32,
    xp: u64,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::REFINE,
        obj_target: 0,
        obj_count: vezes,
        ..base(id, title, desc, gold, xp)
    }
}

const fn nivel(id: u16, title: &'static str, n: u32) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::NIVEL,
        obj_target: 0,
        obj_count: n,
        ..base(id, title, "A história continua quando você chegar a esse nível. Cace, colete e faça as diárias do Mestre de Missões.", 0, 0)
    }
}

/// Passo tutorial: fazer uma acao da interface (`quests::tutorial::*`).
#[allow(clippy::too_many_arguments)]
const fn tutorial(
    id: u16,
    title: &'static str,
    desc: &'static str,
    acao: u16,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::TUTORIAL,
        obj_target: acao,
        obj_count: 1,
        reward_item: item,
        reward_item_qty: qtd,
        ..base(id, title, desc, gold, xp)
    }
}

/// Tutorial que pede uma QUANTIDADE (hoje so' a Energia). O passo continua
/// sendo TUTORIAL: quem conta e' o servidor, somando o que entrou.
#[allow(clippy::too_many_arguments)]
const fn tutorial_de(
    id: u16,
    title: &'static str,
    desc: &'static str,
    acao: u16,
    conta: u32,
    gold: u32,
    xp: u64,
    item: u16,
    qtd: u16,
) -> QuestDef {
    QuestDef {
        obj_count: conta,
        ..tutorial(id, title, desc, acao, gold, xp, item, qtd)
    }
}

const fn viajar(
    id: u16,
    title: &'static str,
    desc: &'static str,
    ilha: u16,
    gold: u32,
    xp: u64,
) -> QuestDef {
    QuestDef {
        obj_kind: objective_kind::VIAGEM,
        obj_target: ilha,
        obj_count: 1,
        ..base(id, title, desc, gold, xp)
    }
}

const VERDE: u16 = item_id::na_cor(item_id::STEEL, 2);
const AZUL: u16 = item_id::na_cor(item_id::STEEL, 3);
const CINZA: u16 = item_id::na_cor(item_id::STEEL, 1);

/// The Shipwreck Cellar (content 1) key: `porao::chave_de`, written out
/// because a `const` table cannot call it. A test pins the two together.
pub const CHAVE_DO_NAUFRAGIO: u16 = crate::porao::CHAVE_BASE + 1;
/// The Cellar key steps (gather wood, gather Steel, craft), inserted before
/// the Cellar run (710). Free ids outside the tutorial range, like the
/// Planalto's 855-859: the main line keeps its 700, 701, 702... sequence.
pub const PASSOS_DA_CHAVE_DO_PORAO: std::ops::RangeInclusive<u16> = 834..=836;
/// The last of them: crafting the key.
pub const PASSO_DA_CHAVE_DO_PORAO: u16 = 836;

/// EVERY STORY PORÃO IS PRECEDED BY ITS KEY (15/11/2026).
///
/// The owner: "Na quest de fazer missão tem que ter antes uma quest de pegar
/// os recursos pra fazer a chave, igual na de upar o lvl: se já tiver os
/// recursos pula pro craft, mas tem que ter a parte da coleta e craft antes
/// da parte de ir pra dungeon." Until then only the first Porão (710) had its
/// key steps; 717, 890, 875, 953 and 986 sent the player to a locked door.
///
/// Each row: `[dungeon step, wood step, steel step, craft step]`. The wood
/// and steel steps are `objective_kind::TER` ("have N in the bag", never
/// consumed), so whoever already holds the recipe goes straight to the craft.
/// The ids 920-934 are a free block (like 855-859 and 890-899): inserting by
/// POSITION keeps every saved step id where it was (`id_do_passo`).
///
/// Tests: `todo_porao_da_historia_vem_depois_da_chave` (order, recipe, key)
/// and `a_tabela_de_chaves_cobre_todo_porao_da_historia` (nothing left out).
pub const CHAVES_DA_HISTORIA: &[[u16; 4]] = &[
    [710, 834, 835, PASSO_DA_CHAVE_DO_PORAO],
    [717, 920, 921, 922],
    [890, 923, 924, 925],
    [875, 926, 927, 928],
    [953, 929, 930, 931],
    [986, 932, 933, 934],
];

/// `id` e' um passo de preparo de chave (recurso ou craft)?
pub fn e_passo_de_chave(id: u16) -> bool {
    CHAVES_DA_HISTORIA.iter().any(|l| l[1..].contains(&id))
}

/// The keys and recipes, written out because a `const` table cannot call
/// `porao::chave_de` / `porao::receita_de`. The test
/// `todo_porao_da_historia_vem_depois_da_chave` pins every number to the
/// real recipe: if the recipe changes, the test names the step to fix.
const CHAVE_DA_ADEGA: u16 = crate::porao::CHAVE_BASE + 2;
const CHAVE_DO_COFRE: u16 = crate::porao::CHAVE_BASE + 5;
const CHAVE_DO_RELICARIO: u16 = crate::porao::CHAVE_BASE + 6;
const CHAVE_DA_FUNDICAO: u16 = crate::porao::CHAVE_BASE + 7;
const CHAVE_DO_GALEAO: u16 = crate::porao::CHAVE_BASE + 19;

/// Os passos escritos, em ordem. Ids seguidos a partir de `PRIMEIRO_ID`.
pub const PASSOS: &[QuestDef] = &[
    // ═════════════ I · O Farol do Bosque (Bosque, 1–15) ═════════════
    // XP: a historia CARREGA o nivel do capitulo I (lobo da' 32 de XP e o
    // nivel 5 pede 15.000 — trava de nivel aqui era 450 lobos). Chega ao 6
    // antes do Porao e ao 14 antes da Adega. O barco espera o nivel 20 para
    // dar tempo de fazer as secundarias do Bosque. E os passos ate'
    // o craft entregam a receita INTEIRA da primeira armadura cinza. Os dois
    // contratos sao testes: `capitulo_um_carrega_o_nivel_das_dungeons` e
    // `o_inicio_entrega_a_primeira_armadura`.
    falar(700, "Wake in the square", "Você acordou na praia na noite em que o farol do Bosque apagou. Procure o Mestre de Missões, perto do poço da praça.", Papel::Missoes, 20, 500, item_id::HEALTH_POTION, 5),
    // 15/11/2026: the story hands out the first TELEPORT SCROLLS (3 here,
    // 3 at the lookout, 3 on the port road), and the Alchemist is the one who
    // sells more, so the first gift comes from them.
    QuestDef {
        reward_item2: item_id::PERGAMINHO_TELEPORTE,
        reward_item2_qty: 3,
        ..falar(701, "A sip of courage", "O Mestre quer você de pé. Fale com o Alquimista, na loja de toldo verde: sem poção, a mata engole qualquer um. Ele também te dá Pergaminhos de Teleporte: numa viagem longa pela ilha, o botão Teleportar leva você direto ao destino — e é ele quem vende mais.", Papel::Alquimista, 20, 1_000, item_id::HEALTH_POTION, 5)
    },
    // Tutoriais (790+): cada um ensina UMA coisa da interface, na hora em que
    // ela passa a fazer falta. Ids fora da sequencia de proposito.
    tutorial(790, "A potion at the right moment", "O Alquimista insiste: poção boa é a que se bebe sozinha. Abra Menu › Sistema › Barra, escolha a Poção de Vida e ajuste com − e + a % de vida em que ela é bebida.", tut::POCAO_LIMIAR, 20, 300, item_id::HEALTH_POTION, 5),
    tutorial(791, "Fighting hands-free", "Antes dos lobos, aprenda a lutar sem pensar: toque em COMBATE, no canto de baixo, e o personagem enfrenta sozinho o que estiver perto. Toque de novo para parar.", tut::AUTO_COMBATE, 20, 300, item_id::HEALTH_POTION, 3),
    cacar_com(702, "The wolves' trail", "Os lobos enlouqueceram desde que o farol apagou: descem à trilha de dia, coisa que nunca fizeram. Derrote 5 fora da cidade. Os caçadores juntaram berloques que os bichos arrancaram das carroças — são seus.", alvo_de_mob(mob_kind::LOBO), 5, 60, 1_000, item_id::EXORCISM_BAUBLE, 10, item_id::HEALTH_POTION, 5),
    falar(703, "Steady hands", "Você sobreviveu aos lobos. O Treinador da praça quer ver do que é capaz — e guarda quintessência para quem aguenta o tranco.", Papel::Treinador, 40, 2_500, item_id::QUINTESSENCE, 10),
    tutorial(792, "Striking on automatic", "O Treinador mostra: arraste uma skill PARA CIMA e ela passa a ser usada sozinha no combate. Para baixo, volta pro manual.", tut::SKILL_AUTO, 40, 800, item_id::HEALTH_POTION, 3),
    tutorial(793, "Gathering without effort", "A forja come madeira e pedra. Toque em COLETA: o personagem corta e quebra sozinho o que estiver por perto — a engrenagem do botão escolhe o quê.", tut::AUTO_COLETA, 40, 800, 0, 0),
    tutorial_de(796, "The light in the stones", "O trovão deixou cristais azuis no relevo: é Energia, e ela não ocupa espaço na bolsa e é o que paga os seus pontos de atributo. Toque no passo que o caminho até um veio abre sozinho — junte o bastante pra gastar tudo o que os primeiros níveis te deram.", tut::COLETA_ENERGIA, crate::constants::ENERGIA_DO_TUTORIAL, 40, 900, item_id::HEALTH_POTION, 3),
    tutorial(795, "What the level gave you", "Cada ponto de atributo custa Energia — a mesma dos cristais azuis do relevo. Abra Menu › Personagem › Ficha e coloque um ponto no atributo que combina com a sua arma: FOR bate mais forte, DES acerta mais, INT move a magia. Se faltar Energia, quebre um cristal e volte.", tut::PONTO_ATRIBUTO, 20, 400, item_id::HEALTH_POTION, 3),
    coletar_com(704, "Firewood for the forge", "A forja da vila come madeira dia e noite. Derrube 8 árvores — é da árvore que sai toda a madeira da ilha. O Ferreiro paga em Darksteel, o metal escuro que toda peça pede.", alvo_de_coleta::ARVORE, 8, 60, 2_000, item_id::DARKSTEEL, 200, 0, 0),
    coletar_com(705, "The singing stone", "As pedras da ilha zumbem com o trovão. Quebre 10 pedras em qualquer veio — é da pedra que saem o Aço e o Darksteel de toda peça. A mineradora completa o seu Aço.", alvo_de_coleta::PEDRA, 10, 80, 4_000, item_id::STEEL, 30, 0, 0),
    falar_com_dois(706, "The metal of the storm", "Leve o que ouviu nas pedras ao Ferreiro. Ele sabe o que o metal carrega — e guarda o couro e o cobre que faltam para quem vai forjar.", Papel::Ferreiro, 60, 4_000, item_id::COPPER, 300, item_id::HIDE, 1),
    // O PET SAI DAQUI, e o lugar não é arbitrário.
    //
    // O dono: "faz uma das missões iniciais, tipo nível 6, dar um pergaminho
    // de invocação de pet, porque sem pet não coleta nada". Esta é a missão
    // que ANUNCIA o farm — a descrição dela já diz "depois disso, tudo isso
    // se farma". Entregar aqui a ferramenta que torna o farm possível fecha o
    // sentido: o passo seguinte da história pede caçar e colher, e até agora
    // o jogador não tinha com o quê.
    QuestDef {
        reward_item: item_id::PERGAMINHO_INVOCA_PET,
        reward_item_qty: 1,
        ..criar(707, "Your first piece", "Você tem tudo o que a Armadura pede: o couro do Ferreiro, Aço, Quintessência, Berloque, Darksteel e cobre. Abra o Craft e crie sua primeira armadura. Depois disso, tudo isso se farma: pedra, árvore, bicho e chefe — e o pergaminho que o Ferreiro te dá chama quem colhe por você.", 100, 6_000)
    },
    cacar(708, "Bears on the slope", "The bears came down from the slopes chasing the smell of thunder. Defeat 4 bears.", alvo_de_mob(mob_kind::URSO), 4, 120, 6_500, item_id::HEALTH_POTION),
    tutorial(794, "The map shows the way", "Toque no minimapa para abrir o mapa da ilha e toque num lugar: o personagem vai sozinho até lá. Ao concluir, abra o Pergaminho de Invocação: Montaria na bolsa, equipe a montaria e use o botão Montar para viajar mais rápido.", tut::MAPA_IR, 60, 1_500, item_id::PERGAMINHO_INVOCA_MONTARIA, 1),
    QuestDef {
        reward_item: item_id::PERGAMINHO_TELEPORTE,
        reward_item_qty: 3,
        ..ir(709, "The lookout of the Grove", "Suba ao ponto mais alto da ilha. De lá se vê o olho da tempestade — e, lá embaixo, o casco do naufrágio encalhado.", ponto::MIRANTE, 150, 8_500)
    },
    // THE CELLAR KEY. Since 29/09/2026 a Porão is a door that only opens with
    // a crafted key (`shared::porao`), and the story sent the player to the
    // door with no word about it. The owner: "this mission need to have a
    // previous mission ... craft the dungeon cellar key, which includes
    // gather the materials and craft the key".
    //
    // The two gathering steps PAY the whole recipe (78 wood, 42 grey Steel):
    // the armour craft (707) may have eaten every material the player had,
    // and a story step that waits on unannounced farming is a wall.
    // `os_passos_da_chave_pagam_a_receita` measures it against the real
    // recipe. Ids 834-836 (`PASSOS_DA_CHAVE_DO_PORAO`), inserted without
    // renumbering.
    //
    // 15/11/2026: 834 and 835 became `ter` ("have N in the bag") instead of
    // "fell 6 trees" / "break 6 stones" — whoever already holds the recipe
    // goes straight to the craft (`CHAVES_DA_HISTORIA`). They still pay the
    // recipe back, so the armour craft eating the materials is no wall.
    ter(834, "Wood for the cellar key", "The cellar hatch is barred with a Morganeer lock, and only a key cut for it will turn. The key is made in Craft from wood and grey Steel. Have 78 Wood T1 in your bag: fell the trees at the edge of town, where no beast roams. If you already carry it, the step passes at once. The step pays it back when it closes.", item_id::WOOD_T1, 78, 80, 2_000),
    ter(835, "Steel for the cellar key", "Now the metal: have 42 grey Steel in your bag. Break stones in any vein — Steel comes out of the stone. If you already carry it, the step passes at once. The step pays it back when it closes.", CINZA, 42, 80, 2_000),
    criar_chave(PASSO_DA_CHAVE_DO_PORAO, "The Shipwreck Cellar Key", "You have the wood and the Steel. Open Menu › Craft and create the Shipwreck Cellar Key. It opens the hatch of the wreck, and the door keeps it: one key, one run.", CHAVE_DO_NAUFRAGIO, 100, 3_000),
    // 15/11/2026 (owner: "tem que dar uns summons de key de graça na
    // quest de história"): 3 Key Summon scrolls per island's dungeon step.
    QuestDef {
        reward_item2: item_id::PERGAMINHO_INVOCA_CHAVE,
        reward_item2_qty: 3,
        ..dungeon(710, "The shipwreck cellar", "Do mirante você viu o casco. Os Morganeers fizeram do porão um esconderijo, e quem manda lá dentro carrega chave no bolso — chefe de dungeon larga chave bem mais que chefe de campo. Com a chave do porão na bolsa, toque no passo (ou em Dungeons, no Menu), use \"Ir para o portal\" e limpe o Porão do Naufrágio. Sozinho dá.", 1, 300, 19_000, item_id::GREATER_HEAL, 5)
    },
    refinar(711, "Fire in the forge", "A weak piece won't survive the storm. Try refining a piece at the Forge.", 1, 150, 20_000),
    cacar(712, "Morgan's gunmen", "Pistoleiros dos Morganeers rondam a mata atrás das pedras do farol. Derrote 6 deles.", alvo_de_mob(mob_kind::PISTOLEIRO), 6, 200, 30_000, item_id::GREATER_HEAL),
    QuestDef {
        reward_item: item_id::PERGAMINHO_TELEPORTE,
        reward_item_qty: 3,
        ..ir(713, "The port road", "The Peacemain guard the port. Follow the road to the quay yard.", ponto::PORTO, 150, 37_500)
    },
    falar(714, "The Harbour Captain", "The Captain knows why the lighthouses go dark. Talk to him at the port.", Papel::Estaleiro, 200, 57_500, item_id::GREATER_HEAL, 3),
    cacar(715, "Claws on the road to the quay", "Tigres cercam a estrada dos carregadores e ninguém passa com carga. Derrote 5 — deles se tira a Quintessência, que toda armadura pede e a pedra dá a conta-gotas.", alvo_de_mob(mob_kind::TIGRE), 5, 250, 90_000, item_id::GREATER_HEAL),
    ir(716, "The quay at dawn", "Go to the end of the quay: the Captain promised to show the island route.", ponto::CAIS, 200, 120_000),
    // The Smuggler's Cellar key (`CHAVES_DA_HISTORIA`).
    ter(920, "Wood for the smuggler's key", "The Smuggler's Cellar opens only with its own key, made in Craft from wood and green Steel. Have 113 Wood T1 in your bag: fell trees on the Grove. If you already carry it, the step passes at once. The step pays it back when it closes.", item_id::WOOD_T1, 113, 200, 3_000),
    ter(921, "Steel for the smuggler's key", "Now the metal: have 67 green Steel in your bag. Green comes out of green stones and better ones. If you already carry it, the step passes at once. The step pays it back when it closes.", VERDE, 67, 200, 3_000),
    criar_chave(922, "The Smuggler's Cellar Key", "Open Menu › Craft and create the Smuggler's Cellar Key. The door under the quay keeps it: one key, one run.", CHAVE_DA_ADEGA, 250, 4_000),
    // 8_500 de cobre e 205_500 de XP desde 15/11/2026: os 8_000 de cobre e
    // os 108_000 de XP dos passos da ilha (718, 799-802) vieram pra ca', e as
    // 4 pocoes tambem (5 + 4 = 9).
    // 15/11/2026 (owner: "tem que dar uns summons de key de graça na
    // quest de história"): 3 Key Summon scrolls per island's dungeon step.
    QuestDef {
        reward_item2: item_id::PERGAMINHO_INVOCA_CHAVE,
        reward_item2_qty: 3,
        ..dungeon(717, "The smuggler's cellar", "Antes de zarpar, o Capitão quer o porto limpo: os contrabandistas de Morgan guardam pedra do farol numa adega sob o cais. Toque no passo (ou em Dungeons, no Menu) e limpe a Adega do Contrabandista.", 2, 8_500, 205_500, item_id::GREATER_HEAL, 9)
    },
    // 15/11/2026: aqui ficavam a escritura da ilha (718) e o tutorial da
    // propria ilha (799-802). A Minha Ilha saiu do jogo e os cinco passos
    // sairam junto (`PASSOS_REMOVIDOS`, que move quem estava neles pra trava
    // logo abaixo). O XP, o cobre e as pocoes deles foram pro 717, que vem
    // antes da trava: e' esse XP que leva o jogador ate' o nivel dela. A
    // madeira (80) nao foi: era o material da primeira obra da ilha.
    nivel(TRAVA_DO_BARCO, "Reach level 36", 20),
    viajar(719, "Bound for the Glacier", "The Glacier's lighthouse still shines, but only just. Step into the Island Portal in the town square to travel to the Glacier.", 1, 400, 1_500),
    // ═════════════ II · O Farol Congelado (Geleira, 15–30) ═════════════
    falar(720, "Bone-cracking cold", "You've arrived on the Glacier through the Island Portal. Go down to the port and talk to the Harbour Captain.", Papel::Estaleiro, 200, 1_200, item_id::GREATER_HEAL, 2),
    // THE SEA, taught in the story (owner, 30/11/2026): sailing, the sea's
    // chests and creatures, the islets and FREIGHT — the best-paid trip in
    // the game, and the one that makes you a target.
    tutorial(935, "Your own sails", "The Sloop is yours. Talk to the Harbour Captain, open the Shipyard and tap Set Sail: the open sea is between every island.", tut::ZARPAR, 600, 5_000, 0, 0),
    tutorial(936, "Flotsam", "Chests drift along the sea routes: Darksteel, Wreck Planks and copper for whoever gets there first. Sail up to one and open it.", tut::BAU_DO_MAR, 800, 6_000, 0, 0),
    tutorial(937, "Cannon fire", "Sea creatures hunt the routes. Select one and tap COMBAT: the ship steers around it and fires its cannons on its own. Sink one.", tut::CACA_DO_MAR, 800, 7_000, 0, 0),
    tutorial(938, "Land ho", "Islets with a flag rise from the dangerous waters. Beach your ship on one and tap Go ashore: clans claim them, and anyone can gather there.", tut::DESEMBARQUE, 800, 6_000, 0, 0),
    tutorial(939, "Paying cargo", "Back at a dock, open the Shipyard › Freight and load a freight. It pays gold and a big slice of XP on delivery, but while it is on your deck ANY player at sea may attack you, and sinking you takes it.", tut::FRETE_PEGAR, 600, 5_000, 0, 0),
    tutorial(940, "Deliver by sea", "Freight only travels by sea: the Island Portal refuses a loaded ship. Sail to its island and dock there. If someone takes it, the Captain loads you another.", tut::FRETE_ENTREGAR, 1_500, 12_000, 0, 0),
    tutorial(797, "The first waking", "A Energia que você juntou no Bosque não é só brilho: ela desperta o que você já sabe. Abra Menu › Personagem › Habilidades, escolha uma das suas e suba um tier.", tut::EVOLUIR_SKILL, 200, 3_000, 0, 0),
    // What is not obvious is taught in the story (owner, 30/11/2026).
    tutorial(804, "The board of every day", "The Master pins new contracts every day: they pay the Experience, Fortune and Luck Potions that speed everything up, and the boss and dungeon ones pay a good slice of a level. Open Menu › Dailies.", tut::DIARIAS, 250, 1_500, 0, 0),
    falar(721, "Tavern tales", "The one who knows about the Morganeers in the snow is the Innkeeper. Buy his ear.", Papel::Taberna, 200, 1_300, item_id::GREATER_MANA, 2),
    cacar(722, "Owlbear cubs in the snow", "Starving owlbears are attacking the ice trails. Defeat 6.", alvo_de_mob(mob_kind::OWLBEAR), 6, 300, 1_800, item_id::GREATER_HEAL),
    coletar(723, "Ice that holds thunder", "The Glacier's stone traps lightning. Break 20 rocks.", 20, 300, 2_000, VERDE, 4),
    falar(724, "The shard of ice", "Show the Appraiser what you found in the stones.", Papel::Identificador, 250, 2_000, item_id::GREATER_MANA, 2),
    ir(725, "The frozen lighthouse", "The Glacier's lighthouse stands high up. Climb to the island's lookout.", ponto::MIRANTE, 350, 2_600),
    nivel(726, "Reach level 39", 22),
    cacar(727, "Archers of the blizzard", "Morganeer archers are watching the lighthouse. Defeat 8.", alvo_de_mob(mob_kind::ARQUEIRO), 8, 400, 3_200, item_id::GREATER_HEAL),
    criar(728, "A shell against the cold", "Create a new piece in Craft for the cold that's coming.", 350, 3_000),
    refinar(729, "Steel that will not break", "Try refining twice at the Forge.", 2, 400, 3_400),
    tutorial(798, "Nothing is wasted", "A piece you no longer wear is worth materials. Open your Bag, tap the spare grey piece you were just given and choose Salvage: you get back a fifth of its recipe's materials and a chance of its key. Salvaging what bosses and dungeons drop is the fastest road to purple and legendary gear.", tut::SALVAGE, 400, 3_200, 0, 0),
    falar(730, "Cloak of stormwool", "The Tailor sews with thread that holds the wind. Talk to him.", Papel::Alfaiate, 350, 3_200, item_id::GREATER_HEAL, 3),
    nivel(731, "Reach level 43", 25),
    tutorial(805, "To be reborn", "At level 100 you can be reborn: back to level 1 with +5% to every attribute for good, keeping all your gear, gold, pets and mounts. No piece has a level to wear, so your best gear works from level 1. Open Menu › Sheet and tap About rebirth.", tut::RENASCIMENTO, 400, 3_500, 0, 0),
    cacar(732, "Morgan's patrol", "The Morganeers are closing in on the island. Defeat 30 enemies of any kind.", 0, 30, 600, 4_500, item_id::GREATER_HEAL),
    ir(733, "The distant coast", "A Morganeer boat ran aground on the far coast. Go there.", ponto::COSTA, 500, 4_200),
    falar(734, "The map of the Waste", "The Cartographer at the port drew the route to the Waste. Fetch the map from him.", Papel::Cartografo, 450, 4_000, item_id::GREATER_MANA, 3),
    nivel(735, "Reach level 50", 30),
    ir(736, "Back to the quay", "With the map in hand, return to the port yard.", ponto::PORTO, 400, 4_000),
    viajar(737, "Bound for the Waste", "Use the Island Portal in town to travel to the Waste, where the third lighthouse was buried.", 2, 800, 6_000),
    // ═════════════ III · Areias que Gritam (Ermo, 28–42) ═════════════
    falar(738, "The heat of the Waste", "Sand as far as the eye can see. Look for the Quest Master in the square.", Papel::Missoes, 500, 5_500, item_id::GREATER_HEAL, 3),
    tutorial(941, "A captain's trade", "Freight is the best-paid trip in the archipelago: six a day, farther islands pay more. Load one at a Harbour Captain and deliver it by sea, eyes open for pirates.", tut::FRETE_ENTREGAR, 2_000, 15_000, 0, 0),
    falar(739, "Water and remedy", "Nobody crosses the dunes without water. Talk to the Alchemist.", Papel::Alquimista, 500, 5_500, item_id::GREATER_MANA, 3),
    cacar(740, "Mages of the sand", "Morganeer mages use the thunder trapped in the sand. Defeat 10.", alvo_de_mob(mob_kind::MAGO), 10, 700, 7_500, item_id::GREATER_HEAL),
    coletar(741, "Lightning glass", "Where lightning strikes, sand turns to stone. Break 25 rocks.", 25, 700, 8_000, VERDE, 6),
    falar(742, "Blades of glass", "Take the glass to the Blacksmith. They say it cuts through storms.", Papel::Ferreiro, 600, 7_500, item_id::COPPER, 800),
    criar(743, "Weapon of the desert", "Create a new piece in Craft with what the Waste gave you.", 700, 8_500),
    nivel(744, "Reach level 58", 35),
    ir(745, "The buried lighthouse", "The Waste's lighthouse sits atop the dunes. Climb to the lookout.", ponto::MIRANTE, 900, 10_000),
    cacar(746, "The siege of the dunes", "The Morganeers want the lighthouse. Defeat 40 enemies.", 0, 40, 1_100, 12_000, item_id::GREATER_HEAL),
    refinar(747, "Tempered in the heat", "Try refining twice at the Forge.", 2, 900, 11_000),
    falar(748, "The dance of the storm", "The Trainer knows the footwork of those who fight inside the wind. Learn it from him.", Papel::Treinador, 900, 11_000, item_id::GREATER_HEAL, 3),
    nivel(749, "Reach level 66", 40),
    ir(750, "Morgan's shipwreck", "Morgan's flagship lies on the far coast. Go there.", ponto::COSTA, 1_100, 13_000),
    falar(751, "The Captain of the Waste", "At the port, the Captain says the last lighthouse is on the Plateau.", Papel::Estaleiro, 1_000, 12_000, item_id::GREATER_MANA, 3),
    viajar(752, "Bound for the Plateau", "Use the Island Portal in town to travel to the Plateau, close to the eye of the storm.", 3, 1_500, 18_000),
    // ═════════════ IV · O Coração da Tempestade (Planalto, 40–60) ═════════════
    falar(753, "Porto do Último Abrigo", "Bem-vindo ao Planalto da Tormenta. O Mestre de Missões do Último Abrigo prepara a expedição ao farol.", Papel::Missoes, 1_000, 14_000, item_id::GREATER_HEAL, 4),
    ir(855, "A estrada dos sentinelas", "Siga a estrada até as Encostas dos Sentinelas. Os campos de caça ficam ao lado do caminho.", crate::planalto::PONTO_BASE, 1_200, 90_000),
    cacar(754, "Sentinels of the Plateau", "Archers watch the cliffs. Defeat 12.", alvo_de_mob(mob_kind::ARQUEIRO), 12, 1_400, 18_000, item_id::GREATER_HEAL),
    coletar(755, "Skystone", "The Plateau's stones hold the strongest thunder. Break 30.", 30, 1_400, 19_000, AZUL, 4),
    falar(756, "The last rune", "The Appraiser reads the rune carved into the skystone.", Papel::Identificador, 1_200, 18_000, item_id::GREATER_MANA, 4),
    // 15/11/2026 (owner: "tem que dar uns summons de key de graça na
    // quest de história"): 3 Key Summon scrolls per island's dungeon step.
    QuestDef {
        reward_item2: item_id::PERGAMINHO_INVOCA_CHAVE,
        reward_item2_qty: 3,
        ..dungeon(856, "O sino dos ventos", "Recupere a runa do Mosteiro dos Ventos. Abra Dungeons e vença o Mosteiro; reúna um grupo se precisar.", 13, 2_000, 240_000, item_id::GREATER_HEAL, 8)
    },
    nivel(757, "Reach level 75", 45),
    ir(758, "O vale carregado", "Explore o Vale do Trovão. A tempestade carrega seus cristais por dez minutos a cada meia hora, alternando com a Forja Partida. O mapa marca o campo ativo.", crate::planalto::PONTO_BASE + 2, 1_800, 24_000),
    cacar(759, "Morgan's fleet", "The Morganeers' entire fleet has landed. Defeat 50 enemies.", 0, 50, 2_200, 30_000, item_id::GREATER_HEAL),
    criar(760, "Armour for the eye", "Create a new piece in Craft to face the eye of the storm.", 1_800, 26_000),
    refinar(761, "Thunder steel", "Try refining three times at the Forge.", 3, 2_000, 28_000),
    nivel(762, "Reach level 83", 50),
    ir(857, "A Forja Partida", "Siga a estrada até as ruínas da Forja Partida.", crate::planalto::PONTO_BASE + 3, 2_000, 150_000),
    dungeon(858, "O fogo do titã", "Vença a Forja do Titã pelo painel de Dungeons para recuperar o metal do farol.", 14, 3_000, 350_000, item_id::GREATER_HEAL, 10),
    // The 50-60 half (02/10/2026): its own id block (890-899), like 855-859.
    // The Thunder Vault key first (`CHAVES_DA_HISTORIA`).
    ter(923, "Wood for the vault key", "The Thunder Vault is a locked door, like every Porão. Its key asks for 402 Wood T3: fell trees along the first stretch of the Plateau's road. If you already carry it, the step passes at once. The step pays it back when it closes.", item_id::WOOD_T3, 402, 1_000, 30_000),
    ter(924, "Steel for the vault key", "Now the metal: have 311 blue Steel in your bag. Blue comes out of blue and purple stones. If you already carry it, the step passes at once. The step pays it back when it closes.", AZUL, 311, 1_000, 30_000),
    criar_chave(925, "The Thunder Vault Key", "Open Menu › Craft and create the Thunder Vault Key. The vault keeps it: one key, one run.", CHAVE_DO_COFRE, 1_200, 40_000),
    // 15/11/2026 (owner: "tem que dar uns summons de key de graça na
    // quest de história"): 3 Key Summon scrolls per island's dungeon step.
    QuestDef {
        reward_item2: item_id::PERGAMINHO_INVOCA_CHAVE,
        reward_item2_qty: 3,
        ..dungeon(890, "The sealed vault", "Lightning sealed a vault under the Plateau. Clear the Thunder Vault from the Dungeons panel.", 5, 3_000, 300_000, item_id::GREATER_HEAL, 8)
    },
    falar(763, "A toast to the lighthouses", "Three lighthouses shine again. The Innkeeper is pouring.", Papel::Taberna, 1_800, 26_000, item_id::GREATER_HEAL, 4),
    ir(764, "The eye on the horizon", "From the end of the quay you can see the eye of the storm turning. Go there.", ponto::CAIS, 2_000, 30_000),
    cacar_com(891, "The Primeval Owlbear", "The oldest owlbear of the Plateau nests in the Vale of Thunder. Defeat it — the map marks where. Bosses are fought in a party, and everyone nearby counts.", alvo_de_mob(17), 1, 3_000, 260_000, item_id::GREATER_HEAL, 6, 0, 0),
    nivel(765, "Reach level 91", 55),
    cacar_com(892, "The Thunderhide Behemoth", "A behemoth wrapped in lightning roams the ruins of the Broken Forge. Defeat it — the map marks where.", alvo_de_mob(22), 1, 3_400, 300_000, item_id::GREATER_HEAL, 6, 0, 0),
    cacar(766, "The beasts of the wind", "The beasts from the eye of the storm come down to the Plateau. Defeat 15 owlbears.", alvo_de_mob(mob_kind::OWLBEAR), 15, 2_600, 36_000, item_id::GREATER_HEAL),
    dungeon(893, "The Tempest Spire", "The storm has a voice: its Herald calls the lightning from a spire above the eye. Clear the Tempest Spire from the Dungeons panel.", 18, 4_000, 420_000, item_id::GREATER_HEAL, 10),
    ir(859, "O último farol", "Chegue ao Olho da Tempestade. O Arquimago guarda o campo ao lado do farol; a estrada permite explorar antes de enfrentá-lo.", crate::planalto::PONTO_BASE + 4, 3_000, 250_000),
    falar(767, "What lies beyond", "The Cartographer wants to draw what lies beyond the storm.", Papel::Cartografo, 2_400, 34_000, item_id::GREATER_MANA, 4),
    nivel(768, "Reach level 100", 60),
    cacar_com(894, "The Archmage of the Tempest", "The Archmage still holds the field beside the last lighthouse. Defeat him and the storm breaks.", alvo_de_mob(18), 1, 4_500, 450_000, item_id::GREATER_HEAL, 8, 0, 0),
    falar(769, "The Guardian's oath", "All four lighthouses shine. The Quest Master has an oath for you.", Papel::Missoes, 4_000, 50_000, item_id::GREATER_HEAL, 5),
    // ── The way up: Skyreach (levels 60-80, 02/10/2026) ──
    // A travel step closes its chapter, so it ends chapter IV. Chapter V has
    // its own id block (870-889): the regular ids must stay consecutive.
    viajar(870, "Bound for Skyreach", "Above the storm, islands float on the clouds. Use the Island Portal in town to travel to Skyreach.", 4, 4_000, 120_000),
    falar(871, "Above the storm", "Islands on the clouds, and a town of marble. The Quest Master of Cloudharbor wants to see you.", Papel::Missoes, 4_000, 140_000, item_id::GREATER_HEAL, 5),
    ir(872, "The first cloud path", "Walk the cloud path to Lantern Isle. Don't look down.", crate::celeste::PONTO_BASE + 1, 4_000, 150_000),
    cacar(873, "Wolves with wings", "Seraph wolves hunt along the cloud paths. Defeat 20 wolves.", alvo_de_mob(mob_kind::LOBO), 20, 4_500, 180_000, item_id::GREATER_HEAL),
    nivel(874, "Reach level 100+", 63),
    ter(926, "Wood for the reliquary key", "The seraphs sealed the Reliquary with a lock of their own. Its key asks for 583 Wood T4: the trees of Skyreach give it. If you already carry it, the step passes at once. The step pays it back when it closes.", item_id::WOOD_T4, 583, 2_000, 60_000),
    ter(927, "Steel for the reliquary key", "Now the metal: have 548 blue Steel in your bag. Blue comes out of blue and purple stones. If you already carry it, the step passes at once. The step pays it back when it closes.", AZUL, 548, 2_000, 60_000),
    criar_chave(928, "The Seraph Reliquary Key", "Open Menu › Craft and create the Seraph Reliquary Key. The temple keeps it: one key, one run.", CHAVE_DO_RELICARIO, 2_500, 80_000),
    dungeon(875, "The Seraph Reliquary", "The seraphs locked their relics under a temple. Clear the Seraph Reliquary from the Dungeons panel.", 6, 6_000, 700_000, item_id::GREATER_HEAL, 10),
    ir(876, "The cloud road", "Follow the cloud road to the Storm Gardens, where lightning feeds the flowers.", crate::celeste::PONTO_BASE + 8, 5_000, 220_000),
    cacar(877, "Wings of the storm", "Seraph archers guard the gardens and shoot whoever walks the clouds. Defeat 20 archers.", alvo_de_mob(mob_kind::ARQUEIRO), 20, 5_000, 240_000, item_id::GREATER_HEAL),
    falar(878, "Fighting on clouds", "The Trainer knows how to keep your footing where the ground is a cloud. Talk to him.", Papel::Treinador, 5_000, 220_000, item_id::GREATER_MANA, 5),
    nivel(879, "Reach level 100+", 70),
    dungeon(880, "The Cathedral of Clouds", "A seraph turned on the city and holds its cathedral. Clear the Cathedral of Clouds from the Dungeons panel.", 16, 8_000, 1_100_000, item_id::GREATER_HEAL, 12),
    cacar(881, "The beasts of the wind", "Winged owlbears nest on the high islands. Defeat 20 owlbears.", alvo_de_mob(mob_kind::OWLBEAR), 20, 6_000, 320_000, item_id::GREATER_HEAL),
    nivel(882, "Reach level 100+", 75),
    dungeon(883, "The Pegasus Aerie", "The storm-born pegasus leads its herd from the aerie. Clear the Pegasus Aerie from the Dungeons panel.", 17, 10_000, 1_500_000, item_id::GREATER_HEAL, 15),
    ir(884, "The Throne of the Sky", "Reach the Throne of the Sky, the highest island. Its keeper waits by the ruined temple.", crate::celeste::PONTO_BASE + 11, 8_000, 420_000),
    falar(885, "The runes of the throne", "The Appraiser wants to read the runes of the sky temple before anyone else.", Papel::Identificador, 8_000, 420_000, item_id::GREATER_MANA, 6),
    nivel(886, "Reach level 100+", 80),
    falar(887, "The keeper's oath", "The city above the storm has a keeper again. The Quest Master has an oath for you.", Papel::Missoes, 12_000, 600_000, item_id::GREATER_HEAL, 10),
    // ── Kōgen-tō (levels 80-100, 03/10/2026) ──
    // The travel step closes chapter V; chapter VI has its own block (950-973).
    viajar(888, "Bound for Kōgen-tō", "Past the storm's edge a city glows all night over the sea. Use the Island Portal in Cloudharbor to travel to Kōgen-tō.", 5, 12_000, 700_000),
    falar(950, "The city that never sleeps", "Neon, rain and machines. Kōgen-tō's Quest Master waits in the Docks square.", Papel::Missoes, 12_000, 900_000, item_id::GREATER_HEAL, 10),
    ir(951, "The scramble", "Walk north into Shibuya, to the crossing where every street meets.", crate::kogen::PONTO_BASE + 1, 12_000, 950_000),
    cacar(952, "Hounds of steel", "Mech Hounds patrol the streets in packs. Defeat 25 hounds.", alvo_de_mob(mob_kind::LOBO), 25, 13_000, 1_100_000, item_id::GREATER_HEAL),
    ter(929, "Wood for the foundry key", "The Foundry's portal opens with a key, like every Porão. It asks for 734 Wood T4: fell trees in Kōgen-tō's parks. If you already carry it, the step passes at once. The step pays it back when it closes.", item_id::WOOD_T4, 734, 6_000, 200_000),
    ter(930, "Steel for the foundry key", "Now the metal: have 893 blue Steel in your bag. Blue comes out of blue and purple stones. If you already carry it, the step passes at once. The step pays it back when it closes.", AZUL, 893, 6_000, 200_000),
    criar_chave(931, "The Robot Foundry Key", "Open Menu › Craft and create the Robot Foundry Key. The portal keeps it: one key, one run.", CHAVE_DA_FUNDICAO, 7_000, 250_000),
    dungeon(953, "The Robot Foundry", "The machines are built under Shibuya. Take the Foundry's portal by the station and shut the line down.", 7, 18_000, 2_200_000, item_id::GREATER_HEAL, 15),
    nivel(954, "Reach level 100+", 85),
    cacar_com(955, "Titan Mk-I", "A construction titan has gone feral in a Shibuya plaza. Defeat it — the map marks where. Bosses are fought in a party, and everyone nearby counts.", alvo_de_mob(63), 1, 20_000, 2_600_000, item_id::GREATER_HEAL, 10, 0, 0),
    ir(956, "The shrine forest", "Past Harajuku the Meiji Shrine forest is dark and full of nests. Go there.", crate::kogen::PONTO_BASE + 2, 14_000, 1_300_000),
    cacar(957, "Volt Panthers", "Panthers of copper and lightning hunt between the trees. Defeat 25 panthers.", alvo_de_mob(mob_kind::TIGRE), 25, 15_000, 1_500_000, item_id::GREATER_HEAL),
    falar(958, "Fighting machines", "Robots don't flinch. The Trainer knows where to hit them. Talk to him.", Papel::Treinador, 15_000, 1_400_000, item_id::GREATER_MANA, 10),
    nivel(959, "Reach level 100+", 88),
    dungeon(960, "The Undercity Line", "Something lives in the old subway under the city. Clear the Undercity Line from the Dungeons panel.", 8, 22_000, 3_000_000, item_id::GREATER_HEAL, 15),
    ir(961, "Kabukicho", "North, into the neon alleys of Kabukicho, where every sign is lit and nobody sleeps.", crate::kogen::PONTO_BASE + 3, 16_000, 1_700_000),
    cacar(962, "Laser Sentries", "Sentries guard the alleys and shoot whoever walks them. Defeat 25 sentries.", alvo_de_mob(mob_kind::ARQUEIRO), 25, 17_000, 1_900_000, item_id::GREATER_HEAL),
    nivel(963, "Reach level 100+", 92),
    cacar_com(964, "The Neon Kaiju", "Under the neon the kaiju the signs advertised has woken. Defeat it in its plaza — the map marks where.", alvo_de_mob(64), 1, 24_000, 3_400_000, item_id::GREATER_HEAL, 12, 0, 0),
    ir(965, "The towers", "West of the station the Nishi-Shinjuku towers rise into the clouds. Walk to the Cocoon Tower.", crate::kogen::PONTO_BASE + 4, 18_000, 2_100_000),
    cacar(966, "Tesla Units", "The towers' guards throw lightning. Defeat 25 Tesla Units.", alvo_de_mob(mob_kind::MAGO), 25, 19_000, 2_300_000, item_id::GREATER_HEAL),
    nivel(967, "Reach level 100+", 95),
    dungeon(968, "The Kōgen Tower", "Six floors of machines between you and the roof. Climb the Kōgen Tower from the Dungeons panel; the sovereign waits on top.", 9, 30_000, 4_200_000, item_id::GREATER_HEAL, 20),
    ir(969, "The Tocho", "Every robot answers to something in the Tocho plaza. Go there.", crate::kogen::PONTO_BASE + 5, 20_000, 2_600_000),
    nivel(970, "Reach level 100+", 98),
    // The Neon Spire (`kogen::paradas_da_espiral`): the map's own dungeon.
    ir(974, "The Neon Spire", "On the north-west shore a spire winds up into the clouds, its ramp crawling with machines. Walk to its foot.", crate::kogen::PONTO_BASE + 8, 22_000, 2_700_000),
    cacar_com(975, "The Sky Dragon Mech", "Climb the Neon Spire past the guard on every lap — or drop a lap if it goes wrong — and defeat the dragon on its roof. It drops chests where it falls.", alvo_de_mob(crate::bosses::DRAGAO_DA_ESPIRAL), 1, 36_000, 5_000_000, item_id::GREATER_HEAL, 15, 0, 0),
    cacar(971, "The last patrol", "The Overseer's guard holds the towers. Defeat 40 machines of any kind.", 0, 40, 22_000, 2_800_000, item_id::GREATER_HEAL),
    cacar_com(972, "The Overseer Unit", "The city's own overseer stands before the Tocho. Defeat it, and Kōgen-tō sleeps for the first time.", alvo_de_mob(65), 1, 40_000, 6_000_000, item_id::GREATER_HEAL, 20, 0, 0),
    falar(973, "The last oath", "The city that never sleeps is quiet. The Quest Master has one last oath for you.", Papel::Missoes, 50_000, 8_000_000, item_id::GREATER_HEAL, 20),
    // Abyssia: the submarine departs from Kōgen-tō's docks.
    viajar(980, "Dive to Abyssia", "Use the Island Portal in Kōgen-tō to descend to Abyssia, the bubble kingdom.", 6, 24_000, 3_000_000),
    falar(981, "The kingdom below", "Speak to Abyssia's Quest Master in the kingdom square.", Papel::Missoes, 25_000, 3_200_000, item_id::GREATER_HEAL, 12),
    ir(982, "The kelp forest", "Leave the bubble and follow the seafloor path into the Kelp Forest.", crate::abissal::PONTO_BASE + 1, 26_000, 3_400_000),
    cacar(983, "Reef predators", "Defeat 25 Reef Sharks in the Kelp Forest.", alvo_de_mob(70), 25, 28_000, 3_600_000, item_id::GREATER_HEAL),
    nivel(984, "Reach level 100+", 105),
    cacar_com(985, "The Sea King", "Find and defeat the Sea King at the edge of the kelp.", alvo_de_mob(crate::bosses::REI_DO_MAR), 1, 35_000, 4_200_000, item_id::GREATER_HEAL, 15, 0, 0),
    ter(932, "Wood for the galleon key", "The wreck's portal is a locked door. Its key asks for 862 Wood T4: fell trees in Abyssia. If you already carry it, the step passes at once. The step pays it back when it closes.", item_id::WOOD_T4, 862, 12_000, 400_000),
    ter(933, "Steel for the galleon key", "Now the metal: have 1049 blue Steel in your bag. Blue comes out of blue and purple stones. If you already carry it, the step passes at once. The step pays it back when it closes.", AZUL, 1049, 12_000, 400_000),
    criar_chave(934, "The Sunken Galleon Key", "Open Menu › Craft and create the Sunken Galleon Key. The wreck keeps it: one key, one run.", CHAVE_DO_GALEAO, 14_000, 500_000),
    dungeon(986, "The Sunken Galleon", "Enter the wreck's portal and clear the Sunken Galleon.", 19, 38_000, 4_500_000, item_id::GREATER_HEAL, 15),
    ir(987, "The shipwreck graveyard", "Follow the path to the Shipwreck Graveyard.", crate::abissal::PONTO_BASE + 2, 30_000, 3_800_000),
    cacar(988, "The drowned crew", "Defeat 30 Triton Guards among the wrecks.", alvo_de_mob(71), 30, 32_000, 4_000_000, item_id::GREATER_HEAL),
    nivel(989, "Reach level 100+", 110),
    dungeon(990, "Coral Palace Vaults", "Return to the kingdom and clear the Coral Palace Vaults.", 21, 45_000, 5_000_000, item_id::GREATER_HEAL, 18),
    ir(991, "The lantern trench", "Walk out to the Lantern Trench, where the seafloor falls away.", crate::abissal::PONTO_BASE + 3, 36_000, 4_300_000),
    cacar(992, "Light in the dark", "Defeat 30 Merfolk Mages in the trench.", alvo_de_mob(75), 30, 40_000, 4_700_000, item_id::GREATER_HEAL),
    cacar_com(993, "The Kraken", "Defeat the Kraken in its trench arena.", alvo_de_mob(crate::bosses::CARANGUEJO_TITA), 1, 52_000, 6_000_000, item_id::GREATER_HEAL, 20, 0, 0),
    nivel(994, "Reach level 100+", 115),
    ir(995, "The abyss rim", "Reach the Abyss Rim beyond the trench.", crate::abissal::PONTO_BASE + 4, 42_000, 5_100_000),
    cacar_com(996, "The ghost captain", "Defeat the Ghost Pirate Captain at the great wreck.", alvo_de_mob(79), 1, 58_000, 6_500_000, item_id::GREATER_HEAL, 20, 0, 0),
    dungeon(997, "The Abyss", "Descend through every floor of The Abyss dungeon.", 22, 65_000, 7_000_000, item_id::GREATER_HEAL, 20),
    nivel(998, "Reach level 100+", 120),
    cacar_com(999, "The Abyssal Leviathan", "Defeat the Leviathan at the outer rim and return to the kingdom.", alvo_de_mob(crate::bosses::LEVIATA), 1, 80_000, 10_000_000, item_id::GREATER_HEAL, 25, 0, 0),
];

// ─────────────────────────── consultas ───────────────────────────

/// Quantos passos escritos existem.
pub fn total_escritos() -> u32 {
    PASSOS.len() as u32
}

/// `id` e' um passo da historia (escrito ou cronica)?
pub fn e_da_historia(id: u16) -> bool {
    id >= PRIMEIRO_ID_DO_EPILOGO || PASSOS.iter().any(|d| d.id == id)
}

/// O id do passo de indice `i`. `None` so' depois do ultimo id de cronica.
///
/// Os escritos andam pela POSICAO na lista, nao por `PRIMEIRO_ID + i`: e' o
/// que deixa os tutoriais (790+) entrarem no meio do capitulo I sem mudar o
/// id de passo nenhum. O jogador guarda o INDICE (a linha marcadora), entao
/// inserir passo desloca quem ja' passou dali — pro personagem novo, nada.
pub fn id_do_passo(i: u32) -> Option<u16> {
    let n = total_escritos();
    if i < n {
        return Some(PASSOS[i as usize].id);
    }
    let id = PRIMEIRO_ID_DO_EPILOGO as u32 + (i - n);
    (id <= u16::MAX as u32).then_some(id as u16)
}

/// O indice do passo `id`.
pub fn indice(id: u16) -> Option<u32> {
    if !e_da_historia(id) {
        return None;
    }
    if id >= PRIMEIRO_ID_DO_EPILOGO {
        return Some(total_escritos() + (id - PRIMEIRO_ID_DO_EPILOGO) as u32);
    }
    PASSOS.iter().position(|d| d.id == id).map(|i| i as u32)
}

/// A definicao do passo `id`, com vida estatica. As cronicas sao geradas uma
/// vez por id e guardadas: a mesma chamada devolve sempre a mesma referencia.
pub fn def_da_historia(id: u16) -> Option<&'static QuestDef> {
    let i = indice(id)?;
    if i < total_escritos() {
        return PASSOS.get(i as usize);
    }
    static CACHE: OnceLock<Mutex<HashMap<u16, &'static QuestDef>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()?;
    if let Some(d) = cache.get(&id) {
        return Some(d);
    }
    let d: &'static QuestDef = Box::leak(Box::new(cronica(i - total_escritos())?));
    cache.insert(id, d);
    Some(d)
}

/// O capitulo escrito do passo `id`, se for um — pela POSICAO: o capitulo
/// vai do indice do `primeiro` ao do `ultimo` (os tutoriais moram no meio).
pub fn capitulo_escrito(id: u16) -> Option<&'static Capitulo> {
    let i = indice(id).filter(|i| *i < total_escritos())?;
    CAPITULOS.iter().find(|c| {
        matches!((indice(c.primeiro), indice(c.ultimo)), (Some(a), Some(b)) if (a..=b).contains(&i))
    })
}

/// Os passos escritos de um capitulo, na ordem.
pub fn passos_do_capitulo(c: &Capitulo) -> &'static [QuestDef] {
    match (indice(c.primeiro), indice(c.ultimo)) {
        (Some(a), Some(b)) => &PASSOS[a as usize..=b as usize],
        _ => &[],
    }
}

/// Nome do capitulo do passo de indice `i` ("I · The Lighthouse of the Grove",
/// "Crônica 3").
pub fn nome_do_capitulo(i: u32) -> String {
    match id_do_passo(i).and_then(capitulo_escrito) {
        Some(c) => c.nome.to_string(),
        None => format!("Chronicles of the Storm · {}", numero_da_cronica(i)),
    }
}

/// Numero (1..) da cronica do indice `i` (so' faz sentido no epilogo).
pub fn numero_da_cronica(i: u32) -> u32 {
    i.saturating_sub(total_escritos()) / PASSOS_POR_CRONICA + 1
}

/// Em que ilha o passo `id` acontece. Cronica: em qualquer uma (`None`).
pub fn zona_do_passo(id: u16) -> Option<&'static str> {
    capitulo_escrito(id)
        .and_then(|c| crate::terreno::ARQUIPELAGO.get(c.ilha))
        .map(|d| d.zona)
}

// ─────────────────────────── epilogo ───────────────────────────

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// O passo `k` (0..) das Cronicas da Tempestade. Deterministico: so' depende
/// de `k`. Seis passos por cronica — cacar, quebrar pedra, criar, refinar, ir
/// a um ponto-chave e a trava de nivel (depois do teto, mais uma caca).
fn cronica(k: u32) -> Option<QuestDef> {
    let id = PRIMEIRO_ID_DO_EPILOGO as u32 + k;
    if id > u16::MAX as u32 {
        return None;
    }
    let id = id as u16;
    let c = k / PASSOS_POR_CRONICA;
    let n = c + 1;
    let j = k % PASSOS_POR_CRONICA;
    let gold = 3_000u32.saturating_add(600u32.saturating_mul(c));
    let xp = 40_000u64.saturating_add(8_000u64.saturating_mul(c as u64));
    // After the written story's last gate: 60 until Skyreach's chapter V
    // took the story to 80 (02/10/2026), and Kōgen-tō's chapter VI to 98
    // (03/10/2026) — so the chronicles start at the cap.
    let trava = 120u64 + 5 * n as u64;
    let escolhe = |v: &[&'static str]| v[(c as usize) % v.len()];
    let def = match j {
        0 => {
            let t = escolhe(&[
                "The endless hunt",
                "Beasts of the high tide",
                "The trail of thunder",
                "Shadows in the woods",
            ]);
            let q = 40 + 5 * (c % 12);
            QuestDef {
                title: leak(format!("Chronicle {n} · {t}")),
                desc: leak(format!("A tempestade não dorme e os bichos não param. Derrote {q} inimigos de qualquer tipo.")),
                ..cacar(id, "", "", 0, q, gold, xp, item_id::GREATER_HEAL)
            }
        }
        1 => {
            let t = escolhe(&[
                "Stones that sing",
                "The vein of the tempest",
                "Lightning ore",
            ]);
            let q = 30 + 2 * (c % 15);
            QuestDef {
                title: leak(format!("Chronicle {n} · {t}")),
                desc: leak(format!(
                    "The lighthouses drink thunderstone. Break {q} rocks at any vein."
                )),
                ..coletar(id, "", "", q, gold, xp, AZUL, 4 + (c % 4) as u16)
            }
        }
        2 => {
            let t = escolhe(&["A piece for the journey", "Iron forged in the wind"]);
            QuestDef {
                title: leak(format!("Chronicle {n} · {t}")),
                desc: "The guardians need new gear. Create a piece in Craft.",
                ..criar(id, "", "", gold, xp)
            }
        }
        3 => {
            let t = escolhe(&["A hotter fire", "The gleam of steel"]);
            let vezes = 1 + (c % 3);
            QuestDef {
                title: leak(format!("Chronicle {n} · {t}")),
                desc: leak(format!("Aço que enfrenta a tempestade é aço refinado. Tente refinar {vezes} vez(es) na Forja.")),
                ..refinar(id, "", "", vezes, gold, xp)
            }
        }
        4 => {
            let (p, t, d) = match c % 3 {
                0 => (
                    ponto::MIRANTE,
                    "Watch of the lookout",
                    "Climb to the lookout of whichever island you're on and check whether the lighthouse still shines.",
                ),
                1 => (
                    ponto::COSTA,
                    "The distant coast",
                    "Strange boats are circling the island's far coast. Go and look.",
                ),
                _ => (
                    ponto::CAIS,
                    "Signs on the quay",
                    "The Captain lit a signal at the end of the quay. Go to him.",
                ),
            };
            QuestDef {
                title: leak(format!("Chronicle {n} · {t}")),
                ..ir(id, "", d, p, gold, xp)
            }
        }
        _ => {
            if trava <= u32::MAX as u64 {
                let na_tela = crate::progressao::texto_de_nivel(trava as u32);
                QuestDef {
                    title: leak(format!("Chronicle {n} · Reach level {na_tela}")),
                    ..nivel(id, "", trava as u32)
                }
            } else {
                let q = 60;
                QuestDef {
                    title: leak(format!("Chronicle {n} · Guardian of the Storm")),
                    desc: leak(format!(
                        "At the roof of power, the watch never ends. Defeat {q} enemies."
                    )),
                    ..cacar(id, "", "", 0, q, gold, xp, item_id::GREATER_HEAL)
                }
            }
        }
    };
    Some(def)
}

// ─────────────────────────── falas ───────────────────────────

/// As falas do dialogo de um passo escrito com NPC (conversa e viagem).
pub fn falas(id: u16, m: u8) -> Option<Vec<&'static str>> {
    if !e_da_historia(id) {
        return None;
    }
    if m != momento::CONVERSA {
        return Some(vec![def_da_historia(id).map_or("…", |d| d.desc)]);
    }
    let f: &[&str] = match id {
        700 => &[
            "You're alive! The sea brought you in the night the lighthouse went dark.",
            "Há gerações quatro faróis de pedra-trovão seguram a Grande Tempestade longe das ilhas.",
            "O do Bosque se apagou. Os bichos enlouquecem e os Morganeers já sentiram o cheiro.",
            "First, look after yourself: the Alchemist has what you need.",
        ],
        701 => &[
            "The Master sent you? Then you're the castaway from the lighthouse.",
            "Sem poção, a mata engole qualquer um. Tome estas, e beba antes de cair — não depois.",
            "The wolves are behaving strangely. Go look at the trail, but carefully.",
        ],
        703 => &[
            "I heard about the wolves. Not bad for someone who washed up floating.",
            "Keep this: quintessence. No armour closes without it.",
            "A forja precisa de lenha e o Ferreiro paga bem por ela. Vá derrubar umas árvores.",
        ],
        706 => &[
            "A singing stone? Let me listen… That's thunder trapped in metal.",
            "That metal is what hardens the beasts. It also makes good armour.",
            "Toda peça pede um couro curtido para segurar o metal. Tome o meu — é o último, e some depois de uma forja.",
            "Another one only a boss will give up: the one in the Shipwreck Cellar carries a key in his pocket.",
            "Take the copper as well. With what you've gathered, that's an armour. Go to Craft.",
        ],
        714 => &[
            "So you saw the dark lighthouse from the lookout. I saw it too.",
            "Os Peacemain guardam os portos e os faróis. Os Morganeers querem a tempestade para eles.",
            "If the lighthouses fall, the storm swallows the islands one by one.",
            "Come to the end of the quay with me at dawn. I'll show you the route.",
        ],
        719 | 737 | 752 => &[
            "The portal is awake and the way is open.",
            "Step through. On the other side, report to the Harbour Captain at the port.",
            "May the lighthouses guide you.",
        ],
        720 => &[
            "Welcome to the Glacier's port. The road leads to the city.",
            "Our lighthouse still shines, but the ice is cracking the stone.",
            "The Innkeeper knows where the Morganeers hide in the snow.",
        ],
        721 => &[
            "Sit, warm your hands. Morganeers? They came in with the blizzard.",
            "The owlbear cubs come down the trails after them, starving.",
            "And the stone here traps lightning. That stone is what they want.",
        ],
        724 => &[
            "Let me see… This shard is a piece of the lighthouse.",
            "Someone is tearing stones out of the frozen lighthouse.",
            "Get up there before it falls.",
        ],
        730 => &[
            "Stormwool: thread that holds the wind. Not for just anyone.",
            "You saved our lighthouse. This cloak is on me.",
            "The Cartographer at the port has something for you.",
        ],
        734 => &[
            "The Waste lies to the south, past the sea of wet sand.",
            "The lighthouse there was buried. Morgan got there first.",
            "Take the map. Come back to the port when you're ready.",
        ],
        738 => &[
            "You reached the Waste alive. Few do.",
            "The lighthouse here is under the dunes, and Morgan's mages dig day and night.",
            "Talk to the Alchemist before you set foot on the sand.",
        ],
        739 => &[
            "Water, salt and remedy: that's what keeps a person alive out here.",
            "The mages use the thunder in the sand. Mind the lightning.",
            "Take this and go.",
        ],
        742 => &[
            "Lightning glass… Sharper than anything I've ever forged.",
            "With this you can cut through the storm's wind.",
            "Take copper and craft your weapon.",
        ],
        748 => &[
            "Whoever fights inside the wind cannot stand still.",
            "Move with the storm, not against it.",
            "You are ready for what comes next.",
        ],
        751 => &[
            "The lighthouse of the Waste shines again. I saw it from the sea.",
            "But the eye of the storm has moved closer to the Plateau.",
            "The last lighthouse is out there. I'll take you.",
        ],
        753 => &[
            "The air is thin up here. Breathe slowly.",
            "From here you can see the eye of the storm turning.",
            "The last lighthouse is the highest of them all. You'll need strength.",
        ],
        756 => &[
            "This rune reads: “whoever lights the lighthouse of the sky becomes a guardian”.",
            "Morgan read the same rune. He wants to be the guardian of the storm.",
            "Climb before he does.",
        ],
        763 => &[
            "Three lighthouses lit! The house buys this round.",
            "They say Morgan has landed with the entire fleet.",
            "Drink. Tomorrow the wind will blow hard.",
        ],
        767 => &[
            "Nobody has ever drawn what lies beyond the storm.",
            "With all four lighthouses lit, perhaps the sea will open.",
            "When you're ready, the Master is waiting for you.",
        ],
        871 => &[
            "You came up through the storm? Then the old charts were right.",
            "This city was built to keep the storm in check. The seraphs who kept it have turned wild.",
            "Walk the clouds, island by island. Each one higher than the last.",
        ],
        878 => &[
            "On a cloud the ground gives a little under every step.",
            "Plant your feet before you strike, and never fight with your back to the edge.",
            "The paths hold. It's the fear that makes people fall.",
        ],
        885 => &[
            "These runes are older than the lighthouses.",
            "They speak of a city that rose above the storm to keep it in check.",
            "If you hold the throne, the storm has a keeper again.",
        ],
        887 => &[
            "The lighthouses below, the city above. Both shine because of you.",
            "Take the keeper's oath: to hold the sky as long as there is wind.",
            "The clouds remember who walked them.",
        ],
        888 => &[
            "Kōgen-tō? Ha! Nobody goes there by boat, the sea is wrong around it.",
            "But my bus flies. Balloon, engine, a little science — mostly the science.",
            "Climb aboard. Hold on to something. Not the steering wheel.",
        ],
        950 => &[
            "You came through the Island Portal? Then you're braver than you look.",
            "This city never sleeps. The machines that built it never stopped building — and now they hunt.",
            "Start in Shibuya. Every street meets at the crossing, and so does every patrol.",
        ],
        958 => &[
            "A robot doesn't flinch, doesn't bleed and doesn't get tired.",
            "So hit the joints and the core, and never trade blows with a titan.",
            "When the ground lights up, move. That's all the warning a machine gives.",
        ],
        973 => &[
            "The Overseer is silent. For the first time, the city is dark.",
            "Lighthouses below, a city above the storm, and now the city that never slept.",
            "Take the last oath: to keep the lights on for those who still live here.",
        ],
        981 => &[
            "The sea above us is held back by the kingdom's bubble.",
            "Beyond it the kelp forest leads to wrecks, the trench and the rim.",
            "Keep your bubble helmet on and follow the lights home.",
        ],
        769 => &[
            "All four lighthouses shine. You did what no castaway ever has.",
            "But the storm does not die: it sleeps and it wakes.",
            "Take the Guardians' oath: to watch the lighthouses as long as there is wind.",
            "Your chronicles begin now.",
        ],
        _ => return Some(vec![def_da_historia(id).map_or("…", |d| d.desc)]),
    };
    Some(f.to_vec())
}

// ─────────────────────────── pontos-chave ───────────────────────────

/// Onde fica o ponto-chave `p` numa ilha. Funcao pura do relevo e da vila —
/// o servidor passa a `Ilha`, o teste passa o `Gerador`.
///
/// `cidade` e' o centro da praca; `porto` = (patio, ponta do cais); `raio_ilha`
/// em unidades; `altura`/`agua` na coordenada de mundo.
pub fn ponto_da_historia(
    p: u16,
    cidade: Option<glam::Vec2>,
    porto: Option<(glam::Vec2, glam::Vec2)>,
    raio_ilha: f32,
    altura: &dyn Fn(f32, f32) -> f32,
    agua: &dyn Fn(f32, f32) -> bool,
) -> Option<glam::Vec2> {
    use glam::Vec2;
    if let Some(q) = crate::celeste::ponto(p) {
        return Some(q);
    }
    if let Some(q) = crate::kogen::ponto(p) {
        return Some(q);
    }
    if let Some(q) = crate::abissal::ponto(p) {
        return Some(q);
    }
    let c = cidade?;
    if (crate::planalto::PONTO_BASE..crate::planalto::PONTO_BASE + 5).contains(&p) {
        let nivel = (altura(c.x, c.y) / crate::terreno::BLOCO).round() as i32 - 1;
        let plano = crate::planalto::Plano::novo(
            crate::terreno::Cidade::nova(
                c.x / crate::terreno::BLOCO,
                c.y / crate::terreno::BLOCO,
                nivel,
            ),
            None,
        );
        return Some(plano.regioes[(p - crate::planalto::PONTO_BASE) as usize].centro);
    }
    match p {
        ponto::CIDADE => Some(c),
        ponto::PORTO => porto.map(|x| x.0),
        ponto::CAIS => porto.map(|x| x.1),
        ponto::SAIDA => {
            let dir = porto
                .map(|x| (x.0 - c).normalize_or_zero())
                .filter(|d| *d != Vec2::ZERO)
                .unwrap_or(Vec2::X);
            let s = c + dir * (crate::terreno::Cidade::RAIO + 12.0);
            Some(if agua(s.x, s.y) { c } else { s })
        }
        ponto::MIRANTE => {
            // Grade grossa: o cume mais alto fora da cidade, dentro da ilha.
            let passos = 48i32;
            let lado = raio_ilha * 0.85;
            let mut melhor: Option<(f32, Vec2)> = None;
            for gz in -passos..=passos {
                for gx in -passos..=passos {
                    let q = Vec2::new(gx as f32, gz as f32) * (lado / passos as f32);
                    if q.length() > lado
                        || q.distance(c) < crate::terreno::Cidade::RAIO + 30.0
                        || agua(q.x, q.y)
                    {
                        continue;
                    }
                    let h = altura(q.x, q.y);
                    if melhor.is_none_or(|(m, _)| h > m) {
                        melhor = Some((h, q));
                    }
                }
            }
            melhor.map(|(_, q)| q)
        }
        ponto::COSTA => {
            // Em 24 rumos a partir da praca: a terra firme que vai mais longe.
            let mut melhor: Option<(f32, Vec2)> = None;
            for k in 0..24 {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                let dir = Vec2::new(a.cos(), a.sin());
                let mut ultima = c;
                let mut d = 6.0;
                while d < raio_ilha * 1.2 {
                    let q = c + dir * d;
                    if agua(q.x, q.y) {
                        break;
                    }
                    ultima = q;
                    d += 6.0;
                }
                // Um pouco pra dentro da beira: chegar sem molhar o pe'.
                let fim = c + (ultima - c) * 0.96;
                let dist = fim.distance(c);
                if melhor.is_none_or(|(m, _)| dist > m) {
                    melhor = Some((dist, fim));
                }
            }
            melhor.map(|(_, q)| q)
        }
        _ => None,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::terreno::{Gerador, ARQUIPELAGO, BLOCO, ESCALA_ALTURA};

    /// The story's level steps are titled on the SHOWN scale (15/11/2026),
    /// while `obj_count` keeps the internal level the server checks.
    #[test]
    fn titulo_da_trava_fala_o_nivel_da_tela() {
        for d in PASSOS
            .iter()
            .filter(|d| d.obj_kind == objective_kind::NIVEL)
        {
            assert_eq!(
                d.title,
                format!(
                    "Reach level {}",
                    crate::progressao::texto_de_nivel(d.obj_count)
                ),
                "{}",
                d.id
            );
        }
    }

    #[test]
    fn ids_seguidos_e_capitulos_cobrem_tudo() {
        let mut vistos = std::collections::HashSet::new();
        let mut escrito = PRIMEIRO_ID;
        for d in PASSOS.iter() {
            assert!(vistos.insert(d.id), "{} repetido", d.id);
            if d.id == TRAVA_DO_BARCO {
                assert_eq!(d.obj_kind, objective_kind::NIVEL);
            } else if (PRIMEIRO_ID_TUTORIAL..=ULTIMO_ID_TUTORIAL).contains(&d.id)
                || IDS_DO_MAR.contains(&d.id)
            {
                assert_eq!(
                    d.obj_kind,
                    objective_kind::TUTORIAL,
                    "{} na faixa de tutorial",
                    d.id
                );
            } else if (855..=859).contains(&d.id) || (890..=899).contains(&d.id) || d.id == 870 {
                assert_eq!(zona_do_passo(d.id), Some(crate::planalto::ZONA));
            } else if (871..=889).contains(&d.id) {
                assert_eq!(zona_do_passo(d.id), Some(crate::celeste::ZONA));
            } else if (950..=980).contains(&d.id) {
                assert_eq!(zona_do_passo(d.id), Some(crate::kogen::ZONA));
            } else if (981..=999).contains(&d.id) {
                assert_eq!(zona_do_passo(d.id), Some(crate::abissal::ZONA));
            } else if PASSOS_DA_CHAVE_DO_PORAO.contains(&d.id) {
                assert_eq!(zona_do_passo(d.id), Some("ilha_inicial"));
            } else if e_passo_de_chave(d.id) {
                // A key step lives on the island of the Porão it opens.
                let porao = CHAVES_DA_HISTORIA
                    .iter()
                    .find(|l| l[1..].contains(&d.id))
                    .unwrap()[0];
                assert_eq!(zona_do_passo(d.id), zona_do_passo(porao), "{}", d.id);
            } else {
                // Os de sempre seguem 700, 701, 702... com tutorial no meio.
                // Um id REMOVIDO (`PASSOS_REMOVIDOS`, a escritura 718) e' um
                // buraco de proposito: pula, sem renumerar ninguem.
                while sucessor_do_removido(escrito).is_some() {
                    escrito += 1;
                }
                assert_eq!(d.id, escrito, "passo fora de ordem");
                escrito += 1;
            }
            assert_eq!(indice(d.id).and_then(id_do_passo), Some(d.id));
            assert_eq!(d.source, quest_source::HISTORIA);
            assert!(
                crate::quests::QUESTS.iter().all(|q| q.id != d.id),
                "{} colide com uma missao",
                d.id
            );
            assert!(capitulo_escrito(d.id).is_some(), "{} sem capitulo", d.id);
            assert!(
                !d.title.is_empty() && !d.desc.is_empty(),
                "{} sem texto",
                d.id
            );
        }
        assert_eq!(PASSOS.last().unwrap().id, CAPITULOS.last().unwrap().ultimo);
        let cobertos: usize = CAPITULOS.iter().map(|c| passos_do_capitulo(c).len()).sum();
        assert_eq!(cobertos, PASSOS.len(), "passo fora de capitulo");
        for c in CAPITULOS {
            let n = passos_do_capitulo(c).len();
            // O teto e' de LEGIBILIDADE — capitulos de tamanho parecido —, e
            // nao de balanceamento. Subiu duas vezes em 21/09/2026: pra 27
            // pela escritura da colonia e pra 32 pelo TUTORIAL DA ILHA, que o
            // dono pediu e que so' cabe aqui (a ilha se visita uma vez, no
            // meio do capitulo I, e e' a unica hora em que da' pra ensina-la).
            //
            // O capitulo I carrega onze tutoriais alem da historia, e e' por
            // isso que ele e' o maior. Os outros tres seguem entre 12 e 20 —
            // se algum deles chegar perto de 30, o teto nao e' o problema.
            //
            // 35 and 23 since 01/10/2026: the three Cellar key steps
            // (`PASSOS_DA_CHAVE_DO_PORAO`), which the owner asked for and
            // which only make sense right before the first Porão.
            //
            // 28 since 02/10/2026: chapter IV spans twenty levels (40-60), and
            // the owner asked for its 50-60 half to have content of its own —
            // the Thunder Vault, the Tempest Spire and three field bosses.
            //
            // 15/11/2026: the KEY steps of the later Porões
            // (`CHAVES_DA_HISTORIA`, three per Porão) count apart, like the
            // tutorials: they are the preparation the owner asked for before
            // every door, not more story. The first Porão's (834-836) keep
            // counting, as they did when the caps were set.
            let preparo =
                |d: &&QuestDef| e_passo_de_chave(d.id) && !PASSOS_DA_CHAVE_DO_PORAO.contains(&d.id);
            let n = n - passos_do_capitulo(c).iter().filter(preparo).count();
            let so_historia = passos_do_capitulo(c)
                .iter()
                .filter(|d| d.obj_kind != objective_kind::TUTORIAL)
                .filter(|d| !preparo(d))
                .count();
            assert!(
                (12..=35).contains(&n),
                "{}: {n} passos ({so_historia} de historia)",
                c.nome
            );
            assert!(
                so_historia <= 28,
                "{}: {so_historia} passos de HISTORIA — o capitulo ficou longo                  de verdade, e nao so' cheio de tutorial",
                c.nome
            );
        }
        assert!(!e_da_historia(ID_MARCO));
    }

    /// A MINHA ILHA SAIU (15/11/2026) e os passos dela nao voltam pela
    /// porta dos fundos: nenhum id removido e' passo, e todo removido aponta
    /// pra um passo que existe — no capitulo I, antes do barco pra Geleira,
    /// pra quem estava neles nao pular a viagem.
    #[test]
    fn os_passos_da_ilha_sairam_e_tem_sucessor() {
        for &(velho, novo) in PASSOS_REMOVIDOS {
            assert!(!e_da_historia(velho), "{velho} voltou pra historia");
            assert!(indice(velho).is_none());
            let i =
                indice(novo).unwrap_or_else(|| panic!("{velho} aponta pra {novo}, que nao existe"));
            assert!(
                i <= indice(CAPITULOS[0].ultimo).unwrap(),
                "{velho}: o sucessor caiu depois do barco"
            );
            assert_eq!(sucessor_do_removido(velho), Some(novo));
        }
        use crate::quests::tutorial as t;
        for acao in [
            t::COLONIA_PAINEL,
            t::COLONIA_ASSENTAMENTO,
            t::COLONIA_CONTRATAR,
            t::COLONIA_COLHER,
            t::COLONIA_RETIRAR,
        ] {
            assert!(
                !PASSOS
                    .iter()
                    .any(|d| d.obj_kind == objective_kind::TUTORIAL && d.obj_target == acao),
                "um passo da historia ainda pede a ilha ({acao})"
            );
        }
    }

    /// Travas crescem, ficam na faixa da ilha e nunca passam do teto; toda
    /// viagem leva pra ilha seguinte e fecha o capitulo.
    #[test]
    fn travas_e_viagens_coerentes() {
        let mut ultima = 0;
        for d in PASSOS {
            if d.obj_kind == objective_kind::NIVEL {
                assert!(d.obj_count > ultima, "{}: trava fora de ordem", d.id);
                ultima = d.obj_count;
                let ilha = &ARQUIPELAGO[capitulo_escrito(d.id).unwrap().ilha];
                assert!(
                    d.obj_count <= ilha.nivel.1 + 5 && d.obj_count >= ilha.nivel.0,
                    "{}: nivel {} fora da ilha {:?}",
                    d.id,
                    d.obj_count,
                    ilha.nivel
                );
            }
            if d.obj_kind == objective_kind::VIAGEM {
                let c = capitulo_escrito(d.id).unwrap();
                assert_eq!(d.id, c.ultimo, "viagem no meio do capitulo");
                assert_eq!(d.obj_target as usize, c.ilha + 1);
            }
        }
    }

    /// Todo passo escrito tem destino valido NA ilha dele: o NPC existe na
    /// vila, o bicho nasce na faixa de nivel, o ponto-chave cai em terra.
    #[test]
    fn todo_destino_escrito_existe_na_ilha() {
        for cap in CAPITULOS {
            let def = &ARQUIPELAGO[cap.ilha];
            let ger = Gerador::da_ilha(def);
            let papeis: Vec<u16> = ger.vila().npcs.iter().map(|n| n.papel as u16).collect();
            let porto = ger.vila().porto.as_ref().map(|p| (p.centro, p.ponta));
            let cidade = ger.cidade().map(|c| c.centro());
            let raio = def.raio_blocos as f32 * BLOCO;
            let altura = |x: f32, z: f32| ger.altura(x, z);
            let agua = |x: f32, z: f32| ger.altura(x, z) <= crate::terreno::NIVEL_DO_MAR + 0.01;
            let mut pontos: HashMap<u16, glam::Vec2> = HashMap::new();
            for d in passos_do_capitulo(cap) {
                let id = d.id;
                match d.obj_kind {
                    objective_kind::TALK => {
                        assert!(
                            papeis.contains(&d.obj_target),
                            "{id}: NPC {} nao existe na vila de {}",
                            d.obj_target,
                            def.zona
                        );
                        let f = falas(id, momento::CONVERSA).unwrap();
                        assert!(
                            !f.is_empty() && f[0] != d.desc,
                            "{id}: conversa sem falas escritas"
                        );
                    }
                    objective_kind::VIAGEM => {
                        let papel =
                            if crate::abissal::e_abissal(ARQUIPELAGO[d.obj_target as usize].zona) {
                                Papel::Submarino
                            } else if crate::kogen::e_kogen(ARQUIPELAGO[d.obj_target as usize].zona)
                            {
                                Papel::Motorista
                            } else {
                                Papel::Estaleiro
                            };
                        assert!(
                            papeis.contains(&(papel as u16)),
                            "{id}: sem transporte {papel:?}"
                        );
                    }
                    objective_kind::KILL if d.obj_target != 0 => {
                        let kind = d.obj_target - 1;
                        assert!(
                            (kind as u32) < def.nivel.1 / 3 + 1
                                || crate::bestiary::VARIANTS
                                    .iter()
                                    .any(|v| v.kind == kind && v.zone == def.zona)
                                || crate::bosses::da_zona(def.zona)
                                    .iter()
                                    .any(|c| c.kind == kind),
                            "{id}: kind {kind} nao nasce ate' o nivel {}",
                            def.nivel.1
                        );
                    }
                    objective_kind::LUGAR => {
                        let q = *pontos.entry(d.obj_target).or_insert_with(|| {
                            ponto_da_historia(d.obj_target, cidade, porto, raio, &altura, &agua)
                                .unwrap_or_else(|| {
                                    panic!("{id}: {} sem posicao", ponto::nome(d.obj_target))
                                })
                        });
                        assert!(
                            !agua(q.x, q.y),
                            "{id}: {} na agua em {q:?}",
                            ponto::nome(d.obj_target)
                        );
                        println!("{}: {} em {q:?}", def.zona, ponto::nome(d.obj_target));
                    }
                    _ => {}
                }
            }
        }
    }

    /// O capitulo I leva o nivel sozinho: so' a XP dos passos (sem contar
    /// bicho) ja' passa o nivel minimo de cada dungeon ANTES do passo dela.
    /// A unica trava fica antes do barco: nivel 20, para fazer as secundarias.
    #[test]
    fn capitulo_um_carrega_o_nivel_das_dungeons() {
        let mult = crate::constants::DEFAULT_XP_MULTIPLIER;
        let cap = CAPITULOS[0];
        let zona = ARQUIPELAGO[cap.ilha].zona;
        let mut xp = 0u64;
        let mut dungeons = 0;
        for d in passos_do_capitulo(&cap) {
            let id = d.id;
            if d.obj_kind == objective_kind::NIVEL {
                assert_eq!(id, TRAVA_DO_BARCO);
                assert_eq!(d.obj_count, 20);
            }
            let nivel = crate::constants::level_of_xp_with_mult(xp, mult);
            if d.obj_kind == objective_kind::DUNGEON {
                let c = crate::dungeon::conteudo(d.obj_target)
                    .unwrap_or_else(|| panic!("{id}: dungeon {} nao existe", d.obj_target));
                assert!(
                    c.disponivel && c.zona == zona,
                    "{id}: {} nao esta' aberta em {zona}",
                    c.nome
                );
                assert!(
                    nivel >= c.nivel_min,
                    "{id}: chega no nivel {nivel}, {} pede {}",
                    c.nome,
                    c.nivel_min
                );
                dungeons += 1;
            }
            if d.obj_kind == objective_kind::VIAGEM {
                let destino = &ARQUIPELAGO[d.obj_target as usize];
                assert!(
                    nivel >= destino.nivel.0,
                    "{id}: embarca no nivel {nivel}, {} comeca no {}",
                    destino.nome,
                    destino.nivel.0
                );
            }
            xp += d.reward_xp;
        }
        assert!(dungeons >= 2, "o capitulo I tem que levar a dungeon");
    }

    /// Os passos ANTES do craft entregam a receita inteira da primeira
    /// armadura cinza: sem isso o "crie sua primeira peca" pede farm que a
    /// historia nunca apresentou.
    #[test]
    fn o_inicio_entrega_a_primeira_armadura() {
        let receita = crate::receitas::receitas_de_equipamento()
            .into_iter()
            .find(|r| r.tier == 1 && r.category == crate::receitas::categoria::ARMADURA)
            .unwrap();
        let mut ganho: HashMap<u32, u32> = HashMap::new();
        let ate = indice(PASSO_DO_CRAFT).unwrap() as usize;
        for d in &PASSOS[..ate] {
            for (item, qtd) in [
                (d.reward_item, d.reward_item_qty),
                (d.reward_item2, d.reward_item2_qty),
            ] {
                if item != 0 {
                    *ganho.entry(item as u32).or_default() += qtd as u32;
                }
            }
        }
        for [item, qtd] in receita.inputs {
            let tem = ganho.get(&item).copied().unwrap_or(0);
            assert!(
                tem >= qtd,
                "{}: a historia da' {tem} de {item}, a receita pede {qtd}",
                receita.name
            );
        }
    }

    /// A chave mora no passo ANTERIOR ao craft. Se alguem tirar a chave dali,
    /// ou renumerar a historia, o passo de criar volta a pedir algo que o
    /// jogador nao tem como fazer — e isso nao aparece em lugar nenhum ate'
    /// alguem travar no meio do capitulo I. Este teste cai primeiro.
    /// The Cellar is a locked door (`shared::porao`). The step right before
    /// it crafts THAT key, and the crafted item is the one the door asks for.
    #[test]
    fn a_chave_do_porao_vem_antes_do_porao() {
        let porao = crate::dungeon::conteudo(1).unwrap();
        assert_eq!(crate::porao::chave_de(porao), Some(CHAVE_DO_NAUFRAGIO));
        let craft = def_da_historia(PASSO_DA_CHAVE_DO_PORAO).unwrap();
        assert_eq!(craft.obj_kind, objective_kind::CRAFT);
        assert_eq!(craft.obj_target, CHAVE_DO_NAUFRAGIO);
        let seguinte = indice(PASSO_DA_CHAVE_DO_PORAO)
            .and_then(|i| id_do_passo(i + 1))
            .and_then(def_da_historia)
            .unwrap();
        assert_eq!(
            (seguinte.obj_kind, seguinte.obj_target),
            (objective_kind::DUNGEON, porao.id),
            "the key step stopped being right before the Shipwreck Cellar"
        );
        // The recipe can be crafted when the story asks for it.
        let receita = crate::receitas::receitas_de_chave_de_porao()
            .into_iter()
            .find(|r| r.output_item_id == CHAVE_DO_NAUFRAGIO)
            .unwrap();
        assert!(receita.nivel_min as u32 <= porao.nivel_min);
    }

    /// The steps between the first armour and the Cellar key PAY the whole
    /// key recipe. The armour craft may have eaten every material; counting
    /// what came before it would hide a wall.
    #[test]
    fn os_passos_da_chave_pagam_a_receita() {
        let r = crate::porao::receita_de(crate::dungeon::conteudo(1).unwrap()).unwrap();
        let de = indice(PASSO_DO_CRAFT).unwrap() as usize + 1;
        let ate = indice(PASSO_DA_CHAVE_DO_PORAO).unwrap() as usize;
        let mut ganho: HashMap<u16, u32> = HashMap::new();
        for d in &PASSOS[de..ate] {
            for (item, qtd) in [
                (d.reward_item, d.reward_item_qty),
                (d.reward_item2, d.reward_item2_qty),
            ] {
                *ganho.entry(item).or_default() += qtd as u32;
            }
        }
        for (item, qtd) in [(r.madeira, r.madeira_qtd), (r.material, r.material_qtd)] {
            let tem = ganho.get(&item).copied().unwrap_or(0);
            assert!(
                tem >= qtd,
                "the story pays {tem} of {item}, the Cellar key asks {qtd}"
            );
        }
    }

    /// EVERY story Porão: resource steps for its key recipe, then the craft of
    /// THAT key, then the door — in that order, nothing in between. The owner
    /// (15/11/2026): "tem que ter a parte da coleta e craft antes da parte de
    /// ir pra dungeon".
    #[test]
    fn todo_porao_da_historia_vem_depois_da_chave() {
        let chaves = crate::receitas::receitas_de_chave_de_porao();
        for &[dg, madeira, aco, craft] in CHAVES_DA_HISTORIA {
            let i = |id: u16| indice(id).unwrap_or_else(|| panic!("{id} is not a story step"));
            assert_eq!(
                (i(madeira) + 1, i(aco) + 1, i(craft) + 1),
                (i(aco), i(craft), i(dg)),
                "{dg}: the key steps must be wood, steel, craft, then the door"
            );
            let d = def_da_historia(dg).unwrap();
            assert_eq!(d.obj_kind, objective_kind::DUNGEON, "{dg}");
            let porao = crate::dungeon::conteudo(d.obj_target).unwrap();
            let chave =
                crate::porao::chave_de(porao).expect("a story key step for a door-less dungeon");
            let r = crate::porao::receita_de(porao).unwrap();
            let k = def_da_historia(craft).unwrap();
            assert_eq!(
                (k.obj_kind, k.obj_target),
                (objective_kind::CRAFT, chave),
                "{craft} crafts the wrong key for {}",
                porao.nome
            );
            for (id, item, qtd) in [
                (madeira, r.madeira, r.madeira_qtd),
                (aco, r.material, r.material_qtd),
            ] {
                let p = def_da_historia(id).unwrap();
                assert_eq!(
                    p.obj_kind,
                    objective_kind::TER,
                    "{id} must not consume the key material"
                );
                assert_eq!(
                    (p.obj_target, p.obj_count),
                    (item, qtd),
                    "{id} ({}) asks for something else than the {} key recipe",
                    p.title,
                    porao.nome
                );
                // Pays it back (the 834-836 rule) and says the number.
                assert_eq!(
                    (p.reward_item, p.reward_item_qty as u32),
                    (item, qtd),
                    "{id}"
                );
                assert!(
                    p.desc.contains(&qtd.to_string()),
                    "{id}: the text does not say {qtd}"
                );
            }
            let receita = chaves
                .iter()
                .find(|x| x.output_item_id == chave)
                .expect("key recipe");
            assert!(
                receita.nivel_min as u32 <= porao.nivel_min,
                "{}: key recipe above the door",
                porao.nome
            );
        }
    }

    /// No story step sends the player to a LOCKED door without the table.
    #[test]
    fn a_tabela_de_chaves_cobre_todo_porao_da_historia() {
        for d in PASSOS
            .iter()
            .filter(|d| d.obj_kind == objective_kind::DUNGEON)
        {
            let porao = crate::dungeon::conteudo(d.obj_target).unwrap();
            if crate::porao::chave_de(porao).is_some() {
                assert!(
                    CHAVES_DA_HISTORIA.iter().any(|l| l[0] == d.id),
                    "{} ({}) is a locked Porão with no key steps before it",
                    d.id,
                    porao.nome
                );
            }
        }
        for l in CHAVES_DA_HISTORIA {
            for id in l {
                assert!(
                    e_da_historia(*id),
                    "{id} in CHAVES_DA_HISTORIA is not a story step"
                );
            }
        }
    }

    #[test]
    fn a_chave_vem_no_passo_antes_do_craft() {
        let craft = def_da_historia(PASSO_DO_CRAFT).unwrap();
        assert_eq!(
            craft.obj_kind,
            objective_kind::CRAFT,
            "{PASSO_DO_CRAFT} deixou de ser o passo de criar"
        );
        let chave = indice(PASSO_DO_CRAFT)
            .and_then(|i| id_do_passo(i - 1))
            .and_then(def_da_historia)
            .unwrap();
        assert_eq!(
            chave.obj_kind,
            objective_kind::TALK,
            "o passo da chave deixou de ser conversa"
        );
        assert_eq!(
            chave.obj_target,
            Papel::Ferreiro as u16,
            "a chave saiu do Ferreiro"
        );
        let chaves = crate::item_id::todas_as_chaves();
        assert!(
            chaves.contains(&chave.reward_item) || chaves.contains(&chave.reward_item2),
            "o passo {} parou de entregar chave: o craft do {PASSO_DO_CRAFT} fica impossivel",
            chave.id
        );
    }

    /// Os tutoriais ensinam cada acao UMA vez, no capitulo I, e cada um tem
    /// o texto do que fazer.
    #[test]
    fn tutoriais_no_capitulo_um_uma_acao_cada() {
        use crate::quests::tutorial as t;
        let tut: Vec<&QuestDef> = PASSOS
            .iter()
            .filter(|d| d.obj_kind == objective_kind::TUTORIAL)
            .collect();
        let acoes: Vec<u16> = tut.iter().map(|d| d.obj_target).collect();
        for a in [
            t::POCAO_LIMIAR,
            t::SKILL_AUTO,
            t::AUTO_COMBATE,
            t::AUTO_COLETA,
            t::MAPA_IR,
            t::COLETA_ENERGIA,
            t::PONTO_ATRIBUTO,
            t::EVOLUIR_SKILL,
        ] {
            assert_eq!(acoes.iter().filter(|x| **x == a).count(), 1, "acao {a}");
            assert_ne!(t::instrucao(a), "Follow the hint");
        }
        // Todo tutorial mora num capitulo — o da hora em que aquilo passa a
        // fazer falta. Quase todos no I; o despertar de skill espera a
        // Energia juntar, e so' aparece no II.
        for d in &tut {
            let cap = capitulo_escrito(d.id).map(|c| c.nome);
            assert!(cap.is_some(), "{} sem capitulo", d.id);
            if t::do_mar(d.obj_target) {
                assert!(
                    cap == Some(CAPITULOS[1].nome) || cap == Some(CAPITULOS[2].nome),
                    "{} (the sea) belongs in II or III",
                    d.id
                );
            } else if matches!(
                d.obj_target,
                t::EVOLUIR_SKILL | t::SALVAGE | t::DIARIAS | t::RENASCIMENTO
            ) {
                assert_eq!(cap, Some(CAPITULOS[1].nome), "{} devia estar no II", d.id);
            } else {
                assert_eq!(cap, Some(CAPITULOS[0].nome), "{} fora do capitulo I", d.id);
            }
        }
        // A poção vem logo depois do Alquimista dar as pocoes, e o auto
        // combate antes dos lobos.
        let pos = |id: u16| indice(id).unwrap();
        assert_eq!(pos(790), pos(701) + 1);
        assert!(pos(791) < pos(702));
        assert!(pos(792) > pos(703) && pos(793) < pos(704) && pos(794) < pos(709));
        // O ponto de atributo vem cedo, antes do primeiro bando de lobos; a
        // Energia junto da coleta; o despertar depois da travessia.
        // Gastar ponto CUSTA Energia (`custo_energia_do_ponto`): o passo que
        // manda gastar tem que vir depois do que manda coletar, senao ele
        // pede uma coisa que o jogador ainda nao tem como fazer. Foi
        // exatamente isso que o dono encontrou jogando, em 20/09/2026.
        assert!(pos(796) < pos(795), "Energia antes do ponto de atributo");
        assert!(pos(796) < pos(704));
        assert!(pos(797) > pos(719));
    }

    /// Cronicas: estaveis (mesmo id, mesma referencia e mesmo texto),
    /// infinitas na pratica, e sem trava acima do teto.
    #[test]
    fn cronicas_estaveis_e_sem_fim() {
        let n = total_escritos();
        for i in [0, 1, n - 1, n, n + 5, n + 6, n + 1_000, n + 50_000] {
            let id = id_do_passo(i).unwrap();
            assert_eq!(indice(id), Some(i));
            let a = def_da_historia(id).unwrap();
            let b = def_da_historia(id).unwrap();
            assert!(std::ptr::eq(a, b), "{id}: gerou duas vezes");
            assert_eq!(a.id, id);
            assert!(!a.title.is_empty());
        }
        assert_eq!(cronica(7).unwrap().title, cronica(7).unwrap().title);
        assert_eq!(id_do_passo(n), Some(PRIMEIRO_ID_DO_EPILOGO));
        assert!(id_do_passo(n + 55_535).is_some() && id_do_passo(n + 55_536).is_none());
        for k in 0..600 {
            let d = cronica(k).unwrap();
            if d.obj_kind == objective_kind::NIVEL {
                assert!(
                    d.obj_count <= u32::MAX,
                    "trava {} acima do teto",
                    d.obj_count
                );
                assert_eq!(k % PASSOS_POR_CRONICA, PASSOS_POR_CRONICA - 1);
            }
        }
        // A primeira trava do epilogo vem depois da ultima escrita.
        let ultima_escrita = PASSOS
            .iter()
            .filter(|d| d.obj_kind == objective_kind::NIVEL)
            .map(|d| d.obj_count)
            .max()
            .unwrap();
        let primeira = cronica(PASSOS_POR_CRONICA - 1).unwrap();
        if ultima_escrita >= u32::MAX {
            assert_eq!(primeira.obj_kind, objective_kind::KILL);
        } else {
            assert!(primeira.obj_count > ultima_escrita);
        }
        assert_eq!(nome_do_capitulo(0), CAPITULOS[0].nome);
        assert!(nome_do_capitulo(n + 7).contains("· 2"));
        // Free XP potions come from the dailies only (3 a day): the story pays none.
        assert_ne!(cronica(0).unwrap().reward_item2, item_id::XP_POTION);
        assert_eq!(
            crate::quests::quest_by_id(PRIMEIRO_ID).unwrap().title,
            PASSOS[0].title
        );
    }
}

#[cfg(test)]
mod testes_do_pet_inicial {
    use super::*;

    #[test]
    fn montaria_chega_antes_da_viagem_ao_mirante() {
        let entrega = PASSOS
            .iter()
            .position(|q| q.reward_item == item_id::PERGAMINHO_INVOCA_MONTARIA)
            .unwrap();
        let viagem = PASSOS.iter().position(|q| q.id == 709).unwrap();
        assert!(entrega < viagem);
        assert_eq!(PASSOS[entrega].reward_item_qty, 1);
    }

    /// A HISTÓRIA ENTREGA UM PET ANTES DE EXIGIR FARM.
    ///
    /// O dono: "sem pet não coleta nada". A história pede colher (704, 705) e
    /// caçar (702, 708) desde cedo, e até hoje o jogador chegava nesses
    /// passos de mãos vazias.
    ///
    /// O teste não fixa QUAL missão dá — fixa que alguma da primeira dezena
    /// dá, e antes do nível em que o farm vira obrigação. Assim, mover o
    /// prêmio de lugar não quebra o teste; tirá-lo, sim.
    #[test]
    fn o_pergaminho_de_pet_sai_cedo_na_historia() {
        // FILTRO, e não `take_while`: a lista não está ordenada por id, e o
        // `take_while` parava na primeira missão fora de ordem — medindo
        // quase nada e passando por sorte.
        let ate_707: Vec<&QuestDef> = PASSOS.iter().filter(|d| d.id <= 707).collect();
        assert!(
            ate_707.len() >= 8,
            "a história ficou curta demais pra este teste medir algo"
        );
        let com_pet = ate_707
            .iter()
            .find(|d| d.reward_item == crate::item_id::PERGAMINHO_INVOCA_PET);
        let d = com_pet.expect("nenhuma missão inicial dá pergaminho de pet");
        assert!(
            d.reward_item_qty >= 1,
            "o pergaminho veio com quantidade zero"
        );
        // E a soma de XP até ela tem que caber num personagem novo: dar o pet
        // no fim do capítulo não resolveria o problema, que é do começo.
        let xp: u64 = ate_707
            .iter()
            .filter(|q| q.id <= d.id)
            .map(|q| q.reward_xp)
            .sum();
        assert!(
            xp <= 40_000,
            "o pet só chega com {xp} de xp acumulado — tarde demais"
        );
    }
}
