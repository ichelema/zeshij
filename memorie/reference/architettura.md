# Architettura di zesh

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

---

## 1. Obiettivo e perimetro

zesh è un plugin Zellij (Rust, `zellij-tile =0.45.1`, `wasm32-wasip1`) che porta il flusso di sesh
dentro Zellij: un picker floating con le sessioni Zellij (vive ed EXITED), le sessioni di
`sesh.toml` e le directory di zoxide; la connessione crea o raggiunge la sessione con le stesse
regole di sesh (nomi, startup command, finestre → tab, wildcard). Comandi CLI via `zellij pipe`.

| Livello | Funzioni |
| --- | --- |
| **MVP** | lettura di `sesh.toml` (chiavi in §6); sorgenti zellij (vive + EXITED), config, zoxide; `sort_order` con gruppi, blacklist, hide-attached, dedup; icone; picker con fuzzy, tasti di sesh, `show_windows`, separatore di gruppo, modalità `#` e `/` (alias, auto-connect); preview (`ctrl+o`); rimozione con conferma (`ctrl+x`); connect completo (catena di sesh, naming git/dir/sostituzioni, startup command, finestre → tab, wildcard, `zoxide add`); `last`; pipe `connect` e `last` |
| **Estensioni** (se c'è tempo, in ordine) | pipe `list` (righe compatibili con `sesh list`, icone opzionali); pipe `root`; sorgente layout (analogo di tmuxinator) e `[[session]] layout`; preview dello schermo di una sessione viva via `zellij action dump-screen` |
| **Escluse** | tmux-pane, tmuxinator, psmux/`tmux_command`, `terminal`/focuser, browser, worktree, `rename --enrich`, cache su disco, `strict_mode`, `window_name_format`, `--switch`/attach da fuori Zellij (da fuori si usa `zellij attach -c`) |

## 2. Vincoli di Zellij che condizionano il progetto

| # | Vincolo | Conseguenza per zesh | Fonte |
| --- | --- | --- | --- |
| V1 | `switch_session*` con nome che contiene `/` non fa nulla (solo log) | ogni nome che diventa sessione passa da `naming::zellij_session_name` | P9, `zellij_exports.rs:2971` |
| V2 | nome vuoto, `.`, `..` o troppo lungo per il socket → il client esce da Zellij | validazione e troncamento obbligatori, budget calcolato dalla cartella socket | `zellij-api.md` §11 |
| V3 | switch verso la sessione corrente = errore (CLI: panic) | il connect verso la sessione corrente non chiama l'API | `lib.rs:1654` |
| V4 | la cwd passata alle API viene tradotta se inizia con `/host`, `/data`, `/cache`, `/tmp` | la cwd va scritta **dentro** il KDL (`layout { cwd "…" }`) | P4, E6a/E6b |
| V5 | il parser KDL espande `~` e `$VAR` nei `cwd` | path con `$` vengono alterati (limite documentato) | `zellij-api.md` §12 |
| V6 | il WASI eredita tutto l'ambiente del server (anche segreti) | mai registrare l'ambiente; leggere solo `HOME`, `SHELL`, `XDG_*`, `ZELLIJ_*`, `TMPDIR` | P7 |
| V7 | il plugin vede solo `/host`, `/data`, `/cache`, `/tmp` | file dell'host (sesh.toml, directory) via `run_command` | `zellij-api.md` §7 |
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

Firme indicative: gli agenti di implementazione possono aggiungere funzioni private, non cambiare
le pubbliche senza motivarlo.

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
- `parse(text) -> Result<Config, String>`; `apply_defaults`; `validate(&Config) -> Result<(), String>`.
- `import_paths(&Config, home, env, config_dir) -> Vec<String>`; `merge_import(&mut Config, Config)`
  (solo `session`, `window`, `wildcard`).
- `sort_groups(&toml::Value) -> Vec<Vec<String>>` (normalizzazione di `sort_order`).
- `PluginOptions::from_map(&BTreeMap<String,String>)` (§6.2).
- `config_path(&PluginOptions, home, env) -> String`.
- `parse_duration(s) -> Option<Duration>` (formati Go: `150ms`, `1s`, `1.5s`, `0s`).

### `naming.rs` (agente)

- `probe_argv(path) -> Vec<String>`: `["sh","-c",PROBE_SCRIPT,"sh",path]`; lo script fa
  `cd -- "$1"`, stampa `pwd -P`, poi `git rev-parse --show-toplevel` e `git worktree list --porcelain`
  separati da `\x1e`. Exit ≠ 0 = la directory non esiste.
- `parse_probe(stdout) -> Option<PathProbe { resolved, toplevel: Option<String>, porcelain }>`.
- `determine_git_root_path(porcelain) -> Option<String>` (sesh `namer/git.go:12-42`).
- `session_name(&PathProbe, &NamingOptions) -> Result<String, String>` = sesh `Name()`;
  `root_name(&PathProbe, &NamingOptions)` = sesh `RootName()`.
- `convert_to_valid_name`, `last_n_components`, `apply_substitutions` (porting 1:1).
- `zellij_session_name(raw, separator, budget) -> Result<String, String>`: §7.
- `name_budget(env: &dyn Fn(&str) -> Option<String>) -> usize`: §7.

### `sources.rs` (agente)

- `Source { Zellij, Dead, Config, Zoxide }`; `SessionData { name, connected_clients, is_current,
  tabs: Vec<String>, creation_secs }`; `ZoxideItem { score, path }`.
- `Entry { source, name, path: Option<String>, score, alias, icon, attached, is_current, tabs,
  config_index: Option<usize>, dead_age_secs: Option<u64>, group }` + `key()` = `"<src>:<name>"`.
- `parse_zoxide(stdout) -> Vec<ZoxideItem>` (score opzionale come sesh `zoxide/list.go`).
- `build_entries(&ListInput) -> Vec<Entry>`: sorgenti → gruppi `sort_order` (score zoxide
  prestato per path) → blacklist (regex sul nome) → hide-attached → dedup (§12 per i livelli).
- `wildcard_matches(pattern_expanded, path) -> bool` (sesh `config_wildcard.go:63-77`: `/**` finale
  = prefisso con almeno un carattere dopo; altrimenti `path.Match`); `find_wildcard`.
- `resolve_icon(&Entry, &Config) -> Option<String>` (precedenza nome > path > prima wildcard).

### `layout.rs` (agente)

- `startup_command(&Config, StartupQuery) -> Option<String>`: precedenze di sesh
  (`--command` > `[[session]]` per nome > `[[wildcard]]` per path, con disable > `[default_session]`
  salvo disable); `{}` → path.
- `windows(&Config, names, session_path, home, env) -> Result<Vec<WindowSpec>, String>`.
- `creation_plan(&NewSession, shell, Template) -> Option<String>`: `None` = basta la cwd, `Some(kdl)`
  = layout generato (§8); `kdl_string(s) -> String` (escape).
- Test con il parser reale `zellij_utils::input::layout::Layout::from_kdl` (dev-dependency).

### `matcher.rs` (agente)

- `filter(items: &[MatchItem], query, &FilterOptions) -> FilterResult { mode, matches }` con
  `MatchItem { name, alias }`, `Match { index, score, positions }`, modi `Normal`, `Alias`, `Index`.
- Regole di sesh `tui.go:819-937`: alias esatto = unica riga; sigillo alias (default `/`); `#`
  = index mode; `separator_aware`; ranking: score decrescente, a parità ordine di lista.
- Motore: `fuzzy_matcher::skim::SkimMatcherV2` (come il session-manager).

### `ui.rs` (agente)

Helper puri di formattazione: `display_width`, `truncate_ansi`, `pad_to`, `windows_text`
(elisione `+N`), `highlight`, `icon_cell`, `ansi_color_code`, `preview_split`, `confirm_box`,
`clip_lines`. Il layout complessivo della schermata lo compone `app.rs`.

### `history.rs` (orchestratore)

- `push(history, current) -> Vec<String>` (in testa, senza duplicati, max 50);
  `pick_last(history, current, existing, blacklist) -> Option<String>`; lettura/scrittura di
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
| `Kill { name }` / `DeleteDead { name }` | `kill_sessions` / `delete_dead_session` → `App::on_remove_result` |
| `SaveHistory(Vec<String>)` | scrittura di `/cache/history` |
| `SetTimeout(f64)` | `set_timeout` |
| `CliOutput { pipe_id, text }` / `CliUnblock { pipe_id }` | `cli_pipe_output` / `unblock_cli_pipe_input` |
| `Close` | `close_self()` |

## 5. Flussi

### Avvio

1. `load`: `PluginOptions` dalla configurazione; ambiente (`HOME`, `SHELL`, `XDG_*`,
   `ZELLIJ_SESSION_NAME`, `ZELLIJ_SOCKET_DIR`, `TMPDIR`); `request_permission` (§10);
   `subscribe`; lettura di `/cache/history`.
2. `PermissionRequestResult(Granted)` → `RefreshSessions`, `RunCommand(cat sesh.toml)`,
   `SetTimeout(1.0)`.
3. config pronta (e import letti) → `RunCommand(zoxide list)` → lista completa.
4. Ogni `Timer` con picker visibile → `RefreshSessions` + nuovo `SetTimeout(1.0)`; la lista si
   ricostruisce solo se i dati cambiano; la selezione resta sulla stessa chiave.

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
sessione viva per nome → EXITED per nome → `[[session]]` per nome → probe del path espanso
(directory esistente) → `zoxide query <target>` + probe → errore `no connection found for '<t>'`.

### Last

`/cache/history` contiene i nomi delle sessioni lasciate con zesh, la più recente in testa. Ogni
switch fatto da zesh mette in testa la sessione corrente. `last` = prima voce diversa dalla
corrente, esistente (viva o EXITED) e non in blacklist; altrimenti `no last session found`.

## 6. Configurazione

### 6.1 `sesh.toml`

Percorso: chiave `config` della configurazione del plugin, altrimenti
`$XDG_CONFIG_HOME/sesh/sesh.toml`, altrimenti `$HOME/.config/sesh/sesh.toml`. File assente =
config vuota. Letto con `run_command(["sh","-c","cat -- \"$1\"","sh",path])`. Import con un secondo
comando (tutti insieme). Errori di parsing o validazione: mostrati nel picker, lista senza config.

Chiavi supportate (nomi TOML identici a sesh, `model/config.go`): `import`, `blacklist`,
`sort_order`, `dir_length`, `git_dir_length`, `git_namer_use_worktree_root`,
`[[name_substitution]]` (`find`, `replace`, `regex`), `separator_aware`, `[default_session]`
(`startup_command`, `preview_command`, `windows`), `[[session]]` (`name`, `path`, `startup_command`,
`preview_command`, `disable_startup_command`, `windows`, `alias`, `alias_auto_connect`, `icon`),
`[[window]]` (`name`, `startup_script`, `path`), `[[wildcard]]` (`pattern`, `startup_command`,
`disable_startup_command`, `preview_command`, `windows`, `icon`), `[tui]` (`show_icons`,
`show_windows`, `prompt`, `placeholder`, `alias_auto_connect_delay`, `alias_filter_prefix`,
`preview`, `preview_width`, `preview_min_width`, `preview_border`, `group_separator`), `[icons]`
(`tmux`/`zellij`, `config`, `zoxide`, `dead`), `[frecency]` (`list_command`, `query_command`,
`add_command`, `remove_command`). Le altre chiavi di sesh sono ignorate senza errore.

### 6.2 Configurazione del plugin (KDL)

| Chiave | Default | Equivalente sesh |
| --- | --- | --- |
| `config` | vedi §6.1 | `--config` |
| `sources` | tutte (`zellij,config,zoxide`) | `-t -c -z` |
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
   il WASM non conosce il sistema, quindi zesh usa sempre 104. `sock_dir` = `$ZELLIJ_SOCKET_DIR`,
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
        pane command="<shell>" { args "-ic" "<startup>; exec <shell>"; close_on_exit true; }
    }
    tab name="<window>" cwd="<path window>" {
        pane command="<shell>" { args "-ic" "<startup_script>; exec <shell>"; close_on_exit true; }
    }
}
```

- `<shell>`: `ModeInfo.shell`, poi `$SHELL`, poi `sh`. `-ic` per sh/bash/zsh/ksh/dash/fish
  (alias e funzioni della shell utente disponibili, come con `send-keys`); altre shell:
  `sh -c "<cmd>; exec <shell>"`.
- Escape KDL di ogni stringa (`\`, `"`, controlli). Path con `$` non supportati (V5).
- Limite: i layout generati non hanno gli swap layout di quello di default.

## 9. Picker

```
  > query▏                                        riga 0: prompt + input (placeholder dim)
  stato giallo / vuoto                            riga 1
> ● 󰆍 dotfiles  nvim git +1                       righe: cursore, icona, chip alias, nome, tab
    ~/c/project
  ──────────────────────────                      separatore di gruppo (opzionale)
  ⏎ connect · ^x remove · ^o preview · esc        ultima riga: aiuto (se rows ≥ 8)
```

Tasti (sesh `tui.go:544-606`): `enter` connect; `esc` svuota la query, se vuota chiude; `ctrl+c`
chiude; `up`/`ctrl+p`/`ctrl+k`, `down`/`ctrl+n`/`ctrl+j`, `tab`/`shift+tab`; `ctrl+u`/`ctrl+d`
mezza pagina; `pageup`/`pagedown`; `ctrl+x` rimozione con conferma (viva → kill; EXITED →
delete; zoxide → `remove_command`; config → messaggio); `ctrl+o` preview; `backspace`; `ctrl+w`
cancella una parola; `#` index mode (1–9); prefisso alias (`/`).

Preview: viva → tab e pannelli da `SessionInfo`; EXITED → informazioni; config con
`preview_command` → `$SHELL -c`; config senza o zoxide → `default_session.preview_command` o
`ls {}` (`{}` = path quotato). Debounce 60 ms, numero di sequenza contro i risultati stantii.

## 10. Permessi ed eventi

Permessi (una sola richiesta al `load`): `ReadApplicationState`, `ChangeApplicationState`,
`RunCommands`, `ReadCliPipes`. Eventi: `PermissionRequestResult`, `ModeUpdate`, `SessionUpdate`,
`Key`, `RunCommandResult`, `Timer`, `Visible`.

## 11. Strategia di test

| Livello | Cosa | Come |
| --- | --- | --- |
| Unità | config, paths, naming, sources, layout, matcher, ui, history | `cargo test`, casi portati dai test Go elencati nelle reference |
| KDL | ogni layout generato | `Layout::from_kdl` di `zellij-utils` (dev-dependency) |
| App | macchina a stati: input → `Effect` | `cargo test` |
| Render | nessuna riga oltre `rows`/`cols` | `cargo test` su più dimensioni |
| Dal vivo | scenari reali | `scripts/zt.sh` (zellij in tmux, ambiente isolato, zoxide e sesh.toml di test) |

## 12. Deviazioni volute da sesh

| Tema | sesh | zesh | Motivo |
| --- | --- | --- | --- |
| `/` nei nomi | ammesso (tmux) | sostituito con `session_separator` | V1 |
| Lunghezza nomi | libera | troncata al budget del socket | V2 |
| Sessioni EXITED | n/a | stessa sorgente delle vive (`tmux`/`zellij` in `sort_order`), dopo le vive; dedup livello 0 | Zellij le resuscita con `switch_session` |
| Ordine delle sessioni vive | `last_attached` | corrente, poi storico zesh, poi `creation_time` | Zellij non espone `last_attached` |
| `last` | `session_last_attached` | storico `/cache/history` (solo switch fatti con zesh) | V8 |
| `esc` | esce | svuota la query, poi chiude | convenzione dei plugin Zellij |
| zoxide assente | `sesh list` fallisce | messaggio di stato, lista senza zoxide | robustezza |
| Wildcard via zoxide | finestre e disable ignorati (incoerenza) | applicati come per le directory | stessa directory, stesso risultato |
| import relativi | alla cwd del processo | alla cartella del file di config | il plugin non ha una cwd significativa |
| `ShortenHome` | prefisso semplice (`/home/user2` → `~2`) | prefisso al confine di directory | bug |
| `strict_mode` | supportato | ignorato | zesh non supporta tutte le chiavi di sesh |
| Config non valida | il comando fallisce | errore nel picker, lista senza config | robustezza |
