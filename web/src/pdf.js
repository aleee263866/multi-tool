// Le operazioni sui PDF. Stesse regole del programma per Windows (src/pdf.rs).
import { PDFArray, PDFDocument, PDFName, PDFNumber, PDFRawStream, decodePDFRawStream, degrees } from '@cantoo/pdf-lib';
import { Detto } from './parti.js';
import { apriImmagine, ePdf, inBlob, libera, scansiona, suTela, tela, tronco } from './file.js';

const n = PDFName.of;
export const nuovo = (dati, nome) => new File([dati], nome, { type: 'application/pdf' });

/** Senza password prova anche quella vuota: molti PDF si aprono da tutti e bloccano solo la stampa. */
export async function apri(f, password) {
  const b = new Uint8Array(await f.arrayBuffer());
  let d;
  try { d = await PDFDocument.load(b, { updateMetadata: false, ignoreEncryption: true }); } catch { throw new Detto(`${f.name} non è un PDF leggibile.`); }
  if (d.isEncrypted) {
    try { d = await PDFDocument.load(b, { updateMetadata: false, password: password ?? '' }); } catch {
      throw new Detto(password === undefined ? `${f.name} ha una password. Toglila prima con lo strumento Password.` : `La password di ${f.name} non è questa.`);
    }
    d.eraCifrato = true;
  }
  if (!d.getPageCount()) throw new Detto(`${f.name} non ha pagine.`);
  return d;
}
const salva = (d) => d.save({ useObjectStreams: true, objectsPerTick: 200 });

const A4 = [595.28, 841.89];
/** Una pagina A4 per immagine, dritta o sdraiata a seconda della foto. */
async function mettiFoto(d, f, scan) {
  const i = await apriImmagine(f), [c, x] = suTela(i, 2340);
  x.fillStyle = '#fff'; x.fillRect(0, 0, c.width, c.height);
  x.drawImage(i, 0, 0, c.width, c.height);
  if (scan) scansiona(c, x);
  const { width: w, height: h } = c, b = await inBlob(c, 'image/jpeg', scan ? 0.72 : 0.82);
  libera(c);
  const p = d.addPage(w > h ? [A4[1], A4[0]] : A4), g = p.getSize(), k = Math.min(g.width / w, g.height / h);
  p.drawImage(await d.embedJpg(await b.arrayBuffer()), { x: (g.width - w * k) / 2, y: (g.height - h * k) / 2, width: w * k, height: h * k });
}
export async function daFoto(file, scan, l) {
  const d = await PDFDocument.create();
  for (const [i, f] of file.entries()) { await l.avanza(i / file.length, `Foto ${i + 1} di ${file.length}`); await mettiFoto(d, f, scan); }
  await l.avanza(0.98, 'Salvo');
  return salva(d);
}

export async function unisci(file, l) {
  const d = await PDFDocument.create();
  for (const [i, f] of file.entries()) {
    await l.avanza(i / file.length, `Aggiungo ${f.name}`);
    if (!ePdf(f)) { await mettiFoto(d, f, false); continue; }
    const s = await apri(f);
    for (const p of await d.copyPages(s, s.getPageIndices())) d.addPage(p);
  }
  await l.avanza(0.98, 'Salvo');
  return salva(d);
}

/** Un documento nuovo con le pagine scelte: [{ n: 0, giro: 90 }, ...] */
export async function componi(s, pagine) {
  const d = await PDFDocument.create();
  const v = await d.copyPages(s, pagine.map((p) => p.n));
  v.forEach((p, i) => { if (pagine[i].giro) p.setRotation(degrees((p.getRotation().angle + pagine[i].giro) % 360)); d.addPage(p); });
  return salva(d);
}

/** "1-3, 7, 10-" -> [1,2,3,7,10,...] */
export function leggiPagine(s, max) {
  const v = [];
  for (const t of s.replace(/\s*-\s*/g, '-').split(/[,; ]+/).filter(Boolean)) {
    const m = /^(\d*)(-?)(\d*)$/.exec(t);
    if (!m || t === '-') throw new Detto(`Non capisco "${t}". Scrivi per esempio 1-3, 7.`);
    const a = m[1] ? +m[1] : 1, b = m[2] ? (m[3] ? +m[3] : max) : a;
    if (a < 1 || b < 1 || a > max || b > max) throw new Detto(`Il PDF ha ${max} pagine: "${t}" va oltre.`);
    for (let i = a; a <= b ? i <= b : i >= b; i += a <= b ? 1 : -1) v.push(i);
  }
  return v;
}
export async function dividi(f, quali, l) {
  await l.avanza(0, `Apro ${f.name}`);
  const s = await apri(f), max = s.getPageCount(), v = leggiPagine(quali, max);
  if (v.length) return [nuovo(await componi(s, v.map((p) => ({ n: p - 1 }))), `${tronco(f)}-pagine.pdf`)];
  if (max === 1) throw new Detto('Ha una pagina sola: non c\'è niente da dividere.');
  const out = [], cifre = String(max).length;
  for (let i = 0; i < max; i++) {
    await l.avanza(i / max, `Pagina ${i + 1} di ${max}`);
    out.push(nuovo(await componi(s, [{ n: i }]), `${tronco(f)}-${String(i + 1).padStart(cifre, '0')}.pdf`));
  }
  return out;
}

/** Password con AES a 256 bit. Chi non ce l'ha non apre; chi ce l'ha può fare tutto. */
export async function proteggi(f, password) {
  const d = await apri(f);
  if (d.eraCifrato) throw new Detto(`${f.name} è già protetto.`);
  const caso = Array.from(crypto.getRandomValues(new Uint8Array(18)), (x) => x.toString(16).padStart(2, '0')).join('');
  d.encrypt({ userPassword: password, ownerPassword: caso, permissions: { printing: 'highResolution', modifying: true, copying: true, annotating: true, fillingForms: true, contentAccessibility: true, documentAssembly: true } });
  return nuovo(await d.save(), `${tronco(f)}-protetto.pdf`);
}
export async function sblocca(f, password) {
  const d = await apri(f, password);
  if (!d.eraCifrato) throw new Detto(`${f.name} non ha nessuna password.`);
  return nuovo(await salva(d), `${tronco(f)}-libero.pdf`);
}

/** Riduce le immagini a circa 150 dpi. Il testo resta testo. */
export async function alleggerisci(f, l, da = 0, quota = 1) {
  await l.avanza(da, `Apro ${f.name}`);
  const d = await apri(f), c = d.context, maschere = new Set(), imgs = [];
  for (const [, o] of c.enumerateIndirectObjects()) if (o instanceof PDFRawStream) for (const k of ['SMask', 'Mask']) { const r = o.dict.get(n(k)); if (r) maschere.add(r.toString()); }
  for (const [r, o] of c.enumerateIndirectObjects()) if (o instanceof PDFRawStream && o.dict.lookup(n('Subtype')) === n('Image') && !maschere.has(r.toString())) imgs.push([r, o]);
  for (const [i, [r, o]] of imgs.entries()) {
    await l.avanza(da + quota * (i / imgs.length), `Alleggerisco le immagini: ${i + 1} di ${imgs.length}`);
    const s = await piccola(o).catch(() => null); // un formato strano si lascia com'è
    if (s) c.assign(r, s);
  }
  await l.avanza(da + quota * 0.98, 'Salvo');
  const b = await salva(d);
  return b.length > f.size * 0.97 ? null : nuovo(b, `${tronco(f)}-leggero.pdf`);
}

async function piccola(s) {
  const get = (k) => s.dict.lookup(n(k)), int = (k) => { const v = get(k); return v instanceof PDFNumber ? v.asNumber() : 0; };
  const w = int('Width'), h = int('Height');
  if (w * h < 40000 || w * h > 60e6 || int('BitsPerComponent') !== 8 || get('Mask') instanceof PDFArray || get('Decode')) return null;
  let cs = get('ColorSpace'), canali = { '/DeviceRGB': 3, '/DeviceGray': 1 }[cs?.toString()];
  if (cs instanceof PDFArray) {
    const t = cs.lookup(0).toString();
    canali = t === '/CalRGB' ? 3 : t === '/CalGray' ? 1 : t === '/ICCBased' ? cs.lookup(1).dict.lookup(n('N')).asNumber() : 0;
  }
  if (canali !== 3 && canali !== 1) return null;
  const fl = get('Filter'), filtri = fl instanceof PDFArray ? fl.asArray().map(String) : fl ? [fl.toString()] : [];
  const k = Math.min(1, 1700 / Math.max(w, h)), [t, x] = tela(w * k, h * k);
  try {
    if (filtri.length === 1 && filtri[0] === '/DCTDecode') {
      const i = await apriImmagine(new Blob([senzaExif(s.contents)], { type: 'image/jpeg' }), '');
      if (i.naturalWidth !== w || i.naturalHeight !== h) return null;
      x.drawImage(i, 0, 0, t.width, t.height);
    } else if (filtri.every((f) => f === '/FlateDecode')) {
      if (w * h > 16e6) return null;
      const px = srotola(filtri.length ? decodePDFRawStream(s).decode() : s.contents, get('DecodeParms'), w, h, canali);
      if (!px) return null;
      const [g, y] = tela(w, h), d = y.createImageData(w, h), o = d.data;
      for (let i = 0, j = 0; i < o.length; i += 4, j += canali) { o[i] = px[j]; o[i + 1] = px[canali === 3 ? j + 1 : j]; o[i + 2] = px[canali === 3 ? j + 2 : j]; o[i + 3] = 255; }
      y.putImageData(d, 0, 0);
      x.drawImage(g, 0, 0, t.width, t.height);
      libera(g);
    } else return null;
    const b = new Uint8Array(await (await inBlob(t, 'image/jpeg', 0.62)).arrayBuffer());
    if (b.length > s.contents.length * 0.9) return null;
    const dict = s.dict.clone(s.dict.context);
    dict.set(n('Width'), PDFNumber.of(t.width)); dict.set(n('Height'), PDFNumber.of(t.height));
    dict.set(n('Filter'), n('DCTDecode')); dict.set(n('ColorSpace'), n('DeviceRGB')); dict.set(n('Length'), PDFNumber.of(b.length));
    dict.delete(n('DecodeParms'));
    return PDFRawStream.of(dict, b);
  } finally { libera(t); }
}
/** I lettori di PDF ignorano l'orientamento scritto nel JPEG, i browser no: si toglie. */
function senzaExif(b) {
  const pezzi = [b.subarray(0, 2)];
  let i = 2;
  while (i + 4 < b.length && b[i] === 0xff && b[i + 1] !== 0xda) {
    const fine = i + 2 + (b[i + 2] << 8 | b[i + 3]);
    if (b[i + 1] !== 0xe1) pezzi.push(b.subarray(i, fine));
    i = fine;
  }
  return new Blob([...pezzi, b.subarray(i)]);
}
/** Toglie i "predittori" PNG delle immagini compresse senza perdita. */
export function srotola(b, parms, w, h, canali) {
  if (parms instanceof PDFArray) return null;
  const p = parms?.lookup?.(n('Predictor'))?.asNumber() ?? 1, riga = w * canali;
  if (p === 1) return b.length >= riga * h ? b : null;
  if (p < 10 || b.length < (riga + 1) * h) return null;
  const o = new Uint8Array(riga * h);
  for (let y = 0; y < h; y++) {
    const t = b[y * (riga + 1)], da = y * (riga + 1) + 1, a = y * riga;
    for (let i = 0; i < riga; i++) {
      const L = i >= canali ? o[a + i - canali] : 0, U = y ? o[a + i - riga] : 0, C = y && i >= canali ? o[a + i - riga - canali] : 0;
      let v = 0;
      if (t === 1) v = L; else if (t === 2) v = U; else if (t === 3) v = (L + U) >> 1;
      else if (t === 4) { const q = L + U - C, x = Math.abs(q - L), z = Math.abs(q - U), k = Math.abs(q - C); v = x <= z && x <= k ? L : z <= k ? U : C; }
      o[a + i] = b[da + i] + v;
    }
  }
  return o;
}
