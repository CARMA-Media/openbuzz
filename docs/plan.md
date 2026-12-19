# Entwicklungsplan

Ziel der ersten Ausbaustufe: **Auf dem Mac Projektzeit in Soll buchen, mit Buzzer und ohne.** Das
Programm zeigt ein kleines Fenster mit dem Stand und den Aufträgen; man bucht darin mit Maus oder
Tastatur, oder am Buzzer mit Drehen und Drücken. Ein Wechsel in der App von Soll steht nach wenigen
Sekunden auch im Programm und am Buzzer. Ohne Gerät, ohne Netz oder mit abgelaufenem Zugang zeigt
das Programm den Grund und bucht nichts doppelt.

Linux folgt als zweite Stufe (unten); der Code bleibt dafür offen.

Grundlage: [Entscheidungen](entscheidungen.md). Jeder Schritt endet mit einem lauffähigen Stand,
Tests in der CI und, wo er das Gerät berührt, einer Prüfung am echten Buzzer.

## Aufbau

Ein Tauri-2-Programm: der Kern in Rust, das Fenster als schlichte HTML-Seite ohne Framework und
ohne Build-Schritt. Tauri bringt Menüleiste (Tray), Fenster, Autostart, globale Tastenkürzel,
Signierung und Notarisierung mit und läuft später auch unter Linux.

| Modul (Rust) | Aufgabe | Testbar ohne Gerät/Server |
|---|---|---|
| `soll` | HTTP-Client für die Aufrufe aus den Entscheidungen; Fehler als eigener Typ (401, 403, 429, Netz) | ja, gegen einen kleinen Ersatz-Server |
| `zustand` | reiner Zustand aus Stempelzustand, Stoppuhr, Auftragsliste, Auswahl und Fehler; Eingaben (Klick, Taste, Drehen, Drücken) → Befehl an Soll; daraus das Bild für Fenster und LEDs | ja, vollständig |
| `geraet` | Buzzer am Namen finden, Eingaben lesen (CC 80–82) und in Gesten übersetzen, LEDs schreiben, An- und Abstecken | Gesten und Sendewarteschlange ja, MIDI nur am Gerät |
| `led` | LED-Bild → neun Kanalwerte über die Zeit (Puls, Farbtabelle) | ja |
| `einstellungen` | Server-URL, Drehrichtung, Grundfarbe in einer Datei; Token im Schlüsselbund | ja, mit Ersatz für den Schlüsselbund |
| `ui/` (HTML/JS) | Fenster: Stand, Auftragsliste, Knöpfe; Einrichten | von Hand und mit einem Rauchtest |

Der Kern hält den einzigen Zustand. Das Fenster schickt nur Eingaben und zeichnet, was der Kern
meldet; Fenster und Buzzer sind damit zwei gleichwertige Bedienwege für dieselbe Logik.

## Bedienung

**Fenster** (klein, etwa 320 × 480, öffnet über das Symbol in der Menüleiste, ein Tastenkürzel oder
den Buzzer):

- Oben der Stand: „Arbeit seit 8:02“ bzw. „Pause“ oder „Nicht eingestempelt“, darunter der laufende
  Auftrag mit Tätigkeit und Dauer.
- Knöpfe Kommen/Gehen und Pause.
- Die Liste der Aufträge: zuerst die zuletzt gebuchten Paare aus `zuletzt`, dann alle weiteren
  Aufträge; je Zeile der Farbpunkt des Auftrags. Klick oder Enter startet bzw. wechselt, der laufende
  Auftrag trägt einen Stopp-Knopf. Pfeiltasten bewegen die Auswahl, Tippen filtert.
- Hat ein Auftrag noch keine Tätigkeit in `zuletzt`, folgt eine zweite Liste mit den Tätigkeiten;
  die Wahl merkt sich das Programm je Auftrag.

**Buzzer:**

- Berühren: das Fenster erscheint, ohne der aktuellen App den Fokus zu nehmen. Hat man darin mit dem
  Buzzer etwas gestartet, verschwindet es wieder, sobald die Hand den Knopf loslässt; sonst bleibt
  es offen, bis man es schließt oder etwa 2 s nach dem Loslassen ohne weitere Eingabe (2026-12-05
  von 3 s verkürzt).
- Drehen: bewegt die Auswahl in der Liste, sichtbar im Fenster (öffnet es, falls zu).
- Kurz drücken: startet bzw. wechselt auf die Auswahl; steht die Auswahl auf dem laufenden Auftrag:
  anhalten.
- Lang drücken (1 s): Kommen bzw. Gehen; in der Pause Gehen. Gehen hält eine laufende Stoppuhr mit an.
- Doppeldruck: Pause beginnen bzw. beenden. Ein kurzer Druck wirkt deshalb erst nach dem Fenster für
  den zweiten Druck (etwa 300 ms, am Gerät festlegen).
- LEDs wie in den Entscheidungen; die Farbe kommt aus der Farbe des Auftrags in Soll.

**Menüleiste:** Stand in einer Zeile, Fenster öffnen, Kommen/Gehen, Pause, Anhalten, die letzten
Aufträge zum direkten Wählen, Einstellungen, Beenden. Fehler stehen hier und im Fenster im Klartext.

## Ideen aus anderen Projekten

Geprüft am 2026-12-04: [OpenKnob](https://github.com/Horttcore/OpenKnob) (Swift),
[buzzctl](https://github.com/a-und-b/buzzctl) (Swift), [aw-manual](https://github.com/arstulke/aw-manual)
(Rust/Tauri) und die installierte App des Herstellers (Electron, 3.9.3; nur das Verhalten angesehen,
kein Code übernommen). Übernommen:

| Idee | Quelle | Schritt |
|---|---|---|
| Beim Berühren erscheint das Fenster; beim Loslassen verschwindet es nur, wenn das Berühren es geöffnet hat und danach am Buzzer gebucht wurde oder nichts geschah; jede andere Eingabe „pinnt“ es | App des Herstellers, aw-manual | 3 |
| Fenster einmal versteckt vorab anlegen, dann erscheint es ohne Verzögerung | aw-manual | 3 |
| Langer Druck über einen Zeitgeber (1 s), nicht erst beim Loslassen: Rückmeldung, während man noch drückt | App des Herstellers, buzzctl | 2 |
| Drehen: jede Rastung zählt, auch wenn eine Nachricht mehrere Schritte springt; letzten Radwert beim Verbinden zurücksetzen | buzzctl, aw-manual (beide verlieren hier Schritte) | 2 |
| Rad neu zentrieren: das Programm schreibt CC 80 = 64, sobald der Wert nahe 0 oder 127 kommt, dann gibt es keinen Überlauf | App des Herstellers | 2, am Gerät prüfen |
| Nach dem Verbinden etwa 2 s warten, bis das Gerät seine eigene Startanimation beendet hat, dann LEDs setzen | App des Herstellers | 2 |
| Berührung, die beim Verbinden schon besteht, zählt nicht | aw-manual | 2 |
| Kein LED-Schreiben im Ruhezustand des Mac, nach dem Aufwachen neu verbinden | App des Herstellers | 2 |
| Nur eine laufende Instanz (sonst bucht jeder Druck doppelt) | buzzctl | 0 |
| Einstellung „Drehrichtung umkehren“ | App des Herstellers | 3 |
| Tastenkürzel zum Öffnen des Fensters | App des Herstellers, aw-manual | 1 |
| Laufende Dauer neben dem Symbol in der Menüleiste | aw-manual | 1 |

Nicht übernommen: die Farbkorrektur über HSL der App des Herstellers. Soll hat eine feste Palette mit
acht Farben, die gleichen wir einmal am Gerät ab. Ebenfalls nicht übernommen: die Offline-Warteschlange
aus aw-manual. Eine Stoppuhr, die später nachgebucht wird, widerspricht „nichts doppelt buchen“.

## Schritte (Mac)

### 0. Gerüst

- Rust über `rustup`, Tauri-CLI; Tauri-2-Projekt mit `ui/` als statischer Seite.
- `cargo fmt`, `cargo clippy -D warnings`, `cargo test`; CI (GitHub Actions) auf `macos-latest`.
- Ergebnis: ein leeres Fenster und ein Symbol in der Menüleiste mit „Beenden“.

### 1. Buchen ohne Buzzer

- `soll`: alle Aufrufe aus den Entscheidungen mit `ureq` und Zeitlimit; Tests gegen einen Ersatz-Server
  mit Antworten nach der OpenAPI-Beschreibung von Soll.
- Einrichten im Fenster: Server-URL und Token eingeben, mit einem Aufruf prüfen, Token in den
  Schlüsselbund, die URL in die Einstellungsdatei.
- `zustand`: Auftragsliste (aus `zuletzt`, `projekte`, `taetigkeiten`), Auswahl, Start/Wechsel/Stopp,
  Kommen/Gehen, Pause; reine Funktion, vollständig getestet.
- Abfrage-Schleife: Stoppuhr und Stempelzustand alle 5 s, Aufträge und Tätigkeiten alle 5 min, sofort
  nach jeder eigenen Aktion; bei 429 oder Netzfehler zurückhaltend wiederholen.
- Nichts doppelt buchen: eine Aktion nach der anderen, eine Eingabe während einer laufenden Aktion wird
  verworfen; nach einem Fehler erst den Stand neu lesen, dann wieder handeln.
- Fenster und Menüleiste wie oben beschrieben.
- **Abnahme:** gegen eine lokale Soll-Instanz mit Testdaten einen
  Tag durchspielen: Kommen, zwei Aufträge, Wechsel in der App von Soll, Pause, Gehen.

### 2. Buzzer

- `geraet`: Ein- und Ausgang am Namen „timeBuzzer“ öffnen; Drehen aus der Änderung von CC 80 (auch beim
  Überlauf 127 → 0); Drücken, Berühren nur bei Wechsel des Werts.
- Gesten aus Drücken und Loslassen: kurz, lang (1 s), doppelt (Fenster am Gerät festlegen).
- LED-Warteschlange: je Kanal nur bei Änderung, mindestens 5 ms zwischen zwei Befehlen, beim Beenden
  und beim Ruhezustand des Mac alles aus.
- An- und Abstecken: Liste der MIDI-Ports alle 2 s prüfen (`midir` meldet Änderungen nicht); nach dem
  Anstecken einige Male neu versuchen, weil der Port erst nach dem USB-Gerät erscheint; nach dem
  Aufwachen des Mac neu verbinden. Belegtes Gerät (App des Herstellers läuft) erkennen und melden.
- Diagnose `openbuzz geraet` im Terminal: Eingaben ausgeben, LED-Zustände der Reihe nach zeigen.
- **Am Gerät prüfen:** Test T (Berühren: Latenz, Gehäuse, Antippen), Doppeldruck-Fenster, Neuzentrieren
  des Rads (siehe Entscheidungen, „offen“), beide eigenen Buzzer.

### 3. Buzzer und Fenster zusammen

- Berühren zeigt das Fenster ohne Fokus, Loslassen blendet es nach den Regeln oben wieder aus.
- Drehen bewegt die Auswahl im Fenster mit; kurzes Drücken bucht die Auswahl.
- LEDs in der Farbe des Auftrags: die acht Farben der Palette von Soll einmal am Gerät abgleichen und
  als feste Tabelle ablegen (eine LED zeigt Farben anders als ein Bildschirm); ohne Farbe die
  Grundfarbe.
- Einstellung „Drehrichtung umkehren“.

### 4. Ausliefern (Mac)

- `.app` und `.dmg` für Apple Silicon und Intel, signiert und notarisiert mit dem vorhandenen
  Apple-Developer-Konto (Zertifikat und Zugang als Secrets in der CI).
- Autostart beim Anmelden (abschaltbar), ohne Symbol im Dock.
- Releases über GitHub Actions mit Prüfsummen; Aktualisierung zunächst von Hand (neue Version laden).

### 5. Doku und Verweis in Soll

- Doku-Seite: Installation, Zugang in Soll anlegen, Bedienung, LED-Bedeutung, Fehler.
- Repository öffentlich machen (wenn wir zufrieden sind), dann Pull Request an Soll: Verweis in
  `docs/api.md` (zugesagt in #154).

## Zweite Stufe: Linux

- CI zusätzlich auf `ubuntu-latest` (`libasound2-dev`, WebKitGTK, AppIndicator).
- ALSA-Rechte (Gruppe `audio`), Secret Service statt Schlüsselbund, Tray über AppIndicator.
- `.deb` und AppImage, Autostart über `~/.config/autostart`.
- Prüfen: Fenster ohne Fokus anzeigen geht nicht unter jedem Fenstermanager; dort genügt Anzeigen mit
  Fokus.

## Später, nicht in der ersten Stufe

- Bei Bildschirmsperre oder längerer Abwesenheit nachfragen, ob die Zeit bleibt (die App des
  Herstellers hat das).
- Letzten Wechsel rückgängig machen.
- Notiz zum laufenden Auftrag.
- Automatische Aktualisierung.

## Entschieden am 2026-12-04

- „Eingestempelt“: mittlere LED, 60 %.
- Stempeln am Gerät: ja, mit langem Drücken.
- Sensor (CC 81): Berühren zeigt das Fenster; er reagiert erst bei Berührung, nicht bei Annäherung.
- Fehler: erst einmal ein Blinkmuster für alle.
- Signierung unter macOS: Apple-Developer-Konto ist vorhanden, also signieren und notarisieren.
- Repository: privat, öffentlich erst, wenn wir zufrieden sind (Voraussetzung für den Verweis in Soll).
- Lizenz: MIT.
- Pause: am Gerät per Doppeldruck und im Menü, beides.
- Mac zuerst; das Programm ist auch ohne Buzzer voll bedienbar.
- Gehen hält eine laufende Stoppuhr mit an (Soll koppelt beides nicht), am Buzzer, im Fenster und im Menü.
- Pause beginnen hält eine laufende Stoppuhr mit an, wie Gehen (2026-12-05).
- Nach der Pause läuft kein Auftrag von selbst weiter: man startet ihn aktiv neu (2026-12-05).
- Einen Auftrag starten stempelt vorher ein (Kommen) bzw. beendet die Pause: Projektzeit ohne
  Arbeitszeit widerspricht sich (2026-12-05). Wer in Soll keine Arbeitszeit erfasst, startet nur die
  Stoppuhr.

## Offene Fragen

1. **Fenster ohne Fokus:** ob Tauri das Fenster beim Berühren zeigen kann, ohne der aktiven App den
   Fokus zu nehmen (sonst ein Plugin für ein „Panel“ unter macOS). Klären in Schritt 3.
