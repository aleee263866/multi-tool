// Legge il testo dalle immagini con Tesseract, in italiano e inglese. Il motore si scarica al primo uso e poi resta.
import { createWorker, OEM, PSM } from 'tesseract.js';
import { Detto } from './parti.js';
import { libera, scansiona, tela } from './file.js';

const qui = (p) => new URL(p, document.baseURI).href;
let motore, avanti = () => {};

async function accendi() {
  motore ??= createWorker(['ita', 'eng'], OEM.LSTM_ONLY, {
    workerPath: qui('testo/worker.js'), corePath: qui('testo'), langPath: qui('testo'), workerBlobURL: false,
    cacheMethod: 'none', // lo conserva già il service worker
    logger: (m) => avanti(m), errorHandler: () => {},
  }).then(async (m) => { await m.setParameters({ tessedit_pageseg_mode: PSM.AUTO }); return m; }); // riconosce le colonne
  try { return await motore; } catch { motore = null; throw new Detto('Non riesco a scaricare il lettore di testo. Serve internet solo la prima volta: riprova.'); }
}
export async function spegni() { const m = motore; motore = null; (await m?.catch(() => null))?.terminate(); }

/** Grigi, contrasto pieno e scritte scure su chiaro: è quello che il motore legge meglio. */
function prepara(c, x) {
  const d = x.getImageData(0, 0, c.width, c.height), o = d.data, conta = new Uint32Array(256);
  for (let i = 0; i < o.length; i += 4) { const g = (o[i] * 77 + o[i + 1] * 150 + o[i + 2] * 29) >> 8; o[i] = g; conta[g]++; }
  const n = o.length / 4, quota = (q) => { let s = 0, i = 0; while (i < 255 && (s += conta[i]) < n * q) i++; return i; };
  const a = quota(0.005), b = Math.max(a + 1, quota(0.995)), gira = quota(0.5) < (a + b) / 2;
  for (let i = 0; i < o.length; i += 4) { let g = (o[i] - a) * 255 / (b - a); if (gira) g = 255 - g; o[i] = o[i + 1] = o[i + 2] = g; }
  x.putImageData(d, 0, 0);
}

/** Via quello che il motore ha tirato a indovinare: ombre, bordi del tavolo, disegni. */
function pulito(blocchi) {
  const riga = (r) => {
    const w = [...r.words], dubbia = (x) => x && x.confidence < 60 && x.text.length < 3;
    while (dubbia(w[0])) w.shift();
    while (dubbia(w.at(-1))) w.pop();
    return w.map((x) => x.text).join(' ');
  };
  return (blocchi ?? []).flatMap((b) => b.paragraphs)
    .map((p) => p.lines.filter((r) => r.confidence >= 50).map(riga).filter((t) => /[\p{L}\d]/u.test(t)).join('\n'))
    .filter(Boolean).join('\n\n');
}
const girata = (c, gradi) => {
  const storto = gradi % 180 !== 0, [g, x] = tela(storto ? c.height : c.width, storto ? c.width : c.height);
  x.translate(g.width / 2, g.height / 2); x.rotate(gradi * Math.PI / 180); x.drawImage(c, -c.width / 2, -c.height / 2);
  return g;
};

export async function leggi(c, x, l, da, quota, dice) {
  scansiona(c, x);
  prepara(c, x);
  await l.avanza(da, 'Preparo il lettore di testo');
  const m = await accendi();
  let giro = 0;
  avanti = (s) => { if (s.status === 'recognizing text') l.avanza(da + quota * (giro + s.progress) / (giro ? 4 : 1), dice).catch(() => {}); };
  const una = async (t) => { await l.avanza(da, dice); const { data: d } = await m.recognize(t, { rotateAuto: true }, { text: false, blocks: true }); return { testo: pulito(d.blocks), sicuro: d.confidence }; };
  try {
    let r = await una(c);
    // Non ci capisce niente: forse il foglio è capovolto o di lato
    for (const gradi of [180, 90, 270]) {
      if (r.sicuro >= 65 && r.testo) break;
      giro++;
      const g = girata(c, gradi);
      try { const n = await una(g); if (n.testo && (n.sicuro > r.sicuro || !r.testo)) r = n; } finally { libera(g); }
    }
    return r.testo;
  } finally { avanti = () => {}; }
}
