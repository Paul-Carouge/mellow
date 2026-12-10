// When nobody can see the rail's Melli, its loops pause where they are (owner, 2026-12-09): the
// tab is hidden, the window lost the focus, or a modal panel (settings) lies over it. Pausing,
// not stopping, so each loop resumes without a jump. A rail out of the layout (the phone's closed
// navigator) needs nothing: the browser runs no animation there. No IntersectionObserver either:
// observing the picture from its first frame kept Chrome from compositing its loops, which then
// cost a style recalculation and a layout every frame (measured, 60 a second).

/** Whether a modal dialog other than Melli's own (the phone's navigator) lies over its centre. */
function isUnderModalPanel(picture: Element): boolean {
  const box = picture.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  return [...document.querySelectorAll("dialog[open]")].some((dialog) => {
    if (dialog.contains(picture) || !dialog.matches(":modal")) {
      return false;
    }
    const panel = dialog.getBoundingClientRect();
    return x >= panel.left && x <= panel.right && y >= panel.top && y <= panel.bottom;
  });
}

/**
 * Calls `onchange` with whether `picture` is out of the reader's sight, now and on each change;
 * returns the cleanup.
 */
export function watchWhetherOutOfSight(picture: Element, onchange: (isOutOfSight: boolean) => void): () => void {
  let isCovered = false;
  const report = () => onchange(document.visibilityState === "hidden" || !document.hasFocus() || isCovered);
  // A dialog opening or closing sets or removes its `open` attribute.
  const dialogs = new MutationObserver(() => {
    isCovered = isUnderModalPanel(picture);
    report();
  });
  dialogs.observe(document.body, { subtree: true, attributeFilter: ["open"] });
  document.addEventListener("visibilitychange", report);
  window.addEventListener("focus", report);
  window.addEventListener("blur", report);
  report();
  return () => {
    dialogs.disconnect();
    document.removeEventListener("visibilitychange", report);
    window.removeEventListener("focus", report);
    window.removeEventListener("blur", report);
  };
}
