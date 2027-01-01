// All the words that Livena shows, besides the menu by the clock (src/app.rs).
const WORDS = {
  en: {
    other: "ქართ", switchLanguage: "Switch to Georgian",
    listen: "Listen", dictate: "Dictate", typing: "Voice typing",
    minimize: "Minimize", maximize: "Maximize", close: "Close",
    listenHint: "Turns voice messages into Georgian text while they play.",
    listenOff: "Click to start", listenOn: "Listening. Click to stop.",
    listenFoot: "Livena hears what this computer plays, not your microphone. The sound never leaves the computer.",
    dictateHint: "Speak Georgian, then copy the text.",
    dictateOff: "Click to speak", dictateOn: "Speak. Click when you are done.", dictateEnds: "Finishing…",
    dictatePlaceholder: "Your words appear here. You can correct them.",
    copy: "Copy", copied: "Copied", clear: "Clear", undo: "Undo",
    typingHint: "Speak Georgian straight into the text field of any program.",
    step1: "Click where you want the text.", step2: "Hold {key} and speak.", step3: "Let go when you are done.",
    changeKey: "Change key", pressKey: "Press a key or a combination, such as Ctrl + Alt + X…", cancel: "Cancel",
    keyRefused: "That one can't be used. Try a key together with Ctrl or Alt, or left Ctrl, Insert or an F key alone.",
    typingFoot: "The sound never leaves this computer.",
    keys: {}, keyPicture: "The bottom row of the keyboard, with {key} marked",
    loading: "Loading the Georgian model…", ready: "Ready. Play a voice message.", waiting: "Ready", live: "Listening…",
    nospeech: "Heard sound, but no speech in it.", taller: "Taller", shorter: "Shorter", stop: "Stop",
    speak: "Speak Georgian", letGo: "Let go of the key when you are done", finishing: "Finishing…", heardNothing: "I heard no words.",
    pasted: "Copied. Press Ctrl + V to paste it.",
    errors: {
      microphone: "Windows does not let Livena use the microphone. Turn it on for desktop apps in Settings, Privacy, Microphone.",
      nomicrophone: "No microphone found.", nosound: "No loudspeaker or headphones found.", other: "Something went wrong: {detail}",
    },
  },
  ka: {
    other: "EN", switchLanguage: "Switch to English",
    listen: "მოსმენა", dictate: "კარნახი", typing: "ხმოვანი აკრეფა",
    minimize: "ჩაკეცვა", maximize: "გადიდება", close: "დახურვა",
    listenHint: "ხმოვან შეტყობინებებს მოსმენისას ქართულ ტექსტად აქცევს.",
    listenOff: "დასაწყებად დააწკაპუნეთ", listenOn: "ისმენს. შესაჩერებლად დააწკაპუნეთ.",
    listenFoot: "Livena უსმენს კომპიუტერის ხმას და არა მიკროფონს. ხმა კომპიუტერს არ ტოვებს.",
    dictateHint: "ილაპარაკეთ ქართულად, შემდეგ დააკოპირეთ ტექსტი.",
    dictateOff: "დააწკაპუნეთ და ილაპარაკეთ", dictateOn: "ილაპარაკეთ. დასრულებისას დააწკაპუნეთ.", dictateEnds: "სრულდება…",
    dictatePlaceholder: "თქვენი სიტყვები აქ გამოჩნდება. შეგიძლიათ შეასწოროთ.",
    copy: "კოპირება", copied: "დაკოპირდა", clear: "წაშლა", undo: "დაბრუნება",
    typingHint: "უკარნახეთ ქართულად პირდაპირ ნებისმიერი პროგრამის ტექსტის ველში.",
    step1: "დააწკაპუნეთ იქ, სადაც ტექსტი გინდათ.", step2: "გეჭიროთ {key} და ილაპარაკეთ.", step3: "დასრულებისას აუშვით.",
    changeKey: "ღილაკის შეცვლა", pressKey: "დააჭირეთ ღილაკს ან კომბინაციას, მაგ. Ctrl + Alt + X…", cancel: "გაუქმება",
    keyRefused: "ეს არ გამოდგება. სცადეთ ღილაკი Ctrl-თან ან Alt-თან ერთად, ან მხოლოდ მარცხენა Ctrl, Insert ან F ღილაკი.",
    typingFoot: "ხმა კომპიუტერს არ ტოვებს.",
    keys: { "Right Ctrl": "მარჯვენა Ctrl", "Left Ctrl": "მარცხენა Ctrl", "Right Shift": "მარჯვენა Shift" },
    keyPicture: "კლავიატურის ქვედა რიგი, მონიშნულია {key}",
    loading: "ქართული მოდელი იტვირთება…", ready: "მზადაა. ჩართეთ ხმოვანი შეტყობინება.", waiting: "მზადაა", live: "ისმენს…",
    nospeech: "საუბარი არ ისმის.", taller: "გაზრდა", shorter: "შემცირება", stop: "შეჩერება",
    speak: "ილაპარაკეთ ქართულად", letGo: "დასრულებისას აუშვით ღილაკი", finishing: "სრულდება…", heardNothing: "სიტყვები ვერ გავიგონე.",
    pasted: "დაკოპირდა. ჩასასმელად დააჭირეთ Ctrl + V.",
    errors: {
      microphone: "Windows Livena-ს მიკროფონს არ აძლევს. ჩართეთ აპებისთვის: პარამეტრები, კონფიდენციალურობა, მიკროფონი.",
      nomicrophone: "მიკროფონი ვერ მოიძებნა.", nosound: "დინამიკი ან ყურსასმენი ვერ მოიძებნა.", other: "შეცდომა: {detail}",
    },
  },
};

const { invoke } = window.__TAURI__.core;
const { listen: on } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

let words = WORDS.en;
function useLanguage(lang) {
  words = WORDS[lang] ?? WORDS.en;
  document.documentElement.lang = lang;
  for (const e of document.querySelectorAll("[data-w]")) e.textContent = words[e.dataset.w];
  for (const e of document.querySelectorAll("[data-label]")) label(e, words[e.dataset.label]);
}
function label(e, text) {
  e.setAttribute("aria-label", text);
  if (e.dataset.tip !== "no") e.title = text;
}
const keyName = (name) => words.keys[name] ?? name;
const errorText = (e) => (words.errors[e.why] ?? words.errors.other).replace("{detail}", e.detail);
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("textarea, .select")) e.preventDefault(); });
