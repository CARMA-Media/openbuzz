# Entscheidungen

Stand 2026-12-04. Geprüft gegen Soll `a1d446c` (`origin/main`).

## Rahmen

| Entscheidung | Grund | Quelle |
|---|---|---|
| Eigenes Repository, nicht im Monorepo von Soll | MIDI, Tray, Signierung und Autostart sollen nicht an den Releases von Soll hängen; Soll bleibt unverändert | Maintainer in [Speicherstadt/soll#154](https://github.com/Speicherstadt/soll/issues/154) |
| Nur die öffentliche API von Soll, keine Änderung an Soll nötig | Stoppuhr und Stempeln reichen; Soll verlinkt das Programm später in `docs/api.md` als Beispiel | #154 |
| Installiertes Programm statt Web MIDI in der App | läuft ohne offenen Browser-Tab; Web MIDI fehlt zudem in Safari | #154 (verworfen: Web MIDI) |
| Kein Sync mit der Cloud des Herstellers | dessen API gehört zum Bezahltarif und kennt keinen laufenden Timer | #154 |
| macOS und Linux; Windows nicht geliefert, aber nicht verbaut | Linux ist im eigenen Betrieb Pflicht; die gewählten Crates laufen auch unter Windows | #154 |
| Rust mit `midir` (CoreMIDI, ALSA), `keyring`, `ureq`; Fenster und Menüleiste mit Tauri 2 | ein Code für beide Systeme ohne eigene native Bindungen. Tauri statt `tray-icon` allein, weil das Programm ein richtiges Fenster braucht, damit es auch ohne Buzzer bedienbar ist; Signierung, Autostart und Tastenkürzel bringt Tauri mit | #154, Maintainer: „Rust mit `midir` passt“; Fenster: Wunsch vom 2026-12-04 |
| Mac zuerst, Linux als zweite Stufe | im eigenen Betrieb wird zuerst am Mac gebucht | Entscheidung vom 2026-12-04 |
| Farbe je Auftrag aus `GET /api/v1/projektzeit/projekte` (`farbe`, `farbwert`), Palette mit acht Farben | Soll #156 ist gemergt (`b45575a`) | [Speicherstadt/soll#156](https://github.com/Speicherstadt/soll/issues/156) |
| Name ohne „timeBuzzer“, ohne Logo; Marke nur beschreibend („kompatibel mit timeBuzzer“) | Wunsch des Maintainers, wie bei buzzctl | #154 |
| Tätigkeit beim Start: die zuletzt gebuchte des Auftrags aus `zuletzt` | Soll bekommt keine Standard-Tätigkeit je Auftrag und Person | #154 |
| Token im Schlüsselbund (macOS) bzw. Secret Service (Linux), nie in einer Datei | ein `soll_…`-Token trägt die Rechte der Person | `docs/api.md` in Soll |

## Soll-API, die das Programm nutzt

Alle Aufrufe mit `Authorization: Bearer soll_…` (persönlicher Zugang, angelegt unter
**Einstellungen → Zugänge zur API**), höchstens 120 Aufrufe je Minute.

| Zweck | Aufruf |
|---|---|
| Stoppuhr lesen, inkl. `zuletzt` (letzte sechs Paare Auftrag/Tätigkeit) | `GET /api/v1/projektzeit/stoppuhr` |
| Starten oder Wechseln (eine Transaktion, ohne Lücke) | `POST /api/v1/projektzeit/stoppuhr/start` `{projektId, taetigkeitId, notiz?}` |
| Anhalten | `POST /api/v1/projektzeit/stoppuhr/stopp` |
| Aufträge (mit `farbe`, `farbwert`) und Tätigkeiten zur Auswahl | `GET /api/v1/projektzeit/projekte`, `GET /api/v1/projektzeit/taetigkeiten` |
| Stempelzustand (`aus`, `arbeit`, `pause`) für die LEDs | `GET /api/v1/arbeitszeit/tag` → `stand.zustand` |
| Stempeln (langes Drücken, siehe Plan) | `POST /api/v1/arbeitszeit/stempelungen` `{art: kommen \| gehen \| pause_beginn \| pause_ende}` |

Die Stoppuhr hängt in Soll nicht an der Stempelung: Sie läuft auch ohne Kommen, und eine Pause hält
sie nicht an. Soll zeigt nur einen Hinweis, wenn die Projektzeit die Arbeitszeit übersteigt. Je
Person läuft höchstens eine Stoppuhr; ein Wechsel in der App muss deshalb nach wenigen Sekunden am
Gerät stehen (Abfrage alle paar Sekunden, weit unter 120 je Minute).

## Gerät

Der Hersteller veröffentlicht das Protokoll nicht. Nach [buzzctl](https://github.com/a-und-b/buzzctl)
(MIT) und am 2026-12-04 an zwei eigenen Geräten geprüft:

- USB-MIDI-Klassengerät ohne Treiber, Name „timeBuzzer“. Unsere beiden: USB `04D8:F300`, bcdDevice
  1.00, ohne Seriennummer; buzzctl nennt `16D0:1170`. **Erkennen am Namen, nicht an der Kennung.**
- Control Change auf Kanal 12 (Statusbyte `0xBB`).
- Eingänge: CC 80 Drehrad (Wert steigt nach rechts), CC 81 Berührung (0 = berührt; trotz des Namens
  „Annäherung“ in buzzctl und der App des Herstellers löste an unseren Geräten eine Hand 1–50 cm darüber nichts aus), CC 82 Taster (127 gedrückt,
  0 losgelassen). CC 81 und CC 82 wiederholen ihren Wert etwa jede Sekunde: nur Änderungen zählen.
- CC 80 lässt sich schreiben: nach CC 80 = 64 zählt das Rad von 64 weiter (2026-12-05 geprüft).
  openbuzz setzt es beim Verbinden, sonst wäre der Ausgangswert unbekannt und die erste Rastung
  verloren. Den Überlauf 127 → 0 rechnet openbuzz selbst; neu setzen ist dafür nicht nötig.
- LEDs: drei RGB-LEDs, je Kanal Werte 0–127. CC 70–72 = LED bei 8 Uhr (R, G, B), CC 73–75 = 6 Uhr
  (Mitte unten), CC 76–78 = 4 Uhr.
- **Zwischen zwei Befehlen ~5 ms Abstand**, sonst verwirft das Gerät welche (Weiß kam als Rot an, ein
  Rot blieb nach „aus“ stehen). Nur geänderte Werte senden.
- Die App des Herstellers belegt das Gerät, solange sie läuft: openbuzz muss das erkennen und melden.

## LEDs

Grundregel: **eine LED = Arbeitszeit, alle LEDs = Projektzeit.** Blinken bleibt für Fehler frei.

| Zustand | LEDs | Wert (R, G, B auf 0–127) |
|---|---|---|
| Ausgestempelt, keine Stoppuhr | aus | – |
| Eingestempelt, keine Stoppuhr | nur die mittlere (6 Uhr), Grundfarbe ruhig | 60 % (76, 0, 15) |
| Pause | nur die mittlere, sattes Königsblau, ruhig | (10, 25, 127) |
| Stoppuhr läuft | alle drei, Farbe des Auftrags (ohne Farbe: Grundfarbe), Sinus-Puls 60–95 %, 4 s je Durchgang | (76, 0, 15) ↔ (121, 0, 24) bei Grundfarbe |
| Fehler (kein Netz, Token abgelaufen, Gerät belegt) | Blinken, ein Muster für alle Fehler; Grund steht im Tray | – |

Grundfarbe ist einstellbar; Standard ist die Firmenfarbe `#9a001e`, auf volle Helligkeit
gestreckt (127, 0, 25).

Am Gerät gemessen:

- Unter ~15 % Helligkeit im Alltag nicht sichtbar.
- Puls: 2 s je Durchgang zu hektisch, 5 s zu träge, 4 s passt. Untergrenze 35 % zu dunkel.
- Pause in Bernstein ist zu nah am Rot; Königsblau `#4169E1` (33, 52, 112) und das sattere
  (10, 25, 127) sind kaum zu unterscheiden, das sattere gewählt.
- Für den Puls in Projektfarbe gilt dieselbe Helligkeitskurve; Farben müssen auf volle Helligkeit
  gestreckt werden (größter Kanal = 127), sonst werden dunkle Projektfarben unsichtbar.
- Palette von Soll am Gerät abgeglichen (2026-12-05, `openbuzz farben`): blau, türkis, grün, pink und
  orange passen gestreckt. Indigo gestreckt (52, 54, 127) war kaum von blau zu trennen, jetzt
  (60, 0, 127); violett (100, 0, 127); grau gestreckt fast weiß, (50, 48, 45) zu dunkel, jetzt
  (85, 80, 72). Indigo bleibt die schwächste Farbe, erst einmal so gelassen.
