# Decisioni

Formato: una decisione per sezione, con ID progressivo `Dn`: contesto, decisione, motivazione,
alternative scartate, conseguenze.

## D1 — Repository git locale

- **Contesto**: la cartella del progetto non era un repository git.
- **Decisione**: `git init -b main`; `upstream/` (clone di sesh) e `target/` sono ignorati.
- **Motivazione**: lavoro autonomo e lungo: serve poter tornare indietro e isolare gli agenti
  in worktree. Nessun remote: i commit restano locali.
- **Alternative scartate**: submodule per sesh (inutile: sesh è solo un riferimento in lettura).

## D2 — Budget agenti

- **Contesto**: l'utente ha fissato un massimo di 20 agenti.
- **Decisione**: interpreto il limite come **totale** sull'intero progetto (lettura più
  prudente). Il contatore è in [RIPRESA.md](../RIPRESA.md).
- **Conseguenze**: workflow piccoli e mirati; le parti molto accoppiate (macchina a stati del
  picker, API `pipe`) le scrive l'orchestratore.

## D3 — Lingua della documentazione

- **Decisione**: memorie, PLAN, RIPRESA e README in italiano, come le richieste dell'utente.
  Identificatori e nomi tecnici restano in inglese.

## D4 — zellij-mcp-server non usato

- **Contesto**: l'utente ha proposto https://github.com/GitJuhb/zellij-mcp-server.
- **Decisione**: non lo installo.
- **Motivazione**: è un wrapper TypeScript della CLI `zellij`, che uso già direttamente con le
  funzioni della 0.45.1 (`dump-screen --pane-id`, `send-keys`, `subscribe`); ultimo push
  2025-08-17 (prima della 0.45); nessuna licenza; richiede config MCP e riavvio della sessione.
  Non risolve il limite reale dei test: serve un client collegato alla sessione (`tmux`).
- **Rivedi se**: la CLI diretta non basta a leggere lo schermo dei pannelli plugin.

## D5 — Setup del crate

- **Decisione**: crate binario `zesh` (edition 2024), `zellij-tile = "=0.45.1"` (stessa versione
  di Zellij installato). Nessun target di default in `.cargo/config.toml`: `cargo test` gira in
  nativo; la build del plugin usa l'alias `cargo wasm` (`build --release --target wasm32-wasip1`).
- **Dipendenze**: `serde` + `toml` (sesh.toml), `fuzzy-matcher` 0.3.7 senza default features
  (la stessa scelta del session-manager di Zellij), `unicode-width` (troncamento delle righe).
- **Alternative scartate**: `[build] target = "wasm32-wasip1"` come nell'esempio ufficiale:
  obbliga a passare il target host a ogni `cargo test`.
- **Profilo release**: `lto`, `strip`, `codegen-units = 1`, come Zellij.

## D6 — Harness per i test dal vivo

- **Decisione**: `scripts/zt.sh` avvia zellij dentro un server tmux dedicato (`tmux -L zesh-test`)
  con ambiente isolato: `ZELLIJ_SOCKET_DIR`, `XDG_CACHE_HOME` (permessi, resurrezione),
  `ZELLIJ_CONFIG_DIR` (config minima) e `TMPDIR` (log) sotto `~/.claude/tmp/zt`.
- **Motivazione**: un client reale serve per provare `switch_session`; tmux legge lo schermo
  (`capture-pane`) e invia tasti (`send-keys`). L'isolamento impedisce di vedere o toccare le
  sessioni dell'utente.
- **Vincolo**: base path corta, perché il path di un socket Unix ha al massimo 108 byte
  (`zellij-utils/src/consts.rs:329`); la scratchpad della sessione è troppo lunga.
- **Alternative scartate**: zellij-mcp-server (D4); sessioni in background (nessun client);
  pexpect+pyte (emulazione parziale del terminale).

## D7 — Creazione di una nuova sessione: layout KDL generato

- **Decisione**: le sessioni nuove nascono con
  `switch_session_with_layout(Some(nome), LayoutInfo::Stringified(kdl), cwd)`. Il KDL contiene
  le tab (window di sesh) e lo startup command come
  `pane command="$SHELL" { args "-ic" "<cmd>; exec $SHELL" }`.
- **Prove**: esperimento E2 (test.md): sessione creata, client spostato, cwd applicata, tab
  `main` e `second` create, startup command eseguito, shell interattiva dopo il comando.
- **Alternative scartate**: `switch_session_with_cwd` + comandi digitati dopo (nessuna API per
  scrivere in un'altra sessione); CLI `attach --create-background` + `write-chars` (P5).
- **Chiusi con E6**: (1) `default_tab_template` con `zellij:tab-bar` e `zellij:status-bar`
  nel KDL generato dà una sessione con le barre (E6c); (2) la cwd assoluta va scritta nel KDL
  (`layout { cwd "…" … }`): non passa da `translate_plugin_path` e vince sulla cwd dell'API
  (E6a, E6b); (3) ordine: prima `switch_session_with_layout`, poi `close_self()`: il cambio
  avviene e il pannello del plugin si chiude nella sessione di partenza (E6c).
- **Aperto per la Fase 2**: shell senza `-i -c` (nushell); template delle barre configurabile
  (default, compact, file dell'utente).
- **Corollario**: chiamare `close_self()` prima di cambiare sessione. In E5 la sessione
  resuscitata conteneva il pannello floating del plugin aperto al momento del kill.

## D8 — Storico delle sessioni (per `last`) in `/cache`

- **Fatti** (sorgente v0.45.1): il WASI monta sempre `/host`, `/data`, `/cache`, `/tmp`, senza
  permessi (`zellij-server/src/plugins/plugin_loader.rs:420-447`).
  `/data` = `~/.cache/zellij/<uuid sessione>/<url plugin>/<plugin_id>-<client_id>`: una sola
  istanza e una sola sessione, rimossa allo scaricamento del plugin
  (`wasm_bridge.rs:125-129`, `wasm_bridge.rs:546`); la doc dice "condivisa", il codice no.
  `/cache` = `~/.cache/zellij/<url plugin>/plugin_cache`: persistente, comune a tutte le
  sessioni e istanze con lo stesso URL, mai rimossa (`wasm_bridge.rs:130-134`).
- **Decisione**: lo storico delle sessioni visitate sta in `/cache/history` (lettura e scrittura
  con `std::fs`, nessun permesso aggiuntivo).
- **Limite**: lo storico è legato all'URL del plugin: due URL diversi (path diverso, alias)
  hanno storici separati. `last` vede solo i cambi di sessione fatti con zesh.
