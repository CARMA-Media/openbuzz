//! What the three LEDs show, as nine channel values over time (docs/entscheidungen.md, "LEDs").
//! Channel i is CC 70 + i: LED at 8 o'clock (R, G, B), 6 o'clock (middle), 4 o'clock.

use std::f64::consts::TAU;

pub type Rgb = [u8; 3];

/// The company colour #9a001e stretched to full brightness.
pub const GRUNDFARBE: Rgb = [127, 0, 25];
const PAUSE: Rgb = [10, 25, 127];
const PULS_MS: f64 = 4000.0;
const BLINK_MS: u64 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bild {
    #[default]
    Aus,
    Eingestempelt,
    Pause,
    /// Stopwatch running, in the order's colour.
    Laeuft(Rgb),
    Fehler,
}

fn hell(c: Rgb, anteil: f64) -> Rgb {
    c.map(|k| (k as f64 * anteil).round() as u8)
}

/// The channel values at `ms` (any steady clock in milliseconds).
pub fn werte(bild: Bild, grund: Rgb, ms: u64) -> [u8; 9] {
    let mitte = |c: Rgb| [0, 0, 0, c[0], c[1], c[2], 0, 0, 0];
    let alle = |c: Rgb| [c[0], c[1], c[2], c[0], c[1], c[2], c[0], c[1], c[2]];
    match bild {
        Bild::Aus => [0; 9],
        Bild::Eingestempelt => mitte(hell(grund, 0.6)),
        Bild::Pause => mitte(PAUSE),
        // sine between 60 % and 95 %, starting at the bottom
        Bild::Laeuft(c) => {
            let phase = (ms as f64 % PULS_MS) / PULS_MS;
            alle(hell(c, 0.775 - 0.175 * (TAU * phase).cos()))
        }
        Bild::Fehler if (ms / BLINK_MS).is_multiple_of(2) => alle(hell(grund, 0.6)),
        Bild::Fehler => [0; 9],
    }
}

/// Colours of Soll's palette that the stretched value shows badly, matched at the device
/// (2026-12-05): indigo came out close to blue, violet unclear, grey as bright white.
const ABGEGLICHEN: [(&str, Rgb); 3] = [
    ("#6366f1", [60, 0, 127]),  // indigo
    ("#8b5cf6", [100, 0, 127]), // violett
    ("#78716c", [85, 80, 72]),  // grau: a LED has no grey, a dim warm white
];

/// A colour from Soll (`#rrggbb`): the matched value, else stretched so its largest channel is 127
/// (dark colours stay visible).
pub fn farbe(hex: &str) -> Option<Rgb> {
    if let Some((_, c)) = ABGEGLICHEN
        .iter()
        .find(|(h, _)| h.eq_ignore_ascii_case(hex))
    {
        return Some(*c);
    }
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let k = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    let c = [k(0)?, k(2)?, k(4)?];
    let max = *c.iter().max()?;
    if max == 0 {
        return None;
    }
    Some(c.map(|v| ((v as u32 * 127 + max as u32 / 2) / max as u32) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zustaende_wie_entschieden() {
        assert_eq!(werte(Bild::Aus, GRUNDFARBE, 0), [0; 9]);
        assert_eq!(
            werte(Bild::Eingestempelt, GRUNDFARBE, 0),
            [0, 0, 0, 76, 0, 15, 0, 0, 0]
        );
        assert_eq!(
            werte(Bild::Pause, GRUNDFARBE, 0),
            [0, 0, 0, 10, 25, 127, 0, 0, 0]
        );
        // pulse: 60 % at the start, 95 % after half a cycle
        assert_eq!(
            werte(Bild::Laeuft(GRUNDFARBE), GRUNDFARBE, 0)[..3],
            [76, 0, 15]
        );
        assert_eq!(
            werte(Bild::Laeuft(GRUNDFARBE), GRUNDFARBE, 2000)[..3],
            [121, 0, 24]
        );
        assert_eq!(werte(Bild::Fehler, GRUNDFARBE, 0)[0], 76);
        assert_eq!(werte(Bild::Fehler, GRUNDFARBE, 600), [0; 9]);
    }

    #[test]
    fn farbe_gestreckt() {
        assert_eq!(farbe("#9a001e"), Some(GRUNDFARBE));
        assert_eq!(farbe("#3b82f6"), Some([30, 67, 127]));
        assert_eq!(farbe("#6366F1"), Some([60, 0, 127]));
        assert_eq!(farbe("#000000"), None);
        assert_eq!(farbe("rot"), None);
        assert_eq!(farbe("#12345"), None);
    }
}
