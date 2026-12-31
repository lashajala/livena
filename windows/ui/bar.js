let bar = { mood: "loading", text: "", error: null };

function draw() {
  const message = { nospeech: words.heardNothing, copied: words.pasted, error: bar.error && errorText(bar.error) }[bar.mood];
  $("bar").className = message ? "message" : bar.mood === "listening" ? "live" : "";
  const text = $("text");
  text.textContent = bar.text || (bar.mood === "listening" ? words.speak : "");
  text.scrollLeft = text.scrollWidth;
  $("hint").textContent = message || { loading: words.loading, finishing: words.finishing }[bar.mood] || words.letGo;
}
on("bar", ({ payload }) => { bar = payload; draw(); });
on("shared", ({ payload }) => { useLanguage(payload.lang); draw(); });
Promise.all([invoke("shared"), invoke("bar")]).then(([s, b]) => { useLanguage(s.lang); if (b.mood) bar = b; draw(); });
