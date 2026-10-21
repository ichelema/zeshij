# Problemi incontrati

Formato: un problema per sezione, con ID progressivo `Pn`. Stato: `APERTO`, `RISOLTO`,
`AGGIRATO` (workaround attivo).

## P1 — Target `wasm32-wasip1` assente (RISOLTO)

- **Sintomo**: `rustc --print sysroot` = `/usr`; in `/usr/lib/rustlib/` c'è solo
  `x86_64-unknown-linux-gnu`. Senza target WASI il plugin non compila in `.wasm`.
- **Causa**: Rust è installato dal pacchetto Arch `rust`, non da rustup. I target WebAssembly
  sono nel pacchetto separato `rust-wasm` (extra, versione 1:1.99.1-1, uguale a `rustc`).
- **Soluzione**: l'utente esegue `sudo pacman -S rust-wasm` (sudo chiede la password).
- **Esito**: l'utente ha installato `rust-wasm` il 2026-10-21; `cargo wasm` produce `zesh.wasm`.
- **Impatto**: bloccava solo la build WASM. `cargo test` nativo funziona: da zellij-tile 0.45.0
  le funzioni host sono stub no-op sui target nativi.

## P2 — Nessun terminale headless per i test dal vivo (RISOLTO)

- **Sintomo**: non c'è `DISPLAY` né `WAYLAND_DISPLAY`; kitty è installato ma non può aprire
  finestre; `tmux` manca.
- **Causa**: la sessione gira senza ambiente grafico.
- **Esito**: l'utente ha installato tmux 3.8; harness `scripts/zt.sh` (decisioni.md D6).
- **Soluzione prevista**: `tmux` come terminale headless (chiesto all'utente). Alternativa:
  harness Python con `pexpect` + `pyte` (python 3.13 da mise). Le sessioni zellij in background
  (`zellij attach --create-background`) non hanno client: non bastano per testare
  `switch_session`.

## P3 — `dump-screen` vuoto sui pannelli plugin (AGGIRATO)

- **Sintomo**: `zellij action dump-screen --pane-id plugin_3` restituisce uno schermo vuoto,
  mentre il pannello mostra il testo del plugin.
- **Causa**: (da verificare nel sorgente) `dump-screen` legge la griglia dei pannelli terminale;
  i pannelli plugin non la espongono allo stesso modo.
- **Workaround**: leggere lo schermo con `tmux capture-pane` (`scripts/zt.sh screen`).
- **Nota**: `scripts/zt.sh wait` deve cercare un testo del contenuto, non del titolo del
  pannello: il titolo contiene il path del .wasm (quindi anche "zesh").

## P4 — La cwd passata alle API viene tradotta nella sandbox (AGGIRATO)

- **Sintomo**: esperimento E3, `switch_session_with_cwd(Some("zesh-test-p3"), Some("/tmp"))`:
  la shell parte in `~/.claude/tmp/zt/tmp/zellij-1001` invece che in `/tmp`.
- **Causa**: `translate_plugin_path` (`zellij-server/src/plugins/zellij_exports.rs:142`) traduce
  i path che iniziano con `/host`, `/data`, `/cache`, `/tmp` e i path relativi nelle cartelle
  della sandbox del plugin; gli altri path assoluti passano invariati. Se `cwd` è `None`, il
  server usa la cwd del plugin (`zellij_exports.rs:2980`).
- **Rischio**: progetti reali sotto `/data/…`, `/tmp/…`, `/host/…`, `/cache/…` finirebbero nella
  cartella sbagliata.
- **Workaround verificato (E6a, E6b)**: mettere la cwd assoluta dentro il layout KDL generato
  (`layout { cwd "…" … }`): il KDL non passa da `translate_plugin_path`. In E2 la tab con
  `cwd="/tmp"` nel KDL è partita davvero in `/tmp`. E6a: `layout { cwd "/tmp" pane }` con cwd API
  `None` → shell in `/tmp` reale. E6b: stessa cosa con cwd API diversa → vince la cwd del KDL.

## P5 — CLI zellij da `run_command`: cwd ignorata e `write-chars` senza effetto (AGGIRATO)

- **Sintomo**: esperimento E4: `zellij attach --create-background NOME options --default-cwd P`
  crea la sessione ma la shell parte nella cartella temporanea del server; poi
  `zellij -s NOME action write-chars "…"` (sessione senza client) non scrive niente.
- **Workaround**: non usare la CLI per creare sessioni; usare
  `switch_session_with_layout` con layout generato (decisioni.md D7).

## P6 — `zellij pipe` dalla CLI non termina (RISOLTO: era lo stdin)

- **Sintomo**: `zellij -s S pipe --plugin file:… --name N -- payload` restava bloccato (rc 124
  dopo `timeout 15`), anche se il plugin riceveva il messaggio e chiamava
  `unblock_cli_pipe_input(id)` con l'id di `PipeSource::Cli(id)` (uso corretto).
- **Causa** (`zellij-client/src/cli_client.rs:136-176`): se lo stdin NON è un terminale, dopo
  l'unblock la CLI legge altre righe dallo stdin; lo stdin dell'ambiente agente è una pipe che
  resta aperta, quindi `read_line` aspetta per sempre. Con uno stdin terminale la CLI esce
  subito dopo l'unblock (`process::exit(0)`).
- **Soluzione**: negli script usare `zellij pipe … -- payload < /dev/null`: a EOF la CLI manda
  un ultimo messaggio con `payload = None` ed esce.
- **Regola per zesh**: `pipe()` ignora i messaggi CLI con `payload` `None` (ma li sblocca), e
  chiama sempre `unblock_cli_pipe_input` dopo aver gestito un messaggio CLI.

## P7 — Il modulo WASI riceve tutto l'ambiente del server, segreti compresi (MITIGATO)

- **Causa radice**: `WasiCtxBuilder::inherit_env()` in `plugin_loader.rs:446`.
- **Fatto**: `std::env::vars()` dentro il plugin restituisce tutte le variabili del server
  Zellij (`HOME`, `SHELL`, `XDG_*`, `ZELLIJ_SESSION_NAME`, … e anche chiavi API).
- **Incidente**: la sonda ha stampato l'intero ambiente nel pannello e nel log: una chiave API
  dell'utente è finita in log locali e nell'output della sessione. La rimozione dei log è in
  coda per l'approvazione dell'utente (guardia "Blast Radius"); la sonda ora stampa solo
  `HOME`, `SHELL`, `ZELLIJ_SESSION_NAME`, `XDG_CONFIG_HOME`. Consigliato all'utente di ruotare
  la chiave.
- **Regola per zesh**: mai registrare o mostrare l'ambiente; leggere solo le variabili che
  servono (`HOME`, `XDG_CONFIG_HOME`, `SHELL`).

## P8 — Se il render supera le righe del pannello, il contenuto scorre (REGOLA)

- **Sintomo**: la sonda stampava una riga lunghissima: il pannello ha fatto scorrere l'output
  e la prima riga (`PROBE READY`) è sparita.
- **Regola per zesh**: `render(rows, cols)` non stampa mai più di `rows` righe e tronca ogni
  riga a `cols` colonne (larghezza Unicode).

## P9 — Nomi di sessione con `/` scartati in silenzio (REGOLA)

- **Fatto**: `switch_session` con un nome che contiene `/` registra solo
  `log::error!("Session names cannot contain '/'")` e non cambia sessione
  (`zellij_exports.rs:2971`).
- **Conseguenza**: i nomi in stile sesh (`repo/subdir`, `dir_length > 1`) vanno convertiti
  prima di creare o cercare una sessione Zellij.
