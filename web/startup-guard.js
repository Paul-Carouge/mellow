// Runs before the client's modules, as a classic script (the Content-Security-Policy allows no
// inline script). On a flaky phone network one startup file can fail to arrive: the module graph
// then never runs and the page stays blank for good. This reloads once; if startup fails again
// soon after, it says so with a "Try again" button instead of a blank page. The client tells it
// that startup is over (`mellow:started`) or that it failed after its modules ran
// (`mellow:startup-failed`, its strings could not be fetched).
(function () {
  "use strict";
  var LAST_RELOAD_KEY = "mellow.startup-reload-at";
  /** A page that started this soon after the guard asked for a reload is that reload. */
  var OWN_RELOAD_START_MILLISECONDS = 10000;
  var isStartupOver = false;
  var shownCard = null;

  /** Null when storage is refused (private browsing): then it never reloads by itself, so never loops. */
  function lastReloadAt() {
    try {
      return Number(window.sessionStorage.getItem(LAST_RELOAD_KEY)) || 0;
    } catch (error) {
      return null;
    }
  }

  /** Measured from when this page started, not from the failure: a slow failure cannot loop. */
  function isOwnReload(reloadAt) {
    var sinceReload = performance.timeOrigin - reloadAt;
    return sinceReload >= 0 && sinceReload < OWN_RELOAD_START_MILLISECONDS;
  }

  function rememberReload() {
    try {
      window.sessionStorage.setItem(LAST_RELOAD_KEY, String(Date.now()));
      return true;
    } catch (error) {
      return false;
    }
  }

  function isStartupFile(target) {
    if (!target || typeof target.tagName !== "string") {
      return false;
    }
    var tag = target.tagName.toUpperCase();
    return tag === "SCRIPT" || (tag === "LINK" && (target.rel === "stylesheet" || target.rel === "modulepreload"));
  }

  /** The client's strings never arrived, so this card cannot use them: both languages it ships. */
  function failureText() {
    var isFrench = String(window.navigator.language || "").toLowerCase().indexOf("fr") === 0;
    return isFrench
      ? { title: "Mellow n’a pas pu démarrer", body: "La connexion a été interrompue pendant le chargement.", action: "Réessayer" }
      : { title: "Mellow couldn’t start", body: "The connection dropped while it was loading.", action: "Try again" };
  }

  function showFailure() {
    var text = failureText();
    var card = document.createElement("main");
    card.setAttribute("role", "alert");
    // The stylesheet may be what failed: system colours follow the `color-scheme` meta.
    card.style.cssText =
      "min-height:100dvh;display:grid;place-content:center;gap:16px;padding:24px;box-sizing:border-box;" +
      "text-align:center;font:16px/1.5 system-ui,sans-serif;background:Canvas;color:CanvasText";
    var title = document.createElement("h1");
    title.textContent = text.title;
    title.style.cssText = "margin:0;font-size:20px";
    var body = document.createElement("p");
    body.textContent = text.body;
    body.style.margin = "0";
    var button = document.createElement("button");
    button.type = "button";
    button.textContent = text.action;
    button.style.cssText = "justify-self:center;min-height:48px;padding:0 24px;font:inherit;border-radius:24px";
    button.addEventListener("click", function () {
      window.location.reload();
    });
    card.append(title, body, button);
    var app = document.getElementById("app");
    if (app) {
      app.replaceChildren(card);
    } else {
      document.body.append(card);
    }
    shownCard = card;
    button.focus();
  }

  function recover() {
    if (isStartupOver) {
      return;
    }
    isStartupOver = true;
    var reloadAt = lastReloadAt();
    if (reloadAt !== null && !isOwnReload(reloadAt) && rememberReload()) {
      window.location.reload();
      return;
    }
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", showFailure);
    } else {
      showFailure();
    }
  }

  // Resource errors do not bubble: only a capturing listener on the window hears them.
  window.addEventListener(
    "error",
    function (event) {
      if (isStartupFile(event.target)) {
        recover();
      }
    },
    true,
  );
  window.addEventListener("mellow:startup-failed", recover);
  window.addEventListener("mellow:started", function () {
    isStartupOver = true;
    // The stylesheet failed twice but the client runs: the card must not stay over it.
    if (shownCard) {
      shownCard.remove();
    }
    try {
      window.sessionStorage.removeItem(LAST_RELOAD_KEY);
    } catch (error) {
      // Nothing was stored.
    }
  });
})();
