"use strict";
// FerroCord main-process runtime. Reads manifest.json and injects the runtime scripts, then the
// plugins, into Discord's app window.
const { app } = require("electron");
const fs = require("fs");
const path = require("path");

const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "manifest.json"), "utf8"));

// Discord's own app pages only: not the splash screen, popouts or the overlay.
function isAppPage(url) {
  return (
    /^https:\/\/([\w-]+\.)?discord(app)?\.com\//.test(url) &&
    !/\/(popout|overlay)\b/.test(url)
  );
}

const scripts = [
  ...manifest.runtime.map((file) => ({ dir: "runtime", file })),
  ...manifest.plugins.map(({ file }) => ({ dir: "plugins", file })),
];

// Runs each script on its own, so one broken plugin cannot stop the others.
async function inject(webContents) {
  const report = (message) => {
    console.error("[ferrocord]", message);
    const line = JSON.stringify(`[ferrocord] ${message}`);
    return webContents.executeJavaScript(`console.error(${line})`).catch(() => {});
  };

  const info = { version: manifest.version, plugins: manifest.plugins.map((p) => p.name) };
  await webContents.executeJavaScript(`window.__FERROCORD__ = ${JSON.stringify(info)}; void 0`);

  for (const { dir, file } of scripts) {
    try {
      const code = fs.readFileSync(path.join(__dirname, dir, file), "utf8");
      await webContents.executeJavaScript(`${code}\n//# sourceURL=ferrocord/${dir}/${file}`);
    } catch (err) {
      await report(`${dir}/${file}: ${err.message}`);
    }
  }
}

app.on("browser-window-created", (_event, win) => {
  const { webContents } = win;
  webContents.on("dom-ready", () => {
    if (isAppPage(webContents.getURL())) {
      inject(webContents).catch((err) => console.error("[ferrocord]", err));
    }
  });
});

console.log("[ferrocord]", manifest.version, "loaded,", manifest.plugins.length, "plugins");
