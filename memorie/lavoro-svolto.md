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

## 2026-10-21 — Sessione 1: analisi e architettura (Fasi 1–2)

- Workflow di analisi completato: 4 reference in `memorie/reference/` (sesh-liste-ui,
  sesh-connect, zellij-api, prior-art), lette per intero dall'orchestratore.
- Esperimento E6 (cwd nel KDL, template delle barre, ordine switch → close_self): PASS (D7).
- Scoperto P6 (`zellij pipe` legge lo stdin non terminale) e D8 (storico in `/cache`).
- Controllato nel sorgente Zellij: una sessione nuova senza layout nella richiesta usa il layout
  di partenza del client (`src/commands.rs:642-855`) → D12; limite del socket 108/104 byte
  (`zellij-client/src/lib.rs:357`) → D10.
- Scritti `memorie/reference/architettura.md`, le decisioni D9–D14 e il `PLAN.md` dettagliato.
- Avviata la critica avversaria dell'architettura (agente 5/20, deep-reasoner, sola lettura).
- Critica dell'architettura ricevuta (16 finding). Controllati nel sorgente F1, F2, F3, F6 e il
  `payload None` della CLI (`cli_client.rs:136-160`): adottati coda della pipe, rifiuto di
  `ctrl+x` sulla corrente, ordine degli effetti, timer attribuiti per durata, `/cache/paths`.
- Scritti `paths.rs`, `config.rs`, `history.rs` e gli scheletri con i contratti dei 5 moduli.
- F3.5: workflow `zesh-implementa` (agenti 6–10, worktree): naming, sources, layout, matcher,
  ui implementati con i loro test, tutti PASS nei rispettivi branch.
- F3.6: merge su `main` (`ad08047`), 205 test PASS. Integrati i dubbi degli agenti:
  `ui::visible` per i nomi mostrati (controlli → `?`), separatore `⏎exec` al posto di `; exec`
  (A3), messaggio distinto quando la sonda del path fallisce, firme reali in architettura.md §4,
  V5 risolto (`$` → `$$`). Tolto `#![allow(dead_code)]`: resta solo su `naming::root_name`
  (pipe `root`, F5).
- F4: build WASM (2,93 MB) e scenari S1–S14 dal vivo con `scripts/zt.sh`, tutti PASS salvo
  S8b (limite P11). Corretti dal vivo: `tab` per la preview (Zellij prende `Ctrl o`, P10),
  messaggio quando il pannello è troppo stretto per la preview, cursore in cima finché l'utente
  non preme un tasto, conferma su una riga nei pannelli piccoli (D18). Trovati nel sorgente di
  Zellij: `caller_cwd` nell'identità del picker (P11), pipe senza client bloccata (P12),
  serializzazione ogni 60 s e kill che cancella la resurrezione (P13).
- F5.1–F5.2: pipe `list` (flag di sesh `-c -t -z -H -d -i`) e `root [path]`, con test
  unitari e prova dal vivo; `naming::root_name` ora è usato (nessun `allow(dead_code)`).
- F6: review avversaria (agenti 11–13, workflow `zesh-review`), 15 finding; 14 corretti con
  test di regressione, 1 respinto con prova (D19). Un revisore aveva cambiato per poco
  `src/config.rs` nel repository: controllato, working tree pulito.
- F5.3: preview di una sessione viva = schermo del pannello attivo (`dump-screen --pane-id
  --ansi`), scelta del pannello nel guscio, ripiego sulla scheda delle tab; scoperto che senza
  client nessuna tab è attiva (P16, D20). Commit `1b82fdb`.
- F5.4: layout di Zellij come progetti tmuxinator (sorgente `layout`, `[[session]] layout`,
  `list -T`), harness con `layout_dir` isolato (P17, D21). Commit `31e82bf`.
- F6 bis: review di F5.3–F5.4 con 2 revisori (agenti 14–15, workflow `zesh-review-f5`).
- F6 bis: 6 finding della review di F5.3–F5.4 corretti con test e prove dal vivo (D22, P18).
  Commit `9f06405`.
- F7: README riletto contro il codice; rimossi i 5 worktree e i branch uniti della Fase 3;
  chiuse le 9 sessioni di test del server isolato (la sessione `main` dell'utente è intatta);
  2 retain in Hindsight (API dei layout; sessioni senza client e primo secondo). Agenti usati:
  15 su 20.

## 2026-10-22 — Fase 8 (chiesta dopo il report)

- L'utente ha chiesto perché alcune funzioni di sesh non c'erano, poi di portare `mkdir`,
  `list -b`, `list --json` e `list --format` (più `-s`/`--switch` senza effetto, proposto nella
  risposta). Decisioni in D23.
- Scoperto che `zellij pipe` accetta un solo payload: gli esempi del README di F7 senza
  virgolette davano `unexpected argument` (P19). README corretto.
- Codice: `src/format.rs` nuovo (formato e JSON), `list` con `-b`, `-j`, `--format`, pipe
  `mkdir` (`Step::Mkdir`), `without_switch`, `SessionData.clients` e `active_tab`. 249 test,
  26 controlli dal vivo PASS (`f8-live.mjs`), JSON di 1506 righe in 227 ms.
- F8.7: review con 2 revisori (agenti 16–17, workflow `zesh-review-f8`): 3 finding di gravità
  bassa corretti con test (D24). Provato dal vivo che pipe simultanee condividono l'istanza e
  la cartella della prima (P20): `mkdir` e `root` rifiutano allora i path relativi.

## 2026-10-22 — Fase 9: nome, licenza, remote

- L'utente ha risposto alle domande aperte di F7: nome `zeshij` se libero, licenza MIT con il
  copyright di sesh, remote GitHub privato. Decisioni in D25.
- `zeshij` è libero (GitHub, crates.io, web). Rinomina con `sed` su sorgenti, README,
  `Cargo.toml` e `scripts/zt.sh`; la cartella locale resta `zesh`. 252 test, clippy pulito,
  26 controlli dal vivo PASS con `zeshij.wasm`.
- `LICENSE` MIT (testo di sesh, copyright Josh Medeski 2023 + ichelema 2026), sezione Licenza
  nel README. Repository privato `https://github.com/ichelema/zeshij`, remote `origin`.
- Dopo il push l'utente ha eseguito `GH_PATH="$HOME/.local/share/mise/shims/gh" gh auth setup-git`:
  il classificatore della modalità automatica blocca l'agente su `~/.gitconfig` (P21). Ora
  `git push` funziona senza workaround.

## 2026-10-22 — Fase 10: `connect -r`

- L'utente ha chiesto una tabella delle voci di sesh non portate: 17 voci (4 già in Zellij,
  3 che non servono, 5 di tmux, macOS o GitHub, 5 fattibili). Poi ha chiesto di portare
  `connect -r`. Decisioni in D26.
- `naming::root_dir` calcola sesh `RootDir` dai dati della probe; `Step::ConnectRoot` fa la
  catena di `connect` sulla root; `without_flags` legge `-r`/`--root` e i flag combinati.
  255 test, 16 controlli dal vivo PASS, regressione della Fase 8 PASS.

## 2026-10-22 — Fase 11: `list -n`

- L'utente ha chiesto di portare anche `list -n`. Decisioni in D27.
- `format::render_colors` ha il parametro `no_color`; `list` legge `-n`/`--no-color`. 256 test,
  11 controlli dal vivo PASS, regressione della Fase 8 PASS.
- Ultracode attivo: review con un solo revisore (R8, agente 18 su 20, workflow
  `zeshij-review-f11`): 1 finding di gravità bassa, un commento superato, corretto.

## 2026-10-22 — Fase 12: `list --icons-exclude`

- L'utente ha chiesto di aggiungere `--icons-exclude`. Decisioni in D28.
- `list` legge `--icons-exclude <src,…>`, anche con `=` e ripetuto; `icon_excluded` porta
  `sourceIconExcluded` con i nomi di `[icons]`. 257 test, 11 controlli dal vivo PASS,
  regressioni delle Fasi 8 e 11 PASS. Nessun revisore: restano 2 agenti su 20.

## 2026-10-22 — Fase 13: `preview <nome>`

- L'utente ha chiesto di aggiungere il supporto alla preview. Decisioni in D29; il fatto di
  Zellij che impedisce `preview -w` è in P22.
- `preview_job` e `preview_text` servono il picker e la pipe. `preview_pipe` trova la voce o
  tratta il nome come directory; `on_pipe_preview` risponde. 261 test, 23 controlli dal vivo
  PASS (fzf e `watch` compresi), regressioni delle Fasi 8, 10, 11 e 12 PASS.
- Ultracode attivo: review con un revisore (R9, agente 19 su 20, workflow `zeshij-review-f13`).
- R9 ha trovato 4 finding di gravità bassa, tutti corretti (D29.7). Il ramo delle directory usa
  ora la sonda di `connect`; `preview_text` non taglia più una CSI a metà. 262 test, 5
  mutazioni prese, prove dal vivo e regressioni PASS. Fatto di Zellij nuovo: P23.

## 2026-10-22 — Fase 14: `zeshij.toml`

- L'utente ha chiesto che il file di configurazione si chiami `zeshij.toml` e non più
  `sesh.toml`. Decisioni in D30.
- `config::config_path` dà `$XDG_CONFIG_HOME/zeshij/zeshij.toml` (senza `XDG_CONFIG_HOME`:
  `~/.config/zeshij/zeshij.toml`), senza ripiego su `sesh.toml`. Prima i test con il path nuovo
  (3 falliti), poi il fix: 262 test, 2 mutazioni prese.
- Fixture di `scripts/zt.sh` rinominata in `zeshij.toml`. README: sezione `zeshij.toml` con
  copia o link di un `sesh.toml` e `import` relativi, riga nuova nelle differenze da sesh.
- Dal vivo: `f14-live.mjs` (nuovo, 9 controlli) prova il default senza `config`; regressioni
  delle Fasi 8, 10, 11, 12 e 13 PASS. Nessun agente usato.
- Su richiesta dell'utente (F14.5): build nuova nel sorgente chezmoi, `chezmoi apply` solo dei
  target di zeshij, perché un apply completo avrebbe sovrascritto la modifica dell'utente a
  `~/.claude/settings.json`. Nel README di Zellij dei dotfiles `sesh.toml` → `zeshij.toml`.
  Commit `2794ed2` dei dotfiles con push. Link del tour spostato da `~/.config/sesh/sesh.toml` a
  `~/.config/zeshij/zeshij.toml`. `tour-live.mjs` conferma che il plugin nuovo legge il tour
  dal path nuovo. Poi, su richiesta dell'utente, `rmdir ~/.config/sesh`: era vuota, chezmoi
  non la gestisce, `sesh` non è installato e solo un commento del tour la nomina.

## 2026-10-23 — Fase 15: pipe appese dopo una pipe senza client (P24)

- Nel tour l'utente ha trovato `zeshij last` bloccato in `alpha`. Prima erano partite verso
  `alpha` due pipe, mentre la sessione non aveva client.
- Riprodotto nell'ambiente isolato (`stuck-repro.mjs`). Con `eprintln!` temporanei: l'istanza
  caricata senza client non riceve mai `PermissionRequestResult`. Nel sorgente di Zellij,
  senza client la cache del caricamento si perde (P24). Corretta anche la causa di P12.
- Fix (D31): una pipe che trova il permesso sconosciuto arma un timer di 0,25 s; allo scadere
  zeshij ripete `request_permission`. 263 test, 5 mutazioni prese, regressioni dal vivo PASS.
  Nessun agente usato.
- Installazione (F15.4): build di `c54c132` nel sorgente chezmoi, `chezmoi apply` del solo
  `zeshij.wasm`, commit `10e86b7` dei dotfiles con push. Le sessioni già aperte usano il
  `.wasm` vecchio fino al riavvio.

## 2026-10-23 — Fase 16: dimensione del pannello del picker (D32)

- L'utente vuole un pannello del picker più largo. Nel sorgente di Zellij 0.45.1 il keybinding
  `LaunchOrFocusPlugin` non legge coordinate: serve codice nel plugin.
- `[tui] width` e `height` in percentuale. Dopo la lettura del config zeshij ridimensiona il
  proprio pannello, solo se è floating; Zellij lo centra. Prima i test (rossi), poi il codice;
  265 test, 3 mutazioni prese, clippy pulito.
- Dal vivo (`f16-live.mjs`, 15 controlli): 80x21 di default, 144x34 centrato con 90/80. La
  mutazione senza il guard floating ha mostrato P25: Zellij chiude la sessione se il picker
  aperto in place riceve coordinate. Regressione `f8-live.mjs` PASS. Nessun agente usato.
- Installazione (F16.4, chiesta dall'utente): build di `2b9e68b` nel sorgente chezmoi,
  `chezmoi apply` del solo `zeshij.wasm`, commit `2533b0d` dei dotfiles con push. Le sessioni
  già aperte usano il `.wasm` vecchio fino al riavvio.

## 2026-10-23 — Fase 17: `width` e `height` in celle o percentuale (D33)

- L'utente vuole il picker largo 130 colonne. `width`/`height` seguono ora la sintassi di
  Zellij: intero = celle, `"N%"` = percentuale; un altro valore rende il config non valido.
  Prima i test (rossi), poi il codice; 265 test, 4 mutazioni prese, clippy pulito.
- Dal vivo (`f17-live.mjs`, 22 controlli): 130 colonne centrate, percentuale, valore più largo
  dello schermo, valore non valido, guard in place.
- Installazione (F17.4): build di `f433dea` nel sorgente chezmoi, apply del solo
  `zeshij.wasm`, commit `622a4b5` dei dotfiles con push.
- Config dell'utente (F17.5, chiesta dall'utente): link del tour rimosso;
  `~/.config/zeshij/zeshij.toml` con le sessioni dei progetti, la tab `git` con lazygit, la
  preview con `eza` e `width = 130`. Provata nel server isolato.

## 2026-10-23 — Fase 18: la preview di una sessione viva è la miniatura della tab (D34)

- L'utente vede la preview tagliata: prima allarga il picker (`width = "95%"`, `height = "90%"`,
  commit `3aa4309` dei dotfiles), poi chiede tutta la sessione e non solo il pannello attivo.
- Fra miniatura in scala e dimensione reale ritagliata l'utente sceglie la miniatura. zeshij
  cattura tutti i pannelli affiancati della tab attiva in un comando e li compone come
  `tmux choose-tree`; la pipe `preview` stampa la tab in scala 1:1.
- 267 test, 10 mutazioni prese, clippy pulito; dal vivo `f18-live.mjs` (11 controlli) PASS.
- Trovato P26: dopo un resize `dump-screen` unisce le righe ridistribuite; `clear` le separa.

## 2026-10-31 — Fase 19 pianificata: eseguibile `zeshij` (D35)

- L'utente chiede un `zeshij help` che si rilasci con il sorgente, come `sesh`. Dopo il
  confronto fra help nella funzione zsh, help nel plugin e binario, sceglie un binario Rust
  che inoltra al plugin.
- Esperimenti E-cli1–E-cli6 (test.md): la pipe da fuori Zellij serve un client collegato;
  `list-clients` lo rileva; prototipi `bridge.sh` e `bridge2.sh`. Il relay come primo pannello
  fallisce (P27). L'utente prova il flash del client visibile e sceglie il client fantasma.
- Parere esterno con gpt-bridge (D35). Effetti dei prototipi sullo storico reale puliti (P28).
- Piano della Fase 19 in PLAN.md (F19.1–F19.11, prove C1–C15).

## 2026-10-31 — Fase 19: eseguibile `zeshij` (D35, D36)

- Risposte dell'utente: nessun limite di agenti (review avversaria a fine fase), help in inglese.
- F19.1: workspace Cargo con `cli/` (pacchetto `zeshij-cli`, binario `zeshij`) e
  `src/commands.rs` condiviso con `#[path]`.
- F19.2–F19.3: comandi e alias di sesh con `clap`, completamento, man page unica, payload come
  la funzione zsh; strada "dentro Zellij" con timeout e ripetizioni di P23, provata con un
  `zellij` finto.
- F19.4–F19.7: strada "fuori" con bridge e client fantasma nel PTY (`cli/src/bridge.rs`),
  picker fuori, filtro dei bridge nel plugin (P28), `scripts/zt.sh cli`.
- F19.8: prove dal vivo C1–C15 con `~/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Personali-20261023-zeshij/2e42e71b-857d-4375-bc1d-7a8639080beb/scratchpad/f19-live.mjs`; trovati e corretti l'attesa dei layout
  in una sessione nuova (D36.18), il PTY ereditato dal fantasma (P30) e la risposta "not found"
  di Zellij con exit 0 (P31); resta aperto P32 (blocchi intermittenti nei giri completi).
- Review avversaria chiesta dall'utente: R10 e R11, 13 finding, 11 corretti (D36.20); dopo i fix
  2 giri completi 59 PASS su 59, `on_force_close "quit"` provato.
- F19.9: README (sezione "CLI `zeshij`"), `architettura.md` §14, esempi provati.
- In attesa della conferma dell'utente: F19.10 (dotfiles) e F19.11 (release).
- Secondo giro di review (R12–R14, D36.21) e causa di P32: panic di Zellij su `RemoveClient`
  prima del primo client; fix D36.22 (bridge in background, nessuna sonda su server giovani),
  3 giri completi PASS con 0 panic. Compatibilità con il `.wasm` vecchio (D36.23).
- F19.10: installazione nei dotfiles (binario, man, completamento; funzione zsh tolta), commit
  `cd28bb3` dei dotfiles. F19.11: `scripts/release.sh` e release `v0.1.0` in bozza.
- Installazione anche sulla VPS `infomaniak` (dotfiles, solo i target di zeshij).
- P33: i bridge comparivano per 5 minuti nella barra di zj-radar delle altre sessioni; fix
  `forget_radar` nel binario (D36.24), provato nell'ambiente isolato.

## 2026-11-18 — Fase 23: le tab delle sessioni vive come sotto-righe del picker (D40)

- Piano discusso con l'utente (scelte: sotto-righe sempre aperte, testo a destra = tab
  corrente, preview della tab selezionata).
- Guscio: pannelli di ogni tab, `switch_session_with_focus` e `go_to_tab`. Picker: cursore
  sulle sotto-righe, render con `├`/`└`, enter sulla tab, preview della tab, refresh che
  conserva la tab.
- 7 test nuovi, 5 mutazioni prese, prova dal vivo `f23-live.sh` 10 su 10; README e
  `architettura.md` aggiornati.
- Review R22 (Sonnet, effort xhigh): 4 finding bassi corretti, 2 test mancanti aggiunti,
  `windows_text` rimossa; 298 test, 6 mutazioni prese, dal vivo 10 su 10.
