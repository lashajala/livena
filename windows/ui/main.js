if (MAC) $("keyboard").innerHTML = '<b style="width:36px">fn</b><b style="width:58px" data-key="Left Control">control</b><b style="width:52px" data-key="Left Option">option</b><b style="width:70px">command</b><b style="flex:1"></b><b style="width:70px" data-key="Right Command">command</b><b style="width:52px" data-key="Right Option">option</b>';

let state = { lang: "en", key_name: "Left Ctrl", listening: false, dictating: false };

// ---- pages
function openPage(name) {
  for (const p of ["listen", "dictate", "typing"]) $("page-" + p).hidden = p !== name;
  for (const t of document.querySelectorAll(".tab")) t.dataset.page === name ? t.setAttribute("aria-current", "page") : t.removeAttribute("aria-current");
  if (name !== "typing") pick(false);
  else checkAllowed();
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
  const row = [...$("keyboard").children];
  $("keyboard").hidden = !row.some((k) => k.dataset.key === state.key_name);
  for (const k of row) k.classList.toggle("hot", k.dataset.key === state.key_name);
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
  drawAllowed();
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

// What the user still has to allow; on Windows nothing (null).
let allowed = null;
function drawAllowed() {
  const works = !allowed || (allowed.microphone && allowed.keys), all = works && (!allowed || allowed.typing);
  $("allow").hidden = all;
  $("typing-foot").hidden = !all;
  $("keyboard").classList.toggle("away", !works);
  $("one-key").classList.toggle("away", !works);
  $("steps").hidden = $("change-row").hidden = !works;
  for (const e of document.querySelectorAll("#allow .first")) e.hidden = works;
  if (all) return;
  $("allow-typing").textContent = words.allowTyping.replace("{name}", allowed.typing_name);
  for (const b of document.querySelectorAll("[data-ask]")) {
    const yes = allowed[b.dataset.ask];
    b.disabled = yes;
    b.classList.toggle("yes", yes);
    b.textContent = yes ? words.isAllowed : words.allow;
  }
}
async function checkAllowed() {
  if (!MAC || $("page-typing").hidden) return;
  allowed = await invoke("allowed");
  drawAllowed();
}
if (MAC) setInterval(checkAllowed, 1000); // the answer is given in System Settings
for (const b of document.querySelectorAll("[data-ask]")) b.onclick = () => invoke("ask", { what: b.dataset.ask });

on("shared", ({ payload }) => { state = payload; if (!state.dictating) ending = false; draw(); });
on("page", ({ payload }) => openPage(payload));
invoke("shared").then((s) => { state = s; draw(); openPage("listen"); });
