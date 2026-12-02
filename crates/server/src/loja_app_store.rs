//! Real App Store purchases (iOS, StoreKit 2), used by
//! `loja::Provedor::AppStore` and by the flash offers (docs/LOJA.md).
//!
//! The iPhone sends the `jwsRepresentation` StoreKit 2 gives for a verified
//! transaction: a JWS (ES256) whose header carries the certificate chain in
//! `x5c` — the signing leaf, Apple's WWDR intermediate and Apple Root CA G3.
//! It is checked HERE, offline, with no key or call to Apple:
//!
//! 1. the chain's root is byte-for-byte Apple Root CA - G3 (embedded,
//!    `apple/AppleRootCA-G3.cer`, SHA-256 63:34:3A:BF…:91:79);
//! 2. root signs the intermediate, the intermediate signs the leaf, and the
//!    leaf's P-256 key signs the JWS;
//! 3. the intermediate carries Apple's WWDR marker OID
//!    (1.2.840.113635.100.6.2.1) and the leaf the App Store receipt-signing
//!    OID (1.2.840.113635.100.6.11.1) — what Apple's own server library
//!    checks, so no other Apple-issued certificate can sign a purchase;
//! 4. the payload's `bundleId` is ours, `productId` is the one the SERVER
//!    expects (computed from the pack, never trusted from the client) and the
//!    transaction was not revoked (refunded).
//!
//! The transaction id is the external order id: `loja_pedidos.externo` with a
//! unique index per provider, so one Apple purchase credits one order.
//! Sandbox transactions (TestFlight, Apple's review, Xcode) are delivered
//! with the `TESTE:` prefix — they work, but never count as revenue.

use base64::Engine;
use der::{Decode, Encode};
use serde::Deserialize;
use shared::loja::PacoteTp;

/// Apple Root CA - G3, DER (exported from the macOS system roots).
const RAIZ_APPLE_G3: &[u8] = include_bytes!("apple/AppleRootCA-G3.cer");

/// 1.2.840.113635.100.6.2.1: Apple's WWDR intermediate marker.
const OID_INTERMEDIARIO: &str = "1.2.840.113635.100.6.2.1";
/// 1.2.840.113635.100.6.11.1: App Store receipt signing.
const OID_FOLHA: &str = "1.2.840.113635.100.6.11.1";

/// The bundle ids whose purchases this server takes. `APP_STORE_BUNDLE_IDS`
/// (comma list) overrides; the default is the store app and the TEST app.
fn bundles_aceitos() -> Vec<String> {
    match std::env::var("APP_STORE_BUNDLE_IDS") {
        Ok(v) if !v.trim().is_empty() => v.split(',').map(|s| s.trim().to_string()).collect(),
        _ => vec!["com.brunji.tempest".into(), "com.brunji.tempest.teste".into()],
    }
}

/// Same convention as Google Play: the TP pack `id` is product `tp_pacote_<id>`.
pub fn id_do_produto(pacote_id: u16) -> String {
    crate::loja_google_play::id_do_produto(pacote_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transacao {
    pub transaction_id: String,
    pub product_id: String,
    pub bundle_id: String,
    pub sandbox: bool,
}

impl Transacao {
    /// The id kept as `loja_pedidos.externo`.
    pub fn externo(&self) -> String {
        if self.sandbox {
            format!("{}{}", crate::loja_google_play::PREFIXO_TESTE, self.transaction_id)
        } else {
            self.transaction_id.clone()
        }
    }
}

#[derive(Deserialize)]
struct Cabecalho {
    alg: String,
    #[serde(default)]
    x5c: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Carga {
    transaction_id: String,
    product_id: String,
    bundle_id: String,
    #[serde(default)]
    environment: Option<String>,
    #[serde(default)]
    revocation_date: Option<i64>,
}

fn recusa(m: impl Into<String>) -> anyhow::Error {
    anyhow::anyhow!(m.into())
}

struct Cert {
    tbs: Vec<u8>,
    alg_assinatura: String,
    assinatura: Vec<u8>,
    /// The raw public key point (uncompressed EC point).
    chave: Vec<u8>,
    /// Curve OID of the public key.
    curva: String,
    extensoes: Vec<String>,
    validade: (i64, i64),
}

fn le_cert(der_bytes: &[u8]) -> anyhow::Result<Cert> {
    let c = x509_cert::Certificate::from_der(der_bytes).map_err(|e| recusa(format!("bad certificate: {e}")))?;
    let tbs = c.tbs_certificate.to_der().map_err(|e| recusa(format!("bad certificate: {e}")))?;
    let spki = &c.tbs_certificate.subject_public_key_info;
    let curva = spki
        .algorithm
        .parameters
        .as_ref()
        .and_then(|p| p.decode_as::<der::asn1::ObjectIdentifier>().ok())
        .map(|o| o.to_string())
        .unwrap_or_default();
    let chave = spki.subject_public_key.raw_bytes().to_vec();
    let extensoes = c
        .tbs_certificate
        .extensions
        .as_ref()
        .map(|v| v.iter().map(|e| e.extn_id.to_string()).collect())
        .unwrap_or_default();
    let v = &c.tbs_certificate.validity;
    let validade = (
        v.not_before.to_unix_duration().as_secs() as i64,
        v.not_after.to_unix_duration().as_secs() as i64,
    );
    Ok(Cert {
        tbs,
        alg_assinatura: c.signature_algorithm.oid.to_string(),
        assinatura: c.signature.raw_bytes().to_vec(),
        chave,
        curva,
        extensoes,
        validade,
    })
}

const P256: &str = "1.2.840.10045.3.1.7";
const P384: &str = "1.3.132.0.34";
const ECDSA_SHA256: &str = "1.2.840.10045.4.3.2";
const ECDSA_SHA384: &str = "1.2.840.10045.4.3.3";

/// `filho` was signed by `pai`'s key.
fn assinado_por(filho: &Cert, pai: &Cert) -> anyhow::Result<()> {
    use ring::signature as s;
    let alg: &dyn s::VerificationAlgorithm = match (pai.curva.as_str(), filho.alg_assinatura.as_str()) {
        (P256, ECDSA_SHA256) => &s::ECDSA_P256_SHA256_ASN1,
        (P256, ECDSA_SHA384) => &s::ECDSA_P256_SHA384_ASN1,
        (P384, ECDSA_SHA256) => &s::ECDSA_P384_SHA256_ASN1,
        (P384, ECDSA_SHA384) => &s::ECDSA_P384_SHA384_ASN1,
        (c, a) => return Err(recusa(format!("unsupported certificate algorithm {c}/{a}"))),
    };
    s::UnparsedPublicKey::new(alg, &pai.chave)
        .verify(&filho.tbs, &filho.assinatura)
        .map_err(|_| recusa("certificate chain signature is invalid"))
}

fn b64url(s: &str) -> anyhow::Result<Vec<u8>> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(s.trim_end_matches('='))
        .map_err(|_| recusa("bad JWS encoding"))
}

/// Checks a StoreKit 2 signed transaction against `raiz` (Apple Root G3 in
/// production; a test root in the tests). `agora` = unix seconds.
fn verificar_com_raiz(jws: &str, raiz: &[u8], agora: i64) -> anyhow::Result<Transacao> {
    if jws.is_empty() || jws.len() > 16_384 {
        return Err(recusa("Invalid App Store purchase."));
    }
    let partes: Vec<&str> = jws.split('.').collect();
    let [h, p, a] = partes[..] else {
        return Err(recusa("Invalid App Store purchase."));
    };
    let cab: Cabecalho =
        serde_json::from_slice(&b64url(h)?).map_err(|_| recusa("bad JWS header"))?;
    if cab.alg != "ES256" || cab.x5c.len() != 3 {
        return Err(recusa("Invalid App Store purchase."));
    }
    let ders: Vec<Vec<u8>> = cab
        .x5c
        .iter()
        .map(|c| base64::engine::general_purpose::STANDARD.decode(c))
        .collect::<Result<_, _>>()
        .map_err(|_| recusa("bad certificate encoding"))?;
    if ders[2] != raiz {
        return Err(recusa("App Store purchase not signed by Apple."));
    }
    let (folha, meio, topo) = (le_cert(&ders[0])?, le_cert(&ders[1])?, le_cert(&ders[2])?);
    assinado_por(&meio, &topo)?;
    assinado_por(&folha, &meio)?;
    if !meio.extensoes.iter().any(|e| e == OID_INTERMEDIARIO) || !folha.extensoes.iter().any(|e| e == OID_FOLHA) {
        return Err(recusa("App Store purchase not signed by Apple."));
    }
    for c in [&folha, &meio] {
        if agora < c.validade.0 || agora > c.validade.1 {
            return Err(recusa("App Store certificate expired."));
        }
    }
    if folha.curva != P256 {
        return Err(recusa("Invalid App Store purchase."));
    }
    let assinatura = b64url(a)?;
    let assinado = format!("{h}.{p}");
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, &folha.chave)
        .verify(assinado.as_bytes(), &assinatura)
        .map_err(|_| recusa("App Store purchase signature is invalid."))?;
    let carga: Carga =
        serde_json::from_slice(&b64url(p)?).map_err(|_| recusa("bad App Store transaction"))?;
    if carga.revocation_date.is_some() {
        return Err(recusa("This purchase was refunded."));
    }
    Ok(Transacao {
        transaction_id: carga.transaction_id,
        product_id: carga.product_id,
        bundle_id: carga.bundle_id,
        sandbox: carga.environment.as_deref() != Some("Production"),
    })
}

/// Verifies `jws` is a live Apple purchase of `produto` for one of our apps,
/// returning the id to store as `externo`. Credits nothing.
pub fn verificar_produto(produto: &str, jws: &str) -> anyhow::Result<String> {
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let t = verificar_com_raiz(jws, RAIZ_APPLE_G3, agora)?;
    conferir(&t, produto, &bundles_aceitos())?;
    Ok(t.externo())
}

fn conferir(t: &Transacao, produto: &str, bundles: &[String]) -> anyhow::Result<()> {
    if !bundles.iter().any(|b| b == &t.bundle_id) {
        return Err(recusa("This purchase is from another app."));
    }
    if t.product_id != produto {
        return Err(recusa("This purchase is for another product."));
    }
    if t.transaction_id.is_empty() || t.transaction_id.len() > 64 {
        return Err(recusa("Invalid App Store purchase."));
    }
    Ok(())
}

/// A TP pack: the product id comes from the pack, not from the client.
pub fn verificar(pacote: &PacoteTp, jws: &str) -> anyhow::Result<String> {
    verificar_produto(&id_do_produto(pacote.id), jws)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// The embedded root is the real Apple Root CA - G3.
    #[test]
    fn a_raiz_e_a_apple_g3() {
        use sha2::Digest;
        let h = sha2::Sha256::digest(RAIZ_APPLE_G3);
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "63343abfb89a6a03ebb57e9b3f5fa7be7c4f5c756f3017b3a8c488c3653e9179");
        let c = le_cert(RAIZ_APPLE_G3).unwrap();
        assert_eq!(c.curva, P384);
        // Self-signed.
        assinado_por(&c, &c).expect("root self-signature");
    }

    // A test chain made with openssl (`apple/teste/gerar.py`): a fake root
    // standing in for Apple's, an intermediate and a leaf carrying Apple's
    // marker OIDs, and a JWS the leaf signed.
    const RAIZ_TESTE: &[u8] = include_bytes!("apple/teste/raiz.der");
    const JWS_TESTE: &str = include_str!("apple/teste/transacao.jws");
    const JWS_SEM_OID: &str = include_str!("apple/teste/sem_oid.jws");
    const AGORA: i64 = 1_796_200_000; // 2026-12-02, inside the test chain's validity

    #[test]
    fn uma_compra_assinada_pela_cadeia_passa() {
        let t = verificar_com_raiz(JWS_TESTE.trim(), RAIZ_TESTE, AGORA).unwrap();
        assert_eq!(t.product_id, "tp_pacote_2");
        assert_eq!(t.bundle_id, "com.brunji.tempest");
        assert!(t.sandbox);
        assert_eq!(t.externo(), "TESTE:2000000123456789");
        let bundles = vec!["com.brunji.tempest".to_string()];
        conferir(&t, "tp_pacote_2", &bundles).unwrap();
        assert!(conferir(&t, "tp_pacote_4", &bundles).is_err(), "other product");
        assert!(conferir(&t, "tp_pacote_2", &["outro.app".into()]).is_err(), "other app");
    }

    #[test]
    fn raiz_errada_assinatura_mexida_ou_sem_oid_e_recusada() {
        let jws = JWS_TESTE.trim();
        // Not Apple's root.
        assert!(verificar_com_raiz(jws, RAIZ_APPLE_G3, AGORA).is_err());
        // The payload changed after signing (e.g. a cheaper pack swapped in).
        let mut partes: Vec<String> = jws.split('.').map(String::from).collect();
        let carga = String::from_utf8(b64url(&partes[1]).unwrap()).unwrap();
        let carga = carga.replace("tp_pacote_2", "tp_pacote_4");
        partes[1] = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(carga);
        assert!(verificar_com_raiz(&partes.join("."), RAIZ_TESTE, AGORA).is_err());
        // A chain without Apple's marker OIDs.
        assert!(verificar_com_raiz(JWS_SEM_OID.trim(), RAIZ_TESTE, AGORA).is_err());
        // Garbage.
        assert!(verificar_com_raiz("a.b.c", RAIZ_TESTE, AGORA).is_err());
        assert!(verificar_com_raiz("", RAIZ_TESTE, AGORA).is_err());
    }
}
