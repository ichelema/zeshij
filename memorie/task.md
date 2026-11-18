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
| F2.2 | Critica avversaria dell'architettura | FATTO | 16 finding, alta/media controllati nel sorgente | architettura.md §13, D15–D17 |
| F3.1 | Dipendenze `regex`, dev-dep `zellij-utils` | FATTO | `Layout::from_kdl` funziona in nativo | D5 |
| F3.2 | `src/paths.rs` | FATTO | 6 test | — |
| F3.3 | `src/config.rs` | FATTO | 16 test portati da sesh | D13 |
| F3.4 | Scheletri naming, sources, layout, matcher, ui | FATTO | contratti nei doc comment | architettura.md §4 |
| F3.7 | `src/history.rs` (storico, `/cache/paths`) | FATTO | 3 test | D8, D17 |
| F3.5 | Workflow di implementazione (5 agenti) | FATTO | 5/5 PASS nei worktree | RIPRESA.md |
| F3.6 | Merge dei 5 branch, test completi, dubbi degli agenti | FATTO | 205 test, clippy pulito | test.md, D12 |
| F3.8 | `src/app.rs` (macchina a stati, 20 test) | FATTO | ordine degli effetti D15, timer D16 | architettura.md §5 |
| F3.9 | `src/main.rs` (guscio) | FATTO | coda di effetti con risposte sincrone | D9 |
| F4.1 | Harness dal vivo completo | FATTO | `attach`, `Alt b` per `last`, serializzazione a 1 s | problemi.md P13, P14 |
| F4.2 | Scenari S1–S14 dal vivo | FATTO | tutti PASS, S8b limite; 4 correzioni (D18) | test.md, P10–P12 |
| F5.1 | Pipe `list` | FATTO | flag `-c -t -z -H -d -i`, test unitario e dal vivo | architettura.md §5 |
| F5.2 | Pipe `root` | FATTO | `/cache/paths` o `root <path>`; tolto l'ultimo `allow(dead_code)` | architettura.md §5 |
| F6.1 | Review avversaria (3 revisori `trinity:reviewer`, workflow `zesh-review`) | FATTO | 15 finding: 3 media, 12 bassa | D19, RIPRESA.md |
| F6.2 | Verifica e fix dei finding | FATTO | 14 corretti con test che fallivano prima, U5 respinto con prova; 220 test, prove dal vivo PASS | D19, test.md |
| F5.3 | Preview di una sessione viva = schermo del pannello attivo | FATTO | `dump-screen --pane-id --ansi`, ripiego sulla lista delle tab; prova dal vivo PASS | D20, P16 |
| F5.4 | Layout di Zellij come tmuxinator: sorgente `layout` e `[[session]] layout` | FATTO | connect, pipe, `list -T`, preview, `ctrl+x`; prova dal vivo PASS; harness con `layout_dir` isolato | D21 |
| F6 bis | Review di F5.3–F5.4 (2 revisori) e fix | FATTO | 6 finding confermati e corretti con test; prove dal vivo PASS | D22, P18 |
| F7.1 | README.md completo | FATTO | riletto contro il codice dopo F5.3, F5.4 e F6 bis | — |
| F7.2 | Memorie, RIPRESA, pulizia, retain | FATTO | 5 worktree e branch uniti rimossi; 9 sessioni di test chiuse nel server isolato; 2 retain in Hindsight | RIPRESA.md |
| F7.3 | Report finale all'utente | FATTO | con le domande aperte: nome pubblico, licenza, remote git | — |
| F8.1 | Pipe `mkdir <path>` | FATTO | `mkdir -p`, poi `connect`; path relativo dalla shell della pipe; test e prova dal vivo | D23.1 |
| F8.2 | `list -b`/`--blacklisted` | FATTO | `TestBlacklistedFlag` portato; dal vivo `scratch` | D23.3 |
| F8.3 | `list -j`/`--json` | FATTO | `TestFormatJsonResolvesSessions` portato; dal vivo 1506 righe in 227 ms | D23.4 |
| F8.4 | `list --format` | FATTO | `TestRenderColors` e `TestFormat` portati; dal vivo tab attiva e colori | D23.5 |
| F8.5 | `-s`/`--switch` senza effetto | FATTO | `connect` e `mkdir`; test e prova dal vivo | D23.2 |
| F8.6 | README | FATTO | payload tra virgolette (P19), flag di `list`, formato, JSON, motivi delle voci non portate | — |
| F8.7 | Review avversaria (2 revisori) e fix | FATTO | 3 finding bassa corretti con test falliti prima del fix; P20 provato dal vivo e corretto per `mkdir` e `root` | D24, P20 |
| F8.8 | Chiusura: memorie, commit, retain, report | FATTO | — | RIPRESA.md |
| F9.1 | Controllo del nome `zeshij` | FATTO | libero su GitHub, crates.io e web | D25 |
| F9.2 | Rinomina `zesh` → `zeshij` (crate, WASM, alias, titolo, messaggi, harness, README) | FATTO | 252 test, clippy 0 warning, 26 controlli dal vivo PASS | D25 |
| F9.3 | `LICENSE` MIT con il copyright di sesh | FATTO | testo identico a sesh, `license = "MIT"` in `Cargo.toml`, sezione Licenza nel README | D25.4 |
| F9.4 | Remote GitHub privato | FATTO | `ichelema/zeshij`, `PRIVATE`, licenza riconosciuta da GitHub (`mit`); storia senza segreti; dopo il push la testa del remoto è `854a185`, come in locale; push con il token di `gh` | D25.5, P21 |
| F9.5 | Memorie, commit, push, report | FATTO | — | RIPRESA.md |
| F10.1 | `connect -r`/`--root` (sesh `RootDir`) | FATTO | `naming::root_dir`, `Step::ConnectRoot`, `without_flags`; 255 test, 3 nuovi che falliscono con 2 mutazioni; 16 controlli dal vivo PASS | D26 |
| F10.2 | README, architettura, memorie, commit, push | FATTO | — | RIPRESA.md |
| F11.1 | `list -n`/`--no-color` | FATTO | `render_colors(…, no_color)`, flag in `list`; 256 test, 2 mutazioni prese; 11 controlli dal vivo PASS, regressione F8 PASS | D27 |
| F11.2 | Review avversaria (1 revisore, R8) e fix | FATTO | 1 finding bassa (commento superato in `format.rs`), corretto; nessun file scritto dal revisore | D27 |
| F11.3 | README, architettura, memorie, commit, push | FATTO | — | RIPRESA.md |
| F12.1 | `list --icons-exclude` | FATTO | `icon_excluded`, flag ripetibile con valori separati da virgola; 257 test, 2 mutazioni prese; 11 controlli dal vivo PASS, regressioni F8 e F11 PASS | D28 |
| F12.2 | README, architettura, memorie, commit, push | FATTO | — | RIPRESA.md |
| F13.1 | Pipe `preview <nome>` (sesh `preview`) | FATTO | `preview_pipe`, `preview_entry`, `on_pipe_preview`, `Step::Preview`; `PreviewJob` e `preview_text` condivisi con il picker; 261 test, 5 mutazioni prese; 23 controlli dal vivo PASS (fzf e `watch` compresi), regressioni F8, F10, F11 e F12 PASS | D29, P22 |
| F13.2 | Review avversaria (1 revisore, R9) e fix | FATTO | workflow `zeshij-review-f13`, run `wf_bff1e4c5-c7a`: 4 finding bassa corretti (sonda per le directory, taglio delle CSI, README); 262 test, mutazioni M6–M10 prese; nota sulle istanze chiuse non riprodotta | D29.7, P23 |
| F13.3 | README, architettura, memorie, commit, push | FATTO | README corretto anche dopo la review (R9-1, 4096 byte per riga, P23) | RIPRESA.md |
| F14.1 | `config_path` → `$XDG_CONFIG_HOME/zeshij/zeshij.toml`, senza ripiego su `sesh.toml` | FATTO | prima i test con il path nuovo (3 falliti), poi il fix; 262 test, clippy 0 warning (nativo e wasm); 2 mutazioni prese | D30 |
| F14.2 | Fixture di `scripts/zt.sh` e README | FATTO | `$FIX/zeshij.toml`; README: nome nuovo dove indica il file di zeshij, sezione `zeshij.toml` con copia o link e `import` relativi, riga nuova nelle differenze da sesh | D30.4, D30.6 |
| F14.3 | Prove dal vivo | FATTO | `f14-live.mjs` (nuovo): 9 controlli PASS sul default senza `config`; regressioni f8 (26), f10 (15), f11 (11), f12 (11), f13 (23) PASS | D30.8 |
| F14.4 | Architettura, memorie, commit, push | FATTO | — | RIPRESA.md |
| F14.5 | Installazione chiesta dall'utente | FATTO | build `ce831c0c…` nel sorgente chezmoi; `chezmoi apply` solo di `zeshij.wasm` e del README di Zellij (un apply completo avrebbe sovrascritto `~/.claude/settings.json`); commit `2794ed2` dei dotfiles con push; link del tour spostato; `tour-live.mjs` PASS | RIPRESA.md |
| F15.1 | Fix P24: pipe appese dopo una pipe verso una sessione senza client | FATTO | causa trovata con `eprintln!` temporanei e il sorgente di Zellij; timer `Permission` di 0,25 s ed `Effect::RequestPermission`; 263 test, 5 mutazioni prese, clippy 0 warning (nativo e wasm) | P24, D31 |
| F15.2 | Prove dal vivo | FATTO | `stuck-repro.mjs`: prima REPRODUCED, dopo PASS; regressioni `f12` (11), `f13` (23) e funzione zsh (11) PASS | test.md |
| F15.3 | README, architettura, memorie, commit, push | FATTO | P12 corretto: Zellij carica il plugin | RIPRESA.md |
| F15.4 | Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles | FATTO | build `ccf6ac6a…` di `c54c132` nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm` (stesso sha256); `chezmoi apply` del solo `zeshij.wasm`; commit `10e86b7` dei dotfiles con push; backup dei `.wasm` di F14 in `~/.claude/tmp/zeshij-install-backup/` | RIPRESA.md |
| F16.1 | `[tui] width` e `height` per la dimensione del pannello floating del picker | FATTO | prima i 2 test nuovi (5 errori di compilazione), poi `TuiConfig::pane_size_pct`, `Effect::ResizePane` e il guard floating in `main.rs`; 265 test, clippy 0 warning (nativo e wasm), 3 mutazioni prese | D32 |
| F16.2 | Prove dal vivo | FATTO | `f16-live.mjs`: 15 controlli PASS; senza il guard Zellij chiude la sessione (P25); regressione `f8-live.mjs` (26) PASS | P25, test.md |
| F16.3 | README, architettura, memorie, commit, push | FATTO | commit `2b9e68b` | RIPRESA.md |
| F16.4 | Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles | FATTO | build `7446dd98…` di `2b9e68b` nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm` (stesso sha256); commit `2533b0d` dei dotfiles con push; backup dei `.wasm` di F15 in `~/.claude/tmp/zeshij-install-backup/` | RIPRESA.md |
| F17.1 | `width`/`height`: intero = celle, `"N%"` = percentuale | FATTO | prima i test (4 errori di compilazione), poi `zellij_size`, `TuiConfig::pane_size` in `validate`, `ResizePane` con stringhe; 265 test, clippy 0 warning (nativo e wasm), 4 mutazioni prese | D33 |
| F17.2 | Prove dal vivo | FATTO | `f17-live.mjs`: 22 controlli PASS | test.md |
| F17.3 | README, architettura, memorie, commit, push | FATTO | — | RIPRESA.md |
| F17.4 | Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles | FATTO | build `1e65b200…` di `f433dea` nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm` (stesso sha256); commit `622a4b5` dei dotfiles con push; backup dei `.wasm` di F16 in `~/.claude/tmp/zeshij-install-backup/` | RIPRESA.md |
| F17.5 | Config dell'utente in `~/.config/zeshij/zeshij.toml` | FATTO | link del tour rimosso (il file `/mnt/data/test_zeshij/zeshij.toml` resta); 6 `[[session]]` con alias (trinity t, zeshij z, hindsight-mod h, dotfiles d, claude c, obsidian o), preview `eza`; la tab `git` (`windows`, `[[window]]`, `[[wildcard]]`) poi tolta: con finestre zeshij usa un layout generato al posto del `default_layout` dell'utente, `width = 130`; in chezmoi solo per il VPS (blocco `index . "vps"` di `.chezmoiignore.tmpl`, commit `7d70afc` dei dotfiles) | RIPRESA.md |
| F18.1 | La preview di una sessione viva è la miniatura della tab | FATTO | `ui::PaneBox` e `ui::thumbnail` (pannelli in scala, ultime righe, linee `│ ─` con giunzioni), `capture_panes` nel guscio, un comando `sh` con RS fra gli schermi, `Preview.tab` composto a ogni render, pipe in scala 1:1; 267 test, clippy 0 warning (nativo e wasm), 10 mutazioni prese | D34 |
| F18.2 | Prove dal vivo | FATTO | `f18-live.mjs`: 11 controlli PASS; righe unite da `dump-screen` dopo un resize (P26) | P26, test.md |
| F18.3 | README, architettura, memorie, commit, push | FATTO | — | RIPRESA.md |
| F18.4 | Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles | FATTO | build `3eb59d8d…` di `9153c23` nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm` (stesso sha256); commit `427bd35` dei dotfiles con push; backup dei `.wasm` di F17 in `~/.claude/tmp/zeshij-install-backup/*.f17.bak` | RIPRESA.md |
| F19.0 | Design, prototipi, parere esterno e pulizia per l'eseguibile `zeshij` | FATTO | prototipi `bridge.sh` (client visibile) e `bridge2.sh` (client fantasma); relay scartato (P27); storico reale pulito (P28); piano F19.1–F19.11 con prove C1–C15 | D35, PLAN.md |
| F19.1 | Workspace Cargo, `cli/` (`zeshij-cli`, binario `zeshij`), `src/commands.rs` | FATTO | `[workspace] members = ["cli"]`, `default-members = ["."]`; `cargo test` 268 test (nuovo `every_shared_command_has_a_handler`), `cargo wasm` uguale alla build di `HEAD` (3 213 343 byte), nessun avviso di collisione, clippy pulito | D36 |
| F19.2 | Albero `clap`, completamento, man page, payload | FATTO | alias di sesh, help in inglese, `completion <shell>`, `man` nascosto (pagina unica), test a tabella del payload, virgola in `-c` rifiutata, `debug_assert`, parità con `COMMANDS` | D36 |
| F19.3 | Strada "dentro Zellij" | FATTO | `zellij()` (stdin nullo, timeout 10 s, 2 ripetizioni P23), `deliver()`; 8 test d'integrazione con un `zellij` finto (`cli/tests/inside.rs`); 5 mutazioni prese | D36 |
| F19.4 | Strada "fuori": bridge, client fantasma nel PTY, guard, sweep, switch | FATTO | `cli/src/bridge.rs`: `openpty`, `setsid` e `TIOCSCTTY` in `pre_exec`, dimensione del chiamante, master letto da un thread; handler di SIGINT/SIGTERM/SIGHUP con self-pipe; sweep dei bridge con PID morto; destinazione, arrivo, stop del fantasma; unit test di nome e PID, sweep, `list-clients`, destinazione, arrivo; prova rapida `list -c` in 0,176 s | D36.10–D36.14, P29 |
| F19.5 | Picker fuori da Zellij | FATTO (unit test; dal vivo in F19.8) | client visibile, thread con `launch-or-focus-plugin`, `list-panes -j` letto con `serde_json`, fixture reali in `cli/tests/fixtures/` | D36.15 |
| F19.6 | Plugin: i bridge fuori da storico, `paths`, `list`, picker | FATTO | 3 test falliti prima del fix; 271 test, clippy pulito (nativo e wasm), 4 mutazioni prese, `cargo wasm` senza warning (3 214 308 byte) | D36.16, P28 |
| F19.7 | `scripts/zt.sh cli` | FATTO | sessione tmux `c`, `pipe-pane` in `$ZT/cli.raw`, `ZT-CLI-RC=`, `ZT_TARGET`, `ZT_CWD`; ambiente isolato controllato con `ZT_CLI=sh` | D36.17 |
| F19.8 | Prove dal vivo C1–C15 | FATTO | `~/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Personali-20261023-zeshij/2e42e71b-857d-4375-bc1d-7a8639080beb/scratchpad/f19-live.mjs`: 59 PASS su 59 in 2 giri completi; trovati e corretti C7 (D36.18), P30, P31; aperto P32 (blocco intermittente) | test.md, P30–P32 |
| F19.8 bis | Review avversaria (R10, R11) e fix | FATTO | 13 finding, 11 corretti con test e prove dal vivo | D36.20 |
| F19.9 | README, Limiti noti, architettura, memorie, commit, push | FATTO | sezione "CLI `zeshij`" (installazione, comandi, codici di uscita, strade dentro e fuori, permessi al primo uso), Limiti noti e Differenze aggiornati, `architettura.md` §14; esempi del README provati nel server di test (`readme-check.sh`) | RIPRESA.md |
| F19.8 ter | Secondo giro di review (R12, R13, R14) e fix | FATTO | 18 finding (1 media), 13 corretti, 4 lasciati con motivo, 1 cambiato solo nel testo | D36.21 |
| F19.8 quater | P32: causa (panic di Zellij) e fix | FATTO | bridge in background, attesa dei socket giovani, attesa del socket della destinazione; 3 giri completi PASS, 0 panic | P32, D36.22 |
| F19.10 | Dotfiles (confermato dall'utente: "si procedi") | FATTO | nel sorgente chezmoi: plugin di `3ec9156` (sha256 `29b67ddd…`), `dot_local/bin/executable_zeshij` (1 256 552 byte, glibc ≥ 2.39), `dot_config/zsh/functions/_zeshij` registrato con `autoload -Uz _zeshij && compdef _zeshij zeshij` in `zshrc.linux` (il `fpath` delle funzioni arriva dopo `compinit`), `dot_local/share/man/man1/zeshij.1`; funzione `zeshij` tolta (target spostato nel backup); voci solo Linux in `.chezmoiignore.tmpl`; apply dei soli target; commit `cd28bb3` dei dotfiles con push. VPS `infomaniak` (confermato dall'utente: "si"): `chezmoi git pull --ff-only`, apply dei soli target, funzione `zeshij` spostata nel backup `~/.claude/tmp/zeshij-install-backup/` della VPS; `man` non installato sulla VPS (manca `man-db`). Fix di P33 (D36.24): binario aggiornato nei dotfiles (commit `ae59804`) e applicato da solo sul PC e sulla VPS (sha256 `f84605ff…` uguale alla release; vecchio binario in `zeshij.bin.0b894f9.bak` dei due backup) | test.md |
| F19.11 | Release in bozza (confermata dall'utente) | FATTO | `scripts/release.sh` → `dist/` (ignorata da git); README "Installazione → Da una release"; installazione provata seguendo solo il README con una `HOME` finta; `gh release create v0.1.0 --draft` sul commit `0b894f9`; dopo il fix di P33 asset ricaricati (`--clobber`, archivio sha256 `5c4207b9…`, plugin invariato `29b67ddd…`) e target spostato su `d2872fb` (bozza `untagged-71de9f372d625e024e3c`, da pubblicare dall'utente; sha256 dell'asset scaricato uguale al locale) | test.md |
| F20.1 | `ctrl+r` rinomina la sessione viva selezionata, anche la corrente | FATTO | prima 2 test nuovi (5 errori di compilazione), poi `Rename`, `ask_rename`, `rename_key`, `rename_submit`, `on_renamed`, riga di aiuto; 279 test, clippy 0 warning (nativo e wasm). Dal vivo con `scripts/zt.sh`: `rbg` → `rbg2`, `rmain` (corrente) → `rmain2`, nome già usato rifiutato | D37 |
| F20.2 | Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles | FATTO | build `b1e52287…` di `785d28b` nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm` (stesso sha256); commit `a02586f` dei dotfiles con push; eseguito sulla VPS `infomaniak` (`ov-beb073`); backup del `.wasm` di F19 in `~/.claude/tmp/zeshij-install-backup/zeshij.wasm.f19.bak`; PC non aggiornato | RIPRESA.md |
| F21.1 | `ctrl+n` crea una sessione nuova: nome, poi layout; `ctrl+j`/`ctrl+k` muovono il cursore | FATTO | prima 5 test nuovi, poi `NewPrompt`, `new_prompt_key`, `new_prompt_name`, `new_prompt_create`, `layout_hits`, `layout_lines`, `Effect::NewSession`; 284 test, clippy pulito (workspace e wasm); dal vivo con `scripts/zt.sh` PASS; README (tasti, Differenze) | D38 |
| F21.2 | Build nel sorgente chezmoi, apply del solo `zeshij.wasm`, commit e push dei dotfiles | FATTO | build `4706760a…` di `ae47c60` nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm` (stesso sha256); commit `b0c7214` dei dotfiles con push; eseguito sulla VPS `infomaniak` (`ov-beb073`); backup del `.wasm` di F20 in `~/.claude/tmp/zeshij-install-backup/zeshij.wasm.f20.bak`; PC non aggiornato | RIPRESA.md |
| F21.3 | Fix dell'incolla in `ctrl+r`; review avversaria R15 e fix | FATTO | incolla nel prompt di `ctrl+r` (`01c8757`); 4 finding: F1 nome oltre il budget del socket rifiutato in `ctrl+n` e `ctrl+r`, F2 clamp del cursore, F3 README sulla cwd, F4 lasciato; 284 test, 2 mutazioni prese, clippy pulito | D38.7 |
| F21.4 | Release `v0.1.0` in bozza rigenerata da `HEAD`, con le Fasi 20 e 21 (chiesto dall'utente) | FATTO | `scripts/release.sh` su `ffde62b` con rustc 1.99.1 (pacchetto Arch); `gh release upload --clobber`, `gh release edit --target ffde62b…`, note con gli sha nuovi (archivio `6816f7f6…`, plugin `180b672a…`); bozza `untagged-d524933f446a20b1c29f`, da pubblicare dall'utente; dotfiles non toccati | test.md |
| F21.5 | Build della release nei dotfiles (chiesto dall'utente) | FATTO | `dist/zeshij.wasm` e il binario di `dist/` nel sorgente chezmoi; apply dei soli `~/.config/zellij/plugins/zeshij.wasm` e `~/.local/bin/zeshij` sulla VPS `ov-beb073`; commit `c61d247` dei dotfiles con push; backup `zeshij.wasm.f21-3f7ce19.bak` e `zeshij.bin.d2872fb.bak` in `~/.claude/tmp/zeshij-install-backup/`; PC non aggiornato | RIPRESA.md |
| F22.1 | Il CLI trova il socket di una sessione nuova anche con Zellij 0.46 (id al posto del nome) | FATTO | prima la prova dal vivo `f221-live.sh` (11,4 s) e il test `a_new_session_is_a_socket_that_was_not_there` (non compilava), poi `socket_names`, `new_sockets`, `READY_SOCKET`; `strace` ha mostrato l'esenzione del bridge ancora inefficace (file `.<id>.lock`): test `only_sockets_are_sessions`, poi `session_sockets`; 284 test del plugin, 24 + 11 del CLI, clippy pulito; dal vivo 1,7–1,8 s, 0 bridge, 0 panic, nessuna pausa di 300 ms dopo il bridge; README "Requisiti" 0.45.x o 0.46.x; commit `38dfc17` | P34, D39 |
| F22.2 | `connect` a una sessione EXITED da fuori Zellij aspetta il socket del server resuscitato | FATTO | prima i test `connect_to_an_exited_session_answers_resurrecting` (falliva: `switching to session old`) e `a_created_or_resurrected_session_starts_a_server` (non compilava), poi la risposta `resurrecting session X` in `switch_to`, `destination` e `starts_server`; 285 test del plugin, 25 + 11 del CLI, clippy pulito (workspace e wasm); dal vivo `f222-live.sh` 10 su 10 in 1,7–2,7 s, 0 bridge, 0 panic; regressione `f221-live.sh` 3 su 3; README (elenco delle risposte); commit `87112ef` | P35, D39.3 |
