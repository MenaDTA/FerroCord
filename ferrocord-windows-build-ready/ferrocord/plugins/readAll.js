// Read All Notifications: a button in the server list that marks every server channel as read.
// Servers only; DMs are left alone on purpose.
(() => {
  "use strict";
  const { register } = window.FerroCord;

  async function readAll({ webpack, toast, log }) {
    const missing = (what) =>
      toast(`Read All: Discord's ${what} was not found (Discord may have changed)`, 7000);

    const stores = {};
    for (const name of ["GuildStore", "GuildChannelStore", "ReadStateStore"]) {
      stores[name] = await webpack.findStore(name);
      if (!stores[name]) return missing(name);
    }
    const dispatcher = await webpack.findByProps("dispatch", "subscribe", "unsubscribe");
    if (!dispatcher) return missing("dispatcher");

    const { GuildStore, GuildChannelStore, ReadStateStore } = stores;
    const channels = [];
    for (const guild of Object.values(GuildStore.getGuilds())) {
      const { SELECTABLE = [], VOCAL = [] } = GuildChannelStore.getChannels(guild.id);
      for (const { channel } of [...SELECTABLE, ...VOCAL]) {
        const messageId =
          ReadStateStore.hasUnread(channel.id) && ReadStateStore.lastMessageId(channel.id);
        if (messageId) channels.push({ channelId: channel.id, messageId, readStateType: 0 });
      }
    }

    if (!channels.length) return toast("Read All: nothing to mark as read");
    dispatcher.dispatch({ type: "BULK_ACK", context: "APP", channels });
    log(`marked ${channels.length} channels as read`);
    toast(`Read All: marked ${channels.length} channel${channels.length === 1 ? "" : "s"} as read`);
  }

  register({
    name: "Read All Notifications",
    start(api) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "ferrocord-readall";
      button.textContent = "Read All";
      button.title = "Mark every server channel as read";
      button.addEventListener("click", () =>
        readAll(api).catch((err) => {
          console.error("[ferrocord] Read All failed:", err);
          api.toast(`Read All failed: ${err.message}`, 7000);
        })
      );
      return api.serverList.addButton(button);
    },
  });
})();
