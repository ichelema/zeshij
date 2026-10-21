# RIPRESA — punto di ripresa della sessione

> Leggi questo file per primo se la sessione si è interrotta o se il contesto è stato
> compattato. Aggiornalo a ogni cambio di fase e prima di ogni operazione lunga.

## Stato attuale

- **Fase corrente**: Fase 1 — Analisi (workflow in corso).
- **Ultimo passo completato**: Fase 0 (setup, memorie, clone di sesh, git init).
- **Prossimo passo**: leggere le 4 reference prodotte dal workflow, controllarle a campione,
  poi Fase 2 (architettura e piano dettagliato).
- **Bloccanti**: nessuno. `rust-wasm` e `tmux` installati dall'utente; harness dal vivo
  `scripts/zt.sh` provato (smoke test PASS).

### Workflow in corso
- Run `wf_00216d46-253` (zesh-analisi), avviato il 2026-10-21. Script:
  `~/.claude/projects/-mnt-data-Sviluppo-Progetti-zesh/e4aea111-5120-4200-bb89-a239c0581373/workflows/scripts/zesh-analisi-wf_00216d46-253.js`
- Se la sessione cade prima della fine: controlla quali file esistono in `memorie/reference/`;
  rilancia con `Workflow({scriptPath, resumeFromRunId: "wf_00216d46-253"})` (solo nella stessa
  sessione) oppure rilancia solo gli agenti mancanti (contano nel budget).
- Sorgente Zellij v0.45.1 (sola lettura) nella scratchpad della sessione:
  `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/e4aea111-5120-4200-bb89-a239c0581373/scratchpad/src/zellij`
  (in una nuova sessione la scratchpad cambia: riclona con
  `git clone --depth 1 --branch v0.45.1 https://github.com/zellij-org/zellij`).

## Budget agenti

Limite dell'utente: **20 agenti in totale**. Usati: **4**.

| # | Fase | Agente | Scopo | Esito |
| --- | --- | --- | --- | --- |
| 1 | F1 | sesh-liste-ui (deep-reasoner) | Inventario liste, config, nomi, picker, preview → `reference/sesh-liste-ui.md` | in corso |
| 2 | F1 | sesh-connect (deep-reasoner) | Inventario connect, startup, last, clone, layer tmux → `reference/sesh-connect.md` | in corso |
| 3 | F1 | zellij-api (deep-reasoner) | Mappa API Zellij 0.45.1 + esperimenti CLI → `reference/zellij-api.md` | in corso |
| 4 | F1 | prior-art (deep-reasoner) | Progetti simili + harness test → `reference/prior-art.md` | in corso |

Nota: un primo lancio dello stesso workflow è stato fermato dall'utente prima di partire
(nessun agente avviato, non conta nel budget).

## Come riprendere

1. Leggi questo file fino in fondo.
2. Leggi [PLAN.md](PLAN.md): le checkbox mostrano cosa è fatto.
3. Leggi [memorie/INDEX.md](memorie/INDEX.md), poi `problemi.md` e `decisioni.md`.
4. Controlla lo stato reale:
   - `git -C /mnt/data/Sviluppo/Progetti/zesh log --oneline | head`
   - `ls /usr/lib/rustlib/` (serve `wasm32-wasip1` per la build)
   - `cargo test` nella radice del progetto, quando il crate esiste
5. Riprendi dal "Prossimo passo" qui sopra.

## Richieste dell'utente (fonte di verità)

1. Scaricare sesh in locale e pianificare lo stesso progetto come plugin Zellij al posto di tmux.
2. Sistema di memorie strutturato nella cartella del progetto: indice + reference per lavoro
   svolto, task eseguiti, test, problemi incontrati.
3. `PLAN.md` con il piano da eseguire; `RIPRESA.md` per riprendere la sessione.
4. Lavoro autonomo, massimo 20 agenti.
5. Alla fine: report dettagliato all'utente e `README.md`.

## Ambiente

- Rust 1.99.1 dal pacchetto Arch `rust` (senza rustup); target `wasm32-wasip1` dal pacchetto
  `rust-wasm` (installato). Build: `cargo wasm` → `target/wasm32-wasip1/release/zesh.wasm`.
  Test unitari: `cargo test` (nativo).
- zellij 0.45.1, tmux 3.8, zoxide 0.10.0, fzf 0.74.5, go 1.27.3, git, gh, bun, mise,
  python 3.13 (mise).
- `sudo` chiede la password: le installazioni di sistema le fa l'utente.
- Nessun display grafico: test dal vivo con `scripts/zt.sh` (zellij in tmux, ambiente isolato
  sotto `~/.claude/tmp/zt`). Lo schermo dei plugin si legge solo con `scripts/zt.sh screen`
  (`dump-screen` è vuoto sui pannelli plugin, problemi.md P3).
- La sessione Zellij `main` dell'utente esiste (EXITED): non toccarla.
