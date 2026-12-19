//! The settings file (server, the activity chosen per order) and the token in the keychain.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

const DIENST: &str = "openbuzz";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Einstellungen {
    #[serde(default)]
    pub server: String,
    /// projektId → taetigkeitId, see `Zustand::gemerkt`.
    #[serde(default)]
    pub taetigkeiten: HashMap<String, String>,
    #[serde(default)]
    pub buzzer: Buzzer,
    /// Opens and closes the window from anywhere, e.g. "Ctrl+Alt+B"; empty for none.
    #[serde(default = "kuerzel_standard")]
    pub kuerzel: String,
}

impl Default for Einstellungen {
    fn default() -> Self {
        Self {
            server: String::new(),
            taetigkeiten: HashMap::new(),
            buzzer: Buzzer::default(),
            kuerzel: kuerzel_standard(),
        }
    }
}

pub fn kuerzel_standard() -> String {
    "Ctrl+Alt+B".into()
}

/// The knob's timings and turning direction, changeable in the window; defaults as measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Buzzer {
    /// How long the window stays after letting go, without a booking.
    pub nachlauf_ms: u64,
    /// A press becomes long after this.
    pub lang_ms: u64,
    /// Longest gap between the two presses of a double press.
    pub doppel_ms: u64,
    pub drehrichtung_umkehren: bool,
}

impl Default for Buzzer {
    fn default() -> Self {
        Self {
            nachlauf_ms: 2000,
            lang_ms: 1000,
            doppel_ms: 300,
            drehrichtung_umkehren: false,
        }
    }
}

impl Buzzer {
    /// Values from the window, kept within what still works at the knob.
    pub fn begrenzt(self) -> Self {
        Self {
            nachlauf_ms: self.nachlauf_ms.clamp(500, 10_000),
            lang_ms: self.lang_ms.clamp(500, 3000),
            doppel_ms: self.doppel_ms.clamp(150, 800),
            ..self
        }
    }
}

/// A missing or unreadable file gives the defaults: the window then asks to set up again.
pub fn laden(pfad: &Path) -> Einstellungen {
    std::fs::read(pfad)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn speichern(pfad: &Path, e: &Einstellungen) -> std::io::Result<()> {
    if let Some(ordner) = pfad.parent() {
        std::fs::create_dir_all(ordner)?;
    }
    // write beside and rename, so a crash never leaves half a file
    let neu = pfad.with_extension("neu");
    std::fs::write(&neu, serde_json::to_vec_pretty(e)?)?;
    std::fs::rename(neu, pfad)
}

/// The token of a server, from the keychain (never from a file).
pub fn token_lesen(server: &str) -> Option<String> {
    keyring::Entry::new(DIENST, server)
        .ok()?
        .get_password()
        .ok()
}

pub fn token_speichern(server: &str, token: &str) -> Result<(), String> {
    keyring::Entry::new(DIENST, server)
        .and_then(|e| e.set_password(token))
        .map_err(|e| format!("Schlüsselbund: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speichert_und_laedt() {
        let ordner = std::env::temp_dir().join(format!("openbuzz-test-{}", std::process::id()));
        let pfad = ordner.join("einstellungen.json");
        assert_eq!(laden(&pfad), Einstellungen::default());
        let e = Einstellungen {
            server: "http://127.0.0.1:18300".into(),
            taetigkeiten: [("p1".to_string(), "t1".to_string())].into(),
            buzzer: Buzzer {
                drehrichtung_umkehren: true,
                ..Buzzer::default()
            },
            kuerzel: kuerzel_standard(),
        };
        speichern(&pfad, &e).unwrap();
        assert_eq!(laden(&pfad), e);
        std::fs::write(&pfad, "kaputt").unwrap();
        assert_eq!(laden(&pfad), Einstellungen::default());
        std::fs::remove_dir_all(ordner).unwrap();
    }

    #[test]
    fn buzzer_standard_und_grenzen() {
        // an older file without the knob's settings gets the defaults
        let e: Einstellungen = serde_json::from_str(r#"{"server":"x"}"#).unwrap();
        assert_eq!(e.buzzer, Buzzer::default());
        assert_eq!(e.kuerzel, "Ctrl+Alt+B");
        let b = Buzzer {
            nachlauf_ms: 0,
            lang_ms: 99_999,
            doppel_ms: 300,
            drehrichtung_umkehren: false,
        }
        .begrenzt();
        assert_eq!((b.nachlauf_ms, b.lang_ms, b.doppel_ms), (500, 3000, 300));
    }
}
