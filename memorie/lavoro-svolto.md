# Lavoro svolto — diario cronologico

Formato: una sezione per blocco di lavoro, la più recente in fondo.

## 2026-10-21 — Sessione 1: setup

- Controllato l'ambiente: Rust 1.99.1 (pacchetto Arch `rust`, senza rustup), zellij 0.45.1,
  git, gh, go 1.27.3, zoxide 0.10.0, fzf, bun, mise, python 3.13 (mise), kitty senza display.
- Mancano: target `wasm32-wasip1` (pacchetto `rust-wasm`), `tmux`. `sudo` chiede la password:
  chiesto all'utente di installare `rust-wasm` e `tmux`.
- Clonato sesh in `upstream/sesh` (v2.33.0-6-g6ba3b30, commit 6ba3b30 del 2026-10-20).
- Inizializzato il repository git locale (branch `main`), con `upstream/` e `target/` ignorati.
- Creato il sistema di memorie (`memorie/`), `RIPRESA.md` e la prima versione di `PLAN.md`.
- Fermato dall'utente il primo lancio del workflow di analisi; su sua scelta rilanciato identico
  (run `wf_00216d46-253`, 4 agenti deep-reasoner), con l'aggiunta della skill `zellij` nei prompt.
- Valutato zellij-mcp-server: non usato (decisioni.md D4).
- Clonato il sorgente Zellij v0.45.1 nella scratchpad (commit efd8fd5) per gli agenti.
- Creato lo scheletro del crate `zesh`: `zellij-tile =0.45.1`, `serde`, `toml 1.1`,
  `fuzzy-matcher 0.3.7`, `unicode-width 0.2`; alias `cargo wasm`; compila in nativo.
- Letti in prima persona i file centrali di sesh: `connector/*` (catena di strategie),
  `namer/*` (sostituzioni → git → directory, poi `.`/`:`/spazi → `_`), `startup/*`
  (finestre prima, poi startup command: config → wildcard → default).
- L'utente ha installato `rust-wasm` e `tmux`: build WASM ok, harness `scripts/zt.sh` provato.
- Plugin sonda usa e getta (scratchpad `probe/`) ed esperimenti E1–E5 con client reale:
  scelta la creazione di sessione via layout KDL generato (D7); trovati P4–P9.
- Incidente: la sonda ha stampato l'intero ambiente (con una chiave API) nei log; rimozione dei
  log in coda per l'approvazione dell'utente; sonda corretta (P7).
