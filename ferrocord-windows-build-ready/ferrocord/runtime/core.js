// FerroCord renderer core: the small API every plugin is written against.
(() => {
  "use strict";
  if (window.FerroCord) return;

  const info = window.__FERROCORD__ ?? { version: "dev", plugins: [] };
  const seen = new Set();
  const running = new Map(); // plugin name -> stop function

  const log = (...args) => console.log("[ferrocord]", ...args);
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

  // Polls `fn` until it returns something truthy; resolves to null on timeout.
  async function waitFor(fn, { timeout = 30000, interval = 100 } = {}) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      try {
        const value = fn();
        if (value) return value;
      } catch {
        // not ready yet
      }
      await sleep(interval);
    }
    return null;
  }

  // Adds (or updates) a <style> element; returns a function that removes it.
  function addStyle(id, css) {
    const elementId = `ferrocord-${id}`;
    let el = document.getElementById(elementId);
    if (!el) {
      el = document.createElement("style");
      el.id = elementId;
      document.head.appendChild(el);
    }
    el.textContent = css;
    return () => el.remove();
  }

  const TOAST_CSS = `
    #ferrocord-toasts {
      position: fixed; right: 16px; bottom: 16px; z-index: 99999;
      display: flex; flex-direction: column; align-items: flex-end; gap: 6px;
      pointer-events: none;
    }
    .ferrocord-toast {
      max-width: 360px; padding: 8px 12px; border-radius: 6px;
      border: 1px solid #2b2d31; background: #111214; color: #f2f3f5;
      font: 500 13px/1.3 var(--font-primary, system-ui, sans-serif);
      box-shadow: 0 2px 8px rgba(0, 0, 0, 0.4);
    }`;

  // Shows a short message in the bottom-right corner.
  function toast(message, ms = 4000) {
    let box = document.getElementById("ferrocord-toasts");
    if (!box) {
      addStyle("toasts", TOAST_CSS);
      box = document.createElement("div");
      box.id = "ferrocord-toasts";
      document.body.appendChild(box);
    }
    const item = document.createElement("div");
    item.className = "ferrocord-toast";
    item.textContent = message;
    box.appendChild(item);
    setTimeout(() => item.remove(), ms);
  }

  // Starts a plugin in the background. A plugin is `{ name, start(api) }`; `start` may return a
  // function that undoes it. A plugin that fails never affects the others.
  function register(plugin) {
    if (seen.has(plugin.name)) return;
    seen.add(plugin.name);
    Promise.resolve()
      .then(() => plugin.start(api))
      .then((stop) => {
        running.set(plugin.name, typeof stop === "function" ? stop : () => {});
        log(`started ${plugin.name}`);
      })
      .catch((err) => console.error("[ferrocord]", `${plugin.name} failed to start:`, err));
  }

  const api = { version: info.version, log, sleep, waitFor, addStyle, toast, register, running };
  window.FerroCord = api;

  if (!info.plugins.length) {
    toast("FerroCord is active, but no plugins are installed yet.", 5000);
  }
})();
