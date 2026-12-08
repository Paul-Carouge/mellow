import { describe, expect, it } from "vitest";

import { filesToAttachFromPaste } from "./pasted-files";

const picture = new File([new Uint8Array([1, 2, 3])], "image.png", { type: "image/png" });

describe("filesToAttachFromPaste", () => {
  it("pastes copied spreadsheet cells as text, though the spreadsheet adds a picture of them", () => {
    expect(filesToAttachFromPaste([picture], "12\t34")).toEqual([]);
  });

  it("attaches a screenshot or copied files when the clipboard has no text", () => {
    expect(filesToAttachFromPaste([picture], "")).toEqual([picture]);
    expect(filesToAttachFromPaste([picture], " \n")).toEqual([picture]);
  });
});
