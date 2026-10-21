# Registro dei task

Stati: `TODO`, `IN CORSO`, `FATTO`, `BLOCCATO`, `SCARTATO`.
Gli ID corrispondono alle voci di [PLAN.md](../PLAN.md).

| ID | Task | Stato | Esito / note | Riferimenti |
| --- | --- | --- | --- | --- |
| F0.1 | Controllo ambiente e strumenti | FATTO | Manca `wasm32-wasip1`: chiesto `rust-wasm` all'utente | problemi.md P1 |
| F0.2 | Clone di sesh in `upstream/sesh` | FATTO | v2.33.0-6-g6ba3b30 | — |
| F0.3 | Repository git locale e `.gitignore` | FATTO | branch `main` | decisioni.md D1 |
| F0.4 | Sistema di memorie, RIPRESA.md, PLAN.md | FATTO | Struttura in `memorie/INDEX.md` | — |
| F0.5 | Scheletro crate `zesh` (Cargo.toml, alias `cargo wasm`, main.rs minimo) | FATTO | compila in nativo, `cargo test` gira | decisioni.md D5 |
| F0.6 | Harness test dal vivo `scripts/zt.sh` (zellij in tmux, ambiente isolato) | FATTO | smoke test PASS | decisioni.md D6 |
| F1.1–F1.4 | Workflow di analisi (4 agenti) | FATTO | 4 reference, lette per intero | `reference/` |
| F1.5 | Esperimenti dal vivo E1–E6 con plugin sonda | FATTO | creazione via KDL provata | test.md, D7, D8 |
| F2.1 | Architettura, decisioni D9–D14, PLAN dettagliato | FATTO | — | `reference/architettura.md` |
| F2.2 | Critica avversaria dell'architettura | IN CORSO | agente 5/20 (deep-reasoner, sola lettura) | RIPRESA.md |
