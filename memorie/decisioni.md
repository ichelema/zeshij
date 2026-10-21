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
