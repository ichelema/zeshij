# Zellij 0.45.1 — mappa delle API per zesh

Fonti, in ordine di priorità, e convenzione dei riferimenti:

- `zellij-tile-0.45.1/src/...` e `zellij-utils-0.45.1/src/...`: crate del registry cargo
  (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/<crate>/src/...`). Sono i tipi e le
  firme che il plugin compila davvero.
- `zellij-server/src/...`, `zellij-client/src/...`, `src/...`, `default-plugins/...`: sorgente del
  server/CLI al tag v0.45.1 (commit efd8fd5), clone in
  `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/e4aea111-5120-4200-bb89-a239c0581373/scratchpad/src/zellij`.
- `references/<file>.md`: documentazione della skill in `.claude/skills/zellij/references/`.
- Esperimenti reali (sezione 16): CLI su sessioni in background `zesh-test-*` e un plugin di prova
  (`probe_live.wasm`) lanciato in una sessione con client reale (zellij dentro tmux), in un
  ambiente isolato (`ZELLIJ_SOCKET_DIR`, `XDG_CACHE_HOME`, `ZELLIJ_CONFIG_DIR`, `TMPDIR` sotto
  `~/.claude/tmp/zt-api`). I fatti marcati "(esperimento En)" vengono da lì.

I fatti senza marcatura sono verificati nel codice; le ipotesi sono marcate "(da verificare)".

## Contenuti

1. [Modello di esecuzione del plugin](#1-modello-di-esecuzione-del-plugin)
2. [Elenco delle sessioni attive e EXITED](#2-elenco-delle-sessioni-attive-e-exited)
3. [Cambio, creazione e resurrezione di sessione](#3-cambio-creazione-e-resurrezione-di-sessione)
4. [Chiusura e cancellazione](#4-chiusura-e-cancellazione)
5. [Rinomina della sessione corrente](#5-rinomina-della-sessione-corrente)
6. [Comandi esterni](#6-comandi-esterni)
7. [Filesystem dell'host e lettura di sesh.toml](#7-filesystem-dellhost-e-lettura-di-seshtoml)
8. [Persistenza tra sessioni (sesh last)](#8-persistenza-tra-sessioni-sesh-last)
9. [UI: lancio, finestra, tasti, componenti, colori](#9-ui-lancio-finestra-tasti-componenti-colori)
10. [Pipe e messaggi](#10-pipe-e-messaggi)
11. [Regole sul nome di sessione](#11-regole-sul-nome-di-sessione)
12. [Startup command in una nuova sessione](#12-startup-command-in-una-nuova-sessione)
13. [Configurazione del plugin, alias, load_plugins](#13-configurazione-del-plugin-alias-load_plugins)
14. [Informazioni di contesto](#14-informazioni-di-contesto)
15. [Verifica di compilazione](#15-verifica-di-compilazione)
16. [Esperimenti eseguiti](#16-esperimenti-eseguiti)
17. [Tabella tmux → Zellij](#tabella-tmux--zellij)
18. [Permessi necessari](#permessi-necessari)
19. [Raccomandazioni](#raccomandazioni)

---

## 1. Modello di esecuzione del plugin

| Elemento | Firma / fatto | Riferimento |
| --- | --- | --- |
| Trait | `trait ZellijPlugin: Default { fn load(&mut self, configuration: BTreeMap<String,String>); fn update(&mut self, event: Event) -> bool; fn pipe(&mut self, pipe_message: PipeMessage) -> bool; fn render(&mut self, rows: usize, cols: usize); }` | `zellij-tile-0.45.1/src/lib.rs:32-49` |
| Registrazione | `register_plugin!(State);` genera `load/update/pipe/render/plugin_version` esportate e installa un panic hook (`report_panic`) | `lib.rs:100-172` |
| Rendering | `render` è chiamata solo se `update`/`pipe` restituiscono `true`, oppure al resize o alla prima visualizzazione; `rows/cols` sono l'area di contenuto senza cornice | `lib.rs:46-48` |
| Protocollo host | ogni funzione di `shim.rs` scrive un `PluginCommand` protobuf su stdout e chiama `host_run_plugin_command()`; le funzioni "sincrone" leggono la risposta da stdin | `shim.rs:54-60`, `:2853-2867`, `:2981-2988` |
| Target nativo | `host_run_plugin_command` è un no-op; le funzioni che leggono una risposta (`get_plugin_ids`, `get_session_list`, `kill_sessions`, `new_tab`, ...) fanno `bytes_from_stdin().unwrap()` sullo stdin reale: nei test nativi bloccano o vanno in panic. Nei test chiama solo funzioni fire-and-forget o isola la logica dalla API | `shim.rs:2987-2988`, `:2862-2867` |
| Memoria | limite 16 MB per memoria lineare, 4 memorie, 1 istanza (interprete Wasmi) | `zellij-server/src/plugins/plugin_loader.rs:479-488` |
| Un'istanza per client | il plugin viene istanziato una volta per ogni client collegato (`clone_instance_for_other_clients`); `PluginEnv.client_id` è il client di quell'istanza | `plugin_loader.rs:312-330`, `wasm_bridge.rs:116-163` |
| Eventi | `enum Event` è `#[non_exhaustive]`: serve sempre il ramo `_ => {}` | `zellij-utils-0.45.1/src/data.rs:951-1043` |
| Permessi | `request_permission(&[PermissionType])` (`shim.rs:92`): se il file cache concede già tutto, arriva subito `Event::PermissionRequestResult(Granted)`; altrimenti Zellij mostra il prompt "Allow? (y/n)" nel pannello del plugin e **mette in cache gli eventi** arrivati nel frattempo (`CachePluginEvents`), riapplicandoli dopo la risposta | `zellij-server/src/plugins/zellij_exports.rs:903-931`, `plugins/mod.rs:774-800` |
| Cache permessi | `~/.cache/zellij/permissions.kdl` (`ZELLIJ_CACHE_DIR/permissions.kdl`), chiave = URL del plugin (`file:/path/x.wasm`): spostare il `.wasm` richiede un nuovo consenso | `zellij-utils-0.45.1/src/consts.rs:104-105`, `wasm_bridge.rs:1788-1825` |
| Comando negato | se manca il permesso il comando è semplicemente ignorato (`check_command_permission` → `Denied`), senza errore nel plugin | `zellij_exports.rs:5424-5635` |
| Comandi senza permesso | `subscribe`, `unsubscribe`, `set_selectable`, `show_cursor`, `get_plugin_ids`, `get_zellij_version`, `set_timeout`, `hide_self`, `show_self`, `close_self`, `request_permission`, `post_message_to*`, `report_panic` (ramo `_ => Granted`) | `zellij_exports.rs:5625` |
| Plugin built-in | saltano ogni controllo (`is_builtin()`): non copiare dal session-manager l'assenza di `request_permission` per alcune chiamate | `zellij_exports.rs:5428-5432` |

---

## 2. Elenco delle sessioni attive e EXITED

### Evento `SessionUpdate`

```rust
Event::SessionUpdate(Vec<SessionInfo>, Vec<(String, Duration)>)   // vive, resurrectable (nome, età)
```
`data.rs:988-991`. Permesso per ricevere l'evento: nessuno per la `subscribe`, ma i dati arrivano
solo se il server fa la scansione (vedi tempistica). `EventType::SessionUpdate` per `subscribe`.

```rust
pub struct SessionInfo {                       // data.rs:1846-1859
    pub name: String,
    pub tabs: Vec<TabInfo>,                    // TabInfo: data.rs:2299-2337 (position, name, active, tab_id, ...)
    pub panes: PaneManifest,                   // HashMap<tab_position, Vec<PaneInfo>>: data.rs:2343-2409
    pub connected_clients: usize,
    pub is_current_session: bool,
    pub available_layouts: Vec<LayoutInfo>,    // solo per la sessione corrente
    pub plugins: BTreeMap<u32, PluginInfo>,    // solo per la sessione corrente
    pub web_clients_allowed: bool,
    pub web_client_count: usize,
    pub tab_history: BTreeMap<ClientId, Vec<usize>>,
    pub pane_history: BTreeMap<ClientId, Vec<PaneId>>,
    pub creation_time: Duration,               // età del socket (tempo trascorso dalla creazione)
}
```

Da dove vengono i dati: ogni server scrive `session-metadata.kdl` nella propria cartella
`~/.cache/zellij/contract_version_1/session_info/<nome>/` ogni 1 s
(`zellij-server/src/background_jobs.rs:122,211-231,760-774`); la scansione legge i socket in
`ZELLIJ_SOCK_DIR` e quei file (`background_jobs.rs:799-820`,
`zellij-utils-0.45.1/src/sessions.rs:571`). Le EXITED sono le cartelle di `session_info` senza
socket vivo **e con `session-layout.kdl`** (`background_jobs.rs:836-882`); la `Duration` è l'età del
file di layout.

### Tempistica: quando arriva l'evento (verificato, esperimento P1)

- `SessionUpdate` viene inviato a ogni `log_and_report_session_state()` dello screen (103 punti di
  chiamata: cambio pannello, tab, focus, rename, ...), con la lista costruita da
  `peer_sessions_cache` + la sessione corrente (`zellij-server/src/screen.rs:5444-5542`). In
  pratica arriva molte volte al secondo mentre l'utente lavora.
- La cache dei peer **non si aggiorna da sola**: si riempie solo quando un plugin chiama
  `get_session_list()` (`zellij_exports.rs:4320-4356`, che manda `UpdateSessionInfos` allo screen,
  `screen.rs:5722-5745`) o quando un client web manda `RequestSessionList` (`route.rs:2837-2868`).
  Nel test, prima della chiamata a `get_session_list()` l'evento conteneva solo la sessione
  corrente; dopo, tutte le sessioni e le EXITED, ma con età non aggiornate finché non si richiama.
- Il session-manager built-in per questo chiama `get_session_list()` al `load` e poi con un
  `Timer` da 1 s finché è visibile (`default-plugins/session-manager/src/main.rs:1278-1290`).

### Lettura sincrona: `get_session_list`

```rust
pub fn get_session_list() -> Result<SessionListSnapshot, String>   // shim.rs:2030-2061
pub struct SessionListSnapshot { pub live_sessions: Vec<SessionInfo>, pub resurrectable_sessions: Vec<(String, Duration)> } // data.rs:2658-2661
```
Permesso `ReadApplicationState` (`zellij_exports.rs:5598`). Fa la scansione sul momento, aggiorna
la cache dello screen (e quindi fa partire anche un `SessionUpdate` completo a tutti i plugin).
Errore solo se lo stato di scansione non è inizializzato.

### Sessione corrente

- `SessionInfo.is_current_session` (impostato dallo screen, `screen.rs:5518-5520`).
- `Event::ModeUpdate(ModeInfo)` → `ModeInfo.session_name: Option<String>` (`data.rs:1785`);
  arriva anche dopo una rinomina (esperimento P8).
- Lato processo: `std::env::var("ZELLIJ_SESSION_NAME")` dentro il plugin (il modulo WASI eredita
  l'ambiente del server, sezione 7), aggiornata dal server dopo un rename (`screen.rs:11544`).

---

## 3. Cambio, creazione e resurrezione di sessione

### Firme

```rust
pub fn switch_session(name: Option<&str>)                                                   // shim.rs:1534
pub fn switch_session_with_layout(name: Option<&str>, layout: LayoutInfo, cwd: Option<PathBuf>) // shim.rs:1545
pub fn switch_session_with_cwd(name: Option<&str>, cwd: Option<PathBuf>)                     // shim.rs:1558
pub fn switch_session_with_focus(name: &str, tab_position: Option<usize>, pane_id: Option<(u32, bool)>) // shim.rs:1571; pane_id = (id, is_plugin)

pub enum LayoutInfo { BuiltIn(String), File(String, LayoutMetadata), Url(String), Stringified(String) } // data.rs:1877-1882
pub struct ConnectToSession { name: Option<String>, tab_position: Option<usize>, pane_id: Option<(u32,bool)>, layout: Option<LayoutInfo>, cwd: Option<PathBuf> } // data.rs:3006-3012
```
Permesso: `ChangeApplicationState` (`zellij_exports.rs:5532`). Tutte sono fire-and-forget: nessun
valore di ritorno, nessun evento di esito.

### Semantica lato server (`zellij_exports.rs:2951-3001`)

1. Se il layout è `Stringified`, viene parsato subito (`Layout::from_kdl`); un KDL invalido fa
   fallire il comando con errore nel log (`:2961-2967`), il plugin non viene avvisato.
2. Nome con `/` → errore nel log, nessuna azione (`:2971-2976`). Nessun altro controllo qui.
3. `tab_position` viene incrementato di 1 (`:2979`): passa l'indice 0-based di `TabInfo.position`.
4. `cwd`: se `None` diventa `plugin_cwd` (la cartella `/host` del plugin, `:2980-2982`); i path
   `/host/...`, `/data/...`, `/tmp/...` e i relativi vengono tradotti in path host
   (`translate_plugin_path`, `:142-157`); gli assoluti passano invariati.
5. Il comando aspetta il completamento (`wait_for_action_completion`, `:2998`): il server manda
   `ServerToClientMsg::SwitchSession` **al client di questa istanza del plugin** e lo rimuove dalla
   sessione (`zellij-server/src/lib.rs:1653-1699`). Se il nome è uguale alla sessione corrente:
   errore nel log "Cannot attach to same session", nessuna azione (`lib.rs:1654-1657`). Per
   `LayoutInfo::File` con path relativo viene prefissato `layout_dir` (`lib.rs:1668-1670`).
6. Il processo client esce dal loop di rendering con `reconnect_to_session` (`zellij-client/src/lib.rs:1448-1452`)
   e rientra in `start_client` (`src/commands.rs:633-687`) come se avesse eseguito
   `zellij attach --create <nome>` con layout e cwd della richiesta (`:655-683`):

| Stato del nome | Risultato | Riferimento |
| --- | --- | --- |
| sessione viva | `ClientInfo::Attach`: **layout e cwd ignorati** (valgono solo per `New`) | `commands.rs:554-562`, `zellij-client/src/lib.rs:527-539` |
| cartella EXITED con `session-layout.kdl` | `ClientInfo::Resurrect(nome, path layout, force_run_commands=false, cwd)`: il layout passato è ignorato, il `cwd` sostituisce quello del layout salvato; i pannelli comando ripartono sospesi ("Press ENTER to run") perché il layout salvato ha `start_suspended true` | `commands.rs:767-794`, `zellij-utils-0.45.1/src/session_serialization.rs:488-496` |
| nome nuovo | `assert_session_ne` (validazione, sezione 11) poi `ClientInfo::New(nome, layout, cwd, None)`: layout usato, altrimenti `default_layout` della config | `commands.rs:689-691,777-782,795-800`, `zellij-client/src/lib.rs:1119-1153` |
| `name == None` | nuova sessione con nome casuale `AggettivoNome` | `commands.rs:672-676,923-935` |

Verificato dal vivo: `switch_session_with_layout(Some("zesh-test-new"), Stringified(kdl), Some("/var/tmp"))`
ha creato la sessione con il tab e il pannello comando del layout, e il client è stato spostato;
`switch_session_with_cwd(Some("zesh-test-cwd"), Some("/var/tmp"))` ha creato la sessione con il
layout di default e cwd `/var/tmp`; `switch_session(Some("zesh-test-exited"))` ha resuscitato la
sessione EXITED con i suoi tab e cwd; `switch_session(Some("zesh-test-bg2"))` ha spostato il client
sulla sessione esistente (esperimenti P9-P12). Nel test con layout, il `cwd "/tmp"` globale del
layout ha avuto la precedenza sul parametro `cwd` (`/var/tmp`): il parametro vale per i pannelli
senza cwd nel layout (da verificare).

Quale client viene spostato: solo quello dell'istanza del plugin che ha chiamato la funzione
(`env.client_id`); gli altri client restano. Il pannello del plugin **rimane aperto** nella vecchia
sessione: il session-manager chiama `close_self()` subito dopo `switch_session*`
(`session-manager/src/main.rs:1082-1102`); fai lo stesso.

Trappole:
- Nome troppo lungo per il socket (sezione 11): il client stampa l'errore ed esce con
  `process::exit(1)` (`zellij-client/src/lib.rs:357-371`): l'utente viene buttato fuori da Zellij
  (la sessione resta viva). Nome vuoto, `.` o `..`: `assert_session_ne` stampa l'errore e il client
  esce con 1 (`zellij-utils-0.45.1/src/sessions.rs:521-555`). Valida sempre nel plugin.
- `LayoutInfo::File` usa path relativi a `layout_dir` (`~/.config/zellij/layouts` di default);
  `LayoutInfo::BuiltIn("default")` usa il layout built-in; `Url` scarica via HTTP.
- `switch_session_with_focus` serve solo per sessioni esistenti (nome obbligatorio).

### Varianti CLI equivalenti

`zellij action switch-session <nome> [--tab-position N] [--pane-id terminal_1] [--layout f|--layout-string kdl] [--cwd dir]`
(`zellij-utils-0.45.1/src/cli.rs:1551-1572`, `input/actions.rs:2146-2268`): agisce sul client che
invia l'azione; lanciata dalla CLI (client senza terminale) non sposta nessuno (esperimento E8).

---

## 4. Chiusura e cancellazione

```rust
pub fn kill_sessions<S: AsRef<str>>(session_names: &[S]) -> Result<(), String>   // shim.rs:1683-1702
pub fn delete_dead_session(name: &str) -> Result<(), String>                       // shim.rs:1591-1605
pub fn delete_all_dead_sessions() -> Result<(), String>                            // shim.rs:1611-1626
```
Permesso: `ChangeApplicationState` (`zellij_exports.rs:5564-5567`).

| Funzione | Semantica server | Esito verificato |
| --- | --- | --- |
| `kill_sessions` | per ogni nome apre il socket `ZELLIJ_SOCK_DIR/<nome>` e manda `KillSession`, in parallelo, aspettando l'ack con timeout totale 500 ms (`zellij_exports.rs:3438-3489`); il server bersaglio manda `Exit` ai suoi client e termina (`lib.rs:1485-1497`) | `Ok(())` su sessione viva; `Err("Failed to kill session X: No such file or directory (os error 2)")` se non esiste (esperimento P5) |
| `delete_dead_session` | `remove_dir_all(ZELLIJ_SESSION_INFO_CACHE_DIR/<nome>)` e basta (`:3491-3504`) | `Ok(())`; `Err("... No such file or directory ...")` se la cartella manca (P6). **Nessun controllo che la sessione sia davvero morta**: su una sessione viva cancella i suoi dati di resurrezione |
| `delete_all_dead_sessions` | cancella tutte le cartelle senza socket vivo, timeout 500 ms (`:3008-3047`, `:3506-3527`) | non provato |

Quando una sessione uccisa diventa EXITED: serve `session-layout.kdl` nella sua cartella. Lo
scrive il ticker di serializzazione ogni `serialization_interval` (default 60 s,
`background_jobs.rs:124,183-195`, se `session_serialization` è attivo, `screen.rs:11405-11409`) o
`save_session()` / `zellij action save-session`. All'uscita il server cancella solo
`session-metadata.kdl` (`background_jobs.rs:714-726`). Nel test una sessione in background (senza
client) uccisa dopo circa 100 s non è risultata EXITED (cartella sparita), mentre la stessa sessione
dopo `zellij action save-session` lo è diventata: la serializzazione periodica sembra richiedere un
client collegato (da verificare). Il layout salvato contiene i comandi in primo piano scoperti dal
sistema, con `start_suspended true`, e omette la shell di default: uno startup command già
terminato in `exec $SHELL` non viene rieseguito alla resurrezione (esperimento E11).

Non uccidere la sessione corrente con `kill_sessions`: il plugin muore con il server.

CLI: `zellij kill-session <nome>` (`src/commands.rs:124-136`), `zellij delete-session <nome> [--force]`
(`:138-154`; senza `--force` su sessione viva: "exists and is active, use --force", exit 1;
sessione inesistente: "not found", exit 2, esperimento E7).

---

## 5. Rinomina della sessione corrente

```rust
pub fn rename_session(name: &str)      // shim.rs:1629-1634, permesso ChangeApplicationState (zellij_exports.rs:5535)
```

Semantica (`zellij_exports.rs:3382-3392` → `Action::RenameSession` → `screen.rs:11476-11552`):
1. `/` nel nome → errore nel log, nessuna azione.
2. Se il nome è in `peer_sessions_cache` o in `resurrectable_sessions_cache` → errore
   "A session by this name already exists." / "A resurrectable session by this name exists"
   inviato come `LogError` al client (nel log del client), nessun evento al plugin.
3. Altrimenti: aggiorna `ModeInfo.session_name` (arriva un `ModeUpdate`), rinomina il socket in
   `ZELLIJ_SOCK_DIR` e la cartella `session_info` con `std::fs::rename`, aggiorna la variabile
   d'ambiente `ZELLIJ_SESSION_NAME` del server (`:11544`).

Trappola grave (esperimento E5b): le cache si riempiono solo con una scansione (sezione 2). Con
cache vuota la rinomina su un nome già usato **passa**, e `rename` del socket sovrascrive il socket
dell'altra sessione, che resta viva ma irraggiungibile (processo orfano). Prima di
`rename_session` chiama `get_session_list()` e rifiuta tu i nomi in `live_sessions` e
`resurrectable_sessions` (come fa il session-manager, `main.rs:1038-1062`).

CLI: `zellij action rename-session <nome>` (`cli.rs:1359`), stessa logica.

---

## 6. Comandi esterni

```rust
pub fn run_command(cmd: &[&str], context: BTreeMap<String, String>)                 // shim.rs:829-841: env vuoto, cwd "."
pub fn run_command_with_env_variables_and_cwd(cmd: &[&str], env_variables: BTreeMap<String,String>, cwd: PathBuf, context: BTreeMap<String,String>) // shim.rs:843-861
Event::RunCommandResult(Option<i32> /*exit code*/, Vec<u8> /*stdout*/, Vec<u8> /*stderr*/, BTreeMap<String,String> /*context*/) // data.rs:992
```
Permesso: `RunCommands` (`zellij_exports.rs:5462`). Serve `subscribe(&[EventType::RunCommandResult])`.

Semantica (`zellij_exports.rs:2540-2564`, `background_jobs.rs:307-353`):
- `cmd[0]` è l'eseguibile cercato nel `PATH` del server, il resto sono argomenti: **nessuna shell**;
  per pipe o espansioni usa `["sh", "-c", "..."]`.
- Ambiente: quello del processo server (`tokio::process::Command::new(...).envs(env_variables)`
  aggiunge solo le variabili passate). Verificato (esperimento P2): il figlio vede `HOME`, `PATH`,
  `SHELL`, `TMPDIR`, `ZELLIJ=0`, `ZELLIJ_SESSION_NAME=<sessione corrente, aggiornata dopo rename>`,
  `ZELLIJ_SOCKET_DIR`/`ZELLIJ_CONFIG_DIR` se erano impostate al lancio; **non** `ZELLIJ_PANE_ID`.
- cwd: `run_command` passa `"."`, tradotto in `plugin_cwd` (= `/host`, cioè la cwd del pannello
  focalizzato al lancio del plugin; esperimento P2: `PWD=/var/tmp`). Con la variante estesa,
  `PathBuf::from("/host")` o un path assoluto dell'host (`translate_plugin_path`,
  `zellij_exports.rs:142-157`).
- stdin è `/dev/null`; stdout/stderr catturati interi; l'evento arriva alla fine, al plugin e al
  client di origine. Se lo spawn fallisce (eseguibile assente): `exit_code = Some(2)`, stderr con
  il messaggio (`background_jobs.rs:339-349`).
- `context` torna invariato: usalo per distinguere le richieste (`"op" => "zoxide"`).
- La CLI `zellij` funziona da dentro `run_command` (esperimento P2/P4): `zellij ls` mostra
  "(current)", `zellij action list-tabs` senza `-s` usa `ZELLIJ_SESSION_NAME`
  (`src/commands.rs:404-453`), `zellij attach --create-background <altro>` crea una sessione in
  background, `zellij -s <altro> action write-chars ...` scrive nei suoi pannelli. Unico divieto:
  `attach` alla sessione corrente (panic "You are trying to attach to the current session",
  `commands.rs:803-807`).
- `zoxide query -l -s` dall'interno del plugin funziona (esperimento P3).

Alternative: `exec_cmd` è deprecata e richiede `_allow_exec_host_cmd` (`shim.rs:819`,
`zellij_exports.rs:2515-2538`): non usarla. Per comandi interattivi usa i pannelli:
`open_command_pane(CommandToRun, context) -> Option<PaneId>` (`shim.rs:592`; `CommandToRun { path, args, cwd }`,
`data.rs:2844-2864`), `open_command_pane_in_new_tab(...) -> (Option<usize>, Option<PaneId>)` (`shim.rs:994`),
`open_command_pane_background` (`shim.rs:787`, pannello soppresso). Eventi: `CommandPaneOpened(u32, Context)`,
`CommandPaneExited(u32, Option<i32>, Context)` (`data.rs:1003-1004`).

---

## 7. Filesystem dell'host e lettura di sesh.toml

Mappature WASI (`plugin_loader.rs:420-476`, creati in `:48-60`; path reali in
`wasm_bridge.rs:116-163` e `consts.rs:99-109`):

| Path nel plugin | Path reale sull'host | Note |
| --- | --- | --- |
| `/host` | `plugin_cwd`: cwd passata al lancio (`cwd` del keybinding/alias/CLI) oppure cwd del pannello focalizzato (`pty.rs:1996-2033`), altrimenti cwd del server (`lib.rs:2196`) | cambia con `change_host_folder` |
| `/data` | `~/.cache/zellij/<uuid-del-server>/<url plugin>/<plugin_id>-<client_id>/` | per istanza; cancellata all'unload (`wasm_bridge.rs:546-561`); l'uuid è nuovo a ogni server (`consts.rs:100-103`) |
| `/cache` | `~/.cache/zellij/<url plugin>/plugin_cache/` | persistente, condivisa da tutte le istanze e sessioni dello stesso URL (anche con configurazione diversa) |
| `/tmp` | `$TMPDIR/zellij-<uid>/` (`ZELLIJ_TMP_DIR`, `consts.rs:333`) | condivisa, temporanea; contiene anche `zellij-log/` |

Su Linux l'URL non viene sanificato (`make_plugin_url_path_safe` è identità, `wasm_bridge.rs:62-64`):
la cartella si chiama letteralmente `file:/path/to/zesh.wasm` (esperimento P7). Spostare il `.wasm`
cambia `/cache` e la chiave dei permessi.

Verificato dal vivo (esperimento P1): `std::env::current_dir()` = `/`; `read_dir("/")`,
`read_dir("/home")` e `read_to_string("/etc/hostname")` falliscono con `ENOENT` (os error 44): fuori
dalle 4 preopen non esiste nulla. Il plugin vede l'**intero ambiente del server** (`inherit_env`,
`plugin_loader.rs:447`): `std::env::var("HOME")`, `PATH`, `SHELL`, `ZELLIJ_SESSION_NAME` funzionano
dentro il WASM (142 variabili nel test).

`FullHdAccess` + `change_host_folder(PathBuf)` (`shim.rs:2535`, permesso `zellij_exports.rs:5602-5604`):
ricrea il contesto WASI con `/host` montato sulla nuova cartella (`wasm_bridge.rs:1063-1085`),
arriva `Event::HostFolderChanged(PathBuf)` o `FailedToChangeHostFolder` (`data.rs:1012-1013`) e
il pty registra la nuova cwd del plugin (`plugins/mod.rs:1191-1204`). I path restano `/host/...`:
non esiste un accesso con path assoluti, nemmeno con `FullHdAccess`. `scan_host_folder` serve solo
per il filepicker.

Per `~/.config/sesh/sesh.toml` (verifica: `HOME` è noto al plugin; il file non è leggibile
direttamente perché `/host` è la cwd del pannello):

| Strada | Permessi | Giudizio |
| --- | --- | --- |
| `run_command(&["sh","-c","cat \"${XDG_CONFIG_HOME:-$HOME/.config}/sesh/sesh.toml\""], ctx)` e parsing in `RunCommandResult` | `RunCommands` (serve comunque per zoxide) | **consigliata**: zero permessi extra, funziona anche con `--config` passato in configurazione (`cat "$1"` con path esplicito), asincrona (una `Timer`/stato "loading") |
| `change_host_folder(HOME/.config/sesh)` poi `std::fs::read_to_string("/host/sesh.toml")` | `FullHdAccess` | sincrono ma cambia `/host` (perdi la cwd del pannello, da salvare prima da `get_plugin_ids().initial_cwd`) e chiede un permesso "Full access to the hard-drive" |
| alias con `cwd "/home/utente/.config/sesh"` | nessuno | `/host` = quella cartella fissa; perdi la cwd del pannello (arriva però `caller_cwd` in configurazione, sezione 13); path non espanso (`~` non supportato nell'alias, `kdl/mod.rs:5520`) (da verificare) |

---

## 8. Persistenza tra sessioni (sesh last)

Verificato (esperimento P7): scritto `/cache/last` in una sessione, letto in un'altra sessione e
in un'altra istanza (`Ok("cache-value")`); `/data/last` non esisteva nella nuova istanza; `/tmp/zesh-last`
esisteva (stessa `ZELLIJ_TMP_DIR`) ma è cancellabile dal sistema.

Ciclo di vita reale:
- `/data`: `ZELLIJ_SESSION_CACHE_DIR` = `~/.cache/zellij/<Uuid::new_v4() per processo server>`
  (`consts.rs:100-103`) → diverso per ogni sessione, cancellato all'unload del plugin
  (`wasm_bridge.rs:546-561`); la cartella uuid resta vuota sul disco. **Inutile per "last".**
- `/cache`: `~/.cache/zellij/<url>/plugin_cache/` (`wasm_bridge.rs:130-134`), mai cancellato da
  Zellij, condiviso tra sessioni, istanze e client. **È il posto giusto per `last`.** Scrivi prima
  di chiamare `switch_session*` (dopo la chiamata il client viene rimosso e l'istanza può morire).
- Alternativa robusta se si vuole un path leggibile dall'utente o condiviso con altri strumenti:
  `run_command(&["sh","-c","printf %s \"$1\" > \"$HOME/.local/state/zesh/last\"", "sh", name])`
  (richiede solo `RunCommands`), con lettura analoga.
- `get_session_environment_variables()` (`shim.rs:188`, permesso `ReadSessionEnvironmentVariables`)
  dà l'ambiente registrato alla creazione della sessione: non serve, l'ambiente è già visibile.

Pseudo-codice:
```
on_connect(target):
    current = mode_info.session_name
    if current != target: fs::write("/cache/last", current)   // ignora errori
    switch_session_with_*(target, ...)
    close_self()
sesh_last():
    last = fs::read_to_string("/cache/last")?            // poi verifica che esista in get_session_list()
```

---

## 9. UI: lancio, finestra, tasti, componenti, colori

### Lancio come pannello floating

Keybinding (`zellij-utils-0.45.1/src/kdl/mod.rs:2126-2181`, doc `references/keybindings.md:1048-1082`):
```kdl
keybinds { shared_except "locked" {
    bind "Ctrl y" { LaunchOrFocusPlugin "file:/path/zesh.wasm" { floating true; move_to_focused_tab true; config "/custom/sesh.toml"; } }
} }
```
Opzioni booleane: `floating`, `in_place`, `close_replaced_pane`, `move_to_focused_tab`,
`skip_plugin_cache`; `cwd` imposta la cwd iniziale (`:2156`); **tutti gli altri figli diventano
configurazione del plugin** (`parse_plugin_user_configuration`, `:2155`; la doc dice "non
specificato", il codice sì). Semantica (`route.rs:1449-1472` → `screen.rs:10938-11037`): se esiste
un plugin con stessa URL **e stessa configurazione** lo focalizza (`move_to_focused_tab` lo sposta
nel tab corrente), altrimenti lo lancia con cwd = cwd del pannello focalizzato (`pty.rs:2013-2033`).

CLI: `zellij action launch-or-focus-plugin --floating --move-to-focused-tab -c "config=/x" file:/path/zesh.wasm`
(`cli.rs:1317-1335`), stampa `plugin_<id>`. Funziona solo con un client collegato: in una sessione
senza client non succede nulla ("No connected clients found", `screen.rs:11032-11034`, esperimento E14).
`zellij plugin --floating file:...` lancia sempre una nuova istanza (`src/main.rs:105-157`).

### Finestra del plugin

| Funzione | Semantica | Riferimento |
| --- | --- | --- |
| `hide_self()` | sopprime il pannello (`SuppressPane`), istanza viva, eventi continuano; arriva `Event::Visible(false)` | `shim.rs:879`, `zellij_exports.rs:2616-2623` |
| `show_self(should_float_if_hidden: bool)` | `FocusPluginPaneWithId`: riporta il pannello (floating se richiesto), lo focalizza e cambia tab | `shim.rs:895`, `zellij_exports.rs:2631-2639` |
| `close_self()` | chiude il pannello e scarica il plugin | `shim.rs:912`, `zellij_exports.rs:2667-2681` |
| `set_selectable(bool)` | pannello non focalizzabile (per barre); per un picker lascia `true` (default) | `shim.rs:74` |
| `rename_plugin_pane(get_plugin_ids().plugin_id, "zesh")` | titolo del pannello (il default è l'URL del `.wasm`) | `shim.rs:1501`, `session-manager/src/main.rs:90` |
| `show_cursor(Option<(x, y)>)` | cursore nel campo di ricerca | `shim.rs:85` |
| `set_timeout(secs: f64)` → `Event::Timer(f64)` | poll periodico (session list) | `shim.rs:811`, `data.rs:964` |

Nessuna di queste richiede permessi. Un plugin lanciato floating tramite keybinding e nascosto con
`hide_self` viene rifocalizzato dallo stesso keybinding (`LaunchOrFocusPlugin` trova l'istanza).

### Evento `Key` (0.45)

```rust
Event::Key(KeyWithModifier)                                      // data.rs:960
pub struct KeyWithModifier { pub bare_key: BareKey, pub key_modifiers: BTreeSet<KeyModifier> } // data.rs:109-112
pub enum BareKey { PageDown, PageUp, Left, Down, Up, Right, Home, End, Backspace, Delete, Insert, F(u8), Char(char), Tab, Esc, Enter, CapsLock, ScrollLock, NumLock, PrintScreen, Pause, Menu } // data.rs:188-211
pub enum KeyModifier { Ctrl, Alt, Shift, Super }                 // data.rs:296-301
```
Helper (`data.rs:442-632`): `new(BareKey)`, `with_ctrl_modifier()/with_alt_modifier()/with_shift_modifier()`,
`has_no_modifiers()`, `has_modifiers(&[KeyModifier])`, `has_only_modifiers(&[..])`,
`is_key_without_modifier(BareKey)`, `is_key_with_ctrl_modifier(BareKey)`, `..._alt_/_shift_/_super_`,
`is_cancel_key()`, `strip_common_modifiers`. `PartialEq`/`Hash` trattano `Char('A')` come
`Char('a')` + `Shift` (`:114-153`). Il pattern del session-manager:
`BareKey::Char('c') if key.has_modifiers(&[KeyModifier::Ctrl])` (`main.rs:481`). Il plugin riceve i
tasti solo quando è focalizzato; i tasti del keybinding di Zellij non arrivano (li prende il server).

### Componenti UI (`zellij-tile-0.45.1/src/ui_components/`)

| Componente | API | Riferimento |
| --- | --- | --- |
| `Text` | `Text::new(s)`, `.selected()`, `.opaque()`, `.disabled()`, `.dim_range(r)/dim_indices/dim_substring`, `.unbold_*`, `.color_range(level: usize, r)/color_indices/color_substring/color_all` (livelli 0-3 = `emphasis_0..3` del tema), `.error_color_*`, `.success_color_*`; `print_text(Text)`, `print_text_with_coordinates(Text, x, y, width: Option<usize>, height: Option<usize>)` | `text.rs:6-12,27-366,434-455` |
| `Table` | `Table::new().add_row(Vec<impl ToString>).add_styled_row(Vec<Text>)`; `print_table_with_coordinates(table, x, y, w, h)`; la prima riga è l'intestazione | `table.rs:5-22,44-61` |
| `NestedList` | `NestedListItem::new(s).indent(n).selected()` + gli stessi `color_*`; `print_nested_list_with_coordinates(Vec<NestedListItem>, x, y, w, h)` | `nested_list.rs:6-60,143-161` |
| `Ribbon` | `print_ribbon_with_coordinates(Text, x, y, w, h)` (tab/pulsanti) | `ribbon.rs:8` |

I componenti sono serializzati come sequenze DCS (`ESC P z text;...`) e colorati dal server con il
tema dell'utente: non servono permessi e il plugin non gestisce i colori. Testo "grezzo" via
`println!` funziona ma senza stile (il plugin di prova lo usa). Per il colore manuale usa
`ModeInfo.style.colors: Styling` (`data.rs:1430-1478`: `text_unselected/text_selected/list_selected/...`
come `StyleDeclaration { base, background, emphasis_0..3: PaletteColor }`, `PaletteColor::Rgb((u8,u8,u8)) | EightBit(u8)`,
`data.rs:1266-1269`) con sequenze ANSI proprie. `ModeInfo` arriva con `EventType::ModeUpdate`
(`data.rs:1779-1803`: `mode`, `style`, `session_name`, `shell`, `editor`, `keybinds`).

Resize: Zellij richiama `render(rows, cols)` con la nuova dimensione; nessun evento dedicato.
`Event::Visible(bool)` (`data.rs:972`) segnala quando il pannello è visibile (il session-manager lo
usa per fermare il timer).

---

## 10. Pipe e messaggi

```rust
fn pipe(&mut self, pipe_message: PipeMessage) -> bool   // lib.rs:43-45; payload None = pipe terminata
pub struct PipeMessage { pub source: PipeSource, pub name: String, pub payload: Option<String>, pub args: BTreeMap<String,String>, pub is_private: bool } // data.rs:3064-3070
pub enum PipeSource { Cli(String /*pipe_id*/), Plugin(u32), Keybind }   // data.rs:3057-3061
pub fn cli_pipe_output(pipe_name: &str, output: &str)       // shim.rs:1653: testo sullo stdout del comando CLI
pub fn block_cli_pipe_input(pipe_name: &str)                // shim.rs:1645
pub fn unblock_cli_pipe_input(pipe_name: &str)              // shim.rs:1637
pub fn pipe_message_to_plugin(MessageToPlugin)              // shim.rs:1661; MessageToPlugin builder data.rs:2930-3003
pub fn load_new_plugin(url, config: BTreeMap, load_in_background: bool, skip_plugin_cache: bool) // shim.rs:2500
```
Permessi: `ReadCliPipes` per le tre funzioni `*cli_pipe*` (`zellij_exports.rs:5580-5582`);
`MessageAndLaunchOtherPlugins` per `pipe_message_to_plugin` (`:5583`); `ChangeApplicationState` per
`load_new_plugin` (`:5551`). Ricevere `pipe()` non richiede permessi.

CLI (`cli.rs:678-697`, `:1379`; doc `references/cli.md:1033-1060,1400-1420`):
- `zellij pipe --name N --plugin file:/path/zesh.wasm [-c k=v,k2=v2] [-a k=v] -- payload`
- `zellij action pipe --name N --plugin URL [--floating-plugin true|false] [--in-place-plugin ..] [--plugin-cwd DIR] [--plugin-title T] [--force-launch-plugin] [--skip-plugin-cache] -- payload`
- senza `--plugin`: broadcast a tutti i plugin in esecuzione (`plugins/mod.rs:1334-1351`,
  `is_private = false`); con `--plugin`: `is_private = true` (`:1373`).
- senza payload e stdin non-terminale: una riga di stdin per messaggio, poi `payload: None` alla
  fine (`zellij-client/src/cli_client.rs:137-160`).

Ciclo CLI (`cli_client.rs:161-200`, `pipes.rs:140-294`): il comando resta bloccato finché il pipe
è "in lavorazione"; al ritorno da `pipe()` Zellij sblocca da solo salvo `block_cli_pipe_input`;
`unblock_cli_pipe_input` sblocca esplicitamente; `cli_pipe_output` scrive sullo stdout del comando
senza sbloccarlo (il server lo instrada al client del pipe, `lib.rs:1330-1362`). Se il comando non
è in pipe (stdin terminale) esce con 0 allo sblocco (`cli_client.rs:168-175`); `LogError` dal
server → exit 2 (`:193-196`). Esperimenti E10b-E10e: pipe verso plugin già attivo rc=0 senza nuova
istanza; `--plugin-configuration` diversa → **nuova istanza** (configurazione ricevuta in `load`);
`zellij pipe` di primo livello e broadcast rc=0.

Identità del plugin: URL (`RunPluginLocation`) + configurazione completa
(`wasm_bridge.rs:1664-1683`, `get_or_load_plugins :1836-1891`). Se nessuna istanza corrisponde, il
pipe **lancia** il plugin come pannello (floating di default, `plugins/mod.rs:945`), con cwd =
`--plugin-cwd` o cwd corrente del comando (`actions.rs:1953-1956`); non esiste un lancio "in
background" via pipe: per quello usa `load_plugins` in config (sezione 13) o
`load_new_plugin(url, cfg, true, false)` da un altro plugin. Le pipe verso plugin in attesa di
permessi vengono accodate (`wasm_bridge.rs:1198-1215`). In una sessione **senza client** il pipe
verso un plugin non attivo resta bloccato (timeout, esperimento E10): da `run_command` indirizza
solo sessioni con client, o usa `--plugin` solo quando il plugin è già attivo.

Keybinding `MessagePlugin` (`kdl/mod.rs:2244-2302`): `MessagePlugin "file:/x.wasm" { name "connect"; payload "proj"; launch_new false; skip_cache false; floating true; title "zesh"; cwd "/dir"; k "v" }`
→ `Action::KeybindPipe` con `PipeSource::Keybind`, `is_private = true`, configurazione = figli
non riservati (`:2272-2277`); se `name` manca usa l'URL del plugin come nome (`:2281-2286`); lancia
il plugin se non attivo con la stessa configurazione (`plugins/mod.rs:986-1054`). `args` non
supportato dal keybinding (`:2291`).

Plugin→plugin: `pipe_message_to_plugin(MessageToPlugin::new("name").with_plugin_url("zellij:OWN_URL").with_payload(..).with_args(..).new_plugin_instance_should_float(true))`;
`zellij:OWN_URL` viene sostituito con l'URL del mittente e viene aggiunta `caller_cwd` alla
configurazione se manca (`zellij_exports.rs:836-856`). Attenzione: aggiungere `caller_cwd` cambia la
configurazione, quindi l'identità, e può lanciare una seconda istanza.

---

## 11. Regole sul nome di sessione

| Regola | Dove viene applicata | Effetto |
| --- | --- | --- |
| non vuoto dopo `trim()` | `validate_session_name`, `zellij-utils-0.45.1/src/sessions.rs:521-526` (CLI e reconnect dopo `switch_session`) | "Session name cannot be empty..." + `process::exit(1)` del client (`:536-540`) |
| diverso da `.` e `..` | `sessions.rs:527-529` | "Invalid session name" + exit 1 |
| nessun `/` | `sessions.rs:530-532`; server: `zellij_exports.rs:2971-2976` (switch), `:3384` (rename) | CLI: errore ed exit 1; plugin: errore nel log, nessuna azione |
| `len(ZELLIJ_SOCK_DIR) + 1 + len(nome) < 108` byte (macOS 104) | `check_ipc_pipe_length`, `zellij-client/src/lib.rs:357-371`; limite `ZELLIJ_SOCK_MAX_LENGTH`, `consts.rs:325-329` | "Error: the IPC socket path is too long (N bytes, max 107)" + exit 1 del client. `ZELLIJ_SOCK_DIR` = `$ZELLIJ_SOCKET_DIR` o `$XDG_RUNTIME_DIR/zellij` o `$TMPDIR/zellij-<uid>`, più `/contract_version_1` (`consts.rs:336-347`) |
| nome già vivo (`switch`) | nessuna: attacca alla sessione esistente | layout/cwd ignorati |
| nome già vivo o EXITED (`rename`) | solo contro le cache dello screen (sezione 5) | collisione possibile se la cache è vecchia |
| spazi e Unicode | ammessi (esperimento E12: `zesh test spaces`, `zesh-tést-ü` creati e uccisi) | il nome è un file socket: evita caratteri problematici per le shell |
| prefisso | la CLI accetta prefissi unici in `attach` (`sessions.rs:412-433`); i plugin no | passa sempre il nome esatto |

Il session-manager rifiuta `len() >= 108` e `/` prima di chiamare l'API (`main.rs:1018-1027`): non
basta (il limite reale dipende dalla cartella socket). Pseudo-codice:
```
fn valida(nome) -> Result<(), String>:
    t = nome.trim(); if t.is_empty() || t == "." || t == ".." || t.contains('/') { Err(...) }
    sock_dir = env ZELLIJ_SOCKET_DIR | XDG_RUNTIME_DIR + "/zellij" | TMPDIR("/tmp") + "/zellij-<uid>"   // uid non noto nel WASM: usa TMPDIR e 108 - 32 di margine, o "da configurazione"
    if sock_dir.len() + "/contract_version_1/".len() + t.len() >= 108 { Err("nome troppo lungo") }
```
Nota sesh: `namer` sostituisce già `.`, `:` e spazi con `_` (vedi `sesh-connect.md`); mantienilo.

---

## 12. Startup command in una nuova sessione

Obiettivo: come `tmux new-session -d -s N -c DIR` + `send-keys "cmd" Enter`: la sessione nasce
con il comando lanciato e **poi** una shell interattiva nello stesso pannello.

### (a) `switch_session_with_layout` + layout KDL generato — consigliata

Layout di esempio (parser: `kdl_layout_parser.rs:431-476`; `cwd` globale/tab/pane `:410-417,1190,1831`;
`parse_path` espande `~` e variabili con `shellexpand::full`, `:418-430`):
```kdl
layout {
    cwd "/path/del/progetto"                   // cwd globale: i cwd di tab e pane relativi vengono uniti a questo
    tab name="nome-sessione" {
        pane command="sh" {
            args "-c" "<startup command>; exec \"$SHELL\""
            close_on_exit true                 // hold_on_close = false: il pannello si chiude se la shell esce
            // start_suspended false (default): il comando parte subito
        }
    }
}
```
Verificato (esperimento P9 e E4): il pannello stampa l'output dello startup command e mostra il
prompt della shell nella cwd giusta; `list-panes` riporta `COMMAND=/usr/bin/zsh` (processo in primo
piano) e il titolo del terminale. Limiti: è un "pannello comando" (`Run::Command`,
`input/layout.rs:256-263`, `RunCommand { command, args, cwd, hold_on_close, hold_on_start }`,
`input/command.rs:60-70`): con `close_on_exit` omesso, all'uscita della shell resta il banner
"exit code" invece di chiudersi; il comando non viene salvato per la resurrezione (sezione 4).
`$SHELL` è quello dell'ambiente del server (ereditato dal client che ha creato la sessione); in
alternativa usa `ModeInfo.shell` (`data.rs:1787`) e scrivi `exec /usr/bin/zsh`. Per più finestre
sesh (`windows`): un `tab` per finestra, con `cwd` e `pane command=...` propri. Quoting: i valori
KDL vanno tra `"`, con `\"` e `\\` escapati; il plugin deve escapare il nome del progetto e il
comando.

### (b) CLI `zellij` via `run_command`

Sequenza: `zellij attach --create-background NOME` (`cli.rs:328-384`, `src/commands.rs:754-801`,
`zellij-client/src/lib.rs:1638-1700`), poi `zellij -s NOME action write-chars 'cmd'` +
`zellij -s NOME action write 13` (o `send-keys Enter`, o `write-chars` con `\n` finale), poi
`switch_session(Some(NOME))`. Verificato (esperimenti E1, E2d-f, P4): tutto funziona anche da
dentro `run_command`. Limiti osservati:
- `options --default-cwd DIR` dopo `attach --create-background` non ha avuto effetto (cwd = cwd del
  comando, esperimento E1b): la cwd va data con `--layout file.kdl` (`cwd "..."`, esperimento E4) o
  con `cd DIR && zellij attach -b ...`.
- La sessione in background ha dimensione fissa 50x50 (`zellij-client/src/lib.rs:1663`): `new-tab`
  e layout con più pannelli falliscono con "Not enough room for panes" e lasciano tab vuoti
  (esperimenti E3, E13, log `tab/mod.rs:1777`); i plugin non si lanciano (E14).
- `write-chars` arriva alla shell solo quando è pronta: subito dopo la creazione i tasti possono
  perdersi durante l'init della shell (E2 fallito a 1 s, riuscito dopo); serve un'attesa o un
  controllo con `dump-screen --pane-id terminal_0`.
- Tre processi e tre round-trip asincroni (`RunCommandResult`) prima dello switch; errori solo via
  stderr/exit code.
- `zellij attach --create-background NOME -- cmd args` (`initial_command`, `cli.rs:373-383`) crea
  un pannello comando (non una shell), come (a) ma senza controllo del layout.

### (c) Altre strade

- `switch_session_with_cwd` + `write_chars` dopo lo switch: impossibile, il plugin muore con il
  cambio di sessione; servirebbe un secondo plugin lanciato nella nuova sessione (`load_plugins`)
  con un pipe.
- `new_tab(name, cwd)` / `open_command_pane_in_new_tab` nella **sessione corrente**: equivalente di
  `tmux new-window -c DIR` (verificato: esperimento P12, `new_tab(Some("newtab"), Some("/var/tmp"))`),
  utile per `sesh connect` in "modalità tab" ma non crea sessioni.
- `run_action(Action, ctx)` (`shim.rs:2891`, permesso `RunActionsAsUser`): esegue qualunque
  `Action` (anche `SwitchSession`, `NewTab`, `WriteChars`) e restituisce `Event::ActionComplete`;
  non aggiunge nulla rispetto alle funzioni dedicate.

Confronto:

| Strada | Permessi | Sincronia | Layout/cwd | Startup command | Rischi |
| --- | --- | --- | --- | --- | --- |
| (a) layout generato | `ChangeApplicationState` | una chiamata, nessun esito | pieni (tab, pane, cwd per livello) | pannello comando `sh -c "cmd; exec $SHELL"` | quoting KDL; errore di parsing silenzioso (validare prima con `parse_layout`, `shim.rs:1782`, permesso `ReadApplicationState`); banner exit se `close_on_exit` manca |
| (b) CLI | `RunCommands` + `ChangeApplicationState` | 2-3 round-trip asincroni | solo con file di layout o `cd` | tasti nella shell reale (identico a tmux) | tasti persi durante l'init; sessioni 50x50 senza client; più processi |
| (c) `new_tab` nella sessione corrente | `ChangeApplicationState` | sincrona (`Option<usize>`) | cwd del tab | no (o pannello comando) | non è una sessione |

---

## 13. Configurazione del plugin, alias, load_plugins

- `load(configuration: BTreeMap<String, String>)` riceve tutte le coppie chiave/valore come
  stringhe (`lib.rs:34`, decodifica in `register_plugin!`, `lib.rs:113-128`). Provenienze
  (`references/plugin-loading.md:288-317`): figli di `plugin location="..." { k "v" }` in un
  layout; figli dell'alias; figli di `LaunchPlugin`/`LaunchOrFocusPlugin`/`MessagePlugin` nel
  keybinding; `-c k=v,k2=v2` sulla CLI (`zellij plugin`, `zellij action launch-or-focus-plugin`,
  `zellij pipe --plugin-configuration`); `config` di `load_new_plugin`/`MessageToPlugin`.
- `Event::PluginConfigurationChanged(BTreeMap)` (`data.rs:1027`) arriva se la configurazione viene
  cambiata a runtime (reconfigure).
- Alias (`kdl/mod.rs:5508-5530`, `input/plugins.rs:18-31`):
  ```kdl
  plugins {
      zesh location="file:/path/zesh.wasm" { config "~/.config/sesh/sesh.toml"; }   // valori non espansi
  }
  ```
  poi `LaunchOrFocusPlugin "zesh" { floating true }` o `zellij pipe --plugin zesh`. L'alias con
  `cwd "..."` fissa `/host` e riceve `caller_cwd` (cwd del pannello) in configurazione
  (`pty.rs:2042-2045`, `references/plugin-loading.md:373-375`).
- `load_plugins { zesh }` / `load_plugins { file:/path/zesh.wasm { config "..." } }` carica il plugin
  in background all'avvio della sessione (`kdl/mod.rs:5455-5457` → `Config.background_plugins`,
  `input/config.rs:41`); utile per rispondere ai pipe senza prima lancio visibile, ma il plugin in
  background **non ha un pannello**: per mostrarsi usa `show_self(true)` (verificato nel
  codice: `FocusPluginPaneWithId` con `should_float_if_hidden`, `zellij_exports.rs:2631-2639`)
  (da verificare dal vivo).
- L'utente passa le opzioni (path del config, comando zoxide, ecc.) con una di queste vie; la
  precedenza è: configurazione esplicita del lancio > alias (merge: `layout.rs:122-146`, l'alias
  fa da base e la configurazione del lancio sovrascrive). Chiavi diverse = istanze diverse (sezione 10).
- Location: `file:/abs/path.wasm`, `file:~/path.wasm` (espanso), `file:rel/path.wasm` (relativo
  alla cwd del lancio), `zellij:<builtin>`, `http(s)://` (`input/layout.rs:592-632`).

---

## 14. Informazioni di contesto

| Dato | Come | Riferimento / esito |
| --- | --- | --- |
| nome sessione corrente | `ModeInfo.session_name` (evento `ModeUpdate`) o `env::var("ZELLIJ_SESSION_NAME")` | `data.rs:1785`; esperimento P1/P8 |
| id e cwd iniziale | `get_plugin_ids() -> PluginIds { plugin_id: u32, zellij_pid: u32, initial_cwd: PathBuf, client_id: ClientId }`; `initial_cwd` = cwd del pannello focalizzato al lancio (= `/host`) | `shim.rs:101`, `data.rs:2765-2770`, `zellij_exports.rs:933-953`; esperimento P1 (`/var/tmp`) |
| versione | `get_zellij_version() -> String` ("0.45.1"); nel plugin `VERSION` (`prelude`) è la versione di zellij-tile per confronti | `shim.rs:112`, `prelude.rs:3` |
| cwd del pannello focalizzato ("sesh root") | `get_focused_pane_info() -> Result<(usize /*tab index*/, PaneId), String>` + `get_pane_cwd(PaneId) -> Result<PathBuf, String>` (permesso `ReadApplicationState`, timeout 100 ms); **quando il plugin è focalizzato restituisce il plugin stesso** e `get_pane_cwd` fallisce ("Cannot get CWD for plugin pane N", esperimento P3) | `shim.rs:208,2093`, `zellij_exports.rs:1242-1293,4418-4477` |
| soluzione per "root" | usare `initial_cwd` di `get_plugin_ids()` (la cwd del pannello da cui il plugin è stato lanciato); oppure dagli eventi `PaneUpdate(PaneManifest)`/`SessionUpdate` cercare il pannello terminale `is_focused && !is_plugin` nel tab attivo (`get_focused_pane(tab_position, &manifest)`, `shim.rs:2819`) e chiedere `get_pane_cwd(PaneId::Terminal(id))`; la cwd nei manifest arriva anche con `Event::CwdChanged(PaneId, PathBuf, Vec<ClientId>)` (`data.rs:1024`) | — |
| comando in esecuzione in un pannello | `get_pane_running_command(PaneId) -> Result<Vec<String>, String>` | `shim.rs:2009` |
| contenuto di un pannello (preview) | `get_pane_scrollback(PaneId, full: bool) -> Result<PaneContents, String>` (permesso `ReadPaneContents`), solo nella sessione corrente; per altre sessioni `zellij -s NOME action dump-screen --pane-id terminal_N` via `run_command` | `shim.rs:1890`, `zellij_exports.rs:5618`, `cli.rs:782-798` |
| tab/pannelli di altre sessioni | `SessionInfo.tabs` e `.panes` dalla scansione (metadati scritti ogni 1 s) | sezione 2 |
| shell di default | `ModeInfo.shell: Option<PathBuf>` | `data.rs:1787`; esperimento P1 (`/usr/bin/zsh`) |

---

## 15. Verifica di compilazione

Crate di prova: `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/e4aea111-5120-4200-bb89-a239c0581373/scratchpad/zellij-api/probe`
(`Cargo.toml` con `zellij-tile = "=0.45.1"`, `src/main.rs` che chiama ogni API citata qui con i tipi
esatti: `subscribe`, `request_permission`, `get_plugin_ids`, `get_zellij_version`, `get_session_list`,
`get_focused_pane_info`, `get_pane_cwd`, `get_pane_info`, `get_pane_running_command`,
`get_session_environment_variables`, `run_command`, `run_command_with_env_variables_and_cwd`,
`set_timeout`, tutti gli eventi usati, `pipe` con `block/cli_pipe_output/unblock`, componenti UI,
`switch_session*` con i 4 `LayoutInfo`, `new_tab`, `new_tabs_with_layout`, `open_command_pane`,
`open_command_pane_in_new_tab`, `open_terminal`, `write*`, `kill_sessions`, `delete_dead_session`,
`rename_session`, `change_host_folder`, `hide_self/show_self/close_self`, `switch_to_input_mode`,
`rename_plugin_pane`, `show_cursor`, `pipe_message_to_plugin`, `load_new_plugin`).

Esito (2026-10-21): `cargo check -q` nativo → exit 0; `cargo check -q --target wasm32-wasip1` → exit 0.

Plugin di prova dal vivo: `.../scratchpad/zellij-api/probe-live` (`cargo build --release --target wasm32-wasip1`,
1 m 31 s, `probe_live.wasm` 1,6 MB), usato per gli esperimenti P1-P12.

---

## 16. Esperimenti eseguiti

Ambiente: `ZELLIJ_SOCKET_DIR=~/.claude/tmp/zt-api/sock`, `XDG_CACHE_HOME=.../cache`,
`ZELLIJ_CONFIG_DIR=.../config` (solo `show_startup_tips false`, `show_release_notes false`),
`TMPDIR=.../tmp`; zellij 0.45.1; shell zsh con powerlevel10k. Tutte le sessioni `zesh-test-*` sono
state uccise e cancellate alla fine (nessun processo `zellij --server` residuo; la sessione `main`
dell'utente non è stata toccata). Resta la cartella `~/.claude/tmp/zt-api` (la cancellazione è stata
bloccata dal sandbox).

### CLI su sessioni in background (`zellij attach --create-background`)

| Id | Comando | Esito |
| --- | --- | --- |
| E1 | `zellij attach --create-background zesh-test-a options --default-cwd /var/tmp` (da `/tmp`) | rc 0; `list-panes --json` mostra il pannello con `pane_cwd: "/tmp"`, `pane_command: "/usr/bin/zsh"`: `--default-cwd` ignorato (ripetuto da `/`, E1b: cwd `/`) |
| E1 | `zellij -s zesh-test-a action list-panes --json` / `--command --all` / `list-tabs` | funzionano senza client; colonne `PANE_ID, TYPE, TITLE, COMMAND, CWD, FOCUSED, ...` |
| E2 | `write-chars 'echo X'` + `send-keys Enter` subito dopo la creazione | rc 0 ma la shell (in init) non ha eseguito nulla |
| E2d-f | `write-chars --pane-id terminal_0 "touch F"` + `send-keys --pane-id terminal_0 Enter`; `write --pane-id terminal_0 13`; `write-chars "...\n"` | i tre file sono stati creati: tutte le varianti funzionano su una shell pronta |
| E2c | `action paste 'text'` + `write 13` | rc 0 (output non verificato) |
| E3/E13/E16 | `action new-tab --name work --cwd /var/tmp`, `new-tab ... -- sh -c 'cmd; exec sh'`, `new-tab --layout-string '...'` in sessione senza client | stampano l'id del tab, ma i tab restano senza pannelli: log "Failed to apply layout: Not enough room for panes" (sessione 50x50 senza client) |
| E4 | `zellij --layout startup.kdl attach --create-background zesh-test-b` (layout: `cwd "/var/tmp"`, pane `command="sh" args "-c" "echo STARTUP_OK pwd=$PWD; exec \"$SHELL\"" close_on_exit true`, `pane cwd="/tmp"`, `tab name="second" cwd="/usr"`) | rc 0; `dump-screen --pane-id terminal_0` mostra `STARTUP_OK pwd=/var/tmp` e il prompt; cwd dei tre pannelli corretti |
| E5 | `zellij -s zesh-test-c action rename-session zesh-test-c2` | socket e cartella `session_info` rinominati |
| E5b | `zellij -s zesh-test-c2 action rename-session zesh-test-a` (nome già vivo, cache vuota) | **accettato**: il socket di `zesh-test-a` è stato sovrascritto, il server originale è rimasto orfano (ucciso a mano a fine test) |
| E6 | `ZELLIJ=0 ZELLIJ_SESSION_NAME=zesh-test-a zellij action list-tabs` / `zellij ls` | funzionano; `ls` marca "(current)" |
| E6b | `ZELLIJ=0 ZELLIJ_SESSION_NAME=zesh-test-a zellij attach --create-background zesh-test-a` | panic "You are trying to attach to the current session" |
| E6c/d | idem con nome nuovo / nome esistente | creata la sessione / "Session already exists" ed esce (nessun attach) |
| E7 | `kill-session` su nomi con spazi e Unicode; `delete-session` su sessione uccisa senza layout salvato, su nome inesistente, su sessione viva senza `--force` | kill ok; "not found" exit 2 (la cartella non era resurrectable); "exists and is active, use --force" exit 1 |
| E8 | `zellij -s zesh-test-a action switch-session zesh-test-d` | rc 0, nessun effetto (il client CLI non è attaccabile) |
| E9 | `dump-screen` senza `--pane-id` vs con | vuoto senza; contenuto con `--pane-id terminal_0` |
| E10 | `action pipe --name hello --plugin file:probe_live.wasm -- payload` in sessione senza client | il comando resta bloccato (timeout 15 s), nessun pannello |
| E10b-e | pipe verso plugin attivo (rc 0, nessuna nuova istanza); con `--plugin-configuration config=/x/sesh.toml,k2=v2 --plugin-title zesh-piped` (nuova istanza, `load` riceve la configurazione); `zellij pipe --name hi -- data`; broadcast senza `--plugin` | tutti rc 0 |
| E11 | kill di `zesh-test-b` (creata con layout, viva > 60 s) → `zellij ls` la mostra EXITED; `session-layout.kdl` contiene solo `pane cwd="var/tmp"` ecc., niente comandi; `attach --create-background zesh-test-b` la resuscita in background con tab e cwd; idem con `--force-run-commands` | ok |
| E12 | `attach --create-background` con `a/b`, `.`, `..`, ``, ` `, `zesh test spaces`, `zesh-tést-ü`, nome da 660 byte | messaggi di `validate_session_name`; spazi e Unicode accettati; "the IPC socket path is too long (718 bytes, max 107)" |
| E14 | `action launch-or-focus-plugin --floating file:probe_live.wasm` in sessione senza client | rc 0, nessun pannello creato |

### Plugin di prova in sessione con client (zellij in tmux, 160x45)

| Id | Azione | Esito |
| --- | --- | --- |
| P1 | lancio con `zellij -s zesh-test-live action launch-or-focus-plugin --floating file:...`; `load` | prompt permessi nel pannello; `ids plugin_id=3 client_id=1 initial_cwd=/var/tmp`; `current_dir=/`; 142 variabili d'ambiente (HOME, PATH, SHELL, TMPDIR, ZELLIJ=0, ZELLIJ_SESSION_NAME, ZELLIJ_SOCKET_DIR, ZELLIJ_CONFIG_DIR, ZT_MARKER del client); `ls /host` = `/var/tmp`, `/data` e `/cache` vuoti, `/tmp` = `zellij-log`; `/`, `/home`, `/etc/hostname`: ENOENT |
| P1 | tasto `y` | `PermissionRequestResult(Granted)`, poi `ModeUpdate(session_name=zesh-test-live, shell=/usr/bin/zsh)` e `SessionUpdate` ripetuti (solo sessione corrente) |
| P2 | `run_command(["sh","-c","echo PWD=$PWD; env | grep ...; zellij ls; zellij action list-tabs"])` | `PWD=/var/tmp`; ambiente come sopra senza `ZELLIJ_PANE_ID`; `HAS_SESH_TOML=no`; `zellij ls` con "(current)", `list-tabs` rc 0; dopo il rename `ZELLIJ_SESSION_NAME=zesh-test-renamed` e `list-tabs` ancora rc 0 |
| P2 | `run_command_with_env_variables_and_cwd(["sh","-c","echo PWD=$PWD ZT_EXTRA=$ZT_EXTRA"], {ZT_EXTRA=1}, "/host", ..)` | `PWD=/var/tmp ZT_EXTRA=1` |
| P3 | `run_command(["zoxide","query","-l","-s"])`; `get_focused_pane_info` + `get_pane_cwd`; `get_session_list` | lista zoxide completa; focused = `Plugin(3)`, cwd `Err("Cannot get CWD for plugin pane 3")`; snapshot con 6 vive (`is_current_session` corretto) e 2 EXITED; subito dopo i `SessionUpdate` contengono tutte le sessioni |
| P4 | `run_command(["sh","-c","zellij attach --create-background zesh-test-fromplugin; zellij -s ... action write-chars ...; write 13; dump-screen"])` | tutti rc 0; sessione creata (schermo vuoto perché letto dopo 0,5 s) |
| P5 | `kill_sessions(&["zesh-test-bg"])`, `kill_sessions(&["zesh-test-nonexistent"])` | `Ok(())`; `Err("Failed to kill session zesh-test-nonexistent: No such file or directory (os error 2)")`; la sessione uccisa sparisce da `zellij ls` (non EXITED) |
| P6 | `delete_dead_session("zesh-test-exited2")`, su nome inesistente | `Ok(())`; `Err("... No such file or directory (os error 2)")` |
| P7 | scrittura `/cache/last`, `/data/last`, `/tmp/zesh-last`; rilettura dopo il cambio di sessione | tutte ok; nella nuova sessione `/cache/last = "cache-value"`, `/data/last` assente, `/tmp/zesh-last` presente; path reali: `<cache>/zellij/file:/.../probe_live.wasm/plugin_cache/last` e `<cache>/zellij/<uuid>/file:/.../probe_live.wasm/3-1/last` |
| P8 | `switch_session(Some("bad/name"))`; `rename_session("zesh-test-bg2")` (nome vivo, cache piena); `rename_session("zesh-test-renamed")` | log "Session names cannot contain '/'"; log "A session by this name already exists." (nessun evento al plugin); rinomina riuscita con `ModeUpdate` nuovo nome, socket e cartella rinominati |
| P9 | `switch_session_with_layout(Some("zesh-test-new"), Stringified(layout con cwd "/tmp", tab "zesh", pane sh -c "echo STARTUP_OK pwd=$PWD; exec \"$SHELL\"" close_on_exit true), Some("/var/tmp"))` | schermo: `STARTUP_OK pwd=/tmp` e prompt in `/tmp`; `list-clients`: client 1 in `zesh-test-new`, nessuno in `zesh-test-renamed`; pannello `COMMAND=/usr/bin/zsh CWD=/tmp`, tab `zesh` |
| P9b | rilancio del plugin in `zesh-test-new` | nessun prompt (permissions.kdl: `RunCommands ReadApplicationState ChangeApplicationState` per l'URL), `Granted` immediato |
| P10 | `switch_session(Some("zesh-test-exited"))` (EXITED) | sessione resuscitata (tab `proj`/`second`, cwd `/var/tmp`, `/tmp`, `/usr`), client spostato |
| P11 | `switch_session_with_cwd(Some("zesh-test-cwd"), Some("/var/tmp"))` | nuova sessione, layout di default, pannello in `/var/tmp` |
| P12 | `switch_session(Some("zesh-test-bg2"))` (viva, senza client); poi `new_tab(Some("newtab"), Some("/var/tmp"))` | client spostato; tab `newtab` con pannello in `/var/tmp` |

Osservazione (P9/P10/P12): il pannello del plugin è rimasto aperto nella sessione lasciata.

---

## Tabella tmux → Zellij

| Operazione tmux (sesh) | Equivalente Zellij consigliato | Permesso |
| --- | --- | --- |
| `tmux list-sessions` | `get_session_list()` (sincrono) + `Event::SessionUpdate` per gli aggiornamenti; `SessionInfo.name/connected_clients/creation_time/tabs` | `ReadApplicationState` |
| `tmux has-session -t N` | `get_session_list()?.live_sessions.iter().any(|s| s.name == N)`; per le EXITED `resurrectable_sessions` | `ReadApplicationState` |
| `tmux new-session -d -s N -c DIR` (+ startup) | `switch_session_with_layout(Some(N), LayoutInfo::Stringified(kdl con cwd DIR e pane command), Some(DIR))`; senza startup `switch_session_with_cwd(Some(N), Some(DIR))`; in background (senza spostare il client) solo via CLI `zellij attach --create-background N` da `run_command` | `ChangeApplicationState` (+ `RunCommands` per la CLI) |
| `tmux send-keys -t N "cmd" Enter` | nel layout di creazione: `pane command="sh" { args "-c" "cmd; exec \"$SHELL\"" }`; su sessione corrente: `write_chars("cmd\n")` / `write_chars_to_pane_id(.., PaneId::Terminal(id))` (`WriteToStdin`); su altra sessione: `zellij -s N action write-chars --pane-id terminal_K "cmd\n"` via `run_command` | `ChangeApplicationState` / `WriteToStdin` / `RunCommands` |
| `tmux new-window -n NAME -c DIR` | `new_tab(Some(NAME), Some(DIR)) -> Option<usize>`; con comando `open_command_pane_in_new_tab(CommandToRun{..cwd}, ctx)`; in un layout di creazione: più `tab name=.. cwd=..` | `ChangeApplicationState` (`RunCommands` per il comando) |
| `tmux switch-client -t N` / `tmux attach -t N` | `switch_session(Some(N))` (anche per EXITED) poi `close_self()`; `switch_session_with_focus(N, Some(tab_pos), Some((pane_id, is_plugin)))` per tab/pannello | `ChangeApplicationState` |
| `tmux kill-session -t N` | `kill_sessions(&[N]) -> Result` (viva); `delete_dead_session(N)` (EXITED) | `ChangeApplicationState` |
| `tmux rename-session N` | `get_session_list()` per controllare le collisioni, poi `rename_session(N)` | `ReadApplicationState` + `ChangeApplicationState` |
| `tmux display-message -p '#{pane_current_path}'` (sesh root) | `get_plugin_ids().initial_cwd` (cwd del pannello al lancio); dinamico: `get_focused_pane_info()` + `get_pane_cwd` sul pannello terminale focalizzato (non il plugin) | nessuno / `ReadApplicationState` |
| `tmux capture-pane -p -t N` (preview) | sessione corrente: `get_pane_scrollback(PaneId, false)`; altre sessioni: `run_command(["zellij","-s",N,"action","dump-screen","--pane-id","terminal_0"])`; metadati (tab, titoli, comandi) senza CLI da `SessionInfo.panes` | `ReadPaneContents` / `RunCommands` / `ReadApplicationState` |
| `tmux list-windows -t N` | `SessionInfo.tabs: Vec<TabInfo>` (anche per altre sessioni, dai metadati) o `zellij -s N action list-tabs` | `ReadApplicationState` |
| `tmux select-window -t N:idx` | sessione corrente: `go_to_tab(idx as u32)` / `go_to_tab_name(name)`; altra sessione: `switch_session_with_focus(N, Some(idx), None)` | `ChangeApplicationState` |
| `tmux display-message -p '#{session_name}'` | `ModeInfo.session_name` / `SessionInfo.is_current_session` | nessuno (`ModeUpdate`) |
| `tmux kill-server`, `kill-all` | `delete_all_dead_sessions()`; non esiste "kill all" (mai usare `kill-all-sessions` nei test) | `ChangeApplicationState` |

---

## Permessi necessari

| `PermissionType` | Perché | Comandi coperti (`zellij_exports.rs`) |
| --- | --- | --- |
| `ReadApplicationState` | lista sessioni sincrona (`get_session_list`), cwd/comando del pannello (`get_focused_pane_info`, `get_pane_cwd`, `get_pane_running_command`), `parse_layout` per validare il KDL | `:5584-5598` |
| `ChangeApplicationState` | `switch_session*`, `kill_sessions`, `delete_dead_session`, `rename_session`, `new_tab`, `load_new_plugin` | `:5470-5579` |
| `RunCommands` | `run_command*` (zoxide, git, fd, lettura di sesh.toml via `sh -c`, CLI zellij), `open_command_pane*` | `:5454-5463` |
| `ReadCliPipes` | solo se zesh risponde alla CLI (`cli_pipe_output`, `unblock_cli_pipe_input`), per `zesh last`/`zesh list` da shell; ricevere `pipe()` non lo richiede | `:5580-5582` |

Da evitare: `FullHdAccess` (non serve con `run_command`), `WriteToStdin` (serve solo per
`write_chars` nella sessione corrente), `RunActionsAsUser`, `ReadSessionEnvironmentVariables`
(l'ambiente è già visibile), `MessageAndLaunchOtherPlugins` (solo se zesh parla ad altri plugin).
Chiedi tutto in un'unica `request_permission` al `load` (un solo prompt; `PermissionRequestResult`
è un evento unico per la lista, `plugins/mod.rs:791-796`).

---

## Raccomandazioni

1. **Creazione sessione + startup command**: strada (a). Il plugin genera il KDL con `cwd` del
   progetto, un `tab` per ogni finestra di sesh e, per la finestra con startup command,
   `pane command="sh" { args "-c" "<cmd>; exec \"$SHELL\""; close_on_exit true; }`; valida con
   `parse_layout` (o almeno con escape rigoroso delle stringhe), scrivi `/cache/last`, chiama
   `switch_session_with_layout(Some(nome), LayoutInfo::Stringified(kdl), Some(cwd))`, poi
   `close_self()`. Per sessioni già vive/EXITED: `switch_session(Some(nome))` (+ `close_self()`).
   La CLI in background (b) resta il fallback per creare sessioni senza spostare il client
   (`sesh connect` con `--detached`, se mai servirà), accettando i limiti 50x50 e l'attesa sulla
   shell.
2. **Last session**: `/cache/last` (persistente, condiviso tra sessioni e istanze dello stesso
   `.wasm`), scritto prima dello switch e validato contro `get_session_list()` in lettura; niente
   `/data`. Se si vuole un file visibile all'utente, `$XDG_STATE_HOME/zesh/last` scritto via
   `run_command(sh -c)`.
3. **sesh.toml**: `run_command(["sh","-c","cat \"$1\"","sh",path])` con `path` =
   `configuration["config"]` se presente, altrimenti `${XDG_CONFIG_HOME:-$HOME/.config}/sesh/sesh.toml`
   calcolato nel plugin da `std::env::var`; parsing di `RunCommandResult` con `toml`; stato "config
   in caricamento" nella UI. Nessun permesso extra oltre `RunCommands`; niente `FullHdAccess`.
4. **Elenco sessioni**: `get_session_list()` al `load`, dopo `PermissionRequestResult(Granted)`, e
   con `set_timeout(1.0)` mentre `Visible(true)`; ignora i `SessionUpdate` o usali solo come
   trigger di re-render. Sempre `get_session_list()` prima di `rename_session`.
5. **Validazione nomi** nel plugin (sezione 11) prima di ogni `switch_session*`/`rename_session`:
   un nome invalido o troppo lungo butta l'utente fuori da Zellij.
6. **Lancio**: keybinding `LaunchOrFocusPlugin "zesh" { floating true; move_to_focused_tab true }`
   su un alias `zesh location="file:..."` con la configurazione; `Esc` → `hide_self()` (il
   keybinding lo riporta), `Ctrl c` → `close_self()`. Dopo uno switch riuscito chiudi sempre il
   pannello.
7. **Test nativi**: non chiamare API che leggono risposte (`get_*`, `new_tab`, `kill_sessions`,
   ...) nei test `cargo test`; tieni la logica (parsing, ranking, generazione KDL, validazione nomi)
   in funzioni pure.
