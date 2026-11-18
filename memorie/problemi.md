# Problemi incontrati

Formato: un problema per sezione, con ID progressivo `Pn`. Stato: `APERTO`, `RISOLTO`,
`AGGIRATO` (workaround attivo).

## P1 — Target `wasm32-wasip1` assente (RISOLTO)

- **Sintomo**: `rustc --print sysroot` = `/usr`; in `/usr/lib/rustlib/` c'è solo
  `x86_64-unknown-linux-gnu`. Senza target WASI il plugin non compila in `.wasm`.
- **Causa**: Rust è installato dal pacchetto Arch `rust`, non da rustup. I target WebAssembly
  sono nel pacchetto separato `rust-wasm` (extra, versione 1:1.99.1-1, uguale a `rustc`).
- **Soluzione**: l'utente esegue `sudo pacman -S rust-wasm` (sudo chiede la password).
- **Esito**: l'utente ha installato `rust-wasm` il 2026-10-21; `cargo wasm` produce `zesh.wasm`.
- **Impatto**: bloccava solo la build WASM. `cargo test` nativo funziona: da zellij-tile 0.45.0
  le funzioni host sono stub no-op sui target nativi.

## P2 — Nessun terminale headless per i test dal vivo (RISOLTO)

- **Sintomo**: non c'è `DISPLAY` né `WAYLAND_DISPLAY`; kitty è installato ma non può aprire
  finestre; `tmux` manca.
- **Causa**: la sessione gira senza ambiente grafico.
- **Esito**: l'utente ha installato tmux 3.8; harness `scripts/zt.sh` (decisioni.md D6).
- **Soluzione prevista**: `tmux` come terminale headless (chiesto all'utente). Alternativa:
  harness Python con `pexpect` + `pyte` (python 3.13 da mise). Le sessioni zellij in background
  (`zellij attach --create-background`) non hanno client: non bastano per testare
  `switch_session`.

## P3 — `dump-screen` vuoto sui pannelli plugin (AGGIRATO)

- **Sintomo**: `zellij action dump-screen --pane-id plugin_3` restituisce uno schermo vuoto,
  mentre il pannello mostra il testo del plugin.
- **Causa**: (da verificare nel sorgente) `dump-screen` legge la griglia dei pannelli terminale;
  i pannelli plugin non la espongono allo stesso modo.
- **Workaround**: leggere lo schermo con `tmux capture-pane` (`scripts/zt.sh screen`).
- **Nota**: `scripts/zt.sh wait` deve cercare un testo del contenuto, non del titolo del
  pannello: il titolo contiene il path del .wasm (quindi anche "zesh").

## P4 — La cwd passata alle API viene tradotta nella sandbox (AGGIRATO)

- **Sintomo**: esperimento E3, `switch_session_with_cwd(Some("zesh-test-p3"), Some("/tmp"))`:
  la shell parte in `~/.claude/tmp/zt/tmp/zellij-1001` invece che in `/tmp`.
- **Causa**: `translate_plugin_path` (`zellij-server/src/plugins/zellij_exports.rs:142`) traduce
  i path che iniziano con `/host`, `/data`, `/cache`, `/tmp` e i path relativi nelle cartelle
  della sandbox del plugin; gli altri path assoluti passano invariati. Se `cwd` è `None`, il
  server usa la cwd del plugin (`zellij_exports.rs:2980`).
- **Rischio**: progetti reali sotto `/data/…`, `/tmp/…`, `/host/…`, `/cache/…` finirebbero nella
  cartella sbagliata.
- **Workaround verificato (E6a, E6b)**: mettere la cwd assoluta dentro il layout KDL generato
  (`layout { cwd "…" … }`): il KDL non passa da `translate_plugin_path`. In E2 la tab con
  `cwd="/tmp"` nel KDL è partita davvero in `/tmp`. E6a: `layout { cwd "/tmp" pane }` con cwd API
  `None` → shell in `/tmp` reale. E6b: stessa cosa con cwd API diversa → vince la cwd del KDL.

## P5 — CLI zellij da `run_command`: cwd ignorata e `write-chars` senza effetto (AGGIRATO)

- **Sintomo**: esperimento E4: `zellij attach --create-background NOME options --default-cwd P`
  crea la sessione ma la shell parte nella cartella temporanea del server; poi
  `zellij -s NOME action write-chars "…"` (sessione senza client) non scrive niente.
- **Workaround**: non usare la CLI per creare sessioni; usare
  `switch_session_with_layout` con layout generato (decisioni.md D7).

## P6 — `zellij pipe` dalla CLI non termina (RISOLTO: era lo stdin)

- **Sintomo**: `zellij -s S pipe --plugin file:… --name N -- payload` restava bloccato (rc 124
  dopo `timeout 15`), anche se il plugin riceveva il messaggio e chiamava
  `unblock_cli_pipe_input(id)` con l'id di `PipeSource::Cli(id)` (uso corretto).
- **Causa** (`zellij-client/src/cli_client.rs:136-176`): se lo stdin NON è un terminale, dopo
  l'unblock la CLI legge altre righe dallo stdin; lo stdin dell'ambiente agente è una pipe che
  resta aperta, quindi `read_line` aspetta per sempre. Con uno stdin terminale la CLI esce
  subito dopo l'unblock (`process::exit(0)`).
- **Soluzione**: negli script usare `zellij pipe … -- payload < /dev/null`: a EOF la CLI manda
  un ultimo messaggio con `payload = None` ed esce.
- **Regola per zesh**: `pipe()` ignora i messaggi CLI con `payload` `None` (ma li sblocca), e
  chiama sempre `unblock_cli_pipe_input` dopo aver gestito un messaggio CLI.

## P7 — Il modulo WASI riceve tutto l'ambiente del server, segreti compresi (MITIGATO)

- **Causa radice**: `WasiCtxBuilder::inherit_env()` in `plugin_loader.rs:446`.
- **Fatto**: `std::env::vars()` dentro il plugin restituisce tutte le variabili del server
  Zellij (`HOME`, `SHELL`, `XDG_*`, `ZELLIJ_SESSION_NAME`, … e anche chiavi API).
- **Incidente**: la sonda ha stampato l'intero ambiente nel pannello e nel log: una chiave API
  dell'utente è finita in log locali e nell'output della sessione. La rimozione dei log è in
  coda per l'approvazione dell'utente (guardia "Blast Radius"); la sonda ora stampa solo
  `HOME`, `SHELL`, `ZELLIJ_SESSION_NAME`, `XDG_CONFIG_HOME`. Consigliato all'utente di ruotare
  la chiave.
- **Regola per zesh**: mai registrare o mostrare l'ambiente; leggere solo le variabili che
  servono (`HOME`, `XDG_CONFIG_HOME`, `SHELL`).

## P8 — Se il render supera le righe del pannello, il contenuto scorre (REGOLA)

- **Sintomo**: la sonda stampava una riga lunghissima: il pannello ha fatto scorrere l'output
  e la prima riga (`PROBE READY`) è sparita.
- **Regola per zesh**: `render(rows, cols)` non stampa mai più di `rows` righe e tronca ogni
  riga a `cols` colonne (larghezza Unicode).

## P9 — Nomi di sessione con `/` scartati in silenzio (REGOLA)

- **Fatto**: `switch_session` con un nome che contiene `/` registra solo
  `log::error!("Session names cannot contain '/'")` e non cambia sessione
  (`zellij_exports.rs:2971`).
- **Conseguenza**: i nomi in stile sesh (`repo/subdir`, `dir_length > 1`) vanno convertiti
  prima di creare o cercare una sessione Zellij.

## P10 — `Ctrl o`, `Ctrl p`, `Ctrl n` non arrivano al plugin (AGGIRATO)

- **Sintomo** (F4, S11): `ctrl+o` non apre la preview; Zellij passa in modalità SESSION.
- **Causa**: il preset di default lega in normal mode `Ctrl b g h n o p q s t`
  (`zellij setup --dump-config`); un tasto legato non arriva mai al plugin in focus.
- **Soluzione**: `tab` apre e chiude la preview (D18); `ctrl+o` resta per il preset
  `unlock-first`. Per muoversi restano `↑`/`ctrl+k` e `↓`/`ctrl+j`.

## P11 — La pipe CLI non raggiunge il picker aperto da `LaunchOrFocusPlugin` (LIMITE)

- **Sintomo** (F4, S8b): con il picker aperto, `zellij pipe --plugin zesh -- "connect x"` avvia
  una seconda istanza (log: `Loaded plugin … zesh.wasm`, poi `Bye from plugin 4`); il picker
  resta aperto nella sessione lasciata.
- **Causa**: `LaunchOrFocusPlugin` aggiunge `caller_cwd` (cwd del pannello in focus) alla
  configurazione (`dump-layout` lo mostra); l'identità è URL + configurazione
  (`wasm_bridge.rs:1664-1683`), quindi picker e pipe hanno identità diverse.
- **Conseguenza**: ogni pipe è gestita da un'istanza nascosta tutta sua, che si chiude dopo la
  risposta. Il caso "picker aperto + pipe" lascia il picker aperto: limite documentato nel
  README. Il punto F4 della critica ("ogni istanza riceve il messaggio") non vale per il picker.

## P12 — Pipe verso una sessione senza client: la prima pipe aspetta per sempre (LIMITE)

- **Sintomo** (F4): `zellij -s <sessione senza client> pipe --plugin zesh -- …` non risponde
  (`timeout` → rc 124); log: `Action CliPipe did not complete within 1s timeout`, nessun
  `Loaded plugin`.
- **Causa** (corretta il 2026-10-23 con P24): Zellij carica il plugin, ma perde la pipe che lo
  ha caricato, perché rigioca i messaggi in cache solo ai client connessi. La causa scritta in
  F4 ("Zellij non carica il plugin") era sbagliata: il log di debug di P24 mostra `load`.
- **Conseguenza**: la pipe si usa dalla sessione corrente (dove c'è il client). Dalla seconda
  pipe zeshij risponde (D31). README: usare `timeout` negli script che puntano ad altre
  sessioni.

## P13 — Sessioni EXITED: serve un quit dopo una serializzazione (FATTO DI ZELLIJ)

- **Fatto**: `kill_sessions` e `zellij kill-session` cancellano `session_info/<nome>`
  (`sessions.rs:355`, `zellij_exports.rs:3004`): una sessione uccisa non diventa EXITED. Il
  quit cancella solo `session-metadata.kdl` (`background_jobs.rs:714-726`); la sessione resta
  resuscitabile solo se `session-layout.kdl` esiste. L'intervallo di serializzazione di default
  è 60 s (`DEFAULT_SERIALIZATION_INTERVAL`, `background_jobs.rs:124`), non 1 s come dice la
  documentazione; senza client il layout non viene scritto.
- **Per i test**: `serialization_interval 1` nella config di test e `zellij action
  save-session` prima del `Ctrl q`.
- **Conseguenza per zesh**: `ctrl+x` su una sessione viva la toglie per sempre (anche in sesh
  `kill-session` è definitivo); la conferma lo dice già ("Kill session?").

## P14 — Due `Escape` di fila diventano un tasto solo (TEST)

- **Sintomo** (F4): `scripts/zt.sh keys Escape Escape` svuota la query ma non chiude il picker;
  il `Alt s` seguente rimette in focus l'istanza vecchia, con la config vecchia.
- **Causa**: il parser di input legge `ESC ESC` ravvicinati come un solo tasto.
- **Regola per i test**: un `Escape` per comando, con una pausa tra i due.

## P15 — Un revisore "in sola lettura" ha scritto nel repository (PROCESSO)

- **Sintomo** (F6): durante la review, `src/config.rs` ha avuto per poco un modulo
  `review_go` aggiunto da un revisore, contro le istruzioni.
- **Causa**: l'agente `trinity:reviewer` ha Bash, quindi può scrivere file anche se il ruolo
  è di sola lettura.
- **Fix**: controllato `git diff` dopo il workflow; working tree tornato pulito prima dei fix.
- **Regola**: dopo ogni agente che ha Bash, controlla `git status` e `git diff`; per gli
  esperimenti chiedi una copia del crate fuori dal repository (come il benchmark di D19).

## P16 — Sessioni senza client: nessuna tab attiva, `write-chars` non arriva (FATTO DI ZELLIJ)

- **Sintomo** (F5.3): in una sessione creata con `attach --create-background` tutte le
  `TabInfo` hanno `active false`; `zellij -s <s> action write-chars` non scrive nel pannello.
- **Causa**: `active` = una tab guardata da almeno un client (`screen.rs:5263`); l'input
  passa da un client. Il pannello `is_focused` di ogni tab invece resta nei metadati.
- **Conseguenza**: `capture_pane` usa la prima tab quando nessuna è attiva (D20). Per i test
  dal vivo il testo noto va messo con un layout (`attach --create-background <s> options
  --default-layout <file.kdl>`) o con `action new-pane -- <cmd>`, non con `write-chars`.

## P17 — L'ambiente di test leggeva i layout reali dell'utente (TEST)

- **Sintomo** (F5.4): `available_layouts` delle sessioni di test conteneva `zsh`, un layout di
  `~/.config/zellij/layouts`, anche con `ZELLIJ_CONFIG_DIR` isolato.
- **Causa**: senza `layout_dir` nella config Zellij cerca i layout anche nella cartella di
  default dell'utente.
- **Fix**: `scripts/zt.sh` scrive `layout_dir "$ZELLIJ_CONFIG_DIR/layouts"` e il layout di test
  `zt-lay.kdl`. Il file dell'utente non è mai stato cambiato (solo letto con `ls`).

## P18 — Primo secondo di una sessione: `get_session_list` non ha la sessione corrente (FATTO DI ZELLIJ)

- **Sintomo** (F6 bis, dal vivo): `zt.sh start` e subito `pipe "connect zt-builtin"`
  (`layout = "compact"`): la sessione nasce con il layout di default. Con la sessione avviata da
  qualche secondo lo stesso comando dà la `compact-bar`.
- **Causa**: `get_session_list` legge le sessioni da disco (`read_live_session_states`) e mette
  `available_layouts` solo sulla sessione corrente se il suo `session-metadata.kdl` esiste già
  (`background_jobs.rs:799-820`); il file arriva entro circa 1 s. Senza lista zesh mandava
  `compact` come `File`, che Zellij non trova (D22.1).
- **Fix**: nomi built-in fissi quando la lista è vuota (D22.2); prova dal vivo ripetuta con la
  pipe subito dopo l'avvio: `compact-bar` presente. La sessione corrente resta nota da
  `ModeUpdate`. Limite rimasto: in quel secondo `list` e `list -T` possono non mostrare la
  sessione corrente e i layout (README).

## P19 — Il payload di `zellij pipe` è un solo argomento: gli esempi del README erano sbagliati

- **Sintomo** (Fase 8): `zellij pipe --plugin zesh -- connect x` →
  `error: unexpected argument 'x' found`. Il README di F7 aveva questi esempi senza virgolette.
- **Causa**: `CliAction::Pipe { payload: Option<String> }` (`zellij-utils cli.rs:683`): clap
  accetta un solo posizionale. Le prove dal vivo funzionavano perché `zt.sh pipe` passa
  `-- "$2"`.
- **Fix**: README con il payload tra virgolette (`-- "connect ~/x"`); `--format` prende il
  resto del payload (D23.5).

## P20 — Pipe simultanee: la seconda usa l'istanza e la cartella della prima (FATTO DI ZELLIJ)

- **Sintomo** (F8.7, dal vivo): `root .` da `alpha` e, 20 ms dopo, `root .` da `beta` →
  entrambe `alpha`, 5 prove su 5; in sequenza `beta`.
- **Causa**: Zellij consegna una pipe all'istanza viva con la stessa identità (URL +
  configurazione). La cwd del plugin è quella della pipe che l'ha avviata (`CliPipe.cwd`,
  `zellij-utils actions.rs:1953`) e `PipeMessage` non porta la cwd. Con altre pipe in coda
  l'istanza non si chiude dopo la prima risposta (`answer`), quindi serve le successive con la
  cwd della prima.
- **Fix**: `mkdir` e `root` rifiutano un path relativo di una pipe che non ha avviato l'istanza
  (D24.4). Dal vivo la `mkdir f8-rel` simultanea da `beta` risponde con l'errore e non crea
  cartelle. Limite rimasto: `connect` con un path relativo (README, "Limiti noti").

## P21 — `git push` su HTTPS senza credenziali (AMBIENTE)

- **Sintomo** (F9.4): `git push -u origin main` →
  `fatal: could not read Username for 'https://github.com': Device o indirizzo non esistente`.
  Anche `git ls-remote origin` fallisce: il repository è privato.
- **Causa**: l'helper generico di git è `cache` (credenziali solo in memoria) e non ha
  credenziali per `https://github.com`; la shell dell'agente non ha un terminale per chiederle.
  `gh` invece è autenticato (`ichelema`, scope `repo`).
- **Workaround** (primo push): il token di `gh` solo nel comando, senza cambiare la config di
  git: `git -c credential.helper= -c 'credential.helper=!gh auth git-credential' push`.
- **Fix** (2026-10-22): l'utente ha eseguito
  `GH_PATH="$HOME/.local/share/mise/shims/gh" gh auth setup-git`, con il backup
  `~/.gitconfig.bak`. Il classificatore della modalità automatica blocca l'agente su
  `~/.gitconfig` ("Account & Standing-Rule Changes"). `~/.gitconfig` ha ora, per
  `https://github.com` e `https://gist.github.com`, una riga `helper =` vuota (azzera gli helper
  generici) e `helper = !/home/ichelema/.local/share/mise/shims/gh auth git-credential`.
  `git push` e `git ls-remote` funzionano senza workaround.
- **Perché `GH_PATH`**: senza, `gh` scrive il path risolto
  `~/.local/share/mise/installs/gh/2.102.0/gh_2.102.0_linux_amd64/bin/gh`, che sparisce quando
  mise rimuove la 2.102.0. Lo shim di mise ha un path stabile e funziona anche da `/`.

## P22 — La chiusura di `zellij pipe` non arriva al plugin (FATTO DI ZELLIJ)

- **Sintomo** (F13, nel sorgente di Zellij 0.45.1, prima di portare `preview -w`): una watch in
  streaming deve sapere quando la CLI esce (Ctrl-C, oppure fzf che passa a un'altra riga).
- **Causa**: quando un client si stacca, `remove_client` (`zellij-server/src/lib.rs:683-685`)
  toglie le sue pipe senza avvisare il plugin. zellij-utils e zellij-tile non hanno un evento
  `PipeClosed`.
- **Output verso una pipe chiusa**: il server lo manda a tutti i client
  (`zellij-server/src/lib.rs:1330-1360`). Il client da terminale lo riduce a
  `CliPipeOutput((), ())` (`zellij-client/src/lib.rs:220`). La CLI di un'altra pipe scrive solo
  l'output con il proprio `pipe_id` (`zellij-client/src/cli_client.rs:177-187`). Quindi nessun
  testo arriva al terminale sbagliato.
- **Conseguenza**: `preview -w` stampa un solo frame (D29.4). Se fzf ferma una preview ancora
  in corso, la risposta si perde senza danni e l'istanza nascosta si chiude come sempre.

## P23 — La CLI di Zellij a volte non trova la sessione (FATTO DI ZELLIJ)

- **Sintomo** (F13, dal vivo): 60 `zellij -s zt-f13r pipe --plugin zeshij -- "preview zt-laysess"`
  in sequenza → 2 risposte vuote, con `There is no active session!` su stderr. In un secondo
  giro: 0 casi su 80 `action query-tab-names`, 80 `preview` e 80 `list -T`; un `list -T` ha
  risposto vuoto senza messaggio (forse i metadati della sessione, P18: non verificato).
- **Causa**: il messaggio viene da `send_action_to_session` (`src/commands.rs:411`), prima che
  la pipe parta: `get_active_session` non trova sessioni vive. `assert_socket`
  (`zellij-utils/src/sessions.rs:148-170`) manda `ConnStatus` e considera morta la sessione se
  la risposta non è `Connected`. Il server risponde dal suo ciclo principale
  (`zellij-server/src/lib.rs:1617-1620`). Causa precisa non trovata.
- **Workaround**: ripetere il comando (README, "Limiti noti"). Il plugin non può evitarlo,
  perché la pipe non gli arriva.

## P24 — Istanza caricata senza client: il permesso si perde e le pipe dopo restano appese (RISOLTO, D31)

- **Sintomo** (tour, 2026-10-23): in `alpha`, con il client dell'utente, `zeshij last` blocca
  il prompt. Prima erano partite due pipe `zellij -s alpha pipe …`, mentre `alpha` non aveva
  client. Riprodotto in isolamento con `<scratchpad>/stuck-repro.mjs`: dopo una pipe verso
  `zt-b` senza client, `list -t` e `last` verso `zt-b` restano appesi (rc 124) anche quando il
  client arriva.
- **Log di debug** (`eprintln!` temporanei in `main.rs`, non committati): l'istanza di `zt-b`
  riceve `load` (`get_plugin_ids()`: `client_id: 1`) e poi le pipe, mai `PermissionRequestResult`
  né `ModeUpdate`. La prima pipe non arriva mai; la seconda arriva subito.
- **Causa** (sorgente di Zellij 0.45.1):
  1. Durante il caricamento il plugin è in `cached_events_for_pending_plugins`: `update_plugins`
     e `pipe_messages` mettono in cache eventi e pipe (`wasm_bridge.rs:882-1000`, `:1108-1218`).
  2. Con il permesso già salvato, `request_permission` manda subito `PermissionRequestResult`
     (`zellij_exports.rs:903-931`). Il gestore lo mette in cache e chiama `apply_cached_events`
     (`plugins/mod.rs:774-800`).
  3. `apply_cached_events_and_resizes_for_plugin` (`wasm_bridge.rs:1498-1530`) toglie la cache e
     la rigioca solo ai client connessi. Senza client la cache si perde: la prima pipe e il
     permesso.
  4. L'istanza resta viva e fuori dalla cache: le pipe dopo le arrivano subito, ma `App` resta
     non pronta (`perm == Unknown`) e le tiene in coda per sempre.
- **Soluzione**: D31, una nuova `request_permission` dopo 0,25 s. Dal vivo: seconda pipe verso
  `zt-b` senza client rc 0 in 286 ms; con il client `list -t` in 276 ms e `last` in 38 ms.
- **Resta**: la prima pipe verso una sessione senza client si perde (P12). Un'istanza già ferma
  in una sessione aperta usa il `.wasm` vecchio fino alla chiusura della sessione.

## P25 — `change_floating_panes_coordinates` sull'ultimo pannello tiled chiude la sessione (FATTO DI ZELLIJ, evitato con D32)

- **Sintomo**: con un mutante senza il guard floating, `zellij action launch-or-focus-plugin
  --in-place zeshij` e `[tui] width = 90` chiudono la sessione di test. La CLI risponde poi
  `There is no active session!`, e il server tmux di `zt.sh` esce con Zellij.
- **Causa** (sorgente di Zellij v0.45.1, `zellij-server/src/tab/mod.rs`,
  `Tab::change_floating_pane_coordinates`): se il pannello non è floating, Zellij lo estrae
  dalla tiling quando `get_selectable_tiled_panes().count() <= 1`. Il commento dice il
  contrario: non estrarre l'ultimo pannello tiled, perché il tab si chiuderebbe. Con il picker
  aperto in place, il picker è l'unico pannello tiled selezionabile: il tab si chiude e la
  sessione, con un solo tab, esce. Nel log: `screen.rs:7243: a non-fatal error occurred`,
  poi `wasm main thread exits`.
- **Soluzione**: D32.3. `ResizePane` agisce solo se `get_pane_info` dice floating. Dal vivo:
  in place il pannello resta tiled 160x43 e la sessione resta viva.

## P26 — `dump-screen` unisce le righe ridistribuite dopo un resize (FATTO DI ZELLIJ, documentato)

- **Sintomo**: nella preview due righe del pannello compaiono su una riga sola, per esempio due
  righe del prompt di p10k. Dopo lo split di un pannello largo 160 colonne, `dump-screen` del
  pannello di sinistra (80 colonne) dà una riga di 214 caratteri.
- **Causa**: Zellij ridistribuisce le righe lunghe quando il pannello si stringe e le segna come
  "a capo". `dump-screen` unisce ogni riga "a capo" alla precedente e non salva le celle vuote in
  fondo alla riga: dal testo non si può ritrovare il punto di separazione.
- **Soluzione**: nessuna nel plugin. La riga unita sparisce quando il programma riscrive quelle
  righe: dopo `clear` la stessa riga è di 78 caratteri (provato nel server isolato). README,
  sezione del picker.

## P27 — Il layout dato al client vale anche per le sessioni create dopo uno switch (FATTO DI ZELLIJ)

- **Sintomo** (2026-10-31, prototipo del relay per D35): `zellij --session B
  --new-session-with-layout relay.kdl`; il relay, unico pannello di B, manda `connect <dir>`.
  La sessione nuova parte con lo stesso layout: il relay riparte lì, finisce, chiude il suo unico
  pannello e chiude la sessione di destinazione. Il bridge resta vivo senza client.
- **Causa**: le opzioni del client (il layout di `-n`) restano nel client, e Zellij le usa per
  la sessione che lo switch crea. Visto dal vivo, non verificato nel sorgente di Zellij.
- **Conseguenza**: il bridge di D35 parte con `zellij attach -c` e il layout di default; il
  client che fa lo switch non porta mai un layout proprio.

## P28 — Il bridge entra nello storico, in `paths` e in zj-radar (RISOLTO nel plugin, F19.6)

- **Sintomo** (2026-10-31): dopo i prototipi di D35, nella cache del plugin **reale**
  (`~/.cache/zellij/file:…/zeshij.wasm/plugin_cache/`) `history` aveva solo 5
  `zeshij-bridge-*` e `zprobe-target`, e `paths` aveva `zprobe-target`; zj-radar aveva 11 file
  di presenza delle sessioni di prova.
- **Causa**: lo switch partito dal bridge registra la sessione lasciata (`RecordHistory`), e la
  sessione creata registra il suo path (`RecordPath`).
- **Pulizia fatta**: backup `history.bak` e `paths.bak` accanto ai file; `history` svuotato
  (prima dei test era vuoto: il limite è 50 e c'erano solo le 6 righe dei test); riga
  `zprobe-target` tolta da `paths`; `obsidian → /Dati/Obsidian` lasciata (scritta dal test del
  picker, dato corretto); presenze di zj-radar spostate in
  `~/.claude/tmp/zeshij-test-cleanup-20261031/zj-radar/`.
- **Soluzione** (F19.6, D36.16): il plugin toglie i bridge da lista e picker e non li scrive
  in storico e `paths`; 3 test, 4 mutazioni prese. Le presenze di zj-radar non dipendono da
  zeshij: il binario riduce il problema rimuovendo il bridge subito.

## P29 — std lascia la maschera dei segnali ai figli e dopo `exec` (FATTO DI RUST)

- **Fatto** (2026-10-31, rustc 1.92.0, test temporaneo in `cli/tests/`): con SIGINT e SIGHUP
  bloccati nel thread principale, `SigBlk` vale `0000000000000003` nel processo, in un figlio di
  `Command::output()`, in un figlio con `pre_exec` e dopo `CommandExt::exec`.
- **Conseguenza**: il binario non blocca i segnali per gestirli con `sigwait`: il client
  fantasma, il client visibile e lo `zellij attach` finale non sentirebbero SIGHUP. Usa un
  handler con self-pipe (D36.10).

## P30 — Il fantasma sopravviveva alla morte del binario (RISOLTO)

- **Sintomo** (C10, 2026-10-31): dopo `kill -9` del binario il client fantasma resta vivo,
  anche dopo la rimozione del bridge.
- **Causa**: `openpty(3)` crea master e slave senza `O_CLOEXEC`. Il fantasma ereditava anche il
  master del suo PTY: il master non si chiudeva mai e il fantasma non riceveva SIGHUP.
- **Fix**: `open_pty` mette `FD_CLOEXEC` su entrambi (unit test `the_pty_ends_are_not_inherited`).
  Dal vivo: il fantasma muore con il binario e il comando dopo rimuove il bridge orfano.
- **Nota**: un client di Zellij il cui server non c'è più ignora SIGTERM (provato sul fantasma
  rimasto): per questo `stop_ghost` manda SIGKILL dopo 1 s.

## P31 — `zellij --session X action …` con X non viva esce con 0 (FATTO DI ZELLIJ, aggirato)

- **Sintomo** (C5): fuori da Zellij `zeshij last` stampa
  `Session 'zeshij-bridge-…' not found. The following sessions are active:` ed esce con 0.
- **Causa** (`src/commands.rs` di Zellij, `send_action_to_session`, ramo `ActiveSession::Many`;
  `zellij-utils/src/sessions.rs:367-401`): se la sessione chiesta non è viva e altre lo sono,
  Zellij stampa il messaggio su stderr, poi l'elenco delle sessioni su stdout con
  `list_sessions`, che esce con 0. Il binario contava le righe dell'elenco come client del
  bridge non ancora pronto, e mandava la pipe troppo presto. Senza sessioni vive Zellij risponde
  invece `There is no active session!` con 1 (per questo C3 passava).
- **Fix**: D36.19, in `zellij_once`; test `a_session_that_is_not_live_is_an_error`, mutazione presa.

## P32 — Prove dal vivo: a volte il binario non scrive nulla per più di 15 s (RISOLTO lato zeshij: difetto di Zellij)

- **Sintomo** (F19.8, 2026-10-31): in 3 giri completi su circa 8, uno scenario ha trovato il
  terminale vuoto dopo 15 s: C9 (entrambi i comandi `the bridge session … didn't start`), C12
  (due volte: la sessione `sub2` nasce dopo più di 15 s) e C6 (picker assente). Da soli gli
  scenari passano (C9 5 su 5, C6 8 su 8, C12 3 su 3); gli ultimi 2 giri completi: 59 PASS su 59.
- **Misure**: con le stampe temporanee dei tempi, le fasi del binario durano 271 ms in tutto
  (sweep 2 ms, client nel bridge 82 ms, risposta 136 ms, arrivo 214 ms): il ritardo è prima o
  fuori dal binario. `list-sessions` subito dopo un `kill-session` risponde in 3 ms.
- **Ipotesi non verificate**: una chiamata alla CLI di Zellij appesa su un server che sta
  chiudendo (il bridge appena rimosso); prima del fix di `zt.sh`, la chiusura dell'ultima
  sessione tmux faceva uscire il server tmux mentre `new-session` si collegava (corretto con la
  sessione `keep`).
- **Diagnosi pronta**: `f19-live.mjs` stampa a ogni FAIL la coda dei byte grezzi, l'albero dei
  processi del pannello `c` con `wchan` e i server `zellij --server` vivi.
- **Ipotesi del revisore R10** (meccanismo nel sorgente di Zellij 0.45.1, non provato dal vivo):
  dopo `KillSession` il server esce dal ciclo principale ma il thread `server_listener` accetta
  ancora connessioni; il socket sparisce solo dopo i `join` dei thread (il thread dei plugin
  aspetta fino a 3 s, `EXIT_TIMEOUT`). Ogni comando `zellij` (anche `attach --create`) sonda
  tutti i socket con `ConnStatus` senza timeout: finché quel server non esce, ogni chiamata
  aspetta. Con due binari in parallelo (C9) ognuno può bloccarsi sul bridge dell'altro.
- **Mitigazioni** (review, D36.20): sonde da 2 s con un tentativo, attesa del fantasma 15 s,
  picker che aspetta finché il client visibile vive. Dopo i fix: 2 giri completi 59 PASS su 59.
- **Causa trovata** (2026-10-31, diagnosi di `f19-live.mjs` e log di Zellij): un **panic del
  server** appena avviato, `zellij-server/src/lib.rs:1462:26` (`Option::unwrap()` su `None`),
  38 volte nel log di test. Ogni comando `zellij` sonda tutti i socket (`get_sessions` →
  `assert_socket`, `ConnStatus`); alla chiusura di quella connessione il thread di route manda
  `RemoveClient` (`route.rs:2941`). Se il server non ha ancora ricevuto `FirstClientConnected`,
  `session_data` è `None` e `RemoveClient` va in panic. Il client che aveva lanciato il server
  riprova a collegarsi ogni 50 ms per sempre (`connect_to_server`, `os_input_output.rs:297-310`):
  terminale vuoto, nessun errore. Colto sul fatto: `zellij attach --create zeshij-bridge-…` in
  `hrtimer_nanosleep` da 15 s, nessun server del bridge vivo; in C5 il server di `beta` muore
  1 ms dopo l'avvio, sondato dallo script di prova.
- **Fix** (D36.22): bridge creato con `attach --create-background` (il primo messaggio viaggia
  nella stessa connessione); nessuna chiamata `zellij` del binario mentre un socket ha meno di
  300 ms (`wait_for_quiet_servers`, al massimo 3 s; il bridge della run è esente); dopo
  `creating session X` la prima sonda aspetta che il socket di X esista. Lo script di prova
  aspetta allo stesso modo prima delle sue sonde.
- **Esito**: 3 giri completi 59 PASS su 59, **0 panic** nel log durante i giri; C9 5 su 5.
- **Resta** (fuori da zeshij): qualunque altro comando `zellij` lanciato nel primo istante di
  una sessione nuova può ucciderla (anche dal picker, quando l'utente sceglie una sessione nuova
  mentre il thread del picker sonda: rischio ridotto, non nullo). Difetto da segnalare a Zellij.

## P33 — I bridge compaiono nella barra di zj-radar delle altre sessioni (RISOLTO, D36.24)

- **Contesto** (2026-10-31): l'utente usa zj-radar 0.11.0 (barra RADAR nel layout `zsh`, PC e
  VPS). Ogni barra scrive un file di presenza `zj-radar.presence.<pid>.json` nella cache dei
  plugin e legge quelli delle altre sessioni; una sessione senza aggiornamenti è attenuata dopo
  90 s e rimossa dopo 300 s (docs `using.md`, `producers.md`). Non c'è un'opzione per escludere
  sessioni (`configuration.md`).
- **Causa**: il bridge usa il layout predefinito (P27), quindi carica anche RADAR, che scrive la
  presenza del bridge. La presenza resta dopo la rimozione del bridge.
- **Prova** (server isolato, `ZT=~/.claude/tmp/zr`, layout `default.kdl` con RADAR, script
  `radar-bridge.sh` nello scratchpad della sessione): dopo un `zeshij list -c` fuori da Zellij
  esiste `zj-radar.presence.*.json` con `zeshij-bridge-881511-82456`; dopo circa 40 s la barra
  di `main` mostra la riga `zeshij-bridge-881511-82456`, ancora presente a 70 s; il bridge non è
  in `list-sessions`.
- **Rischio**: una riga per ogni comando `zeshij` dato fuori da Zellij, per 5 minuti. Un clic
  sulla riga (o `session-next`) cambia sessione verso un nome che non esiste. Non provato: se
  Zellij crea una sessione con quel nome, lo sweep del comando `zeshij` successivo la tratta come
  bridge orfano (PID morto) e la chiude.
- **Stesso meccanismo sulla VPS** (non un difetto di zeshij): dopo un `kill-all-sessions` la barra
  di una sessione nuova mostra le sessioni appena chiuse; il passaggio a una di quelle la
  riapre (EXITED → ripristinata). Visto il 2026-10-31 con `inventive-magpie` e `didactic-goose`.
- **Strade possibili**: rimuovere dal binario il file di presenza del bridge dopo la rimozione
  (dipende dal formato interno di zj-radar); chiedere a zj-radar di ignorare le sessioni assenti
  dall'elenco di Zellij (`SessionUpdate`); documentare il limite nel README.
- **Fix** (strada 1, scelta dall'utente; D36.24): `forget_radar` dopo la rimozione del bridge.
  Prova nello stesso ambiente isolato: RADAR del bridge partito (file `zj-radar.923155.*`), file
  di presenza del bridge assente subito dopo, barra di `main` senza il bridge a 30 e 70 s
  (con il binario vecchio la riga compariva dopo circa 40 s).

## P34 — Con Zellij 0.46 il CLI aspetta 10 s dopo `creating session` (RISOLTO, D39.1)

- **Sintomo** (review R19, 2026-11-17): fuori da Zellij ogni `connect` o `mkdir` che crea una
  sessione dura più di 10 s.
- **Causa**: Zellij 0.46 chiama il socket di una sessione nuova con un id esadecimale di 12
  caratteri (`zellij-utils-0.46.0/src/consts.rs`, `new_session_socket_path_in` →
  `sessions::register_session`); la mappa nome → id è in `session_index.sqlite`, nella cache di
  Zellij. Una sessione resuscitata conserva il suo id. Il CLI aspettava
  `sockets().join(<nome>)`, che non nasce mai: l'attesa durava tutti i 10 s di `SWITCH_WAIT`.
  Anche l'esenzione del bridge in `wait_for_quiet_servers` confrontava il nome. In più 0.46 crea
  accanto a ogni socket un file `.<id>.lock`, 1 ms prima del socket: contato come socket, faceva
  ripiegare `create_bridge` sul nome e teneva l'attesa di 300 ms (visto con `strace`: 293,7 ms
  di pausa prima del fantasma).
- **Prova** (2026-11-17, VPS `ov-beb073`, Zellij 0.46.0, server isolato di `zt.sh`, script
  `f221-live.sh` nella scratchpad della sessione `16be7298`): prima del fix 11,4 s per
  `connect <cartella nuova>` (2 su 2); socket `11f984cdf673` e `28fc6b270a63`.
- **Fix** (D39.1): confronto dei nomi dei socket prima e dopo; solo i file di tipo socket.
- **Esito**: dopo il fix 1,7–1,8 s (3 su 3, due giri), client nella sessione, 0 bridge
  rimasti, 0 panic; con `strace` il fantasma parte 34 ms dopo il server del bridge (prima 327 ms).
- **P32 su 0.46.0**: in `zellij-server-0.46.0/src/lib.rs` `RemoveClient` non fa più `unwrap()`
  su `session_data` (`remove_client_and_flush_forwards`): il panic non c'è più. L'attesa di
  `wait_for_quiet_servers` resta per 0.45.x.

## P35 — `connect` a una sessione EXITED da fuori Zellij sonda prima del socket nuovo (RISOLTO, D39.3)

- **Sintomo** (review R19, 2026-11-17): dedotto dal meccanismo di P32, non visto dal vivo. Con
  Zellij 0.45.x la sessione resuscitata può morire (panic `zellij-server/src/lib.rs:1462`) e il
  comando esce con 1 dopo 10 s.
- **Causa**: per una sessione EXITED il plugin rispondeva `switching to session X`, come per una
  sessione viva. Lo switch resuscita la sessione con un server nuovo (E5), ma il CLI aspettava il
  socket nuovo solo dopo `creating session` (D36.22, D39.1): sondava subito con `list-clients`.
- **Fix** (D39.3): risposta `resurrecting session X` e attesa del socket nuovo anche per lei.
- **Prova** (2026-11-17, VPS `ov-beb073`, Zellij 0.46.0, server isolato di `zt.sh`, script
  `f222-live.sh` nella scratchpad della sessione `ab36ca39`): 10 giri su 10 con
  `resurrecting session f222-dead` in 1,7–2,7 s, un client nella sessione, 0 bridge, 0 panic. Su
  0.46.0 il panic non c'è (P34): la prova controlla che la sessione resuscitata arrivi in tempo.
  Regressione `f221-live.sh`: 3 su 3, 1,7–1,8 s.
- **Nota per le prove**: con 0.46.0 una sessione creata con `attach --create-background` e senza
  client non ha dati di resurrezione dopo 2 s, anche con `serialization_interval 1`:
  `kill-session` la toglie dalla lista. Prima serve `zellij -s <nome> action save-session`. Una
  sessione con lo stesso nome riprende lo stesso id del socket.

## P36 — Ctrl-C su `zeshij` fuori da Zellij non ferma il ciclo o lo script che lo chiama (RISOLTO, D39.4)

- **Sintomo** (review R19, 2026-11-17): in un ciclo di shell (`for i in 1 2 3; do zeshij connect
  X; done`) un Ctrl-C ferma solo il giro corrente; il ciclo passa al giro dopo.
- **Causa**: una shell ferma il ciclo solo se il figlio muore per il segnale (bash: "wait and
  cooperative exit"). Il binario usciva in modo normale in due modi:
  1. il thread dei segnali faceva `cleanup()` e poi `exit(128 + n)`: uscita 130;
  2. il Ctrl-C del terminale arriva a tutto il gruppo di processi, quindi uccide anche la
     chiamata a `zellij` che il thread principale aspetta (per esempio `attach
     --create-background`). Il thread principale vedeva l'errore, faceva `cleanup()` e usciva
     con 1 prima del thread dei segnali. Trovato dal vivo, non nella review.
- **Fix** (D39.4): il gestore salva il segnale in `SIGNALED`; `cleanup()`, dopo la rimozione
  del bridge, rimette `SigDfl` e rilancia il segnale con `raise`, in qualunque thread arrivi.
  Dopo la review R20: il ritorno al default vale per tutti e tre i segnali, anche senza segnale
  (un segnale dopo `cleanup()` non si perde più prima dell'`exec`), e `create_bridge` chiama
  `cleanup()` prima di stampare l'errore.
- **Prova** (2026-11-18, VPS `ov-beb073`, Zellij 0.46.0, server isolato di `zt.sh`, script
  `f223-live.sh` e `loop.sh` nella scratchpad della sessione `619cc107`): `C-c` mandato da tmux
  dopo il socket del bridge, con ritardi da 0 a 0,8 s, dentro un ciclo bash di 3 giri. Binario
  di `313a0d3`: `LOOP-RC 1 130` e il ciclo continua. Primo fix (solo nel thread dei segnali):
  5 su 6, con ritardo 0 `LOOP-RC 1 1`. Fix finale: 10 su 10, il ciclo si ferma al giro 1, 0
  bridge, 0 panic. Regressioni `f221-live.sh` e `f222-live.sh`: 3 su 3 ciascuna. Stessi
  risultati dopo i fix della review R20.

## P37 — Nel picker una query con `/` non trova le sessioni nominate con `∕` (RISOLTO, D39.5)

- **Sintomo** (review R18, 2026-11-17): la sessione viva `repo∕sub` (namer git su una
  sottocartella del repo, oppure `dir_length` ≥ 2) non compare con la query `repo/sub` o `o/s`.
  Con `hide_duplicates` la riga zoxide o `[[session]]` con lo stesso path è già tolta: non
  resta nessuna riga. Con sesh la query trova la sessione.
- **Causa**: `naming::zellij_session_name` scrive `/` come `session_separator` (default `∕`,
  U+2215). `searchable` (`src/matcher.rs`) confrontava query e nome senza conoscere il
  separatore: né `/` né lo spazio di `separator_aware` corrispondono a `∕`.
- **Fix** (D39.5): il separatore di un solo carattere conta come `/`, nella query e nel nome;
  dopo la review R21 anche nel modo alias (`/repo/s`), mai negli alias.
- **Prova** (2026-11-18, VPS `ov-beb073`, Zellij 0.46.0, server isolato di `zt.sh`, script
  `f224-live.sh` nella scratchpad della sessione `4095125f`): picker con `Alt s`, query
  `repo/sub` e `o/s`. Plugin della release (`180b672a…`): nessuna riga `repo∕sub` (FAIL atteso).
  Plugin nuovo: la riga `> repo∕sub` per entrambe le query, 2 giri su 2, 0 panic.

## P38 — Una blacklist con `/` non nasconde la sessione viva nominata con `∕` (RISOLTO, D39.6)

- **Sintomo** (review R17, 2026-11-17, scartato come raro; corretto su richiesta il
  2026-11-18): con `blacklist = ["^bl/x$"]` la sessione viva `bl∕x` compare in `list` e nel
  picker, e `zeshij last` può saltarci; la riga `[[session]]` `bl/x` invece sparisce.
- **Causa**: `config::is_blacklisted` confrontava le regex con il nome Zellij, che ha il
  `session_separator` (default `∕`) dove sesh, con i nomi tmux, ha `/`.
- **Fix** (D39.6): il nome è provato anche con il separatore riportato a `/`.
- **Prova** (2026-11-18, VPS `ov-beb073`, Zellij 0.46.0, server isolato di `zt.sh`, script
  `bl-live.sh` nella scratchpad della sessione `4095125f`): `zeshij list -t` e `list -t -b`
  fuori da Zellij, sessioni `bl∕x` (in blacklist) e `bl∕y`. Plugin della release `8e8e4715…`:
  `bl∕x` in `list -t`, `list -t -b` vuoto (FAIL atteso). Plugin nuovo: `list -t` solo `bl∕y`,
  `list -t -b` solo `bl∕x`, 0 panic. Nota: `zt.sh cli` ritorna subito; la prova aspetta la riga
  `ZT-CLI-RC=` in `cli.raw` prima di leggerla.
