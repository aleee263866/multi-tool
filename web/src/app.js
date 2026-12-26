// Home, impostazioni e passaggio da una schermata all'altra.
import { icona } from './icone.js';
import { coltellino } from './logo.js';
import { avviso, bottone, h, interruttore, scelta, tasto } from './parti.js';
import { peso, quanti, scegli } from './file.js';
import { elenco, porta, prendi, testata } from './schermate.js';
import { STRUMENTI, adatti } from './strumenti.js';
import { COLORI, aspetto, cambiaAspetto, segui } from './tema.js';

const app = document.getElementById('app');
const logo = (n) => { const t = document.createElement('template'); t.innerHTML = `<svg viewBox="4 2 58 58" width="${n}" height="${n}" aria-hidden="true">${coltellino('var(--acc)')}</svg>`; return t.content.firstChild; };
const daHome = () => navigator.standalone || matchMedia('(display-mode: standalone)').matches;
const iphone = /iPhone|iPad|iPod/.test(navigator.userAgent);
const ricorda = (k, v) => { try { return v === undefined ? localStorage.getItem(k) : localStorage.setItem(k, v); } catch { return null; } };

function home() {
  const gruppi = Map.groupBy ? Map.groupBy(Object.entries(STRUMENTI), ([, s]) => s.gruppo) : Object.entries(STRUMENTI).reduce((m, e) => m.set(e[1].gruppo, [...(m.get(e[1].gruppo) ?? []), e]), new Map());
  return h('main.schermo.home', null,
    h('header.marchio', null, logo(40), h('b', null, 'Multi-Tool'), h('a.tasto', { href: '#/impostazioni', 'aria-label': 'Impostazioni' }, icona('impostazioni', 24))),
    h('h1', { tabindex: -1 }, 'Cosa facciamo?'),
    h('div.riquadro', null, h('b', null, 'Parti da una foto o da un PDF'), h('p', null, 'Ti mostro subito cosa ci puoi fare'),
      bottone('Scegli file', 'cartella', async () => { const f = await scegli('image/*,application/pdf,.pdf', true); if (f.length) porta(f, 'file'); }, { principale: true })),
    invito(),
    [...gruppi].map(([g, v]) => h('section', null, h('h2', null, g), h('nav.griglia', { 'aria-label': g }, v.map(([k, s]) => h('a.mattonella', { href: `#/${k}` }, icona(s.ico, 26), h('span', null, s.nome)))))));
}

/** Come si mette nella schermata Home: su iPhone lo può fare solo chi lo usa. */
function invito() {
  if (!iphone || daHome() || ricorda('multi-tool-invito')) return null;
  const n = h('aside.invito', null, icona('condividi'), h('p', null, h('b', null, 'Mettila nella schermata Home'), h('br'), 'Tocca Condividi, poi "Aggiungi alla schermata Home".'), tasto('Chiudi il suggerimento', 'x', () => { ricorda('multi-tool-invito', '1'); n.remove(); }));
  return n;
}

let ultimi = []; // tornando indietro da uno strumento i file ci sono ancora
function conFile() {
  const nuovi = prendi(), stato = { file: ultimi = nuovi.length ? nuovi : ultimi };
  if (!stato.file.length) { location.replace('#/'); return h('main'); }
  const proposte = h('div.proposte');
  const lista = elenco(stato, { cambia: aggiorna });
  function aggiorna() {
    if (!stato.file.length) return history.back();
    lista.aggiorna();
    const v = adatti(stato.file);
    proposte.replaceChildren(...(v.length ? v.map(([k, s]) => h('button.proposta', { type: 'button', onclick: () => porta(stato.file, k) }, h('span.tondo', null, icona(s.ico)), h('span.testi', null, h('b', null, s.nome), h('small', null, s.dice)), icona('destra', 18)))
      : [h('p.nota', null, 'Con questi file non so ancora fare niente. Vanno bene foto e PDF.')]));
  }
  const m = h('main.schermo', null, testata('Cosa ci facciamo?', `${quanti(stato.file.length, 'file', 'file')}, ${peso(stato.file.reduce((n, f) => n + f.size, 0))}`), h('div.corpo', null, lista, proposte));
  aggiorna();
  return m;
}

function impostazioni() {
  let a = aspetto();
  const nome = h('small'), altro = h('input', { type: 'color', value: a.colore, 'aria-label': 'Scegli un altro colore', oninput: (e) => { a = cambiaAspetto({ colore: e.target.value }); segna(); } });
  const tondi = COLORI.map(([n, c]) => { const b = h('button.colore', { type: 'button', 'aria-label': n, onclick: () => { a = cambiaAspetto({ colore: c }); altro.value = c; segna(); } }, icona('fatto', 20)); b.style.setProperty('--c', c); return b; });
  const tavola = h('label.colore.tavola', null, altro);
  function segna() {
    const i = COLORI.findIndex((c) => c[1] === a.colore);
    tondi.forEach((b, n) => b.setAttribute('aria-pressed', n === i));
    tavola.dataset.scelto = i < 0 ? 'si' : 'no';
    nome.textContent = i < 0 ? a.colore.toUpperCase() : COLORI[i][0];
  }
  segna();
  return h('main.schermo', null, testata('Impostazioni'), h('div.corpo', null,
    h('h2', null, 'Aspetto'),
    h('div.scheda', null,
      scelta('Tema', [['auto', 'Auto'], ['chiaro', 'Chiaro'], ['scuro', 'Scuro']], a.tema, (v) => { a = cambiaAspetto({ tema: v }); }),
      h('div.blocco', null, h('div.testi', null, h('b', null, 'Colore'), nome), h('div.colori', { role: 'group', 'aria-label': 'Colore' }, tondi, tavola)),
      interruttore('Sfondo colorato', 'Il colore scelto tinge tutta l\'app', a.tinto, (v) => { a = cambiaAspetto({ tinto: v }); })),
    h('h2', null, 'Schermata Home'),
    h('div.scheda', null, h('p', null, daHome() ? 'Multi-Tool è già nella schermata Home.' : 'In Safari tocca Condividi, poi "Aggiungi alla schermata Home". L\'icona prende il colore che hai scelto.')),
    h('h2', null, 'I tuoi file'),
    h('div.scheda', null, h('p', null, 'Foto e PDF restano sul telefono: il lavoro lo fa lui, e questa pagina non può mandarli da nessuna parte. Dopo la prima volta funziona anche senza internet.')),
    h('p.nota', null, h('a', { href: 'LICENZE.txt', target: '_blank' }, 'Licenze dei componenti usati'))));
}

let profondo = 0, prima;
function mostra() {
  const k = location.hash.replace(/^#\/?/, ''), nuova = !history.state;
  if (nuova) history.replaceState({ dentro: k !== '' && profondo > 0, n: profondo }, '');
  const n = history.state.n ?? 0, verso = n >= (prima ?? 0) ? 'avanti' : 'indietro';
  prima = n; profondo = n + 1;
  app.firstChild?.chiudi?.();
  const s = k === '' ? home() : k === 'file' ? conFile() : k === 'impostazioni' ? impostazioni() : Object.hasOwn(STRUMENTI, k) ? STRUMENTI[k].apri() : home();
  s.dataset.verso = app.firstChild ? verso : 'fermo';
  const dentro = !!app.firstChild;
  app.replaceChildren(s);
  document.title = k === '' ? 'Multi-Tool' : `${s.querySelector('h1')?.textContent ?? ''} - Multi-Tool`;
  if (dentro) { scrollTo(0, 0); s.querySelector('h1')?.focus({ preventScroll: true }); }
}
addEventListener('hashchange', mostra);
mostra();
segui();
if ('serviceWorker' in navigator) navigator.serviceWorker.register('sw.js').catch(() => {});
addEventListener('unhandledrejection', (e) => { console.error(e.reason); avviso('Qualcosa è andato storto. Riprova.', true); });
