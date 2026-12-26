// Disegna le pagine dei PDF e ne legge il testo, con pdf.js.
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.min.mjs';
import { Detto } from './parti.js';
import { libera, tela } from './file.js';

const qui = (p) => new URL(p, document.baseURI).href;
pdfjs.GlobalWorkerOptions.workerSrc = qui('pdf/worker.js');

export async function apriPagine(f) {
  const t = pdfjs.getDocument({ data: new Uint8Array(await f.arrayBuffer()), cMapUrl: qui('pdf/cmaps/'), cMapPacked: true, standardFontDataUrl: qui('pdf/standard_fonts/'), wasmUrl: qui('pdf/wasm/'), iccUrl: qui('pdf/iccs/') });
  try { return await t.promise; } catch (e) {
    throw new Detto(e?.name === 'PasswordException' ? `${f.name} ha una password. Toglila prima con lo strumento Password.` : `${f.name} non è un PDF leggibile.`);
  }
}
/** La pagina disegnata su una tela larga al massimo `lato` punti sul lato lungo. */
export async function disegna(pdf, n, lato) {
  const p = await pdf.getPage(n), v = p.getViewport({ scale: 1 }), k = lato / Math.max(v.width, v.height), g = p.getViewport({ scale: k });
  const [c, x] = tela(g.width, g.height);
  try { await p.render({ canvasContext: x, canvas: c, viewport: g, background: '#fff' }).promise; } catch (e) { libera(c); throw e; } finally { p.cleanup(); }
  return [c, x];
}
export async function testoPagina(pdf, n) {
  const p = await pdf.getPage(n), t = await p.getTextContent();
  p.cleanup();
  return t.items.map((i) => (i.str ?? '') + (i.hasEOL ? '\n' : '')).join('').trim();
}
