//! The one thread that talks to Soll: runs the calls of an input one after another, then reads the
//! state again; otherwise reads stopwatch and working day every 5 s, orders and activities every
//! 5 min (docs/plan.md, step 1).

use crate::soll::{Arbeitstag, Client, Fehler, Projekt, Stoppuhr, Taetigkeit};
use crate::zustand::Aufruf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const TAKT: Duration = Duration::from_secs(5);
const LISTEN: Duration = Duration::from_secs(300);
/// After errors (no network, 429) the wait doubles up to this.
const HOECHSTENS: Duration = Duration::from_secs(60);

pub enum Auftrag {
    Aufrufe(Vec<Aufruf>),
    /// New or changed server and token: read everything now.
    Verbinden(Client),
}

/// What one round read; `listen` only when they were due.
pub struct Gelesen {
    pub uhr: Stoppuhr,
    pub arbeitstag: Option<Arbeitstag>,
    pub listen: Option<(Vec<Projekt>, Vec<Taetigkeit>)>,
}

/// What a round reports to the program's state.
pub struct Runde {
    pub gelesen: Option<Result<Gelesen, Fehler>>,
    /// The first failed call of an input; the ones after it did not run.
    pub aufruf_fehler: Option<Fehler>,
    /// The round followed an input's calls; a round already under way when the input came does not.
    pub nach_eingabe: bool,
}

fn ausfuehren(c: &Client, a: &Aufruf) -> Result<(), Fehler> {
    match a {
        Aufruf::Start(w) => c.start(w),
        Aufruf::Stopp => c.stopp(),
        Aufruf::Stempeln(s) => c.stempeln(*s),
    }
}

fn lesen(c: &Client, listen: bool) -> Result<Gelesen, Fehler> {
    let uhr = c.stoppuhr()?;
    let arbeitstag = match c.arbeitstag() {
        Ok(a) => Some(a),
        // the person records no working time in Soll: no stamping, only the stopwatch
        Err(Fehler::Verboten) => None,
        Err(f) => return Err(f),
    };
    let listen = if listen {
        Some((c.projekte()?, c.taetigkeiten()?))
    } else {
        None
    };
    Ok(Gelesen {
        uhr,
        arbeitstag,
        listen,
    })
}

/// Runs until the sender is gone; `melden` takes each round's result.
pub fn laufen(auftraege: Receiver<Auftrag>, mut client: Option<Client>, melden: impl Fn(Runde)) {
    let mut listen_von: Option<Instant> = None;
    let mut warten = Duration::ZERO;
    loop {
        let mut aufruf_fehler = None;
        let mut nach_eingabe = false;
        match auftraege.recv_timeout(warten) {
            Ok(Auftrag::Verbinden(c)) => {
                client = Some(c);
                listen_von = None;
            }
            Ok(Auftrag::Aufrufe(aufrufe)) => {
                nach_eingabe = true;
                if let Some(c) = &client {
                    for a in &aufrufe {
                        if let Err(f) = ausfuehren(c, a) {
                            aufruf_fehler = Some(f);
                            break;
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // after a call, and after an error too, read the state first before anything else
        let gelesen = client.as_ref().map(|c| {
            let faellig = listen_von.is_none_or(|t| t.elapsed() >= LISTEN);
            lesen(c, faellig)
        });
        match &gelesen {
            Some(Ok(g)) => {
                if g.listen.is_some() {
                    listen_von = Some(Instant::now());
                }
                warten = TAKT;
            }
            Some(Err(_)) => warten = (warten * 2).clamp(TAKT, HOECHSTENS),
            None => warten = TAKT,
        }
        melden(Runde {
            gelesen,
            aufruf_fehler,
            nach_eingabe,
        });
    }
}
