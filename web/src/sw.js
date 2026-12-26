// Fa funzionare l'app senza internet. Una versione nuova prende il posto della vecchia quando l'app viene chiusa e riaperta,
// mai a metà di un lavoro.
const APP = 'app-__APP__', TESTO = 'testo-__TESTO__', FILE = __FILE__;
self.addEventListener('install', (e) => e.waitUntil(caches.open(APP).then((c) => c.addAll(FILE.map((f) => new Request(f, { cache: 'reload' }))))));
self.addEventListener('activate', (e) => e.waitUntil((async () => {
  for (const k of await caches.keys()) if (/^(app|testo)-/.test(k) && k !== APP && k !== TESTO) await caches.delete(k);
  await self.clients.claim();
})()));
self.addEventListener('fetch', (e) => {
  const u = new URL(e.request.url), qui = new URL('./', self.location).href;
  if (e.request.method !== 'GET' || !u.href.startsWith(qui)) return;
  e.respondWith((async () => {
    const c = await caches.open(u.href.startsWith(qui + 'testo/') ? TESTO : APP);
    const chiave = e.request.mode === 'navigate' ? qui : e.request;
    const gia = await c.match(chiave, { ignoreSearch: true });
    if (gia) return gia;
    const r = await fetch(e.request);
    if (r.status === 200) e.waitUntil(c.put(chiave, r.clone()).catch(() => {}));
    return r;
  })());
});
