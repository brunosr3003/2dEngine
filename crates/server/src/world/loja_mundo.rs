//! Loja de cash e montarias no loop do mundo (docs/LOJA.md,
//! docs/MONTARIAS.md). Compra fala com o banco central fora do tick
//! (`crate::loja`); montar e desmontar sao do mundo, autoritativos.
//!
//! Montado: pode subir em combate e dungeon, mas nao durante coleta, caido
//! ou carregando outro jogador. Leva `MONTAR_S` e conserva a velocidade.
use super::*;
use crate::loja::{self as banco, Evento, Resposta};
use shared::loja::{self as cat, AvisoLoja, EstadoLoja, PedidoLoja, Produto};

/// Pedido de compra mais perto que isto do anterior e' ignorado.
const INTERVALO_MIN_S: f32 = 0.3;

fn avisa(to: &mpsc::UnboundedSender<ServerMessage>, aviso: AvisoLoja) {
    let _ = to.send(ServerMessage::Loja { aviso });
}

/// Compra TP (simulada ou Google Play real, conforme `google_play`), manda o
/// resultado pro cliente e conta telemetria quando credita. Compartilhado
/// por `PedidoLoja::ComprarTp` e `PedidoLoja::ComprarTpGooglePlay` — so' o
/// `google_play` muda entre as duas.
async fn comprar_tp_e_responder(
    central: &sqlx::PgPool,
    conta: &str,
    nome_tel: &str,
    to: &mpsc::UnboundedSender<ServerMessage>,
    pacote: u16,
    pedido: &str,
    google_play: Option<banco::GooglePlayCompra<'_>>,
    no_pc: bool,
    app_store: bool,
) -> bool {
    // A PC build (`ComprarTpNoPc`) and Asaas set up: its checkout. The
    // iPhone's App Store purchase is checked against Apple's signature (on
    // every server: a sandbox purchase is real enough to test with). Anything
    // else keeps the server's provider (simulated on the test server).
    let provedor = if app_store {
        banco::Provedor::AppStore
    } else if no_pc && google_play.is_none() && crate::loja_asaas::configurado() {
        banco::Provedor::Asaas
    } else {
        banco::Provedor::do_ambiente()
    };
    match banco::comprar_tp(central, provedor, conta, pacote, pedido, google_play).await {
        Ok(Resposta::Pendente { url }) => {
            // Only the link: the client says "finish it in the browser" without
            // celebrating; the success result comes when the payment confirms.
            avisa(to, AvisoLoja::AbrirPagamento { url });
            vigiar_asaas(central.clone(), pedido.to_string(), conta.to_string(), nome_tel.to_string(), to.clone(), pacote);
            false
        }
        Ok(r) => {
            if let (Resposta::Feito { .. }, Some(p)) = (&r, cat::pacote(pacote)) {
                let codigo = Produto::Tp(pacote).codigo();
                crate::telemetria::conta_de(nome_tel, "loja_pedido", &codigo, 1);
                crate::telemetria::conta_de(
                    nome_tel,
                    "loja_receita_centavos",
                    "BRL",
                    p.centavos as i64,
                );
                crate::telemetria::conta_de(nome_tel, "loja_tp_vendida", codigo, p.total() as i64);
            }
            let ok = r.ok();
            resultado(to, ok, r.texto());
            ok
        }
        Err(e) => {
            tracing::warn!("loja: compra de TP falhou: {e:#}");
            resultado(to, false, "The shop is unavailable right now.");
            false
        }
    }
}

/// ASAAS: watches a PC order while its checkout is open — every 5 s, then
/// every 30 s — and credits it the moment it is paid (telling the player).
fn vigiar_asaas(
    central: sqlx::PgPool,
    pedido: String,
    conta: String,
    nome_tel: String,
    to: mpsc::UnboundedSender<ServerMessage>,
    pacote: u16,
) {
    tokio::spawn(async move {
        let fim = std::time::Instant::now()
            + std::time::Duration::from_secs(crate::loja_asaas::MINUTOS_DO_CHECKOUT as u64 * 60 + 300);
        let mut voltas = 0u32;
        while std::time::Instant::now() < fim {
            let espera = if voltas < 120 { 5 } else { 30 };
            tokio::time::sleep(std::time::Duration::from_secs(espera)).await;
            voltas += 1;
            match banco::conferir_asaas(&central, &pedido).await {
                Ok(Some(r)) => {
                    creditou_asaas(&nome_tel, pacote, &r);
                    resultado(&to, r.ok(), r.texto());
                    let _ = conta;
                    return;
                }
                Ok(None) => {}
                Err(e) => tracing::warn!("loja: vigia do pedido Asaas {pedido}: {e:#}"),
            }
        }
    });
}

/// Telemetry of an Asaas order credited.
fn creditou_asaas(nome_tel: &str, pacote: u16, r: &Resposta) {
    if let (Resposta::Feito { .. }, Some(p)) = (r, cat::pacote(pacote)) {
        let codigo = Produto::Tp(pacote).codigo();
        crate::telemetria::conta_de(nome_tel, "loja_pedido", &codigo, 1);
        crate::telemetria::conta_de(
            nome_tel,
            "loja_receita_centavos",
            "BRL",
            crate::loja_asaas::centavos_no_pc(p) as i64,
        );
        crate::telemetria::conta_de(nome_tel, "loja_tp_vendida", codigo, p.total() as i64);
    }
}

/// ASAAS: on opening the shop, the account's PC orders paid meanwhile (the
/// player closed the game before the payment confirmed) are credited.
async fn conferir_pendentes_asaas(
    central: &sqlx::PgPool,
    conta: &str,
    nome_tel: &str,
    to: &mpsc::UnboundedSender<ServerMessage>,
) {
    if !crate::loja_asaas::configurado() {
        return;
    }
    let Ok(pedidos) = banco::pendentes_asaas(central, conta).await else {
        return;
    };
    for pedido in pedidos {
        if let Ok(Some(r)) = banco::conferir_asaas(central, &pedido).await {
            let pacote = sqlx::query_scalar::<_, String>("SELECT produto FROM loja_pedidos WHERE id = $1")
                .bind(&pedido)
                .fetch_optional(central)
                .await
                .ok()
                .flatten()
                .and_then(|c| match Produto::de_codigo(&c) {
                    Some(Produto::Tp(i)) => Some(i),
                    _ => None,
                });
            if let Some(p) = pacote {
                creditou_asaas(nome_tel, p, &r);
            }
            resultado(to, r.ok(), r.texto());
        }
    }
}

/// "Starter Pack unlocked! +400 TP…" after a paid offer.
fn texto_da_compra(e: &crate::ofertas::Entrega) -> String {
    if e.tp > 0 {
        format!(
            "{} unlocked! +{} TP. The items are on their way.",
            e.titulo, e.tp
        )
    } else {
        format!("{} unlocked! The items are on their way.", e.titulo)
    }
}

fn resultado(to: &mpsc::UnboundedSender<ServerMessage>, ok: bool, texto: impl Into<String>) {
    avisa(
        to,
        AvisoLoja::Resultado {
            ok,
            texto: texto.into(),
        },
    );
}

/// Claims what the account is still owed for real money and hands it to the
/// world, which posts it to this character's mail. Runs after every paid
/// offer and on every shop/offer check (login, level up, shop opened), so a
/// payment approved late is delivered the next time the player shows up.
async fn entregar_pendentes(
    central: &sqlx::PgPool,
    conta: &str,
    personagem: &str,
    sid: SessionId,
    tx_mundo: &mpsc::UnboundedSender<IncomingMessage>,
) {
    match crate::ofertas::reivindicar(central, conta, personagem).await {
        Ok(entregas) if !entregas.is_empty() => {
            let ids: Vec<i64> = entregas.iter().map(|e| e.id).collect();
            if tx_mundo
                .send(IncomingMessage::Loja(Evento::Entregas {
                    sid,
                    personagem: personagem.to_string(),
                    entregas,
                }))
                .is_err()
            {
                let _ = crate::ofertas::devolver(central, &ids).await;
            }
        }
        Ok(_) => {}
        Err(e) => tracing::warn!("ofertas: entregas pendentes falharam: {e:#}"),
    }
}

/// Manda o estado da loja (saldo e historico). Nao ha' mais posse: montaria
/// e skin sairam da loja (docs/MONTARIAS.md).
async fn enviar_estado(
    central: &sqlx::PgPool,
    conta: &str,
    to: &mpsc::UnboundedSender<ServerMessage>,
    tx_mundo: &mpsc::UnboundedSender<IncomingMessage>,
    sid: SessionId,
    personagem: &str,
) {
    match banco::estado(central, conta).await {
        Ok(estado) => {
            let _ = tx_mundo.send(IncomingMessage::Loja(Evento::LojaCarregada {
                sid,
                personagem: personagem.to_string(),
            }));
            avisa(to, AvisoLoja::Estado(estado));
        }
        Err(e) => {
            tracing::warn!("loja: estado falhou: {e:#}");
            resultado(to, false, "The shop is unavailable right now.");
        }
    }
}

impl GameWorld {
    pub(super) fn handle_loja(&mut self, sid: SessionId, pedido: PedidoLoja) {
        match pedido {
            PedidoLoja::Montar => return self.pedir_montar(sid),
            PedidoLoja::Desmontar => {
                self.desmontar(sid);
                return;
            }
            _ => {}
        }
        let Some(s) = self.sessions.get(&sid).filter(|s| s.logged_in) else {
            return;
        };
        let to = s.handle.to_client.clone();
        let personagem = s.name.clone();
        let conta = crate::mercado::conta_global(&crate::canais::realm(), s.account_id, &s.name);
        let nivel = shared::level_of_xp_with_mult(s.xp, crate::economy::xp_multiplier());
        // Staff and test bots never get a new offer (bonus packs included).
        let abrir_ofertas = super::ofertas_mundo::recebe_ofertas(s);
        if matches!(pedido, PedidoLoja::OfertasRelampago) {
            // Only a client that can pay asks: the triggers may pop for it.
            super::ofertas_mundo::marcar_pagante(sid, &s.name);
        }
        let Some(central) = crate::mercado::central() else {
            avisa(
                &to,
                AvisoLoja::Estado(EstadoLoja {
                    ligada: false,
                    simulado: banco::Provedor::do_ambiente() == banco::Provedor::Simulado,
                    ..Default::default()
                }),
            );
            resultado(&to, false, "The shop is switched off on this server.");
            return;
        };
        let compra = matches!(
            pedido,
            PedidoLoja::ComprarTp { .. }
                | PedidoLoja::ComprarTpNoPc { .. }
                | PedidoLoja::ComprarTpGooglePlay { .. }
                | PedidoLoja::ComprarItem { .. }
                | PedidoLoja::ComprarOfertaGooglePlay { .. }
                | PedidoLoja::ComprarOfertaSimulada { .. }
                | PedidoLoja::ComprarTpAppStore { .. }
                | PedidoLoja::ComprarOfertaAppStore { .. }
        );
        if compra {
            let agora = self.sim_time_s;
            if self
                .loja_pedido_em
                .get(&sid)
                .is_some_and(|t| agora - t < INTERVALO_MIN_S)
            {
                return;
            }
            self.loja_pedido_em.insert(sid, agora);
        }
        let Some(tx_mundo) = self.auth_ctx.as_ref().map(|c| c.tx.clone()) else {
            return;
        };
        let nome_tel = self.nome_de(sid);
        let loja_da_oferta = if matches!(pedido, PedidoLoja::ComprarOfertaAppStore { .. }) {
            crate::ofertas::Loja::AppStore
        } else {
            crate::ofertas::Loja::GooglePlay
        };
        tokio::spawn(async move {
            match pedido {
                PedidoLoja::Estado => {
                    conferir_pendentes_asaas(&central, &conta, &nome_tel, &to).await;
                    entregar_pendentes(&central, &conta, &personagem, sid, &tx_mundo).await;
                }
                PedidoLoja::ComprarTp { pacote, pedido } => {
                    comprar_tp_e_responder(&central, &conta, &nome_tel, &to, pacote, &pedido, None, false, false)
                        .await;
                }
                PedidoLoja::ComprarTpNoPc { pacote, pedido } => {
                    comprar_tp_e_responder(&central, &conta, &nome_tel, &to, pacote, &pedido, None, true, false)
                        .await;
                }
                // Mesma compra, aprovada pelo Google Play real (Android) em
                // vez do provedor simulado — so' o purchase_token muda.
                PedidoLoja::ComprarTpGooglePlay {
                    pacote,
                    pedido,
                    purchase_token,
                } => {
                    let google_play = Some(banco::GooglePlayCompra {
                        purchase_token: &purchase_token,
                    });
                    comprar_tp_e_responder(
                        &central,
                        &conta,
                        &nome_tel,
                        &to,
                        pacote,
                        &pedido,
                        google_play,
                        false,
                        false,
                    )
                    .await;
                }
                // The iPhone: the App Store's signed transaction in place of
                // the Google purchase token.
                PedidoLoja::ComprarTpAppStore { pacote, pedido, jws } => {
                    let compra = Some(banco::GooglePlayCompra { purchase_token: &jws });
                    if comprar_tp_e_responder(&central, &conta, &nome_tel, &to, pacote, &pedido, compra, false, true)
                        .await
                    {
                        avisa(&to, AvisoLoja::AppStoreConcluida { pedido });
                    }
                }
                PedidoLoja::ComprarItem {
                    produto,
                    vezes,
                    pedido,
                } => {
                    let vezes = cat::lote(vezes);
                    match banco::comprar_item(&central, &conta, produto, vezes, &pedido).await {
                        Ok(r) => {
                            if let Resposta::Feito { .. } = &r {
                                let codigo = produto.codigo();
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "loja_item",
                                    &codigo,
                                    vezes as i64,
                                );
                                // O gasto medido e' o COBRADO, com desconto —
                                // senao a telemetria de TP nao fecha com o razao.
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "loja_tp_gasta",
                                    codigo,
                                    cat::preco_do_lote(produto.preco_tp().unwrap_or(0), vezes)
                                        as i64,
                                );
                                if let Some(m) = match produto {
                                    Produto::Moeda(id) => cat::moeda(id),
                                    _ => None,
                                } {
                                    // Lote: a moeda entra de uma vez, multiplicada.
                                    let _ = tx_mundo.send(IncomingMessage::Loja(Evento::Moeda {
                                        sid,
                                        personagem: personagem.clone(),
                                        item_id: m.item_id,
                                        qtd: m.qtd.saturating_mul(vezes as u32),
                                    }));
                                }
                                if let Produto::Energia(id) = produto {
                                    if let Some(e) = cat::energia(id) {
                                        let _ =
                                            tx_mundo.send(IncomingMessage::Loja(Evento::Energia {
                                                sid,
                                                personagem: personagem.clone(),
                                                qtd: e.qtd.saturating_mul(vezes as u64),
                                            }));
                                    }
                                }
                                let pergaminho = match produto {
                                    Produto::BauCraft(_) => {
                                        Some(shared::item_id::PERGAMINHO_INVOCA_CHAVE)
                                    }
                                    Produto::PergaminhoMontaria(_) => {
                                        Some(shared::item_id::PERGAMINHO_INVOCA_MONTARIA)
                                    }
                                    Produto::PergaminhoTomo(_) => {
                                        Some(shared::item_id::PERGAMINHO_INVOCA_TOMO)
                                    }
                                    Produto::PergaminhoPet(_) => {
                                        Some(shared::item_id::PERGAMINHO_INVOCA_PET)
                                    }
                                    Produto::ItemDePet(id) => {
                                        cat::item_de_pet(id).map(|x| x.item_id)
                                    }
                                    // A SKIN chega como item; usar e' que
                                    // destrava (`world::usar_skin`). The bag
                                    // item has its own id for outfits
                                    // (`aparencia::item_da_skin`): 483 is a
                                    // Porão key now.
                                    Produto::Skin(id) => Some(shared::aparencia::item_da_skin(id)),
                                    Produto::Item(id) => cat::item_da_loja(id).map(|x| x.item_id),
                                    _ => None,
                                };
                                // O PASSE VAI EM LOTE: o pacote entrega N
                                // passes, e o lote da loja multiplica por
                                // `vezes`. Os dois se multiplicam, e o
                                // `Consumivel` entrega um item por evento.
                                if let Produto::PasseMagico(id) = produto {
                                    if let Some(pk) = cat::passe(id) {
                                        let total = pk.qtd.saturating_mul(vezes as u32);
                                        for _ in 0..total {
                                            let _ = tx_mundo.send(IncomingMessage::Loja(
                                                Evento::Consumivel {
                                                    sid,
                                                    personagem: personagem.clone(),
                                                    item_id: shared::item_id::PASSE_MAGICO,
                                                },
                                            ));
                                        }
                                    }
                                }
                                if let Some(item_id) = pergaminho {
                                    // Um evento por unidade: o `Consumivel` entrega
                                    // UM item, e empilhar na bolsa e' trabalho do
                                    // `add_to_inventory`.
                                    for _ in 0..vezes {
                                        let _ = tx_mundo.send(IncomingMessage::Loja(
                                            Evento::Consumivel {
                                                sid,
                                                personagem: personagem.clone(),
                                                item_id,
                                            },
                                        ));
                                    }
                                }
                            }
                            resultado(&to, r.ok(), r.texto());
                        }
                        Err(e) => {
                            tracing::warn!("loja: compra de item falhou: {e:#}");
                            resultado(&to, false, "The shop is unavailable right now.");
                        }
                    }
                }
                PedidoLoja::Montar | PedidoLoja::Desmontar => return,
                PedidoLoja::OfertasRelampago => {
                    entregar_pendentes(&central, &conta, &personagem, sid, &tx_mundo).await;
                    match crate::ofertas::abrir_e_listar(&central, &conta, nivel, abrir_ofertas)
                        .await
                    {
                        Ok(v) => {
                            if let Some(o) = v.iter().find(|o| o.nova) {
                                crate::telemetria::conta_de(&nome_tel, "oferta_aberta", &o.id, 1);
                            }
                            avisa(&to, AvisoLoja::OfertasRelampago(v));
                        }
                        Err(e) => tracing::warn!("ofertas: listar falhou: {e:#}"),
                    }
                    // Only the list: no shop state reload on every check.
                    return;
                }
                PedidoLoja::ComprarOfertaGooglePlay {
                    oferta,
                    produto,
                    pedido,
                    purchase_token,
                }
                | PedidoLoja::ComprarOfertaAppStore {
                    oferta,
                    produto,
                    pedido,
                    jws: purchase_token,
                } => {
                    let entregue = match crate::ofertas::comprar(
                        &central,
                        &conta,
                        &oferta,
                        &produto,
                        &pedido,
                        &purchase_token,
                        loja_da_oferta,
                    )
                    .await
                    {
                        Ok(crate::ofertas::Compra::Feita(e, _saldo)) => {
                            crate::telemetria::conta_de(&nome_tel, "oferta_comprada", &oferta, 1);
                            // The monitoring panel counts sales and revenue
                            // from these, like a TP pack (the offer used to
                            // be invisible there). Test purchases apart.
                            if e.teste {
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "loja_pedido_teste",
                                    format!("oferta:{oferta}"),
                                    1,
                                );
                            } else {
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "loja_pedido",
                                    format!("oferta:{oferta}"),
                                    1,
                                );
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "loja_receita_centavos",
                                    "BRL",
                                    e.preco_centavos as i64,
                                );
                            }
                            resultado(&to, true, texto_da_compra(&e));
                            true
                        }
                        Ok(crate::ofertas::Compra::JaFeita(_)) => {
                            resultado(&to, true, "This purchase has already been delivered.");
                            true
                        }
                        Ok(crate::ofertas::Compra::Recusada(t)) => {
                            resultado(&to, false, t);
                            false
                        }
                        Err(e) => {
                            tracing::warn!("ofertas: compra falhou: {e:#}");
                            resultado(&to, false, "The shop is unavailable right now.");
                            false
                        }
                    };
                    if entregue && loja_da_oferta == crate::ofertas::Loja::AppStore {
                        avisa(&to, AvisoLoja::AppStoreConcluida { pedido: pedido.clone() });
                    }
                    // Whatever the answer, deliver what is owed (this purchase,
                    // or an older one approved late).
                    entregar_pendentes(&central, &conta, &personagem, sid, &tx_mundo).await;
                    if let Ok(v) =
                        crate::ofertas::abrir_e_listar(&central, &conta, nivel, abrir_ofertas).await
                    {
                        avisa(&to, AvisoLoja::OfertasRelampago(v));
                    }
                }
                // TEST SERVER: the same offer, approved by the simulated
                // provider (nobody is charged). Refused where a real one runs.
                PedidoLoja::ComprarOfertaSimulada { oferta, pedido } => {
                    if banco::Provedor::do_ambiente() != banco::Provedor::Simulado {
                        resultado(&to, false, "Payment unavailable right now.");
                    } else {
                        match crate::ofertas::comprar_simulado(&central, &conta, &oferta, &pedido)
                            .await
                        {
                            Ok(crate::ofertas::Compra::Feita(e, _)) => {
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "oferta_comprada",
                                    &oferta,
                                    1,
                                );
                                crate::telemetria::conta_de(
                                    &nome_tel,
                                    "loja_pedido_teste",
                                    format!("oferta:{oferta}"),
                                    1,
                                );
                                resultado(&to, true, texto_da_compra(&e));
                            }
                            Ok(crate::ofertas::Compra::JaFeita(_)) => {
                                resultado(&to, true, "This purchase has already been delivered.");
                            }
                            Ok(crate::ofertas::Compra::Recusada(t)) => resultado(&to, false, t),
                            Err(e) => {
                                tracing::warn!("ofertas: compra simulada falhou: {e:#}");
                                resultado(&to, false, "The shop is unavailable right now.");
                            }
                        }
                    }
                    entregar_pendentes(&central, &conta, &personagem, sid, &tx_mundo).await;
                    if let Ok(v) =
                        crate::ofertas::abrir_e_listar(&central, &conta, nivel, abrir_ofertas).await
                    {
                        avisa(&to, AvisoLoja::OfertasRelampago(v));
                    }
                }
            }
            enviar_estado(&central, &conta, &to, &tx_mundo, sid, &personagem).await;
        });
    }

    /// Login: as posses da conta vem do central (montar sem abrir a loja).
    pub(super) fn loja_ao_logar(&self, sid: SessionId) {
        let (Some(s), Some(central), Some(ctx)) = (
            self.sessions.get(&sid),
            crate::mercado::central(),
            self.auth_ctx.as_ref(),
        ) else {
            return;
        };
        let conta = crate::mercado::conta_global(&crate::canais::realm(), s.account_id, &s.name);
        let (personagem, tx, to) = (s.name.clone(), ctx.tx.clone(), s.handle.to_client.clone());
        // O estado inteiro (saldo e posses): o cliente sabe se tem montaria
        // pro botao do HUD, sem abrir a loja.
        tokio::spawn(
            async move { enviar_estado(&central, &conta, &to, &tx, sid, &personagem).await },
        );
    }

    pub fn on_loja(&mut self, ev: Evento) {
        match ev {
            Evento::LojaCarregada { sid, personagem } => {
                let Some(s) = self.sessions.get_mut(&sid).filter(|s| s.name == personagem) else {
                    return;
                };
                s.loja_carregada = true;
                self.atualizar_montaria_vista(sid);
            }
            Evento::Consumivel {
                sid,
                personagem,
                item_id,
            } => {
                let Some(s) = self
                    .sessions
                    .get_mut(&sid)
                    .filter(|s| s.logged_in && s.name == personagem)
                else {
                    return;
                };
                let foi_correio = !add_to_inventory(&mut s.inventory, item_id, 1, None);
                if foi_correio {
                    let quando = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    s.dungeon.postar(item_id, 1, None, 0, quando);
                } else {
                    s.inventory_dirty = true;
                }
                self.save_pending = true;
                let nome = crate::economy::nome_do_item(item_id);
                resultado(
                    &s.handle.to_client,
                    true,
                    if foi_correio {
                        format!("{nome} enviado ao correio: sua bolsa está cheia.")
                    } else {
                        format!("{nome} entregue na bolsa. Abra para revelar o prêmio!")
                    },
                );
            }
            Evento::FalhaInvocacao {
                sid,
                personagem,
                item_id,
                quantidade,
            } => {
                let Some(s) = self
                    .sessions
                    .get_mut(&sid)
                    .filter(|s| s.logged_in && s.name == personagem)
                else {
                    return;
                };
                let foi_correio = !crate::craft::por_empilhavel(
                    &mut s.inventory,
                    item_id,
                    quantidade,
                    crate::economy::item_stack_max(item_id),
                );
                if foi_correio {
                    let quando = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    s.dungeon.postar(item_id, quantidade, None, 0, quando);
                } else {
                    s.inventory_dirty = true;
                }
                self.save_pending = true;
                resultado(
                    &s.handle.to_client,
                    false,
                    if foi_correio {
                        "Invocação indisponível. Os pergaminhos voltaram pelas Entregas."
                    } else {
                        "Invocação indisponível. Os pergaminhos voltaram para sua bolsa."
                    },
                );
            }
            Evento::Moeda {
                sid,
                personagem,
                item_id,
                qtd,
            } => {
                let Some(s) = self
                    .sessions
                    .get_mut(&sid)
                    .filter(|s| s.logged_in && s.name == personagem)
                else {
                    return;
                };
                // Ouro vai pro saldo; cobre e darksteel pra carteira (nunca
                // falta espaco pra eles).
                if item_id == shared::item_id::GOLD {
                    s.gold = s.gold.saturating_add(qtd as u64);
                } else {
                    add_to_inventory(&mut s.inventory, item_id, qtd, None);
                    s.inventory_dirty = true;
                }
                self.save_pending = true;
                crate::telemetria::conta_de(&s.name, "loja_moeda", item_id.to_string(), qtd as i64);
                let nome = crate::economy::nome_do_item(item_id);
                resultado(
                    &s.handle.to_client,
                    true,
                    format!("You received {} {nome}!", milhar(qtd as u64)),
                );
            }
            Evento::Entregas {
                sid,
                personagem,
                entregas,
            } => {
                let ids: Vec<i64> = entregas.iter().map(|e| e.id).collect();
                let Some(s) = self
                    .sessions
                    .get_mut(&sid)
                    .filter(|s| s.logged_in && s.name == personagem)
                else {
                    // Gone between the claim and now: back to the queue.
                    if let Some(central) = crate::mercado::central() {
                        tokio::spawn(async move {
                            let _ = crate::ofertas::devolver(&central, &ids).await;
                        });
                    }
                    return;
                };
                let quando = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                let (mut itens, mut energia, mut ouro, mut na_bolsa) = (0u32, 0u64, 0u64, 0u32);
                for e in &entregas {
                    if e.energia > 0 {
                        s.skill_progress.energia =
                            s.skill_progress.energia.saturating_add(e.energia);
                        energia += e.energia;
                    }
                    if e.ouro > 0 {
                        s.gold = s.gold.saturating_add(e.ouro);
                        ouro += e.ouro;
                    }
                    if e.item_id != 0 && e.ilvl > 0 {
                        // Bonus-pack gear: the bag first (equip it now), the
                        // mail when the bag is full.
                        let inst = crate::ofertas::instancia_da_peca(e.item_id, e.ilvl);
                        if add_to_inventory(&mut s.inventory, e.item_id, 1, inst) {
                            s.inventory_dirty = true;
                            na_bolsa += 1;
                        } else {
                            s.dungeon.postar(
                                e.item_id,
                                1,
                                inst,
                                shared::loja::MOTIVO_CORREIO_LOJA,
                                quando,
                            );
                            itens += 1;
                        }
                    } else if e.item_id != 0 && e.qtd > 0 {
                        s.dungeon.postar(
                            e.item_id,
                            e.qtd,
                            None,
                            shared::loja::MOTIVO_CORREIO_LOJA,
                            quando,
                        );
                        itens += 1;
                    }
                }
                if ouro > 0 {
                    crate::telemetria::conta_de(
                        &s.name,
                        "loja_moeda",
                        shared::item_id::GOLD.to_string(),
                        ouro as i64,
                    );
                }
                if energia > 0 {
                    s.skills_dirty = true;
                    let _ = s.handle.to_client.send(ServerMessage::ProgressoDeSkills {
                        progresso: s.skill_progress.clone(),
                    });
                }
                tracing::info!("ofertas: {} entregou {itens} itens no correio, {na_bolsa} pecas na bolsa, {energia} energia, {ouro} ouro", s.name);
                self.save_pending = true;
                self.dg_enviar_correio(sid);
                if let Some(s) = self.sessions.get(&sid) {
                    resultado(
                        &s.handle.to_client,
                        true,
                        if itens > 0 {
                            "Your purchase has arrived: open your Mail (Deliveries) to collect it."
                        } else {
                            "Your purchase has arrived."
                        },
                    );
                }
            }
            Evento::Energia {
                sid,
                personagem,
                qtd,
            } => {
                let Some(s) = self
                    .sessions
                    .get_mut(&sid)
                    .filter(|s| s.logged_in && s.name == personagem)
                else {
                    return;
                };
                // Mesmo saldo que a coleta enche e que tier e atributo gastam.
                s.skill_progress.energia = s.skill_progress.energia.saturating_add(qtd);
                s.skills_dirty = true;
                let _ = s.handle.to_client.send(ServerMessage::ProgressoDeSkills {
                    progresso: s.skill_progress.clone(),
                });
                self.save_pending = true;
                crate::telemetria::conta_de(&s.name, "loja_energia", "TP", qtd as i64);
                resultado(
                    &s.handle.to_client,
                    true,
                    format!("You received {} Energy!", milhar(qtd)),
                );
            }
        }
    }

    /// A skin que os outros veem (`EntityMeta::kind` do jogador). Mudou: a
    /// meta vai de novo pra todo mundo que ja' conhecia a entidade.
    /// Passa em todo mundo logado e acerta a montaria vista. Roda no tick,
    /// pelo mesmo motivo do `sincroniza_pets`: equipar tem caminho demais pra
    /// pendurar gancho em cada um.
    pub(super) fn sincroniza_montarias(&mut self) {
        let sids: Vec<SessionId> = self
            .sessions
            .values()
            .filter(|s| s.logged_in)
            .map(|s| s.handle.id)
            .collect();
        for sid in sids {
            self.atualizar_montaria_vista(sid);
        }
    }

    /// A montaria que os outros veem e' a EQUIPADA (docs/MONTARIAS.md). Sem
    /// montaria equipada ninguem fica montado no ar.
    pub(super) fn atualizar_montaria_vista(&mut self, sid: SessionId) {
        let Some(s) = self.sessions.get_mut(&sid) else {
            return;
        };
        let montaria = s
            .equipment
            .montaria
            .filter(|id| shared::montarias::de_item(*id).is_some());
        if montaria == s.montaria_vista {
            return;
        }
        s.montaria_vista = montaria;
        let eid = s.entity_id;
        if montaria.is_none() && (s.montado || s.montando_ate > 0.0) {
            s.montado = false;
            s.montando_ate = 0.0;
        }
        for outra in self.sessions.values_mut() {
            outra.last_sent.remove(&eid);
        }
    }

    fn pedir_montar(&mut self, sid: SessionId) {
        let agora = self.sim_time_s;
        let Some(s) = self.sessions.get_mut(&sid).filter(|s| s.logged_in) else {
            return;
        };
        let to = s.handle.to_client.clone();
        if s.montado || s.montando_ate > 0.0 {
            return;
        }
        if s.equipment
            .montaria
            .filter(|id| shared::montarias::de_item(*id).is_some())
            .is_none()
        {
            resultado(&to, false, "Equipe uma montaria na bolsa antes de montar.");
            return;
        }
        if let Err(t) = pode_montar(s, agora) {
            resultado(&to, false, t);
            return;
        }
        s.montando_ate = agora + cat::MONTAR_S;
        avisa(
            &to,
            AvisoLoja::Montando {
                segundos: cat::MONTAR_S,
            },
        );
    }

    /// Desce (ou cancela a montada). `true` = estava montado/montando.
    pub(super) fn desmontar(&mut self, sid: SessionId) -> bool {
        let Some(s) = self.sessions.get_mut(&sid) else {
            return false;
        };
        let tinha = s.montado || s.montando_ate > 0.0;
        if s.montando_ate > 0.0 {
            avisa(&s.handle.to_client, AvisoLoja::Montando { segundos: 0.0 });
        }
        s.montado = false;
        s.montando_ate = 0.0;
        tinha
    }

    /// Uma vez por tick: termina a montada e desmonta quem nao pode mais.
    pub(super) fn avancar_montarias(&mut self) {
        let agora = self.sim_time_s;
        for s in self.sessions.values_mut().filter(|s| s.logged_in) {
            if s.montando_ate <= 0.0 && !s.montado {
                continue;
            }
            // Combate pode continuar durante a subida e depois de montar.
            let pode = pode_ficar_montado(s);
            if s.montando_ate > 0.0 {
                if !pode {
                    s.montando_ate = 0.0;
                    avisa(&s.handle.to_client, AvisoLoja::Montando { segundos: 0.0 });
                } else if agora >= s.montando_ate {
                    s.montando_ate = 0.0;
                    s.montado = true;
                    s.montaria_firmeza = cat::FIRMEZA_MAX;
                    avisa(
                        &s.handle.to_client,
                        AvisoLoja::MontariaCombate {
                            firmeza: 100,
                            bloqueio_segundos: 0.0,
                        },
                    );
                    s.montado_em = agora;
                    crate::telemetria::conta_de(
                        &s.name,
                        "montaria",
                        s.montaria_vista.unwrap_or(0),
                        1,
                    );
                }
            } else if !pode {
                s.montado = false;
            }
        }
    }

    /// Jogadores montados agora (panoptico).
    pub fn montados(&self) -> usize {
        self.sessions
            .values()
            .filter(|s| s.logged_in && s.montado)
            .count()
    }
}

fn pode_ficar_montado(s: &Session) -> bool {
    !s.downed && s.carrying.is_none() && s.coleta_no.is_none() && s.entity.is_some()
}

/// Pode comecar a montar agora? O texto e' o motivo pro jogador.
fn pode_montar(s: &Session, _agora: f32) -> Result<(), &'static str> {
    if s.coleta_no.is_some() {
        return Err("Stop gathering to mount.");
    }
    if !pode_ficar_montado(s) {
        return Err("You cannot mount right now.");
    }
    Ok(())
}

/// 20000 -> "20.000".
fn milhar(v: u64) -> String {
    let t = v.to_string();
    let mut out = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod testes_combate_montado {
    use super::*;

    fn mundo() -> (GameWorld, SessionId) {
        crate::economy::init_vazia_para_testes();
        let mut w = GameWorld::new(HashMap::new());
        let sid = SessionId(([127, 0, 0, 1], 19841).into());
        let (tx, _) = mpsc::unbounded_channel();
        w.on_connect(SessionHandle {
            id: sid,
            to_client: tx,
        });
        let e = w.ecs.spawn((
            NetId(EntityId(904)),
            Position(Vec2::ZERO),
            Velocity(Vec2::ZERO),
            EntityKind::Player,
            Health {
                current: 100,
                max: 100,
            },
        ));
        let s = w.sessions.get_mut(&sid).unwrap();
        s.logged_in = true;
        s.entity = Some(e);
        s.entity_id = EntityId(904);
        s.equipment.montaria = Some(shared::item_id::montaria_no_grau(
            shared::item_id::MONTARIA_BASE,
            1,
        ));
        w.sim_time_s = 20.0;
        (w, sid)
    }

    #[test]
    fn combate_montado_mantem_velocidade_e_sprint() {
        for grau in [1, 5] {
            for sprint in [false, true] {
                let velocidade = |em_luta: bool| {
                    let (mut w, sid) = mundo();
                    let s = w.sessions.get_mut(&sid).unwrap();
                    s.montado = true;
                    s.montado_em = 1.0;
                    s.equipment.montaria = Some(shared::item_id::montaria_no_grau(
                        shared::item_id::MONTARIA_BASE,
                        grau,
                    ));
                    s.stamina_current = 100.0;
                    if em_luta {
                        s.last_combat_at_s = 19.9;
                        s.combo_last_attack = 19.9;
                    }
                    s.pending_input = Some(shared::protocol::InputFrame {
                        seq: 1,
                        tick: 1,
                        move_dir: Vec2::X,
                        aim: Vec2::X,
                        buttons: if sprint {
                            shared::protocol::buttons::SPRINT
                        } else {
                            0
                        },
                    });
                    let e = s.entity.unwrap();
                    w.step(1.0 / 30.0);
                    assert!(w.sessions[&sid].montado);
                    let v = w.ecs.get::<&Velocity>(e).unwrap().0.length();
                    v
                };
                let normal = velocidade(false);
                assert!(normal > 0.0);
                assert!(
                    (velocidade(true) - normal).abs() < 0.001,
                    "montaria grau {grau}, sprint {sprint}: combate reduziu velocidade"
                );
            }
        }
    }

    #[test]
    fn ataque_e_dano_nao_desmontam_nem_a_instancia() {
        let (mut w, sid) = mundo();
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.montado = true;
            s.montado_em = 10.0;
            s.combo_last_attack = 19.0;
            s.last_combat_at_s = 19.5;
        }
        w.avancar_montarias();
        assert!(w.sessions[&sid].montado);
        w.sessions.get_mut(&sid).unwrap().instancia = 1;
        w.avancar_montarias();
        assert!(w.sessions[&sid].montado);
    }

    #[test]
    fn monta_dentro_da_dungeon_e_mantem_apos_a_subida() {
        let (mut w, sid) = mundo();
        w.sessions.get_mut(&sid).unwrap().instancia = 1;
        w.pedir_montar(sid);
        assert!(w.sessions[&sid].montando_ate > 0.0);
        w.sim_time_s += cat::MONTAR_S;
        w.avancar_montarias();
        assert!(w.sessions[&sid].montado);
    }

    #[test]
    fn golpe_durante_subida_permite_montar() {
        let (mut w, sid) = mundo();
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.target = Some(EntityId(905));
            s.last_combat_at_s = w.sim_time_s;
        }
        w.pedir_montar(sid);
        assert!(w.sessions[&sid].montando_ate > 0.0);
        w.sim_time_s += 0.5;
        w.sessions.get_mut(&sid).unwrap().last_combat_at_s = w.sim_time_s;
        w.avancar_montarias();
        assert!(w.sessions[&sid].montando_ate > 0.0);
        w.sim_time_s += cat::MONTAR_S;
        w.avancar_montarias();
        assert!(w.sessions[&sid].montado);
        assert!(w.sessions[&sid].montado);
    }

    #[test]
    fn ataque_basico_causa_o_mesmo_dano_montado_e_a_pe() {
        let lutar = |montado| {
            let (mut w, sid) = mundo();
            w.safe_zone = false;
            let alvo = w.ecs.spawn((
                NetId(EntityId(905)),
                Position(Vec2::new(1.0, 0.0)),
                EntityKind::Enemy(1),
                Health {
                    current: 10_000,
                    max: 10_000,
                },
            ));
            {
                let s = w.sessions.get_mut(&sid).unwrap();
                s.montado = montado;
                s.montado_em = 1.0;
                s.equipment.weapon = Some(shared::item_id::KATANA);
                s.target = Some(EntityId(905));
                s.stats.attack_damage = 100;
                s.stats.crit_chance = 0.0;
                s.stamina_current = 1000.0;
            }
            for n in 0..60 {
                w.sessions.get_mut(&sid).unwrap().pending_input =
                    Some(shared::protocol::InputFrame {
                        seq: n,
                        tick: n,
                        move_dir: Vec2::ZERO,
                        aim: Vec2::X,
                        buttons: 0,
                    });
                w.step(1.0 / 30.0);
            }
            assert_eq!(w.sessions[&sid].montado, montado);
            let hp = w.ecs.get::<&Health>(alvo).unwrap().current;
            10_000 - hp
        };
        let a_pe = lutar(false);
        assert!(a_pe > 0);
        assert_eq!(lutar(true), a_pe);
    }

    #[test]
    fn ataque_montado_atinge_chefe_sem_desmontar() {
        let (mut w, sid) = mundo();
        w.safe_zone = false;
        w.imortal = false;
        let (mut tag, _) = w.build_enemy_tag(7, Vec2::ZERO, 0.0, Vec2::X);
        tag.is_boss = true;
        tag.stats.defense = 0;
        tag.stats.damage_reduction_pct = 0.0;
        let alvo = w.ecs.spawn((
            NetId(EntityId(905)),
            Position(Vec2::X),
            EntityKind::Enemy(7),
            Health {
                current: 10000,
                max: 10000,
            },
            tag,
        ));
        w.pedir_montar(sid);
        assert!(w.sessions[&sid].montando_ate > 0.0);
        w.sim_time_s += cat::MONTAR_S;
        w.avancar_montarias();
        w.sessions.get_mut(&sid).unwrap().target = Some(EntityId(905));
        w.pending_skill_hits.push(PendingSkillHit {
            drain_tier: 0,
            target_net: EntityId(905),
            attacker_net: EntityId(904),
            damage: 100,
            hurt_dir: Vec2::X,
            is_crit: false,
            from_player: true,
            knockback: 0.0,
        });
        w.step(1.0 / 30.0);
        assert!(w.sessions[&sid].montado);
        assert!(w.ecs.get::<&Health>(alvo).unwrap().current < 10000);
    }

    #[test]
    fn dano_no_mundo_reduz_hp_sem_desmontar() {
        let (mut w, sid) = mundo();
        w.safe_zone = false;
        w.imortal = false;
        {
            let s = w.sessions.get_mut(&sid).unwrap();
            s.montado = true;
            s.montado_em = 1.0;
            s.stats.hp_max = 100;
            s.stats.defense = 0;
            s.stats.damage_reduction_pct = 0.0;
            s.stats.hp_regen = 0.0;
            s.poise_current = 0.0;
        }
        for _ in 0..7 {
            w.pending_skill_hits.push(PendingSkillHit {
                drain_tier: 0,
                target_net: EntityId(904),
                attacker_net: EntityId(999),
                damage: 1,
                hurt_dir: Vec2::X,
                is_crit: false,
                from_player: false,
                knockback: 0.0,
            });
            w.step(1.0 / 30.0);
        }
        let s = &w.sessions[&sid];
        assert!(s.montado);
        assert_eq!(s.montaria_firmeza, cat::FIRMEZA_MAX);
        assert_eq!(s.dungeon.montaria_bloqueada_ate_ms, 0);
        let hp = w.ecs.get::<&Health>(s.entity.unwrap()).unwrap();
        assert_eq!(hp.current, 93, "montaria nao absorve o dano");
    }

    #[test]
    /// The Teleport Scroll is a real item again (15/11/2026): it lands in
    /// the bag as itself, no longer turned into copper.
    fn teleporte_entra_na_bolsa_como_pergaminho() {
        let mut bolsa = vec![shared::InventorySlot::default(); shared::INVENTORY_SLOTS + 2];
        assert!(add_to_inventory(
            &mut bolsa,
            shared::item_id::PERGAMINHO_TELEPORTE,
            3,
            None
        ));
        assert_eq!(
            bolsa
                .iter()
                .filter(|i| i.item_id == shared::item_id::PERGAMINHO_TELEPORTE)
                .map(|i| i.qty)
                .sum::<u32>(),
            3
        );
        assert!(!bolsa.iter().any(|i| i.item_id == shared::item_id::COPPER));
    }
}
