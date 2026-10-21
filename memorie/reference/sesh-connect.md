# sesh: connessione e sessioni — riferimento per il port su Zellij (zesh)

Fonti analizzate:

- sesh v2.33.0-6-g6ba3b30 (clone in `upstream/sesh`; i path `pkg/file.go:riga` sono relativi a quella cartella).
- Zellij v0.45.1: sorgente in `scratchpad/src/zellij` (path `crate/src/file.rs:riga` relativi a quella cartella) e documentazione estratta in `.claude/skills/zellij/references/` (path `references/file.md:riga`).

Convenzioni: i fatti senza marcatura sono verificati nel codice; le ipotesi sono marcate "(da verificare)". Comandi, identificatori e nomi di flag restano in inglese.

## Contenuti

1. [Mappa dei pacchetti e wiring delle dipendenze](#1-mappa-dei-pacchetti-e-wiring-delle-dipendenze)
2. [Comandi e sottocomandi della CLI](#2-comandi-e-sottocomandi-della-cli)
3. [Modello dati rilevante](#3-modello-dati-rilevante)
4. [Algoritmo di `sesh connect`](#4-algoritmo-di-sesh-connect)
5. [Creazione di una nuova sessione e finestre multiple](#5-creazione-di-una-nuova-sessione-e-finestre-multiple)
6. [Logica dello startup command](#6-logica-dello-startup-command)
7. [`sesh last`](#7-sesh-last)
8. [Altri comandi: clone, mkdir, root, rename, window, worktree, browser, focuser](#8-altri-comandi)
9. [Tabella dei comandi tmux invocati](#9-tabella-dei-comandi-tmux-invocati)
10. [Tabella degli altri comandi esterni](#10-tabella-degli-altri-comandi-esterni)
11. [Astrazione del multiplexer e multiplexer custom (psmux)](#11-astrazione-del-multiplexer-e-multiplexer-custom-psmux)
12. [Test significativi da portare](#12-test-significativi-da-portare)
13. [Portabilità su Zellij, funzione per funzione](#13-portabilità-su-zellij-funzione-per-funzione)
14. [Bug e stranezze upstream da conoscere](#14-bug-e-stranezze-upstream-da-conoscere)
15. [Proposta di perimetro per zesh](#proposta-di-perimetro-per-zesh)

---

## 1. Mappa dei pacchetti e wiring delle dipendenze

| Pacchetto | Ruolo | Dipende da |
| --- | --- | --- |
| `seshcli` | comandi cobra; `NewRootCommand` (`seshcli/root_command.go:7-36`); `buildDeps` carica la config a ogni comando (`seshcli/deps.go:183-195`) | tutti |
| `connector` | risoluzione del nome e connessione (`connector/connector.go:16-32`) | lister, namer, startup, tmux, zoxide, tmuxinator, dir, home, focuser |
| `startup` | finestre configurate + startup command dopo `new-session` (`startup/startup.go:13-29`) | lister, tmux, home, replacer |
| `tmux` | unico punto che invoca il binario tmux (`tmux/tmux.go:24-61`) | shell, oswrap |
| `lister` | `Find*`/`GetLast*`/`GetAttached*` usati dal connector (`lister/lister.go:16-28`) | tmux, zoxide, tmuxinator, home |
| `namer` | nome di sessione da un path (`namer/namer.go:12-17`) | pathwrap, git, home |
| `dir`, `home`, `pathwrap`, `oswrap`, `execwrap`, `runtimewrap`, `shell` | wrapper sottili per il mocking (`dir/dir.go:11-14`, `home/home.go:9-12`, `shell/shell.go:14-36`) | — |
| `tmuxinator`, `cloner`, `mkdirer`, `git`, `github`, `worktree`, `browser`, `focuser`, `zoxide`, `replacer`, `icon` | funzioni di contorno descritte nelle sezioni 8-10 | shell, connector |

Costruzione: `NewBaseDeps` (`seshcli/deps.go:81-113`) crea i wrapper senza config; `BuildAll` (`seshcli/deps.go:116-180`) legge la config e costruisce `tmux.NewTmux(os, shell, config.TmuxCommand)` (`:128`), `startup` (`:146`), `namer` (`:147`), `connector` (`:148`), `cloner` (`:150`), `worktree` (`:152`), `mkdirer` (`:161`).

Config: `--config/-C` oppure `$XDG_CONFIG_HOME/sesh/sesh.toml` con fallback `~/.config/sesh/sesh.toml` (`configurator/configurator.go:52-54, 226-239, 267-276`). Un file mancante produce una config vuota (`:239-245`).

Logging: `main.go:27-82` scrive JSON in `$TMPDIR/.seshtmp/YYYY-MM-DD.log` (fallback home); livello da `$ENV` (`debug|info|error`, default warn solo su file).

---

## 2. Comandi e sottocomandi della CLI

Root `sesh` (`seshcli/root_command.go:10-18`): `TraverseChildren: true`, flag persistente `-C, --config <path>`. Sottocomandi registrati (`:20-33`): cache, list, last, connect, clone, mkdir, root, rename, preview, picker, window, worktree; cobra aggiunge `help` e `completion` (`man/sesh.1`).

| Comando | Alias | Argomenti | Flag | Comportamento | Sorgente |
| --- | --- | --- | --- | --- | --- |
| `connect` | `cn` | `MinimumNArgs(1)`; gli argomenti vengono uniti con uno spazio | `-s/--switch`, `-c/--command <cmd>`, `-T/--tmuxinator` (morto, vedi §14), `-r/--root` | risolve il nome e connette (§4); poi refresh della cache se `cache = true` | `seshcli/connect.go:13-66` |
| `last` | `L` | nessuno | nessuno | switch/attach alla seconda sessione per `last_attached` (§7) | `seshcli/last.go:10-32` |
| `clone` | `cl` | `<repo> [-- <extra git flags>]`, `MinimumNArgs(1)` | `-c/--cmdDir <dir>`, `-d/--dir <name>` | `git clone` poi `connect` sul path clonato (§8.1) | `seshcli/clone.go:11-50` |
| `mkdir` | `md` | `<path>`, `ExactArgs(1)` | `-s/--switch`, `-c/--command` | `MkdirAll` poi `connect` (§8.2) | `seshcli/mkdir.go:12-52` |
| `root` | `r` | nessuno | nessuno | stampa il nome root della sessione attaccata (§8.3) | `seshcli/root.go:9-32` |
| `rename` | — | `[name]`, `MaximumNArgs(1)` | `--enrich` | senza `--enrich` è un no-op (`:25-27`); con `--enrich` rinomina con il titolo della issue GitHub (§8.4) | `seshcli/rename.go:10-33` |
| `window` | `w` | nessuno: senza argomenti stampa l'help, con argomenti posizionali errore che suggerisce `sesh window connect <name>` (`:40-51`) | nessuno | gruppo di sottocomandi | `seshcli/window.go:34-58` |
| `window list` | `l`, `ls` | `NoArgs` | `-t/--target <session>`, `--session` (deprecato, alias di target), `-j/--json` | elenca le finestre; senza target richiede `$TMUX` (`:164-181`) | `seshcli/window.go:60-75, 103-131` |
| `window connect` | `cn`, `c` | `[name\|directory]`, argomenti uniti con spazio | `-t/--target`, `--session` (deprecato), `-c/--command`, `-p/--path`, `-b/--background`, `-s/--switch`, `--new` | seleziona o crea una finestra, stampa `session:index` (§8.5) | `seshcli/window.go:77-101, 133-159` |
| `worktree` | `wt` | — | — | gruppo | `seshcli/worktree.go:14-25` |
| `worktree connect` | `c` | `[number]`, `MaximumNArgs(1)`; intero obbligatorio salvo `--browser` | `-r/--repo org/repo`, `-p/--pr`, `-s/--switch`, `-b/--browser` | crea/riusa il worktree della issue/PR e connette (§8.6) | `seshcli/worktree.go:243-294` |
| `worktree list` | `l`, `ls` | `NoArgs` | `--path`, `-r/--repo`, `-j/--json`, `--refresh` | elenca i worktree numerici con titolo issue | `seshcli/worktree.go:178-231` |
| `worktree picker` | `pick`, `pk`, `p` | `NoArgs` | `--path`, `-r/--repo`, `--refresh`, `-s/--switch`, `-i/--icons`, `-p/--prompt`, `--placeholder`, `-q/--query` | picker TUI; alla scelta chiama `Worktree.Connect` (`:145-176`) | `seshcli/worktree.go:70-140` |
| `worktree browse` | `b` | `NoArgs` | `-p/--pr`, `--print` | apre nel browser la issue/PR del worktree della sessione a fuoco (§8.7) | `seshcli/worktree.go:27-68` |
| `list` | `l` | (altro agente) | `-c -j -t -z -H -i -n -T -d -p -b --format --icons-exclude --no-cache` | elenco sessioni | `seshcli/list.go:15-17, 90-103` |
| `picker` | `pick`, `pk` | (altro agente) | `-c -t -z -H -i -T -d -s -p --placeholder -q --no-alias-auto --preview --no-preview --no-cache` | picker TUI | `seshcli/picker.go:13-15, 107-121` |
| `preview` | `p` | (altro agente) | `-w/--watch` | anteprima | `seshcli/preview.go:64-66, 101` |
| `cache` / `cache refresh` | — | (altro agente) | — | gestione cache | `seshcli/cache.go:13-23` |

Note trasversali:

- Il valore di ritorno di `Connector.Connect` (una stringa descrittiva) viene ignorato dalla CLI (`seshcli/connect.go:47`).
- `connect` e `mkdir`, dopo la connessione, lanciano `CachingLister.RefreshCache` e attendono (`seshcli/connect.go:51-55`, `seshcli/mkdir.go:39-43`).
- `-s` su `window connect` significa `--switch` come in `connect`; il vecchio `-s <session>` è stato sostituito da `-t/--target` (`seshcli/window.go:14-32`, README.md:518-519).

---

## 3. Modello dati rilevante

| Tipo | Campi usati dal flusso di connessione | Sorgente |
| --- | --- | --- |
| `ConnectOpts` | `Command string`, `Switch bool`, `Tmuxinator bool` (mai letto dal connector) | `model/connect_opts.go:5-9` |
| `Connection` | `Session SeshSession`, `AddToZoxide bool`, `Switch bool` (mai impostato), `Found bool`, `New bool` | `model/connection.go:4-10` |
| `SeshSession` | `Src` (`tmux`, `config`, `config_wildcard`, `dir`, `zoxide`, `tmuxinator`, `tmux-pane`), `Name`, `Path`, `StartupCommand`, `DisableStartupCommand`, `Tmuxinator`, `WindowNames []string`, `Attached int`, `LastAttached *time.Time` | `model/sesh_session.go:16-48` |
| `WindowConnectOpts` | `Name`, `New`, `Session`, `Path`, `Command`, `Background`, `Switch` | `model/connect_opts.go:46-56` |
| `TmuxWindowOpts` | `Name`, `StartDir`, `TargetSession`, `Command` (diventa il processo del pane), `Background` (`-d`) | `model/tmux_opts.go:4-13` |
| `TmuxSession` | i 21 campi di `list-sessions`; usati: `Name`, `Path`, `Attached`, `LastAttached`, `ID` | `model/tmux_session.go:5-24` |
| `TmuxClient` | `Name`, `TTY`, `SessionID` (es. `$3`), `Activity` (unix s) | `model/tmux_client.go:7-12` |
| `Config` | `DefaultSessionConfig.StartupCommand`, `SessionConfigs[]` (`name`, `path`, `startup_command`, `disable_startup_command`, `alias`, `tmuxinator`, `windows`), `WindowConfigs[]` (`name`, `startup_script`, `path`), `WildcardConfigs[]` (`pattern`, `startup_command`, `disable_startup_command`, `windows`), `WorktreeConfigs[]`, `Blacklist []string`, `TmuxCommand`, `Terminal`, `Browser`, `Frecency`, `DirLength`, `GitDirLength`, `GitNamerUseWorktreeRoot`, `NameSubstitutions` | `model/config.go:46-68, 134-168, 211-243` |
| `SessionNameSeparator` | `" — "` (spazio, em dash U+2014, spazio): separa nome base e suffisso "arricchito" | `model/session_name.go:6` |

Default applicati alla config: `dir_length` e `git_dir_length` minimo 1 (`configurator/configurator.go:119-125`). Validazioni: alias duplicati (case-insensitive) rifiutati (`:161-172`); `startup_command` e `disable_startup_command` insieme in una `[[session]]` sono un errore a runtime del lister (`lister/config.go:25-27`).

---

## 4. Algoritmo di `sesh connect`

### 4.1 Normalizzazione dell'input (livello CLI)

`seshcli/connect.go:19-47`:

1. `name = strings.Join(args, " ")` (`:23`); se vuoto ritorna `nil` senza errore (`:24-26`).
2. Se `--root`: `Dir.RootDir(name)` sul nome grezzo (`:38-43`), quindi prima della rimozione dell'icona. `RootDir` (`dir/dir.go:43-78`): prova `git -C <name> rev-parse --git-common-dir`; se il risultato termina con `/.bare`, root = `<topLevel>/<prima directory del path relativo>` (`:55-69`, convenzione "bare + worktree", README.md:663); altrimenti `git -C <name> rev-parse --show-toplevel` (`:71-78`). Se trovato, `name = rootDir`.
3. `trimmedName = Icon.RemoveIcon(name)` (`:46`): toglie un prefisso `"<glifo> "` per uno qualsiasi dei glifi di sorgente configurati (`icon/icon.go:91-98`; default `icon/icon.go:36-42`). Serve perché `sesh list --icons | fzf` restituisce la riga con l'icona.
4. `Connector.Connect(trimmedName, ConnectOpts{Switch, Command, Tmuxinator})`.

Non c'è trim di spazi: un nome con spazi finali resta tale. Le normalizzazioni di path (`~`, `$VAR`, relativi) avvengono dentro le singole strategie (§4.3).

### 4.2 Catena di strategie (ordine esatto)

`connector/connect.go:13-21` definisce l'ordine; `Resolve` (`:26-38`) applica prima l'alias e poi la prima strategia che ritorna `Found`:

```
Resolve(name):
    name = resolveAlias(name)                         # connector/alias.go:9-19
    for strategy in [tmuxPane, tmux, tmuxinator, config, configWildcard, dir, zoxide]:
        conn, err = strategy(name)
        if err: return error "failed to establish connection: <err>"   # un errore interrompe la catena
        if conn.Found: return conn
    return Connection{Found: false}
```

`resolveAlias`: confronto `strings.EqualFold` esatto tra `name` e `[[session]].alias`; ritorna `session.name` (quindi un alias passa per la catena completa con il nome reale, non con il path). Nome vuoto resta vuoto.

`Connect` (`connector/connect.go:41-66`):

```
Connect(name, opts):
    conn = Resolve(name)
    if !conn.Found: error "no connection found for '<name>'"
    if conn.AddToZoxide: zoxide.Add(conn.Session.Path)         # errore ignorato
    dispatch su conn.Session.Src:
        "tmux-pane"                                   -> connectToTmuxPane
        "tmuxinator"                                  -> connectToTmuxinator
        "tmux" | "config" | "config_wildcard" | "dir" | "zoxide" -> connectToTmux
```

### 4.3 Dettaglio delle strategie

| # | Strategia | Condizione di match | Risultato (`Found`, `New`, `AddToZoxide`, `Src`) | Sorgente |
| --- | --- | --- | --- | --- |
| 1 | `tmuxPaneStrategy` | solo se `$TMUX` è impostato e il nome contiene `/` senza iniziare con `/` (`isTmuxPaneFormat`, `connector/pane.go:10-12`); confronta il nome con i pane della sessione corrente, nominati `<window_name>/<titolo o comando>` con suffisso `.0`, `.1` per i duplicati (`lister/pane.go:14-66`) | `true, false, false, "tmux-pane"` | `connector/pane.go:14-37` |
| 2 | `tmuxStrategy` | `FindTmuxSession(name)`: nome esattamente uguale a una sessione di `tmux list-sessions` (`lister/tmux.go:105-116`) | `true, false, true, "tmux"` | `connector/tmux.go:10-21` |
| 3 | `tmuxinatorStrategy` | `FindTmuxinatorConfig(name)`: nome presente in `tmuxinator list -n` (`lister/tmuxinator.go:37-45`; parsing `tmuxinator/list.go:18-32` scarta la prima riga e l'ultima vuota) | `true, true, false, "tmuxinator"` (Path vuoto) | `connector/tmuxinator.go:9-21` |
| 4 | `configStrategy` | `FindConfigSession(name)`: nome uguale a `[[session]].name` (`lister/config.go:50-58`); il path viene espanso (`~`, `$VAR`) in `listConfig` (`:20-23`) | `true, true, true, "config"` — sempre `New`: l'esistenza è già stata esclusa dalla strategia 2 perché il nome coincide | `connector/config.go:7-19` |
| 5 | `configWildcardStrategy` | `home.ExpandPath(name)` → `dir.Dir(path)` deve essere una directory esistente (`filepath.Abs` + `Stat`, `dir/dir.go:26-41`) → `FindConfigWildcard(absPath)` (`lister/config_wildcard.go:44-77`: pattern espansi una volta; `/**` finale = prefisso con almeno un livello in più; altrimenti `path.Match`; vince il primo in ordine di config) → `namer.Name(absPath)` → se `FindTmuxSessionByBase(nome)` trova una sessione viva, la riusa | riuso: `true, false, true, "tmux"`; nuova: `true, true, true, "config_wildcard"` con `WindowNames = wc.windows`, `DisableStartupCommand = wc.disable_startup_command` | `connector/config_wildcard.go:7-52` |
| 6 | `dirStrategy` | come 5 senza wildcard: `ExpandPath` → `Dir` → `namer.Name` → `FindTmuxSessionByBase` | riuso: `true, false, true, "tmux"`; nuova: `true, true, true, "dir"` | `connector/dir.go:7-40` |
| 7 | `zoxideStrategy` | `FindZoxideSession(name)` = `zoxide query <name>` (`lister/zoxide.go:37-48`, `zoxide/query.go:5-19`; exit code ≠ 0 → non trovato); poi `namer.Name(path)` e `FindTmuxSessionByBase` | riuso: `true, false, true, "tmux"`; nuova: `true, true, true, "zoxide"` con `Name = nome calcolato`, `Path = risultato di zoxide` | `connector/zoxide.go:5-29` |

`FindTmuxSessionByBase(base)` (`lister/tmux.go:123-139`): prima il match esatto, poi la prima sessione il cui nome inizia con `base + " — "`. Serve a riconnettersi a una sessione rinominata con il titolo della issue (§8.4). Un prefisso senza separatore (`sesh` vs `sesh-ui`) non fa match (`lister/find_by_base_test.go:43-47`).

Espansione path (`home/home.go:35-45`): prima `os.ExpandEnv` (`$VAR`, `${VAR}`), poi un `~` iniziale sostituito con la home (un `~` nel mezzo non viene toccato). I path relativi sono risolti con `filepath.Abs` rispetto alla cwd di sesh (`dir/dir.go:27`).

Namer (`namer/namer.go:35-60`), usato da 5-7 per nominare una directory:

```
Name(path):
    path = EvalSymlinks(path)                      # errore se il path non esiste
    for strategy in [nameSubstitution, gitName, dirName]:
        name = strategy(path)
        if convertToValidName(name) != "": return it
```

- `nameSubstitution` (`namer/substitute.go:39-53`): regole `[[name_substitution]]` applicate al path con home abbreviata in `~`; vale solo se una regola cambia il path.
- `gitName` (`namer/git.go:90-102`): `git -C <path> worktree list --porcelain` → path del main worktree (primo blocco; per un repo bare toglie `/.bare` o `/.git`, `:12-42`) → `basename(root)` (o le ultime `git_dir_length` componenti, `:80-85`) + path relativo alla root. Esempio: `~/c/sesh/v2` dentro un bare repo `~/c/sesh` → `sesh/v2`. Con `git_namer_use_worktree_root = true` l'ancora è `git rev-parse --show-toplevel` (`:64-76`).
- `dirName` (`namer/dir.go:53-55`): ultime `dir_length` componenti del path (default 1 = basename).
- `convertToValidName` (`namer/convert.go:5-10`): `.` → `_`, `:` → `_`, sequenze di spazi → `_`.

### 4.4 Fase di connessione

`connectToTmux` (`connector/tmux.go:23-39`):

```
connectToTmux(conn, opts):
    if conn.New:
        tmux new-session -d -s <name> -c <path>          # errore -> "failed to create tmux session"
        if opts.Command != "":
            tmux send-keys -t "<name>:" <opts.Command> Enter   # nessuna finestra configurata, nessuno startup command
        else:
            startup.Exec(conn.Session)                   # §5 e §6; errore ignorato
    return focusSession(name, opts.Switch)
```

`focusSession` (`connector/session.go:60-68`):

```
focusSession(name, doSwitch):
    if doSwitch && !IsAttached():  return connectDetached(name)    # caso GUI launcher
    return tmux.SwitchOrAttach(name, ConnectOpts{Switch: doSwitch})
```

`connectToTmuxinator` (`connector/tmuxinator.go:23-28`): `tmuxinator start --no-attach --name <name> <name>` (`tmuxinator/tmuxinator.go:21-23`) e poi `SwitchOrAttach`; niente `new-session` né startup.

`connectToTmuxPane` (`connector/pane.go:39-66`): ritrova il pane per chiave `tmux-pane:<window_name>/<pane_id>` e chiama `SelectPane(windowIndex, paneIndex)` (`tmux/pane.go:52-66`: `display-message -p '#{session_name}'`, `select-window -t <s>:<w>`, `select-pane -t <s>:<w>.<p>`).

### 4.5 switch-client vs attach-session

`SwitchOrAttach` (`tmux/switch_or_attach.go:9-23`):

```
SwitchOrAttach(name, opts):
    if opts.Switch || IsAttached():          # IsAttached = len($TMUX) > 0, tmux/tmux.go:88-90
        switchClient(name)                   # messaggio "switching to tmux session: <name>"
    else:
        tmux attach-session -t "<name>:"     # stdin/stdout/stderr ereditati (shell.go:111-124); "attaching to tmux session: <name>"
```

`switchClient` (`tmux/client.go:156-161`): se `ResolveClient()` restituisce un client, `switch-client -c <client> -t <name>:`, altrimenti `switch-client -t <name>:` (tmux sceglie il client).

`ResolveClient` (`tmux/client.go:82-124`), in ordine:

1. `$SESH_CLIENT` impostato → quel client (uso previsto: `bind-key s run-shell 'SESH_CLIENT=#{client_name} sesh connect foo'`, `:12-17`).
2. `$TMUX_PANE` e `$TMUX` entrambi impostati → `""`: tmux risolve il client dal pane chiamante (`:97-100`). Un popup tmux non ha `$TMUX_PANE`, un GUI launcher può ereditarne uno stale senza `$TMUX`.
3. `tmux list-clients -F '#{client_name}::#{client_tty}::#{session_id}::#{client_activity}'` (`:29-39`). Errore → `""` (log error); nessun client → `""`; righe presenti ma non parsabili → errore (`:65-67`).
4. ID di sessione da `$TMUX` (`socket,pid,N` → `$N`, `:166-172`): il client più recente (`client_activity`) attaccato a quella sessione (`:174-190`); altrimenti il più recente in assoluto.

`connectDetached` (`connector/tmux.go:41-77`), solo con `--switch` fuori da tmux:

```
connectDetached(name):
    clients, err = ListClients();  if err: error "couldn't reach tmux to switch to '<name>'"
    if len(clients) == 0:
        focuser.Activate(config.terminal); return "connected to tmux session: <name>"   # nessuno switch
    client = ResolveClient()
    err = client != "" ? switch-client -c <client> -t <name>: : switch-client -t <name>:
    focuser.Activate(config.terminal)                       # sempre, anche su errore
    if err: error "failed to switch to tmux session '<name>'"
    return "switching to tmux session: <name>"
```

`focuser.Activate` (`focuser/focuser.go:27-36`): solo su macOS e con `terminal` configurato: `osascript -e 'tell application "<app>" to activate'`.

Dettagli di targeting tmux: `sessionTarget` aggiunge `:` al nome se non ne contiene già uno, così un nome con `.` non è letto come `window.pane` (`tmux/tmux.go:13-18`); `escapeFormat` raddoppia `#` in nomi e path passati a `new-session`, `new-window`, `rename-session` (`tmux/tmux.go:20-22`) per evitare l'espansione di `#(...)`.

### 4.6 Pseudo-codice completo di `sesh connect`

```
# seshcli/connect.go:19-57
name = join(args, " ");  if name == "": exit 0
if --root and RootDir(name) found: name = rootDir            # dir/dir.go:43-78
name = RemoveIcon(name)                                      # icon/icon.go:91-98

# connector/connect.go:41-66 + connect.go:26-38
name = resolveAlias(name)                                    # alias.go:9-19
conn = first Found of [tmuxPane, tmux, tmuxinator, config, configWildcard, dir, zoxide]
if none: error "no connection found for '<name>'"
if conn.AddToZoxide: run `zoxide add <conn.Session.Path>`    # zoxide/add.go:3-12

match conn.Session.Src:
  "tmux-pane":  select-window + select-pane nella sessione corrente        # pane.go:39-66
  "tmuxinator": `tmuxinator start --no-attach --name N N`; SwitchOrAttach  # tmuxinator.go:23-28
  _:            # connector/tmux.go:23-39
      if conn.New:
          `tmux new-session -d -s N -c PATH`
          if --command: `tmux send-keys -t N: CMD Enter`
          else: startup.Exec(session)                                      # §5, §6
      if --switch and $TMUX unset: connectDetached(N)                      # tmux.go:41-77
      elif --switch or $TMUX set:  `tmux switch-client [-c CLIENT] -t N:`  # client.go:156-161
      else:                        `tmux attach-session -t N:`

# seshcli/connect.go:51-55
if cache enabled: RefreshCache(); Wait()
```

---

## 5. Creazione di una nuova sessione e finestre multiple

Comando esatto di creazione: `tmux new-session -d -s <name> -c <path>` (`tmux/tmux.go:76-78`), con `#` raddoppiati. La cwd è `Session.Path`: path espanso della `[[session]]` (`lister/config.go:20`), path assoluto della directory (`dir/dir.go:27`), risultato di `zoxide query`, o target del worktree. Per `tmuxinator` il path è vuoto e la sessione la crea tmuxinator.

Lo startup command NON è argomento di `new-session`: viene digitato con `send-keys ... Enter` nella shell della finestra attiva (`tmux/tmux.go:72-74`).

`startup.Exec` (`startup/startup.go:31-94`), chiamato solo per sessioni nuove e senza `--command`:

```
Exec(session):
    windows = {}                                              # :38-55
    for w in config.WindowConfigs:
        path = w.path != "" ? ExpandPath(w.path) : ""
        windows[ConfigKey(w.name)] = {Name: w.name, Path: path, StartupScript: w.startup_script}

    for wname in session.WindowNames:                         # :57-81 (session.windows o wildcard.windows)
        cfg = windows[wname]  or error "window <wname> is not defined in config"   # interrompe tutto, startup command incluso
        if cfg.Path == "": cfg.Path = ExpandPath(session.Path)                    # README.md:1226
        `tmux new-window -P -F '#{session_name}:#{window_index}' -n <cfg.Name> -c <cfg.Path> -t <session>:`   # tmux/new_win.go:15-34
        `tmux send-keys -t <session>: <cfg.StartupScript> Enter`                  # sempre, anche con script vuoto (= un Enter)
    `tmux next-window -t <session>:`                          # :82, errore ignorato

    for strategy in [configStrategy, configWildcardStartupStrategy, defaultConfigStrategy]:   # :32-36, 84-91
        cmd = strategy(session);  if err: error "failed to determine startup command"
        if cmd != "": `tmux send-keys -t <session>: <cmd> Enter`; return "executing startup command: <cmd>"
    return ""                                                 # nessun comando
```

Selezione della finestra iniziale: `new-window` senza `-d` rende attiva ogni finestra appena creata, quindi lo script di finestra finisce nella finestra giusta perché il target `<session>:` indica la finestra attiva. Dopo l'ultima finestra, `next-window` fa il wrap alla prima finestra (quella creata da `new-session`), che diventa la finestra attiva: lo startup command viene quindi digitato nella finestra iniziale, e l'utente atterra lì. Senza finestre configurate `next-window` è un no-op (errore ignorato).

Un path di finestra relativo in `[[window]].path` non viene reso assoluto (solo `ExpandPath`); tmux lo interpreterebbe rispetto alla propria cwd (da verificare).

Il test `startup/startup_test.go:14-51` fissa la sequenza esatta: `NewWindowInSession{Name:"myapp-logs", StartDir:"/repo/myapp", TargetSession:"myapp"}` → `SendKeys("myapp:", "echo ready")` → `NextWindowInSession("myapp")` → `SendKeys("myapp:", "nvim")` → messaggio `executing startup command: nvim`.

---

## 6. Logica dello startup command

Precedenza, dalla più alta:

| Priorità | Sorgente | Condizione | Sorgente codice |
| --- | --- | --- | --- |
| 0 | `--command/-c` | se presente salta del tutto `startup.Exec`: solo `send-keys <cmd>`; niente finestre `[[window]]`, niente startup command di config/wildcard/default (README.md:1122: "If you use the --command/-c flag, then the startup script will not be run") | `connector/tmux.go:31-35` |
| 1 | `[[session]]` trovata per NOME (`FindConfigSession(session.Name)`) | se `tmuxinator != ""` ritorna il valore grezzo del campo come comando (non documentato nel README, vedi §14); altrimenti `startup_command` con `{}` → `session.Path` | `startup/config.go:5-20` |
| 2 | `[[wildcard]]` trovata per PATH (`FindConfigWildcard(session.Path)`) | se `disable_startup_command = true` ritorna `""` (e si passa al livello 3); altrimenti `startup_command` con `{}` sostituito | `startup/config_wildcard.go:5-23` |
| 3 | `[default_session].startup_command` | solo se `session.DisableStartupCommand == false`; `{}` sostituito | `startup/defaultconfig.go:5-20` |

Sostituzione del placeholder: `replacer.Replace(cmd, {"{}": path})` con Aho-Corasick, parole intere, case-insensitive (`replacer/replacer.go:17-37`). È l'unico placeholder (README.md:1108, 1209-1220).

Quando `session.DisableStartupCommand` è `true`: per sessioni `config` viene da `[[session]].disable_startup_command` (`lister/config.go:35`); per sessioni `config_wildcard` da `[[wildcard]].disable_startup_command` (`connector/config_wildcard.go:49`). Per sessioni `dir`/`zoxide` è sempre `false`.

Lo startup command NON viene eseguito quando:

- la sessione esiste già (`conn.New == false`): riconnessione pura (`connector/tmux.go:24`), anche per wildcard (`connector/config_wildcard.go:31-38`, regressione coperta da `config_wildcard_test.go:119-141`);
- è stato passato `--command`;
- la sorgente è `tmuxinator`;
- `[[session]].disable_startup_command = true` (sopprime il default; `startup_command` proprio non può coesistere, `lister/config.go:25-27`);
- `[[wildcard]].disable_startup_command = true` e la sessione è stata risolta dalla wildcard (sopprime wildcard e default);
- una finestra in `windows = [...]` non esiste tra i `[[window]]`: `Exec` ritorna errore prima di arrivare allo startup command e il connector ignora l'errore (`startup/startup.go:59-61`, `connector/tmux.go:34`);
- `sesh window connect --target <sessione non avviata>`: `ensureSession` crea la sessione ed esegue `startup.Exec` ma ignora `--command` per la sessione (il comando è per la finestra) (`connector/session.go:51-55`).

Incoerenza da conoscere: una directory che matcha una wildcard ma raggiunta via `zoxide query` (input non è un path esistente) produce `Src: "zoxide"` senza `WindowNames` e senza `DisableStartupCommand`; a runtime la strategia 2 trova la wildcard per path e ne usa lo `startup_command`, ma le `windows` della wildcard non vengono create e `disable_startup_command` non blocca il default (`connector/zoxide.go:22-28` + `startup/defaultconfig.go:6-8`).

Worktree: `create_command` (worktree creato ora) oppure `startup_command` (worktree già esistente) viene passato come `opts.Command`, quindi segue la priorità 0 (`worktree/worktree.go:124-143`, README.md:1330-1348).

---

## 7. `sesh last`

Dato tmux usato: `#{session_last_attached}` (campo 15 del formato di `list-sessions`, `tmux/list.go:42, 77`).

```
# seshcli/last.go:21-29 + lister/tmux.go:141-164 + tmux/list.go:11-22, 107-112
sessions = `tmux list-sessions -F <21 campi separati da "::">`   # errore (server assente) -> lista vuota
sessions.sort_by(last_attached desc)                               # mai attaccata -> unix 0 -> in coda (convert.StringToTime, convert/convert.go:11-23)
filtered = sessions senza quelle il cui nome matcha una regex di config.blacklist
if len(filtered) < 2: error "no last session found"
target = filtered[1]                                               # la seconda più recente
SwitchOrAttach(target.Name, ConnectOpts{})                         # switch-client se $TMUX, altrimenti attach-session
```

Casi limite:

| Situazione | Esito |
| --- | --- |
| una sola sessione (o una sola non in blacklist) | errore `no last session found` (`lister/tmux_test.go:143-151`) |
| nessuna sessione / server tmux spento | `ListSessions` ritorna lista vuota (`tmux/list.go:12-15`) → stesso errore |
| seconda sessione in blacklist | si passa alla terza (`lister/tmux_test.go:123-133`) |
| più client attaccati a sessioni diverse | "ultima" è relativa all'ordine globale per `last_attached`, non al client chiamante: `filtered[0]` è assunta essere la sessione corrente |

Intento (README.md:613-621): sostituire `<prefix>+L` di tmux, che non trova la sessione precedente con `detach-on-destroy off`; binding consigliato `bind L run-shell "sesh last"`.

---

## 8. Altri comandi

### 8.1 clone

`cloner/cloner.go:29-67`:

```
Clone(opts):
    `git [-C <cmdDir>] clone <gitFlags...> <repo> [<dir>]`      # git/git.go:53-73, stdio ereditati
    base = cmdDir != "" ? cmdDir : os.Getwd()
    path = base + "/" + (dir != "" ? dir : basename(repo) senza ".git")   # :45-67
    Connector.Connect(path, ConnectOpts{})                     # nessun --switch, nessun --command
```

I flag git extra arrivano dopo `--` (`seshcli/clone.go:31-36`). Test: `cloner/clone_test.go:11-36` (quattro combinazioni di cmdDir/dir).

### 8.2 mkdir

`mkdirer/mkdirer.go:30-41`: `ExpandPath(path)` → `MkdirAll(path, 0o755)` → `Connect(expandedPath, ConnectOpts{Switch, Command})`. Un path relativo resta relativo e viene reso assoluto da `dirStrategy`. README.md:536-550. Test: `mkdirer/mkdirer_test.go:15-105`.

### 8.3 root e connect --root

`sesh root` (`seshcli/root.go:14-30`): `GetAttachedTmuxSession()` = prima sessione con `session_attached != 0` nell'ordine per `last_attached` (`lister/tmux.go:170-182`; con più client è la più recente, non necessariamente quella del chiamante) → `Namer.RootName(session.Path)` → `fmt.Print` senza newline. `RootName` (`namer/namer.go:62-84`) usa `gitRootName` (`namer/git.go:107-133`): nome del repo + path relativo del worktree corrente rispetto alla root (`git worktree list --porcelain` + `git rev-parse --show-toplevel`), quindi `sesh/v2` per un worktree `v2` di un bare repo `sesh`, e `sesh` per una sottodirectory del main worktree. Uso previsto: prefiltro del picker (`gum filter --value "$(sesh root)"`, README.md:651-663).

`sesh connect --root <path>`: vedi §4.1 punto 2; binding consigliato `bind 9 run-shell "sesh connect --root $(pwd)"` (README.md:641-649).

### 8.4 rename --enrich (titolo della issue GitHub nel nome)

`seshcli/rename.go:38-78`:

```
runEnrich(args):
    target = args[0] != "" ? FindTmuxSession(args[0]) : GetAttachedTmuxSession()     # :53-58
    base = Namer.Name(target.Path)                      # ricalcolato dal path: idempotente, niente "base — t — t"
    issue, found = Github.Issue(target.Path)
    new = found && SanitizeTitle(issue.Title) != "" ? base + " — " + SanitizeTitle(title) : base
    if new != target.Name: `tmux rename-session -t <target.Name>: <new>`           # tmux/rename.go:6-8
```

`Github.Issue` (`github/github.go:122-142`): `git -C <path> rev-parse --abbrev-ref HEAD` → prima sequenza di cifre nel nome del branch (`:111-120`) → `gh issue view <n> --json number,title,state` (eseguito nella cwd di sesh, non in `path`) → parse JSON; ogni fallimento = "non trovato" senza errore. `SanitizeTitle` (`namer/sanitize.go:9-12`): `.` e `:` → spazio, spazi collassati, trim.

Intento (README.md:623-639, `docs/superpowers/specs/2026-07-13-enrich-session-name-design.md`): hook `set-hook -g session-created 'run-shell -b "sesh rename --enrich"'`; formato `base — <titolo>`; senza issue il nome torna al base ("self-healing"); la riconnessione alla directory ritrova la sessione arricchita tramite `FindTmuxSessionByBase`. Test: `seshcli/rename_test.go:34-139`.

### 8.5 window (connect / list)

`ConnectWindow` (`connector/connect_window.go:16-69`) e helper (`connector/session.go:13-56`):

```
ConnectWindow(opts):
    session = opts.Session == "" ? GetAttachedTmuxSession()  or error "not inside a tmux session, use --target to specify one"
                                 : ensureSession(opts.Session)
    name, startDir = opts.Name, opts.Path
    if startDir == "":
        if name è una directory esistente (ExpandPath + Dir): name = basename(abs), startDir = abs     # "sesh window connect ~/c/sesh" -> finestra "sesh"
        else: startDir = session.Path
    if name != "" && !opts.New:
        windows = `tmux list-windows -t <session>: -F '#{window_index}::#{window_name}::#{pane_current_path}::#{window_active}'`
        prima finestra con Name == name  -> target "<session>:<index>"  -> reuseWindow(target)
    target = `tmux new-window -P -F '#{session_name}:#{window_index}' [-n name] [-c startDir] [-d se background] -t <session>: [-- <command>]`
    if opts.Background: return target
    focusSession(session.Name, opts.Switch); return target

reuseWindow(target):                               # :74-90
    if opts.Command != "": `tmux send-keys -t <target> <command> Enter`      # digitato nel processo esistente
    if opts.Background: return target
    `tmux select-window -t <target>`; focusSession(session, opts.Switch)

ensureSession(name):                               # session.go:28-56
    conn = Resolve(name)  or error "no session found for '<name>'"
    if conn.Src == "tmux-pane": error "'<name>' is a pane, not a session"
    if conn.AddToZoxide: zoxide add
    if !conn.New: return conn.Session
    if conn.Src == "tmuxinator": tmuxinator start --no-attach; return
    `tmux new-session -d -s N -c PATH`; startup.Exec(session); return      # il client NON viene spostato
```

Semantica di `--command` (README.md:499-505): su finestra creata diventa il processo del pane (la finestra si chiude all'uscita); su finestra esistente viene digitato. Il target è per indice, non per nome, per evitare ambiguità con nomi di sessione uguali (`:44-47`). Con nomi duplicati si riusa l'indice più basso (`connect_window_test.go:116-132`).

`window list` (`seshcli/window.go:103-131`): `requireSession` (`:164-181`) poi `ListWindows(target)`; stampa i nomi o JSON. Test: `connector/connect_window_test.go:43-226`, `seshcli/window_test.go:20-101`.

### 8.6 worktree connect / list

`Worktree.Connect` (`worktree/worktree.go:64-128`):

```
Connect(opts):
    if --browser: url = osascript 'tell application "<browser.application>" to return <url_command>'   # browser/browser.go:37-54, solo macOS
                  repo, number, isPR = regex github.com/<org/repo>/(issues|pull)/<n>                  # :326-340
    cfg = --repo ? [[worktree]] con repo uguale : [[worktree]] il cui path espanso == main worktree della cwd (`git worktree list --porcelain`, primo blocco)   # :199-241
    repoPath = ExpandPath(cfg.path)
    if cfg.fetch (default true): `git -C <repoPath> fetch`                                              # errore ignorato
    plan = planConnect(cfg, opts)                                                                     # :167-197
    target = <repoPath>/<worktree_dir default ".wk">/<plan.key>                                       # model/config.go:274-280
    if target esiste:
        if plan.prCheckout: `gh pr checkout <n> --repo <repo>` (cwd target); `git -C <target> pull --ff-only`
        created = false
    else:
        MkdirAll(root, 0o755); created = true
        if plan.prCheckout: `git -C <repoPath> worktree add --detach <target> <base_branch default origin/main>`; `gh pr checkout <n> --repo <repo>`
        else: `git -C <repoPath> worktree add <target> -b <branch_template con {number}> --no-track <base_branch>`
    Connector.Connect(target, ConnectOpts{Switch: opts.Switch, Command: created ? cfg.create_command : cfg.startup_command})

planConnect:
    pr, found = `gh pr view <n> --repo <repo> --json author,closingIssuesReferences,title,body`          # github/github.go:63-93
    if !found && !--pr: key = n, branch nuovo
    me = `gh api user --jq .login`
    if pr.author != me: key = n, prCheckout (worktree detached + gh pr checkout)
    issue = pr.closingIssues[0] o primo "#N" in titolo+body                                          # :186-196
    issue > 0 ? (key = issue, branch) : (key = n, prCheckout)
```

`List` (`worktree/list.go:37-80`): directory con nome numerico sotto la root; titoli dalla cache `github-issues` (TTL 24h, 1h per i mancanti) e `gh api graphql` batch (`github/issues.go:20-90`). Intento in `docs/superpowers/specs/2026-07-13-worktree-support-design.md` e README.md:1280-1349. Test: `worktree/worktree_test.go:38-305`, `worktree/browser_connect_test.go:19-150`.

### 8.7 browse, browser, focuser

- `worktree browse` (`seshcli/worktree.go:39-61`): `Tmux.FocusedSessionPath()` = `tmux display-message -p [-t <session_id del client risolto>] '#{session_path}'` (`tmux/client.go:129-152`) → `BrowseURL` (`worktree/worktree.go:256-279`): trova il `[[worktree]]` la cui root contiene il path e il numero dalla prima componente relativa (`:283-303`); issue → `https://github.com/<repo>/issues/<n>`; `--pr` → `gh pr view --json url --jq .url` nella directory del worktree (`github/github.go:103-109`); `--print` stampa, altrimenti `Browser.Open`.
- `Browser.Open` (`browser/browser.go:56-71`): macOS `open [-a <app>] <url>`, Windows `rundll32 url.dll,FileProtocolHandler <url>`, altrimenti `xdg-open <url>`. `ActiveTabURL` è solo macOS con `[browser].application` configurato (`:37-54`), default AppleScript `URL of active tab of front window` (`:25`).
- `focuser` (`focuser/focuser.go:27-36`): porta in primo piano l'app `terminal` via `osascript` dopo uno switch lanciato fuori da tmux (Raycast, Leader Key); no-op fuori da macOS o senza `terminal`.

---

## 9. Tabella dei comandi tmux invocati

Il binario è `t.bin` (= `tmux_command`, default `tmux`) tranne dove indicato "hard-coded `tmux`" (§14). `<n>:` indica `sessionTarget(n)`; `##` indica `escapeFormat`.

| Comando | Argomenti esatti | Sorgente | Scopo |
| --- | --- | --- | --- |
| `new-session` | `-d -s <name##> -c <path##>` | `tmux/tmux.go:76-78` | crea la sessione detached nella cwd del progetto |
| `attach-session` | `-t <name>:` | `tmux/tmux.go:63-66` | attach da fuori tmux (stdio ereditati via `CmdWithOutput`) |
| `switch-client` | `-t <name>:` | `tmux/tmux.go:68-70` | switch lasciando a tmux la scelta del client |
| `switch-client` | `-c <client> -t <name>:` | `tmux/tmux.go:92-94` | switch del client risolto (popup, GUI launcher) |
| `send-keys` | `-t <target>: <keys> Enter` | `tmux/tmux.go:72-74` | startup command, `--command`, `startup_script` delle finestre, comando in finestra esistente |
| `next-window` | `-t <name>:` | `tmux/tmux.go:84-86` | torna alla prima finestra dopo aver creato le finestre configurate |
| `list-sessions` | `-F '#{session_activity}::#{session_alerts}::#{session_attached}::#{session_attached_list}::#{session_created}::#{session_format}::#{session_group}::#{session_group_attached}::#{session_group_attached_list}::#{session_group_list}::#{session_group_many_attached}::#{session_group_size}::#{session_grouped}::#{session_id}::#{session_last_attached}::#{session_many_attached}::#{session_marked}::#{session_name}::#{session_path}::#{session_stack}::#{session_windows}'` | `tmux/list.go:11-13, 26-51` | elenco sessioni; ordinato per `last_attached` desc (`:107-112`) |
| `list-clients` | `-F '#{client_name}::#{client_tty}::#{session_id}::#{client_activity}'` | `tmux/client.go:29-39` | risoluzione del client da spostare |
| `display-message` | `-p [-t <session_id>] '#{session_path}'` | `tmux/client.go:129-135` | path della sessione a fuoco (`worktree browse`) |
| `display-message` | `-p '#{session_name}'` (hard-coded `tmux`) | `tmux/pane.go:68-70` | sessione corrente per `SelectPane` |
| `list-windows` | `[-t <session>:] -F '#{window_index}::#{window_name}::#{pane_current_path}::#{window_active}'` (hard-coded `tmux`) | `tmux/list_tmux_win.go:20-33` | finestre di una sessione (`window list`, riuso finestra) |
| `list-windows` | `-a -F '#{session_name}::<window_name_format>'` | `tmux/list_tmux_win.go:48-54` | nomi finestre di tutte le sessioni (picker) |
| `list-windows` | `-a -F '#{session_name}::#{window_index}::#{window_name}::#{pane_current_path}::#{window_active}'` | `tmux/list_tmux_win.go:58-64` | tutte le finestre (picker) |
| `new-window` | `-P -F '#{session_name}:#{window_index}' [-n <name##>] [-c <dir##>] [-d] [-t <session>:] [-- <command>]` | `tmux/new_win.go:15-34` | nuova finestra; stampa `session:index` |
| `list-panes` | `-s -F '#{window_index}::#{window_name}::#{pane_index}::#{pane_title}::#{pane_current_command}::#{pane_current_path}::#{pane_id}'` (hard-coded `tmux`) | `tmux/pane.go:11-30` | pane della sessione corrente (strategia tmux-pane) |
| `select-window` | `-t <session>:<windowIndex>` (hard-coded `tmux`) | `tmux/pane.go:59` | parte di `SelectPane` |
| `select-window` | `-t <target>` (hard-coded `tmux`) | `tmux/select_win.go:3-5` | riuso di una finestra esistente |
| `select-pane` | `-t <session>:<win>.<pane>` (hard-coded `tmux`) | `tmux/pane.go:62` | strategia tmux-pane |
| `rename-session` | `-t <target>: <newName##>` | `tmux/rename.go:6-8` | `rename --enrich` |
| `kill-session` | `-t <target>:` | `tmux/kill.go:3-5` | usato dal picker (altro agente) |
| `capture-pane` | `-e -p -t <name>:` | `tmux/tmux.go:80-82` | preview (altro agente) |

Gestione errori in `shell.Cmd` (`shell/shell.go:47-70`): stderr che inizia con `no server running on` viene trattato come successo con output vuoto; `ListCmd` (`:126-130`) invece ritorna l'errore grezzo di `exec`.

---

## 10. Tabella degli altri comandi esterni

| Strumento | Comando esatto | Sorgente | Uso |
| --- | --- | --- | --- |
| zoxide | `zoxide query <name>` (default di `[frecency].query_command`; `{}` = query come singolo argv) | `zoxide/zoxide.go:20`, `zoxide/query.go:5-19`, `shell/shell.go:132-149` | strategia 7 |
| zoxide | `zoxide add <path>` | `zoxide/zoxide.go:21`, `zoxide/add.go:3-12` | dopo ogni connessione con `AddToZoxide` |
| zoxide | `zoxide query --list --score`, `zoxide remove <path>` | `zoxide/zoxide.go:19, 22` | list / picker (altro agente) |
| tmuxinator | `tmuxinator list -n` | `tmuxinator/list.go:10` | strategia 3 |
| tmuxinator | `tmuxinator start --no-attach --name <n> <n>` | `tmuxinator/tmuxinator.go:21-23` | connessione tmuxinator |
| git | `git -C <p> rev-parse --show-toplevel` | `git/git.go:37-43` | namer (opzione worktree root), `RootDir` |
| git | `git -C <p> rev-parse --git-common-dir` | `git/git.go:45-51` | `RootDir` bare |
| git | `git [-C <cmdDir>] clone <flags...> <url> [<dir>]` | `git/git.go:53-73` | clone |
| git | `git -C <p> rev-parse --abbrev-ref HEAD` | `git/git.go:75-81` | enrich (numero issue dal branch) |
| git | `git -C <p> worktree list --porcelain` | `git/git.go:83-89` | namer git, worktree config detection |
| git | `git -C <p> fetch` | `git/git.go:91-93` | worktree connect |
| git | `git -C <p> worktree add <target> -b <branch> --no-track <base>` | `git/git.go:95-97` | worktree issue |
| git | `git -C <p> worktree add --detach <target> <base>` | `git/git.go:99-101` | worktree PR altrui |
| git | `git -C <p> pull --ff-only` | `git/git.go:103-105` | refresh worktree PR esistente |
| git | `git -C <p> status --porcelain` | `git/git.go:107-134` | preview (altro agente) |
| gh | `gh pr view <n> --repo <r> --json author,closingIssuesReferences,title,body` | `github/github.go:63-93` | piano worktree |
| gh | `gh api user --jq .login` | `github/github.go:95-97` | PR propria o altrui |
| gh | `gh pr checkout <n> --repo <r>` (cwd = worktree) | `github/github.go:99-101` | checkout PR |
| gh | `gh pr view --json url --jq .url` (cwd = worktree) | `github/github.go:103-109` | browse --pr |
| gh | `gh issue view <n> --json number,title,state` | `github/github.go:132` | enrich |
| gh | `gh api graphql -f query=<q> -f owner=<o> -f name=<n>` | `github/issues.go:45-50` | titoli batch per `worktree list` |
| osascript | `osascript -e 'tell application "<app>" to activate'` | `focuser/focuser.go:31-33` | focus terminale (macOS) |
| osascript | `osascript -e 'tell application "<app>" to return <url_command>'` | `browser/browser.go:48-50` | URL del tab attivo (macOS) |
| open / xdg-open / rundll32 | `open -a <app> <url>` oppure `open <url>` / `xdg-open <url>` / `rundll32 url.dll,FileProtocolHandler <url>` | `browser/browser.go:56-71` | browse |
| `$SHELL -c` | `ShellCmd` per i preview command | `shell/shell.go:170-198` | preview (altro agente) |

---

## 11. Astrazione del multiplexer e multiplexer custom (psmux)

- Interfaccia `tmux.Tmux` (`tmux/tmux.go:24-48`): 23 metodi (`ListSessions`, `ListWindows`, `ListAllWindowNames`, `ListAllWindows`, `NewSession`, `NewWindowInSession`, `IsAttached`, `AttachSession`, `SendKeys`, `SwitchClient`, `CapturePane`, `NextWindowInSession`, `SelectWindow`, `SwitchOrAttach`, `ListTmuxPanes`, `SelectPane`, `GetCurrentSession`, `ListClients`, `ResolveClient`, `FocusedSessionPath`, `SwitchClientTarget`, `RenameSession`, `KillSession`). Implementazione `RealTmux{os, shell, bin}` (`:50-61`).
- Il binario viene da `tmux_command` in `sesh.toml` (`model/config.go:62`, `seshcli/deps.go:128`); vuoto → `tmux` (`tmux/tmux.go:56-61`). README.md:684-692: "any tmux-compatible multiplexer like psmux ... must support tmux's CLI interface". Commit `c88bca9` (#359) e `9ec8fae` (#479). `AttachSession` usa `CmdWithOutput` perché bufferizzare stdout bloccherebbe psmux su Windows (`tmux/tmux.go:64`).
- Il rilevamento "sono dentro il multiplexer" è solo `$TMUX` non vuoto (`tmux/tmux.go:88-90`).
- Tutto ciò che non è tmux passa da `shell.Shell` (`shell/shell.go:14-36`): `Cmd` (buffer), `CmdWithOutput` (stdio ereditati: attach, git clone, fetch, worktree add, pull), `ListCmd` (righe), `CmdInDir`, `CmdCapture` (stdout anche con exit ≠ 0, per `gh api graphql`), `PrepareCmd` (split su spazi + sostituzione `{}` come singolo argv), `ShellCmd` (`$SHELL -c`).
- Consumatori di `Tmux` nel perimetro: `connector` (`NewSession`, `SendKeys`, `SwitchOrAttach`, `IsAttached`, `ListClients`, `ResolveClient`, `SwitchClient*`, `ListWindows`, `NewWindowInSession`, `SelectWindow`, `ListTmuxPanes`, `SelectPane`), `startup` (`NewWindowInSession`, `SendKeys`, `NextWindowInSession`), `lister` (`ListSessions`, `ListTmuxPanes`, `ListAllWindowNames`), `seshcli` (`SwitchOrAttach` in last, `RenameSession`, `ListWindows`, `IsAttached`, `ListSessions`, `FocusedSessionPath`).
- I mock sono generati con mockery (`.mockery.yaml`); i test del connector lavorano interamente su `MockTmux`/`MockLister`.

Per zesh: `Tmux` → API del plugin (`zellij-tile`); `Shell` → `run_command` asincrono con `Event::RunCommandResult`; `IsAttached` → sempre vero dentro il plugin.

---

## 12. Test significativi da portare

| Test | Sorgente | Input → atteso |
| --- | --- | --- |
| `TestResolveAlias` | `connector/alias_test.go:11-41` | `wp`→`wallpaper`; `dot`/`WP` case-insensitive; `my-project` invariato; `""`→`""`; `w` (parziale) → `w`; `notes` → `notes` |
| `TestEstablishTmuxConnection` | `connector/tmux_test.go:22-68` | `FindTmuxSession("dotfiles")` trovata → `conn.Session.Name == "dotfiles"` |
| `TestConnectToTmuxCommandTargetsSession` | `connector/tmux_test.go:102-121` | `New` + `Command:"nvim"` → `NewSession("myapp","/repo/myapp")`, `SendKeys("myapp:","nvim")`, `SwitchOrAttach("myapp")` |
| `TestConnectToTmuxDetachedSwitchesClientAndFocuses` | `connector/tmux_test.go:70-100` | `--switch` fuori da tmux, un client → `SwitchClientTarget("/dev/ttys002", ...)` + `Activate("wezterm")` |
| `TestConnectToTmuxDetachedWithNoClientStillFocuses` | `connector/tmux_test.go:123-144` | nessun client → messaggio `connected to tmux session: X`, focus comunque |
| `TestConnectToTmuxDetachedReportsUnreachableTmux` | `connector/tmux_test.go:149-168` | `ListClients` fallisce → errore `couldn't reach tmux to switch to 'X'` |
| `TestConfigWildcardStrategy` | `connector/config_wildcard_test.go:41-141` | match dir → `New`, `Src config_wildcard`, `WindowNames`; arg relativo → path assoluto; `DisableStartupCommand` propagato; nessuna wildcard → not found; non directory → not found; sessione viva → riuso con `New=false` |
| `TestDirStrategy` | `connector/dir_test.go:19-69` | riattacca a `repo — fix the bug`; crea `repo`; non directory → not found |
| `TestZoxideStrategy` | `connector/zoxide_test.go:13-57` | stessi tre casi via `zoxide query` |
| `TestConnectToTmuxinator` | `connector/tmuxinator_test.go:39-73` | errore di `Start` → nessun attach; successo → `SwitchOrAttach` |
| `TestConnectWindow` | `connector/connect_window_test.go:44-225` | finestra esistente → `SendKeys("second-brain:4")`, `SelectWindow`, `SwitchOrAttach`; crea se manca; senza nome crea sempre; `--new` non lista; duplicati → indice più basso; background non sposta; arg directory → nome basename; riuso finestra da directory; `--switch` fuori tmux → `SwitchClientTarget` + `zoxide add`; nessuna sessione e non attaccato → errore `use --target` |
| `TestExecTargetsSessionForWindowScriptsAndStartupCommand` | `startup/startup_test.go:14-51` | sequenza `new-window` → `send-keys script` → `next-window` → `send-keys startup`, messaggio `executing startup command: nvim` |
| `TestConfigWildcardStartupStrategy` | `startup/config_wildcard_test.go:28-70` | wildcard con `startup_command` → `nvim`; nessuna → `""`; `disable_startup_command` → `""` |
| `TestSwitchOrAttach` | `tmux/switch_or_attach_test.go:28-68` | `Switch:true` → switch; `$TMUX` → switch; errore → `failed to switch to tmux session: ...`; fuori tmux → `attach-session` |
| `TestCustomBin` | `tmux/switch_or_attach_test.go:71-103` | con `tmux_command = psmux` tutti i comandi usano `psmux` |
| `TestSwitchOrAttachDottedSessionName` | `tmux/switch_or_attach_test.go:105-117` | `example.session` → target `example.session:` |
| `TestCurrentSessionID` | `tmux/client_test.go:14-30` | `/tmp/default,3746,31`→`$31`; vuoto/troncato → `""` |
| `TestResolveClient` | `tmux/client_test.go:37-139` | tabella: `SESH_CLIENT` vince; pane+TMUX → `""`; preferisce il client della sessione chiamante; il più recente tra più client; fallback al più recente; pane stale fuori tmux ignorato; nessun client / errore → `""` |
| `TestSwitchOrAttachNamesTheResolvedClient` | `tmux/client_test.go:141-159` | → `switch-client -c /dev/ttys001 -t dotfiles:` |
| `TestFocusedSessionPath*` | `tmux/client_test.go:161-192` | dentro un pane nessun `-t`; fuori tmux `-t $2` |
| `TestNewWindowInSession` | `tmux/new_win_test.go:11-85` | composizione argomenti; `--` comando; escaping `##`; binario custom |
| `TestListClients*`, `TestSessionTarget`, `TestNewSessionEscapesFormatSequences` | `tmux/tmux_test.go:13-81` | parsing clienti, righe illeggibili → errore, nessun client → vuoto; `example.session:`; `##(id)` |
| `TestRenameSession`, `TestKillSession`, `TestSelectWindow` | `tmux/rename_test.go:10-35`, `tmux/kill_test.go:10-23`, `tmux/select_win_test.go:10-19` | argomenti esatti |
| `TestGetLastTmuxSession` | `lister/tmux_test.go:104-180` | seconda sessione; blacklist salta; tutte in blacklist → false; una sola → false; regex `^scratch-.*` |
| `TestFindTmuxSessionByBase` | `lister/find_by_base_test.go:11-61` | esatto vince; prefisso `base — `; `sesh` non matcha `sesh-ui`; base con `/` |
| `TestFindConfigWildcard` | `lister/config_wildcard_test.go:49-103` | `*` un livello; `/**` ricorsivo, non la directory prefisso |
| `TestEnrichedName`, `TestRenameTarget`, `TestRunEnrich` | `seshcli/rename_test.go:34-139` | `400-status` + `warm: the cache` → `400-status — warm the cache`; senza issue → base; namer fallisce → `""`; idempotente |
| `TestTargetFlag`, `TestWindowRejectsTheLegacyPositionalForm`, `TestWindowSubcommandRouting` | `seshcli/window_test.go:20-101` | `--target` vince su `--session`; `sesh window claude` → errore con suggerimento; alias `cn`/`ls` |
| `TestMkdir` | `mkdirer/mkdirer_test.go:15-105` | relativo/assoluto/`~`; errori di expand/mkdir/connect propagati |
| `TestListSessions` (cloner) | `cloner/clone_test.go:11-36` | `cmdDir/dir`, `cmdDir/repo`, `cwd/dir`, `cwd/repo` |
| `TestExpandPath`, `TestShortenHome` | `home/home_test.go:11-119` | `~/projects`, `$WORK/app`, `${WORK}/app`, `$PREFIX/sub`→`~/sub`→home, `/foo/~/bar` invariato |
| `TestConvertToValidName`, `TestSanitizeTitle` | `namer/convert_test.go:9-58`, `namer/sanitize_test.go:9` | `.`/`:`/spazi → `_`; titolo senza `.`/`:` |
| `TestConnect*` (worktree) | `worktree/worktree_test.go:38-305`, `worktree/browser_connect_test.go:19-150` | issue con `--repo`; PR propria con closing issue; PR altrui detached; config da cwd; fallback `#N`; worktree esistente usa `startup_command`; creazione senza `create_command` non manda nulla |

---

## 13. Portabilità su Zellij, funzione per funzione

Mappa dei concetti: sessione tmux → sessione Zellij; finestra tmux → tab; pane → pane; `$TMUX` → il plugin gira sempre dentro una sessione (per wrapper shell esistono `ZELLIJ` e `ZELLIJ_SESSION_NAME`, `zellij-utils/src/envs.rs:11, 19`); CLI `sesh ...` → `zellij pipe --plugin file:zesh.wasm --name <cmd> --args k=v -- <payload>` (`references/cli.md:1400-1436`) o keybinding `MessagePlugin "file:zesh.wasm" { name "connect"; payload "..." }` (`references/keybindings.md:1109-1137`), ricevuti in `pipe(PipeMessage{source, name, payload, args, is_private})` (`zellij-utils/src/data.rs:3057-3070`).

Fatti Zellij verificati che condizionano il port:

- `switch_session(Some(name))` / `switch_session_with_cwd(name, cwd)` / `switch_session_with_layout(name, layout, cwd)` (`zellij-tile/src/shim.rs:1534-1567`) inviano `ConnectToSession{name, tab_position, pane_id, layout, cwd}` (`zellij-utils/src/data.rs:3006-3012`); il server rifiuta nomi con `/` (`zellij-server/src/plugins/zellij_exports.rs:2971-2977`) e usa la cwd del plugin se `cwd` è `None` (`:2980-2982`); il client esce e si rilancia con `Sessions::Attach{session_name, create: true, ...}` (`src/commands.rs:645-671`): una sessione mancante viene CREATA con il nome dato, con `layout` e `cwd` applicati (`:678-683, 809-815`). Se esiste una sessione morta resurrectable con quel nome, viene resuscitata dal layout in cache invece di essere creata da zero (`:776-794`). Attaccarsi alla sessione corrente fa panic (`:803-807`): il session-manager evita lo switch quando il nome è quello corrente (`default-plugins/session-manager/src/main.rs:1234-1243`).
- `switch_session_with_focus(name, tab_position, pane_id)` (`shim.rs:1571-1584`) porta a una tab/pane precisi.
- `rename_session(name)` rinomina solo la sessione corrente, `/` rifiutato (`zellij_exports.rs:3382-3392`); `kill_sessions(&[names]) -> Result` (`references/plugin-api-commands.md:905-925`); `delete_dead_session(name)` cancella la cache della sessione morta (`zellij_exports.rs:3003-3006`).
- Elenco sessioni: `Event::SessionUpdate(Vec<SessionInfo>, Vec<(String, Duration)>)` con `ReadApplicationState` (`references/plugin-api-events.md:474-500`); `SessionInfo{name, tabs, panes, connected_clients, is_current_session, creation_time, tab_history, ...}` (`references/plugin-api-types.md:707-740`). Non esiste `last_attached` né `session_path`.
- Tab: `new_tab(name, cwd)` (`zellij_exports.rs:2802-2816`), `new_tab_unfocused(name, cwd)`, `open_command_pane_in_new_tab(CommandToRun{path,args,cwd}, ctx)` (`references/plugin-api-commands.md:1513-1538, 1591-1612, 1691-1706`), `go_to_tab_name(name)` con match esatto `t.name == name` (`zellij-server/src/screen.rs:2172-2180`), `focus_or_create_tab(name)`, `rename_tab`, `Event::TabUpdate`/`SessionInfo.tabs` con `TabInfo{position, name, active, tab_id}` (`references/plugin-api-types.md:566-620`).
- Input in un pane: `write_chars(s)` / `write_chars_to_pane_id(s, id)` con `WriteToStdin` (`references/plugin-api-commands.md:3042-3081`), solo nella sessione corrente.
- Comandi host: `run_command(cmd, ctx)` / `run_command_with_env_variables_and_cwd(cmd, env, cwd, ctx)` con `RunCommands`, risultato asincrono in `Event::RunCommandResult(exit, stdout, stderr, ctx)` (`references/plugin-api-commands.md:3424-3477`, `plugin-api-events.md:504-540`; server `zellij_exports.rs:2540-2562`).
- Path: `/host` = cwd dell'ultimo terminale a fuoco o cartella di avvio (`references/plugin-development.md:337`); i path assoluti passati alle API passano invariati, i relativi vengono uniti alla cwd del plugin (`zellij_exports.rs:142-157`); `get_plugin_ids().initial_cwd` (`zellij-utils/src/data.rs:2765-2770`); `get_session_environment_variables()` per `$HOME` e `$VAR` (`references/plugin-api-commands.md:530-540`, permesso `ReadSessionEnvironmentVariables`). Lo `Stat` di directory arbitrarie fuori da `/host` richiede probabilmente `FullHdAccess` (da verificare, `references/plugin-development.md:343`).

| Funzione sesh | Portabilità | Come / perché |
| --- | --- | --- |
| join args, `RemoveIcon` | diretta / non applicabile | il payload del pipe è già una stringa; le icone esistono solo nel picker interno |
| `resolveAlias` | diretta | stessa logica su `[[session]].alias` |
| strategia `tmux-pane` | non applicabile | i pane di Zellij si raggiungono con `focus_pane_with_id`/`switch_session_with_focus`; il formato `window/title` è specifico di tmux e il valore è basso |
| strategia `tmux` (sessione viva) | adattata | match esatto su `SessionInfo.name` dall'ultimo `SessionUpdate`; valutare se trattare anche le sessioni morte resurrectable come "esistenti" |
| strategia `tmuxinator` | non applicabile | tmuxinator è specifico di tmux; l'equivalente Zellij sono i layout (`switch_session_with_layout`, `LayoutInfo`) |
| strategia `config` | diretta | stessa `[[session]]` in `sesh.toml`; path espanso con `$HOME` da `get_session_environment_variables` |
| strategie `configWildcard`/`dir` | adattata | `ExpandPath` + `std::fs::metadata` (sul mount `/host` o con `FullHdAccess`, da verificare); glob con una crate `glob`/`globset` o `path.Match` reimplementato; `FindTmuxSessionByBase` sui nomi di `SessionUpdate` |
| strategia `zoxide` | adattata | `run_command(["zoxide","query",name])` asincrono: la catena diventa una macchina a stati guidata da `RunCommandResult` con `context` |
| `namer.Name` (git) | adattata | `git -C path worktree list --porcelain` / `rev-parse` via `run_command`; `convertToValidName` deve in più sostituire `/` (Zellij lo rifiuta) e limitare la lunghezza a 108 byte (`default-plugins/session-manager/src/main.rs:1018-1027`) |
| `zoxide add` | adattata | `run_command(["zoxide","add",path])` fire-and-forget |
| `new-session -d -s -c` | adattata | non esiste creazione detached dal plugin: `switch_session_with_cwd(Some(name), Some(cwd))` crea E sposta il client; per creare senza spostare (`ensureSession`) usare `run_command(["zellij","attach","--create-background",name])` (flag `create_background`, `src/commands.rs:694-712`; da verificare che `--create-background` accetti la cwd) |
| `send-keys` startup command | adattata | la sessione nuova nasce da uno switch, quindi il plugin corrente viene scollegato: lo startup command va messo nel layout di creazione (`switch_session_with_layout` con `LayoutInfo::Stringified` e `pane command="$SHELL" { args "-c" "<cmd>" }` oppure `pane cwd=... { command ... }`; i command pane di Zellij non passano da una shell) oppure caricare zesh nel layout della nuova sessione e fargli eseguire `write_chars` all'avvio. Decisione di design aperta |
| `--command` | adattata | stesso meccanismo dello startup command, con priorità 0 |
| `[[window]]` + `startup_script` | adattata | tab nel layout di creazione (`layout { tab name="git" cwd="..." { pane command="..." } }`), oppure `new_tab`/`new_tabs_with_layout` + `write_chars_to_pane_id` se la sessione è quella corrente |
| `next-window` (finestra iniziale) | adattata | `focus=true` sulla prima tab del layout; dopo `new_tab` usare `go_to_tab(0)`/`switch_tab_to(1)` |
| `switch-client -t` | diretta | `switch_session(Some(name))` / `switch_session_with_focus`; guardare il caso "nome == sessione corrente" (no-op) |
| `attach-session`, `--switch`, `ResolveClient`, `SESH_CLIENT`, `connectDetached` | non applicabile | il plugin agisce sempre sul proprio client (`PluginIds.client_id`, `zellij_exports.rs:2978`); da fuori Zellij l'utente usa `zellij attach --create <name>` |
| `focuser` (osascript) | non applicabile | nessun accesso alla GUI da wasm; Linux-first |
| `sesh last` | adattata | nessun `last_attached` in `SessionInfo`: zesh deve tenere una propria cronologia delle sessioni visitate (stato del plugin o file in `/data`), con fallback all'ordine di `SessionUpdate`; blacklist regex riusabile |
| `GetAttachedTmuxSession` / `session_path` | adattata | sessione corrente = `SessionInfo.is_current_session`; il path non esiste in Zellij: zesh deve persistere `nome → path` alla creazione (file in `/data`) o ricalcolarlo da `zoxide query <nome>` |
| `clone` | adattata | `run_command(["git","clone",...])` + connect sul path calcolato; output del clone non visibile (valutare `open_command_pane` per il clone interattivo) |
| `mkdir` | adattata | `std::fs::create_dir_all` (permessi di accesso al filesystem come sopra) + connect |
| `root` / `connect --root` | adattata | git via `run_command`; `root` stampa su stdout → `cli_pipe_output` per il chiamante CLI |
| `rename --enrich` | adattata | solo sulla sessione corrente (`rename_session`); `git`/`gh` via `run_command`; `FindTmuxSessionByBase` resta valido |
| `window connect` | adattata | `ListWindows` → `SessionInfo.tabs`; riuso → `go_to_tab_name` + `write_chars_to_pane_id` per il comando; creazione → `new_tab(name, cwd)` / `new_tab_unfocused` (background) / `open_command_pane_in_new_tab` per `--command`; `--target` su un'altra sessione richiede `switch_session_with_focus` (non si possono creare tab in altre sessioni dal plugin) |
| `window list` | adattata | `SessionInfo.tabs`; output via `cli_pipe_output` |
| `worktree connect/list` | adattata | git/gh via `run_command`; cache titoli in `/cache`; `--browser` escluso (osascript) |
| `worktree browse`, `browser` | non applicabile / parziale | `xdg-open` via `run_command` è possibile; la lettura del tab del browser è solo macOS |
| `tmux_command` (psmux) | non applicabile | il target è solo Zellij |
| `kill-session` | diretta | `kill_sessions(&[name])` |
| cache (`CachingLister`) | non applicabile | stato in memoria del plugin, aggiornato dagli eventi |
| logging su file | adattata | `eprintln!` finisce nel log di Zellij |

Permessi da richiedere (da verificare l'elenco minimo): `ReadApplicationState`, `ChangeApplicationState`, `RunCommands`, `WriteToStdin`, `ReadCliPipes` (output verso `zellij pipe`), `ReadSessionEnvironmentVariables`, `FullHdAccess` (`references/plugin-api-types.md:948-1000`).

---

## 14. Bug e stranezze upstream da conoscere

- `ConnectOpts.Tmuxinator` (`-T/--tmuxinator`) è impostato in `seshcli/connect.go:45` ma nessun codice del connector lo legge: la strategia tmuxinator è sempre attiva. `Connection.Switch` non è mai impostato. Da non replicare.
- `tmux_command` non è rispettato da `ListWindows`, `ListTmuxPanes`, `SelectPane`, `GetCurrentSession`, `SelectWindow`, che usano `"tmux"` hard-coded (`tmux/list_tmux_win.go:28`, `tmux/pane.go:25, 59, 62, 69`, `tmux/select_win.go:4`).
- `[[session]].tmuxinator` viene digitato verbatim come startup command (`startup/config.go:8-10`); il README non documenta il campo (solo `startup_command = "tmuxinator start ..."`, README.md:1214-1218).
- `send-keys` con `startup_script` vuoto invia comunque un `Enter` nella finestra (`startup/startup.go:78`).
- `Github.Issue` esegue `gh issue view` nella cwd di sesh, non nel path della sessione (`github/github.go:132`): dentro un hook `session-created` può risolvere il repo sbagliato (da verificare).
- `GetAttachedTmuxSession` e `GetLastTmuxSession` assumono che la sessione del chiamante sia la più recente per `last_attached`; con più client attaccati a sessioni diverse il risultato può riferirsi a un altro client.
- La wildcard applica `windows` e `disable_startup_command` solo quando l'input è un path di directory, non quando la stessa directory arriva da `zoxide query` (§6).

---

## Proposta di perimetro per zesh

### MVP

| Funzione | Motivazione |
| --- | --- |
| `connect <name>` con catena alias → sessione viva → `[[session]]` → `[[wildcard]]` → directory → zoxide | è il cuore di sesh e ogni passo ha un equivalente Zellij (switch_session, SessionUpdate, run_command) |
| nome di sessione da path (`name_substitution`, git root, `dir_length`) + sanificazione (`.`/`:`/spazi/`/`) | senza nomi stabili non funziona il riuso delle sessioni; `/` è obbligatorio da gestire per Zellij |
| creazione sessione con cwd e startup command via layout (`switch_session_with_layout`) con precedenze `--command` > `[[session]]` > `[[wildcard]]` > `[default_session]` e flag `disable_startup_command` | riproduce `new-session -c` + `send-keys`; è l'unico modo di eseguire un comando in una sessione appena creata |
| riuso delle sessioni per nome base (`FindTmuxSessionByBase`) | evita duplicati e prepara `rename --enrich` |
| `zoxide add` dopo la connessione | mantiene la frecenza coerente con sesh |
| `[[window]]` → tab nel layout di creazione con `startup_script` | "Multiple windows" è usato nelle config esistenti e costa poco in un layout KDL |
| `last` con cronologia interna del plugin | il binding `<prefix>+L` è il secondo comando più usato; Zellij non espone `last_attached` |
| ingresso via `zellij pipe` e `MessagePlugin` (`connect`, `last`, `picker`) | sostituisce i binding tmux `run-shell "sesh ..."` |

### Estensioni

| Funzione | Motivazione |
| --- | --- |
| `window connect/list` (tab nella sessione corrente: `focus_or_create_tab`, `new_tab`, `open_command_pane_in_new_tab`, `write_chars_to_pane_id`) | utile e portabile, ma limitato alla sessione corrente |
| `mkdir` | poche righe sopra `connect` |
| `root` / `connect --root` | richiede git asincrono e output verso la CLI (`cli_pipe_output`) |
| `rename --enrich` | dipende da `gh` e vale solo per la sessione corrente |
| `clone` | `git clone` senza output interattivo; valutare un command pane |
| `kill` sessione dal picker (`kill_sessions`) | diretta, ma è UI del picker (altro agente) |
| `worktree connect/list` (senza `--browser`) | flusso lungo di git/gh asincroni; alto valore solo per chi usa i `[[worktree]]` |
| trattamento delle sessioni morte resurrectable (riuso vs `delete_dead_session` + creazione) | semantica diversa da tmux; va deciso con test reali |

### Escluse

| Funzione | Motivazione |
| --- | --- |
| strategia `tmux-pane` | modello di pane diverso; nomi `window/title` specifici di tmux |
| tmuxinator (strategia, `-T`, `[[session]].tmuxinator`) | strumento tmux-only; i layout Zellij coprono il caso |
| `attach-session`, `--switch`, `ResolveClient`, `SESH_CLIENT`, `connectDetached` | il plugin agisce solo sul proprio client; da fuori si usa `zellij attach --create` |
| `focuser` (`terminal`), `browser` (`--browser`, `worktree browse`) | osascript/macOS GUI non raggiungibili da wasm |
| `tmux_command` / psmux | target unico Zellij |
| `cache` / `CachingLister` | stato in memoria del plugin |
| `preview`, `list`, `picker` TUI | perimetro dell'altro agente |
