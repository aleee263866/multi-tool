// Usa l'app come la userebbe una persona, in formato iPhone. BROWSER=webkit prova il motore di Safari.
import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import playwright from 'playwright';
import { PDFDocument, StandardFonts } from '@cantoo/pdf-lib';
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs';
import { servi } from '../servi.mjs';
import { COLORI, contrasto, tavolozza } from '../src/tema.js';

const motore = process.env.BROWSER ?? 'chromium', { defaultBrowserType, ...iphone } = playwright.devices['iPhone 14'];
const campioni = join(import.meta.dirname, '../../prove/testo');
let sito, browser, ctx, p, fuori;
before(async () => { sito = await servi(); browser = await playwright[motore].launch(); });
after(async () => { await browser?.close(); sito?.chiudi(); });

async function apri(dove = '', altro) {
  await ctx?.close();
  ctx = await browser.newContext({ ...iphone, acceptDownloads: true, colorScheme: 'dark', ...altro });
  fuori = [];
  p = await ctx.newPage();
  p.setDefaultTimeout(15000);
  p.on('request', (r) => { if (!/^(blob:|data:)/.test(r.url()) && !r.url().startsWith(sito.url)) fuori.push(r.url()); });
  p.on('pageerror', (e) => fuori.push(String(e)));
  // Il motore del testo scrive tra gli errori anche i suoi appunti di lavoro
  p.on('console', (m) => { if (m.type() === 'error' && !/special-words|Estimating resolution/.test(m.text())) fuori.push(m.text()); });
  // Le prove leggono i file scaricati: il foglio Condividi di sistema non si può premere da qui
  await p.addInitScript(() => { Object.defineProperty(navigator, 'canShare', { value: undefined, configurable: true }); });
  await p.goto(sito.url + (dove && '#/' + dove));
}
const tasto = (t) => p.getByRole('button', { name: t, exact: true });
async function scegli(chi, file) {
  const [c] = await Promise.all([p.waitForEvent('filechooser'), chi.click()]);
  await c.setFiles(file);
}
async function salva(nome = 'Salva o condividi') {
  await tasto(nome).waitFor({ timeout: 60000 });
  const [d] = await Promise.all([p.waitForEvent('download'), tasto(nome).click()]);
  // Il WebKit di Playwright scrive _ al posto degli spazi
  return { nome: d.suggestedFilename().replaceAll('_', ' '), dati: await readFile(await d.path()) };
}
const leggi = async (dati, password) => {
  const d = await pdfjs.getDocument({ data: new Uint8Array(dati), password, verbosity: 0 }).promise, v = [];
  for (let i = 1; i <= d.numPages; i++) { const g = await d.getPage(i); v.push({ testo: (await g.getTextContent()).items.map((t) => t.str).join(' ').trim(), giro: g.rotate, lati: g.view.slice(2).map(Math.round) }); }
  await d.loadingTask.destroy();
  return v;
};
async function pdf(nome, n, foto) {
  const d = await PDFDocument.create(), f = await d.embedFont(StandardFonts.Helvetica);
  for (let i = 1; i <= n; i++) { const g = d.addPage([300, 400]); g.drawText(`${nome} ${i}`, { x: 40, y: 200, size: 30, font: f }); if (foto) g.drawImage(await d.embedPng(foto), { x: 0, y: 0, width: 300, height: 150 }); }
  return { name: `${nome}.pdf`, mimeType: 'application/pdf', buffer: Buffer.from(await d.save()) };
}
/** Un disegno pieno di dettagli, fatto dal browser. */
const disegno = (w, h, tipo = 'image/png') => p.evaluate(([w, h, tipo]) => {
  const c = document.createElement('canvas'); c.width = w; c.height = h;
  const x = c.getContext('2d'), g = x.createLinearGradient(0, 0, w, h);
  g.addColorStop(0, '#d33'); g.addColorStop(1, '#33d'); x.fillStyle = g; x.fillRect(0, 0, w, h);
  for (let i = 0; i < 4000; i++) { x.fillStyle = `hsl(${i * 37} 70% 50% / .5)`; x.fillRect((i * 7919) % w, (i * 104729) % h, 40, 9); }
  return c.toDataURL(tipo).split(',')[1];
}, [w, h, tipo]).then((b) => Buffer.from(b, 'base64'));
const testi = (v) => v.map((x) => x.testo);

test('ogni colore si legge, in chiaro e in scuro, con lo sfondo tinto o no', () => {
  for (const scuro of [true, false]) for (const tinto of [true, false]) for (const c of [...COLORI.map((x) => x[1]), '#000000', '#ffffff', '#ffff00', '#00ff00', '#0000ff', '#ff00ff', '#ffc0cb', '#808080']) {
    const t = tavolozza(scuro, c, tinto), qui = `${c} scuro=${scuro} tinto=${tinto}`;
    for (const [a, b, m] of [['text', 'bg', 7], ['text', 'card', 7], ['text', 'hover', 4.5], ['muted', 'bg', 4.5], ['muted', 'card', 4.5], ['accText', 'accSoft', 4.5], ['accText', 'card', 4.5], ['accText', 'bg', 4.5], ['onAcc', 'acc', 3.4]]) assert.ok(contrasto(t[a], t[b]) >= m, `${a} su ${b}: ${contrasto(t[a], t[b]).toFixed(2)} (${qui})`);
  }
});

test('la home propone gli strumenti giusti e unisce due PDF nell\'ordine scelto', async () => {
  await apri();
  await scegli(tasto('Scegli file'), [await pdf('uno', 2), await pdf('due', 1)]);
  await p.getByRole('button', { name: /^Unisci/ }).click();
  await tasto('Sposta giù uno.pdf').click();
  await tasto('Unisci').click();
  await p.getByLabel('Nome').fill('Esame: storia');
  await p.getByLabel('Nome').press('Enter');
  const r = await salva();
  assert.equal(r.nome, 'Esame storia.pdf');
  assert.deepEqual(testi(await leggi(r.dati)), ['due 1', 'uno 1', 'uno 2']);
  await p.getByRole('button', { name: 'Usa in un altro strumento' }).click();
  await p.getByRole('heading', { name: 'Cosa ci facciamo?' }).waitFor();
  assert.deepEqual(fuori, []);
});

test('le foto diventano pagine A4, dritte o sdraiate', async () => {
  await apri('foto-pdf');
  const file = [{ name: 'a.jpg', mimeType: 'image/jpeg', buffer: await disegno(1500, 2000, 'image/jpeg') }, { name: 'b.png', mimeType: 'image/png', buffer: await disegno(1600, 900) }];
  await scegli(p.getByRole('button', { name: /Scegli o scatta/ }), file);
  await tasto('Crea il PDF').click();
  const r = await salva();
  assert.match(r.nome, /^Appunti \d{4}-\d\d-\d\d\.pdf$/);
  assert.deepEqual((await leggi(r.dati)).map((x) => x.lati), [[595, 842], [842, 595]]);
  assert.deepEqual(fuori, []);
});

test('le pagine si spostano, si girano e si tolgono', async () => {
  await apri('pagine');
  await scegli(p.getByRole('button', { name: /Scegli un PDF/ }), await pdf('pag', 4));
  await p.locator('.foglio img').nth(3).waitFor();
  await tasto('Pagina 4').click();
  await tasto('Sposta prima').click();
  await tasto('Gira').click();
  await tasto('Lascia la scelta').click();
  await tasto('Pagina 1').click();
  await tasto('Togli').click();
  await tasto('Salva il PDF').click();
  const r = await leggi((await salva()).dati);
  assert.deepEqual(testi(r), ['pag 2', 'pag 4', 'pag 3']);
  assert.deepEqual(r.map((x) => x.giro), [0, 90, 0]);
  await tasto('Ricomincia').click();
  await p.getByRole('button', { name: /Scegli un PDF/ }).waitFor();
  assert.deepEqual(fuori, []);
});

test('dividi estrae le pagine scritte, oppure fa un file per pagina', async () => {
  await apri('dividi');
  await scegli(p.getByRole('button', { name: /Scegli un PDF/ }), await pdf('libro', 5));
  await p.getByLabel('Pagine da estrarre').fill('4-, 9');
  await tasto('Dividi').click();
  await p.getByText('Il PDF ha 5 pagine: "9" va oltre.').waitFor();
  await p.getByLabel('Pagine da estrarre').fill('4 - 5, 1');
  await tasto('Dividi').click();
  assert.deepEqual(testi(await leggi((await salva()).dati)), ['libro 4', 'libro 5', 'libro 1']);
  await tasto('Ricomincia').click();
  await scegli(p.getByRole('button', { name: /Scegli un PDF/ }), await pdf('libro', 3));
  await p.getByLabel('Pagine da estrarre').fill('');
  await tasto('Dividi').click();
  await p.getByText('3 PDF, uno per pagina').waitFor();
  const [d] = await Promise.all([p.waitForEvent('download'), tasto('Condividi libro-2.pdf').click()]);
  assert.deepEqual(testi(await leggi(await readFile(await d.path()))), ['libro 2']);
  assert.deepEqual(fuori, []);
});

test('alleggerisci riduce le immagini e lascia il testo', async () => {
  await apri('alleggerisci');
  const f = await pdf('pesante', 2, await disegno(2400, 1800));
  await scegli(p.getByRole('button', { name: /Scegli i PDF/ }), f);
  await tasto('Alleggerisci').click();
  const r = await salva();
  assert.ok(r.dati.length < f.buffer.length * 0.6, `${f.buffer.length} -> ${r.dati.length}`);
  assert.deepEqual(testi(await leggi(r.dati)), ['pesante 1', 'pesante 2']);
  await tasto('Ricomincia').click();
  await scegli(p.getByRole('button', { name: /Scegli i PDF/ }), await pdf('magro', 1));
  await tasto('Alleggerisci').click();
  await p.getByText('magro.pdf è già leggero.').waitFor();
  assert.deepEqual(fuori, []);
});

test('la password si mette e si toglie', async () => {
  await apri('password');
  await scegli(p.getByRole('button', { name: /Scegli i PDF/ }), await pdf('segreto', 1));
  assert.ok(await tasto('Metti la password').isDisabled());
  await p.getByLabel('Password', { exact: true }).fill('perché-no');
  await tasto('Metti la password').click();
  const r = await salva();
  await assert.rejects(leggi(r.dati), { name: 'PasswordException' });
  assert.deepEqual(testi(await leggi(r.dati, 'perché-no')), ['segreto 1']);
  await tasto('Ricomincia').click();
  await scegli(p.getByRole('button', { name: /Scegli i PDF/ }), { name: 's.pdf', mimeType: 'application/pdf', buffer: r.dati });
  await p.getByRole('radio', { name: 'Togli' }).check();
  await p.getByLabel('Password', { exact: true }).fill('sbagliata');
  await tasto('Togli la password').click();
  await p.getByText('La password di s.pdf non è questa.').waitFor();
  await p.getByLabel('Password', { exact: true }).fill('perché-no');
  await tasto('Togli la password').click();
  assert.deepEqual(testi(await leggi((await salva()).dati)), ['segreto 1']);
  assert.deepEqual(fuori, []);
});

test('il testo si legge dalle foto, dai PDF e dalle scansioni', { timeout: 240000 }, async () => {
  await apri('testo');
  const foto = await readFile(join(campioni, 'slide_scura.png')), atteso = await readFile(join(campioni, 'slide_scura.txt'), 'utf8');
  const parole = (s) => new Set(s.toLowerCase().match(/[\p{L}\d]{4,}/gu));
  const somiglia = (t) => { const a = parole(t), v = [...parole(atteso)]; return v.filter((x) => a.has(x)).length / v.length; };
  await scegli(p.getByRole('button', { name: /Scegli foto o PDF/ }), { name: 'slide.png', mimeType: 'image/png', buffer: foto });
  await tasto('Leggi il testo').click();
  await tasto('Copia').waitFor({ timeout: 120000 });
  let t = await p.getByLabel('Testo').inputValue();
  assert.ok(somiglia(t) > 0.85, `${somiglia(t)}: ${t}`);
  await tasto('Ricomincia').click();
  const capovolta = await p.evaluate(async (b) => { const i = new Image(); i.src = 'data:image/png;base64,' + b; await i.decode(); const c = document.createElement('canvas'); c.width = i.width; c.height = i.height; const x = c.getContext('2d'); x.rotate(Math.PI); x.drawImage(i, -i.width, -i.height); return c.toDataURL().split(',')[1]; }, foto.toString('base64'));
  await scegli(p.getByRole('button', { name: /Scegli foto o PDF/ }), { name: 'capovolta.png', mimeType: 'image/png', buffer: Buffer.from(capovolta, 'base64') });
  await tasto('Leggi il testo').click();
  await tasto('Copia').waitFor({ timeout: 120000 });
  t = await p.getByLabel('Testo').inputValue();
  assert.ok(somiglia(t) > 0.85, `capovolta ${somiglia(t)}: ${t}`);
  await tasto('Ricomincia').click();
  const d = await PDFDocument.create(), im = await d.embedPng(foto);
  d.addPage([im.width / 2, im.height / 2]).drawImage(im, { x: 0, y: 0, width: im.width / 2, height: im.height / 2 });
  d.addPage([300, 300]).drawText('Questa pagina ha gia il suo testo', { x: 10, y: 100, size: 14 });
  await scegli(p.getByRole('button', { name: /Scegli foto o PDF/ }), { name: 'misto.pdf', mimeType: 'application/pdf', buffer: Buffer.from(await d.save()) });
  await tasto('Leggi il testo').click();
  await tasto('Copia').waitFor({ timeout: 120000 });
  t = await p.getByLabel('Testo').inputValue();
  assert.ok(somiglia(t) > 0.85, `${somiglia(t)}: ${t}`);
  assert.match(t, /Questa pagina ha gia il suo testo$/);
  assert.deepEqual(fuori, []);
});

test('le immagini cambiano formato e grandezza', async () => {
  await apri('immagini');
  await scegli(p.getByRole('button', { name: /Scegli le immagini/ }), { name: 'mare.png', mimeType: 'image/png', buffer: await disegno(3000, 1500) });
  await p.getByRole('radio', { name: 'Piccola' }).check();
  await tasto('Converti').click();
  const r = await salva();
  assert.equal(r.nome, 'mare.jpg');
  const lati = await p.evaluate(async (b) => { const i = new Image(); i.src = 'data:image/jpeg;base64,' + b; await i.decode(); return [i.naturalWidth, i.naturalHeight]; }, r.dati.toString('base64'));
  assert.deepEqual(lati, [1280, 640]);
  assert.deepEqual(fuori, []);
});

test('il codice QR creato si rilegge uguale', async () => {
  await apri('qr');
  await p.getByLabel('Testo o link').fill('Perché no? https://example.com/è');
  const r = await salva();
  await p.getByRole('radio', { name: 'Leggi' }).check();
  await scegli(p.getByRole('button', { name: /Scegli o scatta/ }), { name: 'q.png', mimeType: 'image/png', buffer: r.dati });
  await p.getByText('Perché no? https://example.com/è').waitFor();
  assert.deepEqual(fuori, []);
});

test('Annulla ferma il lavoro e un file rovinato dà un messaggio chiaro', async () => {
  await apri('unisci');
  await scegli(p.getByRole('button', { name: /Scegli PDF e foto/ }), [await pdf('buono', 1), { name: 'rotto.pdf', mimeType: 'application/pdf', buffer: Buffer.from('ciao') }]);
  await tasto('Unisci').click();
  await p.getByText('rotto.pdf non è un PDF leggibile.').waitFor();
  await tasto('Togli rotto.pdf').click();
  assert.ok(await tasto('Unisci').isDisabled());
  assert.deepEqual(fuori, []);
});

test('il colore scelto resta, e parte dal rosa', async () => {
  await apri('impostazioni');
  const v = (n) => p.evaluate((n) => document.documentElement.style.getPropertyValue(n), n);
  assert.equal(await v('--acc'), '#d73384');
  await tasto('Viola').click();
  await p.getByRole('switch', { name: /Sfondo colorato/ }).check();
  await p.getByRole('radio', { name: 'Chiaro' }).check();
  await p.reload();
  assert.equal(await v('--acc'), '#7a3fc2');
  assert.equal(await p.evaluate(() => document.querySelector('link[rel=apple-touch-icon]').getAttribute('href')), 'icone/viola.png');
  assert.ok(await p.getByRole('switch', { name: /Sfondo colorato/ }).isChecked());
  assert.equal(await p.evaluate(() => document.documentElement.style.colorScheme), 'light');
});

test('a 320 punti di larghezza non si esce dallo schermo', async () => {
  await apri('', { viewport: { width: 320, height: 640 }, screen: { width: 320, height: 640 } });
  for (const s of ['', 'impostazioni', 'qr', 'testo', 'password']) {
    await p.goto(`${sito.url}#/${s}`);
    await p.locator('h1').waitFor();
    assert.ok(await p.evaluate(() => document.documentElement.scrollWidth <= 320), `/${s} mentre entra`);
    await p.waitForTimeout(400); // la schermata entra scorrendo di lato
    const m = await p.evaluate(() => ({ larga: document.documentElement.scrollWidth, schermo: document.documentElement.clientWidth, fuori: [...document.querySelectorAll('main *')].filter((e) => e.getBoundingClientRect().right > document.documentElement.clientWidth + 1).map((e) => e.outerHTML.slice(0, 80)) }));
    assert.ok(m.schermo === 320 && m.larga <= 320 && !m.fuori.length, `/${s} ${JSON.stringify(m)}`);
  }
});

// Playwright sa staccare la rete ai service worker solo in Chromium
test('dopo la prima volta funziona senza internet', { skip: motore !== 'chromium' }, async () => {
  await apri();
  await p.evaluate(() => navigator.serviceWorker.ready);
  await ctx.setOffline(true);
  await p.reload();
  await p.getByRole('link', { name: 'Unisci' }).click();
  await scegli(p.getByRole('button', { name: /Scegli PDF e foto/ }), [await pdf('uno', 1), await pdf('due', 1)]);
  await tasto('Unisci').click();
  assert.deepEqual(testi(await leggi((await salva()).dati)), ['uno 1', 'due 1']);
});
