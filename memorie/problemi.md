# Problemi incontrati

Formato: un problema per sezione, con ID progressivo `Pn`. Stato: `APERTO`, `RISOLTO`,
`AGGIRATO` (workaround attivo).

## P1 — Target `wasm32-wasip1` assente (APERTO)

- **Sintomo**: `rustc --print sysroot` = `/usr`; in `/usr/lib/rustlib/` c'è solo
  `x86_64-unknown-linux-gnu`. Senza target WASI il plugin non compila in `.wasm`.
- **Causa**: Rust è installato dal pacchetto Arch `rust`, non da rustup. I target WebAssembly
  sono nel pacchetto separato `rust-wasm` (extra, versione 1:1.99.1-1, uguale a `rustc`).
- **Soluzione**: l'utente esegue `sudo pacman -S rust-wasm` (sudo chiede la password).
- **Impatto**: blocca solo la build WASM. `cargo test` nativo funziona: da zellij-tile 0.45.0
  le funzioni host sono stub no-op sui target nativi.

## P2 — Nessun terminale headless per i test dal vivo (APERTO)

- **Sintomo**: non c'è `DISPLAY` né `WAYLAND_DISPLAY`; kitty è installato ma non può aprire
  finestre; `tmux` manca.
- **Causa**: la sessione gira senza ambiente grafico.
- **Soluzione prevista**: `tmux` come terminale headless (chiesto all'utente). Alternativa:
  harness Python con `pexpect` + `pyte` (python 3.13 da mise). Le sessioni zellij in background
  (`zellij attach --create-background`) non hanno client: non bastano per testare
  `switch_session`.
