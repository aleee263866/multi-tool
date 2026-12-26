// Colori e regole di Multi-Tool per Windows (src/ui.rs), portati sul telefono.
export const COLORI = [['Rosso', '#cf2c31'], ['Rosa', '#d73384'], ['Arancio', '#b4530a'], ['Verde', '#1f7a4a'], ['Blu', '#2563c9'], ['Viola', '#7a3fc2']];
// [passaggio, scritte, tenue] sullo scuro, poi sul chiaro
const TINTE = [
  [['#dc3b40', '#ff8583', '#43232a'], ['#b31d23', '#b31d23', '#fbe3e3']],
  [['#e34795', '#ff8fc4', '#472338'], ['#b3226a', '#b3226a', '#fce3ef']],
  [['#c25c0c', '#ffb27a', '#45301f'], ['#96440a', '#96440a', '#fbe9db']],
  [['#268f58', '#6fd39b', '#1e3a2c'], ['#186239', '#186239', '#dff3e7']],
  [['#3574db', '#8ab8ff', '#22304a'], ['#1d52ab', '#1d52ab', '#e2ecfb']],
  [['#8a50d2', '#c4a1f7', '#35264b'], ['#6531a6', '#6531a6', '#efe5fa']],
];
const SCURO = { bg: '#1c1b1e', card: '#272529', hover: '#333036', line: '#3b383f', text: '#f3f1f4', muted: '#aba6b0', err: '#ff8583', ok: '#6ccb94' };
const CHIARO = { bg: '#fcfbfb', card: '#ffffff', hover: '#eae7e9', line: '#dad6d9', text: '#1e1c20', muted: '#67626b', err: '#b31d23', ok: '#1b7a45' };

const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const mix = (a, b, k) => { const x = rgb(a), y = rgb(b); return '#' + x.map((v, i) => Math.round(v + (y[i] - v) * k).toString(16).padStart(2, '0')).join(''); };
const luce = (c) => { const [r, g, b] = rgb(c).map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrasto = (a, b) => { const x = luce(a) + 0.05, y = luce(b) + 0.05; return Math.max(x, y) / Math.min(x, y); };

/** Tutti i colori dell'app da tema, colore scelto e sfondo tinto o no. */
export function tavolozza(scuro, colore, tinto) {
  let b = scuro ? SCURO : CHIARO;
  if (tinto) {
    const k = scuro ? { bg: 0.12, card: 0.17, hover: 0.24, line: 0.3 } : { bg: 0.09, card: 0.025, hover: 0.15, line: 0.24 };
    b = { ...b };
    for (const n in k) b[n] = mix(b[n], colore, k[n]);
  }
  const verso = scuro ? '#ffffff' : '#000000';
  const finche = (c, ok, v = verso) => { for (let n = 0; n <= 32; n++) { const m = mix(c, v, n / 32); if (ok(m)) return m; } return v; };
  // Sullo sfondo tinto anche le scritte grigie devono restare leggibili
  const muted = finche(b.muted, (c) => Math.min(contrasto(c, b.bg), contrasto(c, b.card)) >= 4.5);
  const err = finche(b.err, (c) => Math.min(contrasto(c, b.bg), contrasto(c, b.card)) >= 4.5);
  const inchiostro = (c) => (contrasto(c, '#ffffff') >= 3.4 ? '#ffffff' : '#1e1c20');
  const n = COLORI.findIndex((x) => x[1] === colore);
  if (n >= 0 && !tinto) {
    const [accHover, accText, accSoft] = TINTE[n][scuro ? 0 : 1];
    return { ...b, muted, err, acc: colore, onAcc: inchiostro(colore), accHover, accText, accSoft };
  }
  // Un colore qualsiasi: resta quello scelto, ma i pulsanti devono staccarsi dallo sfondo e le scritte leggersi
  const acc = finche(colore, (c) => Math.min(contrasto(c, b.bg), contrasto(c, b.card)) >= 1.45);
  const l = luce(acc);
  const accHover = mix(acc, l > 0.5 || (!scuro && l > 0.03) ? '#000000' : '#ffffff', 0.12);
  const accSoft = mix(b.card, acc, scuro ? 0.2 : 0.13);
  // Un grigio a metà sembrerebbe una voce spenta: meno c'è colore, più la scritta deve staccare
  const v = rgb(acc).map((x) => x / 255), pallido = Math.max(0, 1 - (Math.max(...v) - Math.min(...v)) * 4);
  const accText = finche(acc, (c) => Math.min(contrasto(c, accSoft), contrasto(c, b.hover)) >= 4.5 + 5 * pallido);
  return { ...b, muted, err, acc, onAcc: inchiostro(acc), accHover, accText, accSoft };
}

const CHIAVE = 'multi-tool-aspetto', BASE = { tema: 'auto', colore: '#d73384', tinto: false };
export function aspetto() {
  try {
    const a = { ...BASE, ...JSON.parse(localStorage.getItem(CHIAVE)) };
    return /^#[0-9a-f]{6}$/.test(a.colore) ? a : { ...BASE };
  } catch { return { ...BASE }; }
}
export function cambiaAspetto(x) {
  const a = { ...aspetto(), ...x };
  try { localStorage.setItem(CHIAVE, JSON.stringify(a)); } catch { /* navigazione privata: vale fino alla chiusura */ }
  applica(a);
  return a;
}
const notte = () => matchMedia('(prefers-color-scheme: dark)');
export function applica(a = aspetto()) {
  const scuro = a.tema === 'scuro' || (a.tema === 'auto' && notte().matches);
  const t = tavolozza(scuro, a.colore, a.tinto), s = document.documentElement.style;
  for (const k in t) s.setProperty('--' + k.replace(/[A-Z]/g, (m) => '-' + m.toLowerCase()), t[k]);
  s.colorScheme = scuro ? 'dark' : 'light';
  document.querySelector('meta[name=theme-color]')?.setAttribute('content', t.bg);
  // L'icona per la schermata Home è un file: tra quelle pronte si prende la più vicina al colore scelto
  const d = (c) => rgb(c).reduce((n, v, i) => n + (v - rgb(a.colore)[i]) ** 2, 0);
  const [nome] = COLORI.reduce((m, c) => (d(c[1]) < d(m[1]) ? c : m));
  document.querySelector('link[rel=apple-touch-icon]')?.setAttribute('href', `icone/${nome.toLowerCase()}.png`);
}
export const segui = () => notte().addEventListener('change', () => applica());
