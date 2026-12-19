//! HTTP client for the public API of Soll (docs/entscheidungen.md, "Soll-API").

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fmt;
use std::time::Duration;

const ZEITLIMIT: Duration = Duration::from_secs(10);

/// An order and activity, as `zuletzt` lists them and `start` takes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wahl {
    /// None for internal time without an order.
    pub projekt_id: Option<String>,
    pub taetigkeit_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Buchung {
    pub buchung_id: String,
    pub projekt_id: Option<String>,
    pub taetigkeit_id: String,
    /// UTC milliseconds.
    pub beginn: i64,
    pub ende: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stoppuhr {
    /// The server's clock when it answered (UTC milliseconds).
    pub jetzt: i64,
    pub laufend: Option<Buchung>,
    pub zuletzt: Vec<Wahl>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Projekt {
    pub projekt_id: String,
    pub name: String,
    pub nummer: String,
    /// The color's value from Soll's palette, e.g. "#3b82f6".
    pub farbwert: Option<String>,
    pub archiviert_am: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Taetigkeit {
    pub taetigkeit_id: String,
    /// Empty for the four fixed ones (`fest`): the program names them.
    pub name: String,
    pub fest: bool,
    pub archiviert_am: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zustand {
    Aus,
    Arbeit,
    Pause,
}

/// The stamped working day as `GET /arbeitszeit/tag` gives its `stand`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Arbeitstag {
    pub zustand: Zustand,
    /// Since when the current state holds (UTC milliseconds), None when `aus`.
    pub seit: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stempel {
    Kommen,
    Gehen,
    PauseBeginn,
    PauseEnde,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// 401: token unknown, revoked or expired.
    Zugang,
    /// 403: the token's person lacks the right.
    Verboten,
    /// 429: more than 120 calls a minute.
    ZuViele,
    /// No answer: network, DNS, timeout.
    Netz(String),
    /// Any other refusal, with Soll's reason (`{"fehler": "..."}`).
    Abgelehnt { status: u16, grund: String },
    /// An answer this program cannot read.
    Antwort(String),
}

impl fmt::Display for Fehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fehler::Zugang => write!(f, "Zugang abgelaufen oder ungültig"),
            Fehler::Verboten => write!(f, "Keine Berechtigung"),
            Fehler::ZuViele => write!(f, "Zu viele Anfragen, kurz warten"),
            Fehler::Netz(e) => write!(f, "Soll nicht erreichbar ({e})"),
            Fehler::Abgelehnt { status, grund } => write!(f, "Soll lehnt ab: {grund} ({status})"),
            Fehler::Antwort(e) => write!(f, "Unerwartete Antwort von Soll ({e})"),
        }
    }
}

impl std::error::Error for Fehler {}

pub struct Client {
    basis: String,
    token: String,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct Projekte {
    projekte: Vec<Projekt>,
}
#[derive(Deserialize)]
struct Taetigkeiten {
    taetigkeiten: Vec<Taetigkeit>,
}
#[derive(Deserialize)]
struct Tag {
    stand: Arbeitstag,
}
#[derive(Deserialize)]
struct Ablehnung {
    fehler: String,
}

impl Client {
    /// `basis` is the server's address, e.g. `https://soll.example.org`.
    pub fn neu(basis: &str, token: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(ZEITLIMIT))
            .http_status_as_error(false)
            .build()
            .into();
        Client {
            basis: format!("{}/api/v1", basis.trim_end_matches('/')),
            token: token.to_string(),
            agent,
        }
    }

    pub fn stoppuhr(&self) -> Result<Stoppuhr, Fehler> {
        self.lesen("/projektzeit/stoppuhr")
    }

    /// Starts the stopwatch, or switches it in one transaction without a gap.
    pub fn start(&self, wahl: &Wahl) -> Result<(), Fehler> {
        self.schreiben("/projektzeit/stoppuhr/start", Some(wahl))
    }

    pub fn stopp(&self) -> Result<(), Fehler> {
        self.schreiben::<()>("/projektzeit/stoppuhr/stopp", None)
    }

    pub fn projekte(&self) -> Result<Vec<Projekt>, Fehler> {
        self.lesen::<Projekte>("/projektzeit/projekte")
            .map(|a| a.projekte)
    }

    pub fn taetigkeiten(&self) -> Result<Vec<Taetigkeit>, Fehler> {
        self.lesen::<Taetigkeiten>("/projektzeit/taetigkeiten")
            .map(|a| a.taetigkeiten)
    }

    pub fn arbeitstag(&self) -> Result<Arbeitstag, Fehler> {
        self.lesen::<Tag>("/arbeitszeit/tag").map(|t| t.stand)
    }

    pub fn stempeln(&self, art: Stempel) -> Result<(), Fehler> {
        #[derive(Serialize)]
        struct Koerper {
            art: Stempel,
        }
        self.schreiben("/arbeitszeit/stempelungen", Some(&Koerper { art }))
    }

    fn lesen<T: DeserializeOwned>(&self, pfad: &str) -> Result<T, Fehler> {
        let antwort = self
            .agent
            .get(format!("{}{pfad}", self.basis))
            .header("Authorization", format!("Bearer {}", self.token))
            .call();
        let mut antwort = pruefen(antwort)?;
        antwort
            .body_mut()
            .read_json()
            .map_err(|e| Fehler::Antwort(e.to_string()))
    }

    fn schreiben<B: Serialize>(&self, pfad: &str, koerper: Option<&B>) -> Result<(), Fehler> {
        let anfrage = self
            .agent
            .post(format!("{}{pfad}", self.basis))
            .header("Authorization", format!("Bearer {}", self.token));
        let antwort = match koerper {
            Some(k) => anfrage.send_json(k),
            None => anfrage.send_empty(),
        };
        pruefen(antwort).map(|_| ())
    }
}

fn pruefen(
    antwort: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<ureq::http::Response<ureq::Body>, Fehler> {
    let mut antwort = antwort.map_err(|e| Fehler::Netz(e.to_string()))?;
    let status = antwort.status().as_u16();
    match status {
        200..=299 => Ok(antwort),
        401 => Err(Fehler::Zugang),
        403 => Err(Fehler::Verboten),
        429 => Err(Fehler::ZuViele),
        _ => {
            let grund = antwort
                .body_mut()
                .read_json::<Ablehnung>()
                .map(|a| a.fehler)
                .unwrap_or_default();
            Err(Fehler::Abgelehnt { status, grund })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// One request: method and path, Authorization header, body.
    type Gesehen = (String, String, String);

    /// A stand-in for Soll that answers one request with `status` and `body`.
    fn ersatz(status: u16, body: &'static str) -> (String, mpsc::Receiver<Gesehen>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (strom, _) = listener.accept().unwrap();
            let mut leser = BufReader::new(strom.try_clone().unwrap());
            let mut zeile = String::new();
            leser.read_line(&mut zeile).unwrap();
            let anfrage = zeile
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            let (mut laenge, mut zugang) = (0, String::new());
            loop {
                let mut kopf = String::new();
                leser.read_line(&mut kopf).unwrap();
                let kopf = kopf.trim_end();
                if kopf.is_empty() {
                    break;
                }
                let (name, wert) = kopf.split_once(": ").unwrap();
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => laenge = wert.parse().unwrap(),
                    "authorization" => zugang = wert.to_string(),
                    _ => {}
                }
            }
            let mut koerper = vec![0; laenge];
            leser.read_exact(&mut koerper).unwrap();
            tx.send((anfrage, zugang, String::from_utf8(koerper).unwrap()))
                .unwrap();
            write!(
                &strom,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        (adresse, rx)
    }

    fn client(adresse: &str) -> Client {
        Client::neu(&format!("{adresse}/"), "soll_test")
    }

    #[test]
    fn liest_die_stoppuhr() {
        let (adresse, rx) = ersatz(
            200,
            r#"{"nutzerId":"n1","tag":"2026-12-04","jetzt":1764835200000,
              "laufend":{"buchungId":"b1","nutzerId":"n1","projektId":null,"taetigkeitId":"fahrt",
                "beginn":1764831600000,"ende":null,"tag":"2026-12-04","notiz":"","abgerechnetAm":null,
                "importId":null,"externQuelle":null,"externId":null,"minuten":60,"kommen":null},
              "buchungen":[],"gebuchtMinuten":60,"gestempeltMinuten":null,"hinweis":null,
              "zuletzt":[{"projektId":"p1","taetigkeitId":"t1"},{"projektId":null,"taetigkeitId":"fahrt"}]}"#,
        );
        let uhr = client(&adresse).stoppuhr().unwrap();
        let (anfrage, zugang, _) = rx.recv().unwrap();
        assert_eq!(anfrage, "GET /api/v1/projektzeit/stoppuhr");
        assert_eq!(zugang, "Bearer soll_test");
        let laufend = uhr.laufend.unwrap();
        assert_eq!(laufend.projekt_id, None);
        assert_eq!(laufend.beginn, 1764831600000);
        assert_eq!(uhr.zuletzt.len(), 2);
        assert_eq!(uhr.zuletzt[0].projekt_id.as_deref(), Some("p1"));
    }

    #[test]
    fn startet_mit_wahl() {
        let (adresse, rx) = ersatz(201, r#"{"laufend":{},"beendet":null}"#);
        let wahl = Wahl {
            projekt_id: Some("p1".into()),
            taetigkeit_id: "t1".into(),
        };
        client(&adresse).start(&wahl).unwrap();
        let (anfrage, _, koerper) = rx.recv().unwrap();
        assert_eq!(anfrage, "POST /api/v1/projektzeit/stoppuhr/start");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&koerper).unwrap(),
            serde_json::json!({"projektId":"p1","taetigkeitId":"t1"})
        );
    }

    #[test]
    fn haelt_an() {
        let (adresse, rx) = ersatz(200, r#"{}"#);
        client(&adresse).stopp().unwrap();
        assert_eq!(
            rx.recv().unwrap().0,
            "POST /api/v1/projektzeit/stoppuhr/stopp"
        );
    }

    #[test]
    fn liest_auftraege_mit_farbe() {
        let (adresse, _rx) = ersatz(
            200,
            r##"{"projekte":[{"projektId":"p1","kundeId":"k1","name":"Umbau","nummer":"A-1",
              "budgetMinuten":null,"warnungProzent":80,"farbe":"blau","farbwert":"#3b82f6",
              "externQuelle":null,"externId":null,"archiviertAm":null,"importId":null,"budget":[]}]}"##,
        );
        let p = client(&adresse).projekte().unwrap();
        assert_eq!(p[0].farbwert.as_deref(), Some("#3b82f6"));
        assert_eq!(p[0].nummer, "A-1");
    }

    #[test]
    fn liest_taetigkeiten() {
        let (adresse, _rx) = ersatz(
            200,
            r#"{"taetigkeiten":[{"taetigkeitId":"fahrt","name":"","abrechenbar":false,"fest":true,
              "externQuelle":null,"externId":null,"archiviertAm":null,"importId":null}]}"#,
        );
        let t = client(&adresse).taetigkeiten().unwrap();
        assert!(t[0].fest);
    }

    #[test]
    fn liest_den_stempelzustand() {
        let (adresse, rx) = ersatz(
            200,
            r#"{"stand":{"zustand":"pause","seit":5,"istMinuten":12}}"#,
        );
        assert_eq!(
            client(&adresse).arbeitstag().unwrap(),
            Arbeitstag {
                zustand: Zustand::Pause,
                seit: Some(5)
            }
        );
        assert_eq!(rx.recv().unwrap().0, "GET /api/v1/arbeitszeit/tag");
    }

    #[test]
    fn stempelt() {
        let (adresse, rx) = ersatz(201, r#"{}"#);
        client(&adresse).stempeln(Stempel::PauseBeginn).unwrap();
        let (anfrage, _, koerper) = rx.recv().unwrap();
        assert_eq!(anfrage, "POST /api/v1/arbeitszeit/stempelungen");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&koerper).unwrap(),
            serde_json::json!({"art":"pause_beginn"})
        );
    }

    #[test]
    fn unterscheidet_fehler() {
        for (status, body, erwartet) in [
            (401, r#"{"fehler":"nicht_angemeldet"}"#, Fehler::Zugang),
            (403, r#"{"fehler":"keine_berechtigung"}"#, Fehler::Verboten),
            (429, r#"{}"#, Fehler::ZuViele),
            (
                409,
                r#"{"fehler":"laeuft_nicht"}"#,
                Fehler::Abgelehnt {
                    status: 409,
                    grund: "laeuft_nicht".into(),
                },
            ),
        ] {
            let (adresse, _rx) = ersatz(status, body);
            assert_eq!(client(&adresse).stopp().unwrap_err(), erwartet);
        }
    }

    #[test]
    fn meldet_fehlendes_netz() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        assert!(matches!(client(&adresse).stoppuhr(), Err(Fehler::Netz(_))));
    }

    /// Against a local Soll with demo data (docs/entwickeln.md):
    /// `SOLL_TEST_URL=http://127.0.0.1:18300 SOLL_TEST_TOKEN=$(cat testdaten/token) cargo test -- --ignored`
    #[test]
    #[ignore]
    fn liest_alles_von_echtem_soll() {
        let umgebung = |n| std::env::var(n).unwrap_or_else(|_| panic!("{n} fehlt"));
        let c = Client::neu(&umgebung("SOLL_TEST_URL"), &umgebung("SOLL_TEST_TOKEN"));
        c.stoppuhr().unwrap();
        assert!(!c.projekte().unwrap().is_empty());
        assert!(c.taetigkeiten().unwrap().iter().any(|t| t.fest));
        c.arbeitstag().unwrap();
    }

    #[test]
    fn meldet_unlesbare_antwort() {
        let (adresse, _rx) = ersatz(200, r#"{"etwas":"anderes"}"#);
        assert!(matches!(
            client(&adresse).stoppuhr(),
            Err(Fehler::Antwort(_))
        ));
    }
}
