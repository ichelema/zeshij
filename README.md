# zeshij

zeshij porta [sesh](https://github.com/joshmedeski/sesh) dentro [Zellij](https://zellij.dev).
sesh è un session manager per tmux; zeshij è un plugin Zellij che fa lo stesso lavoro con le
sessioni Zellij: un picker in un pannello flottante e dei comandi da riga di comando via
`zellij pipe`. L'eseguibile `zeshij` dà gli stessi comandi di sesh, con help, man page e
completamento, dentro e fuori Zellij (vedi [CLI `zeshij`](#cli-zeshij)).

Il picker mostra in una sola lista:

- le sessioni Zellij, vive ed EXITED (resuscitabili);
- le sessioni definite in `zeshij.toml`;
- i tuoi layout di Zellij (al posto dei progetti di tmuxinator);
- le directory di [zoxide](https://github.com/ajeetdsouza/zoxide).

Quando scegli una voce, zeshij raggiunge la sessione se esiste, altrimenti la crea con le regole
di sesh: nome dal repository git o dalla directory, `startup_command`, finestre (in Zellij sono
tab), wildcard, `zoxide add`. Il `sesh.toml` di sesh funziona così com'è, copiato o collegato
come `zeshij.toml` (vedi [zeshij.toml](#zeshijtoml)).

## Contenuti

- [Requisiti](#requisiti)
- [Build](#build)
- [Installazione](#installazione)
- [Configurazione](#configurazione)
- [Uso del picker](#uso-del-picker)
- [CLI `zeshij`](#cli-zeshij)
- [Comandi via pipe](#comandi-via-pipe)
- [Differenze da sesh](#differenze-da-sesh)
- [Limiti noti](#limiti-noti)
- [Sviluppo e test](#sviluppo-e-test)
- [Crediti](#crediti)
- [Licenza](#licenza)

## Requisiti

- Zellij 0.45.x o 0.46.x. Il plugin è compilato con `zellij-tile =0.45.1`.
- `sh` e `cat` (zeshij legge `zeshij.toml` e controlla le directory con comandi di shell).
- Opzionali: `zoxide` (sorgente zoxide e `zoxide add` dopo ogni connect), `zellij` nel `PATH`
  (preview delle sessioni vive), `git` (nomi di sessione dal repository).
- Per la build: Rust con il target `wasm32-wasip1` (il plugin) e il target nativo (il CLI).
- Il CLI `zeshij` gira su Linux (macOS non è provato) e vuole `zellij` nel `PATH`.

## Build

```sh
rustup target add wasm32-wasip1   # su Arch senza rustup: pacman -S rust-wasm
cargo wasm                        # alias di .cargo/config.toml: build --release --target wasm32-wasip1
```

Il plugin compilato è `target/wasm32-wasip1/release/zeshij.wasm` (circa 3 MB).

Il CLI è il pacchetto `zeshij-cli` del workspace:

```sh
cargo build --release -p zeshij-cli   # target/release/zeshij
```

`cargo build` senza `-p` nella radice compila il plugin per la macchina locale: produce anche
lui un `target/<profilo>/zeshij`, che non è il CLI.

## Installazione

### Da una release

L'archivio `zeshij-<versione>-linux-x86_64.tar.gz` di una release contiene il plugin
(`zeshij.wasm`), il CLI (`zeshij`, Linux x86_64, glibc 2.39 o più recente), la man page e i
completamenti per bash, zsh e fish. Il file `SHA256SUMS` della release ha i checksum.

```sh
gh release download v0.1.0 -R ichelema/zeshij -p 'zeshij-*-linux-x86_64.tar.gz' -p SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS
tar -xzf zeshij-0.1.0-linux-x86_64.tar.gz
cd zeshij-0.1.0-linux-x86_64
install -Dm644 zeshij.wasm ~/.config/zellij/plugins/zeshij.wasm
install -Dm755 zeshij ~/.local/bin/zeshij
install -Dm644 zeshij.1 ~/.local/share/man/man1/zeshij.1
# completamento: le righe della tua shell
install -Dm644 completions/_zeshij ~/.local/share/zsh/site-functions/_zeshij
install -Dm644 completions/zeshij.bash ~/.local/share/bash-completion/completions/zeshij
install -Dm644 completions/zeshij.fish ~/.config/fish/completions/zeshij.fish
```

Poi segui i passi 2–4 qui sotto (alias in `config.kdl`, controllo, permessi). Per zsh la
cartella del completamento deve stare nel `fpath` prima di `compinit` (vedi
[Installazione del CLI](#installazione-del-cli)).

### Dal sorgente

1. Copia il plugin nella cartella dei plugin di Zellij:

   ```sh
   mkdir -p ~/.config/zellij/plugins
   cp target/wasm32-wasip1/release/zeshij.wasm ~/.config/zellij/plugins/
   ```

2. Aggiungi a `~/.config/zellij/config.kdl` un alias del plugin e i keybinding:

   ```kdl
   plugins {
       zeshij location="file:~/.config/zellij/plugins/zeshij.wasm" {
           // config "~/.config/zeshij/zeshij.toml"   // default: $XDG_CONFIG_HOME/zeshij/zeshij.toml
           hide_duplicates true
       }
   }

   keybinds {
       shared_except "locked" {
           bind "Alt s" { LaunchOrFocusPlugin "zeshij" { floating true; move_to_focused_tab true; }; }
           bind "Alt b" { MessagePlugin "zeshij" { payload "last"; }; }
       }
   }
   ```

   Usa sempre l'alias `zeshij`, sia nei keybinding sia nella pipe: per Zellij l'identità di un
   plugin è URL più configurazione. `Alt b` è solo un esempio: in molte shell `Alt b` sposta il
   cursore di una parola indietro, e il keybinding di Zellij lo prende prima della shell.

3. Controlla la config con `zellij setup --check`.

4. Premi `Alt s`. Al primo avvio Zellij chiede i permessi: rispondi `y`.

| Permesso | Perché |
| --- | --- |
| `ReadApplicationState` | lista delle sessioni, nome della sessione corrente, shell |
| `ChangeApplicationState` | switch, creazione, kill e cancellazione delle sessioni; chiusura del pannello |
| `RunCommands` | `cat` di `zeshij.toml`, `zoxide`, `git` e `sh` per i nomi, comandi di preview, `zellij action dump-screen` per la preview delle sessioni vive |
| `ReadCliPipes` | comandi da `zellij pipe` |

## Configurazione

### Opzioni del plugin (KDL)

Le opzioni vanno nel blocco dell'alias in `plugins {}`. I valori sono stringhe; i booleani sono
`true` o `false`. Un valore non valido mostra un avviso nel picker e resta il default.

| Chiave | Default | Equivalente sesh | Note |
| --- | --- | --- | --- |
| `config` | `$XDG_CONFIG_HOME/zeshij/zeshij.toml`; senza `XDG_CONFIG_HOME`, `~/.config/zeshij/zeshij.toml` | `--config` | `~` e `$VAR` espansi |
| `sources` | `zellij,config,layout,zoxide` | `-t -c -T -z` | lista separata da virgole; `tmux` vale `zellij`, `tmuxinator` vale `layout` |
| `hide_attached` | `false` | `-H` | nasconde la sessione corrente |
| `hide_duplicates` | `false` | `-d` | toglie i doppioni tra sorgenti (consigliato) |
| `icons` | `[tui] show_icons` | `-i` | servono font Nerd Font |
| `preview` | `[tui] preview` | `--preview` | preview aperta all'avvio |
| `query` | vuota | `-q` | query iniziale |
| `session_separator` | `∕` (U+2215) | — | sostituisce `/` nei nomi: Zellij non accetta `/` |
| `template` | `default` | — | barre delle sessioni con un layout generato da zeshij (startup command o finestre): `default` (tab-bar e status-bar), `compact` (compact-bar), `none`. Non vale per i tuoi layout |

### zeshij.toml

zeshij legge la sua config da `$XDG_CONFIG_HOME/zeshij/zeshij.toml` (senza `XDG_CONFIG_HOME`:
`~/.config/zeshij/zeshij.toml`), oppure dal file dell'opzione `config`. Il formato è quello di
`sesh.toml`, ma zeshij non legge `~/.config/sesh/sesh.toml`. Per riusare il tuo `sesh.toml`,
copialo o collegalo come `zeshij.toml`:

```sh
mkdir -p ~/.config/zeshij
cp ~/.config/sesh/sesh.toml ~/.config/zeshij/zeshij.toml      # una copia
ln -s ~/.config/sesh/sesh.toml ~/.config/zeshij/zeshij.toml   # oppure un link: sesh e zeshij leggono lo stesso file
```

Un `import` con un path relativo parte dalla cartella di `zeshij.toml`, anche quando il file è
un link (in sesh parte dalla cwd): usa path con `~`, oppure copia o collega anche i file
importati.

zeshij legge le stesse chiavi di sesh, con gli stessi nomi:

- in cima: `import`, `blacklist`, `sort_order`, `dir_length`, `git_dir_length`,
  `git_namer_use_worktree_root`, `separator_aware`;
- `[[name_substitution]]`: `find`, `replace`, `regex`;
- `[default_session]`: `startup_command`, `preview_command`, `windows`;
- `[[session]]`: `name`, `path`, `startup_command`, `preview_command`,
  `disable_startup_command`, `windows`, `alias`, `alias_auto_connect`, `icon`, `layout`
  (solo zeshij, vedi [Layout](#layout));
- `[[window]]`: `name`, `startup_script`, `path`;
- `[[wildcard]]`: `pattern`, `startup_command`, `disable_startup_command`, `preview_command`,
  `windows`, `icon`;
- `[tui]`: `show_icons`, `show_windows`, `prompt`, `placeholder`, `alias_auto_connect_delay`,
  `alias_filter_prefix`, `preview`, `preview_width`, `preview_min_width`, `preview_border`,
  `group_separator`, `width` e `height` (solo zeshij, vedi sotto);
- `[icons]`: `tmux` (o `zellij`), `config`, `zoxide`, `tmuxinator` (o `layout`), `dead`
  (`zellij`, `layout` e `dead` esistono solo in zeshij: non usarle in un file condiviso con sesh);
- `[frecency]`: `list_command`, `query_command`, `add_command`, `remove_command`.

In `sort_order` la sorgente dei layout si chiama `tmuxinator` (come in sesh) o `layout`. Le
altre chiavi di sesh (`[[session]] tmuxinator`, `tmux_command`, cache, worktree…) sono
ignorate senza errore. Un TOML non valido mostra l'errore nella riga di stato del picker; la lista resta
disponibile senza le voci di config.

`[tui] width` e `height` danno la dimensione del pannello flottante del picker, come in Zellij:
un intero è un numero di colonne o di righe (`width = 130`), una stringa con `%` è una
percentuale dello schermo da 1 a 100 (`height = "80%"`). Un altro valore, per esempio `"130"`,
rende il config non valido. Zellij centra il pannello e lo tiene dentro lo schermo: `width = 200`
su un terminale di 160 colonne dà 160 colonne. Senza le due chiavi il pannello
ha la dimensione di default di Zellij: metà schermo. Il keybinding `LaunchOrFocusPlugin` non
accetta una dimensione, quindi zeshij ridimensiona il proprio pannello dopo la lettura di
`zeshij.toml`: per un istante il pannello compare alla dimensione di default. Un pannello
tiled, per esempio aperto con `--in-place`, non cambia.

Esempio:

```toml
sort_order = ["zellij", "config", "zoxide"]
blacklist = ["^scratch$"]

[default_session]
preview_command = "ls -1 {}"

[[session]]
name = "dotfiles"
path = "~/dotfiles"
startup_command = "nvim"
windows = ["git"]
alias = "d"

[[window]]
name = "git"
startup_script = "lazygit"

[[wildcard]]
pattern = "~/code/**"
startup_command = "nvim ."

[tui]
width = 130
height = "80%"
```

### Layout

I layout di Zellij hanno il ruolo dei progetti di tmuxinator in sesh:

- Ogni layout della tua cartella dei layout (`layout_dir`, di default
  `~/.config/zellij/layouts`) è una voce della lista. `enter` crea una sessione con il nome del
  layout, nella tua home; se la sessione esiste già, zeshij fa lo switch. I layout predefiniti
  di Zellij (`default`, `compact`…) non entrano nella lista.
- `[[session]] layout = "<nome o path>"` crea quella sessione dal layout, nel `path` della
  sessione. Con `layout` zeshij non usa `startup_command` e `windows`: le tab e i pannelli li
  decide il layout. Un nome deve esistere tra i layout di Zellij (anche predefiniti, come
  `compact`; il suffisso `.kdl` è facoltativo); `~/…` e `$VAR` vengono espansi.
- zeshij rifiuta un layout per una sessione sotto `/host`, `/data`, `/cache` o `/tmp`: Zellij
  sposterebbe la cwd nelle cartelle del plugin. Per questi path usa `startup_command` e
  `windows`, che non hanno il problema.

```toml
[[session]]
name = "api"
path = "~/code/api"
layout = "dev"          # ~/.config/zellij/layouts/dev.kdl
```

## Uso del picker

| Tasto | Azione |
| --- | --- |
| testo | filtra la lista (fuzzy) |
| `↑` / `ctrl+k`, `↓` / `ctrl+j` | sposta il cursore (anche `ctrl+p` su, solo con il preset `unlock-first`) |
| `ctrl+u` / `ctrl+d` | mezza pagina su / giù |
| `enter` | connect alla voce selezionata; su una riga di tab apre la sessione su quella tab (nella sessione corrente cambia solo la tab) |
| `tab` | apre e chiude la preview (anche `ctrl+o` con il preset `unlock-first`) |
| `ctrl+x` | rimuove la voce, con conferma: kill della sessione viva, cancellazione di quella EXITED, `zoxide remove` della directory. Le voci di `zeshij.toml` e i layout non si rimuovono: sono file da cambiare |
| `ctrl+r` | rinomina la sessione viva selezionata, anche quella corrente: il prompt parte dal nome attuale, `enter` conferma, `esc` annulla, `ctrl+u` svuota. zeshij rifiuta un nome vuoto, con `/`, `.`, `..`, troppo lungo per il socket di Zellij o già usato da una sessione viva o EXITED. Le sessioni EXITED, le voci di `zeshij.toml`, i layout e le directory non si rinominano |
| `ctrl+n` | crea una sessione nuova, come la scheda "New session" del session-manager di Zellij. Passo 1: il nome (`enter` va avanti, `esc` annulla, `ctrl+u` svuota); un nome vuoto lascia a Zellij un nome casuale, il nome di una sessione viva o EXITED fa connect a quella sessione senza passo 2, `/`, `.`, `..` e un nome troppo lungo per il socket di Zellij sono rifiutati. Passo 2: il layout, dalla lista di Zellij (prima il `default_layout`, poi gli altri in ordine alfabetico), filtrabile scrivendo, con `↑`/`↓`, `ctrl+k`/`ctrl+j`; `enter` crea la sessione, `esc` torna al nome. La sessione parte nella directory del plugin, come con il session-manager di Zellij senza `ctrl+f`. Con il preset di default di Zellij `ctrl+n` apre il resize mode: serve `unbind "Ctrl n"` nei `keybinds` o il preset `unlock-first` |
| `ctrl+w` | cancella l'ultima parola della query |
| incolla del terminale | aggiunge il testo alla query (senza a capo e caratteri di controllo) |
| `esc` | svuota la query; con la query vuota chiude il picker |
| `ctrl+c` | chiude il picker |
| `#` all'inizio della query | index mode: `1`…`9` connettono alla riga con quel numero |
| `/` all'inizio della query | modalità alias (il prefisso si cambia con `[tui] alias_filter_prefix`) |

Nella conferma: `y` conferma, `n`/`q`/`esc` annulla, `enter` sceglie il bottone attivo,
`←`/`→`/`tab`/`h`/`l` cambiano bottone.

Note:

- Una sessione viva con 2 o più tab mostra sotto il nome una riga per ogni tab (`├`, `└`), come
  `tmux choose-tree`; una sessione con 1 tab resta una riga sola. Con una query la lista resta
  piatta. `ctrl+x` e `ctrl+r` su una riga di tab agiscono sulla sessione. Con
  `[tui] show_windows = true` a destra del nome c'è solo la tab corrente, se entra intera; una sessione senza
  client con più tab non ne mostra nessuna: Zellij non dice quale tab era aperta.
- Il preset di default di Zellij usa `Ctrl o`, `Ctrl p`, `Ctrl n` (e `Ctrl b g h q s t`) per
  le sue modalità: questi tasti non arrivano mai al plugin. Per questo la preview è su `tab`.
- La preview compare solo se il pannello è largo almeno `[tui] preview_min_width` colonne
  (default 100, come sesh). Il pannello flottante di Zellij è largo metà schermo: se `tab`
  mostra `Preview needs a pane at least 100 columns wide`, abbassa `preview_min_width` o
  allarga il pannello con `[tui] width`.
- La preview di una sessione viva è la miniatura della sua tab attiva, come la preview di
  `tmux choose-tree`. Ogni pannello affiancato è un riquadro in scala, con le sue ultime righe
  tagliate a destra, e linee `│ ─` tra i riquadri. Una tab più piccola della preview resta in
  scala 1:1. Un pannello a schermo intero (fullscreen) nasconde gli altri; i pannelli floating
  e i plugin non compaiono. zeshij cattura ogni pannello con `zellij action dump-screen`: serve
  `zellij` nel `PATH`. Se la cattura non riesce, la preview mostra nome, path e tab della
  sessione. Per una sessione senza client con più tab zeshij mostra la prima tab: Zellij non
  dice quale tab era aperta per ultima. La preview di una riga di tab è la miniatura di
  quella tab.
- Per vedere di più nella miniatura allarga il pannello: con `width = "95%"` e
  `height = "90%"` la preview occupa quasi tutto lo schermo.
- Dopo il resize di un pannello `dump-screen` può unire due righe in una (P26 in
  `memorie/problemi.md`): Zellij segna come "a capo" le righe che ha ridistribuito. La riga
  unita resta finché il programma non ridisegna lo schermo, per esempio con `clear`.
- Un alias scritto per intero mostra solo la sua voce; con `alias_auto_connect = true` zeshij
  connette da solo dopo `[tui] alias_auto_connect_delay` (default 150 ms).
- `ctrl+x` sulla sessione corrente è rifiutato: in Zellij il kill della sessione corrente
  farebbe uscire tutti i suoi client.

## CLI `zeshij`

`zeshij` è un eseguibile che dà i comandi di sesh con i loro alias, l'help, la man page e il
completamento della shell. Non contiene la logica del plugin: inoltra ogni comando al plugin
`zeshij`, che deve essere installato con l'alias `zeshij` (vedi [Installazione](#installazione)).
Funziona dentro Zellij, fuori da Zellij e anche quando nessuna sessione ha un client.

### Installazione del CLI

```sh
cargo build --release -p zeshij-cli
install -Dm755 target/release/zeshij ~/.local/bin/zeshij
mkdir -p ~/.local/share/man/man1
zeshij man > ~/.local/share/man/man1/zeshij.1
# completamento: scegli le righe della tua shell
mkdir -p ~/.local/share/zsh/site-functions
zeshij completion zsh > ~/.local/share/zsh/site-functions/_zeshij
mkdir -p ~/.local/share/bash-completion/completions
zeshij completion bash > ~/.local/share/bash-completion/completions/zeshij
mkdir -p ~/.config/fish/completions
zeshij completion fish > ~/.config/fish/completions/zeshij.fish
```

Per zsh la cartella deve stare nel `fpath` prima di `compinit`, per esempio in `~/.zshrc`:
`fpath=(~/.local/share/zsh/site-functions $fpath)`.

Se hai una funzione di shell `zeshij` (per esempio quella che chiamava `zellij pipe`), toglila:
una funzione nasconde l'eseguibile con lo stesso nome.

### Comandi

| Comando | Alias | Effetto |
| --- | --- | --- |
| `zeshij` o `zeshij picker` | `pick`, `pk` | il picker |
| `zeshij connect [-r] [-s] [-c <cmd>] <target>` | `cn` | connect, come la pipe `connect`; `-c` sostituisce lo startup command di una sessione nuova |
| `zeshij last` | `L` | la sessione precedente |
| `zeshij list [-ctTzHdbijn] [--icons-exclude <sorgenti>] [--format <fmt>]` | `l` | la lista (flag di [`list`](#flag-di-list)) |
| `zeshij mkdir [-s] [-c <cmd>] <path>` | `md` | crea la directory, poi connect |
| `zeshij preview <nome> [-w] [--interval <durata>]` | `p` | la preview di una voce o di una directory |
| `zeshij root [path]` | `r` | il nome root; fuori da Zellij serve il path |
| `zeshij completion <shell>` | | lo script di completamento (`bash`, `zsh`, `fish`, `elvish`, `powershell`) |
| `zeshij man` | | la man page (nascosto dall'help, presente nel completamento) |

```sh
zeshij --help
zeshij connect --help
zeshij list -i | fzf --ansi --preview 'zeshij preview {}' | xargs -I{} zeshij connect {}
zeshij connect -c 'nvim .' ~/code/progetto
cd ~/code && zeshij mkdir nuovo         # ~/code/nuovo
```

Con il CLI il payload non va tra virgolette e in fzf `zeshij preview {}` funziona così com'è:
il CLI costruisce il payload della pipe per te, con `--` prima del target, così un target come
`-x` o `note -r vecchie` arriva intatto (`zeshij connect -- -x`). `-s`, `-w` e `--interval`
sono accettati come in sesh e non cambiano nulla (vedi [Comandi via pipe](#comandi-via-pipe));
`--interval` vuole una durata di Go, come in sesh (`500ms`, `1.5s`). Il comando di `-c` non può
contenere virgole: Zellij divide gli argomenti della pipe sulle virgole.

I comandi e i flag di sesh che zeshij non porta (`clone`, `rename`, `window`, `worktree`,
`cache`, `-C`/`--config`, `connect -T`, `list -p`, `list --no-cache`, i flag di `picker`) danno
un errore di sintassi con exit 2 (vedi [Differenze da sesh](#differenze-da-sesh)). Il file di
config si sceglie nell'alias del plugin (`config`, vedi [Opzioni del plugin](#opzioni-del-plugin-kdl)).

Codici di uscita: 0 se il comando riesce; 1 se il plugin risponde con un errore (`zeshij: …` su
stderr) o se Zellij non risponde; 2 per un errore di sintassi del comando. Un errore della CLI
di Zellij passa con il suo codice. Un errore del plugin è una riga sola che inizia con
`zeshij: `: una risposta di una riga che inizia così per scelta tua (per esempio
`list --format 'zeshij: {name}'` con una sola voce) esce come errore.

### Dentro e fuori Zellij

- **Dentro Zellij** (variabile `ZELLIJ` presente): `zeshij` chiama `zellij pipe --plugin zeshij`
  come faresti a mano, e il picker con `zellij action launch-or-focus-plugin`. Si sposta il
  client del pannello da cui lanci il comando.
- **Fuori da Zellij**: una pipe arriva al plugin solo in una sessione con un client collegato
  (vedi [Limiti noti](#limiti-noti)). Per ogni comando `zeshij` crea una sessione ponte
  `zeshij-bridge-<pid>-<numero>` con il tuo layout di default e vi collega un client invisibile,
  in un terminale virtuale che nessuno mostra. Il tuo terminale non mostra mai Zellij:
  - `list`, `preview` e `root <path>` stampano solo la risposta;
  - `connect`, `last` e `mkdir` creano o raggiungono la sessione con il client invisibile, così
    la sessione nasce con tutte le regole del plugin; poi il tuo terminale si collega a quella
    sessione con `zellij attach`;
  - il picker è interattivo: il tuo terminale entra nella sessione ponte, con il picker
    flottante; dopo la scelta resta nella sessione scelta, con `Esc` torna alla shell.

  La sessione ponte sparisce alla fine del comando, anche con `Ctrl c`, `kill` o la chiusura
  del terminale. Se il processo muore con `kill -9`, il comando successivo la rimuove. Il
  plugin non mette mai le sessioni ponte nella lista, nel picker, nello storico di `last` o in
  `/cache/paths`.

Al primo uso fuori da Zellij il plugin non ha ancora i permessi, e la richiesta può comparire
solo nel picker: lancia `zeshij` e rispondi `y`. Senza permessi un comando finisce dopo 10 s con
il messaggio ``no answer from the zeshij plugin within 10 s: on first use, run `zeshij` (the picker) to grant its permissions``.
Se l'alias `zeshij` manca nella config di Zellij, il picker mostra l'errore di Zellij
`Failed to resolve plugin alias`: esci con `Ctrl q`.

## Comandi via pipe

I comandi arrivano al plugin con `zellij pipe --plugin zeshij -- "<comando>"`. Lanciali da un
pannello della sessione corrente. `zellij pipe` accetta un solo payload: scrivi tra virgolette
un comando con più parole, altrimenti Zellij risponde `unexpected argument`.

| Comando | Effetto | Equivalente sesh |
| --- | --- | --- |
| `connect [-r] <target>` | alias, nome di sessione, layout, voce di config, path o query zoxide, nell'ordine di sesh; con `-r` la stessa catena sulla root git del target | `sesh connect` |
| `mkdir <path>` | crea la directory (`mkdir -p`), poi fa `connect` sul path | `sesh mkdir` |
| `last` | torna alla sessione precedente (storico di zeshij) | `sesh last` |
| `list [-ctTzHdbijn] [--icons-exclude <sorgenti>] [--format <fmt>]` | un nome per riga, nell'ordine del picker (`-T`: layout) | `sesh list` |
| `preview <nome>` | la preview del picker per la voce `<nome>`; se non è una voce, la preview della directory `<nome>` | `sesh preview` |
| `root [path]` | nome root (repository git) della sessione corrente o del path | `sesh root` |

```sh
zellij pipe --plugin zeshij -- "connect ~/code/progetto"
zellij pipe --plugin zeshij -- "connect progetto"
zellij pipe --plugin zeshij -- "mkdir ~/code/nuovo"
zellij pipe --plugin zeshij -- last
zellij pipe --plugin zeshij -- "list -tH"
zellij pipe --plugin zeshij -- "list -i" | fzf --ansi | xargs -I{} zellij pipe --plugin zeshij -- "connect {}"
# come `sesh list -i | fzf --ansi --preview 'sesh preview {}'`
zellij pipe --plugin zeshij -- "list -i" | fzf --ansi --preview 'zellij pipe --plugin zeshij -- preview\ {}' | xargs -I{} zellij pipe --plugin zeshij -- "connect {}"
zellij pipe --plugin zeshij -- "root $PWD"
# come `sesh connect --root $(pwd)`: la sessione della root git della cartella corrente
zellij pipe --plugin zeshij -- "connect -r $PWD"
# come `sesh connect --command`: il comando sostituisce startup_command (e layout)
zellij pipe --plugin zeshij --args command="nvim ." -- "connect ~/code/progetto"
```

`connect -r` (o `--root`) fa il `connect` sulla root git del target, come
`sesh connect --root`. La root è la top level del repository (`git rev-parse --show-toplevel`).
In un repository bare tenuto in `<top>/.bare`, la root è la cartella sotto `<top>` che contiene
il target, cioè il suo worktree. Se il target non è una directory in un repository git,
`connect -r` fa il `connect` normale.

`preview <nome>` stampa la preview che il picker mostra per la voce `<nome>`, come
`sesh preview`: la tab attiva di una sessione viva, con i suoi pannelli in scala 1:1 (le sue tab
se la sessione non ha un pannello terminale o se la cattura fallisce), le tab di un layout, `exited …` per una
sessione EXITED, l'output del `preview_command` (o di `ls`) di una voce di `zeshij.toml`.
`<nome>` è un nome stampato da `list`, anche con il glifo di `-i`. Se `<nome>` non è una voce,
oppure è una riga di zoxide, zeshij lo tratta come una directory, come sesh: `~` e `$VAR`
vengono espansi, e un path che non è una directory dà una preview vuota. Un path relativo vale
per la cartella da cui lanci `zellij pipe`. In fzf scrivi
`preview\ {}`, non `"preview {}"`: fzf mette `{}` tra apici, e dentro le virgolette gli apici
arriverebbero al plugin come parte del nome.

`preview` accetta `-w`/`--watch` e `--interval` di sesh, ma stampa un solo frame: quando
`zellij pipe` esce, Zellij non avvisa il plugin, che continuerebbe a catturare lo schermo per
sempre. Per una preview che si aggiorna usa `watch`:

```sh
watch -c -n 0.5 'zellij pipe --plugin zeshij -- "preview <nome>"'
```

`connect` e `mkdir` accettano `-s`/`--switch` di sesh, che non cambia nulla: la pipe sposta
sempre il client della sessione. Come in sesh, `--` chiude i flag: `"connect -- -x"` cerca il
target `-x`. I flag scritti dopo il target valgono ancora, ma allora gli spazi doppi del target
diventano singoli. Un path relativo (`connect .`, `mkdir nuovo`) vale per la
cartella da cui lanci `zellij pipe`. Al posto del comando nel payload puoi usare il nome del
messaggio: `zellij pipe --plugin zeshij --name connect -- <target>` e
`zellij pipe --plugin zeshij --name last`.

L'esito del comando arriva sullo stdout di `zellij pipe` (per esempio
`switching to session x`, `resurrecting session x` per una sessione EXITED, `creating session x`,
`zeshij: no connection found for 'x'`). Il
codice di uscita è sempre 0: un plugin non può cambiarlo. Controlla il testo, che negli errori
inizia con `zeshij:`.

### Flag di `list`

| Flag | Effetto |
| --- | --- |
| `-c`, `-t`, `-T`, `-z` | solo config, sessioni Zellij (vive ed EXITED), layout, zoxide |
| `-H` | nasconde la sessione corrente |
| `-d` | nasconde i duplicati |
| `-b` | solo le voci in `blacklist` |
| `-i` | il glifo della sorgente davanti a ogni nome; `connect` lo toglie di nuovo |
| `-j` | un array JSON su una riga, come `sesh list --json` |
| `-n` | senza colori: il glifo di `-i` senza codici ANSI, e `{fg:…}` di `--format` tolti; con `-j` non cambia nulla |
| `--icons-exclude <sorgenti>` | con `-i`, niente glifo per le righe di queste sorgenti, separate da virgola: `zellij` o `tmux` (anche le sessioni EXITED), `dead` (solo le EXITED), `config`, `zoxide`, `layout` o `tmuxinator`. Il flag si può ripetere; maiuscole e spazi non contano; un nome sconosciuto non fa niente, come in sesh |
| `--format <fmt>` | ogni riga dal modello `<fmt>`, come `sesh list --format` |

Le forme lunghe sono `--config`, `--tmux`/`--zellij`, `--tmuxinator`/`--layout`, `--zoxide`,
`--hide-attached`, `--hide-duplicates`, `--blacklisted`, `--icons`, `--json` e `--no-color`.

### Formato delle righe

`--format` prende tutto il resto del payload, quindi va per ultimo. zeshij toglie una coppia di
virgolette esterne; vale anche la forma `--format=<fmt>`. Un modello vuoto (`--format=`)
stampa una riga vuota per voce, come sesh. `--format` non si usa insieme a `-j`.

| Segnaposto | Valore |
| --- | --- |
| `{name}` | il nome mostrato, con il glifo della sorgente se c'è `-i` |
| `{session}` | il nome senza glifo |
| `{source}` | la sorgente: `zellij`, `dead` (EXITED), `config`, `layout`, `zoxide` |
| `{path}` | il path della voce |
| `{active_window_name}` | la tab attiva di una sessione viva; vuoto per le altre voci e per le sessioni senza client |
| `{active_window_name_prefix}` | la tab attiva seguita da uno spazio, oppure niente |

`{fg:COLORE}` e `{/fg}` colorano una parte della riga. I colori sono `black`, `red`, `green`,
`yellow`, `blue`, `magenta`, `cyan`, `white`, le varianti `bright-*` e `gray`/`grey`
(= `bright-black`). Un colore sconosciuto è un errore, anche con `-n`, che toglie i colori.

```sh
zellij pipe --plugin zeshij -- "list -i --format {fg:yellow}{active_window_name_prefix}{/fg}{name}"
# fzf: il nome vero in un campo nascosto, come nel README di sesh
sel=$(zellij pipe --plugin zeshij -- $'list -i --format {session}\t{name}' | fzf --ansi --delimiter=$'\t' --with-nth=2)
zellij pipe --plugin zeshij -- "connect ${sel%%$'\t'*}"
```

### JSON

`list -j` stampa le chiavi di `sesh list --json`, nello stesso ordine. I valori seguono sesh:

- per le voci di config e zoxide, `StartupCommand`, `PreviewCommand`, `WindowNames` e
  `WindowConfigs` hanno già i fallback di `[[wildcard]]` e `[default_session]`;
- `Wildcard` è il pattern che corrisponde al path;
- `Icon` è l'icona personalizzata, vuota se non c'è;
- `Alias` c'è sulle sessioni e sulle voci di config, non sui layout (sesh non lo mette sui
  progetti di tmuxinator);
- con `[tui] show_windows = true`, `WindowNames` di una sessione viva elenca le sue tab.

| Chiave | Valore in zeshij |
| --- | --- |
| `Src` | `zellij`, `dead`, `config`, `layout`, `zoxide` |
| `Attached` | client connessi alla sessione |
| `Windows`, `TmuxWindows` | numero di tab e tab della sessione viva (`Name`, `Index` = posizione, `Active`; `Path` vuoto) |
| `Layout` | in più rispetto a sesh: il layout della voce (`[[session]] layout` o la riga del layout) |
| `Tmuxinator`, `Tmuxp`, `Worktree`, `Created`, `LastAttached`, `Activity`, `Alerts` | sempre vuoti o `null` |

## Differenze da sesh

| Tema | sesh | zeshij |
| --- | --- | --- |
| File di config | `$XDG_CONFIG_HOME/sesh/sesh.toml` (senza `XDG_CONFIG_HOME`: `~/.config/sesh/sesh.toml`) | `$XDG_CONFIG_HOME/zeshij/zeshij.toml` (senza `XDG_CONFIG_HOME`: `~/.config/zeshij/zeshij.toml`), con le stesse chiavi; `sesh.toml` non viene letto |
| Finestre | finestre di tmux | tab di Zellij |
| Startup command | scritto con `send-keys` nella shell | `<shell> -ic "<cmd>⏎exec <shell>"` in un layout generato (nushell: `nu -e`) |
| Layout delle sessioni nuove | quello di tmux | da un layout della lista o con `[[session]] layout`: quel layout; senza startup né finestre: il layout di default del client (con i suoi swap layout); altrimenti un layout generato con le barre di `template` |
| Nomi | `/` ammesso | `/` diventa `∕` (`session_separator`); nomi troppo lunghi per il socket vengono accorciati |
| Ordine delle sessioni | `last_attached` di tmux | corrente, poi storico di zeshij, poi creazione |
| `last` | `session_last_attached` | storico di zeshij: conta solo gli switch fatti con zeshij |
| Path delle sessioni vive | `session_path` di tmux | solo per le sessioni create da zeshij |
| `ctrl+x` sulla sessione corrente | kill | rifiutato |
| Sessione nuova dal picker | non c'è | `ctrl+n`: nome (vuoto = casuale) e layout di Zellij |
| Preview | `ctrl+o` | `tab` (e `ctrl+o`); messaggio se il pannello è stretto |
| Dimensione del picker | nel keybinding di tmux (`display-popup -w 50% -h 90%`) | `[tui] width` e `height` in `zeshij.toml` (`130` colonne o `"80%"`) |
| `[icons]` | `tmux`, `config`, `zoxide`, `tmuxinator` | anche `zellij`, `layout` e `dead` |
| tmuxinator | progetti di tmuxinator; `[[session]] tmuxinator` è uno startup command | layout di Zellij; `[[session]] layout` crea la sessione dal layout |
| Errori della CLI | codice di uscita ≠ 0 | CLI `zeshij`: `zeshij: …` su stderr, codice 1; `zellij pipe`: testo `zeshij: …`, codice sempre 0 |
| `picker` con flag (`-c`, `-q`, `--preview`…) | opzioni del picker | non supportati: il picker usa le opzioni del plugin |
| Comandi `[frecency]` di default | `zoxide query {}` ecc. | `zoxide query -- {}` ecc.: un target che inizia con `-` non diventa un'opzione |
| Output della preview | tutto | prime 500 righe, ognuna di al massimo 4096 byte |
| Tab delle sessioni vive nel picker | i nomi delle finestre accanto al nome (`show_windows`) | una riga per tab sotto la sessione (con 2 o più tab), `enter` apre quella tab; accanto al nome solo la tab corrente |
| Preview di una sessione viva | lo schermo del pannello attivo (`tmux capture-pane`) | la miniatura della tab attiva: tutti i pannelli affiancati, in scala, con le loro ultime righe |
| `preview -w` | ristampa la preview di una sessione tmux ogni `--interval`, quando cambia | un solo frame: usa `watch -c` |
| `preview_command` di `[[wildcard]]` | ignorato nelle preview (`sesh preview` e picker) | usato nelle preview delle voci e delle directory che la wildcard copre, prima di `[default_session]` |
| Root di `connect -r` | cercata nel target come scritto: con l'icona di `list -i` non la trova; in un repository bare in `.bare` un path relativo dà una root sbagliata, e la cartella principale manda sesh in panic | cercata nel path risolto, dopo aver tolto l'icona; nella cartella principale del repository bare non c'è root |

Non portati, con il motivo:

- `window`: in Zellij le finestre sono tab, e la CLI di Zellij le gestisce già
  (`zellij action query-tab-names`, `go-to-tab-name --create <nome>`,
  `new-tab --name <nome> --cwd <dir> -- <cmd>`).
- `connect` da fuori Zellij con `zellij pipe`: un plugin non può aprire la sessione nel
  terminale corrente. Usa il CLI `zeshij connect`, che lo fa (vedi [CLI `zeshij`](#cli-zeshij)).
- Cache su disco: zeshij legge le sessioni dalla memoria di Zellij e aggiorna la lista quando
  arrivano config e zoxide.
- `strict_mode`: zeshij ignora le chiavi di sesh che non usa; con `strict_mode` rifiuterebbe un
  `sesh.toml` valido.
- `worktree`, browser e `rename --enrich`: dipendono da GitHub (`gh`), da macOS (`osascript`)
  o dagli hook di tmux, che Zellij non ha.
- `clone`, tmux-pane e `list -p`, `tmux_command`, `--no-cache`, `connect -T`: non fatti. Al posto di
  `clone`:
  `git clone <url> ~/code/repo && zellij pipe --plugin zeshij -- "connect ~/code/repo"`.

## Limiti noti

- **Picker aperto e pipe insieme.** Per `LaunchOrFocusPlugin` Zellij aggiunge alla
  configurazione del plugin la cwd del pannello in focus (`caller_cwd`). La pipe quindi non
  raggiunge il picker già aperto: la gestisce un'istanza nascosta, che risponde e si chiude. Se
  la pipe sposta il client in un'altra sessione, il picker resta aperto nella sessione lasciata.
- **Pipe verso una sessione senza client.** La prima `zellij -s <altra> pipe …` verso una
  sessione senza client aspetta per sempre: Zellij perde il messaggio. Dalla seconda pipe
  zeshij risponde, con circa 0,25 s di ritardo. Negli script usa `timeout`, oppure il CLI
  `zeshij` da fuori Zellij: con la sua sessione ponte la pipe ha sempre un client.
- **Pipe simultanee e path relativi.** Le pipe che arrivano mentre l'istanza nascosta si
  avvia vanno tutte a quell'istanza, che ha la cartella della prima pipe. `mkdir`, `root`,
  `connect -r` e `preview` rifiutano allora un path relativo delle pipe successive; `connect .` lo risolverebbe nella
  cartella della prima pipe. Negli script paralleli usa path assoluti (`"mkdir $PWD/x"`).
- **Sessioni EXITED.** Una sessione diventa EXITED solo dopo un quit (`Ctrl q`) o un crash, e
  solo se Zellij ha già salvato il suo layout (ogni 60 s di default,
  `serialization_interval`). Il kill (`ctrl+x`) la cancella per sempre, come in tmux.
- **Swap layout.** Le sessioni create con startup command o finestre usano un layout generato,
  senza gli swap layout del tuo `default_layout`.
- **Più client nella stessa sessione.** Con la pipe, Zellij sceglie il client da spostare
  (comportamento non verificato con più client).
- **Storico.** `last` e l'ordine delle sessioni usano `/cache/history` del plugin: le sessioni
  cambiate senza zeshij non entrano nello storico.
- **Layout da path.** zeshij controlla i nomi dei layout, non i path: se il file di
  `[[session]] layout = "~/…/x.kdl"` non esiste o non è valido, Zellij crea la sessione con
  il suo layout di default, senza errore.
- **CLI di Zellij in sequenza rapida.** Ogni tanto (2 volte su 340 chiamate nelle prove) la
  CLI di Zellij risponde `There is no active session!` e non manda la pipe. La chiamata
  successiva funziona: negli script ripeti il comando. Il CLI `zeshij` lo ripete da solo, fino
  a 2 volte.
- **Primo secondo di una sessione.** Zellij scrive i dati della sessione corrente circa un
  secondo dopo l'avvio. `connect`, `preview` e `list` con i layout aspettano quei dati, al
  massimo 2 s, perché servono i tuoi layout; gli altri comandi rispondono subito, e in quel
  momento la lista può non avere la sessione corrente. Per il CLI fuori da Zellij la sessione
  ponte è sempre nuova: questi comandi costano circa 1 s, gli altri circa 0,15 s.
- **Sessione appena nata.** In Zellij 0.45.1 (non in 0.46.0) un comando `zellij` lanciato
  nell'istante in cui nasce una sessione può farne andare in panic il server: la sessione non
  parte e il suo terminale resta vuoto. Il CLI `zeshij` aspetta che le sessioni nuove abbiano
  almeno 300 ms prima di ogni sua chiamata; altri script che chiamano `zellij` in quel momento
  possono ancora causarlo.
- **CLI fuori da Zellij.** Ogni comando apre e chiude una sessione ponte: le shell del tuo
  `default_layout` partono e si chiudono, e un plugin che mostra le sessioni (per esempio una
  barra delle sessioni) può vederla per un attimo. `root` senza path non funziona fuori da
  Zellij, perché non c'è una sessione corrente.

## Sviluppo e test

```sh
cargo test                       # test nativi di tutti i moduli (le API di Zellij sono stub)
cargo clippy --all-targets
cargo wasm                       # build del plugin
cargo test -p zeshij-cli         # test del CLI, anche con un `zellij` finto nel PATH
cargo clippy --workspace --all-targets
```

Struttura: `src/app.rs` è una macchina a stati pura (input → lista di `Effect`), testata in
nativo; `src/main.rs` è il guscio che esegue gli `Effect` con le API di `zellij-tile`. Gli altri
moduli (`config`, `sources`, `naming`, `layout`, `matcher`, `ui`, `history`, `paths`) portano
la logica di sesh, con i test di sesh dove esistono.

`scripts/zt.sh` avvia Zellij dentro un server tmux dedicato, con socket, cache, config, layout
e database zoxide isolati in `~/.claude/tmp/zt`: i test dal vivo non toccano le tue sessioni né
la tua config.

```sh
scripts/zt.sh fixtures           # directory, repository git, zeshij.toml e zoxide di test
scripts/zt.sh start zt-a         # Zellij nella sessione zt-a (zeshij su Alt s)
scripts/zt.sh keys M-s           # tasti con la sintassi di tmux send-keys
scripts/zt.sh grant              # accetta i permessi
scripts/zt.sh screen             # schermo attuale
scripts/zt.sh pipe zt-a "list -tH"
scripts/zt.sh cli list -c        # il CLI fuori da Zellij, nella sessione tmux `c`
ZT_TARGET=c scripts/zt.sh screen # schermo del CLI; i byte grezzi sono in ~/.claude/tmp/zt/cli.raw
scripts/zt.sh stop zt-a          # chiude le sessioni e il server tmux
```

Ogni server Zellij tiene in cache il modulo WASM: dopo `cargo wasm` apri una sessione nuova (o
usa `zellij action start-or-reload-plugin`).

La storia del progetto è in `PLAN.md` (piano e scenari di test), `RIPRESA.md` (punto di
ripresa) e `memorie/` (decisioni, problemi, test, reference su sesh e sulle API di Zellij).

## Crediti

zeshij è un porting di [sesh](https://github.com/joshmedeski/sesh) di Josh Medeski (licenza MIT).
Il filtro fuzzy usa [fuzzy-matcher](https://crates.io/crates/fuzzy-matcher) (algoritmo di skim).

## Licenza

MIT, come sesh: vedi [LICENSE](LICENSE). Il file conserva il copyright di sesh
(`Copyright (c) 2023 Josh Medeski`), perché zeshij porta in Rust la sua logica e i suoi test.
