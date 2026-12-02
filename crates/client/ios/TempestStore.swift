// StoreKit 2 for the iPhone (crates/client/src/loja_ios.rs is the Rust side).
//
// StoreKit 2 is Swift-only (async/await), so this small file is compiled by
// crates/client/build.rs into a static library and called through plain C
// functions. Results go back through two C callbacks the Rust side exports
// (`tempest_store_resultado`, `tempest_store_preco`), which only queue them;
// the game drains the queue every frame.
//
// A purchase is NEVER finished here on success: the app sends the signed
// transaction (JWS) to the server, and only when the server says it is
// credited (`AvisoLoja::AppStoreConcluida`) does Rust call
// `tempest_store_finalizar`. An unfinished transaction comes back at the next
// launch (`tempest_store_recuperar`), so a purchase is never lost.

import Foundation
import StoreKit

@_silgen_name("tempest_store_resultado")
func tempestStoreResultado(_ produto: UnsafePointer<CChar>, _ jws: UnsafePointer<CChar>, _ transacao: UInt64, _ codigo: Int32)

@_silgen_name("tempest_store_preco")
func tempestStorePreco(_ produto: UnsafePointer<CChar>, _ preco: UnsafePointer<CChar>)

/// Codes: 0 = paid (jws set), -2 = pending (Ask to Buy / SCA),
/// 1 = cancelled, 2 = failed / product not found, 3 = not verified by StoreKit.
private func reporta(_ produto: String, _ jws: String, _ id: UInt64, _ codigo: Int32) {
    produto.withCString { p in
        jws.withCString { j in
            tempestStoreResultado(p, j, id, codigo)
        }
    }
}

private func entrega(_ r: VerificationResult<Transaction>) {
    switch r {
    case .verified(let t):
        if t.revocationDate != nil || t.productType != .consumable {
            Task { await t.finish() }
            return
        }
        reporta(t.productID, r.jwsRepresentation, t.id, 0)
    case .unverified(let t, _):
        reporta(t.productID, "", t.id, 3)
    }
}

private final class Estado: @unchecked Sendable {
    var ouvindo = false
    let trava = NSLock()
}
private let estado = Estado()

/// Starts listening for transactions that complete outside a purchase call
/// (Ask to Buy approved later, a purchase interrupted by the app closing).
@_cdecl("tempest_store_iniciar")
public func tempest_store_iniciar() {
    estado.trava.lock()
    defer { estado.trava.unlock() }
    if estado.ouvindo { return }
    estado.ouvindo = true
    Task.detached {
        for await r in Transaction.updates {
            entrega(r)
        }
    }
}

/// Re-reports every unfinished transaction (paid, never confirmed by us).
@_cdecl("tempest_store_recuperar")
public func tempest_store_recuperar() {
    Task.detached {
        for await r in Transaction.unfinished {
            entrega(r)
        }
    }
}

@_cdecl("tempest_store_comprar")
public func tempest_store_comprar(_ produto: UnsafePointer<CChar>) {
    let id = String(cString: produto)
    Task.detached {
        do {
            guard let p = try await Product.products(for: [id]).first else {
                reporta(id, "", 0, 2)
                return
            }
            switch try await p.purchase() {
            case .success(let v):
                entrega(v)
            case .pending:
                reporta(id, "", 0, -2)
            case .userCancelled:
                reporta(id, "", 0, 1)
            @unknown default:
                reporta(id, "", 0, 2)
            }
        } catch {
            reporta(id, "", 0, 2)
        }
    }
}

/// The server credited transaction `id`: finish it with Apple.
@_cdecl("tempest_store_finalizar")
public func tempest_store_finalizar(_ id: UInt64) {
    Task.detached {
        for await r in Transaction.unfinished {
            if case .verified(let t) = r, t.id == id {
                await t.finish()
            }
        }
    }
}

/// Asks the App Store for the localized price of each product
/// (comma-separated ids); each answer comes back via `tempest_store_preco`.
@_cdecl("tempest_store_precos")
public func tempest_store_precos(_ ids: UnsafePointer<CChar>) {
    let lista = String(cString: ids).split(separator: ",").map(String.init)
    Task.detached {
        guard let ps = try? await Product.products(for: lista) else { return }
        for p in ps {
            p.id.withCString { i in
                p.displayPrice.withCString { v in
                    tempestStorePreco(i, v)
                }
            }
        }
    }
}
