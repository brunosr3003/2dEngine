#!/usr/bin/env python3
"""Replaces the App Store screenshots of the version being prepared with the
ones in docs/loja-ios/<type>/ (sorted by file name), for every localization.

The shots come from the game's own recorder (`MMO_FILME`, docs/FILME.md) at
the App Store sizes: iphone65 = 2688x1242, ipad129 = 2732x2048, landscape.

Uso: python3 scripts/ios-prints.py
"""
import hashlib
import importlib.util
import os
import time
import urllib.request

_spec = importlib.util.spec_from_file_location("iap", os.path.join(os.path.dirname(__file__), "ios-iap.py"))
iap = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(iap)
api, APP = iap.api, iap.APP

RAIZ = os.path.join(os.path.dirname(__file__), "..", "docs", "loja-ios")
TIPOS = {"iphone65": "APP_IPHONE_65", "ipad129": "APP_IPAD_PRO_3GEN_129"}


def sobe(conjunto, caminho):
    dados = open(caminho, "rb").read()
    r = api("POST", "appScreenshots", {"data": {
        "type": "appScreenshots",
        "attributes": {"fileName": os.path.basename(caminho), "fileSize": len(dados)},
        "relationships": {"appScreenshotSet": {"data": {"type": "appScreenshotSets", "id": conjunto}}}}})["data"]
    for op in r["attributes"]["uploadOperations"]:
        req = urllib.request.Request(op["url"], data=dados[op["offset"]:op["offset"] + op["length"]],
                                     method=op["method"],
                                     headers={h["name"]: h["value"] for h in op["requestHeaders"]})
        urllib.request.urlopen(req, timeout=180).read()
    api("PATCH", f"appScreenshots/{r['id']}", {"data": {
        "type": "appScreenshots", "id": r["id"],
        "attributes": {"uploaded": True, "sourceFileChecksum": hashlib.md5(dados).hexdigest()}}})
    return r["id"]


def main():
    v = next(x for x in api("GET", f"apps/{APP}/appStoreVersions?limit=10")["data"]
             if x["attributes"].get("appStoreState") not in ("READY_FOR_SALE", "REPLACED_WITH_NEW_VERSION"))
    for loc in api("GET", f"appStoreVersions/{v['id']}/appStoreVersionLocalizations")["data"]:
        conjuntos = {s["attributes"]["screenshotDisplayType"]: s["id"]
                     for s in api("GET", f"appStoreVersionLocalizations/{loc['id']}/appScreenshotSets")["data"]}
        for pasta, tipo in TIPOS.items():
            if tipo in conjuntos:
                cid = conjuntos[tipo]
                for s in api("GET", f"appScreenshotSets/{cid}/appScreenshots")["data"]:
                    api("DELETE", f"appScreenshots/{s['id']}")
            else:
                cid = api("POST", "appScreenshotSets", {"data": {
                    "type": "appScreenshotSets", "attributes": {"screenshotDisplayType": tipo},
                    "relationships": {"appStoreVersionLocalization": {"data": {
                        "type": "appStoreVersionLocalizations", "id": loc["id"]}}}}})["data"]["id"]
            arquivos = sorted(f for f in os.listdir(os.path.join(RAIZ, pasta)) if f.endswith(".jpg"))
            for f in arquivos:
                sobe(cid, os.path.join(RAIZ, pasta, f))
            print(f"{loc['attributes']['locale']} {tipo}: {len(arquivos)} prints")
    # Apple processes the uploads; report their state.
    time.sleep(10)
    for loc in api("GET", f"appStoreVersions/{v['id']}/appStoreVersionLocalizations")["data"]:
        for s in api("GET", f"appStoreVersionLocalizations/{loc['id']}/appScreenshotSets")["data"]:
            estados = [x["attributes"].get("assetDeliveryState", {}).get("state")
                       for x in api("GET", f"appScreenshotSets/{s['id']}/appScreenshots")["data"]]
            print(" ", loc["attributes"]["locale"], s["attributes"]["screenshotDisplayType"], estados)


if __name__ == "__main__":
    main()
