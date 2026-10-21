# PLAN — zesh: sesh come plugin Zellij

> Versione preliminare (Fase 0). La Fase 2 completa questo piano con l'architettura e i task
> dettagliati, usando le reference prodotte in Fase 1.

## Obiettivo

Portare [sesh](https://github.com/joshmedeski/sesh) (session manager per tmux, in Go) su Zellij,
come **plugin WebAssembly in Rust** (`zellij-tile` 0.45.1). Il plugin offre lo stesso flusso di
sesh dentro Zellij: un picker con sessioni attive, sessioni configurate e directory di zoxide,
più connessione, creazione e cambio di sessione.

## Vincoli

- Zellij 0.45.1 installato; Rust 1.99.1 dal pacchetto Arch; target `wasm32-wasip1`.
- Massimo 20 agenti in totale (contatore in [RIPRESA.md](RIPRESA.md)).
- Test dal vivo senza toccare la config Zellij dell'utente: config dir e sessioni di test
  separate (prefisso `zesh-test-`).
- `upstream/sesh` è solo un riferimento: nessun codice Go eseguito.

## Fasi

### Fase 0 — Setup
- [x] F0.1 Controllo ambiente e strumenti
- [x] F0.2 Clone di sesh in `upstream/sesh`
- [x] F0.3 Repository git locale
- [x] F0.4 Sistema di memorie, RIPRESA.md, PLAN.md

### Fase 1 — Analisi (workflow, 4 agenti)
- [ ] F1.1 Inventario sesh: liste, sorgenti, config, nomi, ordinamento, picker, preview
- [ ] F1.2 Inventario sesh: connect, startup, finestre, last, clone, mkdir, root, worktree, layer tmux
- [ ] F1.3 Mappa API Zellij 0.45.1 (firme verificate con `cargo check` nativo)
- [ ] F1.4 Prior art: plugin e tool esistenti per sessioni Zellij

### Fase 2 — Architettura e piano dettagliato
- [ ] F2.1 Architettura (`memorie/reference/architettura.md`) e perimetro MVP / estensioni
- [ ] F2.2 Critica avversaria del piano (1 agente) e correzioni

### Fase 3 — Implementazione MVP
- [ ] Task da definire in Fase 2

### Fase 4 — Build WASM e test dal vivo
- [ ] Bloccata da P1 finché `rust-wasm` non è installato

### Fase 5 — Funzioni estese
- [ ] Task da definire in Fase 2

### Fase 6 — Review avversaria e fix
- [ ] Task da definire in Fase 2

### Fase 7 — Documentazione e chiusura
- [ ] README.md
- [ ] Memorie e RIPRESA.md aggiornate
- [ ] Report dettagliato finale all'utente
