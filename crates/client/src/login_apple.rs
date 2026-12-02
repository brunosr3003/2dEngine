//! Sign in with Apple on the iPhone (guideline 4.8: an app with Sign in with
//! Google must offer it too). The sheet is Apple's own
//! (`crates/client/ios/TempestApple.swift`); its identity token goes to
//! `web` (`api::apple_entrar`), which answers a game session token — the same
//! path the Google login ends in (`App::token_login`).

use std::ffi::{c_char, CStr};
use std::sync::mpsc::Receiver;
use std::sync::Mutex;

extern "C" {
    fn tempest_apple_entrar();
}

/// (identity token, name, code: 0 ok, 1 cancelled, 2 failed).
static FILA: Mutex<Vec<(String, String, i32)>> = Mutex::new(Vec::new());

fn texto(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

#[no_mangle]
pub extern "C" fn tempest_apple_resultado(token: *const c_char, nome: *const c_char, codigo: i32) {
    if let Ok(mut f) = FILA.lock() {
        f.push((texto(token), texto(nome), codigo));
    }
}

pub enum Saida {
    Pronto { usuario: String, token: String },
}

#[derive(Default)]
pub struct LoginApple {
    folha_aberta: bool,
    servidor: Option<Receiver<Result<(String, String), String>>>,
    erro: Option<String>,
}

impl LoginApple {
    pub fn iniciar(&mut self) {
        if self.aguardando() {
            return;
        }
        self.erro = None;
        self.folha_aberta = true;
        unsafe { tempest_apple_entrar() }
    }

    pub fn aguardando(&self) -> bool {
        self.folha_aberta || self.servidor.is_some()
    }

    pub fn erro(&self) -> Option<&str> {
        self.erro.as_deref()
    }

    pub fn tick(&mut self) -> Option<Saida> {
        let vindo = FILA.lock().ok().and_then(|mut f| if f.is_empty() { None } else { Some(f.remove(0)) });
        if let Some((token, nome, codigo)) = vindo {
            self.folha_aberta = false;
            match codigo {
                0 if !token.is_empty() => self.servidor = Some(crate::api::apple_entrar(token, nome)),
                1 => {}
                _ => self.erro = Some("Sign in with Apple failed. Try again.".into()),
            }
        }
        let r = self.servidor.as_ref()?.try_recv().ok()?;
        self.servidor = None;
        match r {
            Ok((usuario, token)) => Some(Saida::Pronto { usuario, token }),
            Err(e) => {
                self.erro = Some(e);
                None
            }
        }
    }
}
