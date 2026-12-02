//! App Store purchases on the iPhone (StoreKit 2). The Swift side lives in
//! `crates/client/ios/TempestStore.swift`, built by `build.rs` into a static
//! library; this module is its Rust face, shaped like `billing_android`:
//! calls go out as C functions, results come back into a queue the game
//! drains every frame (`App::despacha_app_store`).
//!
//! The server checks Apple's signature on the transaction (JWS) and credits
//! it; only then (`AvisoLoja::AppStoreConcluida`) is it finished here.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::Mutex;

extern "C" {
    fn tempest_store_iniciar();
    fn tempest_store_recuperar();
    fn tempest_store_comprar(produto: *const c_char);
    fn tempest_store_finalizar(id: u64);
    fn tempest_store_precos(ids: *const c_char);
}

#[derive(Debug, Clone)]
pub struct ResultadoCompra {
    pub product_id: String,
    /// StoreKit's signed transaction (empty unless `codigo == 0`).
    pub jws: String,
    pub transacao: u64,
    /// 0 paid, -2 pending, 1 cancelled, 2 failed, 3 not verified.
    pub codigo: i32,
}

static FILA: Mutex<Vec<ResultadoCompra>> = Mutex::new(Vec::new());
static PRECOS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn texto(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

#[no_mangle]
pub extern "C" fn tempest_store_resultado(produto: *const c_char, jws: *const c_char, transacao: u64, codigo: i32) {
    let r = ResultadoCompra {
        product_id: texto(produto),
        jws: texto(jws),
        transacao,
        codigo,
    };
    if let Ok(mut f) = FILA.lock() {
        f.push(r);
    }
}

#[no_mangle]
pub extern "C" fn tempest_store_preco(produto: *const c_char, preco: *const c_char) {
    if let Ok(mut m) = PRECOS.lock() {
        m.get_or_insert_with(HashMap::new).insert(texto(produto), texto(preco));
    }
}

/// Once, after entering the world: listen for late transactions, re-send the
/// unfinished ones and fetch the localized prices.
pub fn iniciar() {
    let mut ids: Vec<String> = shared::loja::PACOTES.iter().map(|p| format!("tp_pacote_{}", p.id)).collect();
    ids.extend(shared::pacotes_bonus::PACOTES_BONUS.iter().map(|p| p.produto_play.to_string()));
    let ids = CString::new(ids.join(",")).unwrap_or_default();
    unsafe {
        tempest_store_iniciar();
        tempest_store_recuperar();
        tempest_store_precos(ids.as_ptr());
    }
}

pub fn comprar(produto: &str) {
    if let Ok(c) = CString::new(produto) {
        unsafe { tempest_store_comprar(c.as_ptr()) }
    }
}

pub fn comprar_pacote(pacote: u16) {
    comprar(&format!("tp_pacote_{pacote}"));
}

pub fn poll_result() -> Option<ResultadoCompra> {
    let mut f = FILA.lock().ok()?;
    if f.is_empty() {
        None
    } else {
        Some(f.remove(0))
    }
}

/// The App Store's price for `produto` in the player's currency, once known.
pub fn preco(produto: &str) -> Option<String> {
    PRECOS.lock().ok()?.as_ref()?.get(produto).cloned()
}

/// The order id of a transaction: the same purchase always maps to the same
/// order on the server (re-sends are idempotent).
pub fn pedido_da_transacao(id: u64) -> String {
    format!("as-{id:08}")
}

/// The server credited `pedido`: finish its transaction with Apple.
pub fn concluida(pedido: &str) {
    if let Some(id) = pedido.strip_prefix("as-").and_then(|n| n.parse::<u64>().ok()) {
        unsafe { tempest_store_finalizar(id) }
    }
}
