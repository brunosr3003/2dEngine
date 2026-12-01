//! O foco do tutorial: escurece a tela, deixa claro só onde se deve tocar, e
//! **o toque só passa ali**.
//!
//! Sem isso o passo virava um texto no rastreador que o jogador lia e não
//! achava: "toque em COMBATE" não diz onde COMBATE fica. Com o resto da tela
//! apagado e travado, não há como errar nem como se perder no meio.
//!
//! Quem desenha um botão que pode ser alvo de tutorial **marca** o retângulo
//! dele (`marca`); o passo ativo **pede** uma chave (`pede`). O botão marcado
//! neste quadro vira o buraco aceso no quadro SEGUINTE — assim nenhum painel
//! precisa saber em que ordem o outro desenha, e o `main` não precisa saber
//! onde ficam os botões de dentro dos painéis.
//!
//! O pedido é uma LISTA em ordem de profundidade: "o + da Ficha, senão a linha
//! Ficha do Menu, senão o botão MENU". O primeiro que existir na tela ganha,
//! e é assim que o foco anda sozinho de tela em tela até onde a ação acontece.
//!
//! A trava do toque é num lugar só: `clique()` e `segurando()` no lugar de
//! `is_mouse_button_pressed/down`. Travar pelo PONTO do dedo, e não pelo
//! retângulo de cada widget, é o que faz "o resto da tela não responde" valer
//! também pro mundo, pro joystick e pra quem eu esquecesse de converter.

#[allow(unused_imports)]
use crate::ui::Toque as _;
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};

/// As chaves dos passos do MEIO — os do fim usam a própria ação do tutorial
/// (`shared::quests::tutorial`), que vai de 1 a 8. Começam bem acima disso
/// para nunca colidirem com uma ação nova.
pub mod chave {
    /// Os alvos que SÃO a ação do tutorial: a chave é a própria ação, pra não
    /// existir uma segunda numeração pra manter em dia.
    pub use shared::quests::tutorial::{
        AUTO_COLETA, AUTO_COMBATE, MAPA_IR, POCAO_LIMIAR, SKILL_AUTO,
    };

    /// O botão MENU do HUD: o começo de quase todo caminho.
    pub const MENU: u16 = 100;
    /// A linha "Sheet" dentro do Menu.
    pub const MENU_FICHA: u16 = 101;
    /// A linha "Skills" dentro do Menu.
    pub const MENU_SKILLS: u16 = 102;
    /// O "+" de um atributo, na Ficha.
    pub const FICHA_MAIS: u16 = 103;
    /// O botão de evoluir, na tela de Habilidades.
    pub const SKILL_EVOLUIR: u16 = 104;
    /// O minimapa do HUD, quando o Mapa grande ainda está fechado.
    pub const MINIMAPA: u16 = 105;

    // ── A ILHA (docs/COLONIA.md) ──
    //
    // A linha de tutorial da ilha caía no `_ => return` do `foco_do_tutorial`:
    // cinco passos seguidos, todos numa interface que o jogador vê uma vez na
    // vida, e nenhum deles com o buraco aceso. O dono jogou e disse que
    // "está faltando aquele destaque de onde deve clicar igual outros
    // tutoriais" — estava faltando mesmo, em todos os cinco.
    /// O botão "Improve" da linha do Assentamento, no painel da ilha.
    pub const ILHA_ASSENTAMENTO: u16 = 106;
    /// Um botão de ofício numa casa vazia, no painel da ilha.
    pub const ILHA_CONTRATAR: u16 = 107;
    /// O botão "Harvest".
    pub const ILHA_COLHER: u16 = 108;
    /// O botão "Withdraw", do baú.
    pub const ILHA_RETIRAR: u16 = 109;
    /// A linha "Magic Island" dentro do Menu.
    ///
    /// A história trava esperando nível (`objective_kind::NIVEL`), e o
    /// jogador chega nela uns três níveis abaixo. Antes a trava só dizia
    /// "História: chegue ao nível 20 para continuar" e deixava ele lá. A
    /// Ilha Mágica é a resposta — XP em dobro, três entradas de graça por
    /// dia —, mas só serve se ele souber onde ela fica.
    pub const MENU_ILHA_MAGICA: u16 = 111;
    /// O botão "Enter" DENTRO do painel da Ilha Mágica.
    ///
    /// A trava de nível acendia o caminho até o menu e parava ali. Aberto o
    /// painel, o destaque continuava no MENU — o jogador via o jogo pedindo
    /// pra abrir o que já estava aberto. O dono: "eu abro a ilha mágica e
    /// continua pedindo pra eu abrir o menu e não pra entrar na ilha mágica".
    pub const MAGICA_ENTRAR: u16 = 112;
    /// A linha da HISTÓRIA no rastreador de missões, à esquerda.
    ///
    /// O primeiro passo do jogo: personagem novo, a missão inicial ativa e
    /// ninguém disse que tocar nela faz o boneco ir sozinho. O dono: "a
    /// primeira quest tem que ser um tutorial de fazer a quest, que é clicar
    /// ali na esquerda, com aquela tela preta igual os outros tutoriais".
    pub const RASTREADOR_HISTORIA: u16 = 113;
    /// Menu rows: Dailies and Bag; the sheet's "About rebirth".
    pub const MENU_DIARIAS: u16 = 114;
    pub const MENU_BOLSA: u16 = 115;
    pub const SOBRE_RENASCER: u16 = 116;
    // 110 era `MENU_MINHA_ILHA`, a linha "My Island" do Menu: saiu em
    // 15/11/2026 com a Minha Ilha. Nao reusar.
}

/// Quantas chaves cabem num pedido. Três dá pro caminho mais fundo que existe
/// (botão do painel → linha do menu → MENU) com folga.
const FUNDO: usize = 4;

thread_local! {
    /// O buraco aceso deste quadro, se houver.
    static ALVO: Cell<Option<Rect>> = const { Cell::new(None) };
    /// O que foi apontado direto neste quadro — vira `ALVO` no quadro seguinte.
    static PENDENTE: Cell<Option<Rect>> = const { Cell::new(None) };
    /// As chaves pedidas neste quadro, da mais funda pra mais rasa.
    static PEDIDO: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    /// Os retângulos marcados neste quadro.
    static MARCAS: RefCell<Vec<(u16, Rect)>> = const { RefCell::new(Vec::new()) };
    /// The lit target asks for a DRAG upward, not a tap (`SKILL_AUTO`).
    static ARRASTO: Cell<bool> = const { Cell::new(false) };
}

/// Um pouco de folga em volta do alvo: o dedo não acerta o pixel exato, e o
/// anel aceso fica feio colado na borda do botão.
const FOLGA: f32 = 10.0;

/// Aponta o foco direto pra `r` neste quadro. Chamar todo quadro enquanto o
/// passo estiver valendo — parar de chamar apaga o foco.
pub fn aponta(r: Rect) {
    PENDENTE.with(|p| p.set(Some(com_folga(r))));
}

/// "Este botão é a chave `k`". Quem desenha chama sempre, tenha tutorial ou
/// não — só guarda quem foi PEDIDO neste quadro.
///
/// Guardar só o pedido não é otimização: `pede` vem antes de todo `marca` no
/// quadro (é a primeira linha do desenho), e quem não filtrasse encheria a
/// lista para sempre nas prévias, que têm laço próprio e nunca chamam
/// `novo_quadro`.
pub fn marca(k: u16, r: Rect) {
    if PEDIDO.with(|p| p.borrow().contains(&k)) {
        MARCAS.with(|m| m.borrow_mut().push((k, r)));
    }
}

/// O passo ativo quer a primeira destas chaves que estiver na tela.
pub fn pede(chaves: &[u16]) {
    PEDIDO.with(|p| {
        let mut p = p.borrow_mut();
        p.clear();
        p.extend(chaves.iter().take(FUNDO).copied());
    });
}

/// Fecha o quadro: o que foi apontado (ou pedido e marcado) passa a valer, e o
/// que não foi some.
pub fn novo_quadro() {
    let direto = PENDENTE.with(|p| p.take());
    let pedido = PEDIDO.with(|p| std::mem::take(&mut *p.borrow_mut()));
    let marcas = MARCAS.with(|m| std::mem::take(&mut *m.borrow_mut()));
    let achado = pedido.iter().find_map(|k| {
        marcas
            .iter()
            .find(|(mk, _)| mk == k)
            .map(|(mk, r)| (*mk, com_folga(*r)))
    });
    let por_chave = achado.map(|(_, r)| r);
    ARRASTO.with(|a| a.set(direto.is_none() && achado.is_some_and(|(k, _)| k == chave::SKILL_AUTO)));
    ALVO.with(|a| a.set(direto.or(por_chave)));
}

/// Dispensa imediatamente a dica guiada, inclusive o alvo do quadro atual.
pub fn limpar() {
    ALVO.with(|a| a.set(None));
    PENDENTE.with(|p| p.set(None));
    PEDIDO.with(|p| p.borrow_mut().clear());
    MARCAS.with(|m| m.borrow_mut().clear());
}

/// Há foco agora?
pub fn ativo() -> bool {
    ALVO.with(|a| a.get()).is_some()
}

/// O widget em `r` pode receber toque? Sem foco, tudo pode. Com foco, só
/// quem encosta no buraco.
pub fn passa(r: Rect) -> bool {
    match ALVO.with(|a| a.get()) {
        None => true,
        Some(alvo) => sobrepoe(alvo, r),
    }
}

/// O mesmo, para um ponto (toque no mundo, joystick).
pub fn passa_ponto(p: Vec2) -> bool {
    match ALVO.with(|a| a.get()) {
        None => true,
        Some(alvo) => alvo.toca(p),
    }
}

/// Houve clique aproveitável neste quadro? É o que a UI inteira usa no lugar
/// de `is_mouse_button_pressed(Left)`.
pub fn clique() -> bool {
    is_mouse_button_pressed(MouseButton::Left) && passa_ponto(mouse_position().into())
}

/// O dedo está segurando, e num lugar que o foco permite? No lugar de
/// `is_mouse_button_down(Left)`: sem isso dava pra arrastar o joystick e
/// andar com a tela travada.
pub fn segurando() -> bool {
    is_mouse_button_down(MouseButton::Left) && passa_ponto(mouse_position().into())
}

/// Escurece a tela inteira menos o buraco, e pisca um anel em volta dele.
/// Desenhado por cima de tudo, no fim do quadro.
pub fn desenha(agora: f64) {
    let Some(alvo) = ALVO.with(|a| a.get()) else {
        return;
    };
    let (w, h) = (screen_width(), screen_height());
    let escuro = Color::new(0.0, 0.0, 0.0, 0.72);
    // Quatro retângulos em volta do buraco: sem stencil e sem shader, o que
    // o iPhone aceita sem discussão.
    draw_rectangle(0.0, 0.0, w, alvo.y.max(0.0), escuro);
    let abaixo = alvo.y + alvo.h;
    draw_rectangle(0.0, abaixo, w, (h - abaixo).max(0.0), escuro);
    draw_rectangle(0.0, alvo.y, alvo.x.max(0.0), alvo.h, escuro);
    let direita = alvo.x + alvo.w;
    draw_rectangle(direita, alvo.y, (w - direita).max(0.0), alvo.h, escuro);

    // O anel pulsa devagar: chama o olho sem virar pisca-pisca.
    let pulso = 0.5 + 0.5 * ((agora * 2.2) as f32).sin();
    crate::hud_estilo::borda_arredondada(
        alvo,
        10.0,
        2.0 + pulso * 1.5,
        crate::hud_estilo::alfa(crate::hud_estilo::OURO, 0.55 + 0.45 * pulso),
    );
    // A DRAG (owner, 01/12/2026: "the drag icon doesn't show well that you
    // have to drag" — 5 of 24 new players stopped on this step): a finger
    // leaves the skill and slides up, again and again, along a dotted trail
    // to an arrow, under "Drag UP".
    if ARRASTO.with(|a| a.get()) {
        desenha_arrasto(alvo, agora);
        return;
    }
    // Uma mãozinha apontando logo abaixo, pra quem não achou o anel.
    let dedo = vec2(alvo.x + alvo.w * 0.5, alvo.y + alvo.h + 18.0 + pulso * 6.0);
    if dedo.y < h - 10.0 {
        crate::hud_estilo::texto_centro_forte(
            dedo.x,
            dedo.y,
            "▲",
            18,
            crate::hud_estilo::alfa(crate::hud_estilo::OURO, 0.6 + 0.4 * pulso),
        );
    }
}

/// The drag demonstration over a skill slot `alvo`.
fn desenha_arrasto(alvo: Rect, agora: f64) {
    use crate::hud_estilo as e;
    let s = e::fator_texto().max(0.6);
    let curso = (alvo.h * 1.8).max(110.0 * s);
    let de = vec2(alvo.x + alvo.w * 0.5, alvo.y + alvo.h * 0.5);
    let ate = de - vec2(0.0, curso);
    // 0..1 sliding up, then a short pause at the top before starting over.
    let ciclo = (agora * 0.7).fract() as f32;
    let t = (ciclo / 0.75).min(1.0);
    let suave = t * t * (3.0 - 2.0 * t);
    let some = if ciclo > 0.75 { 1.0 - (ciclo - 0.75) / 0.25 } else { 1.0 };
    let ouro = e::OURO;
    // The trail: dots up to the arrow.
    let n = 9;
    for k in 0..=n {
        let f = k as f32 / n as f32;
        let p = de.lerp(ate, f);
        let aceso = f <= suave;
        draw_circle(p.x, p.y, 3.0 * s, e::alfa(ouro, if aceso { 0.85 } else { 0.3 }));
    }
    // The arrowhead at the top.
    let ponta = ate - vec2(0.0, 14.0 * s);
    draw_triangle(
        ponta,
        ate + vec2(-12.0 * s, 4.0 * s),
        ate + vec2(12.0 * s, 4.0 * s),
        e::alfa(ouro, 0.95),
    );
    // The finger: a fingertip disc with a ring, pressing at the start.
    let dedo = de.lerp(ate, suave);
    let pressa = if ciclo < 0.08 { 1.25 } else { 1.0 };
    draw_circle(dedo.x, dedo.y, 15.0 * s * pressa, e::alfa(Color::new(1.0, 0.93, 0.8, 1.0), 0.9 * some));
    draw_circle_lines(dedo.x, dedo.y, 15.0 * s * pressa, 2.5, e::alfa(ouro, some));
    draw_circle_lines(dedo.x, dedo.y, 24.0 * s, 1.5, e::alfa(ouro, 0.45 * some * (1.0 - suave)));
    e::texto_centro_forte(ponta.x, ponta.y - 12.0 * s, "Drag UP", 20, ouro);
}

/// PREVIEW (`MMO_PREVIA_ARRASTO=1`, debug): the drag demonstration over a
/// skill slot at four moments of its cycle, to `MMO_PREVIA_SAIDA`.
#[cfg(debug_assertions)]
pub async fn previa_arrasto() {
    let saida = std::env::var("MMO_PREVIA_SAIDA").unwrap_or_else(|_| "/tmp/tempest-arrasto".into());
    std::fs::create_dir_all(&saida).unwrap();
    for (k, fase) in [0.05f64, 0.4, 0.8, 1.2].into_iter().enumerate() {
        for i in 0..3 {
            clear_background(Color::new(0.25, 0.4, 0.3, 1.0));
            let (w, h) = (screen_width(), screen_height());
            let slot = Rect::new(w - 260.0, h - 150.0, 70.0, 70.0);
            draw_rectangle(slot.x, slot.y, slot.w, slot.h, Color::new(0.2, 0.2, 0.3, 1.0));
            crate::hud_estilo::texto_centro_forte(slot.center().x, slot.center().y + 6.0, "1", 18, WHITE);
            marca_previa(slot);
            desenha(fase / 0.7);
            if i == 2 {
                get_screen_data().export_png(&format!("{saida}/arrasto-{k}.png"));
            }
            next_frame().await;
        }
    }
}

#[cfg(debug_assertions)]
fn marca_previa(slot: Rect) {
    pede(&[chave::SKILL_AUTO]);
    marca(chave::SKILL_AUTO, slot);
    novo_quadro();
}

fn com_folga(r: Rect) -> Rect {
    Rect::new(
        r.x - FOLGA,
        r.y - FOLGA,
        r.w + FOLGA * 2.0,
        r.h + FOLGA * 2.0,
    )
}

fn sobrepoe(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[cfg(test)]
mod testes {
    use super::*;

    fn limpa() {
        PENDENTE.with(|p| p.set(None));
        ALVO.with(|a| a.set(None));
        PEDIDO.with(|p| p.borrow_mut().clear());
        MARCAS.with(|m| m.borrow_mut().clear());
    }

    /// Sem foco nada e' bloqueado: o jogo normal nao muda.
    #[test]
    fn sem_foco_tudo_passa() {
        limpa();
        assert!(!ativo());
        assert!(passa(Rect::new(0.0, 0.0, 10.0, 10.0)));
        assert!(passa_ponto(vec2(500.0, 500.0)));
    }

    /// Com foco, so' o buraco recebe toque — e o alvo so' vale no quadro
    /// SEGUINTE, pra quem aponta nao depender da ordem de desenho.
    #[test]
    fn com_foco_so_o_buraco_passa() {
        limpa();
        let botao = Rect::new(100.0, 100.0, 60.0, 40.0);
        aponta(botao);
        assert!(!ativo(), "so' vale depois de fechar o quadro");
        novo_quadro();
        assert!(ativo());

        assert!(passa(botao), "o proprio alvo passa");
        assert!(passa_ponto(vec2(120.0, 120.0)), "o dedo no alvo passa");
        assert!(
            !passa(Rect::new(400.0, 400.0, 50.0, 50.0)),
            "botao longe fica travado"
        );
        assert!(
            !passa_ponto(vec2(10.0, 10.0)),
            "toque no mundo fica travado"
        );

        // A folga deixa encostar um pouco fora do pixel exato.
        assert!(passa_ponto(vec2(botao.x - FOLGA * 0.5, botao.y)));
        assert!(!passa_ponto(vec2(botao.x - FOLGA * 3.0, botao.y)));

        // Parar de apontar apaga o foco no quadro seguinte.
        novo_quadro();
        assert!(!ativo());
        assert!(passa(Rect::new(400.0, 400.0, 50.0, 50.0)));
    }

    /// Um botao que ENCOSTA no alvo tambem passa: o buraco tem folga, e
    /// recusar quem toca a borda deixaria o alvo sem clique por um pixel.
    #[test]
    fn quem_encosta_no_buraco_passa() {
        limpa();
        aponta(Rect::new(100.0, 100.0, 40.0, 40.0));
        novo_quadro();
        assert!(passa(Rect::new(135.0, 100.0, 20.0, 20.0)), "encostado");
        assert!(!passa(Rect::new(200.0, 100.0, 20.0, 20.0)), "separado");
        limpa();
    }

    /// O pedido e' uma LISTA, e ganha o primeiro que estiver na tela: com a
    /// Ficha aberta o foco e' o "+", com ela fechada e' o MENU.
    #[test]
    fn o_mais_fundo_que_esta_na_tela_ganha() {
        limpa();
        let menu = Rect::new(900.0, 20.0, 50.0, 50.0);
        let mais = Rect::new(300.0, 400.0, 30.0, 30.0);

        // Ficha fechada: so' o MENU esta' marcado.
        pede(&[chave::FICHA_MAIS, chave::MENU]);
        marca(chave::MENU, menu);
        novo_quadro();
        assert!(passa_ponto(menu.center()), "o foco caiu no MENU");
        assert!(!passa_ponto(mais.center()));

        // Ficha aberta: os dois marcados, ganha o "+".
        pede(&[chave::FICHA_MAIS, chave::MENU]);
        marca(chave::MENU, menu);
        marca(chave::FICHA_MAIS, mais);
        novo_quadro();
        assert!(passa_ponto(mais.center()), "o foco andou pro +");
        assert!(!passa_ponto(menu.center()), "o MENU ficou travado");

        // Pedir chave que ninguem marcou nao acende nada: melhor sem foco do
        // que a tela inteira preta sem buraco.
        pede(&[chave::SKILL_EVOLUIR]);
        marca(chave::MENU, menu);
        novo_quadro();
        assert!(!ativo());
        limpa();
    }

    /// Sem pedido ninguem guarda nada. As previas tem laco proprio e nunca
    /// chamam `novo_quadro`: se `marca` guardasse a esmo, a lista crescia
    /// para sempre enquanto a janela estivesse aberta.
    #[test]
    fn sem_pedido_a_marca_nao_guarda() {
        limpa();
        for _ in 0..1000 {
            marca(chave::FICHA_MAIS, Rect::new(0.0, 0.0, 10.0, 10.0));
        }
        assert_eq!(MARCAS.with(|m| m.borrow().len()), 0);
        novo_quadro();
        assert!(!ativo());
        limpa();
    }

    /// O buraco cobre TODA escolha que o passo aceita.
    ///
    /// Dois passos ja' caíram nisto: "gaste um ponto" apontava so' o primeiro
    /// "+" e o jogador so' conseguia subir FOR; "evolua uma skill" apontava
    /// so' o botao da skill selecionada e so' dava pra subir a primeira da
    /// lista. Em ambos o foco nao estava errado — ele estava certo demais,
    /// apontando UMA das respostas certas e trancando as outras.
    #[test]
    fn o_buraco_cobre_a_escolha_inteira() {
        limpa();
        // Uma coluna de botoes: apontar so' o primeiro tranca o resto.
        let botoes: Vec<Rect> = (0..6)
            .map(|i| Rect::new(300.0, 45.0 + i as f32 * 48.0, 36.0, 36.0))
            .collect();
        pede(&[chave::FICHA_MAIS]);
        marca(chave::FICHA_MAIS, botoes[0]);
        novo_quadro();
        assert!(passa(botoes[0]));
        assert!(
            !passa(*botoes.last().unwrap()),
            "so' o primeiro marcado: o ultimo fica travado — era o defeito"
        );

        // A UNIAO deixa todos passarem.
        let uniao = botoes.iter().fold(botoes[0], |a, b| {
            let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(
                x0,
                y0,
                (a.x + a.w).max(b.x + b.w) - x0,
                (a.y + a.h).max(b.y + b.h) - y0,
            )
        });
        pede(&[chave::FICHA_MAIS]);
        marca(chave::FICHA_MAIS, uniao);
        novo_quadro();
        for (i, b) in botoes.iter().enumerate() {
            assert!(passa(*b), "o botao {i} ficou de fora do buraco");
        }
        // E o que esta' FORA continua travado: o foco nao virou "tudo passa".
        assert!(!passa(Rect::new(900.0, 600.0, 50.0, 50.0)));
        limpa();
    }

    /// Marca de um quadro nao vaza pro seguinte: painel fechado apaga o foco.
    #[test]
    fn marca_nao_vaza_de_um_quadro_pro_outro() {
        limpa();
        let mais = Rect::new(300.0, 400.0, 30.0, 30.0);
        pede(&[chave::FICHA_MAIS]);
        marca(chave::FICHA_MAIS, mais);
        novo_quadro();
        assert!(ativo());
        // Painel fechou: ninguem marca, ninguem pede.
        novo_quadro();
        assert!(!ativo());
        limpa();
    }
}
