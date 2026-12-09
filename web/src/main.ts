import { mount } from "svelte";

import App from "./App.svelte";
import { language, loadStrings } from "./i18n";
import { MellowClient } from "./lib/client.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) {
  throw new Error("index.html has no #app element");
}
document.documentElement.lang = language;
/** Read once: a later resume (the "Try again" button) asks the instance again. */
function sessionCheckStartedAtLaunch(): Promise<Response> | undefined {
  const launch = window as Window & { mellowSessionCheck?: Promise<Response> };
  const check = launch.mellowSessionCheck;
  delete launch.mellowSessionCheck;
  return check;
}

const stringsLoaded = loadStrings();
const client = new MellowClient();
// The instance is asked about the session while the strings download, a round trip saved at
// launch; the gateway opens once they are there. Their failure is the startup guard's.
// startup-guard.js already asked (`mellowSessionCheck`); without it the client asks now.
const startingResume = client.resumeStoredSession(stringsLoaded, sessionCheckStartedAtLaunch()).catch((error: unknown) =>
  stringsLoaded.then(
    () => console.error("couldn't resume the session", error),
    () => {
      // The strings never arrived: the startup guard takes it from here.
    },
  ),
);
// Not a top-level await: Rolldown stops merging common chunks when a module uses one, which
// split the startup code into dozens of small files that compress worse.
// startup-guard.js reloads (or offers to) when the strings never arrive, instead of a blank page.
void stringsLoaded.then(
  () => {
    mount(App, { target, props: { client, startingResume } });
    window.dispatchEvent(new Event("mellow:started"));
  },
  () => window.dispatchEvent(new Event("mellow:startup-failed")),
);
