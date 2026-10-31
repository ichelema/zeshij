# PLAN — zeshij: sesh come plugin Zellij

> Piano operativo. Architettura e contratto dei moduli: [memorie/reference/architettura.md](memorie/reference/architettura.md).
> Decisioni con motivazione: [memorie/decisioni.md](memorie/decisioni.md). Stato e budget agenti:
> [RIPRESA.md](RIPRESA.md).

## Obiettivo

Portare [sesh](https://github.com/joshmedeski/sesh) (session manager per tmux, in Go) su Zellij,
come **plugin WebAssembly in Rust** (`zellij-tile` 0.45.1). Il plugin offre lo stesso flusso di
sesh dentro Zellij: un picker con sessioni attive, sessioni configurate e directory di zoxide,
più connessione, creazione e cambio di sessione.

## Vincoli

- Zellij 0.45.1 installato; Rust 1.99.1 dal pacchetto Arch; target `wasm32-wasip1`.
- Fino alla Fase 19 massimo 20 agenti in totale; dal 2026-10-31 nessun limite, agenti quando
  servono (registro in [RIPRESA.md](RIPRESA.md)).
- Test dal vivo solo nell'ambiente isolato di `scripts/zt.sh`: mai la config Zellij, le sessioni,
  il database zoxide, lo `zeshij.toml` o il `sesh.toml` dell'utente.
- `upstream/sesh` è solo un riferimento in lettura: nessun codice Go eseguito.
- Il plugin non registra mai l'ambiente (contiene segreti, P7).

## Fasi

### Fase 0 — Setup
- [x] F0.1 Controllo ambiente e strumenti
- [x] F0.2 Clone di sesh in `upstream/sesh`
- [x] F0.3 Repository git locale
- [x] F0.4 Sistema di memorie, RIPRESA.md, PLAN.md
- [x] F0.5 Scheletro del crate (D5)
- [x] F0.6 Harness dei test dal vivo `scripts/zt.sh` (D6)

### Fase 1 — Analisi (workflow, 4 agenti)
- [x] F1.1 Inventario sesh: liste, sorgenti, config, nomi, picker, preview → `reference/sesh-liste-ui.md`
- [x] F1.2 Inventario sesh: connect, startup, finestre, last, layer tmux → `reference/sesh-connect.md`
- [x] F1.3 Mappa API Zellij 0.45.1 → `reference/zellij-api.md`
- [x] F1.4 Prior art e harness → `reference/prior-art.md`
- [x] F1.5 Esperimenti dal vivo E1–E6 (test.md) e decisioni D7–D8

### Fase 2 — Architettura e piano dettagliato
- [x] F2.1 `reference/architettura.md`, decisioni D9–D14, questo piano
- [x] F2.2 Critica avversaria dell'architettura (1 agente) e correzioni (architettura.md §13, D15–D17)

### Fase 3 — Implementazione MVP

| ID | Task | Chi | Criteri di accettazione |
| --- | --- | --- | --- |
| F3.1 | Dipendenze `regex` e dev-dependency `zellij-utils =0.45.1` | orchestratore | `cargo test` nativo e `cargo wasm` compilano; `Layout::from_kdl` usabile nei test |
| F3.2 | `src/paths.rs` | orchestratore | test: `$VAR`, `${VAR}`, variabile assente, `~` iniziale e a metà, `shorten_home` al confine di directory, `shell_quote` con `'` |
| F3.3 | `src/config.rs` | orchestratore | test: config di esempio di sesh, default, chiavi ignorate, errori di validazione, import, `sort_order` (stringhe e liste), opzioni del plugin, durate Go |
| F3.4 | Scheletri di `naming`, `sources`, `layout`, `matcher`, `ui` (tipi e firme pubbliche, corpo `todo!()`); commit | orchestratore | `cargo test` compila |
| F3.5 | Workflow di implementazione: 5 agenti, uno per modulo, ognuno nel suo worktree | A1–A5 | test portati da sesh e casi di architettura.md; `cargo test` verde; nessuna modifica fuori dal modulo assegnato |
| F3.6 | Merge dei 5 branch e integrazione | orchestratore | `cargo test` verde su `main` |
| F3.7 | `src/history.rs` (storico e `/cache/paths`) | orchestratore | test di `push`, `pick_last` (corrente, inesistente, blacklist, limite 50) e del registro dei path |
| F3.8 | `src/app.rs` (macchina a stati) | orchestratore | test: avvio e permessi in qualunque ordine, pipe prima dei permessi (coda), lista, connect per ogni tipo di voce, catena della pipe `connect`, `last`, ordine degli effetti (nessuno `Switch`/`Close` con pipe CLI bloccate), `payload None`, rimozione con conferma e rifiuto sulla corrente, alias e auto-connect, preview, attribuzione dei timer, render entro `rows`×`cols` |
| F3.9 | `src/main.rs` e build WASM | orchestratore | `cargo wasm` senza warning; nessun `allow(dead_code)` globale; dimensione del `.wasm` in test.md |

Criteri per modulo della Fase 3.5 (dettagli in architettura.md §4):

- **A1 naming**: casi dei test Go di `namer/`; probe con path con spazi e apici; worktree (bare,
  normale, `git_namer_use_worktree_root`); `zellij_session_name` con `/`, vuoto, `.`, `..`,
  troncamento multibyte; `name_budget` per le tre origini della cartella del socket; bug #388
  non riprodotto (path fuori dall'ancora → `show-toplevel`, altrimenti `dirName`).
- **A2 sources**: `parse_zoxide` (con e senza score, righe vuote); gruppi di `sort_order`
  (default, nomi sconosciuti, gruppi fusi per score), blacklist, hide-attached, dedup a livelli,
  `wildcard_matches` (casi dei test Go), `resolve_icon`; `[[session]] name = "a/b"` contro la
  sessione viva `a∕b` (dedup, alias, icona); path delle vive da `ListInput::paths`.
- **A3 layout**: precedenze dello startup command (tutti i casi di sesh-connect.md),
  `{}` → path, finestre → tab, `creation_plan` `None`/`Some`, ogni KDL validato con
  `Layout::from_kdl` (numero e nomi delle tab, cwd, comando, argomenti), escape di `"`, `\`, a capo;
  nessun `pane command` quando non c'è comando; path con `"`, `\` e spazi.
- **A4 matcher**: alias esatto, sigillo alias, modalità `#`, `separator_aware`, ordinamento
  stabile, posizioni per l'evidenziazione.
- **A5 ui**: larghezza con ANSI e caratteri larghi, troncamento con `…`, `windows_text` con `+N`,
  `preview_split`, `confirm_box`, `clip_lines`.

### Fase 4 — Build WASM e test dal vivo

- [x] F4.1 Harness: nomi tmux e sessione parametrici; zoxide isolato (`_ZO_DATA_DIR`) e
  `sesh.toml` di test; layout di test che carica il plugin; passo che accetta i permessi.
  (`zt.sh`: `fixtures`, `start`, `attach`, `grant`, `pipe`, `serialization_interval 1`.)
- [x] F4.2 Scenari, ognuno registrato in test.md. Esito: tutti PASS, S8b limite (P11);
  corretti dal vivo `tab` per la preview, messaggio di preview stretta, cursore in cima,
  conferma compatta (D18). Nuovi limiti P12 (pipe senza client), P13 (EXITED).

| # | Scenario | Atteso |
| --- | --- | --- |
| S1 | apertura del picker | voci delle 3 sorgenti, icone, nessuna riga oltre il pannello |
| S2 | connect a una voce di config con startup command e 2 finestre | sessione nuova, 3 tab, cwd giusta, comando eseguito |
| S3 | connect a una directory zoxide senza startup | sessione nuova con il `default_layout`, cwd giusta |
| S4 | connect a una sessione viva | switch, picker chiuso |
| S5 | connect a una sessione EXITED | sessione resuscitata |
| S6 | `ctrl+x` su una sessione viva | conferma, kill, voce sparita |
| S6b | `ctrl+x` sulla sessione corrente | messaggio, nessun kill |
| S7 | pipe `last` | ritorno alla sessione precedente |
| S8a | pipe `connect <path>` con zeshij non in esecuzione | zeshij parte, mette in coda, connette; la CLI esce con rc 0 entro 2 s e stampa l'esito; nessun pannello resta aperto |
| S8b | pipe con zeshij già aperto (stessa identità) | nessuna seconda istanza |
| S8c | pipe `connect` verso un target inesistente | `no connection found for 'x'` sullo stdout della CLI |
| S8d | pipe con stdin non terminale (`< /dev/null`) | il `payload None` finale non lascia pannelli aperti nella sessione lasciata |
| S9 | nome con `/` (git namer) | sessione creata con `∕` |
| S10 | modalità alias e auto-connect | connect dopo il ritardo |
| S11 | preview `ctrl+o` | contenuto a destra, nessun overflow |
| S12 | pannello piccolo (20×6) | nessun panic, nessuno scroll |
| S13 | config con TOML non valido | messaggio, lista senza config |
| S14 | `esc` con query non vuota | svuota la query, il picker resta aperto |

### Fase 5 — Estensioni (se c'è tempo, in ordine)
- [x] F5.1 Pipe `list` (righe compatibili con `sesh list`; flag `-c -t -z -H -d -i`)
- [x] F5.2 Pipe `root` (`root [path]`)
- [x] F5.3 Preview dello schermo di una sessione viva (`zellij action dump-screen`, D20)
- [x] F5.4 Sorgente layout (analogo di tmuxinator) e `[[session]] layout` (D21)

### Fase 6 — Review avversaria e fix
- [x] F6.1 Workflow di review: 3 revisori (fedeltà a sesh; Zellij e sicurezza; UI e robustezza)
- [x] F6.2 Fix dei finding confermati, con test (D19: 14 corretti, 1 respinto)

### Fase 6 bis — Review di F5.3–F5.4
- [x] F6b.1 Workflow di review: 2 revisori (API Zellij e robustezza; fedeltà a sesh e macchina a stati)
- [x] F6b.2 Fix dei 6 finding, con test e prove dal vivo (D22, P18)

### Fase 7 — Documentazione e chiusura
- [x] F7.1 README.md in italiano: cos'è, build, installazione, configurazione (KDL del plugin e
  `sesh.toml`), tasti, pipe, differenze da sesh, limiti, sviluppo e test
- [x] F7.2 Memorie e RIPRESA.md aggiornate; retain dei fatti durevoli in Hindsight
- [x] F7.3 Report dettagliato all'utente, con le domande aperte: nome pubblico (`zesh` è già
  usato da roberte777/zesh), licenza (sesh è MIT), remote git

### Fase 8 — Comandi chiesti dopo il report (D23)

| ID | Task | Criteri di accettazione |
| --- | --- | --- |
| F8.1 | Pipe `mkdir <path>` (sesh `mkdir`) | `mkdir -p -- <path espanso>`, poi la catena di `connect`; errore di `mkdir` sullo stdout della CLI; path relativo rispetto alla shell della pipe |
| F8.2 | `list -b`/`--blacklisted` | solo le voci in blacklist (sesh `isBlacklisted == opts.Blacklisted`), con gli altri flag |
| F8.3 | `list -j`/`--json` | schema di `sesh list --json` (stesse chiavi, stesso ordine), fallback come `applyFallbacks`, escape come Go `encoding/json` |
| F8.4 | `list --format <fmt>` | segnaposto e colori di sesh, sostituzione in un solo passaggio, errori di sesh; `--format` con `--json` rifiutato |
| F8.5 | `-s`/`--switch` su `connect` e `mkdir` | accettato senza effetto |
| F8.6 | README | esempi della pipe con il payload tra virgolette (P19), nuovi comandi, motivi delle voci non portate |
| F8.7 | Review avversaria (2 revisori) e fix | finding verificati, fix con test |
| F8.8 | Chiusura | memorie, RIPRESA, commit, report |

- [x] F8.1 · [x] F8.2 · [x] F8.3 · [x] F8.4 · [x] F8.5 · [x] F8.6 · [x] F8.7 · [x] F8.8

### Fase 9 — Nome, licenza, remote (D25)
- [x] F9.1 Controllo che `zeshij` sia libero (GitHub, crates.io, web)
- [x] F9.2 Rinomina `zesh` → `zeshij`: test, clippy, WASM e prove dal vivo PASS
- [x] F9.3 `LICENSE` MIT con il copyright di sesh; `license` in `Cargo.toml`; README
- [x] F9.4 Repository GitHub privato `ichelema/zeshij`, remote `origin`
- [x] F9.5 Memorie, commit, push, report

### Fase 10 — `connect -r` (D26)
- [x] F10.1 `connect -r`/`--root` come sesh `RootDir`: unit test, mutazioni, prove dal vivo
- [x] F10.2 README, architettura, memorie, commit, push

### Fase 11 — `list -n` (D27)
- [x] F11.1 `list -n`/`--no-color` come sesh: unit test, mutazioni, prove dal vivo
- [x] F11.2 Review avversaria con 1 revisore (R8) e fix
- [x] F11.3 README, architettura, memorie, commit, push

### Fase 12 — `list --icons-exclude` (D28)
- [x] F12.1 `--icons-exclude` come sesh: unit test, mutazioni, prove dal vivo
- [x] F12.2 README, architettura, memorie, commit, push

### Fase 13 — `preview <nome>` per la pipe (D29)
- [x] F13.1 `preview` come sesh: unit test, mutazioni, prove dal vivo
- [x] F13.2 Review avversaria con 1 revisore (R9) e fix
- [x] F13.3 README, architettura, memorie, commit, push

### Fase 14 — File di config `zeshij.toml` (D30)
- [x] F14.1 `config_path` → `$XDG_CONFIG_HOME/zeshij/zeshij.toml`, senza ripiego su `sesh.toml`:
  unit test, mutazioni
- [x] F14.2 Fixture di `scripts/zt.sh` e README
- [x] F14.3 Prove dal vivo: default senza `config` (`f14-live.mjs`) e regressioni f8–f13
- [x] F14.4 Architettura, memorie, commit, push
- [x] F14.5 Installazione (chiesta dall'utente): plugin in chezmoi, apply dei soli target di
  zeshij, commit dei dotfiles, link del tour in `~/.config/zeshij/zeshij.toml`

### Fase 15 — Pipe appese dopo una pipe senza client (P24, D31)
- [x] F15.1 Causa (log temporaneo, sorgente di Zellij) e fix: timer del permesso, unit test,
  mutazioni
- [x] F15.2 Prove dal vivo: `stuck-repro.mjs` e regressioni f12, f13, funzione zsh
- [x] F15.3 README, architettura, memorie, commit, push
- [x] F15.4 Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles

### Fase 16 — Dimensione del pannello del picker (D32, P25)
- [x] F16.1 `[tui] width` e `height`: unit test prima, poi `ResizePane`; mutazioni
- [x] F16.2 Prove dal vivo: `f16-live.mjs`, mutazione del guard floating, regressione f8
- [x] F16.3 README, architettura, memorie, commit, push
- [x] F16.4 Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles

### Fase 17 — `width` e `height` in celle o percentuale (D33)
- [x] F17.1 Unit test prima, poi `zellij_size` e `ResizePane` con le stringhe di Zellij; mutazioni
- [x] F17.2 Prove dal vivo: `f17-live.mjs`
- [x] F17.3 README, architettura, memorie, commit, push
- [x] F17.4 Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles
- [x] F17.5 Config dell'utente: link del tour rimosso, `~/.config/zeshij/zeshij.toml` con i progetti

### Fase 18 — La preview di una sessione viva è la miniatura della tab (D34)
- [x] F18.1 `ui::thumbnail`, `capture_panes`, cattura di tutti i pannelli in un comando; unit test; mutazioni
- [x] F18.2 Prove dal vivo: `f18-live.mjs`
- [x] F18.3 README, architettura, memorie, commit, push
- [x] F18.4 Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles

### Fase 19 — Eseguibile `zeshij`: help, man, completamento, dentro e fuori Zellij (D35, P27, P28)

Obiettivo: un binario nativo `zeshij`, rilasciato insieme al plugin, che dà help, man page e
completamento come `sesh` (cobra in Go, `clap` in Rust). Il binario funziona dentro Zellij, fuori
Zellij e anche senza nessuna sessione con un client. Il binario è un **client sottile**: config,
sorgenti, nomi, layout e storico restano nel plugin; il binario sceglie la strada e inoltra.

```
zeshij <comando>
├─ help · man · completion ──────────────────────► locale, senza Zellij
├─ $ZELLIJ impostata ─► zellij pipe / launch-or-focus-plugin ─► plugin   (come la funzione zsh)
└─ fuori da Zellij ─► sessione bridge zeshij-bridge-<pid>-<nonce>, layout di default (P27)
     ├─ list · preview · root <path> ─► client fantasma in un PTY del binario ─► pipe ─► stdout
     ├─ connect · last · mkdir ─► il fantasma fa lo switch ─► il binario lo stacca
     │                            ─► zellij attach <destinazione> nel terminale vero
     └─ picker ─► client visibile nel bridge + thread helper ─► picker flottante
```

Il client fantasma è un `zellij attach` in un PTY che nessuno vede: il terminale dell'utente non
mostra mai l'interfaccia di Zellij per i comandi non interattivi (prototipo `bridge2.sh`, D35).

| Comando (alias di sesh) | Dentro Zellij | Fuori da Zellij |
| --- | --- | --- |
| `connect`/`cn` `[-r] [-s] [-c <cmd>] <target>` | pipe, switch del client corrente | fantasma, poi `attach`; `-r` senza sessione corrente → errore |
| `last`/`L` | pipe | fantasma, poi `attach` |
| `list`/`l` `[-c -t -z -T -H -d -i -n -b -j] [--format] [--icons-exclude]…` | pipe → stdout | fantasma → stdout |
| `mkdir`/`md` `[-s] [-c <cmd>] <path>` | pipe | fantasma, poi `attach`; path relativo alla cwd del chiamante |
| `preview`/`p` `<nome> [-w] [--interval]` | pipe → stdout | fantasma → stdout |
| `root`/`r` `[path]` | pipe | con path: fantasma; senza path: errore |
| `picker`/`pk`/`pick`, oppure nessun argomento | `launch-or-focus-plugin --floating --move-to-focused-tab` | bridge visibile + helper |
| `completion <shell>`, `man` (nascosto) | locale | locale |

| ID | Task | Chi | Criteri di accettazione |
| --- | --- | --- | --- |
| F19.0 | Design, prototipi, parere esterno, pulizia degli effetti dei prototipi | orchestratore | D35, P27, P28, test.md del 2026-10-31 |
| F19.1 | Workspace Cargo: crate radice = plugin, membro `cli/` = pacchetto `zeshij-cli` con `[[bin]] name = "zeshij"`; `default-members = ["."]`; `src/commands.rs` senza dipendenze (`COMMANDS`, `BRIDGE_PREFIX`), usato dal plugin e dal CLI con `#[path]` | orchestratore | `cargo test` della radice: 267 test PASS; `cargo wasm` produce ancora `target/wasm32-wasip1/release/zeshij.wasm`; `cargo build -p zeshij-cli` e `cargo test --workspace` senza avvisi di collisione dei nomi; clippy pulito (nativo, wasm, cli); nessuna dipendenza del CLI nel `.wasm` |
| F19.2 | Albero dei comandi `clap` (derive) come la tabella sopra, alias di sesh, help in inglese come i messaggi del plugin; `completion <shell>` con `clap_complete`; `man` nascosto con `clap_mangen`; serializzazione del payload come la funzione zsh (`<cmd> <resto>`; `-c`/`--command` → `--args command=<cmd>`) | orchestratore | test a tabella del payload per ogni comando e flag (spazi nei path, `--command=x`, `--icons-exclude` ripetuto, `--format` con spazi); `-c` con una virgola → errore chiaro (Zellij divide `--args` sulle virgole); `Cli::command().debug_assert()`; test di parità: sottocomandi di `clap` = `COMMANDS` |
| F19.3 | Strada "dentro Zellij": `std::process::Command` con argv (mai una shell); righe `zeshij: …` → stderr ed exit 1; `There is no active session!` → fino a 2 ripetizioni (P23); picker con `launch-or-focus-plugin` | orchestratore | test d'integrazione in `cli/tests/` con un `zellij` finto nel `PATH` che registra argv e risponde da fixture: argv esatti, exit code, stderr, ripetizioni |
| F19.4 | Strada "fuori": bridge `zeshij-bridge-<pid>-<nonce>` con `zellij attach -c` e layout di default (P27); client fantasma in un PTY (`nix`: `openpty`, `setsid` e `TIOCSCTTY` in `pre_exec`, dimensione del terminale del chiamante, master svuotato da un thread); guard di pulizia (kill del fantasma, `kill-session`, `delete-session`) anche con SIGINT, SIGTERM e SIGHUP; sweep dei bridge con PID morto; attese con `list-clients` (fantasma ≤ 5 s, risposta ≤ 10 s); switch: destinazione da `creating session X` / `switching to session X`, arrivo = X viva con più client di prima, poi kill del fantasma, attesa della fine del bridge, `zellij attach X` | orchestratore | unit test: nome e PID del bridge, decisione dello sweep, parsing delle risposte (anche `creating session X (avviso)`), condizione di arrivo; timeout → messaggio che suggerisce `zeshij` (picker) per accettare i permessi al primo uso |
| F19.5 | Picker fuori da Zellij: `zellij attach -c <bridge>` visibile; un thread helper aspetta il client, apre il picker, poi aspetta lo switch (0 client nel bridge) o la chiusura del pannello del picker; poi rimuove il bridge | orchestratore | lettura di `list-panes` con un parser vero (tabella o `-j` con `serde_json`), provato su output reale catturato in `zt.sh`; nessun `grep` sul JSON |
| F19.6 | Plugin: le sessioni con `BRIDGE_PREFIX` non entrano mai nello storico (`RecordHistory`), in `paths`, in `list` e nel picker (vive ed EXITED) (P28) | orchestratore | unit test prima del fix; mutazioni (prefisso ignorato in ognuno dei 4 punti → un test fallisce); `cargo wasm` senza warning |
| F19.7 | `scripts/zt.sh cli <args>`: esegue il CLI (`ZT_CLI`, default `target/debug/zeshij`) in una finestra tmux del server di test, con `pipe-pane` che salva i byte grezzi del terminale | orchestratore | il CLI vede solo l'ambiente isolato (`ZELLIJ_SOCKET_DIR`, `ZELLIJ_CONFIG_DIR`, `XDG_CACHE_HOME`, `TMPDIR`, `_ZO_DATA_DIR`); i byte grezzi permettono di controllare `ESC[?1049h` e `Bye from Zellij` |
| F19.8 | Prove dal vivo C1–C15 (tabella sotto) con `f19-live.mjs` | orchestratore | tutte PASS, registrate in test.md; nessun `zeshij-bridge-*` rimasto dopo ogni prova; storico di test senza bridge |
| F19.9 | README (sezione "CLI `zeshij`": build, installazione, help, man, completamento, le tre strade, limiti), "Limiti noti" (pipe senza client: il CLI la evita), architettura.md (nuova sezione CLI), memorie, commit, push | orchestratore | esempi del README eseguiti nel server di test |
| F19.10 | Dotfiles, **dopo conferma dell'utente**: binario, completamento zsh e man page installati; funzione zsh `zeshij` e `_zeshij_pick` rimosse (la funzione nasconderebbe il binario), con autoload e voce di `.chezmoiignore.tmpl`; apply dei soli target toccati | orchestratore | `zsh -ic 'whence -w zeshij'` → `command`; `zeshij --help`, `man zeshij`, `zeshij <TAB>` funzionano; `chezmoi status` vuoto sui target toccati |
| F19.11 | Release, **dopo conferma dell'utente**: `scripts/release.sh` → `dist/` con `zeshij.wasm`, `zeshij` (linux x86_64), `zeshij.1` e i completamenti bash, zsh e fish; `gh release create` come bozza | orchestratore | archivio installabile seguendo solo il README; sha256 nel testo della release |

Prove dal vivo della Fase 19 (solo nel server di `scripts/zt.sh`, mai le sessioni dell'utente):

| # | Scenario | Atteso |
| --- | --- | --- |
| C1 | `zeshij --help`, `zeshij connect --help`, `zeshij man`, `zeshij completion zsh` senza Zellij | testo corretto, exit 0, nessuna chiamata a `zellij` |
| C2 | dentro Zellij: `zeshij list -c`, `zeshij connect <dir>`, `zeshij` | stesso output di `zt.sh pipe`; switch; picker flottante |
| C3 | fuori, nessuna sessione viva: `zeshij list -c` | solo l'output, niente `ESC[?1049h` né `Bye from Zellij` nei byte grezzi; meno di 1 s; nessun bridge rimasto, né vivo né EXITED |
| C4 | fuori: `zeshij connect <dir di fixture>` | terminale nella sessione nuova, cwd giusta, layout di default e non quello del bridge; nessun bridge; storico senza bridge |
| C5 | fuori: `zeshij last` dopo C4 e un'altra sessione | ritorno alla sessione precedente |
| C6 | fuori: picker, poi `Esc`; picker, poi una scelta | ritorno alla shell senza bridge; terminale nella sessione scelta |
| C7 | fuori: `zeshij list -T` | i layout di test ci sono (README, "Primo secondo di una sessione"); se mancano, fix nel plugin con un'attesa limitata e un test |
| C8 | fuori: `zeshij connect nope` | `no connection found for 'nope'` su stderr, exit 1, nessun bridge |
| C9 | fuori: 2 `zeshij list -c` in parallelo | entrambi corretti, nessun bridge |
| C10 | `kill -9` del CLI a metà comando, poi un altro comando | il secondo comando rimuove il bridge orfano |
| C11 | `XDG_CACHE_HOME` senza permessi salvati: `zeshij list`; poi `zeshij` | il primo esce per timeout con il suggerimento; il picker mostra la richiesta dei permessi e dopo il consenso tutto funziona |
| C12 | fuori, da una cwd di fixture: `zeshij mkdir sub` | cartella e sessione relative alla cwd del chiamante |
| C13 | `zeshij connect -c 'echo X' <dir>`; `zeshij mkdir -c 'echo Y' <path>` | il comando parte nella sessione nuova |
| C14 | fuori, con la sessione X già aperta in un altro client: `zeshij connect X` | terminale in X con 2 client; l'altro client non si sposta |
| C15 | fuori, tmux 120x40: `zeshij connect <dir nuova>` | la sessione nuova ha la dimensione del terminale del chiamante |

Fuori perimetro: lettura dei comandi tramite una sessione che ha già un client (ottimizzazione,
dopo C3); completamento dinamico dei nomi delle sessioni; Windows; `clone` e `window`.

Rischi: il primo uso senza permessi salvati (C11); i layout in un bridge appena creato (C7);
le shell del `default_layout` dell'utente partono anche nel bridge (prototipo: 0,27 s in totale);
macOS non provato (il PTY con `nix` lo supporta).

Domande per l'utente prima di F19.1, con le risposte del 2026-10-31:

1. **Budget agenti**: 20 usati su 20 (RIPRESA.md). Piano senza agenti, oppure un nuovo budget per
   uno o due revisori a fine fase? → Il limite di 20 non vale più: subagenti quando servono,
   compresa una review avversaria a fine fase (F19.8 bis, prima di F19.9).
2. **Lingua dell'help**: inglese, come sesh e i messaggi del plugin (scelta di default). → Inglese.

Review avversaria a fine fase (F19.8 bis, chiesta dall'utente): R10 e R11, esito in D36.20.
Secondo giro (F19.8 ter, chiesto dall'utente): R12, R13, R14, esito in D36.21.

- [x] F19.0 · [x] F19.1 · [x] F19.2 · [x] F19.3 · [x] F19.4 · [x] F19.5 · [x] F19.6 · [x] F19.7 · [x] F19.8 · [x] F19.9 · [x] F19.10 · [x] F19.11
