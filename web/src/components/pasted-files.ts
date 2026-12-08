// What a paste into the composer attaches (DESIGN.md §5.5): pasted files and screenshots attach,
// but a clipboard that also holds text pastes that text. Excel and LibreOffice put copied cells on
// the clipboard as text and as a picture of them; the reader wants the cells.

/** The pasted files to attach: none when the clipboard also holds text (`text/plain`). */
export function filesToAttachFromPaste(files: readonly File[], plainText: string): readonly File[] {
  return plainText.trim() === "" ? files : [];
}
