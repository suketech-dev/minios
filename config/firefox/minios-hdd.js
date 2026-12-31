// MiniOS v2 — Reduce USB HDD thrashing by moving Firefox cache to RAM (128 MiB cap)
pref("browser.cache.disk.enable", false);
pref("browser.cache.offline.enable", false);
pref("browser.cache.memory.enable", true);
pref("browser.cache.memory.capacity", 131072);
pref("browser.sessionstore.interval", 60000);
