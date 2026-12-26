// Icone Lucide (licenza ISC), le stesse del programma per Windows.
import freccia from 'lucide-static/icons/arrow-left.svg';
import su from 'lucide-static/icons/arrow-up.svg';
import giu from 'lucide-static/icons/arrow-down.svg';
import destra from 'lucide-static/icons/arrow-right.svg';
import fatto from 'lucide-static/icons/check.svg';
import copia from 'lucide-static/icons/copy.svg';
import scarica from 'lucide-static/icons/download.svg';
import occhio from 'lucide-static/icons/eye.svg';
import occhioNo from 'lucide-static/icons/eye-off.svg';
import file from 'lucide-static/icons/file.svg';
import pila from 'lucide-static/icons/file-stack.svg';
import cartella from 'lucide-static/icons/folder-open.svg';
import immagine from 'lucide-static/icons/image.svg';
import foto from 'lucide-static/icons/images.svg';
import chiave from 'lucide-static/icons/key-round.svg';
import pagine from 'lucide-static/icons/layout-grid.svg';
import link from 'lucide-static/icons/link.svg';
import piu from 'lucide-static/icons/plus.svg';
import qr from 'lucide-static/icons/qr-code.svg';
import gira from 'lucide-static/icons/rotate-cw.svg';
import testo from 'lucide-static/icons/scan-text.svg';
import forbici from 'lucide-static/icons/scissors.svg';
import impostazioni from 'lucide-static/icons/settings.svg';
import condividi from 'lucide-static/icons/share.svg';
import stringi from 'lucide-static/icons/shrink.svg';
import cestino from 'lucide-static/icons/trash-2.svg';
import attenzione from 'lucide-static/icons/triangle-alert.svg';
import x from 'lucide-static/icons/x.svg';
const TUTTE = { freccia, su, giu, destra, fatto, copia, scarica, occhio, occhioNo, file, pila, cartella, immagine, foto, chiave, pagine, link, piu, qr, gira, testo, forbici, impostazioni, condividi, stringi, cestino, attenzione, x };

export function icona(nome, misura = 22) {
  const t = document.createElement('template');
  t.innerHTML = TUTTE[nome].slice(TUTTE[nome].indexOf('<svg'));
  const s = t.content.firstChild;
  s.setAttribute('width', misura); s.setAttribute('height', misura); s.setAttribute('stroke-width', '1.75'); s.setAttribute('aria-hidden', 'true');
  return s;
}
