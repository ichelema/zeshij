# Prior art: strumenti per gestire sessioni Zellij — riferimento per zesh

Fonti analizzate (2026-10-21):

- Zellij v0.45.1: sorgente in `scratchpad/src/zellij` (path `crate/src/file.rs:riga` relativi a quella cartella).
- Plugin session-manager integrato: `default-plugins/session-manager/src/*.rs` (stesso prefisso).
- Cloni `--depth 1` in `scratchpad/prior-art/<repo>/` (path `<repo>/src/file.rs:riga` relativi a quella cartella):
  `zsm` (8ff0efc, 2026-07-21), `zellij-switch` (ced3c68, 2026-06-19), `zesh` di roberte777 (586e137, 2026-03-30),
  `zellij-sessionizer` (fa8a84f, 2026-05-23), `zellij-mcp-server` (225b0a1, 2025-08-16).
- Issue, PR e discussioni lette con `gh` (link nel testo). Metadati GitHub (stelle, licenza, ultimo push) al 2026-10-21.
- Due esperimenti dal vivo in un ambiente isolato (sezione 12), script in `scratchpad/prior-art/exp-screen.sh` e `exp-stream.sh`.

Convenzioni: i fatti senza marcatura sono verificati nel codice o eseguiti; le ipotesi sono marcate "(da verificare)".
Identificatori, comandi e nomi di API restano in inglese.

## Contenuti

1. [Sintesi e tabella comparativa](#1-sintesi-e-tabella-comparativa)
2. [session-manager integrato (Zellij v0.45.1)](#2-session-manager-integrato-zellij-v0451)
3. [liam-mackie/zsm](#3-liam-mackiezsm)
4. [mostafaqanbaryan/zellij-switch](#4-mostafaqanbaryanzellij-switch)
5. [roberte777/zesh](#5-roberte777zesh)
6. [laperlej/zellij-sessionizer e altri sessionizer](#6-laperlejzellij-sessionizer-e-altri-sessionizer)
7. [GitJuhb/zellij-mcp-server](#7-gitjuhbzellij-mcp-server)
8. [Altri tool "sesh per Zellij" e cosa chiedono gli utenti di sesh](#8-altri-tool-sesh-per-zellij-e-cosa-chiedono-gli-utenti-di-sesh)
9. [Lezioni per zesh](#9-lezioni-per-zesh)
10. [Differenziazione](#10-differenziazione)
11. [Nome del progetto](#11-nome-del-progetto)
12. [Harness per i test dal vivo](#12-harness-per-i-test-dal-vivo)

---

## 1. Sintesi e tabella comparativa

Nessun progetto esistente è un port di sesh: o sono plugin Zellij che uniscono sessioni e directory zoxide
(zsm, zellij-loom, luneta), o sono plugin "switch via pipe" senza UI (zellij-switch e cloni), o sono CLI/script
esterni che devono comunque passare da un plugin per cambiare sessione dall'interno (roberte777/zesh, gist di ewok,
victor-falcon). Nessuno legge `sesh.toml`, nessuno ha startup command per sessione, nessuno ha "last session".

| Progetto | Tipo | Licenza | Stato (push, versione) | zellij-tile | Elenca | Crea (nome, cwd, layout) | Cambia | zoxide | Config | Stelle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| session-manager (Zellij) | plugin integrato | MIT (Zellij) | v0.45.1 | path interno | `SessionUpdate` + `get_session_list` + timer 1 s | `switch_session_with_layout(name, layout, cwd)`; cwd dal filepicker | `switch_session_with_focus` | no | `welcome_screen`, `multi_screen` | — |
| liam-mackie/zsm | plugin | MIT | 2026-07-22, v0.5.0 | 0.44.3 (PR aperta per 0.45.1) | come sopra, con tolleranza ai "flap" | `switch_session_with_cwd` / `_with_layout`; nome generato dal path | `switch_session` | `run_command zoxide query -l -s` | KDL del plugin: `mode`, `default_layout`, `session_separator`, `show_resurrectable_sessions`, `base_paths` | 36 |
| mostafaqanbaryan/zellij-switch | plugin senza UI, via `zellij pipe` | GPL-3.0 | 2026-06-19, 0.2.1 | 0.40.0 | no | `switch_session_with_layout(name, File(layout), cwd)` | idem | no (lo fa lo script chiamante) | argomenti `--session --cwd --layout` nel payload | 48 |
| roberte777/zesh | CLI Rust (crate `zesh`) | MIT | 2026-03-30, 0.4.0 su crates.io | — (usa la CLI `zellij`) | `zellij list-sessions --no-formatting` | `zellij --session <n> [--new-session-with-layout]` dopo `set_current_dir` | solo `zellij attach` da fuori; da dentro non sa cambiare (issue #7) | `zoxide query --list --score`, `zoxide add` | nessuna | 86 |
| laperlej/zellij-sessionizer | plugin | MIT | 2026-05-23, v0.5.0 | 0.41.1 | solo sessione corrente | `switch_session_with_layout(basename, layout, cwd)`; `layout.kdl` per cartella | idem | no (scansiona `root_dirs` con `scan_host_folder`) | `root_dirs`, `individual_dirs`, `session_layout` | 92 |
| GitJuhb/zellij-mcp-server | server MCP (TypeScript) | MIT dichiarata, nessun file LICENSE | 2025-08-16, nessuna release | — (wrapper della CLI) | `zellij list-sessions` | `zellij --session` | `zellij attach` | no | config MCP | 22 |

---

## 2. session-manager integrato (Zellij v0.45.1)

Link: https://github.com/zellij-org/zellij/tree/v0.45.1/default-plugins/session-manager. Dipendenze:
`zellij-tile` (path), `fuzzy-matcher`, `unicode-width`, `humantime`, `uuid` (`Cargo.toml:7-12`).
È il modello di riferimento per zesh: usa solo API pubbliche di `zellij-tile`, non richiede permessi perché
è un plugin builtin (nessuna `request_permission`: `main.rs:64-95`).

### 2.1 Struttura dello stato UI

`State` (`main.rs:38-59`):

| Campo | Ruolo |
| --- | --- |
| `session_name: Option<String>` | nome della sessione corrente, aggiornato da ogni snapshot (`main.rs:1347-1356`) |
| `sessions: SessionList` | sessioni vive, con tab e pannelli annidati (`session_list.rs:9-17`) |
| `resurrectable_sessions: ResurrectableSessions` | sessioni morte `(nome, età)` (`resurrectable_sessions.rs:9-18`) |
| `search_term`, `new_session_info`, `renaming_session_name`, `error` | input delle tre schermate "multi screen" |
| `active_screen: ActiveScreen` | `NewSession`, `AttachToSession`, `ResurrectSession`, `SingleScreen` (`main.rs:24-35`) |
| `single_screen_state: SingleScreenState` | schermata unificata (default): ricerca su vive+morte, poi scelta del layout (`single_screen.rs:105-116`) |
| `is_welcome_screen`, `is_multi_screen` | da config `welcome_screen` / `multi_screen` (`main.rs:65-80`) |
| `request_ids: Vec<String>` | id delle richieste al filepicker (`main.rs:489-511`) |
| `is_web_client`, `current_session_last_saved_time`, `is_visible`, `refresh_timer_armed` | web client, ultimo salvataggio, visibilità, timer |

La schermata unificata ha due modi: `SearchAndSelect` e `SelectingLayout` (`single_screen.rs:10-14`); i risultati
sono `UnifiedSearchResult::{ActiveSession, ResurrectableSession}` con score e indici del match (`single_screen.rs:23-40`).

### 2.2 Come elenca le sessioni

```
load():   subscribe([ModeUpdate, SessionUpdate, Key, RunCommandResult, Timer, Visible])   # main.rs:82-89
          rename_plugin_pane(plugin_id, "Session Manager")                                 # main.rs:90
          refresh_session_list()  -> get_session_list()  (snapshot sincrono)               # main.rs:91, 1285-1317
          set_timeout(1.0) se non welcome screen                                           # main.rs:92-94, 1278-1283
Timer:    se invisibile: non riarmare; altrimenti rilegge current_session_last_saved_time,
          get_session_list(), riarma il timer                                              # main.rs:126-140
Visible(true): refresh + riarma                                                            # main.rs:141-150
SessionUpdate(infos, dead): aggiorna layout disponibili della sessione corrente, morte, vive  # main.rs:166-196
```

`get_session_list()` restituisce `SessionListSnapshot { live_sessions: Vec<SessionInfo>, resurrectable_sessions:
Vec<(String, Duration)> }` (`zellij-tile/src/shim.rs:2030`, `zellij-utils/src/data.rs:2658-2661`). `SessionInfo`
porta `name, tabs, panes, connected_clients, is_current_session, available_layouts, plugins, web_clients_allowed,
web_client_count, tab_history, pane_history, creation_time` (`zellij-utils/src/data.rs:1846-1859`).
Il filtro web: se il plugin gira in un web client, le sessioni con `web_clients_allowed == false` finiscono in
`forbidden_sessions` e non si possono aprire (`main.rs:1319-1346`, `main.rs:1028-1034`).

Ordinamento senza ricerca: sessione corrente prima, poi per nome (`session_list.rs:25-33`); nella schermata unificata
vive prima delle morte, ciascun gruppo per `creation_time` crescente cioè più recenti prima (`single_screen.rs:75-102,
138-142`). Le morte sono ordinate per età poi nome (`resurrectable_sessions.rs:21-27`).

### 2.3 Creare, resuscitare, chiudere, rinominare

| Azione | Chiamata | Dove |
| --- | --- | --- |
| Crea con layout e cwd | `switch_session_with_layout(Some(name) o None, LayoutInfo, cwd: Option<PathBuf>)` | `main.rs:1239`, `new_session_info.rs:112` |
| Crea senza layout | `switch_session(name)` | `main.rs:1242`, `new_session_info.rs:115` |
| Attacca a sessione viva | `switch_session_with_focus(&name, tab_position, pane_id)` | `main.rs:1082-1086`, `main.rs:1159` |
| Sessione già corrente | non cambia: `focus_plugin_pane`/`focus_terminal_pane`/`go_to_tab`, oppure errore "Already attached..." | `main.rs:1069-1080`, `1156-1157` |
| Resuscita | `switch_session(Some(&name))` (stessa API: Zellij ricrea dalla cache) | `main.rs:1108, 1164, 1213` |
| Chiudi viva | `kill_sessions(&[name]) -> Result` | `main.rs:624, 881` |
| Chiudi tutte le altre | `kill_sessions(&all_other_sessions)` dopo conferma y/n | `main.rs:526-562, 758-793` |
| Elimina morta | `delete_dead_session(&name) -> Result`, `delete_all_dead_sessions()` | `main.rs:884`, `resurrectable_sessions.rs:261-290` |
| Rinomina corrente | `rename_session(&new)` dopo validazione | `main.rs:1038-1063, 1120-1144` |
| Salva per resurrezione | `save_session()` (Ctrl+a), `current_session_last_saved_time()` | `main.rs:682-689, 131-135` |
| Scollega altri client | `disconnect_other_clients()` (Ctrl+x) | `main.rs:655-657` |

Il cwd della nuova sessione viene solo dal filepicker: Ctrl+f manda `pipe_message_to_plugin(MessageToPlugin::new
("filepicker").with_plugin_url("filepicker").with_plugin_config({request_id}).with_args({request_id}))`
(`main.rs:489-511`); la risposta arriva in `pipe()` con nome `filepicker_result` e viene accettata solo se il
`request_id` è noto (`main.rs:97-122`). Il `request_id` è messo anche nella config per forzare un'istanza nuova
del filepicker (`main.rs:494-496`).

Validazione del nome (`main.rs:1018-1034`, `1182-1195`): rifiuta `len() >= 108` byte ("socket path limitations",
con TODO per leggere il limite da Zellij), rifiuta `/`, rifiuta nomi di sessioni "forbidden" per i web client.
Rinomina: vuoto, uguale al corrente, già vivo, già morto, con `/` (`main.rs:1039-1058`).

Dopo la selezione: welcome screen -> `quit_zellij()` (la sessione temporanea del welcome non deve restare,
`main.rs:1094-1097`); sessione cambiata -> `close_self()`; altrimenti `hide_self()` (`main.rs:1098-1102`). Il motivo:
dopo `switch_session` il plugin resta nella vecchia sessione, quindi va chiuso, non nascosto.

Flusso Enter nella schermata unificata (`main.rs:1146-1256`):

```
se c'è una riga selezionata: viva -> switch_session_with_focus; morta -> switch_session
altrimenti (nome digitato):
    valida (108 byte, '/', forbidden)
    se esiste viva con quel nome -> switch (o "Already attached...")
    se esiste morta -> switch_session (resurrezione)
    altrimenti -> transition_to_layout_selection()   # secondo Enter crea con layout+cwd
```

### 2.4 Fuzzy matching

`fuzzy_matcher::skim::SkimMatcherV2::default().use_cache(true)` e `fuzzy_indices(testo, termine)` -> `(score, indici)`
(`session_list.rs:41-45`, `single_screen.rs:213-219`, `new_session_info.rs:276-279`). Il matcher della schermata
unificata è tenuto nello stato (`single_screen.rs:115, 213-215`). Ordine dei risultati: score decrescente, a parità
tipo poi recency (`single_screen.rs:146-152`). La selezione sopravvive ai refresh per nome (`single_screen.rs:135,
156, 165-172`); dopo una cancellazione si clampa l'indice (`session_list.rs:381-386`, `single_screen.rs:179-187`).
La schermata multi cerca anche su tab e pannelli appiattiti (`session_list.rs:62-100`).
Nota: il test `test_6_3` ammette che "dev" fa match anche con "default" (`new_session_info.rs:400-420`): lo skim
matcher è permissivo, serve un ordinamento per score.

### 2.5 Tasti

Dispatch per schermata (`main.rs:442-453`). Schermata unificata, modo ricerca (`main.rs:754-948`):

| Tasto | Azione |
| --- | --- |
| caratteri / Backspace | modifica `search_term` e ricalcola |
| Enter, oppure `Char('\n')` | selezione (`'\n'` gestito a parte: `main.rs:831-833`) |
| Up / Down | selezione circolare che salta la sessione corrente (`single_screen.rs:254-313`) |
| Tab | completa il termine con il primo risultato non corrente (`single_screen.rs:315-334`) |
| Ctrl+r | rinomina la sessione corrente |
| Delete | kill (viva) o delete (morta), con `DeleteTarget` (`single_screen.rs:47-62`) |
| Ctrl+d | chiedi conferma e chiudi tutte le altre sessioni |
| Ctrl+x | `disconnect_other_clients()` |
| Ctrl+a | `save_session()` |
| Ctrl+c | svuota la ricerca; se vuota, `close_self()` |
| Esc | deseleziona; se nulla è selezionato, `close_self()` (mai nel welcome screen) |

Modo layout (`main.rs:949-1014`): Up/Down con wrap (`new_session_info.rs:254-268`), caratteri filtrano i layout,
Ctrl+f apre il filepicker, Ctrl+c azzera la cartella, Esc torna alla ricerca. Un errore a schermo si chiude con
qualsiasi tasto (`main.rs:443-446`).

### 2.6 Rendering

- Posizionamento assoluto con `print!("\u{1b}[{};{}H{}")` (`main.rs:246`, `321-328`) oppure
  `print_text_with_coordinates` / `print_table_with_coordinates` con `Text`/`Table` di zellij-tile
  (`main.rs:351, 389`, `resurrectable_sessions.rs:42-43`); `.selected()` e `.color_indices(3, indici)` per
  riga selezionata e match (`main.rs:369-381`).
- Blocco centrato con larghezza massima 90 colonne e altezza fissa per non far saltare il prompt
  (`main.rs:261-272`).
- Cache di rendering: `UnifiedResultsRenderCache` con stringhe e larghezze pre-calcolate per riga, ricostruita
  solo quando cambiano i risultati, non a ogni tick o selezione (`ui/components.rs:17-68`,
  `single_screen.rs:155`). Con il timer a 1 s il render è frequente: senza cache si riformatterebbe tutto.
- Riduzione progressiva per pannelli stretti (`compute_reduction_tier`, `ui/components.rs:1700-1740`): abbrevia
  dettagli, poi tag, poi quarta colonna, infine tronca i nomi.
- Finestra scorrevole che tiene la selezione al centro (`range_to_render`, `new_session_info.rs:339-356`,
  con indicatori "+ N more": `resurrectable_sessions.rs:180-203`).
- Colori dal tema: `Colors::new(mode_info.style.colors)` su `ModeUpdate` (`main.rs:151-159`, `ui/components.rs:1642+`).
- Test unitari nativi sulla logica (`single_screen.rs:352+`, `new_session_info.rs:365-491`): conferma che la
  logica è testabile con `cargo test` senza WASM.

### 2.7 Idee da riusare e limiti

Da riusare: snapshot sincrono + timer + `Visible`; `hide_self` vs `close_self`; validazione nome; conferma y/n
per le azioni distruttive; cache di rendering; selezione conservata per nome; filepicker via pipe con `request_id`;
`rename_plugin_pane` per un titolo leggibile (utile anche al harness, sezione 12).
Limiti: nessuna sorgente esterna (zoxide, config), nessun cwd senza filepicker, nessuna "last session", nessuna
preview, nome nuova sessione digitato a mano.

---

## 3. liam-mackie/zsm

Link: https://github.com/liam-mackie/zsm. MIT. Ultimo commit 8ff0efc (2026-07-21, release 0.5.0); `zellij-tile = "0.44.3"`
(`zsm/Cargo.toml:23`); PR #29 (aperta, 2026-09-11) porta a 0.45.1 "so the plugin builds and runs against current
Zellij" e aggiunge il glifo per le sessioni attaccate altrove usando `connected_clients`
(https://github.com/liam-mackie/zsm/pull/29). PR #26 (2026-06-02) racconta che la lista si è rotta con Zellij 0.44
per il cambio dell'API `SessionInfo` (https://github.com/liam-mackie/zsm/pull/26). Il plugin è stato riscritto a
inizio 2026 (commento del maintainer in https://github.com/liam-mackie/zsm/pull/22).

Funzioni: lista unica con sessioni vive (glifo `●` corrente, `○` altre), morte (`↺`, opzionale) e directory zoxide
ordinate per score; Enter su directory apre la schermata "nuova sessione" (nome proposto, scelta layout);
Ctrl+Enter crea subito con `default_layout`; Delete con conferma; `mode "tab"` crea tab invece di sessioni
(`zsm/src/target/tab.rs:13-17`, senza cwd: "Tab API doesn't support setting cwd"). Opzioni KDL:
`mode`, `default_layout`, `session_separator` (default `.`), `show_resurrectable_sessions`, `base_paths`
(separate da `|`), `dev_mode` (`zsm/src/domain/config.rs:19-73`).

Approccio tecnico:

- Permessi: `RunCommands, ReadApplicationState, ChangeApplicationState, MessageAndLaunchOtherPlugins`
  (`zsm/src/plugin.rs:14-19`); eventi `ModeUpdate, SessionUpdate, Key, RunCommandResult, PermissionRequestResult,
  Visible` (`:21-28`).
- zoxide: dopo `PermissionStatus::Granted` esegue `run_command(&["zoxide","query","-l","-s"], ctx{zoxide_query})`
  (`zsm/src/plugin.rs:129-133`); l'output "score path" è parsato con `splitn(2, ' ')` dopo `trim`
  (`zsm/src/integrations/zoxide.rs:3-22`); errori di zoxide mostrati come errore (`plugin.rs:65-74`).
- Elenco: `get_session_list()` subito dopo i permessi e a ogni `Visible(true)`, perché "a new session's server
  starts with an empty peer-session cache" e il solo `SessionUpdate` mostrerebbe solo la sessione corrente
  (`zsm/src/plugin.rs:44-59, 118-127`). `SessionStore` tiene una sessione in lista finché manca da 3 aggiornamenti
  consecutivi (`MISSED_UPDATES_BEFORE_DROP`, `zsm/src/data/session_store.rs:6-10, 23-58`) perché Zellij "learns
  about other sessions by polling their metadata cache files" e la lista può sfarfallare; le morte hanno la
  precedenza sui fantasmi e non si duplicano con le vive (`:60-76`).
- Creazione: `switch_session_with_layout(Some(name), layout, Some(dir))` oppure `switch_session_with_cwd`
  (`zsm/src/target/session.rs:14-20`); cambio con `switch_session(Some(name))` (`:22-24`); kill con
  `kill_sessions` (`:26-29`); dopo ogni azione `hide_self()` (`zsm/src/app/state.rs:179-181, 222-224`).
- Nome generato dal path (`zsm/src/naming/*`): basename; se più directory hanno lo stesso basename si aggiungono
  segmenti del path dal fondo finché il nome è unico (`conflict.rs:28-60, 90-114`); directory annidate in un'altra
  della lista partono da 2-3 segmenti (`conflict.rs:42-56, 62-80`); `base_paths` toglie il prefisso più lungo
  al confine di directory (`normalizer.rs:10-61`); separatore configurabile; se il nome esiste già: `nome.2`,
  `nome.3`, ..., infine uuid (`session_store.rs:119-139`).
- Budget di lunghezza del nome: il nome entra nel path del socket, quindi zsm lancia `sh -c` che ricava la
  cartella socket come Zellij (`$ZELLIJ_SOCKET_DIR`, `$XDG_RUNTIME_DIR/zellij`, `$TMPDIR/zellij-<uid>`, più la
  sottocartella `contract_version_*`) e calcola `103 - len(dir) - 1` (`zsm/src/naming/budget.rs:5-48`); finché la
  risposta non arriva usa 22 byte; i nomi generati non superano 29 caratteri; l'input manuale è troncato al budget
  (`zsm/src/app/state.rs:315-327`). Nota: Zellij 0.45.1 usa 104 su macOS e 108 altrove
  (`zellij-utils/src/consts.rs:325-329`), zsm è più conservativo.
- Ricerca: `SkimMatcherV2` sul testo visualizzato (glifo + nome + directory) (`zsm/src/search/engine.rs:45-57`);
  nei risultati le sessioni precedono le directory e mantengono l'ordine d'ingresso, le directory per score poi
  nome (`:59-73`); selezione di default = prima non corrente (`:89-97`).
- Tasti (`zsm/src/input/handler.rs:31-79`): Up/Down, PageUp = inizio, Enter, Ctrl+Enter, Delete, caratteri,
  Backspace, Esc (svuota o nascondi), Ctrl+c, Ctrl+r "refresh", Ctrl+m toggle mode (solo dev); schermata nuova
  sessione: Ctrl+f filepicker (con `caller_cwd` nella config, `state.rs:355-381`), Ctrl+c azzera cartella.
- Rendering semplice: titolo, barra di ricerca, lista, help in fondo, tutto con `print_text_with_coordinates`
  (`zsm/src/ui/screens/main.rs:8-68`); i match colorati con `color_indices(3, ...)` (`:78-96`).
- Test: logica separata dal binding WASM (`zsm/src/integrations/zellij.rs:93-136` stub `#[cfg(test)]`,
  `MockTarget`), ~200 test nativi; `make test` = `cargo test --lib`. Dev loop: `watchexec` + `zellij action
  start-or-reload-plugin` (`zsm/Makefile`), layout `debug.kdl` con `dev_mode`.

Bug e richieste (issue): #25 Windows "Access is denied" al momento di creare la sessione, aperta
(https://github.com/liam-mackie/zsm/issues/25); #23 "quick toggle last session", aperta, con PoC dell'utente
(https://github.com/liam-mackie/zsm/issues/23); #19 tab invece di sessioni, poi implementato come `mode "tab"`
(https://github.com/liam-mackie/zsm/issues/19); #12 lista zoxide letta una sola volta al load, aggiunto
"reload" (https://github.com/liam-mackie/zsm/issues/12); #11 nomi "smart" che diventano `home.archie.<proj>`
per conflitti, risolto con `base_paths` perché "we have limited access to environment variables inside WASM"
(https://github.com/liam-mackie/zsm/issues/11); #7 sessioni resuscitabili nella lista, fatto in 0.2.0
(https://github.com/liam-mackie/zsm/issues/7). PR #24 (aperta): ordinamento MRU persistito in
`/tmp/zsm-mru-timestamps`, rinomina con Alt+r, toggle "previous session", mostra anche sessioni non create da zsm
(https://github.com/liam-mackie/zsm/pull/24). (da verificare) in 0.5.0 Ctrl+r non rilancia zoxide:
`request_refresh()` ritorna solo `true` (`zsm/src/app/state.rs:390-392`); il refresh reale avviene su `Visible(true)`
e riguarda solo le sessioni.

Idee da riusare: tolleranza ai flap; budget del nome via probe; `base_paths`; mock del binding per i test;
glifi per stato; `caller_cwd` al filepicker.

---

## 4. mostafaqanbaryan/zellij-switch

Link: https://github.com/mostafaqanbaryan/zellij-switch. GPL-3.0 (licenza aggiunta 2026-04-20, PR #14).
Ultimo commit ced3c68 (2026-06-19), release 0.2.1; `zellij-tile = "0.40.0"` (`zellij-switch/Cargo.toml:14`).
È il "pezzo mancante" usato da molti script (ewok, victor-falcon, lazy-zellij): un plugin senza UI che riceve un
comando via `zellij pipe` e cambia sessione.

Uso: `zellij pipe --plugin <url o file:> -- "--session nome --cwd /abs/path --layout nome"` (README).
Codice (66 righe, `zellij-switch/src/main.rs`):

```
load():  request_permission([ChangeApplicationState, ReadApplicationState])        # :45-50
pipe(msg): payload = msg.payload.unwrap()                                           # :53  (panic se assente)
           args = lexopt su shell_words::split(payload)                             # :54-55
           layout default = LayoutInfo::File("default"); --layout x -> File("x.kdl")  # :18, :36
           switch_session_with_layout(Some(session), layout, cwd); close_self()     # :58-59
```

Limiti e bug noti:

- Il layout di default è un file `default.kdl` nella cartella layouts: se manca, Zellij logga "Failed to parse new
  session layout" e la sessione parte senza cwd (issue #9 https://github.com/mostafaqanbaryan/zellij-switch/issues/9,
  risolto dall'utente con `zellij setup --dump-layout default > ~/.config/zellij/layouts/default.kdl`; stesso tema
  in #2 https://github.com/mostafaqanbaryan/zellij-switch/issues/2). Per zesh: usare `LayoutInfo::BuiltIn("default")`
  o un layout preso da `SessionInfo.available_layouts`.
- Alla prima esecuzione il prompt dei permessi può restare nascosto in un pannello floating e il comando `zellij
  pipe` "seems to be running endlessly" (issue #12 https://github.com/mostafaqanbaryan/zellij-switch/issues/12).
- Spazi nel nome: risolto in 0.2.1 con `shell-words` (issue #7 https://github.com/mostafaqanbaryan/zellij-switch/issues/7).
- `--layout` richiesto dagli utenti e aggiunto in 0.2.0 (issue #3). `cwd` deve essere assoluto (README).
- `.unwrap()` su payload e argomenti: input malformato fa crashare il plugin.

Idea da riusare: lo stesso plugin può offrire l'equivalente di `sesh connect <nome>` da shell tramite
`zellij pipe --plugin ... --name connect -- "<nome>"`, lanciandosi da solo se non è in esecuzione.

---

## 5. roberte777/zesh

Link: https://github.com/roberte777/zesh. MIT. Ultimo commit 586e137 (2026-03-30); release GitHub `zesh-v0.3.0`,
crate `zesh` 0.4.0 su crates.io (2026-03-30, 2430 download), pacchetti AUR `zesh` e `zesh-bin` 0.3.0. 86 stelle.
Workspace con `zesh` (CLI clap), `zellij_rs`, `zox_rs`, `zesh_git` (`zesh/Cargo.toml` radice).

Funzioni (`zesh/zesh/src/main.rs:25-89`): `list` (`-Z` solo zellij, `-z` solo zoxide, `--json`, `-H` nasconde la
corrente, `-d` dedup) stampa prima le sessioni Zellij poi le directory zoxide con `~` (`:141-168`); `connect <nome>`
(alias `cn`), `clone <url>`, `root` (stub: stampa la cwd, `:211-222`), `preview` (elenco file, `:224-254`).
README: "zesh cn $(zesh l | fzf)". `TODO.md`: "ratatui powered picker", "zesh last", "shell completions",
"switch vs attach", "finish root command".

Approccio tecnico (tutto via CLI esterna, nessun plugin):

- Sessioni: `zellij list-sessions --no-formatting`, `is_current = line.contains("(current)")`
  (`zesh/zellij_rs/src/lib.rs:101-115, 281-297`); attach: `zellij attach <nome>` (`:117-137`); nuova: `std::env::
  set_current_dir(dir)` poi `zellij --session <nome> [--new-session-with-layout ...]` (`zesh/zesh/src/connection.rs:
  110-111`, `zellij_rs/src/lib.rs:139-184`); kill: `zellij kill-session`. `list_tabs` è `unimplemented!` (`:300-302`).
- zoxide: `zoxide query --list --score` (`zesh/zox_rs/src/lib.rs:79-93`), `zoxide query --score <kw>` e `zoxide add`
  dopo la connessione (`connection.rs:114, 148`).
- Catena di `connect` come sesh: sessione esatta -> path di directory -> migliore risultato zoxide
  (`connection.rs:62-77`).
- Nome: se dentro un repo git, `<root>_<sottocartella>` perché "zellij does not support '/' in session names"
  (`connection.rs:159-202`); altrimenti basename.
- Mock di zellij/zoxide/fs per i test (`zellij_rs/src/lib.rs:304-495`).

Limiti: da dentro una sessione non può cambiare sessione (crea una sessione annidata): issue #7 aperta dal
2025-03 (https://github.com/roberte777/zesh/issues/7). L'autore ha chiesto a imsnif, che ha risposto che la CLI non
può sapere quale client ha chiesto lo switch ("Zellij is a true multiplayer application") e che serve un plugin con
`switch_session` + pipe (https://github.com/zellij-org/zellij/issues/3081#issuecomment-2804265253); l'autore
"really didn't want to have to make any UIs". Issue #8 (aperta): joshmedeski propone di integrare Zellij in sesh
(dettagli in sezione 8). Nessuna config file, nessun picker, nessuna "last".

---

## 6. laperlej/zellij-sessionizer e altri sessionizer

Link: https://github.com/laperlej/zellij-sessionizer. MIT. Ultimo commit fa8a84f (2026-05-23), release v0.5.0,
92 stelle; `zellij-tile = "0.41.1"`, `nucleo-matcher = "0.3.1"` (`zellij-sessionizer/Cargo.toml`). Port del
tmux-sessionizer di ThePrimeagen: lista piatta delle sottocartelle (1 livello) di `root_dirs` più `individual_dirs`,
fuzzy, Enter crea o attacca.

Approccio tecnico (`zellij-sessionizer/src/main.rs`):

- Permessi `RunCommands, ChangeApplicationState, ReadApplicationState`; eventi `Key, FileSystemUpdate,
  SessionUpdate` (`:102-111`).
- Scansione: `scan_host_folder("/host/<root relativo alla cwd del plugin>")` per ogni root (`:114-122`), risultato in
  `FileSystemUpdate(paths)` (`:135-139`); filtra directory non nascoste (whitelist `.config`, `:262-269`) e ritraduce
  `/host` nella cwd (`:16, 44-46, 71-95`). Da qui il vincolo del README: il plugin va lanciato con `cwd "/"` e i
  `root_dirs` devono essere assoluti e discendenti della cwd (il filesystem dell'host è montato in `/host`).
- Creazione: nome = basename della cartella (`:49`); layout = `/host/<dir>/layout.kdl` se esiste (issue #9), altrimenti
  `session_layout` con la convenzione `:nome` = builtin, `nome` = file (`config.rs:25-32`); poi
  `switch_session_with_layout(Some(name), layout, Some(cwd))` solo se non è la sessione corrente, perché prima
  "Switch session will panic if the session is the current session" (`:48-69`, issue #2).
- Filtro: `nucleo_matcher` con `Config::DEFAULT.match_paths()` e `Pattern::parse(term, CaseMatching::Ignore,
  Normalization::Smart)` (`filter.rs:13-29`); lista ordinata al contrario con cursore in fondo, stile fzf
  (`dirlist.rs:24-34, 74-77`).
- Tasti: Up / Shift+Tab / Ctrl+p, Down / Tab / Ctrl+n, PageUp/PageDown mezza pagina, Enter, Backspace, Ctrl+w
  cancella parola, Esc / Ctrl+d chiude (`:149-210`).
- Rendering: `println!` riga per riga con `Text::selected()`, input in fondo (`:216-227`, `dirlist.rs:79-106`).

Issue: #1 cwd ignorato quando Zellij ripiega sul `default_layout` (https://github.com/laperlej/zellij-sessionizer/issues/1,
risolto scegliendo il layout esplicitamente); #2 panic selezionando la sessione corrente; #11 più tasti vim (aperta);
#13 comando esterno per elencare i progetti, "PRs are welcome" (aperta); #20 Windows: path con backslash in
`FileSystemUpdate` e `is_dir()` falso nel sandbox (risolto in PR #21 con normalizzazione e `FileMetadata`).

Altri sessionizer (sezione 8 per la tabella completa): cunialino/zellij-sessionizer (plugin, `fd` via
`run_command`, pipe `sessionizer-new` con `cwd`/`name`/`layout`), victor-falcon (shell + fzf + zellij-switch),
di-rs/zellij-smart-sessionizer (shell + zoxide + fzf; dentro una sessione apre un tab), silicakes (shell, 2023),
Peeeaje/zellij-switch-session (plugin pipe `<nome>::<dir>`, 2024).

---

## 7. GitJuhb/zellij-mcp-server

Link: https://github.com/GitJuhb/zellij-mcp-server. `package.json` dichiara MIT ma nel repo non c'è un file
LICENSE. Ultimo commit 225b0a1 (2025-08-16, prima di Zellij 0.44/0.45), nessuna release, 22 stelle, 0 issue,
1 PR aperta (2026-05-24, `fs.watch` e Windows). TypeScript su `@modelcontextprotocol/sdk`, Node 18+, va compilato
(`npm install && npm run build`) e registrato nella config MCP del client (README, righe 66-103).

Cosa espone: circa 80 tool `zellij_*` (`zellij-mcp-server/src/index.ts:68-974`): sessioni (list/new/attach/kill/
delete/rename/switch/export/import/clone), pannelli (new/close/focus/resize/stack/floating/dump_screen/write_to_pane/
exec_in_pane...), tab, plugin (launch/launch_or_focus/start_or_reload/list_running), layout, pipe, più un blocco
"LLM completion detection" (named pipe, watch file, wrapper script) estraneo a Zellij.

Come funziona: ogni tool concatena una stringa `zellij action ...` e la passa a `child_process.exec` (shell) con
timeout 30 s (`src/utils/command.ts:12-18`; esempi `src/tools/panes.ts:42, 127, 376, 399`). Il "validator" blocca
alcuni pattern (`;&|$()` ecc., `src/utils/validator.ts:40-47`) ma gli argomenti restano interpolati in una shell.

Lettura dello schermo: `zellij_dump_screen` esegue `zellij action dump-screen` senza `--pane-id`, quindi legge
solo il pannello focalizzato (`src/tools/panes.ts:187-208`); non usa `subscribe` (nato dopo). Sui pannelli plugin
`dump-screen` restituisce comunque stringa vuota (verificato, sezione 12). Tasti: `zellij action write-chars`,
e Enter inviato come `write-chars "\\n"` (`panes.ts:379, 403`), cioè i due caratteri `\` e `n` (da verificare, ma
`write-chars` non interpreta escape). Nessun tool per inviare tasti con modificatori.

Altri vincoli: i nomi di sessione accettati sono solo `[a-zA-Z0-9_-]` (`validator.ts:12`, niente `.`); gli URL
`file:` dei plugin devono stare sotto `/tmp`, `/home`, `/usr/share` o essere relativi (`validator.ts:87-88`):
il nostro `/mnt/data/.../zesh.wasm` verrebbe rifiutato. `zellij_get_session_info` deduce lo stato con
`stdout.includes(sessionName)` (`src/tools/sessions.ts:68`). `test-workflow.sh` testa solo le utility shell del
blocco LLM con path hardcoded `/home/jordan/...` (`:1076`); nessun test dei tool Zellij.

Sicurezza: esegue comandi arbitrari nell'ambiente dell'utente (`zellij run -- <cmd>`, `write-chars` in qualsiasi
pannello focalizzato, `zellij_kill_all_sessions`, `zellij_delete_all_sessions`); nessun confinamento per sessione
o socket dir; rate limit in memoria (`validator.ts:204-219`).

Valutazione per i test di zesh: non serve. Non legge i pannelli plugin, non invia tasti con modificatori, non
conosce `subscribe`, non è aggiornato alla 0.45, è un livello in più (Node, config MCP, riavvio) sopra una CLI che
possiamo chiamare direttamente, e il suo unico vero limite coincide con il nostro: senza un client collegato non si
può interagire con un plugin (sezione 12). Conferma la decisione D4 in `memorie/decisioni.md`.

---

## 8. Altri tool "sesh per Zellij" e cosa chiedono gli utenti di sesh

### 8.1 Altri progetti (ricerche GitHub "zellij session manager", "zellij sessionizer", "zellij switch session", "sesh zellij", topic `zellij-plugin`)

| Progetto | Tipo | Licenza | Stato | Note utili per zesh |
| --- | --- | --- | --- | --- |
| drop-stones/zellij-loom | plugin Rust | MIT | 2026-03-21, v0.1.0, 0 stelle | sessioni vive + morte + directory zoxide, `SkimMatcherV2`, sessioni temporanee `loom-N` auto-pulite, tasti vim opzionali; richiede Zellij 0.43.1+ |
| lorenzolfm/luneta | plugin Rust | MIT | 2026-10-20, v0.2.2, 7 stelle, Zellij 0.45.0 | tre tab (sessioni, agenti AI, directory per frecency) con preview live del pannello selezionato; sidebar; demo registrate con `vhs` contro il `.wasm` installato |
| JoseMM2002/zellij-favs | plugin Rust | MIT | 2026-05-20, v1.0.5, 23 stelle | sessioni preferite, numeri 0-9 per accesso rapido, "flush" delle altre |
| cunialino/zellij-sessionizer | plugin Rust | nessuna | 2026-09-22, v0.2.0, 11 stelle | `find_cmd` configurabile (default `fd`), `default_dirs`, `default_layout`, `scrolloff`; pipe `sessionizer-new` con `cwd`, `name`, `layout` |
| Peeeaje/zellij-switch-session | plugin Rust | Apache-2.0 | 2024-06-13, v1.1, 7 stelle | pipe `<nome>::<dir>`, script sessionizer allegato |
| tuxikus/zellij-switch-session-pipe | plugin Rust | nessuna | 2026-02-23, v0.1.0 | pipe con solo il nome; esempio con `zellij list-sessions -s \| tv` |
| victor-falcon/zellij-sessionizer | script + fzf | nessuna | 2025-11-19, 48 stelle | usa zellij-switch per cambiare da dentro; `SEARCH_PATHS`/`SPECIFIC_PATHS` via env |
| di-rs/zellij-smart-sessionizer | script + zoxide + fzf/skim | MIT | 2026-07-25, 18 stelle | scelta del layout con preview `bat`; dentro una sessione crea un tab |
| Logos-Flux/lazy-zellij | script + fzf | MIT | 2026-06-10, 18 stelle | preview con `zellij action dump-layout` (funziona anche su sessioni staccate), snapshot dello schermo, unit systemd `zellij@<name>` |
| derekbunch/zsm | TUI Go (bubbletea) | MIT | 2026-08-18, 0 stelle | "funziona dentro e fuori zellij", preview dei layout, rename/kill/delete, gestione voci zoxide |
| yudppp/ze | CLI TypeScript (npm `ze-cli`) | MIT | 2025-11-16, 5 stelle | ricerca incrementale, "Create New Session" sempre in fondo, scelta del layout |
| snail-vs/zellij-ai-session, ryonakae/zellij-agents-manager, hyperlogue/captain-miao | plugin / tool per agenti AI | MIT | 2026 | navigano sessioni degli agent CLI; non pertinenti ma mostrano la domanda di "picker di sessioni" |
| Darkwing4/zellij-session-manager | estensione GNOME | GPL-2.0 | 2026-09-08 | fuori perimetro |
| azakharau/zellijess, chandler-barlow/sesh, KSaiAkshit/zjsm | TUI sperimentali / template | varie | 2026 | esplorazioni; `chandler-barlow/sesh` è "mostly vibe coded" e remoto |
| OneNoted/zeshion | "Session manager for herdr, tmux and Zellij" | MIT | 2026-09-02, 1 stella, AUR `zeshion` 0.1.0alpha1 | collisione di nome parziale (sezione 11) |
| imsnif/monocle | plugin fuzzy finder di file | MIT | 2025-01-03, 191 stelle | citato da joshmedeski in sesh #6 come esempio di plugin; non gestisce sessioni |
| script `zellij-switch` di elijahmanor | bash + fzf | — | 2024 | `(zellij list-sessions \|\| true && zoxide query -l) \| fzf`, nome = basename con `.`->`_`, `zellij attach -c`; da dentro una sessione si stacca con `osascript` (macOS) |
| gist di ewok (`zesh.sh`) | bash + fzf + zellij-switch | — | 2026-02 | sessione corrente prima, poi MRU da `~/.local/state/zellij/session-history`, poi zoxide; nome `<parent>__<base>`; `zoxide add` prima di creare; da fuori `zellij attach --create <n> --layout <l>` (https://gist.github.com/ewok/097947f38422bb65f327bca72fe87ad7) |

### 8.2 Issue e discussioni di sesh su Zellij

`gh issue list -R joshmedeski/sesh --search zellij --state all` trova due issue; le discussioni (50) non ne hanno
una dedicata (la ricerca full-text ne tocca due marginali, #67 e #82, su workflow e resurrect in tmux).
Nel sorgente di sesh v2.33.0 non c'è codice Zellij: `grep -ril zellij` trova solo il README (riga 1486, nel diario
storico: "multiplexer agnostic ... tmux, zellij, Wezterm").

- **#6 "Zellij Support"** (aperta dal 2024-01-16, 11 commenti, https://github.com/joshmedeski/sesh/issues/6).
  Richiesta: elencare, creare, cambiare sessioni Zellij. Cronologia: 2024-01-25 il maintainer chiude di fatto dopo
  https://github.com/zellij-org/zellij/issues/3081 ("Zellij doesn't have the proper support"); in quella issue imsnif
  spiega che la CLI non può fare switch perché "the CLI can't know which one of the connected users issued the
  'switch-session' command" e che "the Zellij way ... are through plugins"; 2024-04-19 imsnif: cambio sessione con
  cartella e layout "now built-in ... part of the plugin API ... you can start by forking the session-manager";
  2024-09-19 script di elijahmanor; 2025-01-14 monocle; 2025-07-04 un utente segnala roberte777/zesh; 2025-08-22
  maintainer: "It's not currently in progress, let me know if you (or anyone else) would like to figure out how to
  make this work"; 2026-02-10 ewok pubblica il gist basato su zellij-switch "while zellij cli is not ready";
  mloskot cita https://github.com/zellij-org/zellij/pull/4654 (`save_session()`, merged 2026-01-29); 2026-04-01
  "Zellij v0.44.0 release is very relevant".
- **#164 "Support for plain terminal session"** (2024-09, chiusa, https://github.com/joshmedeski/sesh/issues/164):
  l'utente vuole sessioni senza tmux; maintainer: "I intended on adding support for Zellij and/or Wezterm one day
  but ultimately have spent time improving ... the tmux version".
- **roberte777/zesh #8 "Porting to sesh CLI"** (2025-07, aperta, https://github.com/roberte777/zesh/issues/8):
  joshmedeski vuole "allow the sesh CLI to directly support Zellij", "prefer to add Zellij support directly to sesh",
  "suspect we'll ultimately need a zellij-specific plugin", vuole "maintain ownership of the core implementation",
  lavorerà "on my live streams" partendo da "abstracting the connect logic and adding a new custom list source".
  roberte777: "Zellij's session support has been... frustrating. The GUI-heavy approach doesn't really fit my
  workflow", "the developer experience isn't great yet". Nessun codice risultante al 2026-10-21.

Cosa chiedono gli utenti, in sintesi: lo stesso flusso di sesh (lista unica sessioni + zoxide, connect da shell e
da dentro una sessione, nome dalla cartella) senza passare dal session-manager grafico; "last session"
(zsm #23); sessioni resuscitabili nella stessa lista (zsm #7); layout per progetto (`layout.kdl`, sessionizer #9);
sorgenti di progetto configurabili (sessionizer #13); tab invece di sessioni (zsm #19); più tasti vim
(sessionizer #11).

---

## 9. Lezioni per zesh

Trappole concrete, con la fonte.

1. **`dump-screen` sui pannelli plugin è sempre vuoto.** `Tab::get_dump_terminal_screen` chiama
   `pane.dump_screen(full, None)` (`zellij-server/src/tab/mod.rs:6037-6043`) e `PluginPane::dump_screen` restituisce
   `""` senza un `client_id` con griglia (`zellij-server/src/panes/plugin_pane.rs:588-593`). Verificato dal vivo:
   0 byte su `plugin_3` mentre `subscribe` restituisce il testo (sezione 12). Spiega `problemi.md` P3.
2. **Un nome con `/` fallisce in silenzio dal plugin.** `switch_session` lato server fa solo `log::error!` e non
   cambia sessione (`zellij-server/src/plugins/zellij_exports.rs:2971-2977`): nessun errore torna al plugin.
   Validare prima, come il session-manager (`main.rs:1025-1027`). I nomi sesh tipo `sesh/main` vanno trasformati.
3. **Lunghezza del nome = path del socket.** Limite 108 byte (104 su macOS) per l'intero path
   (`zellij-utils/src/consts.rs:325-329`); il session-manager controlla solo `name.len() >= 108` (`main.rs:1018-1024`),
   zsm calcola un budget vero con un probe `sh -c` della cartella socket (`zsm/src/naming/budget.rs:24-40`) e tronca
   i nomi generati a 29 (`:14`). zesh deve troncare i nomi derivati dai path (sesh non ha questo problema).
4. **cwd: assoluto, oppure tradotto.** Il server traduce `/host`, `/data`, `/cache`, `/tmp` e i path relativi rispetto
   alla cwd del plugin; un path assoluto fuori da questi passa invariato (`zellij_exports.rs:142-156`); se `cwd` è
   `None` usa la cwd del plugin (`:2980-2982`). Quindi: passare path assoluti dell'host; non usare `/tmp` o `/data`
   come prefisso reale; sapere che la cwd del plugin dipende da dove è stato lanciato (`LaunchOrFocusPlugin { cwd }`).
5. **Layout `File("default")` senza file = sessione senza cwd.** Con `LayoutInfo::File` inesistente Zellij logga
   "Failed to parse new session layout" e ripiega ignorando il cwd (zellij-switch #9, sessionizer #1). Usare
   `LayoutInfo::BuiltIn("default")` o un elemento di `SessionInfo.available_layouts` (`main.rs:167-172`); accettare
   la convenzione `:nome` per i builtin (sessionizer `config.rs:25-32`).
6. **Mai `switch_session` verso la sessione corrente.** Panico in versioni passate (sessionizer #2); il
   session-manager invece mette a fuoco tab/pannello (`main.rs:1069-1080`). Confrontare con `is_current_session`.
7. **`SessionUpdate` non basta e può sfarfallare.** Un server appena nato conosce solo sé stesso finché non legge
   la cache delle altre sessioni (`zsm/src/plugin.rs:44-49`); una sessione può sparire per un aggiornamento e tornare
   (`zsm/src/data/session_store.rs:6-10`). Usare `get_session_list()` su load, `Visible(true)` e timer
   (`main.rs:91, 145, 1286`) e tollerare qualche assenza prima di togliere una riga.
8. **Dopo lo switch chiudersi, non nascondersi.** `close_self()` se la sessione è cambiata, `hide_self()` altrimenti
   (`main.rs:1098-1102`); il plugin nascosto resta vivo nella sessione vecchia e, se riaperto, mostra dati stantii
   senza un refresh su `Visible` (zsm `plugin.rs:57-59`).
9. **zoxide via `run_command` è asincrono e va rifatto.** Risultato in `RunCommandResult(exit_code, stdout, stderr,
   context)` identificato dal `context` (`zsm/src/plugin.rs:65-86`); eseguirlo a ogni apertura o la lista invecchia
   (zsm #12). Il comando eredita l'ambiente del server Zellij, non della shell dell'utente (`zsm/src/naming/budget.rs:
   19-23`): `_ZO_DATA_DIR` o un `PATH` diverso possono far mancare zoxide. Serve il permesso `RunCommands`.
10. **Permessi e primo avvio.** Il prompt dei permessi può restare nascosto quando il plugin è lanciato da `zellij
    pipe` e il comando sembra bloccato (zellij-switch #12). Nel harness il consenso è salvato in `XDG_CACHE_HOME`
    (isolato da `scripts/zt.sh`), quindi il prompt riappare a ogni ambiente nuovo: prevedere un passo "accetta".
11. **Pinnare `zellij-tile` alla versione installata.** zsm si è rotto passando a 0.44 (PR #26) e ha una PR per
    0.45.1 (PR #29); zellij-switch è fermo a 0.40.0 e sessionizer a 0.41.1. `=0.45.1` come in D5.
12. **Rendering a 1 Hz: cache e larghezze.** Il timer rende ogni secondo; il session-manager pre-formatta le righe
    (`ui/components.rs:55-68`) e riduce le colonne a tiers (`:1700-1740`). Usare `unicode-width` per troncare
    (zsm bug "long session names", PR #20).
13. **Tasti: `Enter` arriva anche come `Char('\n')`** (`main.rs:469-471, 585-587, 831-833`); Ctrl+Enter (zsm
    QuickCreate) dipende dal terminale (da verificare); Esc deve prima azzerare la ricerca e solo poi chiudere.
14. **`Tab` ha significati diversi**: completamento nel session-manager (`main.rs:862-868`), navigazione nel
    sessionizer (`:165-170`), cambio lista in zellij-favs. Scegliere e documentare.
15. **Il filepicker si integra via pipe con `request_id`** nella config per avere un'istanza nuova
    (`main.rs:494-496`); zsm limita la coda delle richieste a 8 perché un filepicker annullato non risponde mai
    (`zsm/src/app/state.rs:360-365`).
16. **Scansione host: `/host` è la cwd del plugin.** `scan_host_folder` vede solo sotto la cwd del plugin; il
    sessionizer impone `cwd "/"` (README, `main.rs:16, 114-122`). zesh non ne ha bisogno se legge `sesh.toml` con
    `std::fs` (da verificare: i path `~/.config/sesh/sesh.toml` sono fuori da `/host` se la cwd non è `/`; la
    lettura diretta di path assoluti dell'host dal sandbox WASI dipende dai mount: verificare in F3).
17. **Windows**: path con backslash in `FileSystemUpdate` e `is_dir()` falso nel sandbox (sessionizer #20, zsm #25).
    Fuori perimetro, ma non assumere `/` come separatore nei nomi derivati.
18. **"Last session" non esiste in Zellij**: va tenuta nello stato del plugin e persistita (`/data` è la cartella
    dati propria del plugin, `zellij_exports.rs:145-146`; la PR #24 di zsm usa `/tmp/zsm-mru-timestamps`).
19. **`launch-or-focus-plugin` stampa l'id del pannello** (`plugin_3` nell'esperimento): comodo per i test.

---

## 10. Differenziazione

Cosa offrirà zesh che nessuno dei progetti sopra offre:

| Funzione | zesh | Esiste altrove? |
| --- | --- | --- |
| Compatibilità con `sesh.toml` (`[[session]]` con `name`, `path`, `startup_command`, `windows`; `[default_session]`; `blacklist` regex; `sort_order` con gruppi; `[[name_substitution]]`; `[icons]`; `import`) — vedi `reference/sesh-liste-ui.md` §2 | sì: stesso file per chi usa tmux e Zellij | no: zsm e sessionizer leggono solo attributi KDL del plugin; roberte777/zesh non ha config |
| Sessioni configurate che non esistono ancora, con startup command e finestre -> tab | sì | no (zsm crea solo da zoxide o filepicker) |
| Lista unica: vive, configurate, zoxide, (morte) nell'ordine di `sort_order` | sì | parziale: zsm vive+morte+zoxide con ordine fisso |
| `connect <nome|path|query>` da shell via `zellij pipe` con la stessa catena di sesh (sessione, config, path, zoxide) | sì | zellij-switch cambia solo per nome esplicito; roberte777/zesh non funziona da dentro |
| Nome dalla cartella con regole sesh (sostituzioni, git root, `.`/`:`/spazi -> `_`) più i vincoli Zellij (`/`, lunghezza) | sì | zsm ha regole proprie (conflitti per segmenti) |
| "Last session" (`sesh last`) | sì | richiesto (zsm #23), non implementato |
| Preview della sessione o directory nel picker (`preview_command`) | sì (perimetro da decidere) | luneta e lazy-zellij hanno preview, nessuno configurabile per sessione |
| Icone per sorgente e colonna finestre come il picker sesh | sì | glifi fissi in zsm |

---

## 11. Nome del progetto

Collisioni verificate il 2026-10-21:

- **roberte777/zesh** (86 stelle, MIT): stesso scopo ("zellij session manager with zoxide integration, inspired by
  sesh"), occupa il crate `zesh` su crates.io (0.4.0, 2430 download, 2026-03-30) e i pacchetti AUR `zesh` e
  `zesh-bin` (0.3.0). Nella issue sesh #6 è già indicato come "someone started working on such plugin".
- **OneNoted/zeshion** ("Session manager for herdr, tmux and Zellij", AUR `zeshion`, `zeshion-git`).
- Altri repo `zesh` su GitHub sono shell, giochi o profili (lajanugen/zeshel 141 stelle, non correlato).
- Liberi su crates.io: `zellij-sesh`, `zsesh`, `zesh-cli` (API crates.io interrogata); `sesh zellij` non trova repo
  su GitHub; nessun `zesh` su npm; nessuna formula Homebrew.

Rischio: alto per confusione (stesso nome, stesso dominio, l'altro progetto è già pubblicato e citato nella issue
di sesh) e bloccante per `cargo publish` e AUR. Raccomandazione: tenere `zesh` solo come nome interno del crate
(`publish = false`, già in `Cargo.toml`) e scegliere un nome pubblico distinto prima del README, per esempio
`zellij-sesh` o `zsesh` (liberi su crates.io e GitHub), citando roberte777/zesh nei "related projects".

---

## 12. Harness per i test dal vivo

Esperimenti eseguiti il 2026-10-21 in un ambiente isolato (socket, cache, config e log sotto
`~/.claude/tmp/zpa`, server tmux `-L zesh-pa`, sessioni `zesh-test-pa-*`, tutto distrutto a fine prova; la
sessione `main` dell'utente non è mai stata visibile né toccata). Script: `scratchpad/prior-art/exp-screen.sh`,
`exp-stream.sh`.

| Prova | Risultato |
| --- | --- |
| Sessione con client reale (zellij dentro tmux), `zellij --session S action launch-or-focus-plugin --floating file:.../zesh.wasm` | stdout `plugin_3`; `list-clients` mostra `CLIENT_ID 1 plugin_3` |
| `zellij --session S action dump-screen --pane-id plugin_3` | 0 byte (atteso: lezione 1) |
| `timeout 3 zellij --session S subscribe --pane-id plugin_3` | `zesh` (il contenuto del plugin) |
| `... subscribe --pane-id plugin_3 --format json` | `{"event":"pane_update","is_initial":true,"pane_id":"plugin_3","viewport":["zesh",""],...}` |
| Session-manager integrato + `subscribe --format json` in background + `tmux send-keys 'qzx'` | secondo evento `is_initial:false` con `Session: qzx_ <ENTER> - Create new`: lo stream segue gli aggiornamenti del plugin |
| Sessione in background (`zellij attach --create-background B`), `launch-or-focus-plugin` | stdout vuoto; log: `No client ids in screen found` (macro `active_tab_and_connected_client_id!`, `zellij-server/src/screen.rs:244-253`; nel log compaiono le righe d'invocazione 8565 e 9496) |
| Background: `dump-screen --pane-id terminal_0` | funziona (mostra il prompt) |
| Background: `write-chars 'echo HELLO-BG'` + `write 13` | nessun effetto sul dump (stesso errore: serve un client) |

Perché: `subscribe_to_pane_renders` prende "a regular client ID for plugin pane content queries" fra i client
connessi non-watcher (`zellij-server/src/screen.rs:7748-7753, 7765-7768`); `PluginPane::pane_contents` senza
client con griglia restituisce il default vuoto (`zellij-server/src/panes/plugin_pane.rs:921-931`); gli
aggiornamenti successivi arrivano dal `PaneRenderReport` prodotto dal render (`screen.rs:4212-4215`). Senza client
non c'è né griglia né render. La CLI `subscribe` è in `zellij-utils/src/cli.rs:152-193` e
`zellij-client/src/cli_client.rs:289-330` (formato `raw` o `json`, `--scrollback`, `--ansi`).

Raccomandazione (conferma D6 di `memorie/decisioni.md`, con un'aggiunta):

1. **tmux + zellij (`scripts/zt.sh`)** resta la base: è l'unico modo, senza display, di avere un client reale, che
   serve per lanciare il plugin, inviare tasti con modificatori (`tmux send-keys C-r`, `Escape`, ecc.) e provare
   `switch_session` (il client viene ricollegato alla nuova sessione).
2. **Aggiungere a `zt.sh` la lettura via `subscribe`**: `timeout 1 zellij --session <s> subscribe --pane-id
   <plugin_N> --format json` dà il viewport del solo pannello plugin, senza bordi, barre e altri pannelli, e
   `--format json` è stabile da parsare; `tmux capture-pane` resta per lo schermo intero. L'id del pannello si
   ricava dallo stdout di `launch-or-focus-plugin` o da `zellij action list-clients`.
3. **Sessioni zellij in background**: no. Senza client non si lancia il plugin, non si scrivono tasti e `subscribe`
   non ha una griglia da leggere (verificato). Utili solo come "altra sessione" verso cui fare switch nei test.
4. **Harness Python pexpect + pyte**: non necessario ora che tmux è installato e funziona; da tenere come ripiego se
   servisse girare i test dove tmux manca (emulazione VT parziale, nessun vantaggio rispetto a `subscribe`).
5. **zellij-mcp-server**: no (sezione 7): non legge i pannelli plugin, non manda tasti con modificatori, aggiunge
   Node e una config MCP, è fermo al 2025-08 e ha un modello di sicurezza debole.

Pseudo-codice del ciclo di test consigliato:

```
zt start <sessione>                      # zellij in tmux, ambiente isolato
PID=$(zt zj --session <s> action launch-or-focus-plugin --floating file:.../zesh.wasm)
zt wait 'testo atteso'                   # oppure: subscribe json finché viewport contiene il testo
zt keys 'q' 'C-r' Enter                  # tasti via tmux
screen=$(timeout 1 zt zj --session <s> subscribe --pane-id $PID --format json | head -1)
assert viewport contiene ...             # jq/python sul JSON
zt stop <sessione> ...
```

Rischi residui: `subscribe` consegna solo quando il viewport cambia (`screen.rs:7826-7900`): un `timeout` troppo
breve prima del primo render dà output vuoto, quindi aspettare il primo evento `is_initial:true`; il prompt dei
permessi (nuovo `XDG_CACHE_HOME`) va accettato una volta per ambiente.
