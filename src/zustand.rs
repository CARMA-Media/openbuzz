//! The one state of the program (docs/plan.md, "Aufbau"): what Soll said, the list to choose from,
//! the selection, and the inputs from window, menu and (later) knob turned into calls to Soll.
//! Pure: no I/O, the caller runs the calls and feeds back what Soll says.

use crate::abfrage::Runde;
use crate::soll::{Arbeitstag, Buchung, Projekt, Stempel, Taetigkeit, Wahl, Zustand as Stempelung};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What Soll said last.
#[derive(Debug, Default, Clone)]
pub struct Daten {
    /// None when the person stamps no working time (403) or it was not read yet.
    pub arbeitstag: Option<Arbeitstag>,
    pub laufend: Option<Buchung>,
    pub zuletzt: Vec<Wahl>,
    pub projekte: Vec<Projekt>,
    pub taetigkeiten: Vec<Taetigkeit>,
}

/// One call to Soll; an input yields them in the order to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aufruf {
    Start(Wahl),
    Stopp,
    Stempeln(Stempel),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "art", rename_all = "camelCase")]
pub enum Eingabe {
    /// Arrow keys, later the knob.
    Bewegen {
        schritte: i32,
    },
    /// Enter, a click (with the line), later a short press: start, switch or stop.
    Waehlen {
        index: Option<usize>,
    },
    /// Escape: leave the activity list, else clear the filter.
    Zurueck,
    Filter {
        text: String,
    },
    /// One of `zuletzt`, from the menu.
    Letzte {
        index: usize,
    },
    KommenGehen,
    Pause,
    Anhalten,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ziel {
    Wahl(Wahl),
    /// An order without a known activity: choosing it opens its activities.
    Auftrag(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Zeile {
    pub titel: String,
    pub zusatz: String,
    pub farbe: Option<String>,
    pub laeuft: bool,
    #[serde(skip)]
    ziel: Ziel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Laufend {
    pub titel: String,
    pub zusatz: String,
    pub farbe: Option<String>,
    pub beginn: i64,
}

/// What the window draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ansicht {
    pub stempelung: Option<Stempelung>,
    pub seit: Option<i64>,
    pub laufend: Option<Laufend>,
    pub zeilen: Vec<Zeile>,
    pub auswahl: usize,
    pub filter: String,
    /// The order's name while its activities are listed.
    pub taetigkeit_fuer: Option<String>,
    pub beschaeftigt: bool,
    pub fehler: Option<String>,
}

#[derive(Debug, Default)]
pub struct Zustand {
    pub daten: Daten,
    /// The activity chosen last per order (projektId → taetigkeitId); the caller keeps it on disk.
    pub gemerkt: HashMap<String, String>,
    auswahl: usize,
    filter: String,
    taetigkeit_fuer: Option<String>,
    /// A call runs: inputs that would call Soll are dropped, so nothing is booked twice.
    pub beschaeftigt: bool,
    pub fehler: Option<String>,
    /// The error shown came from reading, so the next good read clears it.
    abruf_fehler: bool,
}

fn taetigkeit_name(t: &Taetigkeit) -> String {
    if !t.fest {
        return t.name.clone();
    }
    match t.taetigkeit_id.as_str() {
        "fahrt" => "Fahrt",
        "werkstatt" => "Werkstatt",
        "lager" => "Lager",
        "schulung" => "Schulung",
        andere => andere,
    }
    .to_string()
}

impl Zustand {
    fn projekt(&self, id: &str) -> Option<&Projekt> {
        self.daten.projekte.iter().find(|p| p.projekt_id == id)
    }

    fn taetigkeit(&self, id: &str) -> Option<&Taetigkeit> {
        self.daten
            .taetigkeiten
            .iter()
            .find(|t| t.taetigkeit_id == id)
    }

    fn aktiv(&self, w: &Wahl) -> bool {
        let projekt_ok = match &w.projekt_id {
            Some(p) => self.projekt(p).is_some_and(|p| p.archiviert_am.is_none()),
            None => true,
        };
        projekt_ok
            && self
                .taetigkeit(&w.taetigkeit_id)
                .is_some_and(|t| t.archiviert_am.is_none())
    }

    fn laeuft(&self, w: &Wahl) -> bool {
        self.daten
            .laufend
            .as_ref()
            .is_some_and(|b| b.projekt_id == w.projekt_id && b.taetigkeit_id == w.taetigkeit_id)
    }

    /// Title, detail and color of an order and activity as the lists show them.
    fn beschreibung(
        &self,
        projekt_id: Option<&str>,
        taetigkeit_id: &str,
    ) -> (String, String, Option<String>) {
        let taetigkeit = self
            .taetigkeit(taetigkeit_id)
            .map(taetigkeit_name)
            .unwrap_or_default();
        match projekt_id.and_then(|p| self.projekt(p)) {
            Some(p) => (p.name.clone(), taetigkeit, p.farbwert.clone()),
            None => (taetigkeit, "ohne Auftrag".into(), None),
        }
    }

    fn wahl_zeile(&self, w: &Wahl) -> Zeile {
        let (titel, zusatz, farbe) = self.beschreibung(w.projekt_id.as_deref(), &w.taetigkeit_id);
        Zeile {
            titel,
            zusatz,
            farbe,
            laeuft: self.laeuft(w),
            ziel: Ziel::Wahl(w.clone()),
        }
    }

    pub fn zeilen(&self) -> Vec<Zeile> {
        let zeilen = match &self.taetigkeit_fuer {
            Some(p) => self
                .daten
                .taetigkeiten
                .iter()
                .filter(|t| t.archiviert_am.is_none())
                .map(|t| {
                    self.wahl_zeile(&Wahl {
                        projekt_id: Some(p.clone()),
                        taetigkeit_id: t.taetigkeit_id.clone(),
                    })
                })
                .collect(),
            None => self.auftragsliste(),
        };
        let filter = self.filter.to_lowercase();
        zeilen
            .into_iter()
            .filter(|z| {
                filter.is_empty()
                    || format!("{} {}", z.titel, z.zusatz)
                        .to_lowercase()
                        .contains(&filter)
            })
            .collect()
    }

    /// The pairs booked last, then every other open order (docs/plan.md, "Bedienung").
    fn auftragsliste(&self) -> Vec<Zeile> {
        let zuletzt = self.daten.zuletzt.iter().filter(|w| self.aktiv(w));
        let mut zeilen: Vec<Zeile> = zuletzt.clone().map(|w| self.wahl_zeile(w)).collect();
        for p in &self.daten.projekte {
            let schon_da = zuletzt
                .clone()
                .any(|w| w.projekt_id.as_ref() == Some(&p.projekt_id));
            if p.archiviert_am.is_some() || schon_da {
                continue;
            }
            let gemerkt = self
                .gemerkt
                .get(&p.projekt_id)
                .map(|t| Wahl {
                    projekt_id: Some(p.projekt_id.clone()),
                    taetigkeit_id: t.clone(),
                })
                .filter(|w| self.aktiv(w));
            zeilen.push(match gemerkt {
                Some(w) => self.wahl_zeile(&w),
                None => Zeile {
                    titel: p.name.clone(),
                    zusatz: String::new(),
                    farbe: p.farbwert.clone(),
                    laeuft: false,
                    ziel: Ziel::Auftrag(p.projekt_id.clone()),
                },
            });
        }
        zeilen
    }

    pub fn ansicht(&self) -> Ansicht {
        let zeilen = self.zeilen();
        Ansicht {
            stempelung: self.daten.arbeitstag.map(|a| a.zustand),
            seit: self.daten.arbeitstag.and_then(|a| a.seit),
            laufend: self.daten.laufend.as_ref().map(|b| {
                let (titel, zusatz, farbe) =
                    self.beschreibung(b.projekt_id.as_deref(), &b.taetigkeit_id);
                Laufend {
                    titel,
                    zusatz,
                    farbe,
                    beginn: b.beginn,
                }
            }),
            auswahl: self.auswahl.min(zeilen.len().saturating_sub(1)),
            zeilen,
            filter: self.filter.clone(),
            taetigkeit_fuer: self
                .taetigkeit_fuer
                .as_ref()
                .map(|p| self.projekt(p).map(|p| p.name.clone()).unwrap_or_default()),
            beschaeftigt: self.beschaeftigt,
            fehler: self.fehler.clone(),
        }
    }

    /// The pairs of `zuletzt` for the menu, with their title.
    pub fn letzte(&self) -> Vec<(String, bool)> {
        self.daten
            .zuletzt
            .iter()
            .map(|w| {
                let (titel, zusatz, _) =
                    self.beschreibung(w.projekt_id.as_deref(), &w.taetigkeit_id);
                (format!("{titel} · {zusatz}"), self.laeuft(w))
            })
            .collect()
    }

    /// Takes a round of the polling thread: what Soll said, errors, and inputs are accepted again.
    pub fn runde(&mut self, r: Runde) {
        match r.gelesen {
            Some(Ok(g)) => {
                self.daten.laufend = g.uhr.laufend;
                self.daten.zuletzt = g.uhr.zuletzt;
                self.daten.arbeitstag = g.arbeitstag;
                if let Some((p, t)) = g.listen {
                    self.daten.projekte = p;
                    self.daten.taetigkeiten = t;
                }
                if self.abruf_fehler {
                    self.fehler = None;
                    self.abruf_fehler = false;
                }
            }
            Some(Err(f)) => {
                self.fehler = Some(f.to_string());
                self.abruf_fehler = true;
            }
            None => {}
        }
        if let Some(f) = r.aufruf_fehler {
            self.fehler = Some(f.to_string());
            self.abruf_fehler = false;
        }
        // a poll that was under way frees nothing: its state is from before the calls
        if r.nach_eingabe {
            self.beschaeftigt = false;
        }
    }

    /// Applies an input; returns the calls to run, none while a call runs.
    pub fn eingabe(&mut self, eingabe: Eingabe) -> Vec<Aufruf> {
        let aufrufe = self.auswerten(eingabe);
        if aufrufe.is_empty() || self.beschaeftigt {
            return Vec::new();
        }
        self.beschaeftigt = true;
        self.fehler = None;
        aufrufe
    }

    fn start_oder_stopp(&self, w: Wahl) -> Vec<Aufruf> {
        if self.laeuft(&w) {
            return vec![Aufruf::Stopp];
        }
        // project time needs working time: clock in or end the pause first (Soll couples neither)
        match self.daten.arbeitstag.map(|a| a.zustand) {
            Some(Stempelung::Aus) => vec![Aufruf::Stempeln(Stempel::Kommen), Aufruf::Start(w)],
            Some(Stempelung::Pause) => {
                vec![Aufruf::Stempeln(Stempel::PauseEnde), Aufruf::Start(w)]
            }
            _ => vec![Aufruf::Start(w)],
        }
    }

    fn auswerten(&mut self, eingabe: Eingabe) -> Vec<Aufruf> {
        let stempelung = self.daten.arbeitstag.map(|a| a.zustand);
        match eingabe {
            Eingabe::Bewegen { schritte } => {
                let letzte = self.zeilen().len().saturating_sub(1) as i64;
                self.auswahl = (self.auswahl.min(letzte as usize) as i64 + schritte as i64)
                    .clamp(0, letzte) as usize;
                vec![]
            }
            Eingabe::Filter { text } => {
                self.filter = text;
                self.auswahl = 0;
                vec![]
            }
            Eingabe::Zurueck => {
                if self.taetigkeit_fuer.take().is_none() {
                    self.filter.clear();
                }
                self.auswahl = 0;
                vec![]
            }
            Eingabe::Waehlen { index } => {
                if let Some(i) = index {
                    self.auswahl = i;
                }
                let Some(zeile) = self.zeilen().into_iter().nth(self.auswahl) else {
                    return vec![];
                };
                match zeile.ziel {
                    Ziel::Auftrag(p) => {
                        self.taetigkeit_fuer = Some(p);
                        self.filter.clear();
                        self.auswahl = 0;
                        vec![]
                    }
                    Ziel::Wahl(w) => {
                        if self.beschaeftigt {
                            return vec![];
                        }
                        if let (Some(_), Some(p)) = (self.taetigkeit_fuer.take(), &w.projekt_id) {
                            self.gemerkt.insert(p.clone(), w.taetigkeit_id.clone());
                        }
                        self.filter.clear();
                        self.auswahl = 0;
                        self.start_oder_stopp(w)
                    }
                }
            }
            Eingabe::Letzte { index } => match self.daten.zuletzt.get(index) {
                Some(w) => self.start_oder_stopp(w.clone()),
                None => vec![],
            },
            Eingabe::KommenGehen => match stempelung {
                Some(Stempelung::Aus) => vec![Aufruf::Stempeln(Stempel::Kommen)],
                // leaving stops the stopwatch too (docs/entscheidungen.md, decided 2026-12-04)
                Some(_) if self.daten.laufend.is_some() => {
                    vec![Aufruf::Stopp, Aufruf::Stempeln(Stempel::Gehen)]
                }
                Some(_) => vec![Aufruf::Stempeln(Stempel::Gehen)],
                None => vec![],
            },
            Eingabe::Pause => match stempelung {
                // no project time during the pause (2026-12-05)
                Some(Stempelung::Arbeit) if self.daten.laufend.is_some() => {
                    vec![Aufruf::Stopp, Aufruf::Stempeln(Stempel::PauseBeginn)]
                }
                Some(Stempelung::Arbeit) => vec![Aufruf::Stempeln(Stempel::PauseBeginn)],
                Some(Stempelung::Pause) => vec![Aufruf::Stempeln(Stempel::PauseEnde)],
                _ => vec![],
            },
            Eingabe::Anhalten => match self.daten.laufend {
                Some(_) => vec![Aufruf::Stopp],
                None => vec![],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projekt(id: &str, name: &str) -> Projekt {
        Projekt {
            projekt_id: id.into(),
            name: name.into(),
            nummer: String::new(),
            farbwert: Some("#3b82f6".into()),
            archiviert_am: None,
        }
    }

    fn taetigkeit(id: &str, name: &str, fest: bool) -> Taetigkeit {
        Taetigkeit {
            taetigkeit_id: id.into(),
            name: name.into(),
            fest,
            archiviert_am: None,
        }
    }

    fn wahl(p: Option<&str>, t: &str) -> Wahl {
        Wahl {
            projekt_id: p.map(Into::into),
            taetigkeit_id: t.into(),
        }
    }

    fn buchung(w: &Wahl) -> Buchung {
        Buchung {
            buchung_id: "b".into(),
            projekt_id: w.projekt_id.clone(),
            taetigkeit_id: w.taetigkeit_id.clone(),
            beginn: 1000,
            ende: None,
        }
    }

    /// Two orders and an archived one; booked last: Bad/Montage, then Fahrt without order.
    fn zustand() -> Zustand {
        let mut archiviert = projekt("p3", "Alt");
        archiviert.archiviert_am = Some(1);
        Zustand {
            daten: Daten {
                arbeitstag: Some(Arbeitstag {
                    zustand: Stempelung::Arbeit,
                    seit: Some(500),
                }),
                laufend: None,
                zuletzt: vec![wahl(Some("p1"), "montage"), wahl(None, "fahrt")],
                projekte: vec![projekt("p1", "Bad"), projekt("p2", "Heizung"), archiviert],
                taetigkeiten: vec![
                    taetigkeit("fahrt", "", true),
                    taetigkeit("montage", "Montage", false),
                ],
            },
            ..Default::default()
        }
    }

    fn titel(z: &Zustand) -> Vec<(String, String)> {
        z.zeilen()
            .into_iter()
            .map(|z| (z.titel, z.zusatz))
            .collect()
    }

    fn paar(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn listet_zuletzt_dann_offene_auftraege() {
        assert_eq!(
            titel(&zustand()),
            [
                paar("Bad", "Montage"),
                paar("Fahrt", "ohne Auftrag"),
                paar("Heizung", "")
            ]
        );
    }

    #[test]
    fn waehlen_startet() {
        let mut z = zustand();
        assert_eq!(
            z.eingabe(Eingabe::Waehlen { index: None }),
            [Aufruf::Start(wahl(Some("p1"), "montage"))]
        );
        assert!(z.beschaeftigt);
    }

    #[test]
    fn waehrend_eines_aufrufs_wird_nichts_gebucht() {
        let mut z = zustand();
        z.beschaeftigt = true;
        assert!(z.eingabe(Eingabe::Waehlen { index: Some(1) }).is_empty());
        assert!(z.eingabe(Eingabe::KommenGehen).is_empty());
        // the click still selects its line, and moving still works
        z.eingabe(Eingabe::Bewegen { schritte: 1 });
        assert_eq!(z.ansicht().auswahl, 2);
    }

    #[test]
    fn waehlen_des_laufenden_haelt_an() {
        let mut z = zustand();
        z.daten.laufend = Some(buchung(&wahl(Some("p1"), "montage")));
        assert!(z.zeilen()[0].laeuft);
        assert_eq!(
            z.eingabe(Eingabe::Waehlen { index: Some(0) }),
            [Aufruf::Stopp]
        );
    }

    #[test]
    fn auftrag_ohne_taetigkeit_fragt_nach_und_merkt_sie_sich() {
        let mut z = zustand();
        assert!(z.eingabe(Eingabe::Waehlen { index: Some(2) }).is_empty());
        assert_eq!(z.ansicht().taetigkeit_fuer.as_deref(), Some("Heizung"));
        assert_eq!(
            titel(&z),
            [paar("Heizung", "Fahrt"), paar("Heizung", "Montage")]
        );
        assert_eq!(
            z.eingabe(Eingabe::Waehlen { index: Some(1) }),
            [Aufruf::Start(wahl(Some("p2"), "montage"))]
        );
        assert_eq!(z.ansicht().taetigkeit_fuer, None);
        assert_eq!(titel(&z)[2], paar("Heizung", "Montage"));
    }

    #[test]
    fn zurueck_verlaesst_die_taetigkeiten_dann_den_filter() {
        let mut z = zustand();
        z.eingabe(Eingabe::Filter { text: "hei".into() });
        assert_eq!(titel(&z), [paar("Heizung", "")]);
        z.eingabe(Eingabe::Waehlen { index: None });
        z.eingabe(Eingabe::Zurueck);
        assert_eq!(z.ansicht().taetigkeit_fuer, None);
        assert_eq!(z.zeilen().len(), 3);
        z.eingabe(Eingabe::Filter { text: "bad".into() });
        z.eingabe(Eingabe::Zurueck);
        assert_eq!(z.zeilen().len(), 3);
    }

    #[test]
    fn auswahl_bleibt_in_der_liste() {
        let mut z = zustand();
        z.eingabe(Eingabe::Bewegen { schritte: -1 });
        assert_eq!(z.ansicht().auswahl, 0);
        z.eingabe(Eingabe::Bewegen { schritte: 7 });
        assert_eq!(z.ansicht().auswahl, 2);
        z.eingabe(Eingabe::Filter { text: "bad".into() });
        z.eingabe(Eingabe::Bewegen { schritte: 1 });
        assert_eq!(z.ansicht().auswahl, 0);
    }

    #[test]
    fn kommen_gehen_und_pause_folgen_dem_stempelzustand() {
        let mut z = zustand();
        let fall = |z: &mut Zustand, s: Stempelung, e: Eingabe| {
            z.beschaeftigt = false;
            z.daten.arbeitstag = Some(Arbeitstag {
                zustand: s,
                seit: None,
            });
            z.eingabe(e)
        };
        use Aufruf::Stempeln;
        assert_eq!(
            fall(&mut z, Stempelung::Aus, Eingabe::KommenGehen),
            [Stempeln(Stempel::Kommen)]
        );
        assert_eq!(
            fall(&mut z, Stempelung::Arbeit, Eingabe::KommenGehen),
            [Stempeln(Stempel::Gehen)]
        );
        assert_eq!(
            fall(&mut z, Stempelung::Pause, Eingabe::KommenGehen),
            [Stempeln(Stempel::Gehen)]
        );
        assert_eq!(
            fall(&mut z, Stempelung::Arbeit, Eingabe::Pause),
            [Stempeln(Stempel::PauseBeginn)]
        );
        assert_eq!(
            fall(&mut z, Stempelung::Pause, Eingabe::Pause),
            [Stempeln(Stempel::PauseEnde)]
        );
        assert!(fall(&mut z, Stempelung::Aus, Eingabe::Pause).is_empty());
    }

    #[test]
    fn gehen_haelt_die_stoppuhr_mit_an() {
        let mut z = zustand();
        z.daten.laufend = Some(buchung(&wahl(None, "fahrt")));
        assert_eq!(
            z.eingabe(Eingabe::KommenGehen),
            [Aufruf::Stopp, Aufruf::Stempeln(Stempel::Gehen)]
        );
    }

    #[test]
    fn pause_haelt_die_stoppuhr_mit_an() {
        let mut z = zustand();
        z.daten.laufend = Some(buchung(&wahl(None, "fahrt")));
        assert_eq!(
            z.eingabe(Eingabe::Pause),
            [Aufruf::Stopp, Aufruf::Stempeln(Stempel::PauseBeginn)]
        );
    }

    #[test]
    fn starten_stempelt_vorher_ein() {
        let mut z = zustand();
        let w = z.daten.zuletzt[0].clone();
        let mut fall = |s: Option<Stempelung>| {
            z.beschaeftigt = false;
            z.daten.laufend = None;
            z.daten.arbeitstag = s.map(|zustand| Arbeitstag {
                zustand,
                seit: None,
            });
            z.eingabe(Eingabe::Letzte { index: 0 })
        };
        use Aufruf::{Start, Stempeln};
        assert_eq!(
            fall(Some(Stempelung::Aus)),
            [Stempeln(Stempel::Kommen), Start(w.clone())]
        );
        assert_eq!(
            fall(Some(Stempelung::Pause)),
            [Stempeln(Stempel::PauseEnde), Start(w.clone())]
        );
        assert_eq!(fall(Some(Stempelung::Arbeit)), [Start(w.clone())]);
        // no working time in Soll: only the stopwatch
        assert_eq!(fall(None), [Start(w)]);
    }

    #[test]
    fn ohne_arbeitszeit_wird_nicht_gestempelt() {
        let mut z = zustand();
        z.daten.arbeitstag = None;
        assert!(z.eingabe(Eingabe::KommenGehen).is_empty());
        assert!(!z.beschaeftigt);
    }

    #[test]
    fn anhalten_und_menue() {
        let mut z = zustand();
        assert!(z.eingabe(Eingabe::Anhalten).is_empty());
        assert_eq!(
            z.eingabe(Eingabe::Letzte { index: 1 }),
            [Aufruf::Start(wahl(None, "fahrt"))]
        );
        assert_eq!(z.letzte()[0], ("Bad · Montage".to_string(), false));
    }

    fn gelesen(laufend: Option<Buchung>) -> Runde {
        Runde {
            gelesen: Some(Ok(crate::abfrage::Gelesen {
                uhr: crate::soll::Stoppuhr {
                    jetzt: 0,
                    laufend,
                    zuletzt: vec![],
                },
                arbeitstag: None,
                listen: None,
            })),
            aufruf_fehler: None,
            nach_eingabe: true,
        }
    }

    #[test]
    fn abfrage_von_vorher_gibt_nicht_frei() {
        let mut z = zustand();
        z.eingabe(Eingabe::Waehlen { index: None });
        let mut r = gelesen(None);
        r.nach_eingabe = false;
        z.runde(r);
        assert!(z.beschaeftigt);
        assert!(z.eingabe(Eingabe::Waehlen { index: None }).is_empty());
    }

    #[test]
    fn runde_uebernimmt_den_stand_und_gibt_frei() {
        let mut z = zustand();
        z.eingabe(Eingabe::Waehlen { index: None });
        let b = buchung(&wahl(Some("p1"), "montage"));
        z.runde(gelesen(Some(b.clone())));
        assert!(!z.beschaeftigt);
        assert_eq!(z.daten.laufend, Some(b));
        // lists stay until they are read again
        assert_eq!(z.daten.projekte.len(), 3);
    }

    #[test]
    fn lesefehler_verschwindet_aufruffehler_bleibt() {
        let mut z = zustand();
        z.runde(Runde {
            gelesen: Some(Err(crate::soll::Fehler::ZuViele)),
            aufruf_fehler: None,
            nach_eingabe: false,
        });
        assert_eq!(z.fehler.as_deref(), Some("Zu viele Anfragen, kurz warten"));
        z.runde(gelesen(None));
        assert_eq!(z.fehler, None);
        let mut r = gelesen(None);
        r.aufruf_fehler = Some(crate::soll::Fehler::Zugang);
        z.runde(r);
        z.runde(gelesen(None));
        assert_eq!(z.fehler.as_deref(), Some("Zugang abgelaufen oder ungültig"));
        // the next booking clears it (the first choice opens the order's activities)
        z.eingabe(Eingabe::Waehlen { index: None });
        assert!(z.fehler.is_some());
        z.eingabe(Eingabe::Waehlen { index: None });
        assert_eq!(z.fehler, None);
    }

    #[test]
    fn ansicht_zeigt_den_laufenden_auftrag() {
        let mut z = zustand();
        z.daten.laufend = Some(buchung(&wahl(Some("p1"), "montage")));
        let a = z.ansicht();
        assert_eq!(a.stempelung, Some(Stempelung::Arbeit));
        assert_eq!(a.seit, Some(500));
        let l = a.laufend.unwrap();
        assert_eq!(
            (l.titel.as_str(), l.zusatz.as_str(), l.beginn),
            ("Bad", "Montage", 1000)
        );
    }
}
