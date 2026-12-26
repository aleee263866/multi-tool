# Multi-Tool

Un coltellino svizzero per Windows: si installa con un clic e usa circa 2 MB di memoria quando sta in disparte.

**[Scarica e installa](https://github.com/aleee263866/multi-tool/releases/latest/download/Multi-Tool-Installa.exe)** oppure usa la [versione portable](https://github.com/aleee263866/multi-tool/releases/latest/download/Multi-Tool.zip), senza installare niente.

## Cosa fa

- Scarica video e audio da YouTube, anche solo un pezzo
- Trascrive i video di YouTube: testo da copiare o salvare, dai sottotitoli
- Converte, comprime e taglia video, audio e immagini
- Unisce, divide, alleggerisce e protegge i PDF
- Legge il testo dallo schermo e dalle foto
- Passa file e testi tra PC e telefono con un QR
- Prende i colori dallo schermo, crea e legge codici QR
- Tiene una finestra sempre in primo piano
- Trova chi blocca un file e mostra cosa occupa il disco

Trascina un file sulla finestra e vedi subito cosa ci puoi fare. I dettagli sono in [LEGGIMI.txt](LEGGIMI.txt).

## Sul telefono

In `web/` c'è la versione per telefono: una pagina web da aggiungere alla schermata Home, con PDF, testo dalle foto, immagini e codici QR.
I file si lavorano sul telefono e non passano da nessun server. Dopo la prima apertura funziona anche senza internet.

Per vederla sul computer servono Node 22 e poi `cd web`, `npm ci`, `npm run vedi`. Le prove sono `npm run prova`.
A ogni modifica su `main` GitHub la prova con i motori di Safari e Chrome e la pubblica da solo (`.github/workflows/web.yml`).

## Com'è fatto

Rust e API di Windows, senza framework grafici: l'interfaccia è disegnata a mano in `src/ui.rs` e `src/paint.rs`.
L'installer è lo stesso exe con un altro nome (`src/setup.rs`).
Per compilarlo serve [Rust](https://rustup.rs) su Windows: `cargo build --release`.

Per pubblicare una versione: si aggiorna il numero in `Cargo.toml` e si scrivono le novità in `NOVITA.txt`, poi su GitHub
**Actions > Release > Run workflow**. GitHub compila, prova e pubblica da solo.
