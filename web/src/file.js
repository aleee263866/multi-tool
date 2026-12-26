// Scegliere, mostrare, condividere i file. Niente lascia il telefono se non è chi lo usa a condividerlo.
import { Detto } from './parti.js';

export const ePdf = (f) => f.type === 'application/pdf' || /\.pdf$/i.test(f.name);
export const eImmagine = (f) => f.type.startsWith('image/') || /\.(jpe?g|png|webp|gif|heic|heif|bmp|avif|tiff?)$/i.test(f.name);
export const tronco = (f) => f.name.replace(/\.[^.]+$/, '') || 'file';
const num = (n, d) => n.toLocaleString('it-IT', { maximumFractionDigits: d });
export const peso = (n) => (n < 1000 ? `${n} byte` : n < 1e6 ? `${num(n / 1e3, 0)} KB` : `${num(n / 1e6, n < 1e7 ? 1 : 0)} MB`);
export const quanti = (n, uno, tanti) => `${num(n, 0)} ${n === 1 ? uno : tanti}`;

let casella;
export function scegli(accetta, molti) {
  casella?.remove();
  casella = document.createElement('input');
  Object.assign(casella, { type: 'file', accept: accetta ?? '', multiple: !!molti, hidden: true, id: 'scegli-file' });
  document.body.append(casella); // iOS vuole la casella dentro la pagina
  return new Promise((ok) => { casella.onchange = () => ok([...casella.files]); casella.oncancel = () => ok([]); casella.click(); });
}

export function scarica(f) {
  const a = document.createElement('a'), u = URL.createObjectURL(f);
  a.href = u; a.download = f.name;
  document.body.append(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(u), 60000);
}

/** Il foglio Condividi dell'iPhone, che sa anche salvare su File e in Foto. Dove non c'è, scarica. */
export async function condividi(file) {
  if (navigator.canShare?.({ files: file })) {
    try { await navigator.share({ files: file }); return true; } catch (e) { if (e.name === 'AbortError') return false; }
  }
  for (const f of file) { scarica(f); await new Promise((ok) => setTimeout(ok, 250)); }
  return true;
}

export async function copia(testo) {
  try { await navigator.clipboard.writeText(testo); return true; } catch { return false; }
}

/** Apre un'immagine già dritta secondo l'orientamento della foto. */
export async function apriImmagine(blob, nome = blob.name) {
  const u = URL.createObjectURL(blob), i = new Image();
  try { i.src = u; await i.decode(); return i; } catch { throw new Detto(`Non riesco ad aprire ${nome}: il formato non è supportato o il file è rovinato.`); } finally { URL.revokeObjectURL(u); }
}
export function tela(w, h) {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w)); c.height = Math.max(1, Math.round(h));
  const x = c.getContext('2d', { willReadFrequently: false });
  if (!x) throw new Detto('Il telefono ha finito la memoria. Chiudi altre app e riprova con meno file.');
  x.imageSmoothingQuality = 'high';
  return [c, x];
}
/** Safari tiene la memoria di una tela finché non la si svuota. */
export const libera = (c) => { c.width = c.height = 0; };
export const suTela = (i, lato, area = 16e6) => {
  const w = i.naturalWidth ?? i.width, h = i.naturalHeight ?? i.height;
  const k = Math.min(1, lato / Math.max(w, h), Math.sqrt(area / (w * h)));
  const [c, x] = tela(w * k, h * k);
  return [c, x];
};
export const inBlob = (c, tipo, q) => new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Detto('Il telefono ha finito la memoria. Chiudi altre app e riprova.'))), tipo, q));

/** Vero per lavagne, slide e schermate scure: il fondo è la parte scura, le scritte quella chiara. */
function scura(s) {
  const v = [];
  for (let i = 0; i < s.length; i += 4) v.push(s[i] * 0.3 + s[i + 1] * 0.59 + s[i + 2] * 0.11);
  v.sort((a, b) => a - b);
  const q = (k) => v[Math.floor((v.length - 1) * k)];
  return q(0.5) < 90 && q(0.5) - q(0.02) < (q(0.98) - q(0.5)) * 0.6;
}

/** Foto di appunti come da scanner: carta bianca, ombre via, colori degli evidenziatori salvi. Quelle a fondo scuro restano come sono. */
export function scansiona(c, x) {
  const { width: w, height: h } = c, W = Math.max(2, Math.ceil(w / 24)), H = Math.max(2, Math.ceil(h / 24));
  const [p, px] = tela(W, H);
  px.drawImage(c, 0, 0, W, H);
  const s = px.getImageData(0, 0, W, H).data;
  libera(p);
  if (scura(s)) return;
  // La carta attorno a ogni punto: il più chiaro dei vicini, poi ammorbidito
  let f = [0, 1, 2].map((n) => Float32Array.from({ length: W * H }, (_, i) => s[i * 4 + n]));
  const passa = (a, r, fn) => { const o = new Float32Array(a.length); for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) o[j * W + i] = fn(a, i, j, r); return o; };
  const max = (a, i, j, r) => { let m = 0; for (let v = Math.max(0, j - r); v <= Math.min(H - 1, j + r); v++) for (let u = Math.max(0, i - r); u <= Math.min(W - 1, i + r); u++) m = Math.max(m, a[v * W + u]); return m; };
  const media = (a, i, j, r) => { let m = 0, n = 0; for (let v = Math.max(0, j - r); v <= Math.min(H - 1, j + r); v++) for (let u = Math.max(0, i - r); u <= Math.min(W - 1, i + r); u++) { m += a[v * W + u]; n++; } return m / n; };
  f = f.map((a) => passa(passa(a, 2, max), 3, media));
  const d = x.getImageData(0, 0, w, h), o = d.data;
  for (let j = 0, k = 0; j < h; j++) {
    const v = Math.min(H - 1.001, Math.max(0, (j + 0.5) * H / h - 0.5)), v0 = v | 0, dv = v - v0;
    for (let i = 0; i < w; i++, k += 4) {
      const u = Math.min(W - 1.001, Math.max(0, (i + 0.5) * W / w - 0.5)), u0 = u | 0, du = u - u0, q = v0 * W + u0;
      for (let n = 0; n < 3; n++) {
        const a = f[n], su = a[q] + (a[q + 1] - a[q]) * du, giu = a[q + W] + (a[q + W + 1] - a[q + W]) * du;
        o[k + n] = (o[k + n] / Math.max(24, su + (giu - su) * dv) - 0.12) * 325; // uint8clamped taglia da solo
      }
    }
  }
  x.putImageData(d, 0, 0);
}
