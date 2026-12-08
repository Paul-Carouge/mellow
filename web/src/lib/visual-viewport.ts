// iOS Safari ignores `interactive-widget=resizes-content` (index.html): its soft keyboard covers
// the page instead of shrinking it, and Safari scrolls the whole page up to show the focused field,
// hiding the header and moving the conversation. On phones the shell takes the visual viewport's
// height (what is left above the keyboard) and the page stays at its top. Where the keyboard
// resizes the page (Chrome on Android) or there is none, this height is the window's.

export const VISUAL_VIEWPORT_HEIGHT_PROPERTY = "--mw-visual-viewport-height";

type ViewportHeight = Pick<VisualViewport, "height" | "addEventListener" | "removeEventListener">;
type RootStyle = { style: Pick<CSSStyleDeclaration, "setProperty" | "removeProperty"> };

/** Returns what stops following. */
export function followVisualViewport(
  viewport: ViewportHeight,
  root: RootStyle,
  scrollToTop: () => void,
): () => void {
  const follow = () => {
    root.style.setProperty(VISUAL_VIEWPORT_HEIGHT_PROPERTY, `${viewport.height}px`);
    scrollToTop();
  };
  follow();
  viewport.addEventListener("resize", follow);
  return () => {
    viewport.removeEventListener("resize", follow);
    root.style.removeProperty(VISUAL_VIEWPORT_HEIGHT_PROPERTY);
  };
}
