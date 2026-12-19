// The window only sends inputs and draws what the core reports (docs/plan.md, "Aufbau").

// an unexpected error shows in the window instead of leaving it blank
const absturz = (text) => {
  const p = document.createElement("p");
  p.id = "absturz";
  p.setAttribute("role", "alert");
  p.textContent = `Fehler im Fenster: ${text}`;
  document.body.prepend(p);
};
window.addEventListener("error", (e) => absturz(e.message));
window.addEventListener("unhandledrejection", (e) => absturz(e.reason?.message ?? e.reason));
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
let ansicht = null;

const eingabe = (e) => invoke("eingabe", { eingabe: e });

const uhrzeit = (ms) =>
  new Date(ms).toLocaleTimeString("de-DE", { hour: "numeric", minute: "2-digit" });

const dauer = (ab) => {
  const s = Math.max(0, Math.floor((Date.now() - ab) / 1000));
  const zwei = (n) => String(n).padStart(2, "0");
  return `${Math.floor(s / 3600)}:${zwei(Math.floor(s / 60) % 60)}:${zwei(s % 60)}`;
};

const punkt = (farbe) => {
  const p = document.createElement("span");
  p.className = "punkt";
  if (farbe) p.style.background = farbe;
  return p;
};

function kopf() {
  const a = ansicht;
  const seit = a.seit ? ` seit ${uhrzeit(a.seit)}` : "";
  $("stand").textContent =
    { arbeit: `Arbeit${seit}`, pause: `Pause${seit}`, aus: "Nicht eingestempelt" }[a.stempelung] ??
    "";
  const l = $("laufend");
  if (!a.laufend) {
    const leer = document.createElement("span");
    leer.className = "leer";
    leer.textContent = "Keine Stoppuhr";
    l.replaceChildren(leer);
    return;
  }
  const text = document.createElement("div");
  text.className = "text";
  const titel = document.createElement("div");
  titel.className = "titel";
  titel.textContent = a.laufend.titel;
  const zusatz = document.createElement("div");
  zusatz.className = "zusatz";
  zusatz.textContent = a.laufend.zusatz;
  text.append(titel, zusatz);
  const d = document.createElement("span");
  d.className = "dauer";
  d.textContent = dauer(a.laufend.beginn);
  l.replaceChildren(punkt(a.laufend.farbe), text, d);
}

function zeichnen() {
  const a = ansicht;
  if (!a) return;
  kopf();
  const gestempelt = a.stempelung === "arbeit" || a.stempelung === "pause";
  $("kommen-gehen").textContent = gestempelt ? "Gehen" : "Kommen";
  $("kommen-gehen").disabled = a.beschaeftigt || !a.stempelung;
  $("pause").textContent = a.stempelung === "pause" ? "Pause beenden" : "Pause";
  $("pause").disabled = a.beschaeftigt || !gestempelt;

  $("fehler").hidden = !a.fehler;
  $("fehler").textContent = a.fehler ?? "";

  $("liste-titel").hidden = a.taetigkeitFuer == null;
  $("liste-titel").querySelector("span").textContent = `Tätigkeit für ${a.taetigkeitFuer ?? ""}`;
  if ($("filter").value !== a.filter) $("filter").value = a.filter;

  const liste = $("liste");
  liste.replaceChildren(
    ...a.zeilen.map((z, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", i === a.auswahl);
      const text = document.createElement("div");
      text.className = "text";
      const titel = document.createElement("div");
      titel.className = "titel";
      titel.textContent = z.titel;
      const zusatz = document.createElement("div");
      zusatz.className = "zusatz";
      zusatz.textContent = z.zusatz;
      text.append(titel, zusatz);
      li.append(punkt(z.farbe), text);
      if (z.laeuft) {
        const stopp = document.createElement("button");
        stopp.className = "stopp";
        stopp.type = "button";
        stopp.textContent = "Stopp";
        stopp.disabled = a.beschaeftigt;
        li.append(stopp);
      }
      li.addEventListener("click", () => eingabe({ art: "waehlen", index: i }));
      return li;
    }),
  );
  liste.children[a.auswahl]?.scrollIntoView({ block: "nearest" });
}

// the defaults of the knob's settings (einstellungen::Buzzer)
const STANDARD = { nachlaufMs: 2000, langMs: 1000, doppelMs: 300, drehrichtungUmkehren: false };
const KUERZEL = "Ctrl+Alt+B";

function buzzerZeigen(b) {
  $("nachlauf").value = b.nachlaufMs / 1000;
  $("lang").value = b.langMs / 1000;
  $("doppel").value = b.doppelMs;
  $("umkehren").checked = b.drehrichtungUmkehren;
}

async function einrichtenZeigen(abbrechbar) {
  const e = await invoke("einrichtung");
  $("server").value = e.server;
  $("token").value = "";
  $("token").required = !e.eingerichtet;
  $("token-hinweis").textContent = e.eingerichtet
    ? "Leer lassen, um den gespeicherten Zugang zu behalten."
    : "Anlegen in Soll unter Einstellungen → Zugänge zur API.";
  buzzerZeigen(e.buzzer);
  $("kuerzel").value = e.kuerzel;
  $("einrichten-fehler").hidden = true;
  $("abbrechen").hidden = !abbrechbar;
  $("buchen").hidden = true;
  $("einrichten").hidden = false;
  (e.server ? $("token") : $("server")).focus();
  $("einrichten").scrollTop = 0;
}

function buchenZeigen() {
  $("einrichten").hidden = true;
  $("buchen").hidden = false;
  $("filter").focus();
}

$("einrichten").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const knopf = ev.submitter;
  knopf.disabled = true;
  try {
    await invoke("einrichten", {
      server: $("server").value,
      token: $("token").value,
      buzzer: {
        nachlaufMs: Math.round(Number($("nachlauf").value) * 1000),
        langMs: Math.round(Number($("lang").value) * 1000),
        doppelMs: Math.round(Number($("doppel").value)),
        drehrichtungUmkehren: $("umkehren").checked,
      },
      kuerzel: $("kuerzel").value,
    });
    buchenZeigen();
  } catch (f) {
    $("einrichten-fehler").textContent = f;
    $("einrichten-fehler").hidden = false;
  } finally {
    knopf.disabled = false;
  }
});
$("abbrechen").addEventListener("click", buchenZeigen);
$("standard").addEventListener("click", () => {
  buzzerZeigen(STANDARD);
  $("kuerzel").value = KUERZEL;
});

$("kommen-gehen").addEventListener("click", () => eingabe({ art: "kommenGehen" }));
$("pause").addEventListener("click", () => eingabe({ art: "pause" }));
$("zurueck").addEventListener("click", () => eingabe({ art: "zurueck" }));
$("filter").addEventListener("input", (ev) => eingabe({ art: "filter", text: ev.target.value }));
$("filter").addEventListener("keydown", (ev) => {
  const taste = {
    ArrowDown: { art: "bewegen", schritte: 1 },
    ArrowUp: { art: "bewegen", schritte: -1 },
    Enter: { art: "waehlen", index: null },
    Escape: { art: "zurueck" },
  }[ev.key];
  if (!taste) return;
  ev.preventDefault();
  eingabe(taste);
});

// clicks keep the focus in the search field, so keys keep working after the mouse
$("buchen").addEventListener("mousedown", (ev) => {
  if (ev.target !== $("filter")) ev.preventDefault();
});
window.addEventListener("focus", () => {
  if (!$("buchen").hidden) $("filter").focus();
});

listen("ansicht", (ev) => {
  ansicht = ev.payload;
  zeichnen();
});
listen("einrichten", () => einrichtenZeigen(true));
setInterval(() => ansicht && kopf(), 1000);

(async () => {
  ansicht = await invoke("ansicht");
  zeichnen();
  const e = await invoke("einrichtung");
  if (e.eingerichtet) buchenZeigen();
  else einrichtenZeigen(false);
})();
