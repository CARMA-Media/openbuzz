// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod abfrage;
mod einstellungen;
mod fenster;
mod geraet;
mod led;
mod soll;
mod zustand;

use abfrage::Auftrag;
use einstellungen::Einstellungen;
use fenster::{Aktion, Fenster};
use geraet::{Geste, Meldung};
use led::Bild;
use serde::Serialize;
use soll::Zustand as Stempelung;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use zustand::{Ansicht, Eingabe, Zustand};

struct Geteilt {
    zustand: Mutex<Zustand>,
    auftraege: Mutex<Sender<Auftrag>>,
    einstellungen: Mutex<Einstellungen>,
    pfad: PathBuf,
    eingerichtet: Mutex<bool>,
    /// The menu as last built, to rebuild it only on a change (an open menu would close).
    menue: Mutex<Vec<(String, String, bool)>>,
    /// What the knob's LEDs show; the device thread reads it.
    bild: Arc<Mutex<Bild>>,
    /// The knob's state in words, for the menu.
    geraet: Mutex<String>,
    /// Set on quit: the device thread turns the LEDs off and ends.
    ende: Arc<AtomicBool>,
    geraet_faden: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// Sleeps until letting go of the knob wakes it, then hides the window when due.
    fenster_faden: std::sync::OnceLock<std::thread::Thread>,
    fenster: Mutex<Fenster>,
}

#[derive(Serialize)]
struct Einrichtung {
    server: String,
    eingerichtet: bool,
    buzzer: einstellungen::Buzzer,
    kuerzel: String,
}

#[tauri::command]
fn ansicht(g: tauri::State<Geteilt>) -> Ansicht {
    g.zustand.lock().unwrap().ansicht()
}

// off the main thread: it waits for locks the polling thread holds while it updates the menu
#[tauri::command(async)]
fn eingabe(app: AppHandle, eingabe: Eingabe) {
    // used with mouse or keyboard: the window stays
    app.state::<Geteilt>().fenster.lock().unwrap().von_hand();
    eingeben(&app, eingabe);
}

#[tauri::command]
fn einrichtung(g: tauri::State<Geteilt>) -> Einrichtung {
    let e = g.einstellungen.lock().unwrap();
    Einrichtung {
        server: e.server.clone(),
        eingerichtet: *g.eingerichtet.lock().unwrap(),
        buzzer: e.buzzer,
        kuerzel: e.kuerzel.clone(),
    }
}

/// Saves the settings. A new token, or a new server, is first checked with one call, then kept:
/// token in the keychain, the rest in the file. An empty token keeps the stored one.
#[tauri::command(async)]
fn einrichten(
    app: AppHandle,
    server: String,
    token: String,
    buzzer: einstellungen::Buzzer,
    kuerzel: String,
) -> Result<(), String> {
    let server = server.trim().trim_end_matches('/').to_string();
    let token = token.trim();
    if !(server.starts_with("https://") || server.starts_with("http://")) {
        return Err("Die Adresse beginnt mit https://".into());
    }
    let g = app.state::<Geteilt>();
    let verbinden = !token.is_empty()
        || !*g.eingerichtet.lock().unwrap()
        || g.einstellungen.lock().unwrap().server != server;
    let client = if verbinden {
        if !token.starts_with("soll_") {
            return Err("Ein Zugang aus Soll beginnt mit soll_".into());
        }
        let client = soll::Client::neu(&server, token);
        client.stoppuhr().map_err(|f| f.to_string())?;
        Some(client)
    } else {
        None
    };
    let buzzer = buzzer.begrenzt();
    let kuerzel = kuerzel.trim().to_string();
    let alt = g.einstellungen.lock().unwrap().kuerzel.clone();
    let gs = app.global_shortcut();
    let neues_kuerzel = kuerzel != alt && !kuerzel.is_empty();
    if neues_kuerzel {
        gs.register(kuerzel.as_str())
            .map_err(|f| format!("Tastenkürzel „{kuerzel}“: {f}"))?;
    }
    // the token last: a failure before it leaves nothing half saved
    if client.is_some()
        && let Err(f) = einstellungen::token_speichern(&server, token)
    {
        if neues_kuerzel {
            let _ = gs.unregister(kuerzel.as_str());
        }
        return Err(f);
    }
    if kuerzel != alt && !alt.is_empty() {
        let _ = gs.unregister(alt.as_str());
    }
    {
        let mut e = g.einstellungen.lock().unwrap();
        e.server = server;
        e.buzzer = buzzer;
        e.kuerzel = kuerzel;
        einstellungen::speichern(&g.pfad, &e).map_err(|e| format!("Einstellungen: {e}"))?;
    }
    g.fenster.lock().unwrap().nachlauf = Duration::from_millis(buzzer.nachlauf_ms);
    if let Some(client) = client {
        *g.eingerichtet.lock().unwrap() = true;
        let _ = g.auftraege.lock().unwrap().send(Auftrag::Verbinden(client));
    }
    g.menue.lock().unwrap().clear(); // the reverse tick may have changed
    melden(&app);
    Ok(())
}

/// Returns whether the input sent a call to Soll.
fn eingeben(app: &AppHandle, eingabe: Eingabe) -> bool {
    let g = app.state::<Geteilt>();
    let aufrufe = {
        let mut z = g.zustand.lock().unwrap();
        let aufrufe = z.eingabe(eingabe);
        let mut e = g.einstellungen.lock().unwrap();
        if e.taetigkeiten != z.gemerkt {
            e.taetigkeiten = z.gemerkt.clone();
            let _ = einstellungen::speichern(&g.pfad, &e);
        }
        aufrufe
    };
    let bucht = !aufrufe.is_empty();
    if bucht {
        let _ = g.auftraege.lock().unwrap().send(Auftrag::Aufrufe(aufrufe));
    }
    melden(app);
    bucht
}

/// Opened by hand (menu, second start, setup): with focus, and it stays.
fn fenster_zeigen(app: &AppHandle) {
    // a second start may come while setup still waits for the keychain
    let Some(g) = app.try_state::<Geteilt>() else {
        return;
    };
    g.fenster.lock().unwrap().von_hand();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The shortcut: closes the window when it is in front, else opens it.
fn fenster_umschalten(app: &AppHandle) {
    let vorn = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if !vorn {
        return fenster_zeigen(app);
    }
    fenster_aktion(app, Aktion::Verstecken);
    if let Some(g) = app.try_state::<Geteilt>() {
        g.fenster.lock().unwrap().geschlossen();
    }
}

fn fenster_aktion(app: &AppHandle, a: Aktion) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    match a {
        // `show` without `set_focus` leaves the active app in front; on top so it is seen
        Aktion::Zeigen => {
            let _ = w.set_always_on_top(true);
            let _ = w.show();
        }
        Aktion::Verstecken => {
            let _ = w.hide();
        }
    }
}

/// Hands the state to the window and the menu bar.
fn melden(app: &AppHandle) {
    let g = app.state::<Geteilt>();
    let (ansicht, letzte) = {
        let z = g.zustand.lock().unwrap();
        (z.ansicht(), z.letzte())
    };
    let _ = app.emit("ansicht", &ansicht);
    *g.bild.lock().unwrap() = led_bild(&ansicht);

    let Some(tray) = app.tray_by_id("haupt") else {
        return;
    };
    let jetzt = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    // shortcut: the local clock, not Soll's `jetzt`; upgrade if clocks are seen to drift
    let titel = ansicht.laufend.as_ref().map(|l| {
        let minuten = (jetzt - l.beginn).max(0) / 60_000;
        format!("{}:{:02}", minuten / 60, minuten % 60)
    });
    let _ = tray.set_title(titel.as_deref());

    let stand = match ansicht.stempelung {
        Some(Stempelung::Arbeit) => "Arbeit",
        Some(Stempelung::Pause) => "Pause",
        Some(Stempelung::Aus) => "Nicht eingestempelt",
        None => "",
    };
    let stand = match &ansicht.laufend {
        Some(l) if stand.is_empty() => l.titel.clone(),
        Some(l) => format!("{stand} · {}", l.titel),
        None if stand.is_empty() => "openbuzz".into(),
        None => stand.into(),
    };
    let mut eintraege: Vec<(String, String, bool)> = vec![
        ("stand".into(), stand, false),
        ("geraet".into(), g.geraet.lock().unwrap().clone(), false),
    ];
    if let Some(f) = &ansicht.fehler {
        eintraege.push(("fehler".into(), f.clone(), false));
    }
    eintraege.push(("oeffnen".into(), "Fenster öffnen".into(), true));
    let gestempelt = !matches!(ansicht.stempelung, None | Some(Stempelung::Aus));
    eintraege.push((
        "kommen_gehen".into(),
        if gestempelt { "Gehen" } else { "Kommen" }.into(),
        ansicht.stempelung.is_some(),
    ));
    eintraege.push((
        "pause".into(),
        if ansicht.stempelung == Some(Stempelung::Pause) {
            "Pause beenden"
        } else {
            "Pause"
        }
        .into(),
        gestempelt,
    ));
    eintraege.push((
        "anhalten".into(),
        "Anhalten".into(),
        ansicht.laufend.is_some(),
    ));
    eintraege.push(("-".into(), String::new(), false));
    for (i, (text, laeuft)) in letzte.into_iter().enumerate() {
        let text = if laeuft { format!("● {text}") } else { text };
        eintraege.push((format!("letzte:{i}"), text, true));
    }
    eintraege.push(("-".into(), String::new(), false));
    // for this check item the third field is "checked"
    eintraege.push((
        "umkehren".into(),
        "Drehrichtung umkehren".into(),
        g.einstellungen.lock().unwrap().buzzer.drehrichtung_umkehren,
    ));
    eintraege.push(("einstellungen".into(), "Einstellungen …".into(), true));
    eintraege.push(("beenden".into(), "Beenden".into(), true));

    // compare under the lock, build outside it: building waits for the main thread, which may be
    // waiting for this lock in another `melden`
    {
        let mut alt = g.menue.lock().unwrap();
        if *alt == eintraege {
            return;
        }
        *alt = eintraege.clone();
    }
    if let Ok(menu) = menue_bauen(app, &eintraege) {
        let _ = tray.set_menu(Some(menu));
    }
}

/// One LED = working time, all LEDs = project time; blinking for errors (docs/entscheidungen.md).
fn led_bild(a: &Ansicht) -> Bild {
    if a.fehler.is_some() {
        return Bild::Fehler;
    }
    if let Some(l) = &a.laufend {
        // shortcut: Soll's colour stretched; step 3 replaces it by a table matched at the device
        return Bild::Laeuft(
            l.farbe
                .as_deref()
                .and_then(led::farbe)
                .unwrap_or(led::GRUNDFARBE),
        );
    }
    match a.stempelung {
        Some(Stempelung::Arbeit) => Bild::Eingestempelt,
        Some(Stempelung::Pause) => Bild::Pause,
        _ => Bild::Aus,
    }
}

fn geraet_meldung(app: &AppHandle, m: Meldung) {
    let g = app.state::<Geteilt>();
    let eingabe = match m {
        Meldung::Geste(Geste::Beruehrt) => {
            let a = g.fenster.lock().unwrap().beruehrt();
            if let Some(a) = a {
                fenster_aktion(app, a);
            }
            return;
        }
        Meldung::Geste(Geste::Losgelassen) => {
            g.fenster.lock().unwrap().losgelassen(Instant::now());
            if let Some(f) = g.fenster_faden.get() {
                f.unpark();
            }
            return;
        }
        Meldung::Geste(Geste::Drehen(schritte)) => {
            let umkehren = g.einstellungen.lock().unwrap().buzzer.drehrichtung_umkehren;
            Eingabe::Bewegen {
                schritte: if umkehren { -schritte } else { schritte },
            }
        }
        Meldung::Geste(Geste::Kurz) => Eingabe::Waehlen { index: None },
        Meldung::Geste(Geste::Lang) => Eingabe::KommenGehen,
        Meldung::Geste(Geste::Doppel) => Eingabe::Pause,
        m => {
            *g.geraet.lock().unwrap() = match m {
                Meldung::Verbunden => "Buzzer verbunden".into(),
                Meldung::Getrennt => "Kein Buzzer".into(),
                Meldung::Belegt(f) => format!("Buzzer belegt ({f})"),
                Meldung::Geste(_) => unreachable!(),
            };
            return melden(app);
        }
    };
    let bucht = eingeben(app, eingabe);
    g.fenster.lock().unwrap().buzzer(bucht, Instant::now());
}

fn menue_bauen(
    app: &AppHandle,
    eintraege: &[(String, String, bool)],
) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    for (id, text, an) in eintraege {
        if id == "-" {
            menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else if id == "umkehren" {
            menu.append(&CheckMenuItem::with_id(
                app,
                id,
                text,
                true,
                *an,
                None::<&str>,
            )?)?;
        } else {
            menu.append(&MenuItem::with_id(app, id, text, *an, None::<&str>)?)?;
        }
    }
    Ok(menu)
}

fn menue_ereignis(app: &AppHandle, id: &str) {
    let eingabe = match id {
        "oeffnen" => return fenster_zeigen(app),
        "einstellungen" => {
            fenster_zeigen(app);
            let _ = app.emit("einrichten", ());
            return;
        }
        "beenden" => {
            eprintln!("openbuzz: Beenden über das Menü");
            return app.exit(0);
        }
        "umkehren" => {
            let g = app.state::<Geteilt>();
            {
                let mut e = g.einstellungen.lock().unwrap();
                e.buzzer.drehrichtung_umkehren = !e.buzzer.drehrichtung_umkehren;
                let _ = einstellungen::speichern(&g.pfad, &e);
            }
            g.menue.lock().unwrap().clear(); // rebuild with the new tick
            return melden(app);
        }
        "kommen_gehen" => Eingabe::KommenGehen,
        "pause" => Eingabe::Pause,
        "anhalten" => Eingabe::Anhalten,
        _ => match id.strip_prefix("letzte:").and_then(|i| i.parse().ok()) {
            Some(index) => Eingabe::Letzte { index },
            None => return,
        },
    };
    eingeben(app, eingabe);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("geraet") => return geraet::diagnose(),
        Some("farben") => return geraet::farben(&args[1..]),
        _ => {}
    }
    tauri::Builder::default()
        // A second instance would make every knob press book twice: show the first one instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            fenster_zeigen(app)
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, e| {
                    if e.state() == ShortcutState::Pressed {
                        fenster_umschalten(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            ansicht,
            eingabe,
            einrichtung,
            einrichten
        ])
        .setup(|app| {
            let pfad = app.path().app_config_dir()?.join("einstellungen.json");
            let e = einstellungen::laden(&pfad);
            let client = (!e.server.is_empty())
                .then(|| einstellungen::token_lesen(&e.server))
                .flatten()
                .map(|t| soll::Client::neu(&e.server, &t));
            let eingerichtet = client.is_some();
            // a shortcut another program holds is no reason not to start
            if !e.kuerzel.is_empty() {
                let _ = app.global_shortcut().register(e.kuerzel.as_str());
            }
            let mut fenster = Fenster::default();
            fenster.nachlauf = Duration::from_millis(e.buzzer.nachlauf_ms);
            let mut zustand = Zustand::default();
            zustand.gemerkt = e.taetigkeiten.clone();
            let (tx, rx) = channel();
            app.manage(Geteilt {
                zustand: Mutex::new(zustand),
                auftraege: Mutex::new(tx),
                einstellungen: Mutex::new(e),
                pfad,
                eingerichtet: Mutex::new(eingerichtet),
                menue: Mutex::new(Vec::new()),
                bild: Arc::default(),
                geraet: Mutex::new("Kein Buzzer".into()),
                ende: Arc::default(),
                geraet_faden: Mutex::new(None),
                fenster_faden: std::sync::OnceLock::new(),
                fenster: Mutex::new(fenster),
            });
            // created only now: its page calls commands at once, which need the state above
            if let Some(f) = app.config().app.windows.first() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), f)?.build()?;
            }

            TrayIconBuilder::with_id("haupt")
                .icon(
                    app.default_window_icon()
                        .cloned()
                        .expect("icon in tauri.conf.json"),
                )
                .tooltip("openbuzz")
                .menu(&menue_bauen(
                    app.handle(),
                    &[("beenden".into(), "Beenden".into(), true)],
                )?)
                .on_menu_event(|app, event| menue_ereignis(app, event.id.as_ref()))
                .build(app)?;

            let handle = app.handle().clone();
            std::thread::spawn(move || {
                abfrage::laufen(rx, client, |runde| {
                    handle
                        .state::<Geteilt>()
                        .zustand
                        .lock()
                        .unwrap()
                        .runde(runde);
                    melden(&handle);
                })
            });
            let g = app.state::<Geteilt>();
            let (bild, ende, handle) = (g.bild.clone(), g.ende.clone(), app.handle().clone());
            let schlaf = Arc::new(AtomicBool::new(false));
            #[cfg(target_os = "macos")]
            geraet::schlaf_beobachten(schlaf.clone());
            *g.geraet_faden.lock().unwrap() = Some(std::thread::spawn(move || {
                let zeiten = || {
                    let b = handle
                        .state::<Geteilt>()
                        .einstellungen
                        .lock()
                        .unwrap()
                        .buzzer;
                    geraet::Zeiten {
                        lang: Duration::from_millis(b.lang_ms),
                        doppel: Duration::from_millis(b.doppel_ms),
                    }
                };
                geraet::laufen(bild, ende, schlaf, zeiten, |m| geraet_meldung(&handle, m))
            }));
            // hides the window when letting go of the knob calls for it
            let handle = app.handle().clone();
            let faden = std::thread::spawn(move || {
                loop {
                    let g = handle.state::<Geteilt>();
                    let (a, wartet) = {
                        let mut f = g.fenster.lock().unwrap();
                        (f.zeit(Instant::now()), f.wartet())
                    };
                    if let Some(a) = a {
                        fenster_aktion(&handle, a);
                    }
                    if wartet {
                        std::thread::sleep(Duration::from_millis(50));
                    } else {
                        std::thread::park();
                    }
                }
            });
            let _ = g.fenster_faden.set(faden.thread().clone());
            if !eingerichtet {
                fenster_zeigen(app.handle());
            }
            Ok(())
        })
        // closing the window only hides it; the program lives in the menu bar
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
                w.state::<Geteilt>().fenster.lock().unwrap().geschlossen();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building openbuzz")
        .run(|app, e| {
            // why the program ends, to find out about unexpected quits
            if let RunEvent::ExitRequested { code, .. } = &e {
                eprintln!("openbuzz: Beenden angefordert (code {code:?})");
            }
            // LEDs off before the program ends
            if let RunEvent::Exit = e {
                // without "Beenden angefordert" before it: macOS ended the app (Cmd+Q, Dock, logout)
                eprintln!("openbuzz: Ende der Ereignisschleife");
                let g = app.state::<Geteilt>();
                g.ende.store(true, Ordering::Relaxed);
                if let Some(f) = g.geraet_faden.lock().unwrap().take() {
                    let _ = f.join();
                }
            }
        });
}
