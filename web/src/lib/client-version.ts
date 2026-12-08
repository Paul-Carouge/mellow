// Detects that the instance now serves another build of this client (an update was deployed while
// the page stayed open): the page keeps running the old one until it reloads, and its lazy chunks
// are gone from the instance. Comparing entry scripts needs no version endpoint: every build names
// its entry after its content hash, and index.html is always revalidated.

const MODULE_SCRIPT = /<script\b[^>]*>/gi;

/** The `src` of the page's module entry script, as `index.html` names it. */
export function entryScriptPath(html: string): string | null {
  for (const [tag] of html.matchAll(MODULE_SCRIPT)) {
    if (/\btype="module"/.test(tag)) {
      return /\bsrc="([^"]+)"/.exec(tag)?.[1] ?? null;
    }
  }
  return null;
}

/** The entry the running page was started from. */
export function runningEntryScriptPath(): string | null {
  return document.querySelector<HTMLScriptElement>('script[type="module"][src]')?.getAttribute("src") ?? null;
}

function fetchServedPage(): Promise<string> {
  return fetch("/", { cache: "no-store", credentials: "same-origin" }).then((response) =>
    response.ok ? response.text() : Promise.reject(new Error(`index answered ${response.status}`)),
  );
}

/** False when the served page cannot be read: only a page with another entry is a new version. */
export async function isNewerClientServed(
  runningEntry: string,
  fetchPage: () => Promise<string> = fetchServedPage,
): Promise<boolean> {
  try {
    const servedEntry = entryScriptPath(await fetchPage());
    return servedEntry !== null && servedEntry !== runningEntry;
  } catch {
    // Offline or the instance restarting: the next `ready` asks again.
    return false;
  }
}
