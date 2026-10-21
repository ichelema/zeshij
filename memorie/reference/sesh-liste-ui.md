# sesh — liste, configurazione e interfaccia (riferimento per il port zesh)

Analisi di sesh v2.33.0-6-g6ba3b30 (clone in `upstream/sesh`, commit del 2026-10-20) limitata a:
produzione delle liste, `sesh.toml`, nomi di sessione, icone, picker TUI, preview, cache e pacchetti di
supporto. Connect, startup, tmux, last, clone e worktree sono analizzati in `sesh-connect.md`.

Convenzioni delle citazioni:

- `sesh:dir/file.go:riga` = file sotto `/mnt/data/Sviluppo/Progetti/zesh/upstream/sesh/`.
- `zellij:dir/file.rs:riga` = sorgente Zellij v0.45.1 nella scratchpad
  (`.../scratchpad/src/zellij/`).
- `zellij-tile:src/shim.rs:riga` = crate `zellij-tile-0.45.1` nel registry cargo
  (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/zellij-tile-0.45.1/`).
- `skill:references/x.md` = documentazione Zellij 0.45.x estratta in `.claude/skills/zellij/`.
- Ciò che non ho potuto verificare leggendo il codice è marcato "(da verificare)".

## Contenuti

1. [Panoramica e flusso dati](#1-panoramica-e-flusso-dati)
2. [Schema completo di sesh.toml](#2-schema-completo-di-seshtoml)
3. [Algoritmo di `sesh list`](#3-algoritmo-di-sesh-list)
4. [Icone](#4-icone)
5. [Nomi delle sessioni (namer)](#5-nomi-delle-sessioni-namer)
6. [Picker TUI](#6-picker-tui)
7. [Preview](#7-preview)
8. [Cache](#8-cache)
9. [Pacchetti di supporto](#9-pacchetti-di-supporto)
10. [Test significativi da portare](#10-test-significativi-da-portare)
11. [Inventario e portabilità su Zellij](#11-inventario-e-portabilità-su-zellij)
12. [Proposta di perimetro per zesh](#proposta-di-perimetro-per-zesh)

## 1. Panoramica e flusso dati

```
sesh.toml ──configurator──▶ model.Config
                                │
   tmux list-sessions ──┐       ▼
   config [[session]] ──┤   lister.List(opts)  ──▶ SeshSessions{Directory, OrderedIndex}
   tmuxinator list -n ──┤   (parallelo per sorgente, poi sort_order, blacklist,
   zoxide query --list ─┤    hide-attached, dedup, window names, Format)
   tmux list-panes ─────┘       │
                                ├──▶ `sesh list`  : una riga per Name (o JSON)
                                ├──▶ `sesh picker`: TUI bubbletea → nome scelto → Connector.Connect
                                └──▶ CachingLister (opzionale): gob su disco, stale-while-revalidate 5 s
```

Costruzione delle dipendenze: `sesh:seshcli/deps.go:116-180` (`BuildAll`): zoxide è costruito con
`[frecency]` (:126), il lister con config/home/tmux/zoxide/tmuxinator/formatter/issue-cache (:136),
il `CachingLister` solo se `cache = true` (:140-144), il picker riceve previewer, home, lister (come
`WildcardFinder`), zoxide, tmux e una funzione di refresh della cache (:156-160).

Modello centrale `model.SeshSession` (`sesh:model/sesh_session.go:16-48`):

| Campo | Tipo | Chi lo riempie |
| --- | --- | --- |
| `Src` | string | sorgente: `tmux`, `config`, `tmuxinator`, `zoxide`, `tmux-pane` |
| `Name` | string | nome mostrato e scelto (per zoxide è il path con `~`) |
| `Path` | string | path assoluto (vuoto per tmuxinator) |
| `StartupCommand`, `PreviewCommand`, `DisableStartupCommand`, `Tmuxinator`, `Tmuxp`, `WindowNames`, `Alias`, `AliasAutoConnect` | | da `[[session]]` (`sesh:lister/config.go:29-41`); alias copiato anche sulle sessioni tmux omonime (`sesh:lister/tmux.go:30-43`) |
| `Attached`, `Windows`, `Created`, `LastAttached`, `Activity`, `Alerts` | int / *time / []string | solo tmux (`sesh:lister/tmux.go:30-43`) |
| `Score` | float64 | solo zoxide (`sesh:lister/zoxide.go:24-29`) |
| `Icon`, `Wildcard`, `TmuxWindows`, `WindowConfigs`, `Worktree` | | solo con `--json` (`sesh:lister/format.go:79-113`) |
| `Group` | int, `json:"-"` | indice del gruppo di `sort_order` (`sesh:lister/list.go:103-110`) |

`SeshSessions` = `Directory map[chiave]SeshSession` + `OrderedIndex []chiave`
(`sesh:model/sesh_session.go:6-11`). Le chiavi sono `tmux:<nome>`, `config:<nome>`,
`tmuxinator:<nome>`, `zoxide:<path con ~>`, `tmux-pane:<finestra>/<paneID>`
(`sesh:lister/tmux.go:11-13`, `config.go:9-11`, `tmuxinator.go:9-11`, `zoxide.go:22`, `pane.go:10-12`).

## 2. Schema completo di sesh.toml

### 2.1 Dove viene cercato il file

| Caso | Regola | Riferimento |
| --- | --- | --- |
| Flag `--config/-C <path>` (persistente, vale per ogni sottocomando) | il file deve esistere, altrimenti errore `couldn't read config file` | `sesh:seshcli/root_command.go:18`, `sesh:seshcli/deps.go:184`, `sesh:configurator/configurator.go:193-197` |
| Senza flag | `$XDG_CONFIG_HOME/sesh/sesh.toml`; se `XDG_CONFIG_HOME` è vuota, `$HOME/.config/sesh/sesh.toml` (`HOME` via `os.UserHomeDir`) | `sesh:configurator/configurator.go:52-54, 226-238` |
| File assente o illeggibile senza flag | ignorato: si parte da config vuota (l'errore di lettura è scartato) | `sesh:configurator/configurator.go:239` |
| Altre variabili d'ambiente | nessuna (niente `SESH_CONFIG`) | — |

Parsing (`sesh:configurator/configurator.go:65-93`): prima si decodifica solo `strict_mode` (:69); se
`true` si ridecodifica con `DisallowUnknownFields` e una chiave sconosciuta è errore (:70-81); se
`false` un errore di decodifica TOML diventa `ConfigError` con dettagli "umani" (:82-90). Libreria:
`github.com/pelletier/go-toml/v2`. Dopo il parse: import (:95-117), default (:119-139), validazioni
(:144-191) e controllo di `[icons]` (:220).

### 2.2 Risoluzione degli `import`

`sesh:configurator/configurator.go:56-63, 95-117`:

```
per ogni p in import:
    p = os.ExpandEnv(p)                    # $VAR e ${VAR}
    se p inizia con "~": path = Join(HOME, p[1:])
    altrimenti:          path = filepath.Abs(p)   # relativo alla CWD del processo, NON al file di config
    leggi path (errore fatale se manca)
    decodifica NON strict (anche con strict_mode = true)
    aggiungi SOLO: session[], window[], wildcard[]   # tutte le altre chiavi dell'import sono ignorate
```

Niente glob, niente import ricorsivi (l'`import` del file importato è ignorato). Test:
`sesh:configurator/configurator_test.go:209-241` (`$CONFIGS/imported.toml`) e `:243-267` (`~/imports/...`).

### 2.3 Chiavi di primo livello

Tipi in `sesh:model/config.go:46-68`; "Usata in" indica dove la chiave produce effetto nel perimetro.

| Chiave | Tipo | Default | Significato | Usata in |
| --- | --- | --- | --- | --- |
| `cache` | bool | false | abilita `CachingLister` (gob su disco, §8) | `sesh:seshcli/deps.go:140-144` |
| `strict_mode` | bool | false | chiavi sconosciute = errore | `sesh:configurator/configurator.go:69-81` |
| `import` | []string | [] | file aggiuntivi (§2.2) | `configurator.go:95-117` |
| `blacklist` | []string | [] | **regex Go** (non match esatto) applicate al `Name`; pattern non compilabili scartati in silenzio | `sesh:lister/blacklist.go:5-22`, `list.go:112-125`, `tmux.go:147-157` |
| `sort_order` | []string \| [][]string (eterogeneo, `[]any`) | [] → `tmux, config, tmuxinator, zoxide` | ordine dei blocchi; una voce annidata fonde più sorgenti in un gruppo ordinato per score zoxide (§3.5) | `sesh:model/config.go:86-90, 249-272`, `sesh:lister/srcs.go:24-68` |
| `dir_length` | int | 1 (valori < 1 → 1) | componenti finali del path usate per il nome directory | `configurator.go:120-122`, `sesh:namer/dir.go:53-55` |
| `git_dir_length` | int | 1 (< 1 → 1) | come `dir_length` ma per la radice git | `configurator.go:123-125`, `sesh:namer/git.go:80-85` |
| `git_namer_use_worktree_root` | bool | false | ancora il nome git al `--show-toplevel` del worktree corrente invece che alla main working tree | `sesh:namer/git.go:64-76, 107-117` |
| `name_substitution` | [][NameSubstitution] | [] | riscritture del path (con `~`) prima del naming (§5.2) | `sesh:namer/substitute.go` |
| `separator_aware` | bool | false | nel picker `- _ / \` diventano spazio per il fuzzy | `sesh:picker/picker.go:268`, `sesh:picker/tui.go:332-345, 868-871` |
| `tmux_command` | string | "tmux" | binario multiplexer (altro agente) | `sesh:seshcli/deps.go:128` |
| `terminal` | string | "" | app terminale da attivare su macOS (altro agente) | `model/config.go:63` |
| `[default_session]` | tabella | — | §2.4 | |
| `[[session]]` | array di tabelle | [] | §2.4 | |
| `[[window]]` | array | [] | §2.4 | |
| `[[wildcard]]` | array | [] | §2.4 | |
| `[[worktree]]` | array | [] | §2.4 (uso nel perimetro: icone e `Worktree` in `--json`) | |
| `[tui]` | tabella | — | §2.5 | |
| `[icons]` | tabella | — | §2.5 | |
| `[frecency]` | tabella | — | §2.5 | |
| `[browser]` | tabella | — | `application`, `url_command` (macOS, worktree: fuori perimetro) | `model/config.go:240-243` |

Lo schema `sesh:sesh.schema.json` dichiara `additionalProperties: false` ovunque (:430), ma il
codice è permissivo senza `strict_mode`. Lo schema descrive `session.path` come "absolute path"
(:270-273) mentre il codice espande `~` e `$VAR` (`sesh:lister/config.go:20`, `sesh:home/home.go:35-45`).

### 2.4 Tabelle di sessione

`[default_session]` (`sesh:model/config.go:134-142`): `startup_command`, `tmuxp`, `tmuxinator`,
`preview_command`, `windows []string`. Nel perimetro: `preview_command` è il comando di listing delle
directory (`sesh:ls/ls.go:22-25`, default `ls {}`); tutti i campi sono i fallback riportati da
`--json` (`sesh:lister/format.go:115-132`).

`[[session]]` (`sesh:model/config.go:144-162`, incorpora `DefaultSessionConfig`):

| Chiave | Tipo | Default | Significato | Riferimento |
| --- | --- | --- | --- | --- |
| `name` | string | — | nome; voci con `name = ""` sono saltate | `sesh:lister/config.go:17` |
| `path` | string | — | directory; `~` e `$VAR` espansi | `config.go:20` |
| `disable_startup_command` | bool | false | errore `mutually exclusive` se insieme a `startup_command` | `config.go:25-27` |
| `alias` | string | "" | scorciatoia esatta; unica (case-insensitive) | `configurator.go:161-171` |
| `alias_auto_connect` | bool | false | connessione senza Invio quando l'alias è digitato | `sesh:picker/tui.go:646-656` |
| `icon` | string | "" (= non impostata) | sostituisce il glifo della sorgente, solo nel picker e in `--json` | `sesh:lister/icon.go:31-46` |
| `startup_command`, `tmuxp`, `tmuxinator`, `preview_command`, `windows` | | | come `[default_session]`, per singola sessione | `config.go:29-41` |

`[[window]]` (`model/config.go:164-168`): `name`, `startup_script`, `path` (se vuoto → path della
sessione, `sesh:lister/format.go:142`). `[[wildcard]]` (`model/config.go:211-220`): `pattern`,
`startup_command`, `disable_startup_command`, `preview_command`, `windows`, `icon`. Matching
(`sesh:lister/config_wildcard.go:63-77`): pattern espanso con `ExpandPath`; se finisce con `/**`
basta il prefisso `<dir>/` con almeno un carattere dopo (la directory stessa non combacia); altrimenti
`path.Match` (`*` non attraversa `/`, `?`, `[...]`). Prima corrispondenza in ordine di config vince
(:55-59); i pattern sono espansi una volta sola (`sync.Once`, :29-42).

`[[worktree]]` (`model/config.go:225-235`): `repo` ("org/repo"), `path` (con `~`), `worktree_dir`
(default `.wk`, relativo a `path` o assoluto, `:274-280`), `branch_template` (`{number}`),
`base_branch` (`origin/main`), `fetch` (nil = true), `startup_command`, `create_command`, `icon`.
Nel perimetro serve solo per: icona delle sessioni sotto `<path>/<worktree_dir>/<numero>/...`
(`sesh:lister/icon.go:48-52, 78-82`) e campo `Worktree {Repo, Number, Title, State}` in `--json`
(`sesh:lister/worktree.go:42-73`, titolo/stato letti dalla cache JSON `github-issues.v1.json`, §8).

### 2.5 `[tui]`, `[icons]`, `[frecency]`, `[[name_substitution]]`

`[tui]` (`sesh:model/config.go:170-209`):

| Chiave | Tipo | Default | Significato | Riferimento |
| --- | --- | --- | --- | --- |
| `show_icons` | bool | false | colonna icone nel picker (abilita anche le mezzelune del chip alias) | `sesh:picker/picker.go:198-203`, `tui.go:292-299` |
| `show_windows` | bool | false | nomi delle finestre tmux accanto al nome (una sola chiamata `tmux list-windows -a`) | `sesh:lister/list.go:64-70`, `tui.go:1137-1145` |
| `window_name_format` | string | `#{window_name}` | formato tmux per ogni finestra | `model/config.go:18`, `sesh:tmux/list_tmux_win.go:35-44` |
| `prompt` | string | `"> "` (default applicato dal configurator) | prompt dell'input | `configurator.go:126-128` |
| `placeholder` | string | `"Filter Sessions..."` | testo segnaposto; il picker ha un suo default `"Filter sessions..."` che non viene mai usato perché il configurator riempie sempre la chiave | `configurator.go:129-131`, `sesh:picker/picker.go:22, 217-222` |
| `alias_auto_connect_delay` | string (durata Go) | `"150ms"` | attesa prima dell'auto-connect; errore se non è una durata valida | `configurator.go:132-134, 145-147` |
| `alias_filter_prefix` | string (max 1 rune) | `"/"`; `""` disabilita | sigillo che apre la modalità alias; errore se > 1 carattere o spazio | `configurator.go:135-138, 152-159` |
| `preview` | bool | false | pannello preview acceso all'avvio | `sesh:picker/picker.go:229-232` |
| `preview_width` | int % | 60, clamp [10, 90] | quota garantita al preview | `picker.go:151-162` |
| `preview_min_width` | int colonne | 100 | sotto questa larghezza niente split | `picker.go:166-171` |
| `preview_border` | `line`\|`thick`\|`double`\|`none` | `line` (valori ignoti → `line`) | divisore | `picker.go:177-184`, `tui.go:1004-1015` |
| `group_separator` | bool | false | riga sottile tra i gruppi di `sort_order` (solo con filtro vuoto) | `tui.go:837-848` |

`[icons]` (`model/config.go:67-73`, `sesh:icon/icon.go:44-71`): chiavi ammesse `tmux`, `config`,
`zoxide`, `tmuxinator`, `tmux-pane`; ognuna `{ icon = "...", color = "..." }`; sorgente o colore
sconosciuti = errore al caricamento. Colori ammessi (`sesh:ansi/color.go:24-43`): `black red green
yellow blue magenta cyan white`, `bright-*`, `gray`/`grey` (= bright-black); case-insensitive e con
trim (:45-51).

`[frecency]` (`model/config.go:97-111`, `sesh:zoxide/zoxide.go:17-42`): `list_command`
(default `zoxide query --list --score`), `query_command` (`zoxide query {}`), `add_command`
(`zoxide add {}`), `remove_command` (`zoxide remove {}`). Esecuzione senza shell: la stringa è divisa
sugli spazi, ogni token passa per `ExpandPath` e il token uguale a `{}` è sostituito
(`sesh:shell/shell.go:132-149`). Output di `list_command`: una riga per path; se il primo campo è un
float è lo score, altrimenti score 0 (`sesh:zoxide/list.go:34-41`). L'etichetta sorgente resta
`zoxide`.

`[[name_substitution]]` (`model/config.go:121-132`): `find` (obbligatoria), `replace`, `regex`
(bool, default false). Validazione: `find` vuota = errore, regex non compilabile = errore
(`configurator.go:179-191`). Semantica in §5.2.

## 3. Algoritmo di `sesh list`

### 3.1 Sorgenti e selezione

Strategie registrate (`sesh:lister/list.go:38-44`): `tmux`, `config`, `tmuxinator`, `zoxide`,
`tmux-pane`. Selezione (`sesh:lister/srcs.go:86-123`): senza flag di sorgente → `tmux, config,
tmuxinator, zoxide` (:104); con flag → solo quelle richieste, nell'ordine fisso tmux, config,
tmuxinator, zoxide, tmux-pane. `--panes` richiede di essere dentro tmux (`sesh:seshcli/list.go:49-51`).

### 3.2 Dati estratti da ogni sorgente

| Sorgente | Comando / input | Dati nel `SeshSession` | Ordine interno | Riferimento |
| --- | --- | --- | --- | --- |
| `tmux` | `tmux list-sessions -F <21 campi separati da "::">` (`#{session_activity}`, `#{session_alerts}`, `#{session_attached}`, ..., `#{session_last_attached}`, `#{session_name}`, `#{session_path}`, `#{session_windows}`) | Name, Path, Attached, Windows, Created, LastAttached, Activity, Alerts, Alias (da config omonima) | `LastAttached` decrescente (`sort.Slice`, non stabile) | `sesh:tmux/list.go:11-51, 107-112`, `sesh:lister/tmux.go:54-74` |
| `config` | `[[session]]` | Name, Path (espanso), StartupCommand, PreviewCommand, DisableStartupCommand, Tmuxinator, Tmuxp, WindowNames, Alias, AliasAutoConnect | ordine del file (import in coda) | `sesh:lister/config.go:13-48` |
| `tmuxinator` | `tmuxinator list -n` (prima riga `tmuxinator projects:` e ultima riga vuota scartate) | solo Name (niente Path) | ordine dell'output | `sesh:tmuxinator/list.go:9-32` |
| `zoxide` | `zoxide query --list --score` (o `list_command`) | Name = path con `~` (`ShortenHome`), Path, Score | ordine dell'output (score decrescente) | `sesh:lister/zoxide.go:9-35` |
| `tmux-pane` | `tmux list-panes -s -F <7 campi>` (sessione corrente) | Name = `<finestra>/<titolo o comando>` (+ `.N` se duplicato), Path = `pane_current_path` | ordine dell'output | `sesh:tmux/pane.go:11-28`, `sesh:lister/pane.go:14-66` |

Note verificate: `tmux` e `tmuxinator` restituiscono lista vuota in caso di errore
(`sesh:tmux/list.go:13-15`, `sesh:tmuxinator/list.go:12-14`), quindi non fanno fallire la lista;
`zoxide` invece propaga l'errore (`sesh:lister/zoxide.go:14-16`) e `ListCmd` non fa `LookPath`
(`sesh:shell/shell.go:126-130`): senza binario `zoxide` l'intero `sesh list` senza flag fallisce.
Il nome del pane usa `pane_title` solo se diverso dall'hostname, altrimenti `pane_current_command`
(`sesh:lister/pane.go:14-20`).

### 3.3 Flag di `sesh list`

`sesh:seshcli/list.go:90-103`:

| Flag | Effetto |
| --- | --- |
| `-c/--config`, `-t/--tmux`, `-z/--zoxide`, `-T/--tmuxinator`, `-p/--panes` | selezione sorgenti (§3.1) |
| `-H/--hide-attached` | toglie la sessione tmux attaccata (§3.7) |
| `-d/--hide-duplicates` | dedup tra sorgenti (§3.7) |
| `-b/--blacklisted` | mostra **solo** le voci in blacklist (§3.6) |
| `-i/--icons`, `-n/--no-color`, `--icons-exclude src[,src]` | icone della sorgente davanti al nome (§4) |
| `--format '<template>'` | formato riga; incompatibile con `--json` (:45-47) |
| `-j/--json` | array JSON con campi risolti (§3.8) |
| `--no-cache` | con `cache = true`, legge dal vivo e riscrive la cache (:23-28) |

`sesh picker` accetta `-c -t -z -T -H -d` con lo stesso significato (`sesh:seshcli/picker.go:107-113`).

### 3.4 Pipeline (pseudo-codice)

`sesh:lister/list.go:46-157`:

```
List(opts):
    sortOrder = opts.SortOrder se presente, altrimenti config.sort_order       # :50-53
    gruppi    = groupSources(srcs(opts), sortOrder)                            # :54, §3.5
    in parallelo: una goroutine per sorgente; se tui.show_windows e "tmux"
        è tra le sorgenti, anche tmux list-windows -a (non fatale)            # :57-81
    se una strategia ha errore → errore per tutta la lista                     # :86-91
    Directory = unione delle Directory di ogni sorgente                        # :95-100
    scores    = {path → Score} dalle voci zoxide                               # :102
    per ogni gruppo g (indice i):
        idx = groupOrder(g): concatenazione; se |g| ≥ 2 sort stabile per
              score decrescente (score proprio se ≠ 0, altrimenti scores[Path], altrimenti 0)   # :163-200
        ogni sessione in idx: Group = i; append a OrderedIndex                 # :103-110
    se blacklist non vuota o opts.Blacklisted:
        tieni solo le sessioni con isBlacklisted(Name) == opts.Blacklisted     # :112-125
    se opts.HideAttached: rimuovi la prima voce tmux con Name == sessione attaccata   # :131-141
    se opts.HideDuplicates: OrderedIndex = applyDedup(...)                      # :143-148
    attachWindowNames (solo voci tmux)                                          # :154
    return Format(sessions, opts)                                               # :156, §3.8
```

Chiavi duplicate nella stessa sorgente (due `[[session]]` con lo stesso `name`) finiscono due volte
in `OrderedIndex` con i dati dell'ultima (`Directory[key]` sovrascritta): comportamento non
intenzionale, da non replicare.

### 3.5 `sort_order` e gruppi

`SortGroups` (`sesh:model/config.go:249-272`): ogni stringa → gruppo di uno; ogni lista annidata non
vuota → un gruppo; voci di altro tipo scartate (test `sort_order = ["tmux", 7, [], ["config", 3]]` →
`[[tmux],[config]]`, `sesh:configurator/configurator_test.go:527-532`).

`groupSources` (`sesh:lister/srcs.go:24-68`):

```
se nessun gruppo: ogni sorgente attiva è un gruppo, nell'ordine di srcs()      # :25-28
pos[src] = (indiceGruppo, posizioneNelGruppo), confronto case-insensitive,
           una sorgente nominata più volte prende l'ULTIMA posizione            # :31-35
sorgenti non nominate: (MaxInt, MaxInt) → in coda, ordine relativo invariato,
           ognuna gruppo a sé (mai fuse tra loro)                                # :37-43, :57-60
sort stabile per (gruppo, posizione), poi raggruppa le adiacenti con lo stesso gruppo
```

Esempi dai test (`sesh:lister/srcs_test.go:11-90`): `["tmuxinator"]` → `tmuxinator, tmux, config,
zoxide`; `["tMuxiNator","Zoxide","conFIg","tmux"]` → normalizzato; `[["tmux","zoxide"],
["config","zoxide"]]` → `[[tmux],[config,zoxide],[tmuxinator]]`; `[["apple","banana"],"zoxide"]` →
`[[zoxide],[tmux],[config],[tmuxinator]]`. Gruppo fuso con score (`sesh:lister/list_test.go:341-386`):
tmux `live`, zoxide `/hot 90, /notes 20, /cold 1`, config `notes-cfg (/notes)`, `never-cfg (/never)` con
`sort_order = ["tmux", ["config","zoxide"]]` → `live, hot, notes-cfg, notes, cold, never-cfg`, gruppi
`0,1,1,1,1,1`.

### 3.6 Blacklist

`sesh:lister/blacklist.go`: ogni voce è compilata con `regexp.Compile` (pattern non valido = scartato,
:8-10) e confrontata con `MatchString` sul **nome** (non sul path): match di sottostringa non ancorato,
quindi `"scratch"` esclude anche `my-scratch-2`; per un match esatto serve `^scratch$`. Esempi dai test
(`sesh:lister/blacklist_test.go:7-73`): `^~/\.config(?:/.*)?$` esclude `~/.config/opencode`;
`^/Users/[^/]+/\.config$` non esclude `/Users/username/.config/sesh`. Con `-b` e blacklist vuota la
lista è vuota (`sesh:lister/list_test.go:243-252`). `GetLastTmuxSession` applica la stessa blacklist e
restituisce la seconda sessione filtrata (`sesh:lister/tmux.go:141-164`).

### 3.7 hide-attached e dedup

Sessione attaccata = prima sessione tmux con `#{session_attached} != 0` (`sesh:lister/tmux.go:170-182`).
HideAttached gira **prima** del dedup, altrimenti tmux vincerebbe il dedup contro la `[[session]]`
omonima e poi sparirebbe lasciando nulla (`sesh:lister/list.go:127-141`, test `:185-212`).

Dedup (`sesh:lister/dedup.go`), criterio esatto:

| Sorgente | Scartata se una voce **tenuta** di... | ...ha uguale |
| --- | --- | --- |
| `config` | `tmux` | `Name` |
| `tmuxinator` | `tmux` | `Name` |
| `zoxide` | `tmux` oppure `config` | `Path` |
| `tmux`, `tmux-pane` | mai scartate | — |

Livelli (`:37-43`): tmux/tmux-pane = 0, config/tmuxinator = 1, zoxide = 2; si processa livello per
livello e si confronta solo con le voci già tenute (`:77-102`), quindi una voce scartata non ne fa
scartare altre (test `zoxide_survives_when_only_dropped_config_owned_path`, `dedup_test.go:105-115`).
Valore chiave vuoto → tenuta (`:109-111`; tmuxinator non ha Path, perciò zoxide non è mai dedotta
contro tmuxinator, `:25-28`). L'ordine di `OrderedIndex` è preservato (`:95-101`). Due sessioni tmux
con lo stesso path restano entrambe (`dedup_test.go:38-42`).

### 3.8 Output testuale, `--format`, `--json`

Testo (`sesh:seshcli/list.go:82-84`): una riga per `Name` nell'ordine di `OrderedIndex`. Con `--icons`
il `Name` diventa `"\x1b[<colore>m<glifo>\x1b[39m <nome>"`, con `--no-color` `"<glifo> <nome>"`
(`sesh:icon/icon.go:73-89`). `--icons-exclude` confronta la sorgente case-insensitive con trim
(`sesh:formatter/formatter.go:74-81`).

`--format` (`sesh:formatter/formatter.go:87-144`): segnaposto `{name}` (nome già con icona se
`--icons`), `{session}` (nome grezzo), `{source}`, `{path}`, `{active_window_name}`,
`{active_window_name_prefix}` (nome + spazio, o vuoto). Colori `{fg:<colore>}...{/fg}` →
`\x1b[<codice>m ... \x1b[39m`; con `--no-color` i token sono rimossi; colore ignoto, vuoto o token
non chiuso = errore (`:35-72`). I nomi delle finestre attive sono letti con una sola chiamata
`tmux list-windows -a -F "#{session_name}::#{?window_active,#{window_name},}"` solo se il template
li usa e ci sono sessioni tmux (`sesh:lister/format.go:14, 30-36, 61-73`).

`--json` (`sesh:seshcli/list.go:73-80`, `sesh:json/json.go:20-29`): `json.Marshal` dell'array di
`SeshSession` in ordine; i nomi dei campi sono quelli Go (`Src`, `Name`, `Path`, `StartupCommand`,
`PreviewCommand`, `DisableStartupCommand`, `Tmuxinator`, `Attached`, `Windows`, `WindowConfigs`,
`WindowNames`, `Score`, `Icon`, `Alias`, `AliasAutoConnect`, `Tmuxp`, `Wildcard`, `TmuxWindows`,
`Worktree`, `Created`, `LastAttached`, `Activity`, `Alerts`; `Group` escluso). Prima del marshal
`resolve` (`sesh:lister/format.go:79-113`) aggiunge: `Icon` (§4.3), `Worktree`, `Wildcard` (pattern
che combacia con `Path`); per `tmux` i `TmuxWindows {Name, Path, Index, Active}` e alias/auto-connect
dalla `[[session]]` omonima; per `config` e `zoxide` i fallback (`applyFallbacks`, `:115-132`):

```
se StartupCommand == "" e Tmuxinator == "" e !DisableStartupCommand:
    DisableStartupCommand = wildcard.disable_startup_command
    se non disabilitato: StartupCommand = wildcard.startup_command || default_session.startup_command
PreviewCommand = sessione || wildcard || default_session
WindowNames    = sessione || wildcard.windows || default_session.windows
WindowConfigs  = per ogni nome in WindowNames la [[window]] omonima, con path = window.path || Path, espanso
```

Esempio completo nel test `sesh:lister/format_test.go:138-215`.

## 4. Icone

### 4.1 Glifi e colori di default

`sesh:icon/icon.go:36-42` (codepoint verificati con python sul sorgente):

| Sorgente | Glifo | Codice ANSI | Nome colore |
| --- | --- | --- | --- |
| `tmux` | U+EBC8 | 34 | blue |
| `config` | U+E615 | 90 | bright-black |
| `zoxide` | U+F114 | 36 | cyan |
| `tmuxinator` | U+EBEB | 33 | yellow |
| `tmux-pane` | U+EBC8 (uguale a tmux) | 32 | green |

Sono glifi Nerd Font (privati, area PUA); i loro nomi nella Nerd Font (da verificare) non sono citati
nel codice. Resa testuale: `fmt.Sprintf("\033[%dm%s\033[39m", code, glyph) + " " + name`
(`icon.go:73-82`). Override da `[icons]`: `SourceGlyphs` copia i default e applica `icon`/`color`
(`icon.go:44-71`; test `sesh:icon/icon_test.go:31-47`).

Nel picker (`sesh:icon/cell.go`): il colore ANSI è convertito in indice lipgloss (`90-97 → 8-15`,
`30-37 → 0-7`, `:12-26`); la cella è `glifo + " "` colorato, oppure l'icona custom **non stilizzata**
seguita da spazio, sempre riempita a `width + 1` celle (`:55-62`). `width` = larghezza massima tra
icone di `[[session]]`, `[[wildcard]]` e `[icons]`, spazi finali esclusi (`:32-50`); le icone di
`[[worktree]]` non entrano nel calcolo (quirk verificato: il loop non le considera).

### 4.2 Come connect toglie l'icona

`RemoveIcon` (`sesh:icon/icon.go:91-98`): per ogni glifo di sorgente noto (default o override) prova
`strings.CutPrefix(name, glifo + " ")` e restituisce il resto; altrimenti il nome invariato. Non
rimuove sequenze ANSI (ci pensa `fzf --ansi` a monte) né icone custom di `[[session]]` (il picker
restituisce già il nome grezzo, `sesh:picker/tui.go:549-552`). Chiamanti: `sesh connect`
(`sesh:seshcli/connect.go:46`, dopo l'eventuale risoluzione `--root` che riceve ancora la stringa con
icona, `:38-43`), `sesh preview --watch` (`sesh:seshcli/preview.go:89`) e il previewer
(`sesh:previewer/previewer.go:48`). Test: `"📁 dotfiles"` e `" dotfiles"` → `dotfiles`
(`sesh:icon/icon_test.go:73-79`).

### 4.3 Risoluzione dell'icona per riga (picker e `--json`)

`IconResolver` (`sesh:lister/icon.go:28-94`) restituisce `nil` se nessuna icona è configurata (zero
costo per riga). Precedenza, prima corrispondenza vince:

1. `[[session]].name == Name` (:68-70)
2. `[[session]].path` (espanso e pulito) == `filepath.Clean(Path)` (:74-77) — così la stessa
   directory elencata da zoxide ha l'icona
3. `Path` sotto una radice `[[worktree]]` con `icon` (:78-82)
4. prima `[[wildcard]]` che combacia, **anche se senza icona** (allora `""` → glifo di sorgente,
   :83-92)

Test di riferimento: `sesh:lister/icon_test.go:72-83` (session batte wildcard), `:105-129` (prima
wildcard vince anche senza icona), `:131-155` (worktree batte wildcard; la radice del repo non è un
worktree).

## 5. Nomi delle sessioni (namer)

### 5.1 Algoritmo

`Name(path)` (`sesh:namer/namer.go:35-60`) e `RootName(path)` (`:62-84`):

```
path = EvalSymlinks(path)                                   # errore se il path non esiste
per strategia in [nameSubstitution, gitName (o gitRootName), dirName]:
    out = strategia(path)
    valid = convertToValidName(out)                         # "." → "_", ":" → "_", spazi → "_", trim
    se valid != "": return valid
errore "could not determine name from path"
```

`convertToValidName` (`sesh:namer/convert.go:5-10`): `test.name:with.multiple` → `test_name_with_multiple`,
`"  name  "` → `name`, `"a\tb"` → `a_b` (`sesh:namer/convert_test.go`).

### 5.2 Strategia `nameSubstitution`

`sesh:namer/substitute.go:39-53`: se non ci sono regole → `""`; altrimenti `ShortenHome(path)` (prefisso
`$HOME` → `~`, `sesh:home/home.go:22-33`), `ToSlash`, poi le regole in ordine, ognuna sull'output della
precedente (`:16-32`): letterale = `strings.ReplaceAll` (tutte le occorrenze), regex = `ReplaceAllString`
con `$1...`; regex non compilabile saltata. Se il risultato è uguale al path o vuoto → `""` (si passa
alle strategie git/dir). Esempi (`sesh:namer/substitute_test.go:14-88`):

| Input (con `~`) | Regole | Output |
| --- | --- | --- |
| `~/c/dotfiles/.config/nvim` | find `~/c/dotfiles/.config/` → `` | `nvim` |
| `~/work/work/api` | find `work/` → `` | `~/api` |
| `~/c/projects/api` | `~/c/projects/` → `proj:`, poi `proj:` → `🚀 ` | `🚀 api` (poi `convertToValidName` → `🚀_api`) |
| `~/c/dotXconfig/nvim` | find `~/c/dot.config/` letterale | invariato |
| `~/c/workspace/1_docs` | regex `.*/workspace/[0-9]+_(.*)` → `ws-$1` | `ws-docs` |
| `~/c/api` | find `~/c/api` → `" "` | collassa → si usa `dirName` → `api` (`:173-203`) |

`ShortenHome` è un semplice `HasPrefix` + `Replace` del primo match (`home.go:28-30`): con home
`/home/user` il path `/home/user2/x` diventa `~2/x` (quirk da non replicare).

### 5.3 Strategia `gitName` / `gitRootName`

Comandi git usati (`sesh:git/git.go:38, 46, 84`): `git -C <path> rev-parse --show-toplevel`,
`git -C <path> rev-parse --git-common-dir`, `git -C <path> worktree list --porcelain`.

```
gitAnchor(path):                                              # sesh:namer/git.go:64-76
    se git_namer_use_worktree_root: anchor = show-toplevel(path)
    altrimenti: anchor = determineGitRootPath(worktree list --porcelain)
determineGitRootPath(out):                                    # :12-42
    primo blocco (fino a riga vuota): "worktree <p>" → p; riga "bare" → isBare
    se isBare: togli suffisso "/.bare" oppure "/.git"
anchorRepoName(anchor) = git_dir_length > 1 ? lastNComponents(anchor, n) : Base(anchor)   # :80-85
gitName(path) = anchorRepoName + TrimPrefix(ToSlash(path), anchor)                       # :90-102
gitRootName(path):                                            # :107-133
    con worktree_root: anchorRepoName(show-toplevel)
    altrimenti: repo = anchorRepoName(root); top = show-toplevel(path) (vuoto → repo)
                repo + TrimPrefix(top, root)
```

Esempi (`sesh:namer/namer_test.go`, `git_test.go`):

| Path | `worktree list --porcelain` (prima voce) | Config | `Name` | `RootName` |
| --- | --- | --- | --- | --- |
| `/Users/josh/config/dotfiles/.config/neovim` | `worktree /Users/josh/config/dotfiles` | default | `dotfiles/_config/neovim` | `dotfiles` |
| `/Users/josh/projects/sesh/main` | `worktree .../sesh/.bare` + `bare`, poi `worktree .../sesh/main` | default | `sesh/main` | `sesh/main` |
| `/Users/hansolo/code/project/nu/.wk/5969` | `worktree .../nu` + voce `.../nu/.wk/5969` | default | `nu/.wk/5969` → `nu/_wk/5969` | idem |
| idem | idem | `git_dir_length = 2` | `project/nu/_wk/5969` | |
| `/Users/semi/work/path/bernoulli/dev` (worktree "fratello") | `worktree .../bernoulli/master`, poi `.../bernoulli/dev` | default | **bug #388**: `master/Users/semi/work/path/bernoulli/dev` (`git_test.go:374-386`) | |
| idem | idem | `git_namer_use_worktree_root = true` | `dev`; con `git_dir_length = 2` → `bernoulli/dev` | `bernoulli/dev` |
| `/Users/alice/My Projects/cool repo/src` | `worktree /Users/alice/My Projects/cool repo` | default | `cool repo/src` → `cool_repo/src` | |
| directory non git | `WorktreeList` false o errore | | `""` → `dirName` | |

### 5.4 Strategia `dirName`

`lastNComponents(path, dir_length)` (`sesh:namer/dir.go:14-50`): `Clean` + `ToSlash`; `n ≤ 1` → `Base`;
altrimenti raccoglie fino a `n` componenti dalla fine. Esempi (`sesh:namer/dir_test.go:18-36`):
`/Users/john/projects/sesh` con 1/2/3 → `sesh`, `projects/sesh`, `john/projects/sesh`; `/one/two`
con 5 → `one/two`; `/` → `/`; `/Users/john/projects/sesh/` con 2 → `projects/sesh`;
`projects/sesh/subdir` con 2 → `sesh/subdir`.

### 5.5 Vincolo Zellij sui nomi

Zellij rifiuta nomi vuoti, `.`/`..` e **qualsiasi nome con `/`**
(`zellij:zellij-utils/src/sessions.rs:521-534`, usata dalla CLI in `zellij:src/commands.rs:141` e dal
web client) e limita la lunghezza perché il nome entra nel path del socket Unix (108 byte,
`zellij:zellij-utils/src/cli.rs:40-49`). I nomi tipici di sesh (`dotfiles/_config/neovim`, `sesh/main`)
non sono quindi validi: il port deve sostituire `/` (per esempio con `_` o un separatore Unicode).
Se la validazione scatti anche per `switch_session*` chiamate dal plugin è da verificare; prudente
applicarla comunque.

## 6. Picker TUI

### 6.1 Libreria e avvio

`charm.land/bubbletea/v2` 2.0.10, `charm.land/bubbles/v2` 2.2.1 (textinput), `charm.land/lipgloss/v2`
2.0.6, `github.com/sahilm/fuzzy` 0.1.3 (`sesh:go.mod:6-14`). Schermo alternativo (`sesh:picker/tui.go:1176`).
`Pick` (`sesh:picker/picker.go:197-304`) costruisce `Options` (:265-287), lancia il programma e
restituisce il nome grezzo scelto, `""` se annullato, errore `couldn't list sessions` se la fetch
fallisce. I dati arrivano in modo asincrono da `fetchFunc` (= `Lister.List`, `sesh:seshcli/picker.go:43-45`);
nel frattempo la UI mostra "Loading sessions...".

Opzioni e precedenza (`sesh:seshcli/picker.go:47-88`, `picker.go:197-287`):

| Opzione | Flag | Config | Note |
| --- | --- | --- | --- |
| icone | `-i/--icons` (solo accende) | `tui.show_icons` | |
| finestre | — | `tui.show_windows` | |
| separator-aware | `-s/--separator-aware` | `separator_aware` | il flag è letto in `PickerOptions` ma `Pick` usa solo la config (`picker.go:268`): flag inerte (quirk verificato) |
| prompt / placeholder | `-p/--prompt`, `--placeholder` | `tui.prompt`, `tui.placeholder` | |
| query iniziale | `-q/--query` | nessuna (voluto) | entra come se digitata, ma non attiva auto-connect |
| auto-connect alias | `--no-alias-auto` | `alias_auto_connect` per sessione | |
| preview | `--preview` / `--no-preview` (vince) | `tui.preview` | |
| cache | `--no-cache` | `cache` | |

### 6.2 Layout

Da `View` (`sesh:picker/tui.go:1066-1182`):

```
<2 spazi><prompt><input>                      riga 1
<2 spazi><status giallo> oppure vuota         riga 2 (headerLines = 2)
<prefisso><gutter><icona><chip><nome><finestre>   per ogni riga visibile
```

- prefisso: `"> "` verde bold sulla riga del cursore, `"  "` altrove (:1104, 1122-1125);
- gutter in index mode: `"N "` blu per N = 1..9, `"  "` oltre (:1199-1204);
- cella icona (§4.1) solo con `show_icons` (:1131-1133);
- chip alias: ` wp ` = U+E0B6 + testo in reverse video + U+E0B4 + spazio con icone, `[wp] ` senza
  (:258-307); la parte di alias che combacia è verde (ANSI 2);
- nome con i caratteri abbinati in verde bold, resi per blocchi contigui (:1311-1343);
- finestre in grigio faint (ANSI 8) nel budget di colonne rimasto, elisione `+N` (:1269-1309; test
  `sesh:picker/picker_test.go:1522-1545`: `["editor","server","logs"]` con budget 14 → ` editor +2`).

Dimensioni (:991-1064): lista max 60 colonne, min 40; righe visibili = altezza − 2 (fallback 5 prima
di conoscere la dimensione, :978-989). Separatore di gruppo: riga `"  " + "─" × (larghezza−2)` in
ANSI 8, non selezionabile, solo con `group_separator` e filtro vuoto (:837-848, :1189-1195).

Preview a destra (:1030-1064, :1212-1241): attivo se `preview` e `previewFunc` e larghezza ≥
`preview_min_width`; `cols = width × preview_width / 100`, alzato a `width − 60` se la lista
supererebbe il cap, limitato a `width − 40`; divisore lipgloss (Normal/Thick/Double o nessuno) in
ANSI 8, padding sinistro 1, padding superiore 2. Casi di test (`picker_test.go:1802-1827`):
`(100 col, 60 %) → preview 60 / lista 40`; `(120, 60) → 72 / 48`; `(200, 60) → 140 / 60`;
`(200, 20) → 140 / 60`; `(120, 90) → 80 / 40`. Il contenuto è tagliato riga per riga in modo
ANSI-aware con reset `\x1b[0m` per riga (:1246-1265).

Dialogo di conferma (`sesh:picker/confirm.go:186-273`): riquadro arrotondato blu (ANSI 4), larghezza
interna 40–60, centrato sopra la lista (compositor lipgloss), con domanda, nome in bold, path faint
(solo per zoxide quando diverso dal nome), bottoni ` Yes `/` No ` (focalizzato in reverse bold).

### 6.3 Tasti e azioni

`sesh:picker/tui.go:544-606` (lista) e `sesh:picker/confirm.go:95-116` (dialogo):

| Tasto | Azione |
| --- | --- |
| `enter` | sceglie la riga evidenziata (nome grezzo) ed esce; durante il caricamento non fa nulla |
| `esc`, `ctrl+c` | esce senza scelta |
| `up`, `ctrl+k`, `ctrl+p` / `down`, `ctrl+j`, `ctrl+n` | cursore ±1 (con clamp) |
| `ctrl+u` / `ctrl+d` | mezza pagina |
| `ctrl+x` | apre il dialogo: riga zoxide → `remove_command`; riga tmux → `tmux kill-session`; altre sorgenti → status "Only tmux sessions and zoxide entries can be removed" |
| `ctrl+o` | accende/spegne il preview (inerte senza previewer) |
| `1`–`9` in index mode | salto alla riga N (digit fuori lista = no-op); `0` filtra normalmente |
| altro | va al `textinput` (filtro); le combinazioni sopra sono intercettate prima, quindi i binding di default del textinput per `ctrl+k/u/d/n/p` sono oscurati (binding del textinput non verificati nel sorgente: da verificare) |
| dialogo: `y`/`Y` conferma; `n`/`N`/`q`/`esc` annulla; `enter` = bottone attivo (default Yes); `←`/`→`/`tab`/`shift+tab`/`h`/`l` cambiano bottone; `ctrl+c` chiude tutto il picker | |

Dopo una rimozione riuscita la riga è tolta dalla lista in memoria (match su sorgente + nome, più
path per zoxide), il filtro è riapplicato, il cursore non supera l'ultima riga
(`confirm.go:150-175`); in caso di errore la riga resta e compare lo status `Couldn't kill session:
...` / `Couldn't remove entry: ...` (:277-282). Con `cache = true` la cache è riscritta dopo
l'azione (`sesh:picker/picker.go:96-117`).

### 6.4 Modalità e algoritmo di filtro

`filterFor(raw)` (`tui.go:819-829`):

```
se raw inizia con alias_filter_prefix (default "/"): filterAliases(resto)       # alias mode
altrimenti se raw inizia con "#":                     filterSessions(resto)     # index mode (numera 1-9)
altrimenti:                                           filterSessions(raw)
```

`filterSessions(pattern)` (`:853-884`):

```
se pattern == "": tutte le voci nell'ordine della lista
se pattern (case-insensitive, NON normalizzato) è esattamente un alias:
    unica riga = la sessione target (dalla lista, o voce sintetica Src="config" se non elencata)   # :689-710
altrimenti:
    se separator_aware: pattern e nomi con "-", "_", "/", "\" → " "                                  # :332-336, 868-871
    matches = fuzzy.FindFromNoSort(pattern, nomi)        # ordine di lista, non ordinato
    rankMatches: score' = Score − penalty + max(penalty, −5), penalty = |abbinati| − |nome| (≤ 0)
                 sort STABILE per score' decrescente → a parità resta l'ordine di lista (tmux prima)   # :906-937
    per ogni match: indici abbinati per l'evidenziazione; chipMatchLen se il pattern è prefisso dell'alias
```

Il cap a 5 della penalità "caratteri non abbinati" è il cuore del ranking: sahilm/fuzzy toglie un
punto per ogni carattere non abbinato senza limite (verificato dal codice di sesh, `:908-916`), così
`sesh/w/423 — Add opt-in preview pane to the picker TUI` perdeva contro `~/c/sesh`. Con il cap, per
`sesh` quel nome lungo è primo (`picker_test.go:617-626`), per `c sesh` restano prima i nomi corti
(`~/c/sesh`, `~/c/sesh/w/411`, `~/c/re/sesh`, `:628-639`) e `sesh` esatto batte un prefisso lungo
(`:641-658`). Gli altri bonus di sahilm/fuzzy (primo carattere, dopo separatore `/-_ .\`, camelCase,
adiacenza, penalità sui caratteri iniziali non abbinati; confronto case-insensitive) non sono nel
sorgente di sesh: da verificare nella libreria prima di riprodurne il ranking. Per zesh la decisione
D5 adotta `fuzzy-matcher` 0.3.7 (`SkimMatcherV2`, come il session-manager di Zellij,
`zellij:default-plugins/session-manager/src/session_list.rs:41-45`), quindi il ranking sarà diverso
per costruzione: conviene portare i **test di ordinamento** come requisiti e non l'algoritmo.

Alias mode (`:727-776`): candidati = sessioni con alias in ordine di lista + alias non elencati
(ordinati per alias) come voci sintetiche; prima gli alias di cui la query è prefisso (chip
evidenziato), poi i nomi che contengono la query; senza alias configurati la vista dice "No aliases
configured" (:1089-1096). Auto-connect (`:646-679`): in alias mode scatta per qualsiasi alias esatto;
in modalità normale solo se `alias_auto_connect = true`; parte un timer di `alias_auto_connect_delay`
con numero di sequenza invalidato a ogni modifica del filtro; `0s` scatta subito; funziona anche
durante il caricamento (il target viene dalla config); mai per una `--query` iniziale (il timer è
armato solo quando l'input cambia per un tasto, `:614-630`).

### 6.5 Preview nel picker

`schedulePreview` (`:445-466`): nessuna fetch se il pannello è spento, se il nome è già mostrato o già
in volo; altrimenti `previewSeq++` e `tea.Tick(60 ms)` → `fetchPreview` in un `tea.Cmd` (fuori dal
loop eventi) → `previewLoadedMsg` scartato se `seq` non è più corrente (`:491-506`). Stati del
pannello (`:1212-1226`): errore → `Preview unavailable: <err>` (faint, senza chiudere il picker);
nessun nome → `Loading preview...`; contenuto vuoto → `No preview`.

### 6.6 Cosa succede alla selezione

`sesh:seshcli/picker.go:90-102`: `chosen == ""` → esce senza errore; altrimenti
`Connector.Connect(chosen, ConnectOpts{})` (altro agente). Il valore scelto è sempre `item.name`
(nome grezzo, mai icona/chip/finestre, `tui.go:549-552`, test `picker_test.go:275-287, 870-878`).

## 7. Preview

### 7.1 Strategie (`sesh preview <nome|dir>`)

`sesh:previewer/previewer.go:34-60`: `RemoveIcon(name)`, poi le strategie in ordine; la prima con
output non vuoto vince; un errore interrompe.

| # | Tipo voce | Condizione | Comando | Riferimento |
| --- | --- | --- | --- | --- |
| 1 | sessione tmux | `FindTmuxSession(nome)` (lista live) | `tmux capture-pane -e -p -t <nome>:` (ANSI incluso) | `sesh:previewer/tmux.go:17-30`, `sesh:tmux/tmux.go:80-82` |
| 2 | `[[session]]` con `preview_command` | `FindConfigSession(nome)` e comando non vuoto | `$SHELL -c "<preview_command con {} → path quotato>"` | `sesh:previewer/config.go:17-36`, `sesh:shell/shell.go:170-198` |
| 3 | `[[session]]` senza `preview_command` | come sopra | `ls.ListDirectory(path)` = `default_session.preview_command` o `ls {}` via `$SHELL -c` | `sesh:previewer/default_config.go:19-30`, `sesh:ls/ls.go:21-32` |
| 4 | directory (voci zoxide, path digitati) | `ExpandPath(nome)` esiste ed è directory (`os.Stat`) | `ls.ListDirectory(abs)` | `sesh:previewer/directory.go:19-33`, `sesh:dir/dir.go:26-41` |
| — | tmuxinator, tmux-pane | nessuna strategia | output vuoto | |

Il `preview_command` di `[[wildcard]]` **non** è usato dal previewer (nessuna strategia wildcard:
verificato in `previewer.go:34-39`); compare solo nel `--json`. Segnaposto: `{}` sostituito con il
path tra apici singoli POSIX (`shell.go:166-172`), quindi `preview_command` può usare pipe e `&&`.
`$SHELL` vuota → `sh` (:155-160). Un errore che inizia con `no server running on` è trattato come
output vuoto (:189-194).

### 7.2 `sesh preview --watch`

`sesh:seshcli/preview.go:62-104`: `--interval` default 500 ms; se il nome non è una sessione tmux viene
stampata una sola volta; altrimenti ciclo che ristampa solo quando il contenuto cambia, con
`\033[2J\033[H` davanti ai frame successivi, e mantiene l'ultimo frame se la cattura è vuota
(`:27-60`, test `sesh:seshcli/preview_test.go:36-93`).

## 8. Cache

### 8.1 Cache della lista (`cache = true`)

| Aspetto | Valore | Riferimento |
| --- | --- | --- |
| Cosa | `SeshSessions` **completo e non filtrato** (`List(ListOptions{})`) + timestamp, codifica gob | `sesh:lister/caching_lister.go:36`, `sesh:cache/cache.go:20-24, 60-67` |
| Dove | `$XDG_CACHE_HOME/sesh/sessions.gob`, altrimenti `~/.cache/sesh/sessions.gob` | `sesh:cache/store.go:14-24`, `cache.go:39-41` |
| Scrittura | atomica: temp file unico + rename, chmod 0644 | `store.go:30-57` |
| TTL | `softTTL = 5 s`: fresca → cache; stantia → cache subito + rivalidazione in background; assente/corrotta → fetch sincrona + scrittura | `caching_lister.go:13, 33-63` |
| Invalidazione | `sesh connect` (refresh in background + `Wait`), `sesh cache refresh` (per hook tmux `session-created`/`session-closed`), rimozioni dal picker, `--no-cache` (legge dal vivo e riscrive) | `sesh:seshcli/connect.go:52-55`, `sesh:seshcli/cache.go:20-44`, `sesh:picker/picker.go:96-117`, `caching_lister.go:77-79` |
| Filtri post-cache | flag di sorgente, `HideAttached` (chiede la sessione attaccata dal vivo), `HideDuplicates`; poi `Format` | `caching_lister.go:83-139` |
| A cosa serve | risparmiare le chiamate tmux/zoxide/tmuxinator a ogni invocazione del binario (ogni `sesh list` è un processo nuovo) | README `Cache` |

Limiti verificati leggendo `caching_lister.go:36, 93-139`: con la cache attiva `--blacklisted`,
`--panes` e `ListOptions.SortOrder` non hanno effetto (la lista interna è calcolata con opzioni vuote
e i filtri post-cache non li considerano). I nomi delle finestre (`show_windows`) sono invece dentro
la cache perché dipendono dalla config.

### 8.2 Cache a namespace (issue GitHub)

`cache.Namespace[T]` (`sesh:cache/store.go:81-211`): file JSON `<cachedir>/<name>.v<version>.json`,
voci `{value, fetched_at, missing}` con TTL e TTL separato per i negativi; `Lookup` restituisce anche le
voci scadute (`found` true, `fresh` false) per mostrare dati stantii e aggiornare dietro; `Prune`
cancella le versioni vecchie. Nel perimetro è letta da `worktreeResolver` per `Title`/`State` del
`Worktree` in `--json` (`sesh:lister/worktree.go:63-67`; namespace `github-issues` v1, TTL 24 h,
negativi 1 h, `sesh:worktree/list.go:21-31`). Non è pertinente al port se i worktree restano esclusi.

## 9. Pacchetti di supporto

| Pacchetto | Ruolo | Note per il port |
| --- | --- | --- |
| `model` | tipi puri: `Config` e sottotabelle, `SeshSession(s)`, `TmuxSession/Window/Pane`, `ZoxideResult`, `TmuxinatorConfig`, costanti dei default (`sesh:model/config.go:10-43`), `SessionNameSeparator = " — "` (`sesh:model/session_name.go:6`) | diventa il modulo `config` + `session` di zesh |
| `replacer` | sostituzione di segnaposto con Aho-Corasick: case-insensitive ASCII, solo parole intere, leftmost-first (`sesh:replacer/replacer.go:17-38`); usato dallo startup (altro agente), non dal previewer né da zoxide | in Rust basta `str::replace` sequenziale; "parole intere" è un dettaglio da decidere lato connect |
| `convert` | parsing dell'output tmux: `StringToTime` (epoch → `*time.Time`, **`os.Exit(1)` se non numerico**), `StringToInt` (idem), `StringToBool` (`"1"`), `StringToIntSlice`, `StringToFloat` (`sesh:convert/string.go`) | non applicabile (niente output tmux); `StringToFloat` serve per lo score zoxide |
| `formatter` | `--icons`/`--format` su una copia della lista (§3.8) | solo se zesh espone una lista testuale via pipe |
| `json` | `json.Marshal` dell'array (`sesh:json/json.go:20-29`) | idem |
| `ansi` | nomi colore → codici SGR (`sesh:ansi/color.go`) | diretto (tabella) |
| `dir` | `Dir(path)`: `Abs` + `Stat` + `IsDir`; `RootDir`: radice git, con caso bare `.bare` (`sesh:dir/dir.go:26-78`) | preview e `--root` |
| `home` | `ShortenHome` (prefisso `$HOME` → `~`), `ExpandPath` (`os.ExpandEnv` poi `~` iniziale → `$HOME`, `sesh:home/home.go:22-45`); `~` a metà path non è espansa (`home_test.go:73-81`) | diretto; usare `dirs`/`std::env::var("HOME")` (nel plugin `HOME` è del processo Zellij: da verificare che sia visibile in WASI) |
| `ls` | `ListDirectory(path)` = `default_session.preview_command` o `ls {}` via `$SHELL -c` (`sesh:ls/ls.go:21-32`) | `run_command` |
| `shell` | `Cmd` (LookPath + buffer), `ListCmd` (split su `\n`, senza LookPath), `PrepareCmd` (split su spazi + `{}`), `ShellCmd` (`$SHELL -c`, quoting POSIX) (`sesh:shell/shell.go`) | `run_command`/`run_command_with_env_variables_and_cwd` |
| `zoxide` | §2.5 e §3.2; `Query` = `zoxide query <q>` con score 0 (`sesh:zoxide/query.go`); `Add`/`Remove` | `run_command` + `RunCommandResult` |
| `tmuxinator` | `tmuxinator list -n` e `tmuxinator start --no-attach --name <s> <s>` (`sesh:tmuxinator/tmuxinator.go:21-23`) | analogo: layout KDL (§11) |

## 10. Test significativi da portare

Nomi dei test Go, posizione e comportamento (input → atteso). I più adatti a diventare test unitari
Rust sono quelli puri (senza mock di tmux).

| Test | File:riga | Comportamento |
| --- | --- | --- |
| `TestSortSources` | `sesh:lister/srcs_test.go:11-48` | `["tmuxinator"]` → `tmuxinator,tmux,config,zoxide`; maiuscole ignorate; voci ignote scartate; duplicati → ultima posizione |
| `TestGroupSources` | `srcs_test.go:50-90` | liste annidate → gruppi; non nominate in coda come gruppi di uno; gruppo di sole sorgenti inattive saltato |
| `TestSrcs` | `srcs_test.go:92-166` | selezione da flag; `--panes` aggiunge `tmux-pane` in coda |
| `TestMergedSortOrderGroup` | `list_test.go:341-386` | gruppo fuso ordinato per score zoxide, config senza score in coda, `Group` 0/1 |
| `TestListOptionsSortOrderOverridesConfig` | `list_test.go:388-423` | `opts.SortOrder` batte la config |
| `TestFlatSortOrderKeepsSourceBlocks` | `list_test.go:425-455` | lista piatta = blocchi separati |
| `TestHideDuplicates` | `list_test.go:14-183` | 8 casi: stesso nome con path diversi tenuti; stesso path → zoxide scartata; tmuxinator/zoxide mai dedotte tra loro |
| `TestHideAttachedBeforeHideDuplicates` | `list_test.go:185-212` | sessione attaccata rimossa prima del dedup: resta la `[[session]]` omonima |
| `TestBlacklistedFlag` | `list_test.go:214-293` | `^scratch$`, `^temp` con `-b` → `scratch, temporary`; senza `-b` → `work`; `-b` con blacklist vuota → vuoto |
| `TestApplyDedup` | `dedup_test.go:28-138` | 13 casi, incluso `zoxide_survives_when_only_dropped_config_owned_path` |
| `TestIsBlacklisted` | `blacklist_test.go:7-73` | regex non ancorate; `test` combacia solo `test`/non `other` |
| `TestFindConfigWildcard` | `config_wildcard_test.go:15-102` | `~/projects/*` non combacia `.../projects/foo/bar`; `~/deep/**` combacia nidificati ma non `~/deep` né `~/deep/` |
| `TestListTmuxPanes` | `pane_test.go:29-113` | nomi `editor/vim`, titolo custom, suffissi `.0`/`.1` sui duplicati |
| `TestGetLastTmuxSession` | `tmux_test.go:104-180` | seconda sessione non in blacklist; `^scratch-.*` salta `scratch-123` |
| `TestFindTmuxSessionByBase` | `find_by_base_test.go:11-61` | esatto > prefisso `base + " — "`; `sesh` non combacia `sesh-ui` |
| `TestFormatJsonResolvesSessions` | `format_test.go:138-215` | catena di fallback startup/preview/windows, `WindowConfigs` con path espanso, `Icon`, `Wildcard`, `TmuxWindows`, alias su tmux |
| `TestIconResolver_*` (10 test) | `icon_test.go:30-155` | precedenza nome > path > worktree > prima wildcard; `icon = ""` = non impostata; trailing slash nel path |
| `TestSourceGlyphs_*`, `TestAddIcon_ConfiguredColor`, `TestRemoveIcon`, `TestColumnWidth_SourceIcons` | `sesh:icon/icon_test.go:15-84` | override, errori, `"\033[31mT\033[39m dotfiles"`, strip del glifo, larghezza 2 per emoji |
| `TestColorCode` | `sesh:ansi/color_test.go:9-32` | `"  Bright-Magenta  "` → 95; `gray` → 90; `orange` → ko |
| `TestRenderColors`, `TestFormat` | `sesh:formatter/formatter_test.go:12-164` | token `{fg:}`; `{active_window_name_prefix}` con/senza nome; `--icons-exclude " TMUX "`; input non mutato |
| `TestListResults`, `TestQuery` | `sesh:zoxide/list_test.go:11-80`, `query_test.go` | parsing con e senza score, backend custom `fasd` |
| `TestListConfigs` | `sesh:tmuxinator/list_test.go:11-31` | scarto prima/ultima riga |
| `TestGetConfig_*` (XDG, ImportPath*, Alias*, SourceIcon*, SortOrder*, DuplicateAliases, GroupSeparator) | `sesh:configurator/configurator_test.go:90-542` | ricerca file, import con `$VAR`/`~`, default `150ms`/`/`, errori di validazione, `sort_order` malformato |
| `TestValidateNameSubstitutions` | `configurator_test.go:452-507` | `find` vuota e regex rotta = errore; `(unterminated` letterale ammesso |
| `TestExpandPath`, `TestShortenHome` | `sesh:home/home_test.go:11-119` | `$WORK/app`, `${WORK}/app`, `~/$PROJECT`, `~` a metà path non espansa |
| `TestFromPath` | `sesh:namer/namer_test.go:14-104` | `dotfiles/_config/neovim`, `sesh/main` (bare), `neovim` (non git), symlink risolti prima |
| `TestDirName` | `namer/dir_test.go:13-53` | 12 casi di `dir_length` |
| `TestConvertToValidName` | `namer/convert_test.go:9-57` | `.`/`:`/spazi → `_` |
| `TestApplySubstitutions`, `TestNameSubstitutionStrategy`, `TestNameUsesSubstitutionBeforeDirStrategy`, `TestNameFallsThroughWhenSubstitutionCollapses` | `namer/substitute_test.go:14-203` | §5.2 |
| `TestDetermineGitRootPath`, `TestGitName`, `TestGitRootName`, `TestGitNameWithWorktreeRootOption` | `namer/git_test.go:14-490` | §5.3, incluso bug #388 e `git_dir_length` |
| `TestApplyFilter_*` (fuzzy, SeparatorAware, LongName*, ExactName*, Alias*, AliasMode*, Sigil*) | `sesh:picker/picker_test.go:82-133, 536-658, 1116-1200, 1346-1462` | §6.4: ranking, normalizzazione separatori, alias esatto unico, alias mode |
| `TestIndexMode_*` | `picker_test.go:1993-2082` | salto 1–9 sulla lista filtrata; `0` filtra; alias sigil vince |
| `TestAliasAutoConnect_*`, `TestScheduleAliasAutoConnect_*` | `picker_test.go:1212-1335, 1468-1512` | timer, seq stantio, opt-in, delay 0, alias mode senza opt-in, soppressione |
| `TestWindowsText` | `picker_test.go:1522-1545` | elisione `+N` nel budget |
| `TestPreview_*`, `TestClipLines*` | `picker_test.go:1610-1955` | debounce/seq, errori non fatali, larghezze dello split, clip ANSI |
| `TestGroupSeparator_*` | `picker_test.go:2114-2175` | riga tra gruppi, soppressa col filtro, cursore la salta, scroll la conta |
| `TestCtrlX_*`, `TestConfirm_*`, `TestKill_*`, `TestRemoval_*` | `sesh:picker/confirm_test.go:85-540` | dialogo, tasti, drop della riga giusta (sorgente + nome [+ path]), errori mantengono la riga |
| `TestCachingLister_*` (18 test) | `sesh:lister/caching_lister_test.go:37-456` | cold/warm/stale, filtri post-cache, formattazione dopo la lettura |
| `TestPreviewerTestSuite` | `sesh:previewer/previewer_test.go:78-186` | ordine delle strategie e `RemoveIcon` (`" test-session"`, `"📁 JSXQL"`, `" ~/Code/JSXQL/"`) |
| `TestWatchPreview*` | `sesh:seshcli/preview_test.go:36-109` | ridisegno solo su cambiamento, ultimo frame mantenuto |

## 11. Inventario e portabilità su Zellij

Legenda: **diretta** = stessa logica in Rust; **adattata** = stessa funzione con API/dati Zellij;
**n/a** = non applicabile. API Zellij citate da `zellij-tile:src/shim.rs` e dalla skill. Permessi:
`ReadApplicationState` (sessioni, tab, cwd), `ChangeApplicationState` (switch/kill/rename), `RunCommands`
(`run_command`), `ReadPaneContents` (`get_pane_scrollback`), `FullHdAccess` (file fuori da `/host`,
`/data`, `/tmp`; `zellij:zellij-utils/src/data.rs:1086`, `skill:references/plugin-development.md:337-341`).

### 11.1 Configurazione

| Funzione | Portabilità | Come |
| --- | --- | --- |
| Ricerca `sesh.toml` in `$XDG_CONFIG_HOME`/`~/.config` | adattata | il plugin vede solo `/host`, `/data`, `/tmp` (`skill:SKILL.md:171-173`): servono `FullHdAccess` più `HOME` (da verificare se `std::env::var("HOME")` è popolata in WASI; in alternativa `run_command(["sh","-c","cat ~/.config/zesh/zesh.toml"])`), oppure il path passato nella configurazione KDL del plugin (`BTreeMap<String,String>` in `load`) |
| Flag `--config` | adattata | chiave di configurazione del plugin (`plugin location="..." { config "/path" }`) o argomento di `zellij pipe` |
| Parsing TOML, `strict_mode` | diretta | `serde` + `toml` (`deny_unknown_fields` condizionale è scomodo: due struct o un check manuale delle chiavi) |
| `import` | diretta | stessa semantica (relativi alla CWD: meglio relativi al file di config, decisione da registrare) |
| Default e validazioni (alias unici, delay, prefisso, regex) | diretta | |
| `[tui]` | diretta | solo le chiavi che il picker zesh implementa |
| `[icons]` | diretta | |
| `[frecency]` | diretta | i comandi girano con `run_command` (argv, senza shell: identico a sesh) |
| `[[name_substitution]]`, `dir_length`, `git_dir_length`, `git_namer_use_worktree_root` | diretta | regex crate `regex` (sintassi RE2-like come Go) |
| `tmux_command`, `terminal`, `[browser]`, `[[worktree]]` | n/a | niente tmux, niente macOS focus, worktree fuori perimetro (la sola parte "icona/`Worktree` in JSON" decade con esso) |

### 11.2 Sorgenti della lista

| Funzione | Portabilità | Come |
| --- | --- | --- |
| Sorgente `tmux` (sessioni live) | adattata | `Event::SessionUpdate(Vec<SessionInfo>, Vec<(String, Duration)>)` in push (`skill:references/plugin-api-events.md:474-500`) o `get_session_list()` (`zellij-tile:src/shim.rs:2030`). `SessionInfo` (`zellij:zellij-utils/src/data.rs:1846-1859`) dà `name`, `tabs`, `panes`, `connected_clients` (= `Attached`), `is_current_session`, `creation_time` (= `Created`); **manca** `session_path` e `last_attached`: il path va derivato con `get_pane_cwd(pane)` (`shim.rs:2093`) sul pane in cima a `pane_history`/focalizzato, oppure `CwdChanged`; l'ordine "ultimo attach" non esiste: usare `creation_time` o l'ordine ricevuto (da verificare) |
| Sessioni resurrectable (EXITED) | adattata (nuova sorgente) | seconda parte di `SessionUpdate`: `(nome, tempo dalla morte)`; `switch_session` le resuscita; `delete_dead_session` (`shim.rs:1591`) le elimina. Non ha equivalente in sesh: proporre sorgente `dead` con glifo proprio |
| `Attached`, `Windows` | adattata | `connected_clients > 0`, `tabs.len()` |
| Sorgente `config` | diretta | |
| Sorgente `zoxide` | adattata | `run_command(&["zoxide","query","--list","--score"], ctx)` (`shim.rs:829`) + `Event::RunCommandResult(exit, stdout, stderr, ctx)` (`plugin-api-events.md:504-536`): asincrono, quindi il picker si popola in due tempi (già previsto da sesh con "Loading sessions...") |
| Sorgente `tmuxinator` | adattata | layout KDL: `SessionInfo.available_layouts: Vec<LayoutInfo>` (`BuiltIn`, `File(name, meta)`, ...) o `Event::AvailableLayoutInfo`; directory `get_layout_dir()` (`shim.rs:178`); avvio con `switch_session_with_layout(name, LayoutInfo, cwd)` (`shim.rs:1545`) o `new_tabs_with_layout_info` (`shim.rs:939`) |
| Sorgente `tmux-pane` | adattata | `SessionInfo.panes` (`PaneManifest`) della sessione corrente: `PaneInfo.title`, `terminal_command`, cwd via `get_pane_cwd`; selezione con `switch_session_with_focus`/`focus_pane_with_id`. Nome `<tab>/<titolo>` con suffissi `.N` come sesh |
| `show_windows` (nomi finestre) | diretta | `TabInfo.name` già dentro `SessionInfo.tabs`: zero costo |
| `window_name_format` | n/a | niente formati tmux; al massimo un template `{name}`/`{index}` |
| `tmux list-sessions` parsing (`convert`) | n/a | dati già strutturati |

### 11.3 Elaborazione della lista

| Funzione | Portabilità | Come |
| --- | --- | --- |
| `sort_order` piatto e gruppi fusi con score | diretta | stesso algoritmo (`groupSources`, `groupOrder`); sort stabile `sort_by` |
| Blacklist regex | diretta | crate `regex`, `is_match` non ancorato |
| `hide-attached` | adattata | `is_current_session` (o `connected_clients > 0`: sesh toglie solo la sessione del client corrente) |
| Dedup a livelli | diretta | stesse regole; per `dead` decidere il livello (proposta: come `config`, dedotta contro live per nome) |
| `--json`, `--format`, `--icons` testuali | adattata o esclusa | non c'è stdout: possibile via `zellij pipe` (`cli_pipe_output`) come estensione |
| Chiavi `src:nome` | diretta | |
| `CachingLister` | n/a | il plugin è residente e riceve `SessionUpdate` in push; per zoxide una cache in memoria con TTL; `/data` è cancellata all'unload e `~/.cache` richiede `FullHdAccess`, quindi niente cache su disco nell'MVP |

### 11.4 Nomi

| Funzione | Portabilità | Come |
| --- | --- | --- |
| `convertToValidName` | adattata | aggiungere `/` → `_` (o altro separatore) e il limite di lunghezza (§5.5); `.` e `:` sono leciti in Zellij ma vanno mantenuti mappati per compatibilità con i nomi di sesh (decisione) |
| `dirName`, `name_substitution` | diretta | puro string processing |
| `gitName`/`gitRootName` | adattata | `git worktree list --porcelain` / `rev-parse --show-toplevel` via `run_command` asincrono (o `run_command_with_env_variables_and_cwd`, `shim.rs:843`): il nome di una directory si calcola quando serve (alla connessione), non per ogni riga; `EvalSymlinks` → `run_command(["realpath", path])` o `std::fs::canonicalize` con `FullHdAccess` |
| `SanitizeTitle` | n/a nel perimetro | arricchimento con titolo issue (altro agente) |

### 11.5 Picker

| Funzione | Portabilità | Come |
| --- | --- | --- |
| Loop eventi bubbletea, alt screen | adattata | `update(Event)` + `render(rows, cols)` del plugin; pane floating; il tick (`tea.Tick`) diventa `set_timeout` + `Event::Timer` |
| textinput | adattata | buffer manuale (inserimento, backspace, `ctrl+w`, home/end) |
| Tasti (§6.3) | diretta | `Event::Key(KeyWithModifier)`; `esc` deve chiudere il pane (`close_self`/`hide_self`) |
| Fuzzy + ranking | adattata | `SkimMatcherV2::fuzzy_indices` (D5); portare i test di ordinamento come requisiti; il cap della penalità è specifico di sahilm/fuzzy |
| separator_aware | diretta | |
| Alias (chip, modo `/`, auto-connect con delay) | diretta | timer via `set_timeout` con numero di sequenza |
| Index mode `#` | diretta | |
| Icone (colonna, larghezza, override) | diretta | larghezza con `unicode-width` (D5); colori ANSI 16 come in sesh |
| Evidenziazione match, separatore di gruppo, elisione finestre | diretta | rendering ANSI manuale (`skill:references/plugin-ui.md:31`) |
| Preview nel picker | adattata | live: `get_pane_scrollback(PaneId, false)` (`shim.rs:1890`, permesso `ReadPaneContents`) sul pane focalizzato della sessione (se funzioni su pane di **altre** sessioni è da verificare; in alternativa `run_command(["zellij","-s",name,"action","dump-screen",...])`); directory/config: `run_command(["sh","-c",cmd])` con `{}` quotato; debounce con `set_timeout`; risultati con seq nel `context` |
| `ctrl+x` rimozione/kill | adattata | zoxide: `run_command(remove_command)`; live: `kill_sessions(&[name])` (`shim.rs:1683`, bloccante, `Result`); dead: `delete_dead_session` |
| Selezione → connect | adattata | `switch_session_with_cwd(Some(name), Some(path))` (`shim.rs:1558`) o `switch_session_with_layout`; dettagli nell'altro report |
| `--query`, `--prompt`, `--placeholder` per invocazione | adattata | argomenti di `zellij pipe`/configurazione del plugin |
| Worktree picker | n/a | fuori perimetro |

### 11.6 Preview, cache, varie

| Funzione | Portabilità | Come |
| --- | --- | --- |
| `sesh preview` CLI, `--watch` | n/a / adattata | dentro il plugin il "watch" è un timer che richiama `get_pane_scrollback` |
| Strategie del previewer (§7.1) | adattata | stesso ordine; "sessione live" via API, "directory" via `ls`/`eza` con `run_command` |
| `ls` (`default_session.preview_command`) | diretta | |
| `home.ExpandPath/ShortenHome` | diretta | correggere il quirk del prefisso (`/home/user2`) |
| `dir.Dir` | adattata | `std::fs::metadata` richiede `FullHdAccess` per path fuori da `/host`; oppure `run_command(["test","-d",path])` |
| `shell.ShellCmd` quoting | diretta | stessa funzione `'...'` con `'\''` |
| `replacer` Aho-Corasick | n/a | `str::replace` basta |
| `cache` gob / Namespace JSON | n/a | vedi 11.3 |
| `sesh cache refresh`, hook tmux | n/a | `SessionUpdate` è già un push |

## Proposta di perimetro per zesh

### MVP

| Funzione | Motivazione |
| --- | --- |
| Lettura `zesh.toml` (sottoinsieme: `[[session]]` con name/path/alias/icon/startup, `[default_session]`, `blacklist`, `sort_order` piatto, `dir_length`, `[tui]` show_icons/show_windows/prompt/placeholder, `[icons]`, `[frecency]`) | è il contratto con l'utente di sesh; le chiavi restanti sono additive |
| Sorgenti: sessioni live (`SessionUpdate`), resurrectable, `config`, `zoxide` | riproduce il flusso base "tmux + config + zoxide" di sesh; le dead sessions sono gratis e utili |
| Chiavi `src:nome`, ordine di default `live, dead?, config, zoxide`, blacklist regex, hide-attached, dedup a livelli | logica pura, già coperta da test facilmente portabili |
| Nomi: `dirName` + `convertToValidName` con mapping di `/` | basta per zoxide e config; il naming git richiede comandi asincroni |
| Picker: input, fuzzy (`SkimMatcherV2`), cursore, tasti base, icone, nomi delle tab, selezione → `switch_session_with_cwd` | nucleo dell'esperienza d'uso |
| Preview spento di default | il picker funziona senza; vedi estensioni |

### Estensioni

| Funzione | Motivazione |
| --- | --- |
| Naming git (`gitName`, `git_dir_length`, `git_namer_use_worktree_root`) e `name_substitution` | utile ma richiede `run_command` asincrono e la risoluzione dei symlink |
| `sort_order` con gruppi fusi per score e `group_separator` | pochi utenti; dipende dallo score zoxide già disponibile |
| Alias: chip, `/` mode, auto-connect con delay, `alias_filter_prefix` | funzione completa e ben specificata, ma non essenziale al primo avvio |
| Index mode `#` | piccola, dopo il picker base |
| Preview pane (live via `get_pane_scrollback`, directory via `run_command`, `preview_command`, `preview_width/min_width/border`, `ctrl+o`) | richiede permessi extra e verifica sui pane di altre sessioni |
| `ctrl+x` (kill live, delete dead, `remove_command` zoxide) con dialogo | distruttiva: dopo che la lista è stabile |
| Layout KDL come sorgente (`tmuxinator`) e `[[wildcard]]` (icone, preview) | analogia naturale ma semantica diversa (un layout non ha un path) |
| `separator_aware`, `strict_mode`, `import`, `window_name_format` ridotto | rifiniture di config |
| Lista testuale/JSON via `zellij pipe` (`--format`, `--icons`) | serve solo a integrazioni esterne (fzf): non è il caso d'uso del plugin |
| Sorgente `tmux-pane` (pane della sessione corrente) | nicchia; Zellij ha già il proprio navigatore di pane |

### Escluse

| Funzione | Motivazione |
| --- | --- |
| `CachingLister`, `sesh cache refresh`, gob/XDG cache | il plugin è residente e riceve gli aggiornamenti in push; `/data` non è persistente |
| `sesh preview --watch` come comando | sostituito dal timer interno del plugin |
| `tmux_command`, `terminal`, `[browser]`, worktree (picker, icone, `Worktree` in JSON, cache issue GitHub) | legati a tmux/macOS/GitHub; fuori dal perimetro del port |
| `convert`, parsing dell'output tmux, `replacer` Aho-Corasick | non esiste output tmux da convertire; sostituzioni banali |
| `SanitizeTitle`/arricchimento nomi con issue | parte del flusso worktree |
| Ordine "ultimo attach" delle sessioni live | Zellij non espone `last_attached`; si usa `creation_time` o l'ordine ricevuto |

Fonti principali: `sesh:lister/*.go`, `sesh:configurator/configurator.go`, `sesh:model/config.go`,
`sesh:picker/{picker,tui,confirm}.go`, `sesh:previewer/*.go`, `sesh:cache/*.go`, `sesh:namer/*.go`,
`sesh:icon/*.go`, `sesh:sesh.schema.json`, `sesh:README.md` (righe 342-470, 665-1280, 1470-1478),
`zellij-tile:src/shim.rs`, `zellij:zellij-utils/src/{data.rs,sessions.rs,cli.rs}`,
`skill:references/{plugin-api-commands,plugin-api-events,plugin-api-types,plugin-development,sessions}.md`.
