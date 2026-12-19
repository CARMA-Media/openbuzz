# Entwickeln

```sh
cargo run                                       # Programm starten
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cargo run -- geraet                             # Buzzer-Diagnose: Gesten ausgeben, LED-Zustände zeigen
cargo run -- farben                             # die acht Farben der Palette von Soll an den LEDs
```

Nach jedem Bau fragt macOS erneut nach dem Schlüsselbund, weil sich die Signatur ändert. Mit einem
Zertifikat „Apple Development“ signiert bleibt sie gleich, und „Immer erlauben“ gilt dauerhaft:
`cargo build && codesign -f -s "Apple Development" target/debug/openbuzz`, dann
`target/debug/openbuzz` starten.

Die Diagnose läuft ohne Fenster etwa 40 s: Sie gibt jede erkannte Geste aus und zeigt die LED-Zustände
der Reihe nach (aus, eingestempelt, Pause, Puls in Grundfarbe, Puls in Blau, Fehler), am Ende alle
LEDs aus. Die App des Herstellers vorher beenden. Fehlt die Zeile `Verbunden`, sieht der Mac den Buzzer
nicht (USB-Kabel, Hub).

Die Weboberfläche von Soll gegen die Testinstanz (neben einem schon laufenden Dev-Server auf 5177):
`cd $SOLL/apps/web && SOLL_API_PORT=18300 node_modules/.bin/vite --port 5178 --bypass-lock`, anmelden
als `sandra`.

## Lokale Soll-Instanz mit Testdaten

Nie gegen eine Instanz mit echten Personaldaten testen. Soll bringt erfundene Demodaten mit
(zwei Betriebe, drei Monate). Alles liegt in `testdaten/`, das Git nicht erfasst.

```sh
SOLL=/pfad/zu/soll        # Checkout von Speicherstadt/soll, mit `bun install`
mkdir -p testdaten && openssl rand -base64 32 > testdaten/schluessel
(cd $SOLL && SOLL_SECRET_KEY=$(cat $OLDPWD/testdaten/schluessel) SOLL_URL=http://127.0.0.1:18300 \
  bun run demo --ziel $OLDPWD/testdaten/soll)
(cd $SOLL/apps/server && SOLL_DATA_DIR=$OLDPWD/testdaten/soll SOLL_SECRET_KEY=$(cat $OLDPWD/testdaten/schluessel) \
  SOLL_URL=http://127.0.0.1:18300 SOLL_PORT=18300 SOLL_HOST=127.0.0.1 bun src/main.ts)
```

Zugang zur API für die erfundene Mitarbeiterin „sandra“ (Passwort aus der Ausgabe der Demo):
anmelden mit `POST /api/auth/sign-in/username`, Betrieb mit `POST /api/auth/organization/set-active`
wählen, dann `POST /api/v1/zugaenge` `{"name":"openbuzz","gueltigTage":null}`; das Token nach
`testdaten/token`.

Der Test gegen diese Instanz läuft nur auf Anforderung:

```sh
SOLL_TEST_URL=http://127.0.0.1:18300 SOLL_TEST_TOKEN=$(cat testdaten/token) cargo test -- --ignored
```
