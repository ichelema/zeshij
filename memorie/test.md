# Registro dei test

Formato: una riga per esecuzione significativa. Per i fallimenti, riporta solo le righe
d'errore utili e il link al problema in [problemi.md](problemi.md).

| Data | Tipo | Comando | Esito | Note |
| --- | --- | --- | --- | --- |
| 2026-10-21 | build nativa | `cargo check -q` (scheletro) | PASS | prima build 48 s: scarica e compila zellij-tile 0.45.1 |
| 2026-10-21 | unit test | `cargo test -q` (scheletro) | PASS | 0 test; conferma che `register_plugin!` compila in nativo |
| 2026-10-21 | build WASM | `cargo wasm -q` (scheletro) | PASS | prima build 83 s; `zesh.wasm` 1,05 MB |
| 2026-10-21 | smoke dal vivo | `scripts/zt.sh start zesh-test-smoke` + `launch-or-focus-plugin --floating file:…/zesh.wasm` | PASS | il pannello floating mostra `zesh`; plugin caricato in ~7 ms (interprete Wasmi) |
| 2026-10-21 | smoke dal vivo | `zellij action dump-screen --pane-id plugin_3` | FAIL atteso | schermo vuoto sui pannelli plugin → problemi.md P3 |
| 2026-10-21 | isolamento | `scripts/zt.sh stop …` + `zellij ls` utente | PASS | l'ambiente di test non vede la sessione `main` dell'utente e viceversa |
| 2026-10-21 | esperimento E1 | sonda: `run_command(["sh","-c","echo $HOME …; env"])` | PASS | il comando gira con l'ambiente completo del server (PATH, HOME, XDG_*, ZELLIJ=0, ZELLIJ_SESSION_NAME) |
| 2026-10-21 | esperimento E2 | sonda: `switch_session_with_layout(Some("zesh-test-p2"), Stringified(kdl 2 tab + startup), Some(cwd))` | PASS | client spostato; cwd ok; tab `main`/`second`; `STARTUP-OK` poi shell; niente tab-bar/status-bar |
| 2026-10-21 | esperimento E3 | sonda: `switch_session_with_cwd(Some("zesh-test-p3"), Some("/tmp"))` | FAIL spiegato | cwd tradotta nella sandbox (`/tmp` → tmp di zellij) → problemi.md P4 |
| 2026-10-21 | esperimento E4 | sonda: `run_command(zellij attach --create-background … --default-cwd …)` + `write-chars` | FAIL | cwd ignorata, nessun testo scritto → problemi.md P5 |
| 2026-10-21 | esperimento E5 | sonda: `kill_sessions(&["zesh-test-p1"])` poi `switch_session(Some("zesh-test-p1"))` | PASS | kill → `Ok(())`, sessione EXITED; switch la resuscita (anche il pannello floating aperto) |
| 2026-10-21 | esperimento pipe | `zellij pipe --plugin … --name … -- payload` | FAIL | la CLI non termina (rc 124); il plugin riceve il messaggio → problemi.md P6 |
| 2026-10-21 | esperimento E6a | sonda: `switch_session_with_layout(…, Stringified("layout { cwd \"/tmp\" pane }"), None)` | PASS | shell in `/tmp` reale: il KDL non viene tradotto (P4 aggirato) |
| 2026-10-21 | esperimento E6b | come E6a, con cwd API `…/memorie` | PASS | vince la cwd assoluta del KDL |
| 2026-10-21 | esperimento E6c | KDL con `default_tab_template` (tab-bar, status-bar) + 2 tab + startup, poi `close_self()` | PASS | barre presenti, tab `code`/`git`, `E6C-OK`, cwd API ok; pannello sonda chiuso nella sessione di partenza |
| 2026-10-21 | unit test | `cargo test -q` + `cargo clippy -q --all-targets` (config, paths, naming parte orchestratore, history) | PASS | 28 test (config 16, paths 6, naming 3, history 3), portati da `configurator_test.go`, `home_test.go`, `wildcard_test.go`; clippy pulito |
| 2026-10-21 | build WASM | `cargo wasm -q` con `app.rs` e `main.rs` (moduli A1–A5 ancora `todo!()`) | PASS | 2,75 MB (`regex`, `toml`, `fuzzy-matcher`) |
| 2026-10-21 | unit test | merge dei branch A1–A5 in un worktree temporaneo, `cargo test -q` | PASS | 183 test, merge senza conflitti (commit `ad08047`) |
| 2026-10-21 | unit test | `cargo test -q` + `cargo clippy -q --all-targets` con `app.rs`, `main.rs`, `ui::visible`, separatore `⏎exec` | PASS | 205 test (naming 18, sources 42, layout 17, matcher 55, ui 28, config 16, paths 6, history 3, app 20); clippy 0 warning senza `allow(dead_code)` globale |
| 2026-10-21 | build WASM | `cargo wasm` con tutti i moduli | PASS | 0 warning, 2,93 MB (2 927 372 byte) |
| 2026-10-21 | dal vivo S1 | `zt.sh start zt-a`, `Alt s`, `grant` | PASS | sessione corrente, `[zc] zt-config`, 5 voci zoxide con `~`; niente icone di default (`show_icons` false come sesh); con `show_icons = true` glifi Nerd Font e chip a mezzaluna, bordo allineato (80 caratteri per riga) |
| 2026-10-21 | dal vivo S14 | query `alp`, poi `Escape` | PASS | il filtro mostra `alpha/src` e `alpha`; `Esc` svuota la query, il picker resta |
| 2026-10-21 | dal vivo S11 | `ctrl+o` sulla voce `alpha` | FAIL → corretto | Zellij prende `Ctrl o` (SESSION): P10, D18 → `tab` |
| 2026-10-21 | dal vivo S11 | `tab` in pannello di 78 colonne | PASS dopo D18 | messaggio `Preview needs a pane at least 100 columns wide`; con `preview_min_width = 70`: `ls -1` di `alpha` (`src`), sessione viva (nome, `1 tab`, `• Tab #1`), cartella vuota `No preview` |
| 2026-10-21 | dal vivo cursore | apertura del picker con le sorgenti in ordine diverso | FAIL → corretto | il cursore seguiva `[zc] zt-config`; D18 punto 3 |
| 2026-10-21 | dal vivo S2 | `Enter` su `[zc] zt-config` | PASS | sessione nuova, tab 1 con `ZT-STARTUP-OK` e shell interattiva, tab `zt-git` con `ZT-WINDOW-OK`, cwd `beta`, barre presenti; `/cache/history` = `zt-a`, `/cache/paths` = `zt-config⇥…/beta`, punteggio zoxide di `beta` 12 contro 8 (`zoxide add` eseguito) |
| 2026-10-21 | dal vivo S3 | `space` → `~/…/space dir` | PASS | sessione `space_dir` (spazi → `_` come sesh), layout di default, cwd giusta |
| 2026-10-21 | dal vivo S9 | `alpha/src` (repo git `alpha`) | PASS | sessione `alpha∕src` (U+2215), cwd `alpha/src` |
| 2026-10-21 | dal vivo S4 | `zt-a` (viva) dal picker | PASS | switch, picker chiuso; nessun pannello zesh nelle sessioni lasciate |
| 2026-10-21 | dal vivo S6 | `ctrl+x` su `space_dir`, `y` | PASS | riquadro di conferma, kill, voce sparita (non diventa EXITED: P13) |
| 2026-10-21 | dal vivo S6b | `ctrl+x` sulla sessione corrente | PASS | `Can't remove the current session`, nessun kill |
| 2026-10-21 | dal vivo S6 zoxide | `ctrl+x` su `~/…/gamma`, `y` | PASS | riquadro con nome e path completo, voce tolta da lista e database |
| 2026-10-21 | dal vivo S5 | `zt-dead` EXITED (`save-session` + `Ctrl q`), poi `Enter` | PASS | voce `zt-dead (exited)`, sessione resuscitata, client spostato |
| 2026-10-21 | dal vivo S7 | `zt.sh pipe zt-dead last` | PASS | `switching to session zt-a`, rc 0, 77 ms |
| 2026-10-21 | dal vivo S8d | stessa pipe con `</dev/null` | PASS | nella sessione lasciata restano solo `zellij:link` e il terminale |
| 2026-10-21 | dal vivo S8a | `pipe zt-a "connect …/gamma/sub"` con zesh chiuso | PASS | `creating session sub`, rc 0, 52 ms, startup della wildcard `ZT-WILDCARD-OK`, nessun pannello rimasto |
| 2026-10-21 | dal vivo S8b | pipe `connect zt-config` con il picker aperto in `sub` | LIMITE | la pipe usa una seconda istanza (identità con `caller_cwd`), il picker resta aperto in `sub`: P11 |
| 2026-10-21 | dal vivo S8c | `pipe zt-config "connect zt-nonexistent-xyz"` | PASS | `zesh: no connection found for 'zt-nonexistent-xyz'`, rc 0 (un plugin non imposta il codice di uscita) |
| 2026-10-21 | dal vivo pipe | pipe verso sessioni senza client (`sub`, `zt-a`) | LIMITE | la CLI aspetta, rc 124 con `timeout`: P12 |
| 2026-10-21 | dal vivo S10 | `zc` esatto, `/`, poi `za` con `alias_auto_connect` | PASS | `zc` → una riga; `/` → voci con alias; `za` → connect automatico, sessione `zt-auto` in `gamma` |
| 2026-10-21 | dal vivo S12 | finestra 44×14 (pannello 20×4) | PASS dopo D18 | nessun panic né scroll, testo troncato con `…`; la conferma tagliata diventa `Kill session? zt-…` nella riga di stato |
| 2026-10-21 | dal vivo S13 | riga TOML non valida in `sesh.toml` | PASS | `invalid config …: TOML parse…`, lista senza voci di config |
| 2026-10-21 | dal vivo keybinding | `Alt b` → `MessagePlugin "zesh" { payload "last"; }` | PASS | ritorno a `zt-small`, nessun pannello rimasto |
| 2026-10-21 | unit test | `list_prints_names_with_sesh_flags`, `root_answers_with_the_root_name` | PASS | 209 test, clippy 0 warning |
| 2026-10-21 | dal vivo F5.1 | `pipe zt-list list`, `list -tH`, `list -z -i` | PASS | ordine della lista; `-tH` solo sessioni senza la corrente; glifo zoxide `\e[36m` + nome |
| 2026-10-21 | dal vivo F5.2 | `root`, `root …/alpha/src`, `root` nella sessione `alpha` creata da zesh | PASS | errore `no known path…`; `alpha`; `alpha`; nessun pannello rimasto |
| 2026-10-22 | unit test F6 | 11 test di regressione (config 1, app 10), ognuno fallito prima del fix | PASS | 220 test, clippy 0 warning, WASM 2,94 MB |
| 2026-10-22 | benchmark F6 | `build_entries`, 2000 zoxide + 50 sessioni + 100 `[[session]]` con icona e path (release, copia del crate) | PASS | 0,878 ms (revisore: 24–26 ms prima del fix) |
| 2026-10-22 | esperimento F6 | `SkimMatcherV2` condiviso vs nuovo: 48 000 confronti casuali + caso `oAA-A`/`bAaAA` | INFO | casuali uguali; caso di A4 diverso (39 [1,2] vs 40 [3,4]) → matcher per candidato confermato |
| 2026-10-22 | dal vivo F6 | `tmux paste-buffer -p` di `space dir` nel picker | PASS | query `space dir`, voce filtrata |
| 2026-10-22 | dal vivo F6 | `cd …/alpha/src && pipe zt-f6 "connect ."` | PASS | `switching to session alpha∕src`, path assoluto |
| 2026-10-22 | unit test F5.3 | `capture_pane` (focus, flottanti visibili e nascosti, plugin, sospesi, sessione senza client) e preview in `App` (cattura, ripiego su errore o output vuoto, sessione senza terminale, ripiego vecchio scartato) | PASS | 226 test, clippy 0 warning |
| 2026-10-22 | dal vivo F5.3 | `zt-mark` staccata con layout che stampa `PREVIEW-MARK-42` in rosso; zesh in `zt-p3`, query `zt-mark`, `tab` | PASS | preview = schermo del pannello, SGR `1;31` conservato |
| 2026-10-22 | dal vivo F5.3 | preview di `zt-config` (staccata, 2 tab) e di `zt-p3` (corrente) | PASS | `ZT-STARTUP-OK` della prima tab; per la corrente la shell sotto zesh |
| 2026-10-22 | unit test F5.4 | config (`layout`, glifi `layout`/`tmuxinator`, `sources`), sources (attese di `srcs_test.go` con tmuxinator, dedup e blacklist dei layout), app (connect da picker e pipe, `[[session]] layout`, nome sconosciuto, `command=`, preview, `ctrl+x`, `list -T`), main (`layout_data`) | PASS | 232 test, clippy 0 warning, WASM 2,96 MB |
| 2026-10-22 | dal vivo F5.4 | `layout_dir` isolato con `zt-lay.kdl` (2 tab); zesh in `zt-p4`, query `zt-lay`, `tab`, `enter` | PASS | voce layout, preview con `lay-one` e `lay-two`; sessione `zt-lay` con cwd = home |
| 2026-10-22 | dal vivo F5.4 | pipe `list -T`, `connect zt-badlay`, `connect zt-laysess`, poi `connect zt-lay` con la sessione viva | PASS | `zt-lay`; `zesh: unknown layout 'zt-nope'`; `zt-laysess` dal layout con cwd = path, senza startup; `switching to session zt-lay` |
| 2026-10-22 | unit test F6 bis | 5 test (built-in come `BuiltIn`, `.kdl` e `$VAR`, lista vuota con nomi di Zellij, rifiuto sotto /tmp e /data, preview per nome) + alias sulle righe layout; tutti falliti prima del fix | PASS | 236 test, clippy 0 warning |
| 2026-10-22 | dal vivo F6 bis | `connect zt-dataproj` (path `/data/zt-nope`) | PASS | `zesh: can't create zt-dataproj from a layout in /data/zt-nope: …` |
| 2026-10-22 | dal vivo F6 bis | `connect zt-builtin` (`layout = "compact"`) subito dopo `start` e a sessione avviata | PASS | `compact-bar` (`Zellij (zt-builtin) NORMAL`) in entrambi i casi; prima del ripiego sui nomi fissi, layout di default (P18) |
| 2026-10-22 | dal vivo F6 bis | picker: riga config `zt-config` con la sessione viva `zt-config`, `tab` | PASS | preview = schermo della sessione (`ZT-STARTUP-OK`) |
| 2026-10-22 | CLI F8 | `zellij pipe --plugin zesh -- connect x` (sessione inesistente, ambiente isolato) | FAIL atteso | `error: unexpected argument 'x' found`: il payload è uno solo, gli esempi del README erano sbagliati (P19) |
| 2026-10-22 | unit test F8 | `format.rs` (colori di `TestRenderColors`, segnaposto in un passaggio di `TestFormat`, JSON di `TestFormatJsonResolvesSessions`, layout, escape di Go, punteggi), `sources.rs` (`TestBlacklistedFlag`), `main.rs` (tab attiva e client), `app.rs` (`mkdir`, errore di `mkdir`, `--switch`, flag di `list`) | PASS | 249 test, clippy 0 warning, WASM 2 978 585 byte |
| 2026-10-22 | dal vivo F8 | `bun <scratchpad>/f8-live.mjs`: `zt-f8` con client + `scratch` in background (in blacklist) | PASS | 26 controlli: `list -b` = `scratch`; JSON su una riga con le chiavi di sesh in ordine, client e tab attiva, fallback di config e wildcard, `Layout`; `--format` con tab attiva (`zt-f8\|Tab #1 \|zellij`), vuota per `scratch`, colori; errori di sesh; `mkdir f8-new` lanciato da `work/` crea `work/f8-new` e la sessione; errore di `mkdir` nella lingua del sistema; `connect -s`, `connect … --switch` |
| 2026-10-22 | dal vivo F8 | `list -z -j` con 1500 voci zoxide di prova in più | PASS | 1506 righe, 708 607 byte in 227 ms, JSON valido; voci e cartelle di prova rimosse |
| 2026-10-22 | review F8 | 3 test per R6-1, R6-2, R7-1 (format 2, app 1), falliti prima del fix (patch tolta e riapplicata) | PASS | 251 test |
| 2026-10-22 | dal vivo F8.7 | `root .` da `alpha` e da `beta` a 20 ms di distanza, 5 volte | LIMITE → P20 | entrambe `alpha`; in sequenza `beta` |
| 2026-10-22 | unit test P20 | `relative_paths_only_from_the_pipe_that_launched_the_instance`, fallito prima del fix | PASS | 252 test, clippy 0 warning, WASM 2 979 564 byte |
| 2026-10-22 | dal vivo P20 | `root .` da `alpha` e `mkdir f8-rel` da `beta` a 20 ms, 3 volte; poi di nuovo `f8-live.mjs` | PASS | `beta` riceve il rifiuto, nessuna cartella `f8-rel`; 26 controlli PASS |
| 2026-10-22 | F9 rinomina | `cargo test`, `cargo clippy`, `cargo wasm` dopo `zesh` → `zeshij`; `grep -w zesh` su sorgenti, README, `Cargo.toml`, `scripts/zt.sh` | PASS | 252 test, clippy 0 warning, `zeshij.wasm` 2 979 740 byte; nessun vecchio nome, nessun `roberte777`/`zeshion` cambiato per errore |
| 2026-10-22 | dal vivo F9 | `f8-live.mjs` con il plugin `zeshij.wasm` (permesso concesso di nuovo per il nuovo URL) | PASS | 26 controlli, messaggi `zeshij: …`, nessuna sessione rimasta |
| 2026-10-22 | F9 licenza e push | `diff` di `LICENSE` (senza le righe di copyright) con `upstream/sesh/LICENSE`; ricerca di token e chiavi nei file tracciati e in `git log -p --all` | PASS | testo identico; 0 segreti |
| 2026-10-22 | prova git F10 | layout bare nella scratchpad (`top/.bare`, `.git` → `./.bare`, worktree `main`): `rev-parse --git-common-dir`, `--show-toplevel` e `worktree list --porcelain` da `main/sub/deep`, `main`, un link simbolico e `top` | PASS | common dir = prima voce del porcelain (`bare`), path risolti; in `top` `--show-toplevel` fallisce |
| 2026-10-22 | unit test F10 | `root_dir_of_a_path` (naming); `connect_root_goes_to_the_root_of_the_target`, `connect_root_without_a_root_connects_to_the_target` e `connect -r .` nel test di P20 (app) | PASS | 255 test, clippy 0 warning, WASM 2 982 944 byte; 2 mutazioni (`-r` → `connect_target`, `root_dir` senza il caso bare) fanno fallire 3 e 1 test |
| 2026-10-22 | dal vivo F10 | `bun <scratchpad>/f10-live.mjs`: `connect -r` su `alpha/src`, `.` dalla cartella della pipe, `-sr`, `--root` con il glifo di `list -i`, worktree in `.bare`, cartella principale del bare, nome di sessione | PASS | 16 controlli; sessioni `alpha`, `zt-bare∕main`, `zt-bare`; voci zoxide aggiunte rimosse, nessuna sessione rimasta |
| 2026-10-22 | dal vivo F10 | regressione `f8-live.mjs` dopo `without_flags` | PASS | 26 controlli |
| 2026-10-22 | unit test F11 | `colors_render_like_sesh` con i casi `no_color` di `TestRenderColors`; `list_no_color` (app) con i casi di `TestAddIcon_ConfiguredColor` e del `TestFormat` di `lister` | PASS | 256 test, clippy 0 warning, WASM 2 983 180 byte; 2 mutazioni (`-n` ignorato, `render_colors` senza `no_color`) fanno fallire 1 e 2 test |
| 2026-10-22 | dal vivo F11 | `bun <scratchpad>/f11-live.mjs`: `list -i` contro `list -in`, `--icons --no-color`, `-n` senza `-i`, `--format` con `{fg:…}` e `{name}`, colore sconosciuto, `-jn` | PASS | 11 controlli; `list -in` = `list -i` senza i codici ANSI, nessun byte ESC |
| 2026-10-22 | unit test F12 | `list_icons_exclude` (app): sorgenti senza glifo con `{source}\|{name}`; forme `=` e ripetuta, maiuscole, `tmux` su vive ed EXITED, `dead`, `tmuxinator`, nome sconosciuto, `-n`, senza `-i`, `-j`, valore mancante | PASS | 257 test, clippy 0 warning, WASM 2 983 998 byte; 2 mutazioni (`icon_excluded` sempre falso, `dead` senza `tmux`) fanno fallire il test |
| 2026-10-22 | dal vivo F12 | `bun <scratchpad>/f12-live.mjs` | PASS | 11 controlli su tutte e 4 le sorgenti vive; regressioni `f11-live.mjs` (11) e `f8-live.mjs` (26) PASS |
