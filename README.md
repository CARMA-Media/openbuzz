# openbuzz

Projektzeit in [Soll](https://github.com/Speicherstadt/soll) buchen, mit einem Drehknopf auf dem
Schreibtisch: drehen wählt den Auftrag, drücken startet oder wechselt die Stoppuhr, die LEDs zeigen,
was gerade läuft. Der Knopf ist ein USB-Gerät, kompatibel mit timeBuzzer. Ein Abo beim Hersteller
des Geräts braucht es nicht: openbuzz spricht nur die öffentliche API von Soll.

<img src="docs/bilder/fenster.png" alt="Das Fenster von openbuzz: oben der laufende Auftrag mit Dauer, darunter die zuletzt gebuchten Aufträge, unten Kommen/Gehen und Pause" width="320">

openbuzz läuft im Hintergrund mit einem Symbol in der Menüleiste. Ohne Knopf ist es genauso
bedienbar: über das Fenster, mit Maus oder Tastatur, oder über das Menü.

## Bedienung

| Am Knopf | Wirkung |
|---|---|
| Berühren | Das Fenster erscheint, ohne der aktiven App den Fokus zu nehmen, und verschwindet nach dem Loslassen wieder. |
| Drehen | Auswahl in der Liste bewegen |
| Kurz drücken | Stoppuhr auf der Auswahl starten oder wechseln; auf dem laufenden Auftrag: anhalten |
| Lang drücken (1 s) | Kommen bzw. Gehen; Gehen hält die Stoppuhr mit an |
| Doppelt drücken | Pause beginnen bzw. beenden |

| LEDs | Bedeutung |
|---|---|
| aus | nicht eingestempelt |
| eine LED, ruhig | eingestempelt, keine Stoppuhr |
| eine LED, blau | Pause |
| alle drei, pulsierend in der Farbe des Auftrags | Stoppuhr läuft |
| blinkend | Fehler (kein Netz, Zugang abgelaufen, Gerät belegt); der Grund steht im Menü |

Fehlt die Arbeitszeit, stempelt openbuzz vor dem Start der Stoppuhr ein bzw. beendet die Pause.
Fenster: Pfeiltasten und Enter, Tippen filtert, Escape geht zurück. Tastenkürzel zum Öffnen:
Ctrl+Alt+B, in den Einstellungen änderbar.

## Einrichten

1. In Soll unter **Einstellungen → Zugänge zur API** einen Zugang anlegen (`soll_…`).
2. openbuzz starten, Adresse von Soll und Zugang eintragen. openbuzz prüft den Zugang mit einem
   Aufruf und legt ihn im Schlüsselbund ab, nie in einer Datei.
3. Knopf anstecken. Die App des Herstellers muss beendet sein, sonst ist das Gerät belegt.

## Bauen

Es gibt noch keine fertigen Pakete. Mit Rust ([rustup](https://rustup.rs)):

```sh
cargo run --release
```

Läuft auf macOS. Linux ist die nächste Stufe, Windows ist nicht geplant, aber nicht verbaut.
Mehr zum Entwickeln, Testen und zur Diagnose am Gerät: [docs/entwickeln.md](docs/entwickeln.md).

## Hintergrund

- [Entscheidungen](docs/entscheidungen.md): was festgelegt ist und warum, samt Protokoll des Geräts
- [Entwicklungsplan](docs/plan.md): Schritte, Reihenfolge, offene Fragen

## Lizenz

MIT, siehe [LICENSE](LICENSE).

„timeBuzzer“ ist eine Marke ihres Inhabers und steht hier nur zur Beschreibung der Kompatibilität.
Dieses Projekt ist mit dem Hersteller nicht verbunden.
