let card = { mood: "loading", text: "", live: "", error: null }, tall = false, sized = false, copied = 0;
const scroll = $("scroll"), section = $("card");

function draw() {
  const full = [card.text, card.live].filter(Boolean).join(card.text && card.live ? " " : "");
  // Stay at the newest words, unless someone has scrolled up to read.
  const follow = scroll.hidden || scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < 40;
  section.className = card.mood === "live" ? "live" : card.mood === "loading" || card.mood === "error" ? "busy" : "";
  section.classList.toggle("sized", sized);
  $("status").textContent = copied ? words.copied : card.mood === "error" ? errorText(card.error) : card.mood === "ready" && full ? words.waiting : words[card.mood];
  if ($("text").textContent !== full) $("text").textContent = full;
  scroll.hidden = $("copy").hidden = $("clear").hidden = $("size").hidden = !full;
  scroll.classList.toggle("tall", tall);
  $("size").classList.toggle("tall", tall || sized);
  label($("size"), tall || sized ? words.shorter : words.taller);
  if (follow) scroll.scrollTop = scroll.scrollHeight;
}
$("copy").onclick = async () => {
  await invoke("copy", { text: $("text").textContent });
  clearTimeout(copied);
  copied = setTimeout(() => { copied = 0; draw(); }, 1500);
  draw();
};
$("clear").onclick = () => invoke("clear_card");
$("stop").onclick = () => invoke("listen", { on: false });
$("size").onclick = () => {
  if (sized) { sized = tall = false; invoke("fit_card").then(fit); }
  else tall = !tall;
  draw(); 
  scroll.scrollTop = scroll.scrollHeight;
};
for (const edge of document.querySelectorAll("#edges i")) {
  const tell = (what) => invoke("resize_card", { edge: edge.dataset.edge, what });
  edge.onpointerdown = (e) => { if (e.button === 0) { edge.setPointerCapture(e.pointerId); tell("start"); } };
  edge.onpointermove = (e) => { if (edge.hasPointerCapture(e.pointerId)) tell("move"); };
  edge.onlostpointercapture = () => tell("end");
}

const fit = () => { if (!sized) invoke("card_height", { height: section.offsetHeight }); };
new ResizeObserver(fit).observe(section);
// The newest words stay in sight when the card gets smaller, too.
let atEnd = true;
scroll.onscroll = () => { atEnd = scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < 40; };
new ResizeObserver(() => { if (atEnd) scroll.scrollTop = scroll.scrollHeight; }).observe(scroll);
on("card", ({ payload }) => { card = payload; draw(); });
on("shared", ({ payload }) => { useLanguage(payload.lang); sized = payload.card_sized; draw(); });
Promise.all([invoke("shared"), invoke("card")]).then(([s, c]) => { useLanguage(s.lang); sized = s.card_sized; card = c.mood ? c : card; draw(); });
