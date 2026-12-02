#!/usr/bin/env python3
"""Creates the Tempest In-App Purchases in App Store Connect (API), idempotent.

The same product ids as Google Play (docs/LOJA.md): the TP packs
`tp_pacote_<id>` (shared::loja::PACOTES) and the flash offers `oferta_*`
(shared::pacotes_bonus::PACOTES_BONUS). All CONSUMABLE. Each gets en-US and
pt-BR names, its price and every territory. The review screenshot is uploaded
when `--print <png>` is given (Apple asks one per product before review).

Prices: TP packs are BRL prices (base territory Brazil, the rest equalized by
Apple); offers are USD prices (base USA) with Brazil set by hand to the same
number in reais, as on Google Play ("R$5 / US$5").

Uso:
  python3 scripts/ios-iap.py            cria/atualiza tudo
  python3 scripts/ios-iap.py --listar   so' lista o que existe
  python3 scripts/ios-iap.py --so tp_ --print docs/loja-ios/iap-review-tp.jpg
  python3 scripts/ios-iap.py --so oferta_ --print docs/loja-ios/iap-review-ofertas.jpg
"""
import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.request

import jwt


def env_file():
    env = {}
    with open(os.path.expanduser("~/MMORPG/.env")) as f:
        for line in f:
            if "=" in line and not line.lstrip().startswith("#"):
                k, v = line.strip().split("=", 1)
                env[k.strip()] = v.strip().strip('"').strip("'")
    return env


ENV = env_file()
KEY_ID, ISSUER, APP = ENV["ASC_API_KEY_ID"], ENV["ASC_API_ISSUER_ID"], ENV["ASC_APP_ID"]
with open(os.path.expanduser(f"~/.appstoreconnect/private_keys/AuthKey_{KEY_ID}.p8")) as k:
    TOKEN = jwt.encode(
        {"iss": ISSUER, "exp": int(time.time()) + 1200, "aud": "appstoreconnect-v1"},
        k.read(), algorithm="ES256", headers={"kid": KEY_ID, "typ": "JWT"},
    )

# (product id, en name, pt name, en description, pt description, base, price)
PRODUTOS = [
    ("tp_pacote_1", "Handful of TP", "Punhado de TP", "100 TP for the Tempest shop", "100 TP para a loja do Tempest", "BRA", "4.90"),
    ("tp_pacote_2", "TP Pouch", "Bolsa de TP", "550 TP (500 + 50 bonus)", "550 TP (500 + 50 de bônus)", "BRA", "24.90"),
    ("tp_pacote_3", "TP Chest", "Baú de TP", "1,200 TP (1,000 + 200 bonus)", "1.200 TP (1.000 + 200 de bônus)", "BRA", "49.90"),
    ("tp_pacote_4", "TP Hoard", "Tesouro de TP", "2,600 TP (2,000 + 600 bonus)", "2.600 TP (2.000 + 600 de bônus)", "BRA", "99.90"),
    ("oferta_099", "Starter Pack", "Pacote Inicial", "A limited-time starter bundle", "Pacote inicial por tempo limitado", "USA", "0.99"),
    ("oferta_199", "Bundle Offer", "Oferta de Pacote", "A limited-time gear bundle", "Pacote de equipamento por tempo limitado", "USA", "1.99"),
    ("oferta_499", "Level 50 Pack", "Pacote Nível 50", "A limited-time level 50 bundle", "Pacote do nível 50 por tempo limitado", "USA", "4.99"),
    ("oferta_500", "Full Blue Set", "Conjunto Azul Completo", "The full blue gear set, limited time", "O conjunto azul completo, tempo limitado", "USA", "5.00"),
    ("oferta_999", "Level 70 Pack", "Pacote Nível 70", "A limited-time level 70 bundle", "Pacote do nível 70 por tempo limitado", "USA", "9.99"),
    ("oferta_1500", "Level 100 Pack", "Pacote Nível 100", "A limited-time level 100 bundle", "Pacote do nível 100 por tempo limitado", "USA", "14.99"),
]
NOTA = ("Consumable: Tempest's premium currency (TP) or a one-time bundle. The server checks the "
        "StoreKit 2 signed transaction and credits the player's account, then the app finishes it.")


def api(method, path, body=None, versao="v1", ok404=False):
    url = path if path.startswith("http") else f"https://api.appstoreconnect.apple.com/{versao}/{path}"
    req = urllib.request.Request(
        url, data=None if body is None else json.dumps(body).encode(), method=method,
        headers={"Authorization": "Bearer " + TOKEN, "Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            corpo = r.read()
            return json.loads(corpo) if corpo else {}
    except urllib.error.HTTPError as e:
        if ok404 and e.code == 404:
            return None
        raise SystemExit(f"API {method} {url}: {e.code} {e.read().decode()[:900]}")


def todos(path, versao="v1"):
    out, url = [], f"https://api.appstoreconnect.apple.com/{versao}/{path}"
    while url:
        r = api("GET", url)
        out += r.get("data", [])
        url = r.get("links", {}).get("next")
    return out


def existentes():
    return {p["attributes"]["productId"]: p for p in todos(f"apps/{APP}/inAppPurchasesV2?limit=200")}


def ponto_de_preco(iap, territorio, preco):
    for p in todos(f"inAppPurchases/{iap}/pricePoints?filter[territory]={territorio}&limit=8000", "v2"):
        if p["attributes"]["customerPrice"] in (preco, preco.rstrip("0").rstrip(".")) or \
                abs(float(p["attributes"]["customerPrice"]) - float(preco)) < 0.001:
            return p["id"]
    return None


def ponto_mais_perto(iap, territorio, preco):
    pts = todos(f"inAppPurchases/{iap}/pricePoints?filter[territory]={territorio}&limit=8000", "v2")
    pts = [(abs(float(p["attributes"]["customerPrice"]) - float(preco)), p["attributes"]["customerPrice"], p["id"]) for p in pts]
    return min(pts) if pts else None


def localizar(iap, locale, nome, desc):
    tem = {l["attributes"]["locale"]: l for l in todos(f"inAppPurchases/{iap}/inAppPurchaseLocalizations", "v2")}
    if locale in tem:
        api("PATCH", f"inAppPurchaseLocalizations/{tem[locale]['id']}", {"data": {
            "type": "inAppPurchaseLocalizations", "id": tem[locale]["id"],
            "attributes": {"name": nome, "description": desc}}})
    else:
        api("POST", "inAppPurchaseLocalizations", {"data": {
            "type": "inAppPurchaseLocalizations",
            "attributes": {"locale": locale, "name": nome, "description": desc},
            "relationships": {"inAppPurchaseV2": {"data": {"type": "inAppPurchases", "id": iap}}}}})


def precificar(iap, base, preco):
    manual = []
    alvo = ponto_mais_perto(iap, base, preco)
    if not alvo:
        raise SystemExit(f"sem preço {base} {preco}")
    print(f"    {base} {preco} -> {alvo[1]}")
    manual.append((base, alvo[2]))
    if base == "USA":
        # Brazil: the same number in reais (as on Google Play).
        br = ponto_mais_perto(iap, "BRA", preco)
        print(f"    BRA {preco} -> {br[1]}")
        manual.append(("BRA", br[2]))
    incluidos, rels = [], []
    for i, (terr, ponto) in enumerate(manual):
        lid = f"${{preco{i}}}"
        rels.append({"type": "inAppPurchasePrices", "id": lid})
        incluidos.append({"type": "inAppPurchasePrices", "id": lid,
                          "attributes": {"startDate": None},
                          "relationships": {
                              "inAppPurchaseV2": {"data": {"type": "inAppPurchases", "id": iap}},
                              "inAppPurchasePricePoint": {"data": {"type": "inAppPurchasePricePoints", "id": ponto}}}})
    api("POST", "inAppPurchasePriceSchedules", {
        "data": {"type": "inAppPurchasePriceSchedules", "relationships": {
            "inAppPurchase": {"data": {"type": "inAppPurchases", "id": iap}},
            "baseTerritory": {"data": {"type": "territories", "id": base}},
            "manualPrices": {"data": rels}}},
        "included": incluidos})


def disponibilizar(iap):
    terr = [{"type": "territories", "id": t["id"]} for t in todos("territories?limit=200")]
    api("POST", "inAppPurchaseAvailabilities", {"data": {
        "type": "inAppPurchaseAvailabilities", "attributes": {"availableInNewTerritories": True},
        "relationships": {"inAppPurchase": {"data": {"type": "inAppPurchases", "id": iap}},
                          "availableTerritories": {"data": terr}}}})


def print_de_revisao(iap, png):
    atual = api("GET", f"inAppPurchases/{iap}/appStoreReviewScreenshot", versao="v2", ok404=True)
    if atual and atual.get("data"):
        if "--trocar-print" not in sys.argv:
            return
        api("DELETE", f"inAppPurchaseAppStoreReviewScreenshots/{atual['data']['id']}")
    dados = open(png, "rb").read()
    r = api("POST", "inAppPurchaseAppStoreReviewScreenshots", {"data": {
        "type": "inAppPurchaseAppStoreReviewScreenshots",
        "attributes": {"fileName": os.path.basename(png), "fileSize": len(dados)},
        "relationships": {"inAppPurchaseV2": {"data": {"type": "inAppPurchases", "id": iap}}}}})["data"]
    for op in r["attributes"]["uploadOperations"]:
        pedaco = dados[op["offset"]:op["offset"] + op["length"]]
        req = urllib.request.Request(op["url"], data=pedaco, method=op["method"],
                                     headers={h["name"]: h["value"] for h in op["requestHeaders"]})
        urllib.request.urlopen(req, timeout=120).read()
    api("PATCH", f"inAppPurchaseAppStoreReviewScreenshots/{r['id']}", {"data": {
        "type": "inAppPurchaseAppStoreReviewScreenshots", "id": r["id"],
        "attributes": {"uploaded": True, "sourceFileChecksum": hashlib.md5(dados).hexdigest()}}})


def main():
    tem = existentes()
    if "--listar" in sys.argv:
        for pid, p in sorted(tem.items()):
            print(pid, p["attributes"].get("state"), p["id"])
        return
    png = sys.argv[sys.argv.index("--print") + 1] if "--print" in sys.argv else None
    so = sys.argv[sys.argv.index("--so") + 1] if "--so" in sys.argv else ""
    for pid, en, pt, den, dpt, base, preco in PRODUTOS:
        if not pid.startswith(so):
            continue
        if pid in tem:
            iap = tem[pid]["id"]
            print(f"{pid}: existe ({tem[pid]['attributes'].get('state')})")
        else:
            iap = api("POST", "inAppPurchases", {"data": {
                "type": "inAppPurchases",
                "attributes": {"name": pid, "productId": pid, "inAppPurchaseType": "CONSUMABLE",
                               "reviewNote": NOTA, "familySharable": False},
                "relationships": {"app": {"data": {"type": "apps", "id": APP}}}}}, versao="v2")["data"]["id"]
            print(f"{pid}: criado {iap}")
            localizar(iap, "en-US", en, den)
            localizar(iap, "pt-BR", pt, dpt)
            precificar(iap, base, preco)
            disponibilizar(iap)
        if png:
            print_de_revisao(iap, png)
    for pid, p in sorted(existentes().items()):
        print(" ", pid, p["attributes"].get("state"))


if __name__ == "__main__":
    main()
