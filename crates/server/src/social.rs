//! Social persistence in the realm's database. No write runs on the tick.
//! Transactions serialise the social mutations so limits and roles are
//! validated even when requests arrive simultaneously on different channels.
use anyhow::{bail, Result};
use shared::social::*;
use sqlx::{PgConnection, PgPool, Row};

pub async fn init(pool: &PgPool) -> Result<()> {
    for sql in [
        "CREATE TABLE IF NOT EXISTS social_amigos (de TEXT NOT NULL REFERENCES characters(name), para TEXT NOT NULL REFERENCES characters(name), aceito BOOLEAN NOT NULL DEFAULT FALSE, PRIMARY KEY(de,para), CHECK(de <> para))",
        "CREATE TABLE IF NOT EXISTS social_cartas (id BIGSERIAL PRIMARY KEY, de TEXT NOT NULL REFERENCES characters(name), para TEXT NOT NULL REFERENCES characters(name), assunto TEXT NOT NULL, texto TEXT NOT NULL, quando BIGINT NOT NULL, lida BOOLEAN NOT NULL DEFAULT FALSE)",
        "CREATE INDEX IF NOT EXISTS social_caixa ON social_cartas(para,id DESC)",
        "CREATE TABLE IF NOT EXISTS social_clas (id BIGSERIAL PRIMARY KEY, nome TEXT NOT NULL, lider TEXT NOT NULL REFERENCES characters(name), aviso TEXT NOT NULL DEFAULT '')",
        "CREATE UNIQUE INDEX IF NOT EXISTS social_nome_cla ON social_clas(lower(nome))",
        "CREATE TABLE IF NOT EXISTS social_membros (nome TEXT PRIMARY KEY REFERENCES characters(name), cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE)",
        "CREATE TABLE IF NOT EXISTS social_convites (nome TEXT NOT NULL REFERENCES characters(name), cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, de TEXT NOT NULL, PRIMARY KEY(nome,cla))",
        "CREATE TABLE IF NOT EXISTS social_envios (nome TEXT PRIMARY KEY REFERENCES characters(name), quando BIGINT NOT NULL)",
        // Clan tag (12/11/2026). NULL/'' = a clan made before tags existed.
        "ALTER TABLE social_clas ADD COLUMN IF NOT EXISTS tag TEXT NOT NULL DEFAULT ''",
        "CREATE UNIQUE INDEX IF NOT EXISTS social_tag_cla ON social_clas(lower(tag)) WHERE tag <> ''",
        // Rank inside the clan: `shared::social::cargo` (the leader stays in social_clas.lider).
        "ALTER TABLE social_membros ADD COLUMN IF NOT EXISTS cargo SMALLINT NOT NULL DEFAULT 0",
        // Realm-wide presence: one row per character, refreshed by the channel
        // that has them (`bater_presenca`), so "online" means ANY channel.
        "CREATE TABLE IF NOT EXISTS social_presenca (nome TEXT PRIMARY KEY, zona TEXT NOT NULL, canal TEXT NOT NULL, nivel INTEGER NOT NULL DEFAULT 0, conjunto SMALLINT NOT NULL DEFAULT 255, online BOOLEAN NOT NULL DEFAULT FALSE, visto BIGINT NOT NULL DEFAULT 0)",
        // PK points and position at the last beat (16/11/2026): the blacklist
        // shows where a red name is, on any channel (`lista_negra`).
        "ALTER TABLE social_presenca ADD COLUMN IF NOT EXISTS pk INTEGER NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS x REAL NOT NULL DEFAULT 0, ADD COLUMN IF NOT EXISTS y REAL NOT NULL DEFAULT 0",
        // The blacklist: names a character keeps an eye on (`shared::pk::MAX_LISTA_NEGRA`).
        "CREATE TABLE IF NOT EXISTS social_blacklist (dono TEXT NOT NULL REFERENCES characters(name) ON DELETE CASCADE ON UPDATE CASCADE, alvo TEXT NOT NULL REFERENCES characters(name) ON DELETE CASCADE ON UPDATE CASCADE, quando BIGINT NOT NULL, PRIMARY KEY(dono,alvo), CHECK(dono <> alvo))",
        // A body left in the world by a character with PK (`shared::pk::PERMANENCIA_S`):
        // logging in on another channel is sent to this one, to take it back.
        "CREATE TABLE IF NOT EXISTS pk_permanencia (nome TEXT PRIMARY KEY, zona TEXT NOT NULL, canal TEXT NOT NULL, host TEXT NOT NULL, ate BIGINT NOT NULL)",
        // TERRITORIES (docs/TERRITORIOS.md): which clan holds which islet
        // (`mar::ilhotas` index). One islet per clan; a dissolved clan frees it.
        "CREATE TABLE IF NOT EXISTS territorios (ilhota SMALLINT PRIMARY KEY, cla BIGINT NOT NULL UNIQUE REFERENCES social_clas(id) ON DELETE CASCADE, desde BIGINT NOT NULL)",
        // Phase 6: a clan holds ONE sea islet and ONE main-island fort
        // (`territorio::PRIMEIRO_FORTE`): unique per (clan, kind), not per clan.
        "ALTER TABLE territorios DROP CONSTRAINT IF EXISTS territorios_cla_key",
        "CREATE UNIQUE INDEX IF NOT EXISTS territorios_cla_tipo ON territorios (cla, (ilhota >= 100))",
        // CLAN FLAGS: the preset (`bandeira::Bandeira` packed); NULL = the
        // clan's default (`Bandeira::do_cla`). Read as Option, never NOT NULL.
        "ALTER TABLE social_clas ADD COLUMN IF NOT EXISTS bandeira INTEGER",
        // TERRITORIES phase 4: every upgrade track's level (`territorio::
        // trilha`), Postgres arrays are 1-based (niveis[1] = the village).
        "ALTER TABLE territorios ADD COLUMN IF NOT EXISTS niveis SMALLINT[] NOT NULL DEFAULT '{1,0,0,0,0,0,0,0}'",
        // TERRITORIES phase 5: the shield after a conquest, the defender's war
        // slot, and the declared wars (one per islet per weekend).
        "ALTER TABLE territorios ADD COLUMN IF NOT EXISTS escudo_ate BIGINT NOT NULL DEFAULT 0",
        // The weekly upkeep: when it is next due (0 = set at the first
        // reading: the first week is free) and the unpaid weeks.
        "ALTER TABLE territorios ADD COLUMN IF NOT EXISTS manutencao_em BIGINT NOT NULL DEFAULT 0",
        "ALTER TABLE territorios ADD COLUMN IF NOT EXISTS atrasos SMALLINT NOT NULL DEFAULT 0",
        "CREATE TABLE IF NOT EXISTS territorio_agenda (ilhota SMALLINT PRIMARY KEY, dia SMALLINT NOT NULL DEFAULT 6, hora SMALLINT NOT NULL DEFAULT 20)",
        "CREATE TABLE IF NOT EXISTS territorio_guerras (id BIGSERIAL PRIMARY KEY, ilhota SMALLINT NOT NULL, atacante BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, sabado BIGINT NOT NULL, estado SMALLINT NOT NULL DEFAULT 0, vencedor BIGINT, UNIQUE(ilhota, sabado))",
        // CLAN FLAGS, the uploaded image: one per clan, already LARG x ALT
        // RGBA (the site reduces it); estado = bandeira::IMAGEM_* (1 pending,
        // 2 approved, 3 refused). Shown only once approved in the Panopticon.
        "CREATE TABLE IF NOT EXISTS cla_bandeira_imagem (cla BIGINT PRIMARY KEY REFERENCES social_clas(id) ON DELETE CASCADE, pixels BYTEA NOT NULL, estado SMALLINT NOT NULL, enviada BIGINT NOT NULL, enviada_por TEXT NOT NULL, revisada_por TEXT)",
        // Reports on a clan's flag image (once per player per flag); the
        // Panopticon sorts by them. A new upload clears them.
        "CREATE TABLE IF NOT EXISTS cla_bandeira_denuncias (cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, nome TEXT NOT NULL, quando BIGINT NOT NULL, PRIMARY KEY(cla,nome))",
        // TERRITORIES 4.6: the clan bank (the islet's gathering tax lands
        // here; invaders can loot part of it in a siege).
        "CREATE TABLE IF NOT EXISTS cla_pontos (cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, nome TEXT NOT NULL, pontos BIGINT NOT NULL DEFAULT 0, PRIMARY KEY(cla,nome))",
        "CREATE TABLE IF NOT EXISTS cla_banco (cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, item INTEGER NOT NULL, qtd BIGINT NOT NULL, PRIMARY KEY(cla,item))",
        // One-time upload codes (the game asks, the site spends).
        "CREATE TABLE IF NOT EXISTS cla_bandeira_codigos (codigo TEXT PRIMARY KEY, cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, nome TEXT NOT NULL, expira BIGINT NOT NULL)",
        // THE ISLET'S OWNER (NULL = the leader) and THE ISLET CHEST.
        "ALTER TABLE territorios ADD COLUMN IF NOT EXISTS dono TEXT",
        "CREATE TABLE IF NOT EXISTS ilhota_bau (ilhota SMALLINT NOT NULL, cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, item INTEGER NOT NULL, qtd BIGINT NOT NULL, PRIMARY KEY(ilhota,item))",
        // CLAN QUESTS (`shared::missoes_cla`): the ones each clan claimed.
        "CREATE TABLE IF NOT EXISTS cla_missoes (cla BIGINT NOT NULL REFERENCES social_clas(id) ON DELETE CASCADE, missao SMALLINT NOT NULL, quando BIGINT NOT NULL, PRIMARY KEY(cla,missao))",
    ] {
        sqlx::query(sql).execute(pool).await?;
    }
    crate::correio_admin::init(pool).await?;
    // Kill letters (`carta_de_abate`) are system campaigns; this says who killed.
    sqlx::query("ALTER TABLE social_campanhas ADD COLUMN IF NOT EXISTS matador TEXT")
        .execute(pool)
        .await?;
    Ok(())
}

/// The kill letter: a SYSTEM official letter (no staff behind it, no
/// attachments) to `para`, remembering `matador` for its "Add to blacklist".
/// Only the newest `shared::pk::MAX_CARTAS_DE_ABATE` are kept.
/// A system letter (from "Tempest") with attachments, inside `tx`.
pub async fn carta_do_sistema(
    tx: &mut PgConnection,
    para: &str,
    assunto: &str,
    texto: &str,
    anexos: &[shared::social::Anexo],
) -> Result<()> {
    let envio = format!("sys-{}-{:016x}", crate::presenca::agora(), fastrand::u64(..));
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO social_campanhas(envio,autor,account_id,cargo,destino,assunto,texto,anexos,quando,destinatarios)
         VALUES($1,'Tempest',0,'system',$2,$3,$4,$5,extract(epoch FROM now())::bigint,1) RETURNING id",
    )
    .bind(&envio)
    .bind(para)
    .bind(assunto)
    .bind(texto)
    .bind(serde_json::to_string(anexos)?)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO social_oficiais(campanha,para) SELECT $1,name FROM characters WHERE name=$2")
        .bind(id)
        .bind(para)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

/// THE CLAN SHOP: `pts` clan points to member `nome` of clan `cla` (only
/// while they are still in it).
pub async fn somar_pontos(pool: &PgPool, cla: i64, nome: &str, pts: u32) -> Result<()> {
    if pts == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO cla_pontos(cla,nome,pontos) SELECT $1,$2,$3 WHERE EXISTS (SELECT 1 FROM social_membros WHERE cla=$1 AND nome=$2)
         ON CONFLICT (cla,nome) DO UPDATE SET pontos = cla_pontos.pontos + EXCLUDED.pontos",
    )
    .bind(cla)
    .bind(nome)
    .bind(pts as i64)
    .execute(pool)
    .await?;
    Ok(())
}

/// THE ISLET'S OWNER: the named one while still in clan `cla`, else the
/// leader.
async fn dono_da_ilhota(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ilhota: u8,
    cla: i64,
    lider: &str,
) -> Result<String> {
    let dono: Option<String> = sqlx::query_scalar(
        "SELECT t.dono FROM territorios t WHERE t.ilhota=$1 AND t.cla=$2 \
           AND EXISTS(SELECT 1 FROM social_membros m WHERE m.nome=t.dono AND m.cla=$2)",
    )
    .bind(ilhota as i16)
    .bind(cla)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();
    Ok(dono.unwrap_or_else(|| lider.to_string()))
}

/// THE ISLET CHEST: `eu` gave `qtd` of `item` (already out of their bag).
/// Anyone may give, to any held islet.
pub async fn doar_bau(pool: &PgPool, ilhota: u8, item: u16, qtd: u32) -> Result<()> {
    let mut tx = pool.begin().await?;
    let cla: Option<i64> = sqlx::query_scalar("SELECT cla FROM territorios WHERE ilhota=$1")
        .bind(ilhota as i16)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(cla) = cla else {
        bail!("This islet belongs to no clan.");
    };
    sqlx::query(
        "INSERT INTO ilhota_bau(ilhota,cla,item,qtd) VALUES($1,$2,$3,$4) \
         ON CONFLICT (ilhota,item) DO UPDATE SET qtd = ilhota_bau.qtd + EXCLUDED.qtd, cla = EXCLUDED.cla",
    )
    .bind(ilhota as i16)
    .bind(cla)
    .bind(item as i32)
    .bind(qtd as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// THE ISLET CHEST: `eu` takes `qtd` of `item` out — the clan's leader or
/// the islet's owner, and no more than there is.
pub async fn tirar_bau(pool: &PgPool, eu: &str, ilhota: u8, item: u16, qtd: u32) -> Result<()> {
    let mut tx = pool.begin().await?;
    let Some((cla, lider)) = meu_cla(&mut tx, eu).await? else {
        bail!("You have no clan.");
    };
    let dono_cla: Option<i64> = sqlx::query_scalar("SELECT cla FROM territorios WHERE ilhota=$1")
        .bind(ilhota as i16)
        .fetch_optional(&mut *tx)
        .await?;
    if dono_cla != Some(cla) {
        bail!("Only the clan that holds this islet can open its chest.");
    }
    let dono = dono_da_ilhota(&mut tx, ilhota, cla, &lider).await?;
    if eu != lider && eu != dono {
        bail!("Only the clan leader or the islet's owner can take from the chest.");
    }
    let tirou = sqlx::query("UPDATE ilhota_bau SET qtd = qtd - $3 WHERE ilhota=$1 AND item=$2 AND qtd >= $3")
        .bind(ilhota as i16)
        .bind(item as i32)
        .bind(qtd as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if tirou == 0 {
        bail!("The chest does not have that much.");
    }
    sqlx::query("DELETE FROM ilhota_bau WHERE ilhota=$1 AND qtd <= 0")
        .bind(ilhota as i16)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// CLAN QUESTS: the clan's real state, as `shared::missoes_cla` reads it.
async fn fatos_do_cla(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cla: i64,
) -> Result<shared::missoes_cla::Fatos> {
    let forte = shared::territorio::PRIMEIRO_FORTE as i16;
    let (membros, bandeira, ouro, vitorias, tem_forte): (i64, bool, i64, i64, bool) = sqlx::query_as(
        "SELECT \
           (SELECT count(*) FROM social_membros WHERE cla=$1), \
           (SELECT bandeira IS NOT NULL FROM social_clas WHERE id=$1) \
             OR EXISTS(SELECT 1 FROM cla_bandeira_imagem WHERE cla=$1 AND estado=$3), \
           COALESCE((SELECT qtd FROM cla_banco WHERE cla=$1 AND item=$2), 0), \
           (SELECT count(*) FROM territorio_guerras WHERE vencedor=$1), \
           EXISTS(SELECT 1 FROM territorios WHERE cla=$1 AND ilhota >= $4)",
    )
    .bind(cla)
    .bind(shared::item_id::GOLD as i32)
    .bind(shared::bandeira::IMAGEM_APROVADA as i16)
    .bind(forte)
    .fetch_one(&mut **tx)
    .await?;
    let niveis: Option<Vec<i16>> =
        sqlx::query_scalar("SELECT niveis FROM territorios WHERE cla=$1 AND ilhota < $2")
            .bind(cla)
            .bind(forte)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(shared::missoes_cla::Fatos {
        membros: membros.max(0) as u32,
        bandeira,
        ilhota: niveis.is_some(),
        niveis: niveis
            .unwrap_or_default()
            .into_iter()
            .map(|n| n.clamp(0, u8::MAX as i16) as u8)
            .collect(),
        ouro: ouro.max(0) as u64,
        vitorias: vitorias.max(0) as u32,
        forte: tem_forte,
    })
}

/// CLAN QUESTS: the line with this clan's progress and claims.
async fn missoes_do_cla(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cla: i64,
) -> Result<Vec<shared::missoes_cla::MissaoCla>> {
    let fatos = fatos_do_cla(tx, cla).await?;
    let feitas: Vec<i16> = sqlx::query_scalar("SELECT missao FROM cla_missoes WHERE cla=$1")
        .bind(cla)
        .fetch_all(&mut **tx)
        .await?;
    let feitas: Vec<u8> = feitas.into_iter().map(|m| m as u8).collect();
    Ok(shared::missoes_cla::quadro(&fatos, &feitas))
}

/// TERRITORIES 4.6: the gathering TAX into clan `cla`'s bank.
pub async fn depositar_no_banco(pool: &PgPool, cla: i64, itens: &[(u16, u32)]) -> Result<()> {
    let mut tx = pool.begin().await?;
    for (item, q) in itens.iter().filter(|(_, q)| *q > 0) {
        sqlx::query(
            "INSERT INTO cla_banco(cla,item,qtd) VALUES($1,$2,$3) ON CONFLICT (cla,item) DO UPDATE SET qtd = cla_banco.qtd + EXCLUDED.qtd",
        )
        .bind(cla)
        .bind(*item as i32)
        .bind(*q as i64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// TERRITORIES 4.6: an INVADER loots clan `cla`'s bank in a siege: a tenth
/// of each of its eight biggest stacks, by mail. Returns what was taken.
pub async fn saquear_banco(pool: &PgPool, cla: i64, invasor: &str) -> Result<Vec<(u16, u32)>> {
    let mut tx = pool.begin().await?;
    let pilhas: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT item, qtd FROM cla_banco WHERE cla=$1 AND qtd >= 10 ORDER BY qtd DESC LIMIT 8 FOR UPDATE",
    )
    .bind(cla)
    .fetch_all(&mut *tx)
    .await?;
    let mut levou = Vec::new();
    for (item, qtd) in pilhas {
        let q = (qtd / 10).min(100_000);
        if q <= 0 {
            continue;
        }
        sqlx::query("UPDATE cla_banco SET qtd = qtd - $3 WHERE cla=$1 AND item=$2")
            .bind(cla)
            .bind(item)
            .bind(q)
            .execute(&mut *tx)
            .await?;
        levou.push((item as u16, q as u32));
    }
    if levou.is_empty() {
        bail!("The clan bank is empty.");
    }
    let anexos: Vec<shared::social::Anexo> = levou
        .iter()
        .map(|(i, q)| shared::social::Anexo { item_id: *i, qtd: *q, instance: None })
        .collect();
    carta_do_sistema(&mut tx, invasor, "Plunder", "Looted from an enemy clan's bank during a siege.", &anexos).await?;
    tx.commit().await?;
    Ok(levou)
}

pub async fn carta_de_abate(
    pool: &PgPool,
    para: &str,
    matador: &str,
    assunto: &str,
    texto: &str,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let envio = format!("pk-{}-{:016x}", crate::presenca::agora(), fastrand::u64(..));
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO social_campanhas(envio,autor,account_id,cargo,destino,assunto,texto,anexos,quando,destinatarios,matador)
         VALUES($1,'Tempest',0,'system',$2,$3,$4,'[]',extract(epoch FROM now())::bigint,1,$5) RETURNING id",
    )
    .bind(&envio)
    .bind(para)
    .bind(assunto)
    .bind(texto)
    .bind(matador)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO social_oficiais(campanha,para) SELECT $1,name FROM characters WHERE name=$2",
    )
    .bind(id)
    .bind(para)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE social_oficiais SET apagada=TRUE WHERE id IN (
            SELECT o.id FROM social_oficiais o JOIN social_campanhas c ON c.id=o.campanha
             WHERE o.para=$1 AND c.matador IS NOT NULL AND NOT o.apagada ORDER BY o.id DESC OFFSET $2)",
    )
    .bind(para)
    .bind(shared::pk::MAX_CARTAS_DE_ABATE as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// This channel keeps `nome`'s body for `segundos` (a PK logout).
pub async fn permanencia_comeca(
    pool: &PgPool,
    nome: &str,
    zona: &str,
    canal: &str,
    host: &str,
    segundos: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO pk_permanencia(nome,zona,canal,host,ate) VALUES($1,$2,$3,$4,extract(epoch FROM now())::bigint + $5)
         ON CONFLICT(nome) DO UPDATE SET zona=EXCLUDED.zona, canal=EXCLUDED.canal, host=EXCLUDED.host, ate=EXCLUDED.ate",
    )
    .bind(nome)
    .bind(zona)
    .bind(canal)
    .bind(host)
    .bind(segundos)
    .execute(pool)
    .await?;
    Ok(())
}

/// The body left this channel (time up, died, taken back).
pub async fn permanencia_fim(pool: &PgPool, nome: &str, zona: &str, canal: &str) -> Result<()> {
    sqlx::query("DELETE FROM pk_permanencia WHERE nome=$1 AND zona=$2 AND canal=$3")
        .bind(nome)
        .bind(zona)
        .bind(canal)
        .execute(pool)
        .await?;
    Ok(())
}

/// Is `nome`'s body still lingering on ANOTHER live channel? (zone, host).
pub async fn permanencia_remota(
    pool: &PgPool,
    nome: &str,
    zona: &str,
    canal: &str,
) -> Result<Option<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT p.zona, p.host FROM pk_permanencia p
          WHERE p.nome=$1 AND p.ate > extract(epoch FROM now())::bigint AND NOT (p.zona=$2 AND p.canal=$3)
            AND EXISTS(SELECT 1 FROM channels c WHERE c.host=p.host AND c.updated > now() - interval '30 seconds')",
    )
    .bind(nome)
    .bind(zona)
    .bind(canal)
    .fetch_optional(pool)
    .await?)
}

async fn alvo(db: &mut PgConnection, eu: &str, nome: &str) -> Result<String> {
    if !texto_valido(nome, 1, 32) {
        bail!("Invalid character name.");
    }
    let nomes: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM characters WHERE lower(name)=lower($1) ORDER BY name LIMIT 2",
    )
    .bind(nome.trim())
    .fetch_all(&mut *db)
    .await?;
    let nome = match nomes.as_slice() {
        [n] => n.clone(),
        _ => bail!("Character not found, or the name is ambiguous."),
    };
    if nome == eu {
        bail!("Choose another character.");
    }
    Ok(nome)
}

/// My clan's id and my rank in it (`cargo::*`).
async fn meu_cargo(db: &mut PgConnection, eu: &str) -> Result<Option<(i64, u8)>> {
    let r: Option<(i64, String, i16)> = sqlx::query_as("SELECT c.id,c.lider,m.cargo FROM social_clas c JOIN social_membros m ON m.cla=c.id WHERE m.nome=$1")
        .bind(eu).fetch_optional(db).await?;
    Ok(r.map(|(id, lider, cargo)| {
        (
            id,
            if lider == eu {
                shared::social::cargo::LIDER
            } else {
                cargo.clamp(0, 1) as u8
            },
        )
    }))
}
/// My clan id, after checking my rank may do `acao` to a target of rank `alvo`.
async fn permitido(db: &mut PgConnection, eu: &str, acao: AcaoCla, alvo: u8) -> Result<i64> {
    match meu_cargo(db, eu).await? {
        Some((id, c)) if pode_no_cla(c, acao, alvo) => Ok(id),
        Some(_) => bail!("Your clan rank cannot do that."),
        None => bail!("You have no clan."),
    }
}
async fn validar_tag(db: &mut PgConnection, tag: &str, fora: i64) -> Result<String> {
    let tag = match tag_valida(tag) {
        Ok(t) => t,
        Err(e) => bail!(e),
    };
    if !tag_limpa(&tag, &crate::chat_global::palavras()) {
        bail!("That clan tag is not allowed.");
    }
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM social_clas WHERE lower(tag)=lower($1) AND id<>$2)",
    )
    .bind(&tag)
    .bind(fora)
    .fetch_one(db)
    .await?;
    if existe {
        bail!("Another clan already uses that tag.");
    }
    Ok(tag)
}

async fn meu_cla(db: &mut PgConnection, eu: &str) -> Result<Option<(i64, String)>> {
    Ok(sqlx::query_as("SELECT c.id,c.lider FROM social_clas c JOIN social_membros m ON m.cla=c.id WHERE m.nome=$1")
        .bind(eu).fetch_optional(db).await?)
}
async fn lider(db: &mut PgConnection, eu: &str) -> Result<i64> {
    match meu_cla(db, eu).await? {
        Some((id, nome)) if nome == eu => Ok(id),
        _ => bail!("Only the clan leader can do that."),
    }
}
async fn vagas_amigo(db: &mut PgConnection, nome: &str) -> Result<()> {
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM social_amigos WHERE de=$1 OR para=$1")
        .bind(nome)
        .fetch_one(db)
        .await?;
    if n >= MAX_AMIGOS as i64 {
        bail!("Friend or request list is full (100).");
    }
    Ok(())
}

pub async fn executar(pool: &PgPool, eu: &str, pedido: &Pedido) -> Result<()> {
    if matches!(pedido, Pedido::Estado) {
        return Ok(());
    }
    if let Pedido::LerCarta { id } | Pedido::ApagarCarta { id } = pedido {
        if *id < 0 {
            return crate::correio_admin::ler_apagar(
                pool,
                eu,
                *id,
                matches!(pedido, Pedido::ApagarCarta { .. }),
            )
            .await;
        }
    }
    let mut tx = pool.begin().await?;
    // Transactional lock for the subsystem, shared by every channel.
    sqlx::query("SELECT pg_advisory_xact_lock(83910422)")
        .execute(&mut *tx)
        .await?;
    match pedido {
        Pedido::Estado => {}
        Pedido::EnviarOficial { .. } => {
            bail!("Envio administrativo deve passar pelo canal autenticado.");
        }
        Pedido::ReceberAnexos { .. } => {
            bail!("The claim has to go through the world.");
        }
        Pedido::Amizade { nome } => {
            let outro = alvo(&mut tx, eu, nome).await?;
            let existe: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM social_amigos WHERE (de=$1 AND para=$2) OR (de=$2 AND para=$1))")
                .bind(eu).bind(&outro).fetch_one(&mut *tx).await?;
            if existe {
                bail!("There is already a friendship or request between you.");
            }
            vagas_amigo(&mut tx, eu).await?;
            vagas_amigo(&mut tx, &outro).await?;
            sqlx::query("INSERT INTO social_amigos(de,para) VALUES($1,$2)")
                .bind(eu)
                .bind(outro)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::ResponderAmizade { nome, aceitar } => {
            let sql = if *aceitar {
                "UPDATE social_amigos SET aceito=TRUE WHERE de=$1 AND para=$2 AND NOT aceito"
            } else {
                "DELETE FROM social_amigos WHERE de=$1 AND para=$2 AND NOT aceito"
            };
            if sqlx::query(sql)
                .bind(nome)
                .bind(eu)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                == 0
            {
                bail!("That friend request is no longer available.");
            }
        }
        Pedido::RemoverAmigo { nome } => {
            sqlx::query(
                "DELETE FROM social_amigos WHERE (de=$1 AND para=$2) OR (de=$2 AND para=$1)",
            )
            .bind(eu)
            .bind(nome)
            .execute(&mut *tx)
            .await?;
        }
        Pedido::EnviarCarta {
            para,
            assunto,
            texto,
        } => {
            if !texto_valido(assunto, 1, 60)
                || !shared::social::corpo_de_carta_valido(texto, 1, 1000)
            {
                bail!("Preencha assunto (até 60) e mensagem (até 1000 caracteres).");
            }
            let para = alvo(&mut tx, eu, para).await?;
            let n: i64 = sqlx::query_scalar("SELECT count(*) FROM social_cartas WHERE para=$1")
                .bind(&para)
                .fetch_one(&mut *tx)
                .await?;
            if n >= MAX_CARTAS as i64 {
                bail!("The recipient's inbox is full (100 letters).");
            }
            let agora: i64 = sqlx::query_scalar("SELECT extract(epoch FROM now())::bigint")
                .fetch_one(&mut *tx)
                .await?;
            let ultimo: Option<i64> =
                sqlx::query_scalar("SELECT quando FROM social_envios WHERE nome=$1")
                    .bind(eu)
                    .fetch_optional(&mut *tx)
                    .await?;
            if ultimo.is_some_and(|t| agora - t < 10) {
                bail!("Wait 10 seconds between letters.");
            }
            sqlx::query(
                "INSERT INTO social_cartas(de,para,assunto,texto,quando) VALUES($1,$2,$3,$4,$5)",
            )
            .bind(eu)
            .bind(para)
            .bind(assunto.trim())
            .bind(texto.trim())
            .bind(agora)
            .execute(&mut *tx)
            .await?;
            sqlx::query("INSERT INTO social_envios(nome,quando) VALUES($1,$2) ON CONFLICT(nome) DO UPDATE SET quando=excluded.quando")
                .bind(eu).bind(agora).execute(&mut *tx).await?;
        }
        Pedido::LerCarta { id } | Pedido::ApagarCarta { id } => {
            let sql = if matches!(pedido, Pedido::LerCarta { .. }) {
                "UPDATE social_cartas SET lida=TRUE WHERE id=$1 AND para=$2"
            } else {
                "DELETE FROM social_cartas WHERE id=$1 AND para=$2"
            };
            if sqlx::query(sql)
                .bind(id)
                .bind(eu)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                == 0
            {
                bail!("Letter not found.");
            }
        }
        Pedido::CriarCla { nome, tag } => {
            if !texto_valido(nome, 3, 24) {
                bail!("Clan name: 3 to 24 characters.");
            }
            if meu_cla(&mut tx, eu).await?.is_some() {
                bail!("You already belong to a clan.");
            }
            let tag = validar_tag(&mut tx, tag, 0).await?;
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM social_clas WHERE lower(nome)=lower($1))",
            )
            .bind(nome.trim())
            .fetch_one(&mut *tx)
            .await?;
            if existe {
                bail!("A clan with that name already exists.");
            }
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO social_clas(nome,lider,tag) VALUES($1,$2,$3) RETURNING id",
            )
            .bind(nome.trim())
            .bind(eu)
            .bind(&tag)
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query("INSERT INTO social_membros(nome,cla) VALUES($1,$2)")
                .bind(eu)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM social_convites WHERE nome=$1")
                .bind(eu)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::ConvidarCla { nome } => {
            let id = permitido(&mut tx, eu, AcaoCla::Convidar, 0).await?;
            let nome = alvo(&mut tx, eu, nome).await?;
            if meu_cla(&mut tx, &nome).await?.is_some() {
                bail!("That character already has a clan.");
            }
            let n: i64 =
                sqlx::query_scalar("SELECT count(*) FROM social_convites WHERE nome=$1 OR cla=$2")
                    .bind(&nome)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            if n >= MAX_CLA as i64 {
                bail!("Pending invite limit reached.");
            }
            sqlx::query(
                "INSERT INTO social_convites(nome,cla,de) VALUES($1,$2,$3) ON CONFLICT DO NOTHING",
            )
            .bind(nome)
            .bind(id)
            .bind(eu)
            .execute(&mut *tx)
            .await?;
        }
        Pedido::ResponderCla { id, aceitar } => {
            if sqlx::query("DELETE FROM social_convites WHERE nome=$1 AND cla=$2")
                .bind(eu)
                .bind(id)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                == 0
            {
                bail!("That clan invite is no longer available.");
            }
            if *aceitar {
                if meu_cla(&mut tx, eu).await?.is_some() {
                    bail!("Leave your clan before accepting another.");
                }
                let n: i64 = sqlx::query_scalar("SELECT count(*) FROM social_membros WHERE cla=$1")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                // A NOMAD clan (no territory islet) stays small.
                let tem_ilha = territorio_do_cla(&mut tx, *id).await?.is_some();
                let teto = shared::territorio::max_membros(tem_ilha);
                if n >= teto as i64 {
                    if tem_ilha {
                        bail!("Clan full (50 members).");
                    }
                    bail!("This nomad clan is full (10 members): it grows once it holds a territory islet.");
                }
                sqlx::query("INSERT INTO social_membros(nome,cla) VALUES($1,$2)")
                    .bind(eu)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("DELETE FROM social_convites WHERE nome=$1")
                    .bind(eu)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        Pedido::SairCla => {
            let Some((_, chefe)) = meu_cla(&mut tx, eu).await? else {
                bail!("You have no clan.");
            };
            if chefe == eu {
                bail!("Transfira a liderança ou dissolva o clã antes de sair.");
            }
            sqlx::query("DELETE FROM social_membros WHERE nome=$1")
                .bind(eu)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::ExpulsarCla { nome }
        | Pedido::LiderCla { nome }
        | Pedido::CargoCla { nome, .. } => {
            let nome = alvo(&mut tx, eu, nome).await?;
            let Some((cla_alvo, cargo_alvo)) = meu_cargo(&mut tx, &nome).await? else {
                bail!("That character does not belong to your clan.");
            };
            let acao = match pedido {
                Pedido::LiderCla { .. } => AcaoCla::TransferirLideranca,
                Pedido::CargoCla { .. } => AcaoCla::Cargo,
                _ => AcaoCla::Expulsar,
            };
            let id = permitido(&mut tx, eu, acao, cargo_alvo).await?;
            if cla_alvo != id {
                bail!("That character does not belong to your clan.");
            }
            if let Pedido::CargoCla { oficial, .. } = pedido {
                sqlx::query("UPDATE social_membros SET cargo=$1 WHERE nome=$2 AND cla=$3")
                    .bind(if *oficial {
                        cargo::OFICIAL as i16
                    } else {
                        cargo::MEMBRO as i16
                    })
                    .bind(&nome)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            } else if matches!(pedido, Pedido::LiderCla { .. }) {
                sqlx::query("UPDATE social_clas SET lider=$1 WHERE id=$2")
                    .bind(&nome)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                // The old leader stays on as an officer; the new one's own rank row is moot.
                sqlx::query("UPDATE social_membros SET cargo=CASE WHEN nome=$1 THEN 1 ELSE 0 END WHERE cla=$2 AND nome IN ($1,$3)")
                    .bind(eu)
                    .bind(id)
                    .bind(&nome)
                    .execute(&mut *tx)
                    .await?;
            } else {
                sqlx::query("DELETE FROM social_membros WHERE nome=$1 AND cla=$2")
                    .bind(nome)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        Pedido::AvisoCla { texto } => {
            let id = permitido(&mut tx, eu, AcaoCla::Aviso, 0).await?;
            if !texto_valido(texto, 0, 200) {
                bail!("Clan notice: up to 200 characters.");
            }
            sqlx::query("UPDATE social_clas SET aviso=$1 WHERE id=$2")
                .bind(texto.trim())
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::DissolverCla => {
            let id = lider(&mut tx, eu).await?;
            sqlx::query("DELETE FROM social_clas WHERE id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::AdicionarListaNegra { nome } => {
            let outro = alvo(&mut tx, eu, nome).await?;
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM social_blacklist WHERE dono=$1 AND alvo=$2)",
            )
            .bind(eu)
            .bind(&outro)
            .fetch_one(&mut *tx)
            .await?;
            if existe {
                bail!("That character is already on your blacklist.");
            }
            let n: i64 = sqlx::query_scalar("SELECT count(*) FROM social_blacklist WHERE dono=$1")
                .bind(eu)
                .fetch_one(&mut *tx)
                .await?;
            if n >= shared::pk::MAX_LISTA_NEGRA as i64 {
                bail!("Your blacklist is full (50 names).");
            }
            sqlx::query("INSERT INTO social_blacklist(dono,alvo,quando) VALUES($1,$2,extract(epoch FROM now())::bigint)")
                .bind(eu)
                .bind(outro)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::RemoverListaNegra { nome } => {
            if sqlx::query("DELETE FROM social_blacklist WHERE dono=$1 AND alvo=$2")
                .bind(eu)
                .bind(nome)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                == 0
            {
                bail!("That name is not on your blacklist.");
            }
        }
        Pedido::SacarBanco { item, qtd } => {
            let id = permitido(&mut tx, eu, AcaoCla::Tag, 0).await?;
            if *item == shared::item_id::GOLD {
                bail!("The bank's gold pays the islet's upkeep: it cannot be taken out.");
            }
            let qtd = (*qtd).clamp(1, 1_000) as i64;
            let tirou = sqlx::query(
                "UPDATE cla_banco SET qtd = qtd - $3 WHERE cla=$1 AND item=$2 AND qtd >= $3",
            )
            .bind(id)
            .bind(*item as i32)
            .bind(qtd)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if tirou == 0 {
                bail!("The clan bank does not have that much.");
            }
            sqlx::query("DELETE FROM cla_banco WHERE cla=$1 AND qtd <= 0")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            carta_do_sistema(
                &mut tx,
                eu,
                "Clan bank",
                "Taken out of your clan's bank.",
                &[shared::social::Anexo { item_id: *item, qtd: qtd as u32, instance: None }],
            )
            .await?;
        }
        // THE ISLET'S OWNER: the leader names a member ("" = back to the
        // leader). The clan's islet only (a fort stays the leader's).
        Pedido::DonoDaIlha { nome } => {
            let id = permitido(&mut tx, eu, AcaoCla::Tag, 0).await?;
            let nome = nome.trim();
            let novo: Option<&str> = if nome.is_empty() || nome == eu { None } else { Some(nome) };
            if let Some(n) = novo {
                let membro: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM social_membros WHERE nome=$1 AND cla=$2)",
                )
                .bind(n)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if !membro {
                    bail!("The islet's owner must be a member of the clan.");
                }
            }
            let feito = sqlx::query("UPDATE territorios SET dono=$2 WHERE cla=$1 AND ilhota < $3")
                .bind(id)
                .bind(novo)
                .bind(shared::territorio::PRIMEIRO_FORTE as i16)
                .execute(&mut *tx)
                .await?
                .rows_affected();
            if feito == 0 {
                bail!("Your clan holds no islet.");
            }
        }
        // CLAN QUESTS: the leader or an officer claims a finished one; its
        // gold goes into the bank (which never pays out gold), once per clan.
        Pedido::ResgatarMissaoCla { id: missao } => {
            let id = permitido(&mut tx, eu, AcaoCla::Aviso, 0).await?;
            let Some(d) = shared::missoes_cla::def(*missao) else {
                bail!("That clan quest does not exist.");
            };
            let fatos = fatos_do_cla(&mut tx, id).await?;
            let (feito, alvo) = shared::missoes_cla::progresso(d, &fatos);
            if feito < alvo {
                bail!("The clan has not finished that quest yet.");
            }
            let nova = sqlx::query(
                "INSERT INTO cla_missoes(cla,missao,quando) VALUES($1,$2,extract(epoch from now())::bigint) ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(d.id as i16)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if nova == 0 {
                bail!("Your clan already claimed that quest.");
            }
            sqlx::query(
                "INSERT INTO cla_banco(cla,item,qtd) VALUES($1,$2,$3) ON CONFLICT (cla,item) DO UPDATE SET qtd = cla_banco.qtd + EXCLUDED.qtd",
            )
            .bind(id)
            .bind(shared::item_id::GOLD as i32)
            .bind(d.ouro as i64)
            .execute(&mut *tx)
            .await?;
        }
        Pedido::ComprarLojaCla { indice } => {
            let Some((id, _)) = meu_cla(&mut tx, eu).await? else {
                bail!("You are not in a clan.");
            };
            let tem_ilha: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM territorios WHERE cla=$1)")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            if !tem_ilha {
                bail!("The clan shop opens while your clan holds an islet.");
            }
            let Some(o) = shared::territorio::loja_do_cla().get(*indice as usize).copied() else {
                bail!("That offer is gone.");
            };
            let pagou = sqlx::query("UPDATE cla_pontos SET pontos = pontos - $3 WHERE cla=$1 AND nome=$2 AND pontos >= $3")
                .bind(id)
                .bind(eu)
                .bind(o.preco as i64)
                .execute(&mut *tx)
                .await?
                .rows_affected();
            if pagou == 0 {
                bail!("Not enough clan points.");
            }
            carta_do_sistema(
                &mut tx,
                eu,
                "Clan shop",
                "Bought with your clan points.",
                &[shared::social::Anexo { item_id: o.item, qtd: o.qtd, instance: None }],
            )
            .await?;
        }
        Pedido::DenunciarBandeira { cla } => {
            if meu_cla(&mut tx, eu).await?.is_some_and(|(meu, _)| meu == *cla) {
                bail!("That is your own clan's flag.");
            }
            let tem: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM cla_bandeira_imagem WHERE cla=$1 AND estado=2)",
            )
            .bind(cla)
            .fetch_one(&mut *tx)
            .await?;
            if !tem {
                bail!("That flag is no longer flying.");
            }
            sqlx::query(
                "INSERT INTO cla_bandeira_denuncias(cla,nome,quando) VALUES($1,$2,extract(epoch from now())::bigint) ON CONFLICT DO NOTHING",
            )
            .bind(cla)
            .bind(eu)
            .execute(&mut *tx)
            .await?;
        }
        Pedido::CodigoBandeira => {
            let id = permitido(&mut tx, eu, AcaoCla::Tag, 0).await?;
            const LETRAS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
            let codigo: String = (0..8)
                .map(|_| LETRAS[fastrand::usize(..LETRAS.len())] as char)
                .collect();
            sqlx::query("DELETE FROM cla_bandeira_codigos WHERE cla=$1 OR expira < extract(epoch from now())::bigint")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO cla_bandeira_codigos(codigo,cla,nome,expira) VALUES($1,$2,$3,extract(epoch from now())::bigint + $4)")
                .bind(&codigo)
                .bind(id)
                .bind(eu)
                .bind(shared::bandeira::CODIGO_S)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::BandeiraCla { bandeira } => {
            let id = permitido(&mut tx, eu, AcaoCla::Tag, 0).await?;
            let b = shared::bandeira::Bandeira::desempacota(*bandeira).empacota();
            sqlx::query("UPDATE social_clas SET bandeira=$1 WHERE id=$2")
                .bind(b as i32)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Pedido::TagCla { tag } => {
            let id = permitido(&mut tx, eu, AcaoCla::Tag, 0).await?;
            let tag = validar_tag(&mut tx, tag, id).await?;
            sqlx::query("UPDATE social_clas SET tag=$1 WHERE id=$2")
                .bind(tag)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// TERRITORIES: the islet clan `cla` holds, if any.
/// The clan's SEA ISLET (a fort does not end the nomad life: the islet does).
pub async fn territorio_do_cla(tx: &mut PgConnection, cla: i64) -> Result<Option<u8>> {
    territorio_do_tipo(tx, cla, false).await
}

/// Phase 6: the clan's territory of a kind — its sea islet, or its
/// main-island fort (one of each).
pub async fn territorio_do_tipo(tx: &mut PgConnection, cla: i64, forte: bool) -> Result<Option<u8>> {
    let v: Option<i16> = sqlx::query_scalar("SELECT ilhota FROM territorios WHERE cla=$1 AND (ilhota >= $2) = $3")
        .bind(cla)
        .bind(shared::territorio::PRIMEIRO_FORTE as i16)
        .bind(forte)
        .fetch_optional(&mut *tx)
        .await?;
    Ok(v.map(|i| i as u8))
}

/// "Your clan already holds …" for the kind of territory `k`.
fn ja_tem(k: u8) -> &'static str {
    if shared::territorio::e_forte(k) {
        "Your clan already holds a main-island fort: one per clan."
    } else {
        "Your clan already holds a territory islet."
    }
}

/// CLAN FLAGS: every clan's flag (the approved image comes with part 2).
pub async fn bandeiras(pool: &PgPool) -> Result<Vec<shared::bandeira::BandeiraDoCla>> {
    let linhas: Vec<(i64, String, Option<i32>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT c.id, c.tag, c.bandeira, i.pixels FROM social_clas c \
         LEFT JOIN cla_bandeira_imagem i ON i.cla = c.id AND i.estado = 2 ORDER BY c.id",
    )
    .fetch_all(pool)
    .await?;
    Ok(linhas
        .into_iter()
        .map(|(cla_id, tag, b, imagem)| shared::bandeira::BandeiraDoCla {
            cla_id,
            tag,
            preset: b
                .map(|b| b as u32)
                .unwrap_or_else(|| shared::bandeira::Bandeira::do_cla(cla_id).empacota()),
            imagem: imagem.filter(|p| p.len() == shared::bandeira::LARG * shared::bandeira::ALT * 4),
        })
        .collect())
}

/// TERRITORIES: every held islet, with its clan's tag and name.
pub async fn territorios(pool: &PgPool) -> Result<Vec<shared::territorio::Dono>> {
    type Linha = (i16, i64, String, String, Vec<i16>, i64, Option<i16>, Option<i16>, i16, String, String);
    // The OWNER is resolved here: the named one while still in the clan,
    // else the leader.
    let linhas: Vec<Linha> = sqlx::query_as(
        "SELECT t.ilhota, c.id, c.tag, c.nome, t.niveis, t.escudo_ate, a.dia, a.hora, t.atrasos, c.lider, \
           CASE WHEN t.dono IS NOT NULL AND EXISTS(SELECT 1 FROM social_membros m WHERE m.nome=t.dono AND m.cla=c.id) \
                THEN t.dono ELSE c.lider END \
         FROM territorios t \
         JOIN social_clas c ON c.id=t.cla LEFT JOIN territorio_agenda a ON a.ilhota=t.ilhota ORDER BY t.ilhota",
    )
    .fetch_all(pool)
    .await?;
    let baus: Vec<(i16, i32, i64)> =
        sqlx::query_as("SELECT ilhota, item, qtd FROM ilhota_bau WHERE qtd > 0 ORDER BY ilhota, item")
            .fetch_all(pool)
            .await?;
    Ok(linhas
        .into_iter()
        .map(|(i, cla_id, tag, cla, niveis, escudo_ate, dia, hora, atrasos, lider, dono)| shared::territorio::Dono {
            lider,
            dono,
            bau: baus
                .iter()
                .filter(|(k, _, _)| *k == i)
                .map(|(_, item, q)| (*item as u16, (*q).max(0) as u64))
                .collect(),
            atrasos: atrasos.clamp(0, 9) as u8,
            ilhota: i as u8,
            cla_id,
            tag,
            cla,
            niveis: niveis_de(&niveis),
            escudo_ate,
            agenda: (
                dia.map_or(shared::territorio::DIA_PADRAO, |d| d as u8),
                hora.map_or(shared::territorio::HORA_PADRAO, |h| h as u8),
            ),
        })
        .collect())
}

/// TERRITORIES: may `eu` START claiming islet `ilhota`? The same rules as
/// `reivindicar`, read only (the two minutes start on a yes).
pub async fn pode_reivindicar(pool: &PgPool, eu: &str, ilhota: u8) -> Result<String> {
    let mut tx = pool.begin().await?;
    let cla = checar_reivindicacao(&mut tx, eu, ilhota).await?;
    let nome: String = sqlx::query_scalar("SELECT nome FROM social_clas WHERE id=$1")
        .bind(cla)
        .fetch_one(&mut *tx)
        .await?;
    Ok(nome)
}

async fn checar_reivindicacao(tx: &mut PgConnection, eu: &str, ilhota: u8) -> Result<i64> {
    let Some((cla, lider)) = meu_cla(&mut *tx, eu).await? else {
        bail!("Only a clan can claim a territory islet.");
    };
    let cargo_meu: Option<i16> =
        sqlx::query_scalar("SELECT cargo FROM social_membros WHERE nome=$1")
            .bind(eu)
            .fetch_optional(&mut *tx)
            .await?;
    if lider != eu && cargo_meu != Some(cargo::OFICIAL as i16) {
        bail!("Only the clan leader or an officer can claim an islet.");
    }
    if territorio_do_tipo(&mut *tx, cla, shared::territorio::e_forte(ilhota)).await?.is_some() {
        bail!(ja_tem(ilhota));
    }
    let ocupada: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM territorios WHERE ilhota=$1)")
            .bind(ilhota as i16)
            .fetch_one(&mut *tx)
            .await?;
    if ocupada {
        bail!("This islet already belongs to a clan.");
    }
    Ok(cla)
}

/// TERRITORIES: `eu` claims free islet `ilhota` for their clan. Leader or
/// officer only; one islet per clan; the islet must be free.
pub async fn reivindicar(pool: &PgPool, eu: &str, ilhota: u8) -> Result<shared::territorio::Dono> {
    let mut tx = pool.begin().await?;
    let Some((cla, lider)) = meu_cla(&mut tx, eu).await? else {
        bail!("Only a clan can claim a territory islet.");
    };
    let cargo_meu: Option<i16> =
        sqlx::query_scalar("SELECT cargo FROM social_membros WHERE nome=$1")
            .bind(eu)
            .fetch_optional(&mut *tx)
            .await?;
    if lider != eu && cargo_meu != Some(cargo::OFICIAL as i16) {
        bail!("Only the clan leader or an officer can claim an islet.");
    }
    if territorio_do_tipo(&mut tx, cla, shared::territorio::e_forte(ilhota)).await?.is_some() {
        bail!(ja_tem(ilhota));
    }
    let feito = sqlx::query(
        "INSERT INTO territorios(ilhota,cla,desde,dono) VALUES($1,$2,extract(epoch from now())::bigint,$3) ON CONFLICT DO NOTHING",
    )
    .bind(ilhota as i16)
    .bind(cla)
    .bind(eu)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if feito == 0 {
        bail!("This islet already belongs to a clan.");
    }
    sqlx::query("DELETE FROM ilhota_bau WHERE ilhota=$1")
        .bind(ilhota as i16)
        .execute(&mut *tx)
        .await?;
    let (tag, nome): (String, String) =
        sqlx::query_as("SELECT tag,nome FROM social_clas WHERE id=$1")
            .bind(cla)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(shared::territorio::Dono {
        ilhota,
        cla_id: cla,
        tag,
        cla: nome,
        niveis: shared::territorio::NIVEIS_INICIAIS,
        escudo_ate: 0,
        agenda: (shared::territorio::DIA_PADRAO, shared::territorio::HORA_PADRAO),
        atrasos: 0,
        lider,
        dono: eu.to_string(),
        bau: Vec::new(),
    })
}

/// Leader or officer of a clan: (clan id).
async fn chefia(tx: &mut PgConnection, eu: &str) -> Result<i64> {
    let Some((cla, lider)) = meu_cla(&mut *tx, eu).await? else {
        bail!("You have no clan.");
    };
    let cargo_meu: Option<i16> = sqlx::query_scalar("SELECT cargo FROM social_membros WHERE nome=$1")
        .bind(eu)
        .fetch_optional(&mut *tx)
        .await?;
    if lider != eu && cargo_meu != Some(cargo::OFICIAL as i16) {
        bail!("Only the clan leader or an officer can do that.");
    }
    Ok(cla)
}

/// TERRITORIES phase 5: DECLARE WAR on islet `ilhota` at `agora`. Leader or
/// officer; a clan without an islet (one per clan); the islet held by
/// another clan and not shielded that weekend; one war per islet per
/// weekend. Monday to Friday noon → the coming weekend, later → the next.
pub async fn declarar_guerra(pool: &PgPool, eu: &str, ilhota: u8, agora: i64) -> Result<i64> {
    let mut tx = pool.begin().await?;
    let cla = chefia(&mut tx, eu).await?;
    if territorio_do_tipo(&mut tx, cla, shared::territorio::e_forte(ilhota)).await?.is_some() {
        bail!(if shared::territorio::e_forte(ilhota) { ja_tem(ilhota) } else { "Your clan already holds an islet: one per clan." });
    }
    let alvo: Option<(i64, i64)> = sqlx::query_as("SELECT cla, escudo_ate FROM territorios WHERE ilhota=$1")
        .bind(ilhota as i16)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((dono, escudo)) = alvo else {
        bail!("This islet is free: claim it instead.");
    };
    if dono == cla {
        bail!("This islet is already yours.");
    }
    let sabado = shared::territorio::fim_de_semana_da_declaracao(agora);
    if escudo > sabado {
        bail!("This islet is shielded after its last conquest: try a later weekend.");
    }
    let feito = sqlx::query(
        "INSERT INTO territorio_guerras(ilhota,atacante,sabado) VALUES($1,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(ilhota as i16)
    .bind(cla)
    .bind(sabado)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if feito == 0 {
        bail!("Another clan already declared war on this islet for that weekend.");
    }
    tx.commit().await?;
    Ok(sabado)
}

/// TERRITORIES phase 5: the holder sets its islet's war slot. Locked once a
/// war's weekend has begun.
pub async fn agendar_guerra(pool: &PgPool, eu: &str, ilhota: u8, dia: u8, hora: u8, agora: i64) -> Result<()> {
    let mut tx = pool.begin().await?;
    let cla = chefia(&mut tx, eu).await?;
    if territorio_do_tipo(&mut tx, cla, shared::territorio::e_forte(ilhota)).await? != Some(ilhota) {
        bail!("Only the clan that holds this islet sets its war time.");
    }
    let travada: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM territorio_guerras WHERE ilhota=$1 AND estado=0 AND sabado <= $2)",
    )
    .bind(ilhota as i16)
    .bind(agora)
    .fetch_one(&mut *tx)
    .await?;
    if travada {
        bail!("The war weekend has begun: its time is locked.");
    }
    let dia = if dia == 0 { 0 } else { 6 };
    let hora = hora.clamp(shared::territorio::HORA_MIN, shared::territorio::HORA_MAX);
    sqlx::query(
        "INSERT INTO territorio_agenda(ilhota,dia,hora) VALUES($1,$2,$3) ON CONFLICT (ilhota) DO UPDATE SET dia=EXCLUDED.dia, hora=EXCLUDED.hora",
    )
    .bind(ilhota as i16)
    .bind(dia as i16)
    .bind(hora as i16)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// TERRITORIES phase 5: the open wars (not ended), with their window.
pub async fn guerras(pool: &PgPool) -> Result<Vec<shared::territorio::Guerra>> {
    let linhas: Vec<(i64, i16, i64, String, String, i64, Option<i16>, Option<i16>)> = sqlx::query_as(
        "SELECT g.id, g.ilhota, c.id, c.tag, c.nome, g.sabado, a.dia, a.hora FROM territorio_guerras g \
         JOIN social_clas c ON c.id=g.atacante LEFT JOIN territorio_agenda a ON a.ilhota=g.ilhota \
         WHERE g.estado=0 ORDER BY g.sabado, g.ilhota",
    )
    .fetch_all(pool)
    .await?;
    Ok(linhas
        .into_iter()
        .map(|(id, ilhota, atacante_id, atacante_tag, atacante, sabado, dia, hora)| {
            let porte = shared::mar::ilhotas().get(ilhota as usize).map_or(1, |i| i.porte);
            let inicio = shared::territorio::inicio_da_guerra(
                sabado,
                dia.map_or(shared::territorio::DIA_PADRAO, |d| d as u8),
                hora.map_or(shared::territorio::HORA_PADRAO, |h| h as u8),
            );
            shared::territorio::Guerra {
                id,
                ilhota: ilhota as u8,
                atacante_id,
                atacante_tag,
                atacante,
                inicio,
                fim: inicio + shared::territorio::janela_da_guerra_min(porte) as i64 * 60,
            }
        })
        .collect())
}

/// THE WEEKLY DIVIDENDS (22/11/2026): after a paid upkeep, a fifth of the
/// bank's eight biggest material stacks (never its gold) is shared evenly
/// among the members who played in the last 7 days, by mail.
async fn dividendos(tx: &mut PgConnection, cla: i64, agora: i64) -> Result<()> {
    let ativos: Vec<String> = sqlx::query_scalar(
        "SELECT m.nome FROM social_membros m JOIN social_presenca p ON p.nome=m.nome
          WHERE m.cla=$1 AND (p.online OR p.visto >= $2) ORDER BY m.nome",
    )
    .bind(cla)
    .bind(agora - 7 * 86_400)
    .fetch_all(&mut *tx)
    .await?;
    if ativos.is_empty() {
        return Ok(());
    }
    let pilhas: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT item, qtd FROM cla_banco WHERE cla=$1 AND item <> $2 ORDER BY qtd DESC LIMIT 8",
    )
    .bind(cla)
    .bind(shared::item_id::GOLD as i32)
    .fetch_all(&mut *tx)
    .await?;
    let n = ativos.len() as i64;
    let mut parte: Vec<shared::social::Anexo> = Vec::new();
    for (item, qtd) in pilhas {
        let cada = (qtd / 5 / n).min(100_000);
        if cada <= 0 {
            continue;
        }
        sqlx::query("UPDATE cla_banco SET qtd = qtd - $3 WHERE cla=$1 AND item=$2")
            .bind(cla)
            .bind(item)
            .bind(cada * n)
            .execute(&mut *tx)
            .await?;
        parte.push(shared::social::Anexo { item_id: item as u16, qtd: cada as u32, instance: None });
    }
    if parte.is_empty() {
        return Ok(());
    }
    for nome in &ativos {
        carta_do_sistema(&mut *tx, nome, "Clan dividends", "Your share of the islet's income this week.", &parte).await?;
    }
    Ok(())
}

/// TERRITORIES phase 5: the WEEKLY UPKEEP, due Monday 00:00 (Brasília).
/// Paid from the clan bank's gold; unpaid, the islet falls a week behind (1:
/// defences weakened, 2: the islet is freed). A newly held islet gets its
/// first due date here (its first week is free). Returns the islets freed.
pub async fn cobrar_manutencao(pool: &PgPool, agora: i64) -> Result<Vec<u8>> {
    let mut tx = pool.begin().await?;
    let devidas: Vec<(i16, i64, Vec<i16>, i64, i16)> = sqlx::query_as(
        "SELECT ilhota, cla, niveis, manutencao_em, atrasos FROM territorios WHERE manutencao_em <= $1 FOR UPDATE",
    )
    .bind(agora)
    .fetch_all(&mut *tx)
    .await?;
    let proxima = shared::territorio::proxima_segunda(agora);
    let mut liberadas = Vec::new();
    for (ilhota, cla, niveis, quando, atrasos) in devidas {
        if quando == 0 {
            sqlx::query("UPDATE territorios SET manutencao_em=$2 WHERE ilhota=$1")
                .bind(ilhota)
                .bind(proxima)
                .execute(&mut *tx)
                .await?;
            continue;
        }
        let taxa = shared::territorio::manutencao_semanal(&niveis_de(&niveis)) as i64;
        let pagou = sqlx::query(
            "UPDATE cla_banco SET qtd = qtd - $3 WHERE cla=$1 AND item=$2 AND qtd >= $3",
        )
        .bind(cla)
        .bind(shared::item_id::GOLD as i32)
        .bind(taxa)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        let atrasos = if pagou { 0 } else { atrasos + 1 };
        if pagou {
            dividendos(&mut tx, cla, agora).await?;
        }
        if atrasos >= 2 {
            // The chest of a freed islet goes into the clan's bank.
            sqlx::query(
                "INSERT INTO cla_banco(cla,item,qtd) SELECT cla,item,qtd FROM ilhota_bau WHERE ilhota=$1 \
                 ON CONFLICT (cla,item) DO UPDATE SET qtd = cla_banco.qtd + EXCLUDED.qtd",
            )
            .bind(ilhota)
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM ilhota_bau WHERE ilhota=$1").bind(ilhota).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM territorios WHERE ilhota=$1").bind(ilhota).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM territorio_agenda WHERE ilhota=$1").bind(ilhota).execute(&mut *tx).await?;
            liberadas.push(ilhota as u8);
            continue;
        }
        sqlx::query("UPDATE territorios SET manutencao_em=$2, atrasos=$3 WHERE ilhota=$1")
            .bind(ilhota)
            .bind(proxima)
            .bind(atrasos)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(liberadas)
}

/// TERRITORIES phase 5: a war ended (the defender held, or a conquest).
pub async fn encerrar_guerra(pool: &PgPool, id: i64, vencedor: Option<i64>) -> Result<()> {
    sqlx::query("UPDATE territorio_guerras SET estado=1, vencedor=$2 WHERE id=$1")
        .bind(id)
        .bind(vencedor)
        .execute(pool)
        .await?;
    Ok(())
}

/// TERRITORIES phase 5: CONQUEST — the attacker of war `guerra` held the
/// ring two minutes in the window: the islet (with its levels) becomes
/// theirs, shielded until `escudo_ate`, and the war ends. Leader or officer
/// of the attacking clan.
pub async fn conquistar(pool: &PgPool, eu: &str, guerra: i64, escudo_ate: i64) -> Result<shared::territorio::Dono> {
    let mut tx = pool.begin().await?;
    let cla = chefia(&mut tx, eu).await?;
    let g: Option<(i16, i64)> = sqlx::query_as("SELECT ilhota, atacante FROM territorio_guerras WHERE id=$1 AND estado=0")
        .bind(guerra)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((ilhota, atacante)) = g else {
        bail!("That war is over.");
    };
    if atacante != cla {
        bail!("Your clan is not the attacker of this war.");
    }
    if territorio_do_tipo(&mut tx, cla, shared::territorio::e_forte(ilhota as u8)).await?.is_some() {
        bail!(if shared::territorio::e_forte(ilhota as u8) { ja_tem(ilhota as u8) } else { "Your clan already holds an islet: one per clan." });
    }
    let feito = sqlx::query(
        "UPDATE territorios SET cla=$2, desde=extract(epoch from now())::bigint, escudo_ate=$3, manutencao_em=0, atrasos=0, dono=$4 WHERE ilhota=$1",
    )
    .bind(ilhota)
    .bind(cla)
    .bind(escudo_ate)
    .bind(eu)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if feito == 0 {
        bail!("The islet changed meanwhile.");
    }
    // THE CHEST IS THE SPOILS: it stays with the islet, now the winner's.
    sqlx::query("UPDATE ilhota_bau SET cla=$2 WHERE ilhota=$1")
        .bind(ilhota)
        .bind(cla)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE territorio_guerras SET estado=1, vencedor=$2 WHERE id=$1")
        .bind(guerra)
        .bind(cla)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM territorio_agenda WHERE ilhota=$1").bind(ilhota).execute(&mut *tx).await?;
    let (tag, nome, lider): (String, String, String) = sqlx::query_as("SELECT tag,nome,lider FROM social_clas WHERE id=$1")
        .bind(cla)
        .fetch_one(&mut *tx)
        .await?;
    let niveis: Vec<i16> = sqlx::query_scalar("SELECT niveis FROM territorios WHERE ilhota=$1")
        .bind(ilhota)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(shared::territorio::Dono {
        ilhota: ilhota as u8,
        cla_id: cla,
        tag,
        cla: nome,
        niveis: niveis_de(&niveis),
        escudo_ate,
        agenda: (shared::territorio::DIA_PADRAO, shared::territorio::HORA_PADRAO),
        atrasos: 0,
        lider,
        dono: eu.to_string(),
        // The chest (the spoils) arrives with the next reload.
        bau: Vec::new(),
    })
}

/// The database's levels column into the fixed array (missing = initial).
fn niveis_de(v: &[i16]) -> [u8; shared::territorio::N_TRILHAS] {
    let mut n = shared::territorio::NIVEIS_INICIAIS;
    for (k, x) in v.iter().take(n.len()).enumerate() {
        n[k] = (*x).clamp(0, 10) as u8;
    }
    n
}

/// TERRITORIES (phase 4): raise track `trilha` of islet `ilhota` to level
/// `para`. Leader or officer of the clan that holds it; the level must be
/// exactly the next one (two upgrades at once cannot both land). The sea
/// already took the materials and gold (and refunds on an error here).
pub async fn melhorar_ilha(
    pool: &PgPool,
    eu: &str,
    ilhota: u8,
    trilha: usize,
    para: u8,
    do_bau: &[(u16, u32)],
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let Some((cla, lider)) = meu_cla(&mut tx, eu).await? else {
        bail!("You have no clan.");
    };
    let cargo_meu: Option<i16> =
        sqlx::query_scalar("SELECT cargo FROM social_membros WHERE nome=$1")
            .bind(eu)
            .fetch_optional(&mut *tx)
            .await?;
    let dono = dono_da_ilhota(&mut tx, ilhota, cla, &lider).await?;
    if lider != eu && cargo_meu != Some(cargo::OFICIAL as i16) && dono != eu {
        bail!("Only the clan leader, an officer or the islet's owner can upgrade the islet.");
    }
    // The CHEST pays its share first (gold included).
    for (item, q) in do_bau {
        let tirou = sqlx::query(
            "UPDATE ilhota_bau SET qtd = qtd - $3 WHERE ilhota=$1 AND item=$2 AND cla=$4 AND qtd >= $3",
        )
        .bind(ilhota as i16)
        .bind(*item as i32)
        .bind(*q as i64)
        .bind(cla)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if tirou == 0 {
            bail!("The islet chest changed meanwhile: try again.");
        }
    }
    sqlx::query("DELETE FROM ilhota_bau WHERE ilhota=$1 AND qtd <= 0")
        .bind(ilhota as i16)
        .execute(&mut *tx)
        .await?;
    let feito = sqlx::query(
        "UPDATE territorios SET niveis[$1] = $2 WHERE ilhota=$3 AND cla=$4 AND niveis[$1] = $5",
    )
    .bind(trilha as i32 + 1)
    .bind(para as i16)
    .bind(ilhota as i16)
    .bind(cla)
    .bind(para as i16 - 1)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if feito == 0 {
        bail!("The islet changed meanwhile: try again.");
    }
    tx.commit().await?;
    Ok(())
}

pub async fn estado(pool: &PgPool, eu: &str) -> Result<Estado> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let mut e = Estado::default();
    e.cargo = crate::correio_admin::cargo(&mut tx, eu).await?;
    if e.cargo.is_some() {
        e.destinatarios = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM characters")
            .fetch_one(&mut *tx)
            .await?
            .min(u32::MAX as i64) as u32;
    }
    e.oficiais = crate::correio_admin::listar(&mut tx, eu).await?;
    for r in sqlx::query(
        "SELECT de,para,aceito FROM social_amigos WHERE de=$1 OR para=$1 ORDER BY de,para",
    )
    .bind(eu)
    .fetch_all(&mut *tx)
    .await?
    {
        let de: String = r.get("de");
        let para: String = r.get("para");
        if r.get::<bool, _>("aceito") {
            e.amigos.push(if de == eu { para } else { de });
        } else if de == eu {
            e.enviados.push(para);
        } else {
            e.recebidos.push(de);
        }
    }
    e.amigos.sort();
    for r in sqlx::query("SELECT id,de,assunto,texto,quando,lida FROM social_cartas WHERE para=$1 ORDER BY id DESC LIMIT 100")
        .bind(eu).fetch_all(&mut *tx).await? {
        e.cartas.push(Carta { id:r.get("id"), de:r.get("de"), assunto:r.get("assunto"), texto:r.get("texto"), quando:r.get("quando"), lida:r.get("lida"), oficial:false, anexos:vec![], resgatada:false });
    }
    if let Some((id, chefe)) = meu_cla(&mut tx, eu).await? {
        let r = sqlx::query("SELECT nome,aviso,tag,bandeira FROM social_clas WHERE id=$1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        let linhas: Vec<(String, i16)> =
            sqlx::query_as("SELECT nome,cargo FROM social_membros WHERE cla=$1 ORDER BY nome")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
        let oficiais = linhas
            .iter()
            .filter(|(n, c)| *c == cargo::OFICIAL as i16 && *n != chefe)
            .map(|(n, _)| n.clone())
            .collect();
        let territorio = territorio_do_cla(&mut tx, id).await?;
        let (imagem_bandeira, pixels): (Option<i16>, Option<Vec<u8>>) =
            sqlx::query_as::<_, (i16, Vec<u8>)>("SELECT estado, pixels FROM cla_bandeira_imagem WHERE cla=$1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .map_or((None, None), |(e, p)| (Some(e), Some(p)));
        e.codigo_bandeira = sqlx::query_scalar(
            "SELECT codigo FROM cla_bandeira_codigos WHERE nome=$1 AND cla=$2 AND expira > extract(epoch from now())::bigint",
        )
        .bind(eu)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_default();
        e.cla = Some(Cla {
            id,
            nome: r.get("nome"),
            aviso: r.get("aviso"),
            lider: chefe,
            membros: linhas.into_iter().map(|(n, _)| n).collect(),
            tag: r.get("tag"),
            oficiais,
            territorio,
            bandeira: r
                .get::<Option<i32>, _>("bandeira")
                .map(|b| b as u32)
                .unwrap_or_else(|| shared::bandeira::Bandeira::do_cla(id).empacota()),
            imagem_bandeira: imagem_bandeira.map_or(0, |e| e as u8),
            imagem: pixels.filter(|_| imagem_bandeira == Some(shared::bandeira::IMAGEM_APROVADA as i16)),
            banco: sqlx::query_as::<_, (i32, i64)>("SELECT item, qtd FROM cla_banco WHERE cla=$1 ORDER BY qtd DESC")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .map(|(i, q)| (i as u16, q as u64))
                .collect(),
            pontos: sqlx::query_scalar::<_, i64>("SELECT pontos FROM cla_pontos WHERE cla=$1 AND nome=$2")
                .bind(id)
                .bind(eu)
                .fetch_optional(&mut *tx)
                .await?
                .unwrap_or(0)
                .clamp(0, u32::MAX as i64) as u32,
            missoes: missoes_do_cla(&mut tx, id).await?,
        });
    }
    // CLAN FLAGS: the custom images flying now, for the Reports tab.
    let publicas: Vec<(i64, String, String, Vec<u8>, bool)> = sqlx::query_as(
        "SELECT c.id, c.nome, c.tag, b.pixels, \
           EXISTS(SELECT 1 FROM cla_bandeira_denuncias d WHERE d.cla=c.id AND d.nome=$1) \
         FROM cla_bandeira_imagem b JOIN social_clas c ON c.id=b.cla \
         WHERE b.estado=2 ORDER BY b.enviada DESC LIMIT 30",
    )
    .bind(eu)
    .fetch_all(&mut *tx)
    .await?;
    e.bandeiras_publicas = publicas
        .into_iter()
        .map(|(cla_id, nome, tag, pixels, denunciei)| BandeiraPublica {
            cla_id,
            nome,
            tag,
            pixels,
            denunciei,
        })
        .collect();
    e.contatos = contatos(&mut tx, &e).await?;
    e.lista_negra = lista_negra(&mut tx, eu).await?;
    e.matadores = sqlx::query_as::<_, (i64, String)>(
        "SELECT o.id, c.matador FROM social_oficiais o JOIN social_campanhas c ON c.id=o.campanha
          WHERE o.para=$1 AND NOT o.apagada AND c.matador IS NOT NULL ORDER BY o.id DESC LIMIT 100",
    )
    .bind(eu)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(id, m)| (-id, m))
    .collect();
    for r in sqlx::query("SELECT c.id,c.nome,i.de FROM social_convites i JOIN social_clas c ON c.id=i.cla WHERE i.nome=$1 ORDER BY c.nome")
        .bind(eu).fetch_all(&mut *tx).await? {
        e.convites_cla.push(ConviteCla { id:r.get("id"), nome:r.get("nome"), de:r.get("de") });
    }
    tx.commit().await?;
    Ok(e)
}

/// My blacklist, with presence and PK from the realm-wide presence table.
/// The place goes out only for a name online WITH PK (`Inimigo::visivel`).
async fn lista_negra(db: &mut PgConnection, eu: &str) -> Result<Vec<Inimigo>> {
    let agora: i64 = sqlx::query_scalar("SELECT extract(epoch FROM now())::bigint")
        .fetch_one(&mut *db)
        .await?;
    let linhas = sqlx::query(
        "SELECT b.alvo, p.zona, p.canal, p.online, p.visto, p.pk, p.x, p.y
           FROM social_blacklist b LEFT JOIN social_presenca p ON p.nome=b.alvo
          WHERE b.dono=$1 ORDER BY b.quando, b.alvo",
    )
    .bind(eu)
    .fetch_all(&mut *db)
    .await?;
    Ok(linhas
        .into_iter()
        .map(|r| {
            let online = esta_online(
                r.get::<Option<bool>, _>("online").unwrap_or(false),
                r.get::<Option<i64>, _>("visto").unwrap_or(0),
                agora,
            );
            Inimigo::visivel(
                r.get("alvo"),
                online,
                r.get::<Option<i32>, _>("pk").unwrap_or(0) > 0,
                r.get::<Option<String>, _>("zona").unwrap_or_default(),
                r.get::<Option<String>, _>("canal").unwrap_or_default(),
                r.get::<Option<f32>, _>("x").unwrap_or(0.0),
                r.get::<Option<f32>, _>("y").unwrap_or(0.0),
            )
        })
        .collect())
}

/// Presence + tag + rank of every friend and clan member of `e`.
async fn contatos(db: &mut PgConnection, e: &Estado) -> Result<Vec<Contato>> {
    let mut nomes: Vec<String> = e.amigos.clone();
    if let Some(c) = &e.cla {
        for m in &c.membros {
            if !nomes.contains(m) {
                nomes.push(m.clone());
            }
        }
    }
    if nomes.is_empty() {
        return Ok(Vec::new());
    }
    let agora: i64 = sqlx::query_scalar("SELECT extract(epoch FROM now())::bigint")
        .fetch_one(&mut *db)
        .await?;
    let linhas = sqlx::query(
        "SELECT n.nome, coalesce(c.tag,'') AS tag, coalesce(m.cargo,0::smallint) AS cargo, (c.lider=n.nome) AS lider, m.cla,
                p.zona, p.canal, p.nivel, p.conjunto, p.online, p.visto
           FROM unnest($1::text[]) AS n(nome)
           LEFT JOIN social_membros m ON m.nome=n.nome
           LEFT JOIN social_clas c ON c.id=m.cla
           LEFT JOIN social_presenca p ON p.nome=n.nome",
    )
    .bind(&nomes)
    .fetch_all(&mut *db)
    .await?;
    let meu = e.cla.as_ref().map(|c| c.id);
    Ok(linhas
        .into_iter()
        .map(|r| {
            let no_meu = meu.is_some() && r.get::<Option<i64>, _>("cla") == meu;
            let cargo = if !no_meu {
                cargo::MEMBRO
            } else if r.get::<Option<bool>, _>("lider").unwrap_or(false) {
                cargo::LIDER
            } else {
                r.get::<i16, _>("cargo").clamp(0, 1) as u8
            };
            let visto = r.get::<Option<i64>, _>("visto").unwrap_or(0);
            Contato {
                nome: r.get("nome"),
                tag: r.get("tag"),
                cargo,
                nivel: r
                    .get::<Option<i32>, _>("nivel")
                    .unwrap_or(0)
                    .clamp(0, u16::MAX as i32) as u16,
                conjunto: r
                    .get::<Option<i16>, _>("conjunto")
                    .map_or(SEM_CONJUNTO, |c| c.clamp(0, 255) as u8),
                zona: r.get::<Option<String>, _>("zona").unwrap_or_default(),
                canal: r.get::<Option<String>, _>("canal").unwrap_or_default(),
                online: esta_online(
                    r.get::<Option<bool>, _>("online").unwrap_or(false),
                    visto,
                    agora,
                ),
                visto,
            }
        })
        .collect())
}

/// One player on this channel, for the presence heartbeat.
pub struct Presente {
    pub nome: String,
    pub nivel: u16,
    pub conjunto: u8,
    /// PK points and where they stand (the blacklist's location).
    pub pk: u32,
    pub x: f32,
    pub y: f32,
}

/// Marks `presentes` online HERE and returns each one's (clan id, tag) — 0 / ""
/// without a clan — so the channel keeps nameplates and PK clan checks current
/// even when the clan changed on another channel.
pub async fn bater_presenca(
    pool: &PgPool,
    zona: &str,
    canal: &str,
    presentes: &[Presente],
) -> Result<Vec<(String, i64, String, Option<(u8, u8, u8)>)>> {
    if presentes.is_empty() {
        return Ok(Vec::new());
    }
    let nomes: Vec<&str> = presentes.iter().map(|p| p.nome.as_str()).collect();
    let niveis: Vec<i32> = presentes.iter().map(|p| p.nivel as i32).collect();
    let conjuntos: Vec<i16> = presentes.iter().map(|p| p.conjunto as i16).collect();
    let pks: Vec<i32> = presentes
        .iter()
        .map(|p| p.pk.min(i32::MAX as u32) as i32)
        .collect();
    let xs: Vec<f32> = presentes.iter().map(|p| p.x).collect();
    let ys: Vec<f32> = presentes.iter().map(|p| p.y).collect();
    sqlx::query(
        "INSERT INTO social_presenca (nome,zona,canal,nivel,conjunto,online,visto,pk,x,y)
         SELECT n, $4, $5, l, c, TRUE, extract(epoch FROM now())::bigint, k, px, py
           FROM unnest($1::text[], $2::int[], $3::smallint[], $6::int[], $7::real[], $8::real[]) AS t(n,l,c,k,px,py)
         ON CONFLICT (nome) DO UPDATE SET zona=EXCLUDED.zona, canal=EXCLUDED.canal, nivel=EXCLUDED.nivel,
             conjunto=EXCLUDED.conjunto, online=TRUE, visto=EXCLUDED.visto, pk=EXCLUDED.pk, x=EXCLUDED.x, y=EXCLUDED.y",
    )
    .bind(&nomes)
    .bind(&niveis)
    .bind(&conjuntos)
    .bind(zona)
    .bind(canal)
    .bind(&pks)
    .bind(&xs)
    .bind(&ys)
    .execute(pool)
    .await?;
    // (And the clan's islet and village level: the territory's passives.)
    let r: Vec<(String, i64, String, Option<i16>, Option<i16>)> = sqlx::query_as(
        "SELECT n, coalesce(m.cla,0), coalesce(c.tag,''), ter.ilhota, ter.niveis[1] FROM unnest($1::text[]) AS t(n)
           LEFT JOIN social_membros m ON m.nome=t.n LEFT JOIN social_clas c ON c.id=m.cla
           LEFT JOIN territorios ter ON ter.cla=m.cla AND ter.ilhota < 100",
    )
    .bind(&nomes)
    .fetch_all(pool)
    .await?;
    Ok(r
        .into_iter()
        .map(|(n, cla, tag, ilhota, vila)| {
            let terr = ilhota.and_then(|k| {
                let porte = shared::mar::ilhotas().get(k as usize)?.porte;
                Some((k as u8, porte, vila.unwrap_or(1).clamp(0, 4) as u8))
            });
            (n, cla, tag, terr)
        })
        .collect())
}

/// Logout from THIS channel. Guarded by zone+channel: during a handoff the
/// next channel may already have written its row, and that one wins.
pub async fn sair_presenca(pool: &PgPool, nome: &str, zona: &str, canal: &str) -> Result<()> {
    sqlx::query("UPDATE social_presenca SET online=FALSE, visto=extract(epoch FROM now())::bigint WHERE nome=$1 AND zona=$2 AND canal=$3")
        .bind(nome)
        .bind(zona)
        .bind(canal)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    /// Disposable schema: never uses the real characters.
    #[tokio::test]
    #[ignore = "requer TEST_DATABASE_URL; cria e remove schema isolado"]
    async fn social_postgres_permissoes_persistencia_e_concorrencia() -> Result<()> {
        let url = std::env::var("TEST_DATABASE_URL")?;
        let admin = PgPool::connect(&url).await?;
        let schema = format!(
            "social_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis()
        );
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await?;
        let search = format!("SET search_path TO {schema}");
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .after_connect(move |c, _| {
                let sql = search.clone();
                Box::pin(async move {
                    sqlx::query(&sql).execute(c).await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await?;
        let result = exercitar(&pool).await;
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await?;
        result
    }

    async fn exercitar(p: &PgPool) -> Result<()> {
        sqlx::query("CREATE TABLE accounts(id BIGINT PRIMARY KEY)")
            .execute(p)
            .await?;
        sqlx::query("INSERT INTO accounts VALUES(1),(2),(3),(4)")
            .execute(p)
            .await?;
        sqlx::query("CREATE TABLE items(id INTEGER PRIMARY KEY,active BOOLEAN NOT NULL,stack_max INTEGER NOT NULL DEFAULT 99)").execute(p).await?;
        sqlx::query("INSERT INTO items(id,active) VALUES(1,TRUE),(2,TRUE),(3,FALSE)")
            .execute(p)
            .await?;
        sqlx::query("CREATE TABLE characters(name TEXT PRIMARY KEY,account_id BIGINT REFERENCES accounts(id))")
            .execute(p)
            .await?;
        sqlx::query("INSERT INTO characters VALUES('Ana',1),('Bia',2),('Caio',3),('Dani',4)")
            .execute(p)
            .await?;
        init(p).await?;
        init(p).await?; // idempotent migration
        crate::correio_admin::tests::exercitar(p).await?;
        executar(p, "Ana", &Pedido::Amizade { nome: "bia".into() }).await?;
        assert_eq!(estado(p, "Bia").await?.recebidos, vec!["Ana"]);
        assert!(executar(
            p,
            "Caio",
            &Pedido::ResponderAmizade {
                nome: "Ana".into(),
                aceitar: true
            }
        )
        .await
        .is_err());
        executar(
            p,
            "Bia",
            &Pedido::ResponderAmizade {
                nome: "Ana".into(),
                aceitar: true,
            },
        )
        .await?;
        assert_eq!(estado(p, "Ana").await?.amigos, vec!["Bia"]);
        assert_eq!(estado(p, "Bia").await?.amigos, vec!["Ana"]);
        assert!(executar(p, "Ana", &Pedido::Amizade { nome: "Ana".into() })
            .await
            .is_err());
        executar(p, "Ana", &Pedido::RemoverAmigo { nome: "Bia".into() }).await?;
        assert!(estado(p, "Bia").await?.amigos.is_empty());
        // Simultaneous reciprocal requests: one relationship only.
        let pa = Pedido::Amizade { nome: "Bia".into() };
        let pb = Pedido::Amizade { nome: "Ana".into() };
        let (a, b) = tokio::join!(executar(p, "Ana", &pa), executar(p, "Bia", &pb));
        assert_ne!(a.is_ok(), b.is_ok());
        executar(
            p,
            "Ana",
            &Pedido::EnviarCarta {
                para: "Bia".into(),
                assunto: "Olá".into(),
                texto: "Uma carta persistente.".into(),
            },
        )
        .await?;
        let carta = estado(p, "Bia").await?.cartas.remove(0);
        assert!(!carta.lida);
        assert!(estado(p, "Caio").await?.cartas.is_empty());
        assert!(executar(p, "Ana", &Pedido::LerCarta { id: carta.id })
            .await
            .is_err());
        assert!(executar(p, "Caio", &Pedido::ApagarCarta { id: carta.id })
            .await
            .is_err());
        executar(p, "Bia", &Pedido::LerCarta { id: carta.id }).await?;
        assert!(estado(p, "Bia").await?.cartas[0].lida);
        assert!(executar(
            p,
            "Ana",
            &Pedido::EnviarCarta {
                para: "Bia".into(),
                assunto: "Spam".into(),
                texto: "Outra.".into()
            }
        )
        .await
        .is_err());
        executar(p, "Bia", &Pedido::ApagarCarta { id: carta.id }).await?;
        executar(
            p,
            "Ana",
            &Pedido::CriarCla {
                nome: "Mares".into(),
                tag: "mar".into(),
            },
        )
        .await?;
        assert!(executar(
            p,
            "Bia",
            &Pedido::CriarCla {
                nome: "mArEs".into(),
                tag: "MAR2".into(),
            }
        )
        .await
        .is_err());
        let id = estado(p, "Ana").await?.cla.unwrap().id;
        assert_eq!(
            estado(p, "Ana").await?.cla.unwrap().tag,
            "MAR",
            "stored upper case"
        );
        assert!(
            executar(
                p,
                "Bia",
                &Pedido::CriarCla {
                    nome: "Outro".into(),
                    tag: "Mar".into()
                }
            )
            .await
            .is_err(),
            "tag unique, any case"
        );
        // Presence across channels: Ana's row written by "another channel";
        // a stale channel's logout does not knock her offline.
        bater_presenca(
            p,
            "ilha_gelo",
            "2",
            &[Presente {
                nome: "Ana".into(),
                nivel: 30,
                conjunto: 1,
                pk: 2,
                x: 5.0,
                y: 6.0,
            }],
        )
        .await?;
        // The blacklist: add, duplicate, place only online with PK, remove, cap.
        executar(
            p,
            "Dani",
            &Pedido::AdicionarListaNegra { nome: "ana".into() },
        )
        .await?;
        assert!(
            executar(
                p,
                "Dani",
                &Pedido::AdicionarListaNegra { nome: "Ana".into() }
            )
            .await
            .is_err(),
            "twice"
        );
        assert!(
            executar(
                p,
                "Dani",
                &Pedido::AdicionarListaNegra {
                    nome: "Dani".into()
                }
            )
            .await
            .is_err(),
            "myself"
        );
        let ln = estado(p, "Dani").await?.lista_negra;
        assert_eq!(ln.len(), 1);
        assert!(
            ln[0].localizado() && ln[0].zona == "ilha_gelo" && ln[0].x == 5.0,
            "online with PK: {ln:?}"
        );
        bater_presenca(
            p,
            "ilha_gelo",
            "2",
            &[Presente {
                nome: "Ana".into(),
                nivel: 30,
                conjunto: 1,
                pk: 0,
                x: 5.0,
                y: 6.0,
            }],
        )
        .await?;
        let ln = estado(p, "Dani").await?.lista_negra;
        assert!(
            ln[0].online && !ln[0].pk && ln[0].zona.is_empty(),
            "no PK: no place"
        );
        executar(p, "Dani", &Pedido::RemoverListaNegra { nome: "Ana".into() }).await?;
        assert!(estado(p, "Dani").await?.lista_negra.is_empty());
        for i in 0..=shared::pk::MAX_LISTA_NEGRA {
            sqlx::query("INSERT INTO characters VALUES($1,1)")
                .bind(format!("Lista{i}"))
                .execute(p)
                .await?;
        }
        for i in 0..shared::pk::MAX_LISTA_NEGRA {
            executar(
                p,
                "Caio",
                &Pedido::AdicionarListaNegra {
                    nome: format!("Lista{i}"),
                },
            )
            .await?;
        }
        let cheia = executar(
            p,
            "Caio",
            &Pedido::AdicionarListaNegra {
                nome: format!("Lista{}", shared::pk::MAX_LISTA_NEGRA),
            },
        )
        .await;
        assert!(cheia.is_err(), "the cap");
        assert_eq!(
            estado(p, "Caio").await?.lista_negra.len(),
            shared::pk::MAX_LISTA_NEGRA
        );
        assert!(
            executar(p, "Dani", &Pedido::RemoverListaNegra { nome: "Ana".into() })
                .await
                .is_err()
        );
        // The kill letter: a system letter that names the killer.
        carta_de_abate(p, "Bia", "Ana", "You were killed by Ana", "Ana killed you.").await?;
        let e = estado(p, "Bia").await?;
        assert_eq!(e.matadores.len(), 1);
        assert!(e
            .oficiais
            .iter()
            .any(|c| c.id == e.matadores[0].0 && c.de == "Tempest · System"));
        // The linger record: seen from another channel only while that one is alive.
        permanencia_comeca(p, "Ana", "ilha_gelo", "2", "h:1", 120).await?;
        assert!(
            permanencia_remota(p, "Ana", "ilha_gelo", "2")
                .await
                .is_err()
                || permanencia_remota(p, "Ana", "ilha_gelo", "2")
                    .await?
                    .is_none(),
            "own channel"
        );
        permanencia_fim(p, "Ana", "ilha_gelo", "2").await?;
        sair_presenca(p, "Ana", "overworld", "1").await?;
        executar(
            p,
            "Ana",
            &Pedido::ConvidarCla {
                nome: "Dani".into(),
            },
        )
        .await?;
        executar(p, "Dani", &Pedido::ResponderCla { id, aceitar: true }).await?;
        let ana = estado(p, "Dani")
            .await?
            .contatos
            .into_iter()
            .find(|c| c.nome == "Ana")
            .unwrap();
        assert!(ana.online && ana.zona == "ilha_gelo" && ana.nivel == 30);
        assert!(ana.cargo == cargo::LIDER && ana.tag == "MAR");
        assert!(
            executar(p, "Dani", &Pedido::TagCla { tag: "NEW".into() })
                .await
                .is_err(),
            "only the leader"
        );
        executar(
            p,
            "Ana",
            &Pedido::CargoCla {
                nome: "Dani".into(),
                oficial: true,
            },
        )
        .await?;
        assert_eq!(estado(p, "Ana").await?.cla.unwrap().oficiais, vec!["Dani"]);
        executar(p, "Ana", &Pedido::TagCla { tag: "sea".into() }).await?;
        assert_eq!(estado(p, "Dani").await?.cla.unwrap().tag, "SEA");
        executar(
            p,
            "Dani",
            &Pedido::AvisoCla {
                texto: "Officer notice".into(),
            },
        )
        .await?;
        assert!(
            executar(p, "Dani", &Pedido::ExpulsarCla { nome: "Ana".into() })
                .await
                .is_err()
        );
        sair_presenca(p, "Ana", "ilha_gelo", "2").await?;
        let ana = estado(p, "Dani")
            .await?
            .contatos
            .into_iter()
            .find(|c| c.nome == "Ana")
            .unwrap();
        assert!(!ana.online);
        executar(
            p,
            "Ana",
            &Pedido::ExpulsarCla {
                nome: "Dani".into(),
            },
        )
        .await?;
        assert!(
            executar(p, "Caio", &Pedido::ResponderCla { id, aceitar: true })
                .await
                .is_err()
        );
        executar(p, "Ana", &Pedido::ConvidarCla { nome: "Bia".into() }).await?;
        executar(p, "Bia", &Pedido::ResponderCla { id, aceitar: true }).await?;
        assert!(
            executar(p, "Bia", &Pedido::ExpulsarCla { nome: "Ana".into() })
                .await
                .is_err()
        );
        assert!(executar(
            p,
            "Bia",
            &Pedido::AvisoCla {
                texto: "Forjado".into()
            }
        )
        .await
        .is_err());
        assert!(executar(p, "Ana", &Pedido::SairCla).await.is_err());
        executar(
            p,
            "Ana",
            &Pedido::AvisoCla {
                texto: "Bem-vindos!".into(),
            },
        )
        .await?;
        executar(p, "Ana", &Pedido::LiderCla { nome: "Bia".into() }).await?;
        assert_eq!(estado(p, "Ana").await?.cla.unwrap().lider, "Bia");
        assert!(executar(p, "Ana", &Pedido::DissolverCla).await.is_err());
        executar(p, "Bia", &Pedido::ExpulsarCla { nome: "Ana".into() }).await?;
        assert!(estado(p, "Ana").await?.cla.is_none());
        executar(
            p,
            "Bia",
            &Pedido::ConvidarCla {
                nome: "Caio".into(),
            },
        )
        .await?;
        executar(p, "Bia", &Pedido::DissolverCla).await?;
        assert!(estado(p, "Caio").await?.convites_cla.is_empty());
        assert!(estado(p, "Bia").await?.cla.is_none());
        // Limits checked inside the transaction; a refused letter is not inserted.
        sqlx::query("INSERT INTO social_cartas(de,para,assunto,texto,quando) SELECT 'Caio','Dani','x','y',0 FROM generate_series(1,100)").execute(p).await?;
        assert!(executar(
            p,
            "Caio",
            &Pedido::EnviarCarta {
                para: "Dani".into(),
                assunto: "Cheia".into(),
                texto: "Teste".into()
            }
        )
        .await
        .is_err());
        assert_eq!(estado(p, "Dani").await?.cartas.len(), 100);
        territorios_e_cla_nomade(p).await?;
        missoes_do_cla_no_banco(p).await?;
        dono_e_bau_da_ilhota(p).await?;
        Ok(())
    }

    /// TERRITORIES (docs/TERRITORIOS.md, phase 3): a NOMAD clan stops at
    /// `MAX_NOMADE` members; only the leader or an officer claims; one islet
    /// per clan, one clan per islet; the clan panel shows it; holding an
    /// islet lifts the cap; dissolving frees the islet.
    /// CLAN QUESTS: progress comes from the clan's real state; the leader or
    /// an officer claims a finished one, once, and its gold lands in the
    /// bank; a plain member cannot, nor can anyone claim an unfinished one.
    /// THE ISLET'S OWNER AND CHEST: the claimer owns it; the leader names
    /// another member (not an outsider); the owner and the leader take from
    /// the chest, a plain member does not; the owner may upgrade, and the
    /// chest pays its share.
    async fn dono_e_bau_da_ilhota(p: &PgPool) -> Result<()> {
        for n in ["Lia", "Ofi", "Memb", "Fora"] {
            sqlx::query("INSERT INTO characters VALUES($1,1)").bind(n).execute(p).await?;
        }
        executar(p, "Lia", &Pedido::CriarCla { nome: "Lagoa".into(), tag: "LAG".into() }).await?;
        for n in ["Ofi", "Memb"] {
            executar(p, "Lia", &Pedido::ConvidarCla { nome: n.into() }).await?;
            let c = estado(p, n).await?.convites_cla[0].id;
            executar(p, n, &Pedido::ResponderCla { id: c, aceitar: true }).await?;
        }
        executar(p, "Lia", &Pedido::CargoCla { nome: "Ofi".into(), oficial: true }).await?;
        // The officer claims: the officer owns it.
        let d = reivindicar(p, "Ofi", 8).await?;
        assert_eq!((d.dono.as_str(), d.lider.as_str()), ("Ofi", "Lia"));
        let dono = |v: Vec<shared::territorio::Dono>| v.into_iter().find(|d| d.ilhota == 8).unwrap();
        assert_eq!(dono(territorios(p).await?).dono, "Ofi");
        // Only the leader names; an outsider cannot be owner.
        assert!(executar(p, "Ofi", &Pedido::DonoDaIlha { nome: "Memb".into() }).await.is_err());
        assert!(executar(p, "Lia", &Pedido::DonoDaIlha { nome: "Fora".into() }).await.is_err());
        executar(p, "Lia", &Pedido::DonoDaIlha { nome: "Memb".into() }).await?;
        assert_eq!(dono(territorios(p).await?).dono, "Memb");
        // The chest: anyone gives; leader and owner take; the officer not.
        doar_bau(p, 8, shared::item_id::GOLD, 1_000_000).await?;
        doar_bau(p, 8, shared::item_id::GOLD, 500).await?;
        assert_eq!(dono(territorios(p).await?).no_bau(shared::item_id::GOLD), 1_000_500);
        assert!(tirar_bau(p, "Ofi", 8, shared::item_id::GOLD, 1).await.is_err(), "an officer is not the owner");
        tirar_bau(p, "Memb", 8, shared::item_id::GOLD, 400).await?;
        tirar_bau(p, "Lia", 8, shared::item_id::GOLD, 100).await?;
        assert!(tirar_bau(p, "Lia", 8, shared::item_id::GOLD, 9_000_000).await.is_err(), "not more than there is");
        // The owner (a plain member) may upgrade; the chest pays its share.
        let ouro = shared::territorio::ouro_da_vila(2);
        melhorar_ilha(p, "Memb", 8, shared::territorio::trilha::VILA, 2, &[(shared::item_id::GOLD, ouro as u32)]).await?;
        let d = dono(territorios(p).await?);
        assert_eq!(d.niveis[shared::territorio::trilha::VILA], 2);
        assert_eq!(d.no_bau(shared::item_id::GOLD), 1_000_000 - ouro);
        // Back to the leader: the owner leaves → the leader again.
        executar(p, "Memb", &Pedido::SairCla).await?;
        assert_eq!(dono(territorios(p).await?).dono, "Lia");
        executar(p, "Lia", &Pedido::DissolverCla).await?;
        Ok(())
    }

    async fn missoes_do_cla_no_banco(p: &PgPool) -> Result<()> {
        for n in ["Quim", "Quel", "Qadu"] {
            sqlx::query("INSERT INTO characters VALUES($1,1)").bind(n).execute(p).await?;
        }
        executar(p, "Quim", &Pedido::CriarCla { nome: "Quilha".into(), tag: "QLH".into() }).await?;
        executar(p, "Quim", &Pedido::ConvidarCla { nome: "Quel".into() }).await?;
        let convite = estado(p, "Quel").await?.convites_cla[0].id;
        executar(p, "Quel", &Pedido::ResponderCla { id: convite, aceitar: true }).await?;
        let q = estado(p, "Quim").await?.cla.unwrap().missoes;
        assert_eq!(q.len(), shared::missoes_cla::MISSOES.len());
        let pronta = |q: &[shared::missoes_cla::MissaoCla], id: u8| {
            q.iter().find(|m| m.id == id).unwrap().pronta()
        };
        assert!(pronta(&q, 1), "founding is done at once");
        assert!(!pronta(&q, 4), "no islet yet");
        assert!(
            executar(p, "Quim", &Pedido::ResgatarMissaoCla { id: 4 }).await.is_err(),
            "an unfinished quest cannot be claimed"
        );
        assert!(
            executar(p, "Quel", &Pedido::ResgatarMissaoCla { id: 1 }).await.is_err(),
            "a plain member cannot claim"
        );
        executar(p, "Quim", &Pedido::ResgatarMissaoCla { id: 1 }).await?;
        assert!(
            executar(p, "Quim", &Pedido::ResgatarMissaoCla { id: 1 }).await.is_err(),
            "once per clan"
        );
        let c = estado(p, "Quel").await?.cla.unwrap();
        assert!(c.missoes.iter().find(|m| m.id == 1).unwrap().resgatada);
        let ouro = shared::missoes_cla::def(1).unwrap().ouro;
        assert!(c.banco.contains(&(shared::item_id::GOLD, ouro)), "{:?}", c.banco);
        // An officer can claim too, once the islet is held.
        executar(p, "Quim", &Pedido::CargoCla { nome: "Quel".into(), oficial: true }).await?;
        reivindicar(p, "Quim", 7).await?;
        assert!(pronta(&estado(p, "Quel").await?.cla.unwrap().missoes, 4));
        executar(p, "Quel", &Pedido::ResgatarMissaoCla { id: 4 }).await?;
        let banco = estado(p, "Quim").await?.cla.unwrap().banco;
        let esperado = ouro + shared::missoes_cla::def(4).unwrap().ouro;
        assert!(banco.contains(&(shared::item_id::GOLD, esperado)), "{banco:?}");
        executar(p, "Quim", &Pedido::DissolverCla).await?;
        Ok(())
    }

    async fn territorios_e_cla_nomade(p: &PgPool) -> Result<()> {
        let nomes: Vec<String> = (1..=9).map(|k| format!("M{k}")).collect();
        for n in ["Eva", "Fabi", "Gil"].iter().map(|s| s.to_string()).chain(nomes.clone()) {
            sqlx::query("INSERT INTO characters VALUES($1,1)").bind(&n).execute(p).await?;
        }
        executar(p, "Eva", &Pedido::CriarCla { nome: "Mares".into(), tag: "MAR".into() }).await?;
        assert!(reivindicar(p, "Fabi", 3).await.is_err(), "no clan, no claim");
        executar(p, "Eva", &Pedido::ConvidarCla { nome: "Fabi".into() }).await?;
        let id = estado(p, "Fabi").await?.convites_cla[0].id;
        executar(p, "Fabi", &Pedido::ResponderCla { id, aceitar: true }).await?;
        assert!(reivindicar(p, "Fabi", 3).await.is_err(), "a plain member cannot claim");
        // Nomad: Eva + Fabi + M1..M8 = 10; M9 is refused.
        for n in &nomes {
            executar(p, "Eva", &Pedido::ConvidarCla { nome: n.clone() }).await?;
        }
        for n in &nomes[..8] {
            executar(p, n, &Pedido::ResponderCla { id, aceitar: true }).await?;
        }
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().membros.len(), 10);
        assert!(
            executar(p, "M9", &Pedido::ResponderCla { id, aceitar: true }).await.is_err(),
            "a nomad clan stops at 10"
        );
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().territorio, None);
        // The leader claims islet 3; a second islet is refused.
        let d = reivindicar(p, "Eva", 3).await?;
        assert_eq!((d.ilhota, d.tag.as_str(), d.cla.as_str()), (3, "MAR", "Mares"));
        assert!(reivindicar(p, "Eva", 4).await.is_err(), "one islet per clan");
        assert_eq!(estado(p, "Fabi").await?.cla.unwrap().territorio, Some(3));
        assert_eq!(territorios(p).await?, vec![d.clone()]);
        // With an islet the clan grows: M9's invite is still there.
        executar(p, "M9", &Pedido::ResponderCla { id, aceitar: true }).await?;
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().membros.len(), 11);
        // PHASE 4: upgrades — the next level only, leader or officer.
        assert_eq!(territorios(p).await?[0].niveis, shared::territorio::NIVEIS_INICIAIS);
        melhorar_ilha(p, "Eva", 3, shared::territorio::trilha::VILA, 2, &[]).await?;
        assert!(melhorar_ilha(p, "Eva", 3, shared::territorio::trilha::VILA, 2, &[]).await.is_err(), "not twice");
        assert!(melhorar_ilha(p, "Eva", 3, shared::territorio::trilha::MUROS, 2, &[]).await.is_err(), "no skipping");
        assert!(melhorar_ilha(p, "M1", 3, shared::territorio::trilha::MUROS, 1, &[]).await.is_err(), "a member cannot");
        melhorar_ilha(p, "Eva", 3, shared::territorio::trilha::MUROS, 1, &[]).await?;
        let n = territorios(p).await?[0].niveis;
        assert_eq!((n[0], n[1]), (2, 1));
        // PHASE 4.6: the CLAN BANK — the tax lands, the leader takes some out
        // by mail (a member cannot), an invader plunders a tenth.
        let mares = estado(p, "Eva").await?.cla.unwrap().id;
        depositar_no_banco(p, mares, &[(60, 500), (345, 200)]).await?;
        depositar_no_banco(p, mares, &[(60, 100)]).await?;
        assert_eq!(estado(p, "Fabi").await?.cla.unwrap().banco, vec![(60, 600), (345, 200)]);
        assert!(executar(p, "M1", &Pedido::SacarBanco { item: 60, qtd: 10 }).await.is_err(), "a member cannot");
        executar(p, "Eva", &Pedido::SacarBanco { item: 60, qtd: 100 }).await?;
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().banco[0], (60, 500));
        let cartas: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM social_oficiais o JOIN social_campanhas c ON c.id=o.campanha WHERE o.para='Eva' AND c.anexos LIKE '%\"item_id\":60%'",
        )
        .fetch_one(p)
        .await?;
        assert_eq!(cartas, 1, "the withdrawal came by mail");
        assert!(executar(p, "Eva", &Pedido::SacarBanco { item: 60, qtd: 999 }).await.is_err(), "not more than there is");
        let levou = saquear_banco(p, mares, "Gil").await?;
        assert_eq!(levou, vec![(60, 50), (345, 20)]);
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().banco, vec![(60, 450), (345, 180)]);
        // Another clan cannot take a held islet.
        executar(p, "Gil", &Pedido::CriarCla { nome: "Outros".into(), tag: "OUT".into() }).await?;
        assert!(reivindicar(p, "Gil", 3).await.is_err(), "the islet is held");
        // PHASE 5: THE WEEKLY UPKEEP — the first reading only sets the due
        // date (a free week); paid from the bank's gold; unpaid twice frees it.
        let agora = 1_800_000_000i64;
        cobrar_manutencao(p, agora).await?;
        let (quando, atrasos): (i64, i16) = sqlx::query_as("SELECT manutencao_em, atrasos FROM territorios WHERE ilhota=3")
            .fetch_one(p)
            .await?;
        assert_eq!((quando, atrasos), (shared::territorio::proxima_segunda(agora), 0), "first week free");
        let taxa = shared::territorio::manutencao_semanal(&territorios(p).await?[0].niveis);
        depositar_no_banco(p, mares, &[(shared::item_id::GOLD, taxa as u32 + 5)]).await?;
        assert!(executar(p, "Eva", &Pedido::SacarBanco { item: shared::item_id::GOLD, qtd: 1 }).await.is_err(), "gold stays");
        // Eva played this week; the bank holds 450 wood: a fifth goes out.
        sqlx::query("INSERT INTO social_presenca(nome,zona,canal,online,visto) VALUES('Eva','mar','1',FALSE,$1) ON CONFLICT (nome) DO UPDATE SET visto=EXCLUDED.visto")
            .bind(quando)
            .execute(p)
            .await?;
        let madeira_antes = estado(p, "Eva").await?.cla.unwrap().banco.iter().find(|(i, _)| *i == 60).map_or(0, |x| x.1);
        cobrar_manutencao(p, quando).await?;
        assert_eq!(territorios(p).await?[0].atrasos, 0, "paid");
        let madeira = estado(p, "Eva").await?.cla.unwrap().banco.iter().find(|(i, _)| *i == 60).map_or(0, |x| x.1);
        assert!(madeira < madeira_antes, "dividends went out: {madeira_antes} -> {madeira}");
        let ouro: i64 = sqlx::query_scalar("SELECT qtd FROM cla_banco WHERE cla=$1 AND item=$2")
            .bind(mares)
            .bind(shared::item_id::GOLD as i32)
            .fetch_one(p)
            .await?;
        assert_eq!(ouro, 5);
        let semana2 = shared::territorio::proxima_segunda(quando);
        cobrar_manutencao(p, semana2).await?;
        assert_eq!(territorios(p).await?[0].atrasos, 1, "a week behind");
        assert_eq!(cobrar_manutencao(p, shared::territorio::proxima_segunda(semana2)).await?, vec![3], "freed");
        assert!(territorios(p).await?.is_empty());
        // (Held again for the rest of the test.)
        reivindicar(p, "Eva", 3).await?;
        // PHASE 6: a clan holds one sea islet AND one main-island fort.
        let forte = shared::territorio::PRIMEIRO_FORTE;
        assert_eq!(reivindicar(p, "Eva", forte).await?.ilhota, forte, "islet + fort");
        assert!(reivindicar(p, "Eva", forte + 1).await.is_err(), "one fort per clan");
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().territorio, Some(3), "the islet is still the clan's islet");
        sqlx::query("DELETE FROM territorios WHERE ilhota=$1").bind(forte as i16).execute(p).await?;
        // THE CLAN SHOP: points per member, spent on an offer, by mail.
        let oferta = shared::territorio::loja_do_cla()[0];
        assert!(executar(p, "Eva", &Pedido::ComprarLojaCla { indice: 0 }).await.is_err(), "no points");
        somar_pontos(p, mares, "Eva", oferta.preco + 3).await?;
        somar_pontos(p, mares, "Gil", 999).await?; // not in the clan: nothing
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().pontos, oferta.preco + 3);
        executar(p, "Eva", &Pedido::ComprarLojaCla { indice: 0 }).await?;
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().pontos, 3);
        let cartas: i64 = sqlx::query_scalar("SELECT count(*) FROM social_campanhas WHERE destino='Eva' AND assunto='Clan shop'")
            .fetch_one(p)
            .await?;
        assert_eq!(cartas, 1);
        // CLAN FLAGS: the default until one is picked; leader or officer sets
        // it (a plain member cannot); the sea's list carries it.
        let padrao = shared::bandeira::Bandeira::do_cla(estado(p, "Eva").await?.cla.unwrap().id).empacota();
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().bandeira, padrao);
        let minha = shared::bandeira::Bandeira { fundo: 0, padrao: 4, cor2: 2, emblema: 1, cor_emblema: 1 }.empacota();
        assert!(executar(p, "M1", &Pedido::BandeiraCla { bandeira: minha }).await.is_err(), "a member cannot");
        executar(p, "Eva", &Pedido::BandeiraCla { bandeira: minha }).await?;
        assert_eq!(estado(p, "Fabi").await?.cla.unwrap().bandeira, minha);
        assert!(bandeiras(p).await?.iter().any(|b| b.tag == "MAR" && b.preset == minha));
        // The uploaded image: a code for the leader, pending until approved,
        // then it flies (the sea's list carries the pixels).
        assert!(executar(p, "M1", &Pedido::CodigoBandeira).await.is_err(), "a member cannot");
        executar(p, "Eva", &Pedido::CodigoBandeira).await?;
        let codigo = estado(p, "Eva").await?.codigo_bandeira;
        assert_eq!(codigo.len(), 8);
        let cla: i64 = sqlx::query_scalar("SELECT cla FROM cla_bandeira_codigos WHERE codigo=$1")
            .bind(&codigo)
            .fetch_one(p)
            .await?;
        let px = vec![7u8; shared::bandeira::LARG * shared::bandeira::ALT * 4];
        sqlx::query("INSERT INTO cla_bandeira_imagem(cla,pixels,estado,enviada,enviada_por) VALUES($1,$2,1,0,'Eva')")
            .bind(cla)
            .bind(&px)
            .execute(p)
            .await?;
        assert_eq!(estado(p, "Eva").await?.cla.unwrap().imagem_bandeira, shared::bandeira::IMAGEM_PENDENTE);
        assert!(bandeiras(p).await?.iter().all(|b| b.imagem.is_none()), "pending does not fly");
        sqlx::query("UPDATE cla_bandeira_imagem SET estado=2 WHERE cla=$1").bind(cla).execute(p).await?;
        assert!(bandeiras(p).await?.iter().any(|b| b.cla_id == cla && b.imagem.as_deref() == Some(&px[..])));
        assert_eq!(estado(p, "Fabi").await?.cla.unwrap().imagem_bandeira, shared::bandeira::IMAGEM_APROVADA);
        assert_eq!(estado(p, "Fabi").await?.cla.unwrap().imagem.as_deref(), Some(&px[..]), "the panel gets the image");
        // REPORTS: not one's own clan; once per player; the Reports tab marks it.
        assert!(executar(p, "M1", &Pedido::DenunciarBandeira { cla }).await.is_err(), "own clan");
        assert!(estado(p, "Dani").await?.bandeiras_publicas.iter().any(|b| b.cla_id == cla && !b.denunciei));
        executar(p, "Dani", &Pedido::DenunciarBandeira { cla }).await?;
        executar(p, "Dani", &Pedido::DenunciarBandeira { cla }).await?;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM cla_bandeira_denuncias WHERE cla=$1")
            .bind(cla)
            .fetch_one(p)
            .await?;
        assert_eq!(n, 1, "once per player");
        assert!(estado(p, "Dani").await?.bandeiras_publicas.iter().any(|b| b.cla_id == cla && b.denunciei));
        // Dissolving frees it.
        executar(p, "Eva", &Pedido::DissolverCla).await?;
        assert!(territorios(p).await?.is_empty());
        assert_eq!(reivindicar(p, "Gil", 3).await?.tag, "OUT");
        Ok(())
    }
}
