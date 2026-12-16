// Access to Discord's internal modules (its webpack bundle). Lookups run on demand, after
// Discord has finished loading, and results are cached.
(() => {
  "use strict";
  const fc = window.FerroCord;
  const cache = new Map();
  let requirePromise = null;

  const isObjectLike = (v) => v !== null && (typeof v === "object" || typeof v === "function");

  async function lookupRequire(timeout) {
    const chunk = await fc.waitFor(() => window.webpackChunkdiscord_app, { timeout });
    if (!chunk) return null;
    const id = Symbol("ferrocord");
    let req = null;
    chunk.push([[id], {}, (r) => (req = r)]);
    await fc.waitFor(() => req, { timeout });
    const last = chunk[chunk.length - 1];
    if (last && last[0] && last[0][0] === id) chunk.pop();
    return req;
  }

  // Discord's webpack `require`, or null if it cannot be reached in time.
  async function getRequire(timeout = 5000) {
    if (!requirePromise) requirePromise = lookupRequire(timeout);
    const req = await requirePromise;
    if (!req) requirePromise = null; // try again next time
    return req;
  }

  // Every export of every loaded module, plus the values one level inside them.
  function* candidates(req) {
    for (const id of Object.keys(req.c)) {
      let exports;
      try {
        exports = req.c[id].exports;
      } catch {
        continue;
      }
      if (!isObjectLike(exports) || exports === window) continue;
      yield exports;

      let keys = [];
      try {
        keys = Object.keys(exports);
      } catch {
        // exotic object; its own value is enough
      }
      for (const key of keys) {
        try {
          const value = exports[key];
          if (isObjectLike(value) && value !== window) yield value;
        } catch {
          // a getter threw; skip it
        }
      }
    }
  }

  async function find(predicate) {
    const req = await getRequire();
    if (!req) return null;
    for (const value of candidates(req)) {
      try {
        if (predicate(value)) return value;
      } catch {
        // odd object; skip it
      }
    }
    return null;
  }

  async function cached(key, predicate) {
    if (!cache.has(key)) {
      const found = await find(predicate);
      if (!found) return null;
      cache.set(key, found);
    }
    return cache.get(key);
  }

  // Flux stores are identified by their class name, e.g. "ReadStateStore".
  const findStore = (name) => cached(`store:${name}`, (v) => v.constructor?.displayName === name);
  const findByProps = (...props) =>
    cached(`props:${props.join(",")}`, (v) => props.every((p) => p in v));

  fc.webpack = { getRequire, find, findStore, findByProps };
})();
