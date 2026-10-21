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

## 2026-10-21 — Test unitari di config, paths, naming (parte orchestratore), history

- **Comando**: `cargo test -q` (nativo) e `cargo clippy -q --all-targets`.
- **Esito**: PASS, 30 test (config 15, paths 6, naming 3, history 4, + 2 dopo l'aggiunta di
  `/cache/paths`); clippy senza warning. `cargo wasm` compila (1,05 MB, moduli non ancora usati).
- **Note**: test portati da `configurator_test.go`, `home_test.go`, `wildcard_test.go` di sesh.
