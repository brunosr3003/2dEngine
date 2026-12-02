#!/usr/bin/env python3
"""Updates the App Store page of Tempest (version text, review notes) via the
App Store Connect API. Idempotent; prints what it changed.

The 1.0 page was written in the Unity / pixel-art era and was rejected under
4.3 (spam) for that build. Everything here describes the current game: our
own Rust engine, voxel art, four weapon sets, ships and naval PvP, clans and
islet wars, and the App Store purchases (TP packs and flash offers).

Uso:
  python3 scripts/ios-ficha.py            atualiza textos e notas
  python3 scripts/ios-ficha.py --versao 1.1   tambem renomeia a versao
"""
import importlib.util
import os
import sys

_spec = importlib.util.spec_from_file_location("iap", os.path.join(os.path.dirname(__file__), "ios-iap.py"))
iap = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(iap)
api, APP = iap.api, iap.APP

DESC_EN = """Tempest is an open-world MMORPG on a voxel archipelago: islands, seas and dungeons you share in real time with everyone online on our servers.

Pick your weapon set and fight your way from the Grove to the frozen Glacier, the Badlands, the Highlands, the floating Celestial isle, Kōgen-tō and the depths of Abyssia.

— FIGHT —
• Four weapon sets: Sword & Shield, Katana, twin Pistols and the Magic Ring, each with its own skills
• Action combat with dodges, telegraphed boss attacks and auto-skills you set by dragging
• Dungeons with keys, bosses and loot; hordes on the Magic Island
• Party up with friends, or test yourself in PvP

— SAIL —
• Your own ship: nine designs, upgrades from T1 to T4, cannons and crew
• Naval battles, sea monsters and pirates on the open sea
• Carry freight between ports for gold, at your own risk

— CONQUER —
• Clans claim islets and forts, build them from a camp into a castle, and defend them in weekend wars
• Clan bank, clan shop and bonuses for every member of a clan that holds land

— GROW —
• Gear tiers, refining, salvage and rare auras
• Daily quests, a story that teaches every system, and rebirth for veterans

Tempest is free to play. Optional in-app purchases: Tempest Points (TP) packs and limited-time bundles. Requires an internet connection."""

DESC_PT = """Tempest é um MMORPG de mundo aberto num arquipélago voxel: ilhas, mares e dungeons que você divide em tempo real com todo mundo online nos nossos servidores.

Escolha seu conjunto de armas e abra caminho do Bosque à Geleira, ao Ermo, ao Planalto, à ilha flutuante Celeste, a Kōgen-tō e às profundezas de Abyssia.

— LUTE —
• Quatro conjuntos de armas: Espada e Escudo, Katana, Pistolas duplas e Anel Mágico, cada um com suas habilidades
• Combate de ação com esquivas, ataques de chefe telegrafados e habilidades automáticas configuradas arrastando
• Dungeons com chaves, chefes e loot; hordas na Ilha Mágica
• Jogue em grupo com amigos ou se teste no PvP

— NAVEGUE —
• Seu próprio navio: nove modelos, melhorias de T1 a T4, canhões e tripulação
• Batalhas navais, monstros marinhos e piratas em mar aberto
• Leve fretes entre portos por ouro, por sua conta e risco

— CONQUISTE —
• Clãs tomam ilhotas e fortes, evoluem de acampamento a castelo e defendem nas guerras de fim de semana
• Banco do clã, loja do clã e bônus para todo membro de um clã com território

— EVOLUA —
• Níveis de equipamento, refino, desmanche e auras raras
• Missões diárias, uma história que ensina cada sistema e renascimento para veteranos

Tempest é gratuito. Compras opcionais no app: pacotes de Tempest Points (TP) e ofertas por tempo limitado. Requer conexão com a internet."""

PROMO_EN = "Sail your own ship, join a clan and conquer islets in weekend wars. A real-time voxel MMORPG."
PROMO_PT = "Navegue seu próprio navio, entre num clã e conquiste ilhotas nas guerras de fim de semana. Um MMORPG voxel em tempo real."
KW_EN = "mmorpg,mmo,rpg,online,voxel,sail,ship,naval,clan,pvp,dungeon,boss,adventure,open world"
KW_PT = "mmorpg,mmo,rpg,online,voxel,navio,naval,clã,pvp,dungeon,chefe,aventura,mundo aberto"
SUPORTE = "https://mmo.brunji.com.br/support.html"
NOVIDADES_EN = "Tempest's new version: our own engine and voxel world, ships and naval PvP, clans and islet wars, and App Store purchases."
NOVIDADES_PT = "A nova versão do Tempest: motor próprio e mundo voxel, navios e PvP naval, clãs e guerras de ilhotas, e compras pela App Store."

NOTAS = """REVIEW NOTES — TEMPEST

ABOUT THE PREVIOUS 4.3 REJECTION
Version 1.0 was rejected under 4.3 for a build of an earlier prototype (Unity, licensed pixel-art assets). That prototype was discarded. This build is a different program: our own engine written in Rust (client and authoritative server), with an original voxel world generated from a seed, original voxel characters, ships and monsters, and systems of our own (ships and naval PvP, clan islets with weekend wars, dungeons, weapon sets). Nothing of the old build or its art remains. The game is also live on Google Play and on desktop.

HOW TO TEST
1. Open the app (landscape). A short skippable intro plays, then the sign-in screen.
2. Sign in with Apple, or create an account with any username and password ("Create account").
3. Create a character, pick a weapon set and tap Play. The opening quest teaches movement and combat.
4. The game needs our online servers (wss://mmo.brunji.com.br). The world is shared with other players in real time.

IN-APP PURCHASES
Consumables only: Tempest Points (TP) packs tp_pacote_1..4 (TP shop: the "+" next to the TP balance) and limited-time bundles oferta_* (the Offers window, which opens as the player levels up). The app buys with StoreKit 2; our server verifies the signed transaction (JWS) against Apple's certificate chain, credits the account, and only then the app finishes the transaction. Sandbox purchases work on the production server and are flagged as tests. Summoning scrolls (bought with TP inside the game) give a random reward; the odds of each tier are shown in the purchase confirmation before buying.

ACCOUNT DELETION
On the character screen (after signing in), "Delete account" at the bottom right. It asks for confirmation, then deletes the account (username, email, password, Apple/Google links, sessions, chat history) and signs the player out; nobody can sign in to it again.

Privacy policy: https://mmo.brunji.com.br/privacy.html
Support: https://mmo.brunji.com.br/support.html"""


def main():
    v = next(x for x in api("GET", f"apps/{APP}/appStoreVersions?limit=10")["data"]
             if x["attributes"].get("appStoreState") not in ("READY_FOR_SALE", "REPLACED_WITH_NEW_VERSION"))
    vid = v["id"]
    if "--versao" in sys.argv:
        nova = sys.argv[sys.argv.index("--versao") + 1]
        if v["attributes"]["versionString"] != nova:
            api("PATCH", f"appStoreVersions/{vid}", {"data": {"type": "appStoreVersions", "id": vid,
                                                             "attributes": {"versionString": nova}}})
            print("versão ->", nova)
    locs = {l["attributes"]["locale"]: l for l in api("GET", f"appStoreVersions/{vid}/appStoreVersionLocalizations")["data"]}
    for loc, desc, promo, kw, nov in (("en-US", DESC_EN, PROMO_EN, KW_EN, NOVIDADES_EN),
                                     ("pt-BR", DESC_PT, PROMO_PT, KW_PT, NOVIDADES_PT)):
        attrs = {"description": desc, "promotionalText": promo, "keywords": kw, "supportUrl": SUPORTE}
        # "What's New" only exists once a version was released.
        if loc in locs:
            api("PATCH", f"appStoreVersionLocalizations/{locs[loc]['id']}", {"data": {
                "type": "appStoreVersionLocalizations", "id": locs[loc]["id"], "attributes": attrs}})
            print("texto atualizado:", loc)
        else:
            api("POST", "appStoreVersionLocalizations", {"data": {
                "type": "appStoreVersionLocalizations", "attributes": dict(attrs, locale=loc),
                "relationships": {"appStoreVersion": {"data": {"type": "appStoreVersions", "id": vid}}}}})
            print("texto criado:", loc)
    rd = api("GET", f"appStoreVersions/{vid}/appStoreReviewDetail", ok404=True)
    attrs = {"notes": NOTAS, "demoAccountRequired": False, "demoAccountName": "", "demoAccountPassword": ""}
    if rd and rd.get("data"):
        api("PATCH", f"appStoreReviewDetails/{rd['data']['id']}", {"data": {
            "type": "appStoreReviewDetails", "id": rd["data"]["id"], "attributes": attrs}})
        print("notas de revisão atualizadas")
    # The app's name and subtitle (app info, not the version).
    for info in api("GET", f"apps/{APP}/appInfos")["data"]:
        if info["attributes"].get("appStoreState") in ("READY_FOR_SALE",):
            continue
        tem = {l["attributes"]["locale"]: l for l in api("GET", f"appInfos/{info['id']}/appInfoLocalizations")["data"]}
        for loc, sub in (("en-US", "Voxel MMORPG of ships & clans"), ("pt-BR", "MMORPG voxel de navios e clãs")):
            a = {"name": "Tempest Online", "subtitle": sub, "privacyPolicyUrl": "https://mmo.brunji.com.br/privacy.html"}
            if loc in tem:
                api("PATCH", f"appInfoLocalizations/{tem[loc]['id']}", {"data": {
                    "type": "appInfoLocalizations", "id": tem[loc]["id"], "attributes": a}})
            else:
                api("POST", "appInfoLocalizations", {"data": {
                    "type": "appInfoLocalizations", "attributes": dict(a, locale=loc),
                    "relationships": {"appInfo": {"data": {"type": "appInfos", "id": info["id"]}}}}})
            print("nome/subtítulo:", loc)


if __name__ == "__main__":
    main()
