//! When the window shows and hides around the knob (docs/plan.md, "Bedienung" and step 3): touching
//! shows it without focus; letting go hides it again only if touching opened it and nothing but the
//! knob was used: at once after a booking at the knob, otherwise 2 s later.

use std::time::{Duration, Instant};

/// The sensor reports "let go" for ~90 ms while turning (measured 2026-12-05): wait this long.
const ENTPRELLEN: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aktion {
    /// Show without taking the focus from the active app.
    Zeigen,
    Verstecken,
}

#[derive(Debug)]
pub struct Fenster {
    /// How long the window stays after letting go without a booking (a setting).
    pub nachlauf: Duration,
    sichtbar: bool,
    /// Opened by touching and not used otherwise since: letting go may hide it.
    vom_buzzer: bool,
    gebucht: bool,
    los_seit: Option<Instant>,
}

impl Default for Fenster {
    fn default() -> Self {
        Self {
            nachlauf: Duration::from_secs(2),
            sichtbar: false,
            vom_buzzer: false,
            gebucht: false,
            los_seit: None,
        }
    }
}

impl Fenster {
    pub fn beruehrt(&mut self) -> Option<Aktion> {
        self.los_seit = None;
        if self.sichtbar {
            return None;
        }
        self.sichtbar = true;
        self.vom_buzzer = true;
        self.gebucht = false;
        Some(Aktion::Zeigen)
    }

    pub fn losgelassen(&mut self, t: Instant) {
        if self.vom_buzzer {
            self.los_seit = Some(t);
        }
    }

    /// A gesture at the knob; `bucht` when it sent a call to Soll.
    pub fn buzzer(&mut self, bucht: bool, t: Instant) {
        self.gebucht |= bucht;
        // turning or pressing after letting go starts the 2 s again
        if self.los_seit.is_some() {
            self.los_seit = Some(t);
        }
    }

    /// Opened by hand (menu, shortcut) or used with mouse or keyboard: it stays.
    pub fn von_hand(&mut self) {
        self.sichtbar = true;
        self.vom_buzzer = false;
        self.los_seit = None;
    }

    pub fn geschlossen(&mut self) {
        *self = Self {
            nachlauf: self.nachlauf,
            ..Self::default()
        };
    }

    /// Letting go started a countdown: `zeit` must be called until it ends.
    pub fn wartet(&self) -> bool {
        self.los_seit.is_some()
    }

    pub fn zeit(&mut self, t: Instant) -> Option<Aktion> {
        let los = self.los_seit?;
        let warten = if self.gebucht {
            ENTPRELLEN
        } else {
            self.nachlauf
        };
        if t - los < warten {
            return None;
        }
        self.geschlossen();
        Some(Aktion::Verstecken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t: Instant, n: u64) -> Instant {
        t + Duration::from_millis(n)
    }

    #[test]
    fn nach_buchung_beim_loslassen_weg() {
        let t = Instant::now();
        let mut f = Fenster::default();
        assert_eq!(f.beruehrt(), Some(Aktion::Zeigen));
        f.buzzer(false, ms(t, 100)); // turning
        f.buzzer(true, ms(t, 500)); // short press books
        f.losgelassen(ms(t, 1000));
        assert_eq!(f.zeit(ms(t, 1200)), None);
        assert_eq!(f.zeit(ms(t, 1300)), Some(Aktion::Verstecken));
        assert_eq!(f.zeit(ms(t, 5000)), None);
    }

    #[test]
    fn flackern_beim_drehen_zaehlt_nicht() {
        let t = Instant::now();
        let mut f = Fenster::default();
        f.beruehrt();
        f.buzzer(true, ms(t, 100));
        f.losgelassen(ms(t, 200));
        assert_eq!(f.beruehrt(), None); // back after 90 ms
        assert_eq!(f.zeit(ms(t, 2000)), None);
    }

    #[test]
    fn ohne_buchung_zwei_sekunden() {
        let t = Instant::now();
        let mut f = Fenster::default();
        f.beruehrt();
        f.losgelassen(t);
        assert_eq!(f.zeit(ms(t, 1999)), None);
        assert_eq!(f.zeit(ms(t, 2000)), Some(Aktion::Verstecken));
        // touching again shows it again
        assert_eq!(f.beruehrt(), Some(Aktion::Zeigen));
    }

    #[test]
    fn nachlauf_einstellbar() {
        let t = Instant::now();
        let mut f = Fenster {
            nachlauf: Duration::from_secs(5),
            ..Fenster::default()
        };
        f.beruehrt();
        f.losgelassen(t);
        assert_eq!(f.zeit(ms(t, 4999)), None);
        assert_eq!(f.zeit(ms(t, 5000)), Some(Aktion::Verstecken));
        assert_eq!(f.nachlauf, Duration::from_secs(5)); // kept after hiding
    }

    #[test]
    fn maus_oder_tastatur_pinnt() {
        let t = Instant::now();
        let mut f = Fenster::default();
        f.beruehrt();
        f.von_hand();
        f.buzzer(true, t);
        f.losgelassen(t);
        assert_eq!(f.zeit(ms(t, 10_000)), None);
        assert_eq!(f.beruehrt(), None); // already visible
    }

    #[test]
    fn von_hand_geoeffnet_bleibt() {
        let t = Instant::now();
        let mut f = Fenster::default();
        f.von_hand();
        assert_eq!(f.beruehrt(), None);
        f.losgelassen(t);
        assert_eq!(f.zeit(ms(t, 10_000)), None);
    }

    #[test]
    fn geschlossen_dann_wieder_vom_buzzer() {
        let t = Instant::now();
        let mut f = Fenster::default();
        f.von_hand();
        f.geschlossen();
        assert_eq!(f.beruehrt(), Some(Aktion::Zeigen));
        f.losgelassen(t);
        assert_eq!(f.zeit(ms(t, 3000)), Some(Aktion::Verstecken));
    }
}
