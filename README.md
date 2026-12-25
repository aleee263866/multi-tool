# Multi-Tool

Un coltellino svizzero per Windows: un solo file, niente installazione, circa 8 MB di memoria quando sta in disparte.

**[Scarica l'ultima versione](https://github.com/aleee263866/multi-tool/releases/latest/download/Multi-Tool.zip)**

## Cosa fa

- Scarica video e audio da YouTube, anche solo un pezzo
- Converte, comprime e taglia video, audio e immagini
- Unisce, divide, alleggerisce e protegge i PDF
- Legge il testo dallo schermo e dalle foto
- Passa file e testi tra PC e telefono con un QR
- Prende i colori dallo schermo, crea e legge codici QR
- Tiene una finestra sempre in primo piano
- Trova chi blocca un file e mostra cosa occupa il disco

Trascina un file sulla finestra e vedi subito cosa ci puoi fare. I dettagli sono in [LEGGIMI.txt](LEGGIMI.txt).

## Com'è fatto

Rust e API di Windows, senza framework grafici: l'interfaccia è disegnata a mano in `src/ui.rs` e `src/paint.rs`.
Per compilarlo serve [Rust](https://rustup.rs) su Windows: `cargo build --release`.

Ogni modifica viene compilata e provata da GitHub su un Windows vero. Una versione nuova esce quando si carica
un'etichetta come `v1.4.0`, uguale al numero in `Cargo.toml`; le novità mostrate nel programma vengono da `NOVITA.txt`.
