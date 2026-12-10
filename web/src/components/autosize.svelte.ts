import type { Attachment } from "svelte/attachments";

/**
 * Grows a text area with its text up to `maximumHeight()` pixels, then it scrolls. It fits again
 * when its width changes: the composer's buttons leave the row for the bubble from two lines, and
 * the wider field may need a line less.
 */
export function autosize(readValue: () => string, maximumHeight: () => number): Attachment<HTMLTextAreaElement> {
  return (textarea) => {
    const fit = () => {
      textarea.style.height = "auto";
      textarea.style.height = `${Math.min(textarea.scrollHeight, maximumHeight())}px`;
    };
    // Only this child effect reads the text: a keystroke re-fits the field and leaves the
    // attachment and its observer in place, instead of rebuilding both.
    $effect(() => {
      const value = readValue();
      // The binding may not have written a programmatic change (send, draft restore) to the DOM yet.
      if (textarea.value !== value) {
        textarea.value = value;
      }
      fit();
    });
    let width = textarea.clientWidth;
    // Only a new width: the height it sets itself must not loop back here.
    const observer = new ResizeObserver(() => {
      if (textarea.clientWidth !== width) {
        width = textarea.clientWidth;
        fit();
      }
    });
    observer.observe(textarea);
    return () => observer.disconnect();
  };
}
