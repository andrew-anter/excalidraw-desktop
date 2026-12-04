// Android-style text selection in text fields (pen and finger): hold still for
// 500 ms to select a word, and get a Cut / Copy / Paste / Select all bar; the
// bar also appears after drag-selecting. The buttons ask the shell to run
// WebKit's editing commands (textsel.rs).
(() => {
  const HOLD_MS = 500, SLOP_PX = 10;
  const isField = (el) =>
    el?.isContentEditable ||
    el?.matches?.("textarea, input:not([type=checkbox],[type=radio],[type=range],[type=color],[type=button],[type=submit])");
  const hasSelection = (el) =>
    el.isContentEditable ? !getSelection().isCollapsed : el.selectionStart !== el.selectionEnd;

  const bar = document.createElement("div");
  bar.style.cssText =
    "position:fixed;z-index:2147483647;display:none;gap:2px;padding:4px;border-radius:12px;" +
    "background:#2b2b2b;box-shadow:0 4px 16px rgba(0,0,0,.35);font:14px system-ui,sans-serif";
  for (const [label, cmd] of [["Cut", "Cut"], ["Copy", "Copy"], ["Paste", "Paste"], ["Select all", "SelectAll"]]) {
    const b = document.createElement("button");
    b.textContent = label;
    b.style.cssText = "min-height:40px;padding:0 14px;border:0;border-radius:8px;background:none;color:#fff;font:inherit";
    b.addEventListener("click", () => {
      window.webkit.messageHandlers.editCommand.postMessage(cmd);
      if (cmd === "SelectAll") setTimeout(() => field && show(field));
      else hide();
    });
    bar.append(b);
  }
  // Keep focus and selection in the field when a finger presses a button.
  bar.addEventListener("pointerdown", (e) => e.preventDefault());
  bar.addEventListener("mousedown", (e) => e.preventDefault());

  let field = null;
  const hide = () => (bar.style.display = "none");
  const show = (el) => {
    field = el;
    if (!bar.isConnected) document.body.append(bar);
    bar.style.display = "flex";
    const r = el.getBoundingClientRect(), h = bar.offsetHeight, w = bar.offsetWidth;
    bar.style.top = `${r.top - h - 8 >= 0 ? r.top - h - 8 : r.bottom + 8}px`;
    bar.style.left = `${Math.max(8, Math.min(r.left, innerWidth - w - 8))}px`;
  };

  // Select the word around the caret.
  const selectWord = (el) => {
    if (el.isContentEditable) {
      const s = getSelection();
      s.modify("move", "backward", "word");
      s.modify("extend", "forward", "word");
      return;
    }
    const v = el.value, word = /[\p{L}\p{N}_]/u;
    let a = el.selectionStart ?? 0, b = a;
    while (a > 0 && word.test(v[a - 1])) a--;
    while (b < v.length && word.test(v[b])) b++;
    if (a === b && b < v.length) b++; // on punctuation or space: select that character
    el.setSelectionRange(a, b);
  };

  let hold = null;
  document.addEventListener("pointerdown", (e) => {
    clearTimeout(hold?.timer);
    hold = null;
    if (bar.contains(e.target)) return;
    hide();
    if (!isField(e.target)) return;
    const el = e.target;
    hold = {
      x: e.clientX,
      y: e.clientY,
      timer: setTimeout(() => {
        hold = null;
        if (document.activeElement !== el && !el.contains(document.activeElement)) return;
        if (!hasSelection(el)) selectWord(el);
        show(el);
      }, HOLD_MS),
    };
  }, true);
  document.addEventListener("pointermove", (e) => {
    if (hold && Math.hypot(e.clientX - hold.x, e.clientY - hold.y) > SLOP_PX) {
      clearTimeout(hold.timer);
      hold = null;
    }
  }, true);
  document.addEventListener("pointerup", (e) => {
    const held = hold;
    clearTimeout(hold?.timer);
    hold = null;
    // A drag that selected text gets the bar too (after the release settles the selection).
    if (!held && isField(e.target)) setTimeout(() => hasSelection(e.target) && show(e.target));
  }, true);
  document.addEventListener("pointercancel", () => (clearTimeout(hold?.timer), (hold = null)), true);
  // WebKit's own long-press menu would cover the bar.
  document.addEventListener("contextmenu", (e) => isField(e.target) && e.preventDefault(), true);
  for (const ev of ["input", "focusout", "resize"]) addEventListener(ev, hide, true);
  addEventListener("scroll", (e) => e.target !== field && hide(), true);
})();
