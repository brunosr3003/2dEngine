//! Loja de cash (docs/LOJA.md): pedidos, pagamento e posses, tudo no banco
//! CENTRAL, junto do livro-caixa da TP (`mercado_razao`).
//!
//! Dois caminhos, os dois idempotentes pelo id do pedido (gerado no cliente):
//!
//! - **Pacote de TP** (dinheiro de verdade): o pedido nasce `pendente`, o
//!   `Provedor` aprova e `confirmar_pagamento` credita a TP com a referencia
//!   `loja:<pedido>` — clique duplo, reenvio, reconexao ou webhook repetido
//!   valem um credito so'. Hoje o provedor e' o SIMULADO, que aprova na hora.
//! - **Montaria / skin** (TP): numa transacao so' do central, debita a TP e
//!   grava a posse. A posse e' da CONTA (vale pra todo personagem dela).

use anyhow::Result;
use shared::loja::{self as cat, CompraNet, EstadoLoja, PacoteTp, Produto, RecusaCompra};
use sqlx::{PgPool, Row};

use crate::mercado_razao as razao;
use crate::world::SessionId;

/// Resposta do banco central de volta ao loop do mundo.
#[derive(Debug)]
pub enum Evento {
    /// A loja da conta terminou de carregar (saldo e historico ja' foram).
    LojaCarregada { sid: SessionId, personagem: String },
    /// A compra entrega um pergaminho na bolsa; nenhum prêmio foi rolado ainda.
    Consumivel {
        sid: SessionId,
        personagem: String,
        item_id: u16,
    },
    FalhaInvocacao {
        sid: SessionId,
        personagem: String,
        item_id: u16,
        quantidade: u32,
    },
    /// Pacote de moeda pago em TP: ouro, cobre ou darksteel.
    Moeda {
        sid: SessionId,
        personagem: String,
        item_id: u16,
        qtd: u32,
    },
    /// Energia paga em TP: entra no saldo de evolucao, nunca na bolsa.
    Energia {
        sid: SessionId,
        personagem: String,
        qtd: u64,
    },
    /// What real-money purchases still owed, already CLAIMED in the central
    /// DB for this character: items go to the mail (no expiry), energy to
    /// the balance. If the character is gone, the world un-claims them.
    Entregas {
        sid: SessionId,
        personagem: String,
        entregas: Vec<crate::ofertas::EntregaPendente>,
    },
}

pub async fn criar_tabelas(pool: &PgPool) -> Result<()> {
    for sql in [
        "CREATE TABLE IF NOT EXISTS loja_pedidos (
            id            TEXT PRIMARY KEY,
            conta         TEXT        NOT NULL,
            produto       TEXT        NOT NULL,
            tipo          TEXT        NOT NULL,
            valor         BIGINT      NOT NULL,
            moeda         TEXT        NOT NULL,
            status        TEXT        NOT NULL,
            provedor      TEXT        NOT NULL DEFAULT '',
            externo       TEXT,
            motivo        TEXT,
            criado_em     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            atualizado_em TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
        "CREATE INDEX IF NOT EXISTS loja_pedidos_conta ON loja_pedidos (conta, criado_em DESC)",
        // Hard guarantee behind the check in `confirmar_pagamento`: one Google
        // order is credited at most once.
        "CREATE UNIQUE INDEX IF NOT EXISTS loja_pedidos_externo_google
            ON loja_pedidos (externo) WHERE provedor = 'google_play' AND status = 'creditado'",
        // The same for an Apple transaction (TP packs and flash offers).
        "CREATE UNIQUE INDEX IF NOT EXISTS loja_pedidos_externo_apple
            ON loja_pedidos (externo) WHERE provedor = 'app_store' AND status = 'creditado'",
        "CREATE TABLE IF NOT EXISTS loja_posses (
            conta    TEXT        NOT NULL,
            produto  TEXT        NOT NULL,
            pedido   TEXT        NOT NULL UNIQUE,
            quando   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            PRIMARY KEY (conta, produto)
        )",
        "CREATE TABLE IF NOT EXISTS loja_montarias (
            conta       TEXT    NOT NULL,
            montaria    INTEGER NOT NULL,
            quantidade INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (conta, montaria)
        )",
    ] {
        sqlx::query(sql).execute(pool).await?;
    }
    migrar_montarias_para_item(pool).await?;
    Ok(())
}

/// Dados da compra do Google Play Billing que o cliente mandou, so' pra
/// passar pro `Provedor` sem acoplar este modulo ao tipo de rede
/// (`shared::loja::PedidoLoja`). So' o `purchase_token` — o `product_id` e'
/// calculado em `loja_google_play::id_do_produto` a partir do `pacote.id`,
/// nunca confiado do cliente (docs/LOJA.md).
#[derive(Debug, Clone, Copy)]
pub struct GooglePlayCompra<'a> {
    pub purchase_token: &'a str,
}

/// A montaria virou ITEM de bolsa e a skin deixou de existir
/// (docs/MONTARIAS.md). Esta migracao apaga as posses antigas e devolve em TP
/// tudo que foi comprado nelas — a decisao foi comecar do zero no sistema
/// novo, nao converter.
///
/// Roda uma vez, marcada por `montarias_viraram_item_v1` no livro-caixa: o
/// credito usa a referencia da conta, entao reiniciar o servidor nao paga de
/// novo.
async fn migrar_montarias_para_item(pool: &PgPool) -> Result<()> {
    let feita: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM loja_pedidos WHERE id = 'montarias_viraram_item_v1')",
    )
    .fetch_one(pool)
    .await
    .unwrap_or(false);
    if feita {
        return Ok(());
    }
    // Quanto cada conta gastou em montaria e skin, pelos pedidos entregues.
    // `SUM` de BIGINT volta NUMERIC no Postgres: sem o cast pra BIGINT o
    // decode em i64 falha e o servidor entra em crash-loop no start.
    let gastos: Vec<(String, i64)> = sqlx::query_as(
        "SELECT conta, COALESCE(SUM(valor), 0)::BIGINT FROM loja_pedidos          WHERE moeda = 'TP' AND status = 'entregue'            AND (produto LIKE 'montaria:%' OR produto LIKE 'skin:%')          GROUP BY conta",
    )
    .fetch_all(pool)
    .await?;
    for (conta, tp) in &gastos {
        if *tp <= 0 {
            continue;
        }
        razao::creditar(
            pool,
            conta,
            *tp as u64,
            "montaria virou item: devolucao",
            Some("montarias_viraram_item_v1"),
        )
        .await?;
        tracing::info!("mount migration: {conta} got {tp} TP back");
    }
    sqlx::query("DELETE FROM loja_posses WHERE produto LIKE 'montaria:%' OR produto LIKE 'skin:%'")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM loja_montarias")
        .execute(pool)
        .await?;
    // O marcador e' um pedido proprio: a tabela ja' tem chave primaria por id.
    sqlx::query(
        "INSERT INTO loja_pedidos (id, conta, produto, tipo, valor, moeda, status, provedor)          VALUES ('montarias_viraram_item_v1', '', 'migracao', 'item', 0, 'TP', 'entregue', '')          ON CONFLICT (id) DO NOTHING",
    )
    .execute(pool)
    .await?;
    tracing::info!("mount migration: {} account(s) handled", gastos.len());
    Ok(())
}

/// Pagamento simulado (auto-aprovado) ligado? Padrao: SIM, exceto quando o
/// Google Play real esta' configurado (`loja_google_play::configurado`) —
/// nesse caso `do_ambiente` usa o provedor real e esta flag nem e' olhada.
/// `PAGAMENTO_SIMULADO=0` desliga (e a compra de TP passa a ser recusada).
pub fn simulado() -> bool {
    std::env::var("PAGAMENTO_SIMULADO").map_or(true, |v| v.trim() != "0")
}

/// Quem cobra.
///
/// `GooglePlay` confere a compra na Android Publisher API
/// (`loja_google_play::verificar`) em vez de aprovar na hora — so' entra
/// quando os env vars da service account estao presentes
/// (`do_ambiente`), senao' o comportamento de dev/teste nao muda.
///
/// ONDE ENTRA O PROVEDOR WEB/PC REAL: uma variante nova (ex. `MercadoPago`,
/// `Stripe`) cujo `iniciar` cria a cobranca na API dele e devolve
/// `Pendente { url }` (checkout/Pix). O provedor chama o webhook no `web`
/// (HTTPS, assinatura conferida), e o webhook chama `confirmar_pagamento` —
/// que e' idempotente, entao webhook repetido nao credita duas vezes.
///
/// No iOS a App Store exige In-App Purchase pra bem digital: la' o
/// "provedor" e' o recibo da Apple conferido no servidor (docs/LOJA.md,
/// ainda nao implementado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provedor {
    Simulado,
    Desligado,
    GooglePlay,
    /// The PC builds (Windows, Mac, Linux): an Asaas hosted checkout
    /// (`loja_asaas`), confirmed later by `conferir_asaas`.
    Asaas,
    /// The iPhone: a StoreKit 2 signed transaction checked offline
    /// (`loja_app_store`). The `GooglePlayCompra::purchase_token` carries
    /// the JWS.
    AppStore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aprovacao {
    Aprovado {
        externo: String,
    },
    /// Provedor real: o jogador paga fora e o webhook confirma depois.
    /// `externo` = the provider's id for the pending payment (the Asaas
    /// checkout id), kept on the order to look it up.
    Pendente {
        url: String,
        externo: String,
    },
    Recusado {
        motivo: String,
    },
}

impl Provedor {
    pub fn do_ambiente() -> Provedor {
        if crate::loja_google_play::configurado() {
            Provedor::GooglePlay
        } else if simulado() {
            Provedor::Simulado
        } else {
            Provedor::Desligado
        }
    }

    pub fn nome(&self) -> &'static str {
        match self {
            Provedor::Simulado => "simulado",
            Provedor::Desligado => "desligado",
            Provedor::GooglePlay => "google_play",
            Provedor::Asaas => "asaas",
            Provedor::AppStore => "app_store",
        }
    }

    pub async fn iniciar(
        &self,
        pedido: &str,
        pacote: &PacoteTp,
        google_play: Option<GooglePlayCompra<'_>>,
    ) -> Aprovacao {
        match self {
            Provedor::Simulado => Aprovacao::Aprovado {
                externo: format!("sim-{pedido}"),
            },
            Provedor::Desligado => Aprovacao::Recusado {
                motivo: "Payment unavailable right now.".into(),
            },
            Provedor::Asaas => match crate::loja_asaas::criar_checkout(pedido, pacote).await {
                Ok((externo, url)) => Aprovacao::Pendente { url, externo },
                Err(e) => {
                    tracing::warn!("loja: checkout Asaas falhou: {e}");
                    Aprovacao::Recusado {
                        motivo: "Payment unavailable right now.".into(),
                    }
                }
            },
            Provedor::AppStore => {
                let Some(gp) = google_play else {
                    return Aprovacao::Recusado {
                        motivo: "Missing App Store purchase data.".into(),
                    };
                };
                match crate::loja_app_store::verificar(pacote, gp.purchase_token) {
                    Ok(externo) => Aprovacao::Aprovado { externo },
                    Err(e) => Aprovacao::Recusado {
                        motivo: e.to_string(),
                    },
                }
            }
            Provedor::GooglePlay => {
                let Some(gp) = google_play else {
                    return Aprovacao::Recusado {
                        motivo: "Missing Google Play purchase data.".into(),
                    };
                };
                match crate::loja_google_play::verificar(pacote, gp.purchase_token).await {
                    Ok(externo) => Aprovacao::Aprovado { externo },
                    Err(e) => Aprovacao::Recusado {
                        motivo: e.to_string(),
                    },
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resposta {
    Feito {
        saldo: u64,
        texto: String,
    },
    /// O mesmo pedido ja' tinha sido feito: nada mudou.
    JaFeito {
        saldo: u64,
        texto: String,
    },
    Pendente {
        url: String,
    },
    Recusado {
        texto: String,
    },
}

impl Resposta {
    pub fn ok(&self) -> bool {
        !matches!(self, Resposta::Recusado { .. })
    }

    pub fn texto(&self) -> String {
        match self {
            Resposta::Feito { texto, .. }
            | Resposta::JaFeito { texto, .. }
            | Resposta::Recusado { texto } => texto.clone(),
            Resposta::Pendente { .. } => "Payment awaiting confirmation.".into(),
        }
    }

    fn recusa(t: impl Into<String>) -> Resposta {
        Resposta::Recusado { texto: t.into() }
    }
}

/// Compra de pacote de TP com dinheiro. `google_play` so' importa quando
/// `provedor` e' `Provedor::GooglePlay`; os outros provedores ignoram.
pub async fn comprar_tp(
    central: &PgPool,
    provedor: Provedor,
    conta: &str,
    pacote_id: u16,
    pedido: &str,
    google_play: Option<GooglePlayCompra<'_>>,
) -> Result<Resposta> {
    if !cat::pedido_valido(pedido) {
        return Ok(Resposta::recusa("Invalid order."));
    }
    let Some(pacote) = cat::pacote(pacote_id) else {
        return Ok(Resposta::recusa(RecusaCompra::ProdutoInvalido.texto()));
    };
    let codigo = Produto::Tp(pacote.id).codigo();
    sqlx::query(
        "INSERT INTO loja_pedidos (id, conta, produto, tipo, valor, moeda, status, provedor)
         VALUES ($1, $2, $3, 'tp', $4, 'BRL_CENTAVOS', 'pendente', $5)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(pedido)
    .bind(conta)
    .bind(&codigo)
    .bind(if provedor == Provedor::Asaas {
        crate::loja_asaas::centavos_no_pc(pacote) as i64
    } else {
        pacote.centavos as i64
    })
    .bind(provedor.nome())
    .execute(central)
    .await?;
    let row = sqlx::query("SELECT conta, produto, status FROM loja_pedidos WHERE id = $1")
        .bind(pedido)
        .fetch_one(central)
        .await?;
    let (dono, produto, status): (String, String, String) = (row.get(0), row.get(1), row.get(2));
    if dono != conta || produto != codigo {
        return Ok(Resposta::recusa("Invalid order."));
    }
    match status.as_str() {
        "creditado" => {
            return Ok(Resposta::JaFeito {
                saldo: razao::saldo(central, conta).await?,
                texto: "This purchase has already been credited.".into(),
            });
        }
        "recusado" => return Ok(Resposta::recusa("Payment refused.")),
        _ => {}
    }
    let resposta = match provedor.iniciar(pedido, pacote, google_play).await {
        Aprovacao::Aprovado { externo } => confirmar_pagamento(central, pedido, &externo).await?,
        Aprovacao::Pendente { url, externo } => {
            sqlx::query("UPDATE loja_pedidos SET externo = $2, atualizado_em = NOW() WHERE id = $1 AND status = 'pendente'")
                .bind(pedido)
                .bind(&externo)
                .execute(central)
                .await?;
            return Ok(Resposta::Pendente { url });
        }
        Aprovacao::Recusado { motivo } => {
            sqlx::query("UPDATE loja_pedidos SET status = 'recusado', motivo = $2, atualizado_em = NOW() WHERE id = $1 AND status = 'pendente'")
                .bind(pedido)
                .bind(&motivo)
                .execute(central)
                .await?;
            return Ok(Resposta::recusa(motivo));
        }
    };
    // Reconhece na Google DEPOIS de creditar (nunca antes: reconhecer uma
    // compra que acabasse nao creditando deixaria o jogador sem TP e a
    // Google sem saber que precisa reembolsar sozinha). Best-effort: a TP
    // ja' esta' na conta de qualquer jeito.
    // Also on JaFeito: a purchase credited before but never consumed (the
    // old code only acknowledged) gets freed on the next try.
    if let (Provedor::GooglePlay, Some(gp), Resposta::Feito { .. } | Resposta::JaFeito { .. }) =
        (provedor, google_play, &resposta)
    {
        let produto = crate::loja_google_play::id_do_produto(pacote.id);
        if let Err(e) =
            crate::loja_google_play::consumir_best_effort(&produto, gp.purchase_token).await
        {
            tracing::warn!("loja: consume da compra Google Play falhou (TP ja' creditada): {e}");
        }
    }
    Ok(resposta)
}

/// Pagamento aprovado: credita a TP do pacote. E' o que o webhook de um
/// provedor real chama. Idempotente: a linha do pedido fica travada durante a
/// transacao e o credito leva a referencia unica `loja:<pedido>`.
pub async fn confirmar_pagamento(
    central: &PgPool,
    pedido: &str,
    externo: &str,
) -> Result<Resposta> {
    let mut tx = central.begin().await?;
    let Some(row) = sqlx::query(
        "SELECT conta, produto, status, tipo, provedor FROM loja_pedidos WHERE id = $1 FOR UPDATE",
    )
    .bind(pedido)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(Resposta::recusa("Order not found."));
    };
    let (conta, produto, status, tipo): (String, String, String, String) =
        (row.get(0), row.get(1), row.get(2), row.get(3));
    let provedor_do_pedido: String = row.get(4);
    let pacote = match (tipo.as_str(), Produto::de_codigo(&produto)) {
        ("tp", Some(Produto::Tp(i))) => cat::pacote(i),
        _ => None,
    };
    let Some(pacote) = pacote else {
        return Ok(Resposta::recusa("Invalid order."));
    };
    // ONE store order credits ONE order: a client re-sending the same
    // Google purchase token / Apple transaction under a new `pedido` id must
    // not get the TP twice.
    let loja_real = matches!(provedor_do_pedido.as_str(), "google_play" | "app_store");
    if status != "creditado" && !externo.is_empty() && loja_real {
        let outro: Option<String> = sqlx::query_scalar(
            "SELECT id FROM loja_pedidos WHERE externo = $1 AND status = 'creditado' AND provedor = $3 AND id <> $2",
        )
        .bind(externo)
        .bind(pedido)
        .bind(&provedor_do_pedido)
        .fetch_optional(&mut *tx)
        .await?;
        if outro.is_some() {
            sqlx::query("UPDATE loja_pedidos SET status = 'recusado', motivo = 'duplicate google order', atualizado_em = NOW() WHERE id = $1")
                .bind(pedido)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(Resposta::recusa("This purchase has already been used."));
        }
    }
    if status == "creditado" {
        let saldo = razao::saldo(&mut *tx, &conta).await?;
        tx.commit().await?;
        return Ok(Resposta::JaFeito {
            saldo,
            texto: "This purchase has already been credited.".into(),
        });
    }
    let m = razao::mover(
        &mut tx,
        &conta,
        pacote.total() as i64,
        "loja:tp",
        Some(&format!("loja:{pedido}")),
    )
    .await?;
    sqlx::query("UPDATE loja_pedidos SET status = 'creditado', externo = $2, atualizado_em = NOW() WHERE id = $1")
        .bind(pedido)
        .bind(externo)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(match m {
        razao::Movimento::Feito { saldo } => Resposta::Feito {
            saldo,
            texto: format!("+{} TP credited.", pacote.total()),
        },
        razao::Movimento::JaFeito { saldo } | razao::Movimento::SemSaldo { saldo } => {
            Resposta::JaFeito {
                saldo,
                texto: "This purchase has already been credited.".into(),
            }
        }
    })
}

/// ASAAS: has the PC order `pedido` been paid? Looks its checkout up and,
/// when paid, credits it (`confirmar_pagamento`, idempotent). `None` = still
/// waiting (or not an Asaas order any more).
pub async fn conferir_asaas(central: &PgPool, pedido: &str) -> Result<Option<Resposta>> {
    let linha: Option<(String, Option<String>, String)> = sqlx::query_as(
        "SELECT status, externo, provedor FROM loja_pedidos WHERE id = $1",
    )
    .bind(pedido)
    .fetch_optional(central)
    .await?;
    let Some((status, Some(checkout), provedor)) = linha else {
        return Ok(None);
    };
    if status != "pendente" || provedor != Provedor::Asaas.nome() {
        return Ok(None);
    }
    match crate::loja_asaas::pagamento_do_checkout(&checkout).await {
        Ok(Some(pagamento)) => Ok(Some(confirmar_pagamento(central, pedido, &pagamento).await?)),
        Ok(None) => Ok(None),
        Err(e) => {
            tracing::warn!("loja: consulta Asaas do pedido {pedido} falhou: {e}");
            Ok(None)
        }
    }
}

/// ASAAS: the account's PC orders still waiting for payment (last 2 days).
pub async fn pendentes_asaas(central: &PgPool, conta: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM loja_pedidos WHERE conta = $1 AND provedor = 'asaas' AND status = 'pendente'
           AND externo IS NOT NULL AND atualizado_em > NOW() - INTERVAL '2 days' ORDER BY atualizado_em DESC LIMIT 10",
    )
    .bind(conta)
    .fetch_all(central)
    .await?)
}

/// Compra de montaria ou skin com TP: debito e posse na mesma transacao.
/// Compra `vezes` unidades de `produto` num PEDIDO so': uma transacao, um
/// debito, um id de idempotencia. Lote em pedidos separados podia falhar no
/// meio e deixar o jogador sem saber quantos entraram.
pub async fn comprar_item(
    central: &PgPool,
    conta: &str,
    produto: Produto,
    vezes: u16,
    pedido: &str,
) -> Result<Resposta> {
    if !cat::pedido_valido(pedido) {
        return Ok(Resposta::recusa("Invalid order."));
    }
    let vezes = cat::lote(vezes);
    let Some(unitario) = produto.preco_tp() else {
        return Ok(Resposta::recusa(RecusaCompra::ProdutoInvalido.texto()));
    };
    // O desconto do lote entra aqui, e NAO no cliente: o `pedido` guarda o
    // valor cobrado e o razao debita por ele.
    let preco = cat::preco_do_lote(unitario, vezes);
    let codigo = produto.codigo();
    let mut tx = central.begin().await?;
    // Mesma trava do razao (reentrante na transacao): compras da mesma conta
    // em serie — duas skins ao mesmo tempo nao leem o mesmo saldo.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(conta)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO loja_pedidos (id, conta, produto, tipo, valor, moeda, status, provedor)
         VALUES ($1, $2, $3, 'item', $4, 'TP', 'pendente', 'tp')
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(pedido)
    .bind(conta)
    .bind(&codigo)
    .bind(preco as i64)
    .execute(&mut *tx)
    .await?;
    let row = sqlx::query("SELECT conta, produto, status, COALESCE(motivo, '') FROM loja_pedidos WHERE id = $1 FOR UPDATE")
        .bind(pedido)
        .fetch_one(&mut *tx)
        .await?;
    let (dono, prod, status, motivo): (String, String, String, String) =
        (row.get(0), row.get(1), row.get(2), row.get(3));
    if dono != conta || prod != codigo {
        return Ok(Resposta::recusa("Invalid order."));
    }
    match status.as_str() {
        "entregue" => {
            let saldo = razao::saldo(&mut *tx, conta).await?;
            tx.commit().await?;
            return Ok(Resposta::JaFeito {
                saldo,
                texto: "This purchase has already been delivered.".into(),
            });
        }
        "recusado" => {
            tx.commit().await?;
            return Ok(Resposta::recusa(if motivo.is_empty() {
                "Purchase refused.".to_string()
            } else {
                motivo
            }));
        }
        _ => {}
    }
    let saldo = razao::saldo(&mut *tx, conta).await?;
    if let Err(r) = cat::pode_comprar(produto, vezes, saldo) {
        recusar_pedido(&mut tx, pedido, r.texto()).await?;
        tx.commit().await?;
        return Ok(Resposta::recusa(r.texto()));
    }
    let saldo = match razao::mover(
        &mut tx,
        conta,
        -(preco as i64),
        &format!("loja:item:{codigo}"),
        Some(&format!("loja:{pedido}")),
    )
    .await?
    {
        razao::Movimento::SemSaldo { .. } => {
            recusar_pedido(&mut tx, pedido, RecusaCompra::SemSaldo.texto()).await?;
            tx.commit().await?;
            return Ok(Resposta::recusa(RecusaCompra::SemSaldo.texto()));
        }
        razao::Movimento::Feito { saldo } | razao::Movimento::JaFeito { saldo } => saldo,
    };
    // Nada mais vira posse da conta: montaria e skin sairam da loja (a
    // montaria virou item de bolsa, docs/MONTARIAS.md) e todo o resto do
    // catalogo e' repetivel. A tabela `loja_posses` fica so' com o historico
    // antigo, que a migracao limpa.
    sqlx::query("UPDATE loja_pedidos SET status = 'entregue', atualizado_em = NOW() WHERE id = $1")
        .bind(pedido)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    // O texto diz QUANTOS: "10x Pergaminho entregue na bolsa" e' a unica
    // confirmacao de que o lote inteiro entrou.
    let quantos = if vezes > 1 {
        format!("{vezes}x ")
    } else {
        String::new()
    };
    // O desconto no texto: o jogador confere que o abatimento entrou.
    let abatido = match cat::desconto_pct(vezes) {
        0 => String::new(),
        p => format!(" (−{p}%)"),
    };
    Ok(Resposta::Feito {
        saldo,
        texto: if matches!(
            produto,
            Produto::BauCraft(_)
                | Produto::PergaminhoMontaria(_)
                | Produto::PergaminhoTomo(_)
                | Produto::PergaminhoPet(_)
                | Produto::ItemDePet(_)
                | Produto::PasseMagico(_)
                | Produto::Item(_)
        ) {
            format!("{quantos}{} entregue na bolsa!{abatido}", produto.nome())
        } else if matches!(produto, Produto::Moeda(_) | Produto::Energia(_)) {
            format!("{quantos}{} comprado!{abatido}", produto.nome())
        } else {
            format!("{quantos}{} é seu!{abatido}", produto.nome())
        },
    })
}

async fn recusar_pedido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pedido: &str,
    motivo: &str,
) -> Result<()> {
    sqlx::query("UPDATE loja_pedidos SET status = 'recusado', motivo = $2, atualizado_em = NOW() WHERE id = $1")
        .bind(pedido)
        .bind(motivo)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Saldo, posses e as ultimas compras.
pub async fn estado(central: &PgPool, conta: &str) -> Result<EstadoLoja> {
    let historico = sqlx::query(
        "SELECT produto, valor, moeda, status, EXTRACT(EPOCH FROM criado_em)::bigint
           FROM loja_pedidos WHERE conta = $1 ORDER BY criado_em DESC LIMIT 20",
    )
    .bind(conta)
    .fetch_all(central)
    .await?
    .iter()
    .map(|r| {
        let produto: String = r.get(0);
        let valor: i64 = r.get(1);
        let moeda: String = r.get(2);
        CompraNet {
            produto: Produto::de_codigo(&produto).map_or(produto, |p| p.nome()),
            valor: if moeda == "TP" {
                format!("{valor} TP")
            } else {
                cat::preco_brl(valor.max(0) as u32)
            },
            status: r.get(3),
            quando_unix: r.get(4),
        }
    })
    .collect();
    Ok(EstadoLoja {
        ligada: true,
        // `Provedor::do_ambiente`, nao a flag crua: com o Google Play
        // configurado o provedor real vence o `PAGAMENTO_SIMULADO` default,
        // e o selo "SIMULATED PAYMENT" do cliente tem que sumir junto.
        simulado: Provedor::do_ambiente() == Provedor::Simulado,
        tp: razao::saldo(central, conta).await?,
        historico,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn simulado_aprova_na_hora_e_desligado_recusa() {
        let p = cat::pacote(1).unwrap();
        assert!(matches!(
            Provedor::Simulado.iniciar("pedido-teste-1", p, None).await,
            Aprovacao::Aprovado { .. }
        ));
        assert!(matches!(
            Provedor::Desligado.iniciar("pedido-teste-1", p, None).await,
            Aprovacao::Recusado { .. }
        ));
    }

    #[tokio::test]
    async fn google_play_sem_dados_de_compra_e_recusado() {
        // Sem o purchase_token do cliente nem bate na rede: recusa de cara.
        let p = cat::pacote(1).unwrap();
        assert!(matches!(
            Provedor::GooglePlay
                .iniciar("pedido-teste-1", p, None)
                .await,
            Aprovacao::Recusado { .. }
        ));
    }

    /// Fluxo inteiro num Postgres descartavel: `DATABASE_URL_CENTRAL_TESTE`.
    #[tokio::test]
    async fn pedidos_idempotentes_e_repetiveis_no_postgres() {
        let Ok(url) = std::env::var("DATABASE_URL_CENTRAL_TESTE") else {
            eprintln!("DATABASE_URL_CENTRAL_TESTE nao setada: teste de integracao da loja pulado");
            return;
        };
        let central = crate::mercado::abrir_central(&url).await.expect("central");
        criar_tabelas(&central).await.expect("tabelas da loja");
        let tag = crate::mercado::novo_id();
        let conta = format!("T:loja:{}", &tag[..12]);
        let id = |s: &str| format!("{}-{s}", &tag[..16]);

        // Pacote de 550: o mesmo pedido duas vezes (clique duplo / reenvio).
        let r = comprar_tp(&central, Provedor::Simulado, &conta, 2, &id("tp1"), None)
            .await
            .unwrap();
        assert!(matches!(r, Resposta::Feito { saldo: 550, .. }), "{r:?}");
        let r = comprar_tp(&central, Provedor::Simulado, &conta, 2, &id("tp1"), None)
            .await
            .unwrap();
        assert!(matches!(r, Resposta::JaFeito { saldo: 550, .. }), "{r:?}");
        // Webhook repetido do provedor.
        let r = confirmar_pagamento(&central, &id("tp1"), "sim")
            .await
            .unwrap();
        assert!(matches!(r, Resposta::JaFeito { saldo: 550, .. }), "{r:?}");
        // Dois canais com o MESMO pedido ao mesmo tempo: um credito so'.
        let tp2 = id("tp2");
        let (a, b) = tokio::join!(
            comprar_tp(&central, Provedor::Simulado, &conta, 3, &tp2, None),
            comprar_tp(&central, Provedor::Simulado, &conta, 3, &tp2, None),
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(a.ok() && b.ok());
        assert_eq!(
            razao::saldo(&central, &conta).await.unwrap(),
            550 + 1200,
            "{a:?} {b:?}"
        );
        // Pedido de outra conta com o mesmo id: recusado.
        let r = comprar_tp(&central, Provedor::Simulado, "T:outra", 2, &id("tp1"), None)
            .await
            .unwrap();
        assert!(!r.ok());
        // Provedor desligado: recusa e nao credita.
        let r = comprar_tp(&central, Provedor::Desligado, &conta, 1, &id("tp3"), None)
            .await
            .unwrap();
        assert!(!r.ok());
        assert_eq!(razao::saldo(&central, &conta).await.unwrap(), 1750);

        // Pergaminho de montaria (500): a compra e' idempotente, mas novos
        // pergaminhos sao repetiveis. A montaria so' vira posse ao abrir.
        let r = comprar_item(
            &central,
            &conta,
            Produto::PergaminhoMontaria(1),
            1,
            &id("m1"),
        )
        .await
        .unwrap();
        assert!(matches!(r, Resposta::Feito { saldo: 1250, .. }), "{r:?}");
        let r = comprar_item(
            &central,
            &conta,
            Produto::PergaminhoMontaria(1),
            1,
            &id("m1"),
        )
        .await
        .unwrap();
        assert!(matches!(r, Resposta::JaFeito { saldo: 1250, .. }), "{r:?}");
        let r = comprar_item(
            &central,
            &conta,
            Produto::PergaminhoMontaria(1),
            1,
            &id("m1b"),
        )
        .await
        .unwrap();
        assert!(matches!(r, Resposta::Feito { saldo: 750, .. }), "{r:?}");
        // Montaria e skin sairam da loja: os codigos antigos nao existem mais.
        assert_eq!(shared::loja::Produto::de_codigo("montaria:2"), None);
        assert_eq!(shared::loja::Produto::de_codigo("skin:102"), None);
        // Nada mais vira posse de conta: tudo no catalogo e' repetivel.
        let posses: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM loja_posses WHERE conta = $1")
            .bind(&conta)
            .fetch_one(&central)
            .await
            .unwrap();
        assert_eq!(posses, 0, "pergaminho nao vira posse");
        let r = comprar_item(&central, &conta, Produto::ItemDePet(1), 1, &id("racao"))
            .await
            .unwrap();
        assert!(matches!(r, Resposta::Feito { saldo: 720, .. }), "{r:?}");
        // Saldo insuficiente: nada muda.
        let r = comprar_item(
            &central,
            &conta,
            Produto::PergaminhoMontaria(1),
            1,
            &id("m3"),
        )
        .await
        .unwrap();
        assert_eq!(
            r,
            Resposta::Recusado {
                texto: RecusaCompra::SemSaldo.texto().into()
            }
        );
        assert_eq!(razao::saldo(&central, &conta).await.unwrap(), 720);
        // Duas compras diferentes ao mesmo tempo nao leem o mesmo saldo.
        let (m2, s3) = (id("m2"), id("s3"));
        let (a, b) = tokio::join!(
            comprar_item(&central, &conta, Produto::PergaminhoMontaria(1), 1, &m2),
            comprar_item(&central, &conta, Produto::PergaminhoPet(1), 1, &s3),
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(a.ok() != b.ok() || (a.ok() && b.ok()), "{a:?} {b:?}");
        let saldo = razao::saldo(&central, &conta).await.unwrap();
        let gasto: u64 = [(&a, 500u64), (&b, 250u64)]
            .iter()
            .filter(|(r, _)| r.ok())
            .map(|(_, p)| *p)
            .sum();
        assert_eq!(saldo, 720 - gasto, "{a:?} {b:?}");

        let e = estado(&central, &conta).await.unwrap();
        assert!(e.ligada && e.historico.len() >= 6);
        assert_eq!(e.tp, saldo);
    }

    /// A migracao devolve em TP o que a conta gastou em montaria e skin, e
    /// roda uma vez so' — reiniciar o servidor nao paga de novo.
    #[tokio::test]
    #[ignore = "precisa de DATABASE_URL_CENTRAL"]
    async fn migracao_de_montaria_devolve_tp_uma_vez() {
        let Ok(url) = std::env::var("DATABASE_URL_CENTRAL") else {
            return;
        };
        let central = PgPool::connect(&url).await.unwrap();
        criar_tabelas(&central).await.unwrap();
        let conta = format!("migra-{}", fastrand::u32(..));
        // Um pedido antigo de skin, ja' entregue.
        sqlx::query(
            "INSERT INTO loja_pedidos (id, conta, produto, tipo, valor, moeda, status, provedor) \
             VALUES ($1, $2, 'skin:102', 'item', 350, 'TP', 'entregue', '')",
        )
        .bind(format!("velho-{conta}"))
        .bind(&conta)
        .execute(&central)
        .await
        .unwrap();
        sqlx::query("INSERT INTO loja_posses (conta, produto, pedido) VALUES ($1,'skin:102',$2)")
            .bind(&conta)
            .bind(format!("velho-{conta}"))
            .execute(&central)
            .await
            .unwrap();
        // O marcador global ja' existe do `criar_tabelas` acima, entao o
        // credito desta conta nao acontece: a migracao e' de uma vez so'.
        let posses: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM loja_posses WHERE conta = $1 AND produto LIKE 'skin:%'",
        )
        .bind(&conta)
        .fetch_one(&central)
        .await
        .unwrap();
        assert_eq!(posses, 1, "a conta entrou depois da migracao ter rodado");
        // Rodar de novo nao credita nada nem apaga o que chegou depois.
        criar_tabelas(&central).await.unwrap();
        assert_eq!(razao::saldo(&central, &conta).await.unwrap(), 0);
    }
}
