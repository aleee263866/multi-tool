// Un piccolo server per vedere dist/ sul proprio computer, sotto lo stesso percorso di GitHub Pages.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
import { pathToFileURL } from 'node:url';

const TIPI = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.wasm': 'application/wasm', '.webmanifest': 'application/manifest+json', '.txt': 'text/plain; charset=utf-8' };
export function servi(porta = 0) {
  const dist = join(import.meta.dirname, 'dist');
  const s = createServer(async (q, r) => {
    const p = decodeURIComponent(new URL(q.url, 'http://x').pathname).replace(/^\/multi-tool\//, '/');
    const f = normalize(join(dist, p.endsWith('/') ? `${p}index.html` : p));
    try {
      if (!f.startsWith(dist)) throw 0;
      const d = await readFile(f);
      r.writeHead(200, { 'content-type': TIPI[extname(f)] ?? 'application/octet-stream', 'cache-control': 'no-store' }).end(d);
    } catch { r.writeHead(404).end(); }
  });
  return new Promise((ok) => s.listen(porta, '127.0.0.1', () => ok({ url: `http://127.0.0.1:${s.address().port}/multi-tool/`, chiudi: () => { s.closeAllConnections(); s.close(); } })));
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) console.log((await servi(8080)).url);
