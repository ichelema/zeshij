# Architettura di zeshij

Contratto di progetto per l'implementazione. Fonti: `sesh-liste-ui.md`, `sesh-connect.md`,
`zellij-api.md`, `prior-art.md` e gli esperimenti E1–E6 (`memorie/test.md`). Le decisioni con
motivazione sono in `memorie/decisioni.md` (D7–D14).

## Contenuti

1. [Obiettivo e perimetro](#1-obiettivo-e-perimetro)
2. [Vincoli di Zellij che condizionano il progetto](#2-vincoli-di-zellij-che-condizionano-il-progetto)
3. [Struttura: nucleo puro e guscio](#3-struttura-nucleo-puro-e-guscio)
4. [Moduli e API](#4-moduli-e-api)
5. [Flussi](#5-flussi)
6. [Configurazione](#6-configurazione)
7. [Nomi di sessione](#7-nomi-di-sessione)
8. [Layout KDL generato](#8-layout-kdl-generato)
9. [Picker](#9-picker)
10. [Permessi ed eventi](#10-permessi-ed-eventi)
11. [Strategia di test](#11-strategia-di-test)
12. [Deviazioni volute da sesh](#12-deviazioni-volute-da-sesh)
13. [Esito della critica](#13-esito-della-critica)
14. [Eseguibile `zeshij`](#14-eseguibile-zeshij)

---

## 1. Obiettivo e perimetro

zeshij è un plugin Zellij (Rust, `zellij-tile =0.45.1`, `wasm32-wasip1`) che porta il flusso di sesh
dentro Zellij: un picker floating con le sessioni Zellij (vive ed EXITED), le sessioni di
`zeshij.toml` e le directory di zoxide; la connessione crea o raggiunge la sessione con le stesse
regole di sesh (nomi, startup command, finestre → tab, wildcard). Comandi CLI via `zellij pipe`.

| Livello | Funzioni |
| --- | --- |
| **MVP** | lettura di `zeshij.toml` (chiavi in §6); sorgenti zellij (vive + EXITED), config, zoxide; `sort_order` con gruppi, blacklist, hide-attached, dedup; icone; picker con fuzzy, tasti di sesh, `show_windows`, separatore di gruppo, modalità `#` e `/` (alias, auto-connect); preview (`ctrl+o`); rimozione con conferma (`ctrl+x`); connect completo (catena di sesh, naming git/dir/sostituzioni, startup command, finestre → tab, wildcard, `zoxide add`); `last`; pipe `connect` e `last` |
| **Estensioni** (se c'è tempo, in ordine) | pipe `list` (righe compatibili con `sesh list`, icone opzionali); pipe `root`; sorgente layout (analogo di tmuxinator) e `[[session]] layout`; preview dello schermo di una sessione viva via `zellij action dump-screen` |
| **Fase 8** (chiesta dopo il report, D23) | pipe `mkdir`; `list -b`, `list --json`, `list --format`; `-s`/`--switch` accettato senza effetto |
| **Fase 10** (D26) | `connect -r`/`--root`: la catena di `connect` sulla root git del target (sesh `RootDir`) |
| **Fase 11** (D27) | `list -n`/`--no-color`: glifo e colori di `--format` senza codici ANSI |
| **Fase 12** (D28) | `list --icons-exclude <sorgenti>`: niente glifo per quelle sorgenti |
| **Fase 13** (D29) | pipe `preview <nome>`: la preview del picker per una voce, altrimenti per una directory; `-w`/`--interval` senza effetto (P22) |
| **Escluse** | tmux-pane, tmuxinator, psmux/`tmux_command`, `terminal`/focuser, browser, worktree, `rename --enrich`, `clone`, `window`, cache su disco, `strict_mode`, `window_name_format`, attach da fuori Zellij (da fuori si usa `zellij attach -c`); motivi nel README |

## 2. Vincoli di Zellij che condizionano il progetto

| # | Vincolo | Conseguenza per zeshij | Fonte |
| --- | --- | --- | --- |
| V1 | `switch_session*` con nome che contiene `/` non fa nulla (solo log) | ogni nome che diventa sessione passa da `naming::zellij_session_name` | P9, `zellij_exports.rs:2971` |
| V2 | nome vuoto, `.`, `..` o troppo lungo per il socket → il client esce da Zellij | validazione e troncamento obbligatori, budget calcolato dalla cartella socket | `zellij-api.md` §11 |
| V3 | switch verso la sessione corrente = errore (CLI: panic) | il connect verso la sessione corrente non chiama l'API | `lib.rs:1654` |
| V4 | la cwd passata alle API viene tradotta se inizia con `/host`, `/data`, `/cache`, `/tmp` | la cwd va scritta **dentro** il KDL (`layout { cwd "…" }`) | P4, E6a/E6b |
| V5 | il parser KDL passa `cwd` e `command` a `shellexpand` (`~` iniziale, `$VAR`) | `layout.rs` scrive `$` come `$$` (un `$` letterale per `shellexpand`); i path generati sono assoluti, quindi il `~` iniziale non capita | `zellij-api.md` §12, test `paths_and_shells_survive_the_parser` |
| V6 | il WASI eredita tutto l'ambiente del server (anche segreti) | mai registrare l'ambiente; leggere solo `HOME`, `SHELL`, `XDG_*`, `ZELLIJ_*`, `TMPDIR` | P7 |
| V7 | il plugin vede solo `/host`, `/data`, `/cache`, `/tmp` | file dell'host (zeshij.toml, directory) via `run_command` | `zellij-api.md` §7 |
| V8 | `/cache` è persistente e comune a tutte le sessioni dello stesso URL | storico per `last` in `/cache/history` | D8 |
| V9 | `SessionUpdate` da solo vede solo la sessione corrente finché qualcuno non chiama `get_session_list()` | `get_session_list()` dopo i permessi e ogni 1 s mentre il picker è visibile | `zellij-api.md` §2 |
| V10 | dopo lo switch il pannello del plugin resta nella sessione lasciata | `close_self()` subito dopo lo switch | E5, E6c |
| V11 | `render` con più righe del pannello fa scorrere il contenuto | il render produce al massimo `rows` righe, ognuna ≤ `cols` colonne | P8 |
| V12 | `zellij pipe` con stdin non terminale legge altro stdin dopo l'unblock | il plugin ignora i messaggi CLI con `payload = None` e sblocca sempre | P6 |
| V13 | API che leggono una risposta (`get_session_list`, `kill_sessions`, …) bloccano o vanno in panic nei test nativi | tutta la logica sta in funzioni pure; solo `main.rs` chiama l'API | `zellij-api.md` §1 |
| V14 | permesso negato = comando ignorato in silenzio | la UI mostra lo stato dei permessi | `zellij-api.md` §1 |

## 3. Struttura: nucleo puro e guscio

```mermaid
flowchart LR
  Z[Zellij: eventi, pipe, render] --> M[main.rs guscio]
  M -->|Input| A[app.rs App]
  A -->|Vec Effect| M
  M -->|API zellij-tile| Z
  A --> C[config.rs]
  A --> S[sources.rs]
  A --> N[naming.rs]
  A --> L[layout.rs]
  A --> F[matcher.rs]
  A --> U[ui.rs]
  A --> H[history.rs]
```

- **Nucleo puro** (`app.rs` + moduli): nessuna chiamata a `zellij-tile` che legga risposte. `App`
  riceve input già convertiti (sessioni, tasti, risultati dei comandi, pipe) e restituisce una
  lista di `Effect`. Tutto è testabile con `cargo test` nativo.
- **Guscio** (`main.rs`): `ZellijPlugin` (`load`, `update`, `pipe`, `render`), conversione dei tipi
  Zellij in tipi del nucleo, esecuzione degli `Effect` con le API e reimmissione dei risultati
  sincroni (`get_session_list`, `kill_sessions`, `delete_dead_session`) come input.

## 4. Moduli e API

Firme reali dopo il merge di F3.6 (prima erano indicative). `Env<'a>` =
`&'a dyn Fn(&str) -> Option<String>` (`paths.rs`). I doc comment nel codice sono il contratto
completo; qui c'è la mappa.

### `paths.rs` (orchestratore)

- `expand_path(path, home, env: &dyn Fn(&str) -> Option<String>) -> String`: come sesh
  `home.ExpandPath`: prima `$VAR`/`${VAR}`, poi `~` iniziale → `home`; `~` a metà resta.
- `shorten_home(path, home) -> String`: prefisso `home` **al confine di directory** → `~`
  (corregge il quirk di sesh `/home/user2` → `~2`).
- `shell_quote(s) -> String`: quoting POSIX `'…'` con `'\''`.

### `config.rs` (orchestratore)

- `Config` (serde, `#[serde(default)]`, chiavi in §6), `SessionConfig`, `WindowConfig`,
  `WildcardConfig`, `DefaultSessionConfig`, `NameSubstitution`, `TuiConfig`, `SourceIcon`,
  `FrecencyConfig`.
- `parse(text) -> Result<Config, String>`; `Config::finalize` = `apply_defaults` → `validate`
  (alias su tutti i blocchi, come `validateAliases`) → via i `[[session]]` senza `name` → per
  nome ripetuto di `[[session]]` e `[[window]]` l'ultimo blocco prende il posto del primo
  (`last_wins`: sesh usa mappe per nome, D19).
- `Config::resolved_imports(config_path, home, env) -> Vec<String>`; `merge_import(&mut Config,
  Config)` (solo `session`, `window`, `wildcard`); `assemble(main, imports) -> (Config,
  Vec<String>)` (import rotto = messaggio; config non valida = `Config::fallback` + messaggio).
- `Config::sort_groups() -> Vec<Vec<String>>` (normalizzazione di `sort_order`).
- `PluginOptions::from_map(&BTreeMap<String,String>)` (§6.2).
- `config_path(&PluginOptions, home, env) -> (String, bool)`.
- `parse_duration(s) -> Option<f64>` (formati Go: `150ms`, `1s`, `1.5s`, `0s`).

### `naming.rs` (agente)

- `probe_argv(path) -> Vec<String>`: `["sh","-c",PROBE_SCRIPT,"sh",path]`; lo script fa
  `cd -- "$1"`, stampa `pwd -P`, poi `git rev-parse --show-toplevel` e `git worktree list --porcelain`
  separati da `\x1e`. Exit `NOT_A_DIRECTORY_EXIT` (3) = la directory non esiste; altri exit ≠ 0
  = sonda fallita.
- `parse_probe(stdout) -> Option<PathProbe { resolved, toplevel: Option<String>, porcelain }>`.
- `NamingOptions::new(&Config, home)`.
- `determine_git_root_path(porcelain) -> Option<String>` (sesh `namer/git.go:12-42`).
- `session_name(&PathProbe, &NamingOptions) -> Result<String, String>` = sesh `Name()` senza il
  bug #388; `root_name(&PathProbe, &NamingOptions)` = sesh `RootName()` (usata dalla pipe `root`).
- `convert_to_valid_name`, `last_n_components`, `apply_substitutions(path, home, rules)` (porting 1:1).
- `zellij_session_name(raw, separator, budget) -> Result<String, String>`: §7.
- `name_budget(Env) -> usize`: §7.

### `sources.rs` (agente)

- `Source { Zellij, Dead, Config, Zoxide, Layout }` + `tag()`; `SessionData { name, is_current,
  tabs: Vec<String>, age_secs, panes: Vec<Vec<ui::PaneBox>>, clients, active_tab }` (`tabs` in ordine di `position`, l'indice è la position; `panes` = terminali affiancati di ogni tab, D20, D34, D40) (`age_secs` = `SessionInfo.creation_time`, un'età);
  `DeadSession { name, age_secs }`; `ZoxideItem { score, path }`; `LayoutData { name, tabs,
  builtin }` (D21).
- `Entry { source, name, path: Option<String>, score, alias, alias_auto_connect, icon,
  is_current, tabs, config_index: Option<usize>, dead_age_secs: Option<u64>, group }` + `key()` =
  `"<tag>:<name>"`. `alias_auto_connect` vale anche senza alias: chi lo usa controlla l'alias.
- `ListInput { config, blacklist, home, env, sources, live, dead, zoxide, layouts, history, paths,
  hide_attached, hide_duplicates, separator, name_budget }`.
- `parse_zoxide(stdout) -> Vec<ZoxideItem>` (score opzionale come sesh `zoxide/list.go`).
- `build_entries(&ListInput) -> Vec<Entry>`: sorgenti → gruppi `sort_order` (score zoxide
  prestato per path) → blacklist (regex sul nome, provata anche con il `session_separator`
  riportato a `/`, F22.7) → hide-attached → dedup (§12 per i livelli).
  I nomi dei `[[session]]` sono già unici (`Config::finalize`); `group` può saltare indici.
- `wildcard_matches(pattern_expanded, path) -> bool` (sesh `config_wildcard.go:63-77`: `/**` finale
  = prefisso con almeno un carattere dopo; altrimenti `path.Match`);
  `find_wildcard(&Config, path, home, Env)`.
- `Lookups` (privato): nome Zellij, alias e icona dei `[[session]]` calcolati una volta per
  `build_entries` (D19: 0,88 ms con 2000 voci); `Lookups::icon` = `IconResolver` (precedenza
  nome > path > prima wildcard), `Lookups::alias_owner` = `aliasesByName`.

### `layout.rs` (agente)

- `resolve(&Config, Option<&SessionConfig>, Option<&WildcardConfig>, path) -> Resolved { startup,
  windows, preview }`: `applyFallbacks` di sesh (`[[session]]` > `[[wildcard]]` >
  `[default_session]`, con i `disable_*`); `{}` → path nello startup; preview di default `ls {}`.
  L'argomento `command` della pipe vince su `startup` e lo applica `app.rs`.
- `window_specs(&Config, names, session_path, home, Env) -> (Vec<WindowSpec { name, path,
  script }>, Option<String>)`: un nome definito più volte usa l'ultima definizione; il primo
  nome sconosciuto ferma la lista e dà l'errore. Come sesh, la sessione parte con le finestre
  precedenti e senza startup command.
- `NewSession { name, path, startup: Option<String>, windows }`;
  `creation_plan(&NewSession, shell, Template) -> Option<String>`: `None` = basta la cwd,
  `Some(kdl)` = layout generato (§8).
- `needs_kdl_cwd(path)`, `shell_pane(shell, cmd) -> (String, Vec<String>)`, `kdl_string(s)` (escape).
- Test con il parser reale `zellij_utils::input::layout::Layout::from_kdl` (dev-dependency).

### `matcher.rs` (agente)

- `filter(&[Candidate { name, alias }], &[AliasDef { alias, target, auto_connect }], raw,
  &FilterOptions { alias_prefix, separator_aware, separator }) -> Vec<Hit { row: Row::{Item(i), Alias(i)},
  positions, chip_len }>`; `mode(raw, opts) -> (Mode::{Normal, Alias, Index}, query)`;
  `exact_alias(aliases, raw, opts) -> Option<&AliasDef>`. `app.rs` passa solo alias non vuoti.
- Regole di sesh `tui.go:819-937`: alias esatto = unica riga; sigillo alias (default `/`); `#`
  = index mode; `separator_aware`; `separator` (il `session_separator` di un solo carattere)
  conta come `/` nella query e nei nomi, mai negli alias (F22.4, D39.5); ranking: punteggio skim decrescente, poi meno caratteri non
  abbinati (al massimo 5 contano), poi ordine di lista.
- Motore: `fuzzy_matcher::skim::SkimMatcherV2` (come il session-manager), un matcher nuovo per
  candidato: con la cache condivisa i punteggi cambiano e `use_cache(false)` va in panic (0.3.7).

### `ui.rs` (agente)

Helper puri di formattazione, consapevoli delle sequenze ANSI: `display_width`, `truncate`,
`pad`, `visible` (controlli → `?`, uno a uno: per nomi, path, tab e messaggi), `sanitize` (tiene
solo le SGR: per l'output della preview), `clip_lines`, `PaneBox` e `thumbnail` (miniatura di una tab, D34), `highlight`, `windows_text` (elisione
`+N`), `icon_width`, `icon_cell`, `alias_chip`, `preview_split`, `border_char`, `confirm_box`
(altezza variabile: `app.rs` la scrive solo sulle righe del pannello). Il layout complessivo della
schermata lo compone `app.rs`.

### `history.rs` (orchestratore)

- `push(history, current) -> Vec<String>` (in testa, senza duplicati, max 50);
  `pick_last(history, current, existing, blacklist, separator) -> Option<String>`; lettura/scrittura di
  `/cache/history` (solo nel guscio).

### `app.rs` (orchestratore)

`App` con stato e input `on_*`; `Effect`:

| Effect | Esecuzione nel guscio |
| --- | --- |
| `RunCommand { argv, ctx }` | `run_command(&argv, ctx)` |
| `RefreshSessions` | `get_session_list()` → `App::on_sessions` |
| `Switch { name }` | `switch_session(Some(name))` |
| `Create { name, cwd, kdl: None }` | `switch_session_with_cwd(Some(name), Some(cwd))` |
| `Create { name, cwd, kdl: Some(kdl) }` | `switch_session_with_layout(Some(name), Stringified(kdl), Some(cwd))` |
| `CreateFromLayout { name, cwd, layout, builtin }` | `switch_session_with_layout(Some(name), BuiltIn(layout)` se `builtin`, altrimenti `File(layout, default), Some(cwd))` (D21, D22) |
| `Kill { name }` / `DeleteDead { name }` | `kill_sessions` / `delete_dead_session` → `App::on_removed` |
| `RecordHistory { left }` / `RecordPath { name, path }` | `history::record` / `history::record_path` |
| `SetTimeout(f64)` | `set_timeout` |
| `CliBlock(pipe_id)` | `block_cli_pipe_input` |
| `CliOutput { pipe_id, text }` / `CliUnblock(pipe_id)` | `cli_pipe_output` / `unblock_cli_pipe_input` |
| `RenamePane` | `rename_plugin_pane(own id, "zeshij")` |
| `ResizePane { width, height }` | se `get_pane_info(own id)` dice floating: `FloatingPaneCoordinates::new` con `width`/`height` nella sintassi di Zellij (`"130"` celle, `"80%"`), senza `x`/`y` (Zellij centra), poi `change_floating_panes_coordinates`; un pannello tiled resta com'è (D32, D33) |
| `RequestPermission` | `request_permission(PERMISSIONS)`, la stessa lista di `load` (D31) |
| `Close` | `close_self()` |

## 5. Flussi

### Avvio

**L'ordine degli eventi non è garantito** (critica F1): quando una pipe lancia zeshij, Zellij
rigioca gli eventi in cache nell'ordine di arrivo, quindi `pipe()` arriva prima di
`PermissionRequestResult` (`wasm_bridge.rs:1198-1200`, `:1504-1535`). `App` accetta ogni input
in qualunque momento e mette in coda i comandi della pipe finché non è **pronta** (permessi
concessi, config letta, zoxide letto o fallito).

1. `load`: `subscribe` (§10) **prima** di `request_permission`; `PluginOptions` dalla
   configurazione; ambiente letto per chiave (mai tutto); `/cache/history` e `/cache/paths`.
2. `PermissionRequestResult(Granted)` → `rename_plugin_pane` (titolo `zeshij`, serve
   `ChangeApplicationState`), `RefreshSessions`, `RunCommand(cat zeshij.toml)`, timer di refresh.
   `Denied` → messaggio nel picker; i comandi in coda rispondono con errore. Una pipe che
   trova il permesso ancora sconosciuto arma un timer di 0,25 s: allo scadere, se il permesso
   manca ancora, `RequestPermission` (D31, P24).
3. config pronta (e import letti) → `ResizePane` se `[tui] width` o `height` (D32, D33),
   `RunCommand(zoxide list)` → lista completa → la coda della pipe viene eseguita.
4. Timer di refresh (uno solo armato alla volta, 1 s) con picker visibile → `RefreshSessions`;
   la lista si ricostruisce solo se i dati cambiano; la selezione resta sulla stessa chiave.
   `Visible(false)` ferma il refresh; `Visible(true)` o un tasto lo riavviano.

**Timer** (critica F6): `Timer(elapsed)` porta il tempo misurato, non quello chiesto
(`zellij_exports.rs:2481-2503`), e i timer non si cancellano. `App` tiene la lista dei timer
in attesa `(durata, scopo)` e attribuisce ogni `Timer` a quello con la durata più lunga
≤ `elapsed` (a parità il più vecchio). Auto-connect e preview hanno un numero di sequenza:
un timer scaduto di una sequenza vecchia non fa nulla.

### Connect

```mermaid
flowchart TD
  E[voce scelta o target da pipe] --> K{tipo}
  K -->|sessione viva| X{corrente?}
  X -->|sì| Q[nessuna azione + chiudi]
  X -->|no| SW[Switch]
  K -->|EXITED| SW
  K -->|config| CN[nome = zellij_session_name]
  CN --> EX{esiste viva o EXITED?}
  EX -->|sì| SW
  EX -->|no| CR[Create con layout]
  K -->|zoxide / path| PR[RunCommand probe] --> NM[session_name + wildcard]
  NM --> EX
  SW --> H[SaveHistory + zoxide add + Close]
  CR --> H
```

Catena per `connect <target>` da pipe (sesh `connector/connect.go`): `RemoveIcon` → alias →
sessione viva per nome → EXITED per nome → layout dell'utente per nome (D21) → `[[session]]`
per nome → probe del path espanso
(directory esistente; un target relativo prende il path assoluto della sonda, `pwd -P`) →
`zoxide query -- <target>` (prima riga non vuota) + probe → errore
`no connection found for '<t>'`. `close()` annulla la sonda pendente: un risultato tardivo non
sposta il client.
L'argomento `command=<cmd>` della pipe (`zellij pipe --args command=…`) è il `--command` di sesh:
priorità 0, niente finestre (critica F11).
Con `-r`/`--root` (D26): `RemoveIcon`, poi una probe del target (`Step::ConnectRoot`); la
catena parte da `naming::root_dir` della probe (in `<top>/.bare` la prima cartella sotto
`<top>`, altrimenti la top level), o dal target se la root non c'è.

**Ordine degli effetti** (critica F3), obbligatorio e controllato dai test di `App`:
`RecordHistory` → `RecordPath` (solo creazione) → `RunCommand(zoxide add)` → `CliOutput` →
`CliUnblock` → `Switch`/`Create` → `Close`. Dopo lo switch il client lascia la sessione e il
plugin viene scaricato: nessuna pipe CLI può restare bloccata, altrimenti `zellij pipe` resta
appesa per sempre (`plugins/pipes.rs:128-136`).

### Protocollo della pipe

- Comando: dal payload (`connect [-r] <target>`, `mkdir <path>`, `last`,
  `list [-ctTzHdbijn] [--icons-exclude <src,…>] [--format <fmt>]`, `preview <nome>`,
  `root [path]`) oppure dal
  `name` del messaggio
  (`--name connect -- <target>`, solo `connect` e `last`); senza `--name` la CLI usa come nome
  l'URL del plugin (`cli_client.rs:100-106`). Il payload è un solo argomento della CLI (P19).
  `connect` e `mkdir` tolgono `-s`/`--switch` (D23.2); `connect` legge anche `-r`/`--root`,
  anche combinato (`-rs`, D26).
- `list` (F5.1, F8): un nome per riga nell'ordine della lista; `-c` `-t` `-T` `-z` scelgono le
  sorgenti (nessuna = `sources` del plugin; `-t` = sessioni Zellij vive ed EXITED; `-T` =
  layout, il tmuxinator di sesh), `-H` nasconde la
  corrente, `-d` toglie i duplicati, `-b` tiene solo le voci in blacklist, `-i` mette il glifo
  colorato della sorgente, che `connect` toglie, `-j` stampa il JSON di sesh e `--format` (il
  resto del payload) il modello di riga di sesh (`format.rs`, D23), `-n` toglie i colori ANSI
  del glifo e di `--format` (D27), `--icons-exclude <src,…>` (ripetibile) toglie il glifo alle
  righe di quelle sorgenti (D28). Forme lunghe `--config`, `--tmux`/`--zellij`,
  `--tmuxinator`/`--layout`, `--zoxide`, `--hide-attached`, `--hide-duplicates`,
  `--blacklisted`, `--icons`, `--json`, `--no-color`. Non portati: `-p`, `--no-cache`.
- `mkdir` (F8.1): `mkdir -p -- <path espanso>` (`Step::Mkdir`), poi la catena di `connect`;
  errore = prima riga dello stderr di `mkdir`.
- `preview` (F13.1, D29): `remove_icon`, poi la prima voce con quel nome (zellij vive ed
  EXITED, config, layout; prima senza blacklist, poi con) → `preview_job`, come nel picker. Le
  righe di zoxide e i nomi che non sono voci vanno al ramo delle directory: la sonda di
  `connect` (`Step::PreviewDir`, exit 3 = output vuoto), poi il `preview_command` sul path
  (assoluto come scritto, relativo come risolto dalla sonda). Una card risponde subito; un
  comando parte come `pipe-preview` con `Step::Preview { fallback }`. `-w`/`--watch`/`--interval` senza effetto (P22).
- `root` (F5.2): `RootName` di sesh sul path della sessione corrente (`/cache/paths`, quindi
  solo per le sessioni create da zeshij) o su `root <path>`; senza path noto: errore
  `no known path for session X (use: root <path>)`.
- Pipe CLI: `block_cli_pipe_input(id)` in `pipe()` (la catena è asincrona), poi sempre
  `cli_pipe_output` con l'esito + `unblock_cli_pipe_input`, anche per errori e chiusura.
  L'istanza della pipe si chiude solo dopo l'ultima richiesta in coda: una richiesta fallita
  non risponde `zeshij: closed` alle altre.
- Messaggi senza payload (`payload None` o vuoto): `--name last` è un comando (la CLI manda
  solo quel messaggio); con ogni altro nome, anche `--name connect`, il messaggio è l'EOF.
  Con stdin non terminale la CLI manda l'EOF dopo lo sblocco (`cli_client.rs:136-160`); se zeshij
  si è già chiuso, l'EOF **rilancia** il plugin nella sessione lasciata. Un EOF chiude
  l'istanza solo se l'istanza non ha altro lavoro (nessun tasto, coda vuota, nessuna sonda
  pendente, nessuna pipe bloccata). Messaggi successivi con lo stesso pipe id: ignorati.
- Identità del plugin = URL + configurazione (critica F5): README consiglia un alias in
  `plugins {}` usato sia dal keybinding sia dalla pipe. Verificato in F4 (P11):
  `LaunchOrFocusPlugin` aggiunge `caller_cwd` alla configurazione, quindi la pipe non raggiunge
  il picker aperto e la gestisce un'istanza nascosta tutta sua, che risponde e si chiude. Con
  il picker aperto, il picker resta nella sessione lasciata (limite documentato).
- Pipe verso una sessione senza client: Zellij carica il plugin, ma perde la prima pipe e il
  risultato dei permessi (P12, P24). Dalla seconda pipe zeshij risponde (D31). La pipe si usa
  dalla sessione corrente.
- Pipe con più client attaccati alla sessione: il client spostato è quello che Zellij associa
  all'istanza della pipe (non verificato con più client).

### Last

`/cache/history` contiene i nomi delle sessioni lasciate con zeshij, la più recente in testa. Ogni
switch fatto da zeshij mette in testa la sessione corrente. `last` = prima voce diversa dalla
corrente, esistente (viva o EXITED) e non in blacklist; altrimenti `no last session found`.

## 6. Configurazione

### 6.1 `zeshij.toml`

Percorso: chiave `config` della configurazione del plugin, altrimenti
`$XDG_CONFIG_HOME/zeshij/zeshij.toml`, altrimenti `$HOME/.config/zeshij/zeshij.toml` (D30: il path
di sesh con il nome di zeshij; nessun ripiego su `sesh/sesh.toml`). File assente =
config vuota. Letto con `run_command(["sh","-c","cat -- \"$1\"","sh",path])`. Import con un secondo
comando (tutti insieme). Errori di parsing o validazione: mostrati nel picker, lista senza config.

Chiavi supportate (nomi TOML identici a sesh, `model/config.go`): `import`, `blacklist`,
`sort_order`, `dir_length`, `git_dir_length`, `git_namer_use_worktree_root`,
`[[name_substitution]]` (`find`, `replace`, `regex`), `separator_aware`, `[default_session]`
(`startup_command`, `preview_command`, `windows`), `[[session]]` (`name`, `path`, `startup_command`,
`preview_command`, `disable_startup_command`, `windows`, `alias`, `alias_auto_connect`, `icon`,
`layout` (solo zeshij, D21)),
`[[window]]` (`name`, `startup_script`, `path`), `[[wildcard]]` (`pattern`, `startup_command`,
`disable_startup_command`, `preview_command`, `windows`, `icon`), `[tui]` (`show_icons`,
`show_windows`, `prompt`, `placeholder`, `alias_auto_connect_delay`, `alias_filter_prefix`,
`preview`, `preview_width`, `preview_min_width`, `preview_border`, `group_separator`, `width` e
`height` (solo zeshij: intero = celle, stringa `"N%"` = percentuale; D32, D33)), `[icons]`
(`tmux`/`zellij`, `config`, `zoxide`, `dead`, `tmuxinator`/`layout`), `[frecency]` (`list_command`, `query_command`,
`add_command`, `remove_command`). Le altre chiavi di sesh sono ignorate senza errore.

### 6.2 Configurazione del plugin (KDL)

| Chiave | Default | Equivalente sesh |
| --- | --- | --- |
| `config` | vedi §6.1 | `--config` |
| `sources` | tutte (`zellij,config,layout,zoxide`; `tmux` = `zellij`, `tmuxinator` = `layout`) | `-t -c -T -z` |
| `hide_attached` | `false` | `-H` |
| `hide_duplicates` | `false` | `-d` |
| `icons` | `[tui] show_icons` | `-i` |
| `preview` | `[tui] preview` | `--preview` / `--no-preview` |
| `query` | `""` | `-q` |
| `session_separator` | `∕` (U+2215) | — (vincolo V1) |
| `template` | `default` (`default`, `compact`, `none`) | — (§8) |

## 7. Nomi di sessione

1. Nomi derivati da un path: sesh `Name()` (sostituzioni → git → dir) con `convert_to_valid_name`
   (`.`, `:`, spazi → `_`).
2. Ogni nome che diventa una sessione Zellij (anche i `name` di `[[session]]`) passa da
   `zellij_session_name`: `/` → separatore (default `∕`), trim, rifiuto di vuoto/`.`/`..`,
   troncamento al budget su confine di carattere.
3. Budget in byte: `102 - len(sock_dir)`. Zellij esce se `len(sock_dir) + 1 + len(nome) >= 108`
   (Linux) o `>= 104` (macOS) (`zellij-client/src/lib.rs:357`, `zellij-utils/src/consts.rs:325`);
   il WASM non conosce il sistema, quindi zeshij usa sempre 104. `sock_dir` = `$ZELLIJ_SOCKET_DIR`,
   altrimenti `$XDG_RUNTIME_DIR/zellij` (se assoluto), altrimenti `${TMPDIR:-/tmp}/zellij-<uid>`
   (uid ignoto nel WASM: 10 cifre, il caso peggiore), più `/contract_version_1`. Budget < 1 =
   errore. Il troncamento può far coincidere due path lunghi diversi (limite documentato).
4. Le sessioni vive ed EXITED si cercano per nome esatto.

## 8. Layout KDL generato

Scelta del modo di creazione (`layout::creation_plan`):

| Caso | API | Effetto |
| --- | --- | --- |
| nessuno startup command, nessuna finestra, path fuori da `/host`, `/data`, `/cache`, `/tmp` | `switch_session_with_cwd(name, path)` | la sessione usa il layout con cui è partito il client (di solito il `default_layout` dell'utente, con i suoi swap layout) — `src/commands.rs:642-855` |
| altrimenti | `switch_session_with_layout(name, Stringified(kdl), path)` | layout generato qui sotto; la `cwd` scritta nel KDL evita V4 |
| voce layout o `[[session]] layout` (D21, D22) | `switch_session_with_layout(name, BuiltIn(nome)` o `File(nome o path), cwd)` | il layout dell'utente o di Zellij; cwd sotto `/host`, `/data`, `/cache`, `/tmp` = errore (V4: un file non porta la cwd) |

Il confronto dei prefissi è per componenti, come `Path::strip_prefix` (`/tmpx` non è tradotto).

```kdl
layout {
    cwd "<path assoluto>"
    default_tab_template {            // template "default"; "compact" usa zellij:compact-bar
        pane size=1 borderless=true { plugin location="zellij:tab-bar" }
        children
        pane size=2 borderless=true { plugin location="zellij:status-bar" }
    }
    tab focus=true {
        pane command="<shell>" { args "-ic" "<startup>\nexec <shell>"; close_on_exit true; }
    }
    tab name="<window>" cwd="<path window>" {
        pane command="<shell>" { args "-ic" "<startup_script>\nexec <shell>"; close_on_exit true; }
    }
}
```

- `<shell>`: `ModeInfo.shell`, poi `$SHELL`, poi `sh`. `-ic` per sh/bash/zsh/ksh/mksh/dash/fish
  (alias e funzioni della shell utente disponibili, come con `send-keys`); `nu -e "<cmd>"`; altre
  shell: `sh -c "<cmd>\nexec <shell>"`. Un a capo, non `;`, chiude `<cmd>`: `cmd &`, un
  `# commento` finale, un a capo finale e gli heredoc restano validi (test
  `exec_survives_commands_that_break_with_a_semicolon`). Uno startup vuoto dà un `pane` semplice.
- Escape KDL di ogni stringa (`\`, `"`, controlli); `$` → `$$` in `cwd` e `command` (V5).
- Limite: i layout generati non hanno gli swap layout di quello di default.

## 9. Picker

```
  > query▏                                        riga 0: prompt + input (placeholder dim)
  stato giallo / vuoto                            riga 1
> ● 󰆍 dotfiles  nvim                              righe: cursore, icona, chip alias, nome, tab corrente
      ├ nvim                                      sotto-righe: le tab di una sessione viva con 2+ tab (D40)
      └ git
    ~/c/project
  ──────────────────────────                      separatore di gruppo (opzionale)
  ⏎ connect · ^x remove · tab preview · esc       ultima riga: aiuto (se rows ≥ 8)
```

Tasti di sesh (`tui.go:544-606`): `enter` connect (su una riga di tab, D40: `switch_session_with_focus` con la tab, nella sessione corrente `go_to_tab`); il cursore percorre anche le sotto-righe (`App.tab`, `selectable`), che con una query non ci sono; `esc` chiude (zeshij: prima svuota la query);
`ctrl+c` chiude; `up`/`ctrl+p`/`ctrl+k`, `down`/`ctrl+n`/`ctrl+j`; `ctrl+u`/`ctrl+d` mezza
pagina; `ctrl+x` rimozione con conferma (viva → kill; EXITED → delete; zoxide →
`remove_command`; config e layout → messaggio; **sessione corrente → rifiutata con un messaggio**, perché
`kill_sessions` sulla corrente fa uscire da Zellij tutti i suoi client, critica F2); `tab`
preview (zeshij, D18) e `ctrl+o` preview (sesh; il preset di default di Zellij lo intercetta,
come `ctrl+p` e `ctrl+n`: P10); `#` index mode (1–9); prefisso alias (`/`). Pannello troppo
stretto per la preview → messaggio; riquadro di conferma troppo alto → domanda su una riga
nella riga di stato; cursore sulla prima riga finché l'utente non preme un tasto (D18). Dal textinput: caratteri, `backspace`,
`ctrl+w` (cancella una parola), testo incollato (`PastedText`, controlli tolti). Una query più
larga del prompt mostra la coda, con `…` e il cursore; prompt, placeholder e query passano da
`ui::visible`. Salto con cifra (index mode) e auto-connect usano la guardia di `enter`
(`can_connect`). Dialogo di conferma (`confirm.go:95-116`): `y`/`Y` conferma;
`n`/`N`/`q`/`esc` annulla; `enter` = bottone attivo (default Yes); `←`/`→`/`tab`/`shift+tab`/
`h`/`l` cambiano bottone; `ctrl+c` chiude il picker.

Preview: viva, e ogni riga config o layout con il nome di una sessione viva (sesh
`Preview(name)`, D22) → miniatura della tab attiva, o della tab di una sotto-riga (D34, D40): un comando `sh` esegue `zellij -s <s> action dump-screen
--pane-id terminal_<id> --ansi` per ogni pannello scelto da `capture_panes` nel guscio (D20) e
chiude ogni schermo con RS; il picker tiene gli schermi in `Preview.tab` e li compone con
`ui::thumbnail` a ogni render, la pipe in scala 1:1; se la cattura fallisce o è vuota, nome, path e tab da `SessionInfo`; layout → nome e tab dai metadati di
Zellij; EXITED → informazioni; config con
`preview_command` → `$SHELL -c`; config senza o zoxide → `default_session.preview_command` o
`ls {}` (`{}` = path quotato). Debounce 60 ms, numero di sequenza contro i risultati stantii.
Del risultato restano al massimo 500 righe di 4096 byte (`PREVIEW_MAX_LINES`,
`PREVIEW_MAX_LINE_BYTES`).

## 10. Permessi ed eventi

Permessi (una sola richiesta al `load`): `ReadApplicationState`, `ChangeApplicationState`,
`RunCommands`, `ReadCliPipes`. Eventi: `PermissionRequestResult`, `ModeUpdate`, `Key`,
`RunCommandResult`, `Timer`, `Visible`, `PastedText`. Niente `SessionUpdate`: l'unica fonte delle sessioni è
`get_session_list()` (al permesso e ogni secondo), così non c'è da fondere evento e snapshot.

## 11. Strategia di test

| Livello | Cosa | Come |
| --- | --- | --- |
| Unità | config, paths, naming, sources, layout, matcher, ui, history | `cargo test`, casi portati dai test Go elencati nelle reference |
| KDL | ogni layout generato | `Layout::from_kdl` di `zellij-utils` (dev-dependency) |
| App | macchina a stati: input → `Effect` | `cargo test` |
| Render | nessuna riga oltre `rows`/`cols` | `cargo test` su più dimensioni |
| Dal vivo | scenari reali | `scripts/zt.sh` (zellij in tmux, ambiente isolato, zoxide e zeshij.toml di test) |

## 12. Deviazioni volute da sesh

| Tema | sesh | zeshij | Motivo |
| --- | --- | --- | --- |
| `/` nei nomi | ammesso (tmux) | sostituito con `session_separator` | V1 |
| Lunghezza nomi | libera | troncata al budget del socket | V2 |
| Sessioni EXITED | n/a | stessa sorgente delle vive (`tmux`/`zellij` in `sort_order`), dopo le vive; dedup livello 0 | Zellij le resuscita con `switch_session` |
| Ordine delle sessioni vive | `last_attached` | corrente, poi storico zeshij, poi `creation_time` | Zellij non espone `last_attached` |
| `last` | `session_last_attached` | storico `/cache/history` (solo switch fatti con zeshij) | V8 |
| `esc` | esce | svuota la query, poi chiude | convenzione dei plugin Zellij |
| zoxide assente | `sesh list` fallisce | messaggio di stato, lista senza zoxide | robustezza |
| Wildcard via zoxide | finestre e disable ignorati (incoerenza) | applicati come per le directory | stessa directory, stesso risultato |
| File di config | `$XDG_CONFIG_HOME/sesh/sesh.toml` | `$XDG_CONFIG_HOME/zeshij/zeshij.toml`, stesse chiavi; `sesh.toml` non viene letto | richiesta dell'utente (D30) |
| import relativi | alla cwd del processo | alla cartella del file di config | il plugin non ha una cwd significativa |
| `ShortenHome` | prefisso semplice (`/home/user2` → `~2`) | prefisso al confine di directory | bug |
| `strict_mode` | supportato | ignorato | zeshij non supporta tutte le chiavi di sesh |
| Config non valida | il comando fallisce | errore nel picker, lista senza config | robustezza |
| Fallback di finestre e preview | il connect ignora `[default_session] windows` e le finestre/preview della wildcard per le `[[session]]`; `--json` li dichiara | una sola regola, `applyFallbacks` (`lister/format.go:115-132`) | coerenza tra lista, preview e sessione creata |
| `ctrl+x` sulla sessione corrente | `kill-session` (segue `detach-on-destroy`) | rifiutato con un messaggio | in Zellij tutti i client della sessione escono (critica F2) |
| Bug #388 (worktree "fratello") | nome `master/Users/…` | se il path non sta sotto l'ancora git si usa `show-toplevel` come ancora, altrimenti `dirName` | bug (critica F14) |
| Startup command | digitato con `send-keys` nella shell | `<shell> -ic "<cmd>⏎exec <shell>"`: la shell legge la sua config due volte e il comando non entra nella history | non si può scrivere in un'altra sessione (D7) |
| Path delle sessioni vive | `session_path` di tmux | solo per le sessioni create da zeshij (`/cache/paths`) | Zellij non lo espone (critica F7) |
| `[icons]` `zellij` e `dead` | chiavi sconosciute = errore | accettate | un `sesh.toml` condiviso con sesh non deve usarle (critica F12) |
| Pipe con più client | `ResolveClient` sceglie un client | la pipe la gestisce un'istanza nascosta, che sposta il client associato da Zellij | identità con `caller_cwd` (P11); non verificato con più client |
| Tasto della preview | `ctrl+o` | `tab` (e `ctrl+o`) | il preset di default di Zellij intercetta `Ctrl o` (P10, D18) |
| Dimensione del picker | `display-popup -w … -h …` nel keybinding di tmux | `[tui] width` e `height` (celle o `"N%"`); il plugin ridimensiona il proprio pannello floating | `LaunchOrFocusPlugin` non accetta coordinate in Zellij 0.45.1 (D32) |
| Preview in un pannello stretto | nascosta in silenzio | messaggio con la larghezza minima | il pannello flottante è largo metà schermo (D18) |
| Codice di uscita della pipe | `sesh connect` esce con ≠ 0 sugli errori | sempre 0, l'errore è nel testo (`zeshij: …`) | un plugin non imposta il codice di uscita di `zellij pipe` |
| Comandi zoxide di default | `zoxide query {}` ecc. | `zoxide query -- {}` ecc. | un target che comincia con `-` non diventa un'opzione (D19) |
| Output della preview | tutto | prime 500 righe da 4096 byte | memoria del plugin (D19) |
| tmuxinator | sorgente `tmuxinator` e chiave `[[session]] tmuxinator` (uno startup command) | sorgente `layout` (layout dell'utente) e chiave `[[session]] layout` (la sessione nasce dal layout) | in Zellij il progetto di tmuxinator è un layout (D21) |
| Preview di una sessione staccata con più tab | pannello attivo della finestra attiva | miniatura della prima tab | Zellij non espone l'ultima tab usata (D20, P16) |
| Preview di una sessione viva | schermo del pannello attivo (`tmux capture-pane`) | miniatura della tab attiva: tutti i pannelli affiancati in scala, con le loro ultime righe | l'utente vuole vedere tutta la sessione (D34) |
| `list --json` | chiavi di `model.SeshSession`, `Src` = `tmux`… | stesse chiavi nello stesso ordine; `Src` di zeshij; `Layout` in più; `Created`, `LastAttached`, `Activity` sempre `null` | sorgenti e dati di Zellij (D23.4) |
| `{active_window_name}` di una sessione senza client | finestra attiva di tmux | vuoto | senza client nessuna tab è attiva (P16) |
| `list --format <fmt>` | un argomento della CLI | il resto del payload, una coppia di virgolette esterne tolta | il payload di `zellij pipe` è una sola stringa (P19) |
| `--switch` | switch invece di attach | accettato senza effetto | la pipe sposta sempre il client (D23.2) |
| Path relativo in una pipe simultanea | cwd del processo `sesh` | `mkdir`, `root`, `connect -r` e `preview` lo rifiutano se la pipe non ha avviato l'istanza | l'istanza ha la cwd della prima pipe (P20, D24.4) |
| `preview -w` | ristampa la preview di una sessione tmux ogni `--interval`, quando cambia | un solo frame | il plugin non sa quando `zellij pipe` esce (P22, D29.4) |
| `preview_command` di `[[wildcard]]` nelle preview | ignorato: `FindConfigSession` legge la config grezza, `DirectoryStrategy` usa `[default_session]` o `ls` | `layout::resolve`: session → wildcard → default_session → `ls {}` | una sola regola (riga "Fallback di finestre e preview"); README, Differenze |

## 13. Esito della critica

Critica avversaria del 2026-10-21 (agente 5/20, sola lettura). I finding con gravità alta e
media sono stati controllati nel sorgente Zellij dall'orchestratore prima di adottarli.

| Finding | Gravità | Esito |
| --- | --- | --- |
| F1 pipe prima dei permessi e della config | alta | adottato: coda dei comandi pipe finché `App` non è pronta (§5) |
| F2 `ctrl+x` sulla sessione corrente | alta | adottato: rifiutato con un messaggio (§9) |
| F3 ordine degli effetti, blocco della pipe CLI | alta | adottato: ordine obbligatorio e protocollo della pipe (§5); in più il `payload None` che rilancia il plugin |
| F4 più client, un'istanza ciascuno | media | documentato (§5, §12) |
| F5 identità URL + configurazione | media | README: alias in `plugins {}` |
| F6 `Visible` e `Timer` | media | adottato: refresh unico, attribuzione dei timer per durata, sequenze (§5) |
| F7 dedup zoxide contro le vive | media | adottato: `/cache/paths` (`history.rs`) |
| F8 nomi con `/` tra sorgenti | media | già nel contratto di `sources.rs` (confronti sul nome Zellij); test aggiunto ai criteri di A2 |
| F9 direzione dell'ordine | bassa | corretto D11: età crescente |
| F10 tasti non di sesh | bassa | tolti `tab`, `pageup`, `pagedown` dalla lista; aggiunti i tasti del dialogo (§9) |
| F11 `--command` e `--root` | bassa | `command=` supportato come argomento della pipe; `--root` resta un'estensione (F5.2) |
| F12 `[icons]` condiviso con sesh | bassa | documentato (§12) |
| F13 finestra non definita, tab senza script | bassa | già nel contratto di `layout.rs` (`pane` semplice); errore nel log e nell'output della pipe |
| F14 bug #388 | bassa | adottato nel contratto di A1 (§12) |
| F15 `rename_plugin_pane` | bassa | adottato dopo `Granted` (§5) |
| F16 scrittura concorrente di `/cache` | bassa | già fatto: file temporaneo + `rename` |
| Alternativa: niente `SessionUpdate` | — | adottata (§10) |

## 14. Eseguibile `zeshij`

Fase 19 (D35, D36). Un binario nativo, client sottile del plugin: config, sorgenti, nomi,
layout e storico restano nel plugin.

### Struttura

| File | Contenuto |
| --- | --- |
| `Cargo.toml` | workspace: radice = plugin (`default-members`, quindi `cargo test` e `cargo wasm` restano del plugin), membro `cli/` |
| `src/commands.rs` | condiviso con `#[path]`, senza dipendenze: `COMMANDS` (solo test di parità), `BRIDGE_PREFIX`, i parser del payload del plugin (`without_flags`, `split_format`, `without_preview_flags`), che il CLI usa nel test di andata e ritorno |
| `cli/src/main.rs` | albero `clap` (alias di sesh, help in inglese), `completion`, `man` (pagina unica), `pipe_of` (payload con `--` prima del target), `zellij()` (stdin nullo, timeout 10 s, 2 ripetizioni su P23, "not found" = errore, P31), `probe()` (un tentativo, 2 s), `deliver()` (errore = una riga `zeshij: …`), strada "dentro Zellij" |
| `cli/src/bridge.rs` | strada "fuori": bridge, client fantasma nel PTY, segnali, sweep, picker |
| `cli/tests/inside.rs` | test d'integrazione con un `zellij` finto nel `PATH` |

### Strade

```
zeshij <comando>
├─ help · man · completion ──────► locale, nessuna chiamata a zellij
├─ $ZELLIJ ─► zellij pipe --plugin zeshij [--args command=<c>] -- "<payload>"   (picker: launch-or-focus-plugin)
└─ fuori ─► sweep dei bridge orfani ─► bridge zeshij-bridge-<pid>-<nonce> con attach --create-background
     (layout di default, P27; già inizializzato, P32)
     ├─ comandi: fantasma = zellij attach --create <bridge> sullo slave di un PTY (setsid, TIOCSCTTY,
     │           FD_CLOEXEC, master letto da un thread) ─► client nel bridge ─► pipe --session <bridge>
     │    ├─ list · preview · root <path>: rimozione del bridge, poi la risposta su stdout
     │    └─ connect · last · mkdir: destinazione dalla risposta ─► arrivo (bridge senza client,
     │         destinazione viva con un client) ─► SIGKILL al fantasma ─► rimozione del bridge
     │         ─► risposta su stdout ─► exec zellij attach <destinazione>
     └─ picker: client visibile nel bridge + thread: launch-or-focus-plugin, poi attesa dello switch
          (nessun client) o della chiusura del pannello (list-panes -j) ─► rimozione del bridge
```

### Pulizia

- Un solo stato condiviso (`ACTIVE`: nome del bridge, PID del fantasma) e una sola `cleanup()`
  che lo prende e tiene il lock fino alla fine: chi arriva primo (thread principale, thread del
  picker, segnale) rimuove il bridge (`kill-session`, poi `delete-session --force`, che aspetta
  l'uscita del server), chi arriva dopo aspetta. I due comandi girano in un gruppo di processi
  proprio (`zellij_shielded`): Ctrl-C non li ferma a metà.
- Dopo la rimozione (anche nello sweep), `forget_radar` cancella i `zj-radar.presence.*.json`
  con `session_name` = bridge sotto la cache di Zellij (`$XDG_CACHE_HOME/zellij`, poi
  `~/.cache/zellij`): zj-radar del layout dell'utente gira anche nel bridge e lo mostrerebbe
  nelle altre sessioni per 5 minuti (P33, D36.24).
- Il fantasma riceve solo SIGKILL: su SIGTERM un client di Zellij esegue `on_force_close`
  dell'utente, e `"quit"` chiuderebbe la sessione appena creata.
- Le sonde (`list-clients`, `list-panes`, `list-sessions`) hanno un tentativo e 2 s: una sonda
  fallita non conta come risposta (il picker resta aperto, l'attesa continua).
- Nessuna chiamata `zellij` mentre un server è nato da meno di 300 ms (P32: un server sondato
  prima del suo primo client va in panic); dopo `creating session X` la prima sonda aspetta il
  socket di X.
- SIGINT, SIGTERM, SIGHUP: handler con self-pipe `O_CLOEXEC` e un thread che pulisce ed esce con
  `128 + segnale`. Niente maschera bloccata (P29).
- `kill -9` del binario: il master del PTY si chiude, il fantasma riceve SIGHUP ed esce (P30); il
  bridge resta senza client e il comando successivo lo rimuove (sweep: PID morto).

### Plugin

- `on_sessions` legge la sessione corrente, poi toglie i bridge da `live` e `dead`; storico e
  `/cache/paths` non li registrano (P28).
- In una sessione nuova `connect`, `preview` e `list` con i layout aspettano al massimo 2 s che
  `get_session_list` abbia la sessione corrente (P18, D36.18).

### Test

- `cargo test -p zeshij-cli`: payload a tabella, parità dei comandi, man page, nomi, sweep,
  `list-clients`, destinazione, arrivo, `list-panes -j` reale, PTY; `zellij` finto per la strada
  "dentro", le ripetizioni, gli errori e i comandi locali.
- Dal vivo: `scripts/zt.sh cli` e `f19-live.mjs` (C1–C15, test.md).
