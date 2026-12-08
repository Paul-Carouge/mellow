import { describe, expect, it } from "vitest";

import { entryScriptPath, isNewerClientServed } from "./client-version";

const BUILT_PAGE = `<!doctype html><html><head>
    <script src="/startup-guard.js"></script>
    <script type="module" crossorigin src="/assets/index-CB733Nub.js"></script>
    <link rel="modulepreload" crossorigin href="/assets/i18n-CToHVhqv.js">
  </head><body><div id="app"></div></body></html>`;

describe("entryScriptPath", () => {
  it("finds the module entry of a built page, not the classic startup guard", () => {
    expect(entryScriptPath(BUILT_PAGE)).toBe("/assets/index-CB733Nub.js");
  });

  it("finds it whatever the order of the attributes", () => {
    expect(entryScriptPath(`<script src="/assets/index-A1.js" type="module"></script>`)).toBe("/assets/index-A1.js");
  });

  it("has nothing to say about a page without a module entry", () => {
    expect(entryScriptPath("<html><body>Bad gateway</body></html>")).toBeNull();
  });
});

describe("isNewerClientServed", () => {
  it("is true once the instance serves a page with another entry", async () => {
    expect(await isNewerClientServed("/assets/index-OLD.js", () => Promise.resolve(BUILT_PAGE))).toBe(true);
  });

  it("is false while the instance serves the running entry", async () => {
    expect(await isNewerClientServed("/assets/index-CB733Nub.js", () => Promise.resolve(BUILT_PAGE))).toBe(false);
  });

  it("is false when the page cannot be read: a proxy's error page is no new version", async () => {
    expect(await isNewerClientServed("/assets/index-OLD.js", () => Promise.resolve("<h1>502</h1>"))).toBe(false);
    expect(await isNewerClientServed("/assets/index-OLD.js", () => Promise.reject(new Error("offline")))).toBe(false);
  });
});
