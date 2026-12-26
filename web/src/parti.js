// I pezzi con cui è fatta ogni schermata. Qui non si leggono file e non si sa niente degli strumenti.
import { icona } from './icone.js';

/** h('button.principale', { onclick }, 'Unisci') */
export function h(tipo, dati, ...figli) {
  const [tag, ...classi] = tipo.split('.'), e = document.createElement(tag);
  if (classi.length) e.className = classi.join(' ');
  for (const k in dati) {
    const v = dati[k];
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on') || ['value', 'checked', 'disabled', 'hidden', 'textContent'].includes(k)) e[k] = v;
    else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...figli.flat().filter((f) => f !== null && f !== undefined && f !== false));
  return e;
}

export const bottone = (testo, ico, onclick, dati = {}) => h('button.b' + (dati.principale ? '.principale' : ''), { type: 'button', onclick, disabled: dati.spento }, ico && icona(ico, 20), h('span', null, testo));
export const tasto = (nome, ico, onclick, dati = {}) => h('button.tasto' + (dati.classe ? '.' + dati.classe : ''), { type: 'button', 'aria-label': nome, title: nome, onclick, disabled: dati.spento }, icona(ico, dati.misura ?? 20));

let conta = 0;
/** Scelta tra poche voci, come le linguette del programma: [['jpg', 'JPG'], ...] */
export function scelta(nome, voci, valore, cambia) {
  const g = 'scelta' + ++conta;
  return h('fieldset.scelta', null, h('legend', null, nome), h('div.voci', null, voci.map(([v, t]) => h('label', null,
    h('input', { type: 'radio', name: g, value: v, checked: v === valore, onchange: () => cambia(v) }), h('span', null, t)))));
}

export function campo(nome, dati, sotto) {
  const id = 'campo' + ++conta, { area, ...resto } = dati;
  const i = h(area ? 'textarea' : 'input', { id, 'aria-describedby': sotto && id + 's', autocomplete: 'off', autocapitalize: 'off', spellcheck: 'false', ...resto });
  return { input: i, nodo: h('div.campo', null, h('label', { for: id }, nome), i, sotto && h('p.nota', { id: id + 's' }, sotto)) };
}

export function interruttore(nome, sotto, acceso, cambia) {
  return h('label.riga.interruttore', null, h('span.testi', null, h('b', null, nome), h('small', null, sotto)),
    h('input', { type: 'checkbox', role: 'switch', checked: acceso, onchange: (e) => cambia(e.target.checked) }));
}

let spegni;
/** Un messaggio breve in basso, letto anche da VoiceOver. */
export function avviso(testo, male) {
  const a = document.getElementById('avviso');
  a.textContent = testo;
  a.dataset.male = male ? 'si' : 'no';
  a.dataset.su = 'si';
  clearTimeout(spegni);
  spegni = setTimeout(() => { a.dataset.su = 'no'; }, male ? 5000 : 2400);
}

/** Barra di avanzamento con Annulla. `lavoro.avanza(0.4, 'Pagina 2 di 5')`; dopo Annulla, avanza interrompe il lavoro. */
export function lavoro(annulla) {
  const barra = h('div.barra', { role: 'progressbar', 'aria-label': 'Avanzamento', 'aria-valuemin': 0, 'aria-valuemax': 100 }, h('i'));
  const t = h('p', { role: 'status' }, 'Un attimo');
  const l = {
    fermo: false,
    nodo: h('div.lavoro', null, t, barra, bottone('Annulla', 'x', () => { l.fermo = true; t.textContent = 'Mi fermo'; annulla?.(); })),
    async avanza(p, testo) {
      if (l.fermo) throw new Annullato();
      barra.firstChild.style.transform = `scaleX(${Math.min(1, Math.max(0.03, p))})`;
      barra.setAttribute('aria-valuenow', Math.round(p * 100));
      if (testo && testo !== t.textContent) t.textContent = testo;
      await new Promise((ok) => setTimeout(ok)); // lascia disegnare lo schermo e sentire il tocco su Annulla
      if (l.fermo) throw new Annullato();
    },
  };
  return l;
}
export class Annullato extends Error {}
/** Un errore scritto per chi usa l'app: si mostra così com'è. */
export class Detto extends Error {}
