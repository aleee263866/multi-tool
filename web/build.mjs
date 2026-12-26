// Prepara la web app in dist/: file piccoli, icone di ogni colore e l'elenco di ciò che serve senza internet.
import { build } from 'esbuild';
import { Resvg } from '@resvg/resvg-js';
import { createHash } from 'node:crypto';
import { cp, mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { COLORI } from './src/tema.js';
import { coltellino } from './src/logo.js';

const qui = import.meta.dirname, out = join(qui, 'dist'), mod = join(qui, 'node_modules');
await rm(out, { recursive: true, force: true });
await mkdir(join(out, 'icone'), { recursive: true });

const base = { bundle: true, minify: true, target: ['safari16.4', 'chrome111', 'firefox115'], legalComments: 'none', loader: { '.svg': 'text' } };
await build({ ...base, entryPoints: [join(qui, 'src/app.js')], outdir: out, format: 'esm', splitting: true, chunkNames: 'parti/[name]-[hash]' });
await build({ ...base, entryPoints: [join(qui, 'src/avvio.js')], outdir: out, format: 'iife' });
await build({ ...base, entryPoints: [join(qui, 'src/stile.css')], outdir: out });
await cp(join(qui, 'src/index.html'), join(out, 'index.html'));

// Lettura dei PDF
await mkdir(join(out, 'pdf'));
await cp(join(mod, 'pdfjs-dist/legacy/build/pdf.worker.min.mjs'), join(out, 'pdf/worker.js'));
for (const d of ['cmaps', 'standard_fonts', 'wasm', 'iccs']) await cp(join(mod, 'pdfjs-dist', d), join(out, 'pdf', d), { recursive: true });

// Testo dalle foto: motore per telefoni recenti e meno recenti, italiano e inglese
await mkdir(join(out, 'testo'));
await cp(join(mod, 'tesseract.js/dist/worker.min.js'), join(out, 'testo/worker.js'));
for (const v of ['', '-simd', '-relaxedsimd']) await cp(join(mod, `tesseract.js-core/tesseract-core${v}-lstm.wasm.js`), join(out, `testo/tesseract-core${v}-lstm.wasm.js`));
for (const l of ['ita', 'eng']) await cp(join(mod, `@tesseract.js-data/${l}/4.0.0_best_int/${l}.traineddata.gz`), join(out, `testo/${l}.traineddata.gz`));

// Una icona per colore: chi aggiunge l'app alla schermata Home trova quella del colore scelto
const quadrata = (c) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="#1c1b1e"/><g transform="translate(9.5 9.5) scale(.7)">${coltellino(c)}</g></svg>`;
const png = (svg, w) => new Resvg(svg, { fitTo: { mode: 'width', value: w } }).render().asPng();
for (const [nome, c] of COLORI) await writeFile(join(out, `icone/${nome.toLowerCase()}.png`), png(quadrata(c), 180));
for (const w of [192, 512]) await writeFile(join(out, `icone/app-${w}.png`), png(quadrata(COLORI[1][1]), w));
await writeFile(join(out, 'app.webmanifest'), JSON.stringify({
  name: 'Multi-Tool', short_name: 'Multi-Tool', description: 'PDF, foto, testo e codici QR, tutto sul telefono', lang: 'it',
  start_url: './', scope: './', display: 'standalone', background_color: '#1c1b1e', theme_color: '#1c1b1e',
  icons: [192, 512].flatMap((w) => ['any', 'maskable'].map((purpose) => ({ src: `icone/app-${w}.png`, sizes: `${w}x${w}`, type: 'image/png', purpose }))),
}));
await cp(join(qui, 'LICENZE.txt'), join(out, 'LICENZE.txt'));

// Senza internet: l'app e i PDF si scaricano subito, il motore del testo (pesante) al primo uso
const tutti = (await readdir(out, { recursive: true, withFileTypes: true })).filter((f) => f.isFile()).map((f) => join(f.parentPath, f.name).slice(out.length + 1).replaceAll('\\', '/')).sort();
const subito = tutti.filter((f) => !/^(testo\/|pdf\/(cmaps|standard_fonts|wasm|iccs)\/|LICENZE)/.test(f));
const firma = async (v) => { const h = createHash('sha256'); for (const f of v) h.update(f).update(await readFile(join(out, f))); return h.digest('hex').slice(0, 12); };
const sw = (await readFile(join(qui, 'src/sw.js'), 'utf8'))
  .replace('__APP__', await firma(tutti.filter((f) => !f.startsWith('testo/'))))
  .replace('__TESTO__', await firma(tutti.filter((f) => f.startsWith('testo/'))))
  .replace('__FILE__', JSON.stringify(['./', ...subito.filter((f) => f !== 'index.html')]));
await writeFile(join(out, 'sw.js'), sw);
console.log(`dist pronta: ${tutti.length} file, ${subito.length} subito`);
