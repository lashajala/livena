let state = { lang: "en", key_name: "Left Ctrl", listening: false, dictating: false };

// ---- pages
function openPage(name) {
  for (const p of ["listen", "dictate", "typing"]) $("page-" + p).hidden = p !== name;
  for (const t of document.querySelectorAll(".tab")) t.dataset.page === name ? t.setAttribute("aria-current", "page") : t.removeAttribute("aria-current");
  if (name !== "typing") pick(false);
  if (name !== "dictate" && state.dictating) invoke("dictate", { on: false });
}
for (const t of document.querySelectorAll(".tab")) t.onclick = () => openPage(t.dataset.page);
for (const b of document.querySelectorAll("[data-window]")) b.onclick = () => invoke("window", { what: b.dataset.window });
$("language").onclick = () => invoke("set_lang", { lang: state.lang === "ka" ? "en" : "ka" });

function draw() {
  useLanguage(state.lang);
  $("listen-round").classList.toggle("on", state.listening);
  $("listen-label").textContent = state.listening ? words.listenOn : words.listenOff;
  label($("listen"), $("listen-label").textContent);
  drawDictate();
  const ctrls = { "Left Ctrl": $("keyboard").firstChild, "Right Ctrl": $("keyboard").lastChild };
  $("keyboard").hidden = !ctrls[state.key_name];
  for (const name in ctrls) ctrls[name].classList.toggle("hot", name === state.key_name);
  $("keyboard").setAttribute("aria-label", words.keyPicture.replace("{key}", keyName(state.key_name)));
  $("one-key").hidden = !$("keyboard").hidden;
  $("one-key").replaceChildren(...state.key_name.split(" + ").map((name) => {
    const key = document.createElement("b");
    key.className = "hot";
    key.textContent = keyName(name);
    return key;
  }));
  $("step2").textContent = words.step2.replace("{key}", keyName(state.key_name));
  $("change").textContent = picking ? words.cancel : words.changeKey;
  $("change-note").textContent = picking ? words.pressKey : refused ? words.keyRefused : "";
}

// ---- Listen
$("listen").onclick = () => invoke("listen", { on: !state.listening });

// ---- Dictate: `before` is what stands in the field, the words that are being said come after it.
const text = $("text");
let before = "", cleared = null, ending = false, wrong = null, copied = 0;
const join = (a, b) => (a && b && !/\s$/.test(a) ? a + " " + b : a + b);
function setText(t) { text.value = t; text.scrollTop = text.scrollHeight; }
function drawDictate() {
  $("mic-round").classList.toggle("on", state.dictating && !ending);
  $("mic").disabled = ending;
  $("mic-label").textContent = wrong ? errorText(wrong) : ending ? words.dictateEnds : state.dictating ? words.dictateOn : words.dictateOff;
  $("mic-label").classList.toggle("wrong", !!wrong);
  label($("mic"), $("mic-label").textContent);
  text.placeholder = words.dictatePlaceholder;
  text.setAttribute("aria-label", words.dictate);
  text.readOnly = state.dictating; // while words are arriving
  $("copy").disabled = $("clear").disabled = !text.value;
  $("clear").hidden = cleared !== null;
  $("undo").hidden = cleared === null;
}
$("mic").onclick = () => {
  if (state.dictating) { ending = true; invoke("dictate", { on: false }); }
  else { wrong = null; before = text.value; invoke("dictate", { on: true }); }
  drawDictate();
};
on("dictated", ({ payload: d }) => {
  if (d.what === "error") wrong = d.error;
  else if (d.what === "ended") { ending = false; setText(before); }
  else {
    cleared = null;
    if (d.what === "final") before = join(before, d.text);
    setText(d.what === "live" ? join(before, d.text) : before);
  }
  drawDictate();
});
text.oninput = () => { before = text.value; if (text.value) cleared = null; drawDictate(); };
$("clear").onclick = () => { cleared = text.value; before = ""; setText(""); drawDictate(); $("undo").focus(); };
$("undo").onclick = () => { before = join(cleared, before); cleared = null; setText(before); drawDictate(); };
$("copy").onclick = async () => {
  await invoke("copy", { text: text.value });
  $("mic-label").textContent = words.copied;
  clearTimeout(copied);
  copied = setTimeout(drawDictate, 1500);
};

// ---- Voice typing
let picking = false, refused = false;
function pick(yes) {
  if (picking !== yes) invoke("pick_key", { on: yes });
  picking = yes; refused = false;
  draw();
}
$("change").onclick = (e) => { e.currentTarget.blur(); pick(!picking); };
on("picked", ({ payload: name }) => { picking = false; refused = name === ""; draw(); });
addEventListener("blur", () => { if (picking) pick(false); });

on("shared", ({ payload }) => { state = payload; if (!state.dictating) ending = false; draw(); });
on("page", ({ payload }) => openPage(payload));
invoke("shared").then((s) => { state = s; draw(); openPage("listen"); });
