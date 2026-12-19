//! The knob: find it by name, turn its messages into gestures, write the LEDs, follow plugging
//! (docs/plan.md, step 2; protocol in docs/entscheidungen.md, "Gerät").

use crate::led::{self, Bild};
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NAME: &str = "timeBuzzer";
const STATUS: u8 = 0xBB; // control change, channel 12
const RAD: u8 = 80;
const BERUEHRUNG: u8 = 81;
const TASTER: u8 = 82;
const LED_ERSTER: u8 = 70;

/// The device drops commands sent closer together.
const ABSTAND: Duration = Duration::from_millis(5);
const SUCHEN: Duration = Duration::from_secs(2);
/// The device plays its own start animation first.
const ANLAUF: Duration = Duration::from_secs(2);
/// A longer gap in the loop means the Mac slept: connect again.
const SCHLAF: Duration = Duration::from_secs(10);
/// The pulse changes in steps of this, so the queue keeps up.
const BILDTAKT: u64 = 50;
/// Without a knob (or while the Mac sleeps) the loop wakes this often instead of every `ABSTAND`.
const LEERLAUF: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Geste {
    /// Detents, positive to the right.
    Drehen(i32),
    Kurz,
    Lang,
    Doppel,
    Beruehrt,
    Losgelassen,
}

/// The timings of the gestures (settings; defaults in `einstellungen::Buzzer`).
#[derive(Debug, Clone, Copy)]
pub struct Zeiten {
    pub lang: Duration,
    /// From releasing the first press to the second; measured at the device: ~140 ms gap.
    pub doppel: Duration,
}

impl Default for Zeiten {
    fn default() -> Self {
        Self {
            lang: Duration::from_millis(1000),
            doppel: Duration::from_millis(300),
        }
    }
}

/// Messages → gestures. A value seen first after connecting only sets the baseline: a touch or a
/// press already held then does not count.
#[derive(Debug, Default)]
pub struct Gesten {
    pub zeiten: Zeiten,
    rad: Option<u8>,
    beruehrt: Option<bool>,
    gedrueckt: Option<bool>,
    /// Pressed since, while the press may still become short or long.
    druck: Option<Instant>,
    lang_gemeldet: bool,
    /// Released a short press at; a second press within `zeiten.doppel` makes it a double press.
    kurz_offen: Option<Instant>,
}

impl Gesten {
    /// After the program set the wheel to `wert`: the first detent then counts too.
    pub fn mit_rad(wert: u8) -> Self {
        Self {
            rad: Some(wert),
            ..Self::default()
        }
    }

    pub fn nachricht(&mut self, cc: u8, wert: u8, t: Instant) -> Vec<Geste> {
        let mut g = self.zeit(t);
        match cc {
            RAD => {
                if let Some(alt) = self.rad {
                    // every detent counts, also across 127 → 0
                    let d = (wert as i32 - alt as i32 + 64).rem_euclid(128) - 64;
                    if d != 0 {
                        g.push(Geste::Drehen(d));
                    }
                }
                self.rad = Some(wert);
            }
            BERUEHRUNG => {
                let jetzt = wert < 64; // 0 = touched
                if self.beruehrt.is_some_and(|alt| alt != jetzt) {
                    g.push(if jetzt {
                        Geste::Beruehrt
                    } else {
                        Geste::Losgelassen
                    });
                }
                self.beruehrt = Some(jetzt);
            }
            TASTER => {
                let jetzt = wert >= 64;
                if self.gedrueckt.is_some_and(|alt| alt != jetzt) {
                    if jetzt {
                        if self.kurz_offen.take().is_some() {
                            g.push(Geste::Doppel);
                        } else {
                            self.druck = Some(t);
                            self.lang_gemeldet = false;
                        }
                    } else if self.druck.take().is_some() && !self.lang_gemeldet {
                        self.kurz_offen = Some(t);
                    }
                }
                self.gedrueckt = Some(jetzt);
            }
            _ => {}
        }
        g
    }

    /// Gestures that are due by time: long while still held, short once no second press came.
    pub fn zeit(&mut self, t: Instant) -> Vec<Geste> {
        let mut g = Vec::new();
        if let Some(seit) = self.druck
            && !self.lang_gemeldet
            && t - seit >= self.zeiten.lang
        {
            self.lang_gemeldet = true;
            g.push(Geste::Lang);
        }
        let doppel = self.zeiten.doppel;
        if self.kurz_offen.is_some_and(|los| t - los > doppel) {
            self.kurz_offen = None;
            g.push(Geste::Kurz);
        }
        g
    }
}

/// Sends the LED values: only changed channels, at least `ABSTAND` apart. It holds the wanted
/// state, not a backlog, so it never falls behind.
#[derive(Debug, Default)]
pub struct Leds {
    gesendet: [Option<u8>; 9],
    zuletzt: Option<Instant>,
    /// Where the next search starts, so a busy channel does not starve the others.
    weiter: usize,
}

impl Leds {
    /// The next (CC, value) to send now, if any.
    pub fn naechster(&mut self, soll: &[u8; 9], t: Instant) -> Option<(u8, u8)> {
        if self.zuletzt.is_some_and(|z| t - z < ABSTAND) {
            return None;
        }
        let i = (0..9)
            .map(|k| (self.weiter + k) % 9)
            .find(|&i| self.gesendet[i] != Some(soll[i]))?;
        self.gesendet[i] = Some(soll[i]);
        self.zuletzt = Some(t);
        self.weiter = (i + 1) % 9;
        Some((LED_ERSTER + i as u8, soll[i]))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meldung {
    Geste(Geste),
    Verbunden,
    Getrennt,
    /// Found but could not be opened, e.g. the manufacturer's app holds it.
    Belegt(String),
}

struct Verbindung {
    _ein: MidiInputConnection<()>,
    aus: MidiOutputConnection,
}

fn vorhanden() -> bool {
    MidiInput::new("openbuzz").is_ok_and(|m| {
        m.ports()
            .iter()
            .any(|p| m.port_name(p).is_ok_and(|n| n == NAME))
    })
}

/// `None`: no knob; `Err`: there, but not to open.
fn verbinden(tx: std::sync::mpsc::Sender<(u8, u8, Instant)>) -> Option<Result<Verbindung, String>> {
    let ein = MidiInput::new("openbuzz").ok()?;
    let aus = MidiOutput::new("openbuzz").ok()?;
    let ein_port = ein
        .ports()
        .into_iter()
        .find(|p| ein.port_name(p).is_ok_and(|n| n == NAME))?;
    let aus_port = aus
        .ports()
        .into_iter()
        .find(|p| aus.port_name(p).is_ok_and(|n| n == NAME))?;
    let ein = ein.connect(
        &ein_port,
        "openbuzz-ein",
        move |_, m, _| {
            if let [STATUS, cc, wert] = *m {
                let _ = tx.send((cc, wert, Instant::now()));
            }
        },
        (),
    );
    let aus = aus.connect(&aus_port, "openbuzz-aus");
    Some(match (ein, aus) {
        (Ok(ein), Ok(aus)) => Ok(Verbindung { _ein: ein, aus }),
        (Err(e), _) => Err(e.to_string()),
        (_, Err(e)) => Err(e.to_string()),
    })
}

/// Turns all LEDs off, `ABSTAND` apart.
fn ausschalten(v: &mut Verbindung) {
    for i in 0..9 {
        let _ = v.aus.send(&[STATUS, LED_ERSTER + i, 0]);
        std::thread::sleep(ABSTAND);
    }
}

/// Runs until `ende` is set, then turns the LEDs off. `bild` is what the LEDs should show; while
/// `schlaf` is set (the Mac goes to sleep) the LEDs are off and the knob is let go.
pub fn laufen(
    bild: Arc<Mutex<Bild>>,
    ende: Arc<AtomicBool>,
    schlaf: Arc<AtomicBool>,
    zeiten: impl Fn() -> Zeiten,
    melden: impl Fn(Meldung),
) {
    let (tx, rx) = channel();
    let start = Instant::now();
    let mut verbindung: Option<Verbindung> = None;
    let mut gesten = Gesten::default();
    let mut leds = Leds::default();
    let mut bereit = start;
    let mut gesucht: Option<Instant> = None;
    let mut belegt: Option<String> = None;
    let mut runde = Instant::now();
    loop {
        let jetzt = Instant::now();
        gesten.zeiten = zeiten();
        if ende.load(Ordering::Relaxed) {
            if let Some(v) = &mut verbindung {
                ausschalten(v);
            }
            return;
        }
        if schlaf.load(Ordering::Relaxed) {
            if let Some(mut v) = verbindung.take() {
                ausschalten(&mut v);
                melden(Meldung::Getrennt);
            }
            gesucht = None;
            runde = jetzt;
            std::thread::sleep(LEERLAUF);
            continue;
        }
        // a missed sleep notification: connect again after a gap
        if jetzt - runde > SCHLAF && verbindung.take().is_some() {
            melden(Meldung::Getrennt);
            gesucht = None;
        }
        runde = jetzt;

        if gesucht.is_none_or(|g| jetzt - g >= SUCHEN) {
            gesucht = Some(jetzt);
            if verbindung.is_some() && !vorhanden() {
                verbindung = None;
                melden(Meldung::Getrennt);
            }
            if verbindung.is_none() {
                match verbinden(tx.clone()) {
                    Some(Ok(mut v)) => {
                        // the device takes this (checked 2026-12-05): a known baseline, so the
                        // first detent is not lost
                        let _ = v.aus.send(&[STATUS, RAD, 64]);
                        verbindung = Some(v);
                        belegt = None;
                        gesten = Gesten::mit_rad(64);
                        gesten.zeiten = zeiten();
                        leds = Leds::default();
                        bereit = jetzt + ANLAUF;
                        melden(Meldung::Verbunden);
                    }
                    Some(Err(f)) if belegt.as_ref() != Some(&f) => {
                        belegt = Some(f.clone());
                        melden(Meldung::Belegt(f));
                    }
                    Some(Err(_)) => {}
                    None => belegt = None,
                }
            }
        }

        let warten = if verbindung.is_some() {
            ABSTAND
        } else {
            LEERLAUF
        };
        match rx.recv_timeout(warten) {
            Ok((cc, wert, t)) if verbindung.is_some() => {
                for g in gesten.nachricht(cc, wert, t) {
                    melden(Meldung::Geste(g));
                }
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for g in gesten.zeit(Instant::now()) {
            melden(Meldung::Geste(g));
        }

        if let Some(v) = &mut verbindung
            && jetzt >= bereit
        {
            let ms = (jetzt - start).as_millis() as u64 / BILDTAKT * BILDTAKT;
            let soll = led::werte(*bild.lock().unwrap(), led::GRUNDFARBE, ms);
            if let Some((cc, wert)) = leds.naechster(&soll, jetzt) {
                let _ = v.aus.send(&[STATUS, cc, wert]);
            }
        }
    }
}

/// `openbuzz geraet`: prints what the knob does and shows the LED states one after another.
pub fn diagnose() {
    let bilder = [
        ("aus", Bild::Aus),
        ("eingestempelt", Bild::Eingestempelt),
        ("Pause", Bild::Pause),
        ("Stoppuhr, Grundfarbe", Bild::Laeuft(led::GRUNDFARBE)),
        (
            "Stoppuhr, Blau #3b82f6",
            Bild::Laeuft(led::farbe("#3b82f6").unwrap_or_default()),
        ),
        ("Fehler", Bild::Fehler),
    ];
    let bild = Arc::new(Mutex::new(Bild::Aus));
    let ende = Arc::new(AtomicBool::new(false));
    let verbunden = Arc::new(AtomicBool::new(false));
    let (b, e, v) = (bild.clone(), ende.clone(), verbunden.clone());
    let geraet = std::thread::spawn(move || {
        laufen(b, e, Arc::default(), Zeiten::default, |m| {
            v.store(
                m == Meldung::Verbunden || v.load(Ordering::Relaxed),
                Ordering::Relaxed,
            );
            println!("{m:?}")
        })
    });
    println!("Bewegen, drücken, berühren; LED-Zustände wechseln alle 6 s.");
    for (name, b) in bilder {
        println!("LEDs: {name}");
        *bild.lock().unwrap() = b;
        std::thread::sleep(Duration::from_secs(6));
        if !verbunden.load(Ordering::Relaxed) {
            println!("Kein Buzzer gefunden (USB-Kabel? App des Herstellers?)");
        }
    }
    ende.store(true, Ordering::Relaxed);
    let _ = geraet.join();
    println!("Ende, LEDs aus.");
}

/// `openbuzz farben [name …]`: the colours of Soll's palette on the LEDs, to compare with the
/// screen; all eight, or the ones named.
pub fn farben(namen: &[String]) {
    // packages/arbeitszeit/src/projektzeit/farben.ts in Soll
    let palette = [
        ("blau", "#3b82f6"),
        ("tuerkis", "#0d9488"),
        ("gruen", "#5d960b"),
        ("indigo", "#6366f1"),
        ("violett", "#8b5cf6"),
        ("pink", "#db2777"),
        ("orange", "#ea580c"),
        ("grau", "#78716c"),
    ];
    let bild = Arc::new(Mutex::new(Bild::Aus));
    let ende = Arc::new(AtomicBool::new(false));
    let (b, e) = (bild.clone(), ende.clone());
    let geraet = std::thread::spawn(move || {
        laufen(b, e, Arc::default(), Zeiten::default, |m| println!("{m:?}"))
    });
    std::thread::sleep(ANLAUF);
    for (name, hex) in palette
        .into_iter()
        .filter(|(n, _)| namen.is_empty() || namen.iter().any(|w| w == n))
    {
        let c = led::farbe(hex).unwrap_or_default();
        println!("{name} {hex} → {c:?}");
        *bild.lock().unwrap() = Bild::Laeuft(c);
        std::thread::sleep(Duration::from_secs(6));
    }
    ende.store(true, Ordering::Relaxed);
    let _ = geraet.join();
    println!("Ende, LEDs aus.");
}

/// Sets `schlaf` while the Mac sleeps, from NSWorkspace's notifications. Call on the main thread,
/// whose run loop delivers them.
#[cfg(target_os = "macos")]
pub fn schlaf_beobachten(schlaf: Arc<AtomicBool>) {
    use block2::RcBlock;
    use objc2_app_kit::{
        NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
    };
    use objc2_foundation::NSNotification;
    use std::ptr::NonNull;

    let mitte = NSWorkspace::sharedWorkspace().notificationCenter();
    for (name, wert) in unsafe {
        [
            (NSWorkspaceWillSleepNotification, true),
            (NSWorkspaceDidWakeNotification, false),
        ]
    } {
        let s = schlaf.clone();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            s.store(wert, Ordering::Relaxed);
            if wert {
                // the Mac sleeps once this returns: give the device thread time for the nine
                // commands (9 × 5 ms)
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let beobachter = unsafe {
            mitte.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        };
        // observe for the program's whole life
        std::mem::forget(beobachter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn drehen_zaehlt_jede_rastung() {
        let t = Instant::now();
        let mut g = Gesten::default();
        assert_eq!(g.nachricht(RAD, 64, t), vec![]); // baseline after connecting
        assert_eq!(g.nachricht(RAD, 65, t), vec![Geste::Drehen(1)]);
        assert_eq!(g.nachricht(RAD, 63, t), vec![Geste::Drehen(-2)]);
        g.nachricht(RAD, 126, t);
        assert_eq!(g.nachricht(RAD, 1, t), vec![Geste::Drehen(3)]); // 126 → 127 → 0 → 1
        assert_eq!(g.nachricht(RAD, 127, t), vec![Geste::Drehen(-2)]);
    }

    #[test]
    fn erste_rastung_nach_dem_setzen() {
        let mut g = Gesten::mit_rad(64);
        assert_eq!(g.nachricht(RAD, 65, Instant::now()), vec![Geste::Drehen(1)]);
    }

    #[test]
    fn beruehren_nur_bei_wechsel() {
        let t = Instant::now();
        let mut g = Gesten::default();
        assert_eq!(g.nachricht(BERUEHRUNG, 0, t), vec![]); // already touched when connecting
        assert_eq!(g.nachricht(BERUEHRUNG, 0, t), vec![]); // repeated every second
        assert_eq!(g.nachricht(BERUEHRUNG, 127, t), vec![Geste::Losgelassen]);
        assert_eq!(g.nachricht(BERUEHRUNG, 127, t), vec![]);
        assert_eq!(g.nachricht(BERUEHRUNG, 0, t), vec![Geste::Beruehrt]);
    }

    #[test]
    fn kurz_erst_nach_dem_fenster() {
        let t = Instant::now();
        let mut g = Gesten::default();
        g.nachricht(TASTER, 0, t);
        assert_eq!(g.nachricht(TASTER, 127, ms(t, 100)), vec![]);
        assert_eq!(g.nachricht(TASTER, 0, ms(t, 280)), vec![]);
        assert_eq!(g.nachricht(TASTER, 0, ms(t, 500)), vec![]); // repeat, no change
        assert_eq!(g.zeit(ms(t, 581)), vec![Geste::Kurz]);
        assert_eq!(g.zeit(ms(t, 2000)), vec![]);
    }

    #[test]
    fn doppeldruck_wie_gemessen() {
        let t = Instant::now();
        let mut g = Gesten::default();
        g.nachricht(TASTER, 0, t);
        g.nachricht(TASTER, 127, ms(t, 1000));
        g.nachricht(TASTER, 0, ms(t, 1160));
        assert_eq!(g.nachricht(TASTER, 127, ms(t, 1300)), vec![Geste::Doppel]);
        assert_eq!(g.nachricht(TASTER, 0, ms(t, 1430)), vec![]);
        assert_eq!(g.zeit(ms(t, 3000)), vec![]);
    }

    #[test]
    fn lang_noch_waehrend_des_drueckens() {
        let t = Instant::now();
        let mut g = Gesten::default();
        g.nachricht(TASTER, 0, t);
        g.nachricht(TASTER, 127, ms(t, 0));
        assert_eq!(g.zeit(ms(t, 999)), vec![]);
        assert_eq!(g.zeit(ms(t, 1000)), vec![Geste::Lang]);
        assert_eq!(g.zeit(ms(t, 2000)), vec![]);
        assert_eq!(g.nachricht(TASTER, 0, ms(t, 2600)), vec![]);
        assert_eq!(g.zeit(ms(t, 4000)), vec![]);
    }

    #[test]
    fn druck_beim_verbinden_zaehlt_nicht() {
        let t = Instant::now();
        let mut g = Gesten::default();
        g.nachricht(TASTER, 127, t);
        assert_eq!(g.nachricht(TASTER, 0, ms(t, 1500)), vec![]);
        assert_eq!(g.zeit(ms(t, 3000)), vec![]);
    }

    #[test]
    fn leds_nur_aenderungen_mit_abstand() {
        let t = Instant::now();
        let mut l = Leds::default();
        let mut soll = [0; 9];
        soll[3] = 76;
        // first all nine once (the device state is unknown after connecting)
        let mut gesendet = Vec::new();
        for i in 0..20 {
            if let Some(c) = l.naechster(&soll, ms(t, i * 5)) {
                gesendet.push(c);
            }
        }
        assert_eq!(gesendet.len(), 9);
        assert!(gesendet.contains(&(73, 76)));
        assert_eq!(l.naechster(&soll, ms(t, 200)), None);
        soll[0] = 10;
        assert_eq!(l.naechster(&soll, ms(t, 202)), Some((70, 10)));
        // too soon after the last command
        soll[1] = 5;
        assert_eq!(l.naechster(&soll, ms(t, 204)), None);
        assert_eq!(l.naechster(&soll, ms(t, 207)), Some((71, 5)));
    }

    #[test]
    fn leds_reihum() {
        let t = Instant::now();
        let mut l = Leds::default();
        for i in 0..9 {
            l.naechster(&[0; 9], ms(t, i * 5));
        }
        // channels 0 and 8 keep changing: both get their turn
        let mut n = 100;
        let mut kanaele = Vec::new();
        for i in 0..4u8 {
            let soll = [i + 1, 0, 0, 0, 0, 0, 0, 0, i + 1];
            for _ in 0..2 {
                n += 5;
                if let Some((cc, _)) = l.naechster(&soll, ms(t, n)) {
                    kanaele.push(cc);
                }
            }
        }
        assert!(kanaele.contains(&70) && kanaele.contains(&78));
    }
}
