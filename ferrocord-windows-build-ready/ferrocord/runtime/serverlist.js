// A shared spot in Discord's server list for plugin buttons: a stack right under the Home button.
// If the server list is not found within 20 seconds, the stack floats at the bottom left.
(() => {
  "use strict";
  const fc = window.FerroCord;

  const CSS = `
    .ferrocord-buttons {
      display: flex; flex-direction: column; align-items: center; gap: 6px; margin: 4px 0 8px;
    }
    .ferrocord-buttons.is-floating {
      position: fixed; left: 12px; bottom: 72px; z-index: 99999; margin: 0;
    }
    .ferrocord-button {
      display: flex; align-items: center; justify-content: center;
      width: 56px; height: 26px; padding: 0; border: 0; border-radius: 8px; cursor: pointer;
      font: 700 11px/1 var(--font-primary, system-ui, sans-serif);
      background: var(--background-secondary-alt, #232428);
      color: var(--interactive-normal, #b5bac1);
      transition: background-color 0.1s, color 0.1s;
    }
    .ferrocord-button:hover { background: var(--brand-500, #5865f2); color: #fff; }`;

  const buttons = new Set();
  let box = null;
  let observer = null;
  let floatTimer = null;
  let removeStyle = null;
  let giveUp = false; // true once we have waited long enough for the server list

  // The server-list item that holds Discord's Home button; the stack goes right after it.
  function findAnchor() {
    const home = document.querySelector('[data-list-item-id="guildsnav___home"]');
    const list =
      home && (home.closest('[data-list-id="guildsnav"]') || home.closest('[role="tree"]'));
    if (!list) return null;
    let item = home;
    while (item.parentElement && item.parentElement !== list) item = item.parentElement;
    return item.parentElement === list ? item : null;
  }

  function mount() {
    const anchor = findAnchor();
    if (!anchor) return false;
    anchor.after(box);
    box.classList.remove("is-floating");
    return true;
  }

  function float() {
    fc.log("server list not found; floating the button stack");
    box.classList.add("is-floating");
    document.body.appendChild(box);
  }

  function open() {
    giveUp = false;
    removeStyle = fc.addStyle("buttons", CSS);
    box = document.createElement("div");
    box.className = "ferrocord-buttons";
    mount();

    // Discord re-renders the server list now and then: put the stack back, and move it out of
    // its floating spot once the list finally appears.
    observer = new MutationObserver(() => {
      if (box.isConnected && !box.classList.contains("is-floating")) return;
      if (mount()) return;
      if (giveUp && !box.isConnected) float();
    });
    observer.observe(document.body, { childList: true, subtree: true });

    floatTimer = setTimeout(() => {
      giveUp = true;
      if (!box.isConnected) float();
    }, 20000);
  }

  function close() {
    observer.disconnect();
    clearTimeout(floatTimer);
    box.remove();
    removeStyle();
    box = observer = floatTimer = removeStyle = null;
  }

  // Adds a button to the stack; returns a function that removes it again.
  function addButton(button) {
    if (!box) open();
    button.classList.add("ferrocord-button");
    box.appendChild(button);
    buttons.add(button);
    return () => {
      button.remove();
      buttons.delete(button);
      if (!buttons.size) close();
    };
  }

  fc.serverList = { addButton };
})();
