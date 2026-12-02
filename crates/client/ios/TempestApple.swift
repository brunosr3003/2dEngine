// Sign in with Apple for the iPhone (crates/client/src/login_apple.rs is the
// Rust side). Apple's guideline 4.8: an app that offers Sign in with Google
// must offer Sign in with Apple too.
//
// The system sheet runs here; the result goes back through the C callback
// `tempest_apple_resultado` (queued on the Rust side, drained every frame).
// The identity token (a JWT signed by Apple) goes to our `web` service,
// which checks it against Apple's keys and logs the account in.

import AuthenticationServices
import Foundation
import UIKit

@_silgen_name("tempest_apple_resultado")
func tempestAppleResultado(_ token: UnsafePointer<CChar>, _ nome: UnsafePointer<CChar>, _ codigo: Int32)

/// Codes: 0 = signed in (token set), 1 = cancelled, 2 = failed.
private func responde(_ token: String, _ nome: String, _ codigo: Int32) {
    token.withCString { t in
        nome.withCString { n in
            tempestAppleResultado(t, n, codigo)
        }
    }
}

private final class Delegado: NSObject, ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding {
    func presentationAnchor(for controller: ASAuthorizationController) -> ASPresentationAnchor {
        let janelas = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap { $0.windows }
        return janelas.first { $0.isKeyWindow } ?? janelas.first ?? ASPresentationAnchor()
    }

    func authorizationController(controller: ASAuthorizationController, didCompleteWithAuthorization authorization: ASAuthorization) {
        defer { atual = nil }
        guard let c = authorization.credential as? ASAuthorizationAppleIDCredential,
              let dados = c.identityToken,
              let token = String(data: dados, encoding: .utf8) else {
            responde("", "", 2)
            return
        }
        // The name only comes the first time the player signs in.
        let nome = [c.fullName?.givenName, c.fullName?.familyName]
            .compactMap { $0 }
            .joined(separator: " ")
        responde(token, nome, 0)
    }

    func authorizationController(controller: ASAuthorizationController, didCompleteWithError error: Error) {
        defer { atual = nil }
        let cancelou = (error as? ASAuthorizationError)?.code == .canceled
        responde("", "", cancelou ? 1 : 2)
    }
}

/// Kept alive while the sheet is up (the controller holds it weakly).
private var atual: (ASAuthorizationController, Delegado)? = nil

@_cdecl("tempest_apple_entrar")
public func tempest_apple_entrar() {
    DispatchQueue.main.async {
        let pedido = ASAuthorizationAppleIDProvider().createRequest()
        pedido.requestedScopes = [.fullName]
        let c = ASAuthorizationController(authorizationRequests: [pedido])
        let d = Delegado()
        c.delegate = d
        c.presentationContextProvider = d
        atual = (c, d)
        c.performRequests()
    }
}
