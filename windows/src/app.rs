//! The app: one main window, a card that shows what the computer plays (Listen), a bar for voice typing, and the icon
//! by the clock. The pages in `ui` only draw; what happens is decided here.

use crate::hold::Action;
use crate::transcriber::{Heard, Transcriber, load};
use crate::os::audio::{Capture, Problem, Source};
use crate::os::place::{self, Rect};
use crate::os::{keys, typing};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use tinyasr::Models;

static SPEECH: &[u8] = include_bytes!("../models/ka-hy.tzf");
static DETECTOR: &[u8] = include_bytes!("../models/silero_vad.onnx");

/// Enough for a long call; what is older leaves the card.
const CARD_TEXT: usize = 12_000;
/// Unless it was resized.
const CARD_WIDTH: f64 = 456.0;
const CARD_LEAST: (f64, f64) = (320.0, 116.0);
const BAR: (f64, f64) = (560.0, 108.0);

fn models() -> Result<Arc<Models>, String> {
    static MODELS: OnceLock<Result<Arc<Models>, String>> = OnceLock::new();
    MODELS.get_or_init(|| load(SPEECH, DETECTOR)).clone()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// "ka" or "en"; empty: the language of the system.
    lang: String,
    key: u32,
    /// The left and bottom edge of the card.
    card: Option<(i32, i32)>,
    card_width: f64,
    /// None: as tall as its text, up to some lines.
    card_height: Option<f64>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { lang: String::new(), key: keys::DEFAULT, card: None, card_width: CARD_WIDTH, card_height: None }
    }
}

/// What the main window shows besides the dictated text.
#[derive(Clone, Serialize)]
struct Shared {
    lang: String,
    key: u32,
    key_name: String,
    listening: bool,
    dictating: bool,
    /// Whether the card has the height that someone gave it.
    card_sized: bool,
}

#[derive(Clone, Default, Serialize)]
struct Card {
    /// loading, ready, live, nospeech, error
    mood: &'static str,
    error: Option<Trouble>,
    text: String,
    live: String,
}

#[derive(Clone, Default, Serialize)]
struct Bar {
    /// loading, listening, finishing, nospeech, copied, error
    mood: &'static str,
    error: Option<Trouble>,
    text: String,
}

#[derive(Clone, Serialize)]
struct Dictated {
    /// live, final, error, ended
    what: &'static str,
    text: String,
    error: Option<Trouble>,
}

#[derive(Clone, Serialize)]
struct Trouble {
    /// microphone, nomicrophone, nosound, notallowed (the sound of other programs), other
    why: &'static str,
    detail: String,
}

fn trouble(problem: Problem, source: Source) -> Trouble {
    let (why, detail) = match problem {
        Problem::NotAllowed if source == Source::Microphone => ("microphone", String::new()),
        Problem::NoDevice if source == Source::Microphone => ("nomicrophone", String::new()),
        Problem::NoDevice => ("nosound", String::new()),
        Problem::NotAllowed if cfg!(target_os = "macos") => ("notallowed", String::new()),
        Problem::NotAllowed => ("other", "0x80070005".into()),
        Problem::Other(detail) => ("other", detail),
    };
    Trouble { why, detail }
}

struct Listening {
    id: u32,
    _capture: Capture,
    transcriber: Arc<Transcriber>,
    /// Text from before this clear is still arriving: ignore it.
    clearing: Option<u32>,
}

struct Speaking {
    id: u32,
    capture: Option<Capture>,
    cancelled: bool,
}

#[derive(Default)]
struct State {
    settings: Settings,
    listening: Option<Listening>,
    card: Card,
    /// Several can be open: the last words of one are still being written while the next is spoken. The last one has the bar.
    typing: Vec<Speaking>,
    bar: Bar,
    /// What was typed last, only on a Mac: it does not tell a program whether the text really arrived.
    typed: String,
    dictating: Option<Speaking>,
    /// Where the card and the mouse were when someone began to drag its edge.
    resizing: Option<(Rect, (i32, i32))>,
}

struct App {
    handle: AppHandle,
    file: PathBuf,
    /// Never held while something is asked of a window: that waits for the main thread, which may wait for this.
    state: Mutex<State>,
    main: WebviewWindow,
    main_handle: isize,
    card: isize,
    bar: isize,
    tray: OnceLock<Tray>,
    next: AtomicU32,
}

struct Tray {
    icon: TrayIcon,
    listen: CheckMenuItem<Wry>,
    dictate: MenuItem<Wry>,
    typing: MenuItem<Wry>,
    last: MenuItem<Wry>,
    open: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

type Livena<'a> = tauri::State<'a, Started>;

/// The pages load, and ask for things, while the windows are still being made: whoever asks early waits for the app here.
/// Never from the main thread, which makes it.
#[derive(Default)]
struct Started(OnceLock<Arc<App>>);
impl std::ops::Deref for Started {
    type Target = Arc<App>;
    fn deref(&self) -> &Arc<App> {
        self.0.wait()
    }
}

impl App {
    fn id(&self) -> u32 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    fn save(&self) {
        let s = self.state.lock().unwrap().settings.clone();
        if let (Some(folder), Ok(text)) = (self.file.parent(), serde_json::to_string_pretty(&s)) {
            let _ = std::fs::create_dir_all(folder);
            let _ = std::fs::write(&self.file, text);
        }
    }

    fn shared(&self) -> Shared {
        let s = self.state.lock().unwrap();
        Shared {
            lang: s.settings.lang.clone(),
            key: s.settings.key,
            key_name: keys::name(s.settings.key).unwrap_or_default(),
            listening: s.listening.is_some(),
            dictating: s.dictating.is_some(),
            card_sized: s.settings.card_height.is_some(),
        }
    }

    fn tell_shared(&self) {
        let shared = self.shared();
        if let Some(t) = self.tray.get() {
            let ka = shared.lang == "ka";
            let _ = t.listen.set_checked(shared.listening);
            let _ = t.listen.set_text(if ka { "მოსმენა" } else { "Listen" });
            let _ = t.dictate.set_text(if ka { "კარნახი" } else { "Dictate" });
            let typing = if ka { "ხმოვანი აკრეფა" } else { "Voice typing" };
            let _ = t.typing.set_text(if cfg!(target_os = "macos") { typing.to_string() } else { format!("{typing}\t{}", shared.key_name) });
            let _ = t.last.set_text(if ka { "ბოლო ტექსტის კოპირება" } else { "Copy the last text" });
            let _ = t.open.set_text(if ka { "Livena-ს გახსნა" } else { "Open Livena" });
            let _ = t.quit.set_text(if ka { "გამოსვლა" } else { "Quit" });
            let _ = t.icon.set_icon(Some(if shared.listening { tauri::include_image!("icons/tray-on.png") } else { tauri::include_image!("icons/tray.png") }));
        }
        let _ = self.handle.emit("shared", shared);
    }

    fn tell_card(&self) {
        let card = self.state.lock().unwrap().card.clone();
        let _ = self.handle.emit_to("card", "card", card);
    }

    fn tell_bar(&self) {
        let bar = self.state.lock().unwrap().bar.clone();
        let _ = self.handle.emit_to("bar", "bar", bar);
    }

    fn show_main(&self, page: Option<&str>) {
        let _ = self.main.unminimize();
        let _ = self.main.show();
        let _ = self.main.set_focus();
        if let Some(p) = page {
            let _ = self.handle.emit_to("main", "page", p);
        }
    }

    // ---- Listen

    fn listen(self: &Arc<Self>, on: bool) {
        let (id, app) = (self.id(), self.clone());
        if !on {
            let was = self.state.lock().unwrap().listening.take();
            if was.is_some() {
                self.remember_card();
            }
            drop(was);
            place::hide(self.card);
            return self.tell_shared();
        }
        if self.state.lock().unwrap().listening.is_some() {
            return;
        }
        self.state.lock().unwrap().card = Card { mood: "loading", ..Card::default() };
        self.tell_card();
        self.place_card();
        place::show(self.card);
        std::thread::spawn(move || {
            let models = match models() {
                Ok(m) => m,
                Err(e) => return app.card_failed(Trouble { why: "other", detail: e }),
            };
            let (a, b) = (app.clone(), app.clone());
            let mut s = app.state.lock().unwrap();
            if s.listening.is_some() {
                return;
            }
            let transcriber = Arc::new(Transcriber::new(models, move |h| a.card_heard(id, h)));
            let to = transcriber.clone();
            let capture = Capture::start(Source::Computer, move |x| to.push(x), move |p| b.card_failed(trouble(p, Source::Computer)));
            s.listening = Some(Listening { id, _capture: capture, transcriber, clearing: None });
            if s.card.mood == "loading" {
                s.card.mood = "ready";
            }
            drop(s);
            app.tell_card();
            app.tell_shared();
        });
    }

    fn card_failed(&self, t: Trouble) {
        let mut s = self.state.lock().unwrap();
        s.card.mood = "error";
        s.card.error = Some(t);
        s.card.live.clear();
        drop(s);
        self.tell_card();
    }

    fn card_heard(&self, id: u32, heard: Heard) {
        {
            let mut s = self.state.lock().unwrap();
            let State { listening, card, .. } = &mut *s;
            let Some(l) = listening.as_mut().filter(|l| l.id == id) else { return };
            if let Heard::Cleared(n) = heard {
                if l.clearing == Some(n) {
                    l.clearing = None;
                }
                return;
            }
            // "notallowed" is only a guess: words prove it wrong, or it was allowed by now.
            if l.clearing.is_some() || card.mood == "error" && (card.error.as_ref().is_none_or(|e| e.why != "notallowed") || heard == Heard::NoSpeech) {
                return;
            }
            match heard {
                Heard::Live(text) => {
                    card.live = text;
                    card.mood = "live";
                }
                Heard::Final { text, after_pause } => {
                    if !card.text.is_empty() {
                        card.text.push(if after_pause { '\n' } else { ' ' });
                    }
                    card.text.push_str(&text);
                    card.live.clear();
                    card.mood = "ready";
                    if card.text.len() > CARD_TEXT {
                        let from = card.text.char_indices().map(|c| c.0).find(|i| *i >= card.text.len() - CARD_TEXT).unwrap_or(0);
                        let from = card.text[from..].find([' ', '\n']).map_or(from, |n| from + n + 1);
                        card.text.drain(..from);
                    }
                }
                Heard::NoSpeech => {
                    card.live.clear();
                    card.mood = "nospeech";
                }
                Heard::Cleared(_) | Heard::Closed => return,
            }
        }
        self.tell_card();
    }

    fn clear_card(&self) {
        let n = self.id();
        {
            let mut s = self.state.lock().unwrap();
            s.card.text.clear();
            s.card.live.clear();
            if s.card.mood != "error" {
                s.card.mood = "ready";
            }
            if let Some(l) = s.listening.as_mut() {
                l.clearing = Some(n);
                l.transcriber.clear(n);
            }
        }
        self.tell_card();
    }

    fn place_card(&self) {
        let (saved, width, height) = {
            let s = &self.state.lock().unwrap().settings;
            (s.card, s.card_width, s.card_height)
        };
        let now = place::where_is(self.card).h;
        let size = |s: &place::Screen| (((width * s.scale) as i32).min(s.free.w), height.map_or(now, |h| (h * s.scale) as i32).min(s.free.h));
        // Where it was, if a part that can be dragged is still on a screen.
        let r = match saved.and_then(|(x, bottom)| place::screen_at(x + 60, bottom - 30).map(|s| (x, bottom, s))) {
            Some((x, bottom, s)) => {
                let (w, h) = size(&s);
                Rect { x, y: (bottom - h).max(s.free.y), w, h }
            }
            None => {
                let s = place::screen_of(self.main_handle);
                let ((w, h), gap) = (size(&s), (24.0 * s.scale) as i32);
                Rect { x: s.free.x + s.free.w - w - gap, y: s.free.y + s.free.h - h - gap, w, h }
            }
        };
        place::put(self.card, r);
    }

    fn remember_card(&self) {
        let r = place::where_is(self.card);
        self.state.lock().unwrap().settings.card = Some((r.x, r.y + r.h));
        self.save();
    }

    /// As tall as its text. The edge that is closer to an edge of the screen stays where it is.
    fn card_height(&self, height: f64) {
        let width = {
            let s = &self.state.lock().unwrap().settings;
            if s.card_height.is_some() {
                return;
            }
            s.card_width
        };
        let (r, s) = (place::where_is(self.card), place::screen_of(self.card));
        let h = (height * s.scale).ceil() as i32;
        let low = r.y + r.h / 2 > s.free.y + s.free.h / 2;
        let y = if low { r.y + r.h - h } else { r.y };
        let new = Rect { y: y.max(s.free.y), w: (width * s.scale) as i32, h, ..r };
        if new != r {
            place::put(self.card, new);
        }
    }

    /// Dragging an edge or corner, "n" to "nw". Sideways changes only the width, so the height still follows the text.
    fn resize_card(&self, edge: &str, what: &str) {
        if what == "end" {
            if self.state.lock().unwrap().resizing.take().is_some() {
                self.remember_card();
            }
            return;
        }
        let (r, s, mouse) = (place::where_is(self.card), place::screen_of(self.card), place::mouse());
        let mut state = self.state.lock().unwrap();
        if what == "start" {
            state.resizing = Some((r, mouse));
            return;
        }
        let Some((from, at)) = state.resizing else { return };
        let least = ((CARD_LEAST.0 * s.scale) as i32, (CARD_LEAST.1 * s.scale) as i32);
        let new = r.dragged(from, edge, (mouse.0 - at.0, mouse.1 - at.1), least, s.free);
        state.settings.card_width = new.w as f64 / s.scale;
        let first = state.settings.card_height.is_none();
        let tall = edge.contains(['n', 's']);
        if tall {
            state.settings.card_height = Some(new.h as f64 / s.scale);
        }
        drop(state);
        place::put(self.card, new);
        if tall && first {
            self.tell_shared();
        }
    }

    /// Back to the height of its text.
    fn fit_card(&self) {
        self.state.lock().unwrap().settings.card_height = None;
        self.save();
        self.tell_shared();
    }

    // ---- Voice typing

    fn key(self: &Arc<Self>, action: Action) {
        match action {
            Action::Start => self.type_start(),
            Action::Finish => {
                {
                    let mut s = self.state.lock().unwrap();
                    let Some(t) = s.typing.last_mut().filter(|t| !t.cancelled) else { return };
                    t.capture = None;
                    if s.bar.mood == "listening" || s.bar.mood == "loading" {
                        s.bar.mood = "finishing";
                    }
                }
                self.tell_bar();
            }
            Action::Cancel => {
                {
                    let mut s = self.state.lock().unwrap();
                    let Some(t) = s.typing.last_mut() else { return };
                    t.capture = None;
                    t.cancelled = true;
                }
                place::hide(self.bar);
            }
            Action::Tap => {}
        }
    }

    fn type_start(self: &Arc<Self>) {
        let id = self.id();
        let into = typing::target();
        {
            let mut s = self.state.lock().unwrap();
            if s.dictating.is_some() {
                return; // it is already writing down what is said
            }
            s.typing.push(Speaking { id, capture: None, cancelled: false });
            s.bar = Bar { mood: "loading", ..Bar::default() };
        }
        self.tell_bar();
        let screen = place::screen_for(into);
        let (w, h) = ((BAR.0 * screen.scale) as i32, (BAR.1 * screen.scale) as i32);
        let f = screen.free;
        place::put(self.bar, Rect { x: f.x + (f.w - w) / 2, y: f.y + f.h - h - (28.0 * screen.scale) as i32, w, h });
        place::show(self.bar);

        let app = self.clone();
        std::thread::spawn(move || {
            let models = match models() {
                Ok(m) => m,
                Err(e) => return app.type_failed(id, Trouble { why: "other", detail: e }),
            };
            let (a, b) = (app.clone(), app.clone());
            let mut said = String::new();
            let transcriber = Transcriber::new(models, move |h| a.type_heard(id, into, &mut said, h));
            let mut s = app.state.lock().unwrap();
            // Let go while the model was loading: then nothing was recorded, and this ends it.
            if s.bar.mood != "loading" || s.typing.last().is_none_or(|t| t.id != id) {
                return;
            }
            let capture = Capture::start(Source::Microphone, move |x| transcriber.push(x), move |p| b.type_failed(id, trouble(p, Source::Microphone)));
            s.typing.last_mut().expect("just seen").capture = Some(capture);
            s.bar.mood = "listening";
            drop(s);
            app.tell_bar();
        });
    }

    fn type_heard(&self, id: u32, into: isize, said: &mut String, heard: Heard) {
        let show = |text: String| {
            let mut s = self.state.lock().unwrap();
            if s.typing.last().is_some_and(|t| t.id == id) {
                s.bar.text = text;
                drop(s);
                self.tell_bar();
            }
        };
        let joined = |said: &str, more: &str| if said.is_empty() { more.to_string() } else { format!("{said} {more}") };
        match heard {
            Heard::Live(text) => show(joined(said, &text)),
            Heard::Final { text, .. } => {
                *said = joined(said, &text);
                show(said.clone());
            }
            Heard::NoSpeech | Heard::Cleared(_) => {}
            Heard::Closed => {
                let failed = {
                    let s = self.state.lock().unwrap();
                    let Some(t) = s.typing.iter().find(|t| t.id == id) else { return };
                    if t.cancelled {
                        drop(s);
                        return self.type_end(id, None);
                    }
                    s.bar.mood == "error" && s.typing.last().is_some_and(|t| t.id == id)
                };
                if said.is_empty() {
                    return self.type_end(id, Some(if failed { "error" } else { "nospeech" }));
                }
                // The space is for what is typed next.
                if typing::type_text(&format!("{said} "), into) {
                    if cfg!(target_os = "macos") {
                        self.state.lock().unwrap().typed = said.clone();
                    }
                    self.type_end(id, None);
                } else {
                    self.copy(said);
                    self.type_end(id, Some("copied"));
                }
            }
        }
    }

    fn type_failed(&self, id: u32, t: Trouble) {
        {
            let mut s = self.state.lock().unwrap();
            if s.typing.last().is_none_or(|t| t.id != id) {
                return;
            }
            s.bar.mood = "error";
            s.bar.error = Some(t);
        }
        self.tell_bar();
    }

    /// The bar goes away, after a last word to read if there is one.
    fn type_end(&self, id: u32, last: Option<&'static str>) {
        {
            let mut s = self.state.lock().unwrap();
            let newest = s.typing.last().is_some_and(|t| t.id == id);
            s.typing.retain(|t| t.id != id);
            if !newest {
                return;
            }
            if let Some(mood) = last {
                s.bar.mood = mood;
            }
        }
        self.tell_bar();
        if let Some(mood) = last {
            std::thread::sleep(Duration::from_millis(if mood == "nospeech" { 1200 } else { 4500 }));
        }
        if self.state.lock().unwrap().typing.is_empty() {
            place::hide(self.bar);
        }
    }

    // ---- Dictate

    fn dictate(self: &Arc<Self>, on: bool) {
        if !on {
            if let Some(d) = self.state.lock().unwrap().dictating.as_mut() {
                d.capture = None;
                d.cancelled = true; // here: do not start any more
            }
            return;
        }
        let id = self.id();
        {
            let mut s = self.state.lock().unwrap();
            if s.dictating.is_some() || !s.typing.is_empty() {
                return;
            }
            s.dictating = Some(Speaking { id, capture: None, cancelled: false });
        }
        self.tell_shared();
        let app = self.clone();
        std::thread::spawn(move || {
            let say = |app: &App, what, text, error| {
                let _ = app.handle.emit_to("main", "dictated", Dictated { what, text, error });
            };
            let (a, b) = (app.clone(), app.clone());
            let models = match models() {
                Ok(m) => m,
                Err(e) => {
                    app.state.lock().unwrap().dictating = None;
                    say(&app, "error", String::new(), Some(Trouble { why: "other", detail: e }));
                    return app.tell_shared();
                }
            };
            let transcriber = Transcriber::new(models, move |h| match h {
                Heard::Live(text) => say(&a, "live", text, None),
                Heard::Final { text, .. } => say(&a, "final", text, None),
                Heard::NoSpeech | Heard::Cleared(_) => {}
                Heard::Closed => {
                    a.state.lock().unwrap().dictating = None;
                    say(&a, "ended", String::new(), None);
                    a.tell_shared();
                }
            });
            let mut s = app.state.lock().unwrap();
            let Some(d) = s.dictating.as_mut().filter(|d| !d.cancelled) else { return };
            let failed = move |p| say(&b, "error", String::new(), Some(trouble(p, Source::Microphone)));
            d.capture = Some(Capture::start(Source::Microphone, move |x| transcriber.push(x), failed));
        });
    }

    fn copy(&self, text: &str) {
        if let Err(e) = crate::os::clipboard::copy(text) {
            eprintln!("copy: {e}");
        }
    }
}

// ---- What the pages can ask for. All `async`, so that none runs on the main thread.

#[tauri::command(async)]
fn shared(app: Livena) -> Shared {
    app.shared()
}
#[tauri::command(async)]
fn card(app: Livena) -> Card {
    app.state.lock().unwrap().card.clone()
}
#[tauri::command(async)]
fn bar(app: Livena) -> Bar {
    app.state.lock().unwrap().bar.clone()
}
#[tauri::command(async)]
fn set_lang(app: Livena, lang: String) {
    if lang == "ka" || lang == "en" {
        app.state.lock().unwrap().settings.lang = lang;
        app.save();
        app.tell_shared();
    }
}
#[tauri::command(async)]
fn listen(app: Livena, on: bool) {
    app.listen(on);
}
#[tauri::command(async)]
fn clear_card(app: Livena) {
    app.clear_card();
}
#[tauri::command(async)]
fn card_height(app: Livena, height: f64) {
    app.card_height(height.clamp(40.0, 700.0));
}
#[tauri::command(async)]
fn resize_card(app: Livena, edge: String, what: String) {
    app.resize_card(&edge, &what);
}
#[tauri::command(async)]
fn fit_card(app: Livena) {
    app.fit_card();
}
#[tauri::command(async)]
fn dictate(app: Livena, on: bool) {
    app.dictate(on);
}
#[tauri::command(async)]
fn copy(app: Livena, text: String) {
    app.copy(&text);
}
/// Waits for a key or a combination; the page hears "picked" with its name, an empty one if it cannot be used, or null if
/// Esc was pressed.
#[tauri::command(async)]
fn pick_key(app: Livena, on: bool) {
    if !on {
        return keys::pick_nothing();
    }
    let app = Arc::clone(&app);
    keys::pick(move |choice| {
        let name = choice.map(|key| keys::name(key).unwrap_or_default());
        if let Some(key) = choice.filter(|_| name.as_ref().is_some_and(|n| !n.is_empty())) {
            app.state.lock().unwrap().settings.key = key;
            keys::use_key(key);
            app.save();
            app.tell_shared();
        }
        let _ = app.handle.emit_to("main", "picked", name);
    });
}
/// What the user still has to allow for voice typing. None: nothing ever, on Windows.
#[tauri::command(async)]
fn allowed() -> Option<serde_json::Value> {
    #[cfg(target_os = "macos")]
    return serde_json::to_value(crate::os::allow::allowed()).ok();
    #[cfg(windows)]
    None
}
#[tauri::command(async)]
fn ask(what: String) {
    #[cfg(target_os = "macos")]
    crate::os::allow::ask(&what);
    #[cfg(windows)]
    let _ = what;
}
#[tauri::command(async)]
fn window(app: Livena, what: String) {
    let _ = match what.as_str() {
        "minimize" => app.main.minimize(),
        "maximize" if app.main.is_maximized().unwrap_or(false) => app.main.unmaximize(),
        "maximize" => app.main.maximize(),
        _ => app.main.close(),
    };
}

// ---- Start

pub fn run() {
    let Some(first) = crate::os::once::first() else { return };
    let done = tauri::Builder::default()
        .manage(Started::default())
        // Otherwise the window library reads the keyboard while a window of ours is in front, and `keys` then gets nothing.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .invoke_handler(tauri::generate_handler![shared, card, bar, set_lang, listen, clear_card, card_height, resize_card, fit_card, dictate, copy, pick_key, allowed, ask, window])
        .setup(move |tauri| {
            let handle = tauri.handle().clone();
            let app = Arc::new(start(&handle)?);
            let _ = app.tray.set(tray(&handle, &app)?);
            let _ = handle.state::<Started>().0.set(app.clone());
            app.tell_shared();
            std::thread::spawn(models); // so that the first use does not wait
            let (a, b) = (app.clone(), app.clone());
            let key = app.state.lock().unwrap().settings.key;
            keys::watch(key, move |action| a.key(action));
            first.when_started_again(move || b.show_main(None));
            app.main.show()?;
            Ok(())
        })
        .build(tauri::generate_context!());
    let e = match done {
        Ok(app) => {
            return app.run(|_handle, _event| {
                // Its icon in the Dock was clicked, or it was opened again.
                #[cfg(target_os = "macos")]
                if let tauri::RunEvent::Reopen { .. } = _event
                    && let Some(app) = _handle.state::<Started>().0.get()
                {
                    app.show_main(None);
                }
            });
        }
        Err(e) => e,
    };
    if cfg!(windows) {
        crate::os::once::complain(&format!(
            "Livena could not start.\n\nIt needs Microsoft Edge WebView2, which Windows 11 has. On Windows 10 it can be installed from Microsoft's site.\n\n{e}"
        ));
    } else {
        crate::os::once::complain(&format!("Livena could not start.\n\n{e}"));
    }
}

fn start(handle: &AppHandle) -> tauri::Result<App> {
    let file = handle.path().app_config_dir()?.join("settings.json");
    let mut settings: Settings = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if keys::name(settings.key).is_none() {
        settings.key = keys::DEFAULT;
    }
    if settings.lang != "ka" && settings.lang != "en" {
        settings.lang = if crate::os::once::is_georgian() { "ka" } else { "en" }.into();
    }
    let build = |name: &str, page: &str| WebviewWindowBuilder::new(handle, name, WebviewUrl::App(page.into())).title("Livena").decorations(false).visible(false).accept_first_mouse(true);
    let main = build("main", "index.html").inner_size(720.0, 560.0).min_inner_size(620.0, 520.0).center();
    // A Mac has its own three buttons, on the left. They lie over the page.
    #[cfg(target_os = "macos")]
    let main = main.decorations(true).title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(18.0, 24.0));
    let main = main.build()?;
    let card = build("card", "card.html").inner_size(CARD_WIDTH, 64.0).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true).resizable(false).focused(false).build()?;
    let bar = build("bar", "bar.html").inner_size(BAR.0, BAR.1).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true).resizable(false).focused(false).focusable(false).build()?;
    let (main_handle, card, bar) = (place::handle(&main)?, place::handle(&card)?, place::handle(&bar)?);
    #[cfg(target_os = "macos")]
    for w in [card, bar] {
        place::float(w);
    }
    place::never_take_keyboard(bar);
    let (window, app) = (main.clone(), handle.clone());
    main.on_window_event(move |e| {
        // Livena stays by the clock, so that voice typing works with the window closed.
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            let _ = window.hide();
            if let Some(app) = app.state::<Started>().0.get() {
                app.dictate(false);
            }
        }
    });
    Ok(App { handle: handle.clone(), file, state: Mutex::new(State { settings, ..State::default() }), main, main_handle, card, bar, tray: OnceLock::new(), next: AtomicU32::new(1) })
}

fn tray(handle: &AppHandle, app: &Arc<App>) -> tauri::Result<Tray> {
    let item = |id: &str| MenuItem::with_id(handle, id, "", true, None::<&str>);
    let listen = CheckMenuItem::with_id(handle, "listen", "", true, false, None::<&str>)?;
    let (dictate, typing, last, open, quit) = (item("dictate")?, item("typing")?, item("last")?, item("open")?, item("quit")?);
    let menu = Menu::with_items(handle, &[&listen, &dictate, &typing, &PredefinedMenuItem::separator(handle)?, &open, &quit])?;
    if cfg!(target_os = "macos") {
        menu.insert(&last, 3)?;
    }
    let (a, b) = (app.clone(), app.clone());
    let icon = TrayIconBuilder::with_id("livena")
        .icon(tauri::include_image!("icons/tray.png"))
        .tooltip("Livena")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos")) // each as other programs there do it
        .on_menu_event(move |handle, e| {
            let (app, id) = (a.clone(), e.id().0.clone());
            if id == "quit" {
                if app.state.lock().unwrap().listening.is_some() {
                    app.remember_card();
                }
                return handle.exit(0);
            }
            std::thread::spawn(move || match id.as_str() {
                "listen" => {
                    let on = app.state.lock().unwrap().listening.is_none();
                    app.listen(on);
                }
                "dictate" | "typing" => app.show_main(Some(&id)),
                "last" => {
                    let text = app.state.lock().unwrap().typed.clone();
                    if !text.is_empty() {
                        app.copy(&text);
                    }
                }
                _ => app.show_main(None),
            });
        })
        .on_tray_icon_event(move |_, e| {
            if cfg!(windows) && matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                b.show_main(None);
            }
        })
        .build(handle)?;
    Ok(Tray { icon, listen, dictate, typing, last, open, quit })
}
