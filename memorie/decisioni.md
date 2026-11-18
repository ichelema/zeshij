# Decisioni

Formato: una decisione per sezione, con ID progressivo `Dn`: contesto, decisione, motivazione,
alternative scartate, conseguenze.

## D1 — Repository git locale

- **Contesto**: la cartella del progetto non era un repository git.
- **Decisione**: `git init -b main`; `upstream/` (clone di sesh) e `target/` sono ignorati.
- **Motivazione**: lavoro autonomo e lungo: serve poter tornare indietro e isolare gli agenti
  in worktree. Nessun remote: i commit restano locali.
- **Alternative scartate**: submodule per sesh (inutile: sesh è solo un riferimento in lettura).

## D2 — Budget agenti

- **Contesto**: l'utente ha fissato un massimo di 20 agenti.
- **Decisione**: interpreto il limite come **totale** sull'intero progetto (lettura più
  prudente). Il contatore è in [RIPRESA.md](../RIPRESA.md).
- **Conseguenze**: workflow piccoli e mirati; le parti molto accoppiate (macchina a stati del
  picker, API `pipe`) le scrive l'orchestratore.

## D3 — Lingua della documentazione

- **Decisione**: memorie, PLAN, RIPRESA e README in italiano, come le richieste dell'utente.
  Identificatori e nomi tecnici restano in inglese.

## D4 — zellij-mcp-server non usato

- **Contesto**: l'utente ha proposto https://github.com/GitJuhb/zellij-mcp-server.
- **Decisione**: non lo installo.
- **Motivazione**: è un wrapper TypeScript della CLI `zellij`, che uso già direttamente con le
  funzioni della 0.45.1 (`dump-screen --pane-id`, `send-keys`, `subscribe`); ultimo push
  2025-08-17 (prima della 0.45); nessuna licenza; richiede config MCP e riavvio della sessione.
  Non risolve il limite reale dei test: serve un client collegato alla sessione (`tmux`).
- **Rivedi se**: la CLI diretta non basta a leggere lo schermo dei pannelli plugin.

## D5 — Setup del crate

- **Decisione**: crate binario `zesh` (edition 2024), `zellij-tile = "=0.45.1"` (stessa versione
  di Zellij installato). Nessun target di default in `.cargo/config.toml`: `cargo test` gira in
  nativo; la build del plugin usa l'alias `cargo wasm` (`build --release --target wasm32-wasip1`).
- **Dipendenze**: `serde` + `toml` (sesh.toml), `fuzzy-matcher` 0.3.7 senza default features
  (la stessa scelta del session-manager di Zellij), `unicode-width` (troncamento delle righe).
- **Alternative scartate**: `[build] target = "wasm32-wasip1"` come nell'esempio ufficiale:
  obbliga a passare il target host a ogni `cargo test`.
- **Profilo release**: `lto`, `strip`, `codegen-units = 1`, come Zellij.

## D6 — Harness per i test dal vivo

- **Decisione**: `scripts/zt.sh` avvia zellij dentro un server tmux dedicato (`tmux -L zesh-test`)
  con ambiente isolato: `ZELLIJ_SOCKET_DIR`, `XDG_CACHE_HOME` (permessi, resurrezione),
  `ZELLIJ_CONFIG_DIR` (config minima) e `TMPDIR` (log) sotto `~/.claude/tmp/zt`.
- **Motivazione**: un client reale serve per provare `switch_session`; tmux legge lo schermo
  (`capture-pane`) e invia tasti (`send-keys`). L'isolamento impedisce di vedere o toccare le
  sessioni dell'utente.
- **Vincolo**: base path corta, perché il path di un socket Unix ha al massimo 108 byte
  (`zellij-utils/src/consts.rs:329`); la scratchpad della sessione è troppo lunga.
- **Alternative scartate**: zellij-mcp-server (D4); sessioni in background (nessun client);
  pexpect+pyte (emulazione parziale del terminale).

## D7 — Creazione di una nuova sessione: layout KDL generato

- **Decisione**: le sessioni nuove nascono con
  `switch_session_with_layout(Some(nome), LayoutInfo::Stringified(kdl), cwd)`. Il KDL contiene
  le tab (window di sesh) e lo startup command come
  `pane command="$SHELL" { args "-ic" "<cmd>; exec $SHELL" }`.
- **Prove**: esperimento E2 (test.md): sessione creata, client spostato, cwd applicata, tab
  `main` e `second` create, startup command eseguito, shell interattiva dopo il comando.
- **Alternative scartate**: `switch_session_with_cwd` + comandi digitati dopo (nessuna API per
  scrivere in un'altra sessione); CLI `attach --create-background` + `write-chars` (P5).
- **Chiusi con E6**: (1) `default_tab_template` con `zellij:tab-bar` e `zellij:status-bar`
  nel KDL generato dà una sessione con le barre (E6c); (2) la cwd assoluta va scritta nel KDL
  (`layout { cwd "…" … }`): non passa da `translate_plugin_path` e vince sulla cwd dell'API
  (E6a, E6b); (3) ordine: prima `switch_session_with_layout`, poi `close_self()`: il cambio
  avviene e il pannello del plugin si chiude nella sessione di partenza (E6c).
- **Aperto per la Fase 2**: shell senza `-i -c` (nushell); template delle barre configurabile
  (default, compact, file dell'utente).
- **Corollario**: chiamare `close_self()` prima di cambiare sessione. In E5 la sessione
  resuscitata conteneva il pannello floating del plugin aperto al momento del kill.

## D8 — Storico delle sessioni (per `last`) in `/cache`

- **Fatti** (sorgente v0.45.1): il WASI monta sempre `/host`, `/data`, `/cache`, `/tmp`, senza
  permessi (`zellij-server/src/plugins/plugin_loader.rs:420-447`).
  `/data` = `~/.cache/zellij/<uuid sessione>/<url plugin>/<plugin_id>-<client_id>`: una sola
  istanza e una sola sessione, rimossa allo scaricamento del plugin
  (`wasm_bridge.rs:125-129`, `wasm_bridge.rs:546`); la doc dice "condivisa", il codice no.
  `/cache` = `~/.cache/zellij/<url plugin>/plugin_cache`: persistente, comune a tutte le
  sessioni e istanze con lo stesso URL, mai rimossa (`wasm_bridge.rs:130-134`).
- **Decisione**: lo storico delle sessioni visitate sta in `/cache/history` (lettura e scrittura
  con `std::fs`, nessun permesso aggiuntivo).
- **Limite**: lo storico è legato all'URL del plugin: due URL diversi (path diverso, alias)
  hanno storici separati. `last` vede solo i cambi di sessione fatti con zesh.

## D9 — Nucleo puro e guscio sottile

- **Contesto**: in nativo le API di `zellij-tile` che leggono una risposta (`get_session_list`,
  `kill_sessions`, `delete_dead_session`, …) bloccano o vanno in panic; i test dal vivo sono lenti.
- **Decisione**: tutta la logica sta in `App` (`src/app.rs`) e nei moduli puri. `App` riceve input
  già convertiti e restituisce una lista di `Effect`; solo `src/main.rs` chiama le API e
  reimmette le risposte sincrone come input.
- **Motivazione**: connect, last, rimozione, pipe e render si provano con `cargo test`, senza Zellij.
- **Conseguenze**: i test dal vivo (Fase 4) controllano solo il guscio e l'integrazione reale.

## D10 — Nomi delle sessioni Zellij

- **Contesto**: con `/` nel nome `switch_session*` non fa nulla e il plugin non riceve errori;
  con un nome vuoto, `.`, `..` o troppo lungo per il socket il client esce da Zellij
  (architettura.md §2, V1–V2). I nomi di sesh contengono `/` quando `dir_length > 1` o con il
  namer git (`repo/sottocartella`).
- **Decisione**: ogni nome che diventa sessione passa da `naming::zellij_session_name`: `/` →
  `session_separator` (default `∕`, U+2215 DIVISION SLASH, simile a `/` a schermo), trim, rifiuto
  di vuoto, `.` e `..`, troncamento al budget in byte su confine di carattere. Budget e cartella
  del socket in architettura.md §7.
- **Alternative scartate**: `_` come separatore (collide con `convert_to_valid_name`: `a.b` e
  `a/b` diventano entrambi `a_b`); rifiutare i nomi con `/` (rompe `dir_length > 1` e il namer git).
- **Limite**: due path lunghi diversi possono dare lo stesso nome troncato.

## D11 — Sessioni EXITED e ordine delle sessioni

- **Decisione**: le sessioni EXITED (resurrectable) fanno parte della sorgente `zellij` (alias
  `tmux` in `sort_order`), dopo le vive, con icona `dead` (default: icona zellij in grigio,
  colore 90). Nel dedup valgono come le vive (livello 0). Ordine delle vive: la sessione
  corrente, poi lo storico di zesh (`/cache/history`), poi età crescente (`creation_time` è
  un'età: la sessione più giovane prima). Ordine delle EXITED: età crescente.
- **Motivazione**: `switch_session` resuscita una sessione EXITED, quindi per l'utente è una
  sessione raggiungibile. Zellij non espone `last_attached`.

## D12 — Creazione: cwd semplice o layout generato

- **Contesto**: D7 ha provato il layout KDL generato. Senza layout nella richiesta, una sessione
  nuova usa il layout con cui è partito il client, cioè di solito il `default_layout`
  dell'utente con i suoi swap layout (`src/commands.rs:642-855`).
- **Decisione**: `layout::creation_plan` restituisce `None` (→ `switch_session_with_cwd`) quando
  non ci sono startup command né finestre e il path non inizia con `/host`, `/data`, `/cache` o
  `/tmp` (confronto per componenti, come `translate_plugin_path`). Negli altri casi genera il KDL
  di architettura.md §8 (cwd nel KDL, template delle barre, una tab per finestra).
- **Shell**: `ModeInfo.shell`, poi `$SHELL`, poi `sh`. Per sh/bash/zsh/ksh/mksh/dash/fish il
  comando è `<shell> -ic "<cmd>⏎exec <shell>"`: carica alias e funzioni dell'utente come il
  `send-keys` di sesh. Per nushell `nu -e "<cmd>"`; per le altre shell (xonsh, …)
  `sh -c "<cmd>⏎exec <shell>"`.
- **Aggiornamento F3.6**: il separatore è un a capo e non `; ` (con `;` si rompono `cmd &`, un
  `# commento` finale, un a capo finale e gli heredoc). Il parser KDL passa `cwd` e `command` a
  `shellexpand`: `layout.rs` scrive `$` come `$$`, quindi i path con `$` funzionano (V5 risolto).
- **Limite**: le sessioni con startup command o finestre non hanno gli swap layout del
  `default_layout`.

## D13 — Lettura di sesh.toml

- **Decisione**: il plugin legge `sesh.toml` con `run_command(["sh","-c","cat -- \"$1\"","sh",path])`
  (il WASI non vede i file dell'host). Gli import si leggono tutti con un secondo comando che
  stampa ogni file preceduto dal suo path, separati da `\0`. I path degli import relativi sono
  relativi alla cartella del file di config (il plugin non ha una cwd utile).
- **Errori**: file assente = config vuota senza messaggio; TOML non valido o regex non valida =
  messaggio nel picker e lista senza la parte di config. Le chiavi di sesh non supportate
  (tmux, tmuxinator, terminal, …) sono ignorate senza errore; `strict_mode` è ignorato.
- **Alternative scartate**: `FullHdAccess` (non dà comunque accesso ai path assoluti dell'host).

## D14 — Perimetro e uso degli agenti

- **Perimetro**: MVP, estensioni ed esclusioni in architettura.md §1.
- **Agenti** (budget D2, 4 usati in Fase 1): 1 critica avversaria dell'architettura (Fase 2);
  5 implementatori in worktree separati, un modulo ciascuno (Fase 3: naming, sources, layout,
  matcher, ui); 3 revisori avversari (Fase 6). Totale previsto 13, riserva 7.
- **Scritti dall'orchestratore**: `config.rs`, `paths.rs`, `history.rs`, `app.rs`, `main.rs`,
  l'harness e il README: sono i punti di integrazione o dipendono da tutto il resto.

## D15 — Protocollo della pipe e ordine degli effetti

- **Contesto**: critica F1 e F3, controllate nel sorgente: una pipe che lancia zesh arriva
  prima dei permessi (`wasm_bridge.rs:1198-1200`, `:1504-1535`); la pipe CLI si sblocca al
  ritorno di `pipe()` salvo blocco esplicito, e una pipe bloccata non si sblocca più se il plugin
  si scarica (`plugins/pipes.rs:122-136`); con stdin non terminale la CLI manda un
  `payload None` dopo lo sblocco (`cli_client.rs:136-160`).
- **Decisione**: comandi della pipe in coda finché `App` non è pronta; `block_cli_pipe_input`
  in `pipe()`, poi sempre output + sblocco prima di `Switch`/`Create`/`Close`; messaggi
  successivi con lo stesso pipe id ignorati; un'istanza il cui primo input è un `payload None`
  si chiude subito (altrimenti resterebbe aperta nella sessione lasciata).
- **Ordine degli effetti**: `RecordHistory` → `RecordPath` → `zoxide add` → `CliOutput` →
  `CliUnblock` → `Switch`/`Create` → `Close` (architettura.md §5).

## D16 — Timer senza orologio

- **Contesto**: `Timer(elapsed)` porta il tempo misurato e i timer non si cancellano
  (`zellij_exports.rs:2481-2503`); servono refresh (1 s), auto-connect (default 150 ms) e
  debounce della preview (60 ms).
- **Decisione**: `App` tiene i timer in attesa `(durata, scopo)` e attribuisce ogni `Timer` al
  timer con la durata più lunga ≤ `elapsed` (a parità il più vecchio); un solo refresh armato;
  auto-connect e preview con numero di sequenza. Logica pura e testabile.
- **Alternativa scartata**: `std::time::Instant` nel guscio (non provato nel WASI di Zellij).

## D17 — Path delle sessioni create da zesh

- **Contesto**: Zellij non espone la cartella di una sessione (critica F7): senza path non
  funzionano il dedup zoxide/sessione, la preview col path e lo `zoxide add` al riconnettersi.
- **Decisione**: alla creazione zesh scrive `nome\tpath` in `/cache/paths` (stesso meccanismo
  atomico dello storico, max 200 righe). Vale solo per le sessioni create da zesh.

## D18 — Correzioni dai test dal vivo (F4)

- **Contesto**: gli scenari S1–S14 con `scripts/zt.sh` hanno mostrato quattro problemi di uso
  reale che i test unitari non vedevano.
- **Decisioni**:
  1. `tab` apre e chiude la preview; `ctrl+o` resta (P10). La riga di aiuto mostra `tab preview`.
  2. Se il pannello è più stretto di `[tui] preview_min_width` (default 100, come sesh),
     `tab` mostra `Preview needs a pane at least N columns wide` invece di non fare niente. Il
     default resta quello di sesh: il pannello flottante di Zellij è largo metà schermo, e il
     README indica l'opzione.
  3. Finché l'utente non preme un tasto, il cursore resta sulla prima riga: le sorgenti
     arrivano in ordine variabile, e seguire la voce selezionata spostava il cursore.
  4. Se il riquadro di conferma non entra nel pannello, la domanda va su una riga sola nella
     riga di stato (`Kill session? <nome> (y/n)`); i tasti restano gli stessi.
- **Conseguenze**: test `tab_and_ctrl_o_toggle_the_preview`,
  `cursor_stays_on_top_while_sources_arrive` (fallisce senza il fix) e asserzione in
  `render_fits_any_pane` (la domanda è sempre visibile).

## D19 — Esito della review avversaria (F6)

- **Contesto**: 3 revisori in sola lettura (fedeltà a sesh; Zellij e sicurezza; UI e
  prestazioni), 15 finding: 3 di gravità media, 12 bassa. Ognuno riprodotto con un test che
  falliva prima del fix.
- **Decisioni**:
  1. `Config::finalize` toglie i `[[session]]` senza `name` e, per nome ripetuto, mette l'ultimo
     blocco al posto del primo; per le `[[window]]` ripetute vince l'ultima (sesh usa mappe per
     nome). La validazione degli alias resta su tutti i blocchi, come `validateAliases`.
  2. Una finestra non definita ferma la creazione come in sesh: restano le finestre precedenti,
     lo startup command non parte (`window_specs` restituisce le finestre e l'errore).
  3. Un target relativo (`connect .`) prende il path assoluto della sonda (`pwd -P`).
  4. `close()` annulla la sonda pendente: un risultato tardivo non sposta più il client.
  5. Il messaggio EOF con `--name connect` (`payload None`) non è un comando; `--name last`
     senza payload resta un comando (è l'unico messaggio che la CLI manda). Un'istanza si chiude
     per un EOF solo se non ha altro lavoro.
  6. `answer()` chiude l'istanza della pipe solo con la coda vuota: una richiesta fallita non
     risponde più `zesh: closed` alle altre.
  7. Default `zoxide query -- {}`, `zoxide add -- {}`, `zoxide remove -- {}`; della query si usa
     la prima riga non vuota.
  8. `build_entries` indicizza alias e icone delle `[[session]]` una volta (`Lookups`): da
     24–26 ms a 0,88 ms nativi con 2000 voci e 100 icone con path.
  9. Incolla: evento `PastedText` → `App::on_paste` (prima l'incolla non faceva niente).
  10. Salto con cifra e auto-connect usano la stessa guardia di `Enter` (`can_connect`).
  11. Prompt: prompt, placeholder e query passano da `ui::visible`; una query lunga mostra la
      coda con `…` e il cursore.
  12. Preview: si tengono al massimo 500 righe di 4096 byte.
- **Respinto**: U5 (un solo `SkimMatcherV2` per tutti i candidati). Prova: dopo `oAA-A`, il
  matcher condiviso dà per `bAaAA` punteggio 40 e posizioni [3, 4], quello nuovo 39 e [1, 2]
  (fuzzy-matcher 0.3.7). Il costo per tasto resta 1,6–2,1 ms nativi su 2150 voci.

## D20 — Preview di una sessione viva: lo schermo del pannello attivo (F5.3)

- **Contesto**: sesh mostra `tmux capture-pane -e -p -t <sessione>` (`previewer/tmux.go`),
  cioè il pannello attivo della finestra attiva. zesh mostrava solo nome, path e tab.
- **Decisione**: `zellij -s <sessione> action dump-screen --pane-id terminal_<id> --ansi`
  (stdout, funziona anche senza client). Il guscio sceglie il pannello da `SessionInfo`
  (`capture_pane` in `main.rs`): tab attiva, altrimenti la prima tab; nella tab il terminale in
  focus (prima quello flottante se i flottanti sono visibili), altrimenti il primo terminale
  affiancato. I plugin sono esclusi (zesh stesso è spesso in focus). Se la cattura fallisce o è
  vuota, la preview mostra la scheda di prima (nome, path, tab).
- **Fatti** (P16): una tab è `active` solo se un client la guarda (`screen.rs:5263`); senza
  client ogni tab conserva il suo pannello `is_focused`; chi si attacca arriva sull'ultima tab
  usata (`global_last_active_tab_id`, `screen.rs:5059`), che `SessionInfo` non espone.
- **Limite**: per una sessione staccata con più tab la preview mostra la prima tab, non
  l'ultima usata.
- **Scartato**: `dump-screen` senza `--pane-id` (sceglie il focus di un client, che una
  sessione staccata non ha); aggiornare la preview ogni secondo (sesh la calcola solo quando
  cambia la selezione).

## D21 — Layout di Zellij come analogo di tmuxinator (F5.4)

- **Contesto**: sesh ha la sorgente `tmuxinator` (`tmuxinator list -n`, solo nomi; connect =
  `tmuxinator start <nome>` + attach; livello 1 del dedup per nome contro tmux; niente
  `zoxide add`) e la chiave `[[session]] tmuxinator` (usata come startup command). In Zellij
  l'equivalente di un progetto tmuxinator è un layout.
- **Decisioni**:
  1. Sorgente `layout` (`Source::Layout`): i layout dell'utente (`LayoutInfo::File`) di
     `available_layouts` della sessione corrente (in memoria, con le tab). I built-in non
     entrano nella lista: servono solo per controllare i nomi. Nomi in `sort_order`, `sources`
     e `[icons]`: `layout` o `tmuxinator`; flag di `list`: `-T`, `--tmuxinator`, `--layout`.
     Attiva di default, come in sesh. Glifo di default quello di tmuxinator (U+EBEB, giallo).
  2. Connect di un layout: sessione viva o EXITED con quel nome → switch; altrimenti
     `switch_session_with_layout(nome, LayoutInfo::File(layout), cwd = home)`. Niente
     `/cache/paths` e niente `zoxide add` (sesh `AddToZoxide: false`). Nella catena della pipe
     il layout viene dopo le sessioni e prima dei `[[session]]`, come in sesh.
  3. `[[session]] layout = "<nome o path>"`: la sessione nasce da quel layout, con cwd = path
     della sessione; `startup_command` e `windows` sono ignorati. `--args command=` vince sul
     layout (come sullo startup command). Un nome senza `/` deve essere in
     `available_layouts` (anche built-in), altrimenti errore `unknown layout`; un path non si
     controlla (`~` e `$VAR` espansi).
  4. `ctrl+x` su un layout: rifiutato come per i `[[session]]` (sesh: "describes a session
     that might exist").
  5. Preview di un layout: nome e tab del layout (metadati di Zellij).
- **Scartato**: listare anche i built-in (`default`, `compact`… non sono progetti);
  `[default_session] layout` e `[[wildcard]] layout` (sesh legge `tmuxinator` solo dai
  `[[session]]`).

## D22 — Esito della review di F5.3–F5.4 (F6 bis)

- **Contesto**: 2 revisori in sola lettura (API Zellij e robustezza; fedeltà a sesh e macchina a
  stati), 6 finding (2 media, 4 bassa), tutti confermati nel sorgente; nessun file scritto nel
  repository (P15 rispettato).
- **Decisioni**:
  1. Un layout built-in va a Zellij come `LayoutInfo::BuiltIn` (`CreateFromLayout.builtin`):
     `apply_layout_dir` (`zellij-server/src/lib.rs:1669`, `data.rs:3015`) unisce la cartella dei
     layout al nome di un `File`, e il ripiego sui built-in confronta il path intero. Un file
     dell'utente con lo stesso nome vince, come nella lista di Zellij.
  2. Prima che Zellij scriva i dati della sessione corrente (primo secondo, P18) la lista dei
     layout è vuota: i 5 nomi built-in di Zellij 0.45.1 sono fissi in `ZELLIJ_BUILTIN_LAYOUTS`;
     gli altri nomi passano senza controllo, come file.
  3. Nome di layout: prima `~`/`$VAR` espansi, poi il suffisso `.kdl` tolto, poi il controllo.
  4. Layout con cwd sotto `/host`, `/data`, `/cache` o `/tmp`: rifiutato con un messaggio.
     `switch_session_with_layout` passa la cwd da `translate_plugin_path`
     (`zellij_exports.rs:142-157`) e un file di layout non può portarla nel KDL (V4).
  5. Le righe layout prendono alias e `alias_auto_connect` del `[[session]]` con lo stesso nome
     (sesh `aliasByName[item.name]`, `picker/tui.go:374-377`).
  6. Preview per nome come sesh (`previewer/previewer.go`: prima la strategia tmux, per ogni
     riga): una riga config o layout con il nome di una sessione viva mostra lo schermo di quella
     sessione.
  7. Un file di layout che non esiste o non è valido: Zellij crea la sessione con il suo layout
     di default, senza errore (`cli_assets.rs:80-86`); zesh non controlla i path, il README lo
     dice.

## D23 — `mkdir`, `list -b`, `list --json`, `list --format`, `--switch` (Fase 8)

- **Contesto**: l'utente ha chiesto di portare 4 voci escluse alla Fase 2 (`mkdir`, `list -b`,
  `list --json`, `list --format`) e ha confermato `-s`/`--switch` senza effetto. Il payload di
  `zellij pipe` è un solo argomento (P19): flag e valori arrivano in una sola stringa.
- **Decisioni**:
  1. `mkdir <path>` (sesh `mkdirer.Mkdir`): `~`/`$VAR` espansi, `mkdir -p -- <path>` con
     `run_command`, poi la catena di `connect` sul path (come sesh `Connect(expandedPath)`).
     Errore = prima riga dello stderr di `mkdir`. Un path relativo vale per la cartella della
     shell che lancia la pipe: `zellij pipe` passa `get_current_dir()` come cwd del plugin
     (`zellij-utils actions.rs:1953`), e `mkdir` e la sonda girano lì. `--args command=` come
     per `connect`.
  2. `-s`/`--switch` su `connect` e `mkdir`: parole tolte dal target. La pipe sposta sempre il
     client, quindi il flag non cambia nulla.
  3. `list -b`/`--blacklisted`: tiene solo le voci in blacklist (sesh `lister/list.go:112-125`,
     `isBlacklisted == opts.Blacklisted`), prima di `-H` e `-d` come sesh.
  4. `list -j`/`--json`: un array JSON su una riga, con le chiavi di `model.SeshSession` nello
     stesso ordine (Go `json.Marshal`, senza tag). Valori come sesh `lister.resolve` +
     `applyFallbacks` (`lister/format.go:78-149`): startup, preview, finestre e
     `DisableStartupCommand` con i fallback di `[[wildcard]]` e `[default_session]` solo per
     config e zoxide, valori grezzi (`{}` non sostituito, preview vuota se non configurata),
     `WindowConfigs` con le finestre note (le sconosciute saltate, come `windowConfigs`),
     `Wildcard` per ogni voce con un path, `Icon` = icona personalizzata o vuota. Mappatura
     Zellij: `Src` = sorgente di zesh (`zellij`, `dead`, `config`, `layout`, `zoxide`),
     `Attached` = client connessi, `Windows` = numero di tab, `TmuxWindows` = tab
     (`Name`, `Path` vuoto, `Index` = posizione, `Active`). In più la chiave `Layout`
     (`[[session]] layout`, o il nome della riga layout); un layout salta il fallback dello
     startup come `Tmuxinator` in sesh. Sempre vuoti o `null`: `Tmuxinator`, `Tmuxp`,
     `Worktree`, `Created`, `LastAttached`, `Activity`, `Alerts`. Stringhe con l'escape di Go
     (`<`, `>`, `&`, U+2028, U+2029 come `\u…`); punteggio non finito = `null` (Go fallirebbe).
     Con `--json` icone e formato non si applicano (sesh `Format` esce prima).
  5. `list --format <fmt>` (sesh `formatter.Format`): `{fg:COLORE}` e `{/fg}` resi prima dei
     segnaposto, poi `{name}` (con il glifo se `-i`), `{session}`, `{source}`, `{path}`,
     `{active_window_name}` (tab attiva, solo sessioni vive; vuoto senza client) e
     `{active_window_name_prefix}` in un solo passaggio (Go `strings.NewReplacer`: un valore non
     viene sostituito di nuovo). Errori di sesh: colore sconosciuto o vuoto, token non chiuso;
     il formato si controlla anche con la lista vuota. `--format` prende il resto del payload
     (va per ultimo; una coppia di virgolette esterne viene tolta), `--format=<fmt>` uguale.
     `--format` con `--json`: errore `--format cannot be used with --json`.
- **Scartato**: `-n/--no-color` e `--icons-exclude` (non chiesti); un tokenizer con le
  virgolette per tutto il payload (il resto del payload basta e non ha regole di escape);
  riempire `Created` (Zellij dà un'età, servirebbero ora corrente e fuso orario); `serde_json`
  (nuova dipendenza, e non fa l'escape HTML di Go).

## D24 — Esito della review della Fase 8 (F8.7)

- **Contesto**: 2 revisori in sola lettura (R6 fedeltà a sesh e README; R7 robustezza e
  macchina a stati), 3 finding di gravità bassa, tutti confermati nel sorgente; nessun finding
  alto o medio, nessun file scritto nel repository. Una nota di R7 che senza Zellij non si
  poteva dimostrare (pipe simultanee) è stata provata dal vivo: P20.
- **Decisioni**:
  1. R6-1: con `[tui] show_windows` le righe `zellij` del JSON hanno `WindowNames` = tab della
     sessione viva (sesh `attachWindowNames`, `lister/tmux.go:87-103`), senza `WindowConfigs`.
  2. R6-2: nel JSON `Alias` e `AliasAutoConnect` sono vuoti sulle righe `layout` (sesh
     `resolve` li mette solo su tmux e config, `lister/format.go:109-114`); il picker li mostra
     ancora (D22.5).
  3. R7-1: `--format=` e `--format ''` sono un modello vuoto, con una riga vuota per voce
     (cobra: flag `Changed` con valore vuoto); solo `--format` senza nulla dopo dà
     `flag needs an argument: --format`. Con una sola voce la riga vuota non si vede: `reply`
     non distingue un testo vuoto da una lista vuota.
  4. P20: `mkdir` e `root` rifiutano un path relativo da una pipe CLI diversa dalla prima
     dell'istanza (`App.launcher`). `connect` resta com'è (catena di sesh, prima il nome) e il
     README lo dice.
- **Scartato**: per `connect`, saltare la sonda dei path relativi nelle pipe successive
  (cambierebbe la catena di sesh solo in quel caso, e il nome resta il primo controllo).

## D25 — Nome `zeshij`, licenza MIT, remote GitHub privato (Fase 9)

- **Contesto**: risposta dell'utente alle domande aperte di F7: "cambiamo nome in zeshij se
  disponibile aggiungi licenza MIT con il copyright di sesh, si remote Github privato per ora".
  Il nome `zesh` era già usato da `roberte777/zesh` (prior-art.md).
- **Controllo del nome** (2026-10-22): ricerca di repository GitHub `zeshij` → 0 risultati;
  `https://crates.io/api/v1/crates/zeshij` → 404; ricerca web senza corrispondenze esatte. Nomi
  vicini: `zesh` (roberte777, crate su lib.rs) e `zeshion` (AUR).
- **Decisioni**:
  1. `zeshij` è il nome del crate, del file `zeshij.wasm`, dell'alias del plugin e del titolo
     del pannello. Cambiano anche il prefisso degli errori (`zeshij:`), la chiave ctx
     `"zeshij"` dei comandi e il socket tmux di test (`zeshij-test`).
  2. La cartella locale resta `/mnt/data/Sviluppo/Progetti/zesh`: il nome della cartella entra
     nei path di Claude Code (progetto, scratchpad, transcript) e in RIPRESA.md.
  3. I registri storici (`lavoro-svolto.md`, `task.md`, `test.md`, `problemi.md`,
     `decisioni.md` fino a D24) e le reference di F1 tengono `zesh`: descrivono il lavoro fatto
     con quel nome. `prior-art.md` cita `roberte777/zesh`, un altro progetto. Cambiano solo i
     documenti vivi: `architettura.md`, titolo di `PLAN.md`, `INDEX.md`, `RIPRESA.md`.
  4. `LICENSE` ha il testo MIT di sesh, identico (controllo con `diff` su
     `upstream/sesh/LICENSE`), con due righe di copyright: `Copyright (c) 2023 Josh Medeski`
     (da sesh) e `Copyright (c) 2026 ichelema` (`git config user.name`). `Cargo.toml` ha
     `license = "MIT"`.
  5. Remote: `origin` = `https://github.com/ichelema/zeshij` (privato, creato con
     `gh repo create zeshij --private --source=. --remote=origin`), branch `main`.
- **Conseguenze**: `/cache` è `ZELLIJ_CACHE_DIR/<URL del plugin>/plugin_cache`
  (`wasm_bridge.rs:130-134` di Zellij 0.45.1). Con `zeshij.wasm` la cartella `/cache` (storico
  di `last`, path delle sessioni) riparte vuota, e il permesso va concesso di nuovo (visto dal
  vivo nell'ambiente isolato). Nella config Zellij dell'utente cambiano l'alias e il path del
  `.wasm`.
- **Scartato**: rinominare la cartella locale (punto 2); alias `zesh` per compatibilità (nessun
  utente esterno).

## D26 — `connect -r`/`--root` (Fase 10)

- **Contesto**: dopo la tabella delle voci di sesh non portate, l'utente ha chiesto "porta
  connect -r". sesh (`seshcli/connect.go:36-47`): se `RootDir(name)` trova una root, `name`
  diventa la root; poi `RemoveIcon` e la catena di `connect`. `RootDir` (`dir/dir.go:43-89`):
  se `git -C <path> rev-parse --git-common-dir` finisce con `/.bare`, la root è
  `<top>/<elemento 1 di path senza <top>>`; altrimenti `git rev-parse --show-toplevel`. sesh non
  ha test per `RootDir` né per `--root`.
- **Decisioni**:
  1. Nessun comando nuovo: `naming::root_dir` usa la probe che c'è già. Il layout bare si
     riconosce dalla prima voce del porcelain (`worktree <top>/.bare` con `bare`). La prova con
     git (test.md, 2026-10-22) dà lo stesso path di `--git-common-dir`, anche passando da un link
     simbolico.
  2. zeshij cerca la root nel path risolto (`pwd -P`), non nell'argomento. Quindi `.` e i path
     relativi funzionano anche nel layout bare, e un worktree fuori da `<top>` prende la sua top
     level. La cartella `<top>` non ha root: lì sesh fa `Split("", "/")[1]` e va in panic. Un
     repository normale con la git dir chiamata `.bare` prende la top level; sesh lo tratta come
     bare.
  3. zeshij toglie l'icona di `list -i` prima di cercare la root. In sesh `RootDir` riceve il
     nome con l'icona, non trova la root, e `-r` non ha effetto.
  4. Flag nel payload: `-r`, `--root` e le combinazioni di cobra (`-rs`, `-sr`).
     `without_switch` diventa `without_flags(arg, letters)`: `connect` legge `r` e `s`, `mkdir`
     solo `s`.
  5. Un path relativo da una pipe che non ha avviato l'istanza viene rifiutato, come per `root` e
     `mkdir` (P20). Vale anche per un nome come `work`, perché la probe lo cerca nella cartella
     corrente.
  6. Senza root (il target non è una directory, oppure è fuori da git), la catena parte dal
     target, come in sesh.
- **Scartato**: aggiungere `git rev-parse --git-common-dir` allo script della probe. Cambierebbe
  il formato per tutti i `connect`, con lo stesso risultato nel layout `.bare`.

## D27 — `list -n`/`--no-color` (Fase 11)

- **Contesto**: l'utente ha chiesto "adesso porta anche list -n". In sesh `NoColor` ha tre
  effetti. Con `-i` l'icona è `<glifo> <nome>` senza ANSI (`icon/icon.go:84-89`,
  `AddIconNoColor`). Nel modello di `--format` i token `{fg:…}` vengono controllati ma non
  producono ANSI, e `{/fg}` sparisce (`formatter/formatter.go:35-72`). Con `--json` il formatter
  non gira (`lister/format.go`), quindi `-n` non cambia nulla. Senza `-i` e senza `--format`
  `-n` non ha effetto: "requires --icons" è solo il testo dell'aiuto, non un errore.
- **Decisioni**:
  1. `format::render_colors(format, no_color)` porta `renderColors` con lo stesso parametro: un
     colore sconosciuto o un token non chiuso restano errori anche con `-n`.
  2. `list` legge `-n` e `--no-color`, anche combinato come gli altri flag (`-in`). Con `-i` e
     `-n` il glifo esce senza colore.
  3. `-n` senza `-i` non dà errore, come in sesh.
- **Review** (F11.2, R8): nessun finding alto o medio; 1 finding basso confermato e corretto (il
  commento del test di `render_colors` diceva che zeshij non aveva `--no-color`).

## D28 — `list --icons-exclude` (Fase 12)

- **Contesto**: l'utente ha chiesto "aggiungi il supporto per --icons-exclude". In sesh
  (`seshcli/list.go:43,102`, `formatter/formatter.go:74-81,108-114`) è uno `StringSlice` di
  cobra: valori separati da virgola, flag ripetibile. Con `-i` le righe di una sorgente della
  lista restano senza icona. Il confronto usa `TrimSpace` ed `EqualFold`; un nome sconosciuto
  non fa niente. Con `--json` il formatter non gira.
- **Decisioni**:
  1. I nomi delle sorgenti sono quelli di `[icons]`: `zellij` o `tmux`, `dead`, `config`,
     `zoxide`, `layout` o `tmuxinator`. Il confronto è ASCII senza maiuscole: i nomi sono ASCII,
     quindi equivale a `EqualFold`.
  2. `zellij` e `tmux` escludono anche le sessioni EXITED, come `-t` che le include; in sesh
     `tmux` copre tutte le sessioni del multiplexer. `dead` esclude solo le EXITED.
  3. Forme accettate: `--icons-exclude <v>` e `--icons-exclude=<v>`, con `<v>` separato da
     virgola, anche ripetute. Senza valore: `list: flag needs an argument: --icons-exclude`.
     zeshij divide solo sulle virgole, senza le virgolette CSV di cobra: i nomi non hanno spazi.
  4. Nessun revisore: restano 2 agenti su 20, e test, 2 mutazioni, prove dal vivo e regressioni
     coprono la modifica.

## D29 — `preview <nome>` per la pipe (Fase 13)

- **Contesto**: l'utente ha chiesto "adesso aggiungi il supporto alla preview". sesh `preview`
  (`seshcli/preview.go`, `previewer/*.go`): `ExactArgs(1)`, alias `p`, `-w`/`--watch` e
  `--interval` (500 ms; deve essere > 0 solo con `-w`). Il previewer toglie l'icona e prova 4
  strategie in ordine. Vince il primo output non vuoto; un errore ferma tutto:
  1. sessione tmux (`capture-pane`);
  2. `[[session]] preview_command`, letto dalla config grezza (`FindConfigSession`, senza
     `applyFallbacks`, che vale solo per `list`);
  3. `ls.ListDirectory` sul path della voce di config (`[default_session] preview_command` o
     `ls`);
  4. directory, solo se esiste (`DirectoryStrategy`).
  La watch vale solo per una sessione tmux viva e ristampa solo quando l'output cambia.
- **Decisioni**:
  1. La pipe dà la preview del picker: `preview_job` e `preview_text` sono condivisi. Sessione
     viva con pannello → `dump-screen`, con la card delle tab se la cattura fallisce o è vuota.
     Layout e sessione senza pannello → card. EXITED → card senza i tasti del picker. Config →
     `preview_argv` (`layout::resolve`, wildcard compresa, come nel picker: differenza scritta
     nel README).
  2. Ricerca: `remove_icon`, poi la prima voce con quel nome tra zellij (vive ed EXITED),
     config e layout, prima senza blacklist e poi con. Le righe di zoxide vanno al ramo delle
     directory, come in sesh: una cartella sparita dà output vuoto, non un errore.
  3. Nome che non è una voce → directory: `expand_path`, poi la sonda di `connect`
     (`naming::probe_argv`, `Step::PreviewDir`); exit 3 (`naming::NOT_A_DIRECTORY_EXIT`) →
     output vuoto. Dopo la sonda il `preview_command` parte come comando separato, quindi un
     suo exit 3 resta un errore. Un path assoluto tiene la sua grafia in `{}`, come
     `filepath.Abs` di sesh. Un path relativo diventa quello della sonda (`pwd -P`), come in
     `connect .`, e così trova la sua `[[wildcard]]`. Un path relativo da una pipe che non ha
     avviato l'istanza viene rifiutato (P20). Scartato dopo R9 (D29.7): un solo comando
     `sh -c '[ -d "$1" ] || exit 3; shift; exec "$@"' sh <path> <argv>`, che leggeva l'exit 3
     del comando come "non è una directory" e cercava la wildcard sul path relativo.
  4. `-w`, `--watch`, `--watch=<v>`, `-w=<v>`, `--interval <v>` e `--interval=<v>` sono
     accettati senza effetto: un solo frame, perché il plugin non sa quando `zellij pipe` esce
     (P22). Il README propone `watch -c -n 0.5 'zellij pipe --plugin zeshij -- "preview <nome>"'`.
     `--interval` senza valore → `preview: flag needs an argument: --interval`; il valore non
     viene controllato.
  5. Errori: `zeshij: preview: <prima riga di stderr>`, oppure
     `the preview command failed (exit …)`. Nome vuoto →
     `preview needs a session name or a directory`. Nessun alias `p`, come per gli altri
     comandi; il nome è il resto del payload, spazi compresi.
  6. fzf: `--preview 'zellij pipe --plugin zeshij -- preview\ {}'`. fzf mette `{}` tra apici;
     dentro `"preview {}"` gli apici arriverebbero al plugin come parte del nome.
  7. Review di R9 (agente 19 su 20, workflow `zeshij-review-f13`, run `wf_bff1e4c5-c7a`): 4
     finding di gravità bassa, nessun file scritto dal revisore. Tutti corretti, con test che
     falliscono con le mutazioni M6–M10 (`<scratchpad>/f13-mutations.mjs`):
     - README: "le tab di una sessione senza client" era sbagliato, perché anche senza client
       la preview è lo schermo del pannello;
     - exit 3 del `preview_command` letto come "non è una directory" (D29.3);
     - path relativo: wildcard non trovata e `{}` relativo (D29.3);
     - taglio a 4096 byte dentro una CSI, che nella pipe arriva grezza a fzf. Ora
       `preview_text` taglia prima di un ESC isolato o di una CSI incompleta e chiude lo stile
       con `\x1b[0m`. Una OSC tagliata resta (commento `ponytail:`).
     Nota di R9 non corretta: una pipe che arriva a un'istanza già chiusa, ma non ancora
     scaricata, riceverebbe `zeshij: permissions denied` (`on_pipe`). Non riprodotta: 0 casi su
     260 pipe in sequenza e sfalsate. Nelle stesse prove la CLI di Zellij ha risposto 2 volte
     `There is no active session!` (P23).

## D30 — File di config `zeshij.toml` (Fase 14)

- **Contesto**: l'utente ha chiesto che il file di configurazione non si chiami più `sesh.toml`
  ma `zeshij.toml`. Il path di default nasce solo in `config::config_path`: era
  `$XDG_CONFIG_HOME/sesh/sesh.toml`, altrimenti `~/.config/sesh/sesh.toml`, come in sesh
  (`configurator/configurator.go:53,226-238`).
- **Decisioni** ("(utente)" = data dall'utente):
  1. (utente) Default `$XDG_CONFIG_HOME/zeshij/zeshij.toml`; con `XDG_CONFIG_HOME` assente o
     vuota, `~/.config/zeshij/zeshij.toml`. Il formato non cambia: stesse chiavi di sesh.
  2. (utente) Nessun ripiego su `sesh.toml`: se `zeshij.toml` manca, zeshij usa la config vuota
     senza messaggi, anche se `sesh/sesh.toml` esiste. Il README spiega come riusare un
     `sesh.toml`: copia o link come `zeshij.toml`.
  3. (utente) L'opzione KDL `config "<path>"` resta com'è.
  4. (utente) Restano com'erano i commenti sul modello di sesh (`config.rs`, `naming.rs`,
     `sources.rs`) e i test di `naming.rs` con `sesh` nei path. Con la stessa regola restano i
     test di `resolved_imports` e `parent_dir` (path espliciti, non il default) e, nel README,
     `sesh.toml` dove indica un file di sesh (riga di `strict_mode`, esempi di copia e link).
  5. Cambiati anche il doc comment di `Config::fallback`, che parla della presenza del file, e
     due test di `app.rs` che dipendono dal default (`permissions_start_loading`,
     `imports_are_read_and_merged`). In architettura.md cambiano le righe dove `sesh.toml` è il
     file letto da zeshij (§1, §2 V7, §5, §6.1, §11), più una riga in §12.
  6. Un `import` relativo parte dalla cartella del file di config (architettura.md §12). Dopo il
     cambio parte da `~/.config/zeshij`, anche quando `zeshij.toml` è un link a
     `~/.config/sesh/sesh.toml`: il README lo scrive nella sezione `zeshij.toml`.
  7. (utente) Fixture di `scripts/zt.sh`: `$FIX/zeshij.toml`.
  8. zt.sh passa sempre `config`, quindi per il default `f14-live.mjs` manda la pipe a
     `file:<wasm>`: stessi permessi, perché Zellij li salva per path del `.wasm`
     (`permissions.kdl`). Il server di test gira con `XDG_CONFIG_HOME=$ZT/xdg`; lo script legge
     solo quella variabile dal processo server (`/proc/<pid>/environ`, P7) e si ferma se non è
     quella isolata.
  9. Nessun revisore: resta 1 agente su 20 e l'utente ha chiesto di lavorare da solo.

## D31 — Il permesso perso si chiede di nuovo con un timer (Fase 15)

- **Contesto**: P24. Un'istanza caricata in una sessione senza client non riceve mai
  `PermissionRequestResult` e non diventa pronta.
- **Decisioni**:
  1. `App::on_pipe` arma un timer di `PERM_RETRY_SECS` (0,25 s) quando il permesso è ancora
     sconosciuto e nessun timer del permesso è già armato. Allo scadere, se il permesso è ancora
     sconosciuto, `App` emette `Effect::RequestPermission` e il guscio chiama
     `request_permission(PERMISSIONS)`, la stessa lista di `load`.
  2. Zellij risponde dalla cache con `PermissionRequestResult(plugin_id, Some(env.client_id))`.
     L'istanza ora è fuori da `cached_events_for_pending_plugins`, quindi il risultato arriva.
     Un risultato ripetuto non fa nulla (`on_permissions`).
  3. Timer e non una richiesta subito in `on_pipe`: nel caso normale Zellij rigioca la pipe e poi
     `PermissionRequestResult` nello stesso lotto (`wasm_bridge.rs:1498-1530`). Il timer scade
     dopo il lotto e, con il risultato arrivato, non fa nulla. Una richiesta subito partirebbe a
     ogni prima pipe. Dopo un rifiuto al primo uso, `request_permission` senza permesso salvato
     manda di nuovo `RequestPluginPermissions` allo schermo (`zellij_exports.rs:918-930`; letto
     nel codice, non provato).
  4. 0,25 s è diverso da 0,06 s (preview), 0,15 s (alias, default) e 1 s (refresh): `App`
     attribuisce i timer per durata (architettura.md §5). Il ritardo pesa solo sulle pipe che
     trovano l'istanza ferma.
  5. L'istanza guarita resta legata all'id client fittizio della CLI. `new_client`
     (`zellij-server/src/lib.rs:655-672`) dà il primo id libero: senza client la CLI prende 1, e
     il primo client reale prende di nuovo 1. Con un solo client lo switch sposta il client
     giusto: dal vivo `last` in `zt-b` ha riportato il client in `zt-a`.
- **Scartate**: un ciclo di richieste (Zellij risponde subito dalla cache, e ogni pipe nuova arma
  di nuovo il timer); un `timeout` nella funzione zsh (la funzione parla con la sessione
  corrente, che ha sempre un client); una correzione in Zellij (fuori dal progetto).
- Nessun revisore: resta 1 agente su 20.

## D32 — Dimensione del pannello del picker in `[tui]` (Fase 16)

- **Contesto**: l'utente vuole un pannello del picker più largo. In Zellij 0.45.1 il keybinding
  `LaunchOrFocusPlugin` legge solo `floating`, `move_to_focused_tab`, `in_place`,
  `close_replaced_pane` e `skip_plugin_cache` (`zellij-utils/src/kdl/mod.rs`, ramo
  `"LaunchOrFocusPlugin"`). Il picker chiama `close_self()`, quindi un ridimensionamento a mano
  si perde al lancio successivo.
- **Decisioni**:
  1. `[tui] width` e `height`: interi in percentuale dello schermo, come `preview_width`.
     `TuiConfig::pane_size_pct` li limita a 10..=100; 0 o meno = dimensione di default di
     Zellij (metà schermo). Una stringa come `"80%"` rende il config non valido.
  2. `App::config_ready` emette `Effect::ResizePane { width, height }` quando almeno una delle
     due chiavi c'è. Il config arriva dopo il permesso, quindi il pannello compare per un
     istante alla dimensione di default.
  3. Il guscio chiama `change_floating_panes_coordinates` sul proprio pannello
     (`PaneId::Plugin(get_plugin_ids().plugin_id)`) solo se `get_pane_info` dice floating.
     Senza il guard Zellij chiude la sessione quando il picker è l'ultimo pannello tiled del
     tab (P25).
  4. Nessuna `x`/`y`: con `width` o `height` e senza coordinate Zellij centra il pannello
     (`PaneGeom::apply_floating_pane_position`, `zellij-utils/src/pane_size.rs`).
  5. `FloatingPaneCoordinates::new` con stringhe `"80%"`: `PercentOrFixed` non è nel `prelude`
     di `zellij-tile`, e `zellij-utils` resta una dev-dependency.
  6. Nessun permesso nuovo: `ChangeApplicationState` (resize) e `ReadApplicationState`
     (`get_pane_info`) sono già nella lista.
- **Scartate**: chiavi nel blocco del keybinding (Zellij non le legge; altre chiavi
  cambierebbero l'identità del plugin, URL più configurazione); opzioni KDL del plugin (la
  config dell'utente sta in `zeshij.toml`); colonne fisse (non richieste; `preview_width` usa
  già la percentuale).
- Nessun revisore: resta 1 agente su 20.

## D33 — `width` e `height` nella sintassi di Zellij: celle o percentuale (Fase 17)

- **Contesto**: l'utente vuole il picker largo 130 colonne. Con D32 `width` era una
  percentuale limitata a 100: `width = 130` dava tutto lo schermo.
- **Decisioni**:
  1. Come `PercentOrFixed` di Zellij: un intero TOML positivo = celle (colonne o righe), una
     stringa `"N%"` con N in 1..=100 = percentuale. I campi di `TuiConfig` sono
     `Option<toml::Value>`, come `sort_order`.
  2. Un altro valore (0, negativo, `"130"`, `"150%"`, `"0%"`, `80.5`, `true`) rende il config non
     valido: `validate` chiama `TuiConfig::pane_size`, e il picker mostra
     `invalid [tui] width …` con la lista senza config. Niente più limite 10..=100: Zellij tiene
     il pannello dentro lo schermo (`width = 200` su 160 colonne → 160, provato dal vivo).
  3. `Effect::ResizePane` porta le stringhe di Zellij (`"130"`, `"80%"`); il guscio le passa a
     `FloatingPaneCoordinates::new` senza conversioni.
  4. `width = 80` cambia senso (da 80% a 80 colonne). Nessuna compatibilità: D32 è di poche ore
     prima e l'unico utente non lo usava ancora.
- **Scartate**: intero ≤ 100 = percentuale e > 100 = colonne (ambiguo); `"130"` come stringa di
  colonne (due forme per la stessa cosa); chiavi separate per colonne e percentuale.

## D34 — La preview di una sessione viva è la miniatura della tab (Fase 18)

- **Contesto**: l'utente vede nella preview solo il pannello attivo (sesh: `tmux capture-pane`
  del pannello attivo) e chiede la sessione intera. Zellij 0.45.1 non ha una cattura della tab:
  `dump-screen` lavora su un pannello alla volta.
- **Decisioni** (l'utente ha scelto la miniatura in scala fra due proposte):
  1. Come la preview di `tmux choose-tree`: `ui::thumbnail` dispone i pannelli affiancati della
     tab attiva (`PaneInfo` `pane_x`, `pane_y`, `pane_columns`, `pane_rows`) nella preview,
     rimpiccioliti se la tab è più grande, mai ingranditi. Ogni riquadro mostra le ultime righe
     non vuote del suo schermo (il prompt e l'output recente), tagliate a destra.
  2. Linee `│ ─` (con giunzioni `├ ┤ ┬ ┴ ┼`) sul bordo destro e inferiore dei riquadri, dove
     Zellij disegna i bordi: in scala 1:1 un riquadro è grande quanto il contenuto del pannello.
  3. Un solo comando: `sh -c 's=$1; shift; for p; do zellij -s "$s" action dump-screen
     --pane-id "terminal_$p" --ansi || exit; printf '\036'; done' sh <sessione> <id>…`. Il nome
     della sessione è un argomento, non testo di shell; RS (0x1e) chiude ogni schermo.
  4. `capture_panes` (guscio) sostituisce `capture_pane`: terminali non floating, non
     soppressi, non plugin della tab attiva (senza client: la prima, D20); se un pannello è
     fullscreen, solo quello. `SessionData.pane: Option<u32>` diventa `panes: Vec<PaneBox>`.
  5. Il picker tiene gli schermi (`Preview.tab`) e compone la miniatura a ogni render, alla
     dimensione della preview. La pipe `preview` compone in scala 1:1, senza gli spazi finali.
  6. Una cattura fallita o vuota (solo spazi e RS) mostra la scheda con nome, path e tab, come prima.
- **Scartate**: dimensione reale ritagliata (i pannelli a destra escono dalla preview); un
  tasto zoom o le righe a capo (proposte prima, l'utente ha scelto solo la config più larga);
  i pannelli floating sopra la miniatura (`ponytail:` in `capture_panes`).

## D35 — Eseguibile `zeshij`: client sottile con bridge e client fantasma (Fase 19)

- **Contesto**: l'utente vuole un `zeshij help` che si rilasci con il sorgente, come `sesh`
  (binario Go con cobra: help, man, completamento). Il plugin ha come CLI solo `zellij pipe`, che
  da fuori Zellij funziona soltanto verso una sessione con un client collegato (P12, P24). La
  funzione zsh dei dotfiles non viaggia con il repository.
- **Decisioni**:
  1. Un binario nativo `zeshij` (`cli/`, pacchetto `zeshij-cli`, workspace con il plugin):
     `clap` per comandi, help e alias di sesh; `clap_complete` e `clap_mangen` per completamento
     e man page. Il binario è un client sottile: nessuna logica del plugin (config, sorgenti,
     nomi, layout, storico).
  2. Dentro Zellij (`$ZELLIJ` impostata): `zellij pipe --plugin zeshij` per i comandi,
     `zellij action launch-or-focus-plugin zeshij --floating --move-to-focused-tab` per il picker.
  3. Fuori da Zellij, sempre una sessione **bridge** univoca `zeshij-bridge-<pid>-<nonce>`,
     anche se esiste una sessione con un client: una sola strada. Il bridge parte con
     `zellij attach -c` e il layout di default: un layout del client passa alle sessioni create
     dallo switch (P27).
  4. Comandi fuori da Zellij: un **client fantasma** (`zellij attach` in un PTY del binario,
     output scartato) dà al bridge il client che serve alla pipe. Il terminale dell'utente non
     mostra mai Zellij: l'utente ha provato il prototipo con il client visibile e ha scelto "più
     codice ma niente flash". Per `connect`, `last` e `mkdir` lo switch lo fa il fantasma, così
     la sessione nasce con tutte le regole del plugin; il binario legge la destinazione dalla
     risposta (`creating session X` / `switching to session X`), stacca il fantasma e collega il
     terminale vero con `zellij attach X`.
  5. Picker fuori da Zellij: client visibile nel bridge (il picker è interattivo) e un thread
     helper che apre il picker e rimuove il bridge dopo lo switch o l'annullo.
  6. Il plugin ignora le sessioni con il prefisso del bridge nello storico, in `paths`, in
     `list` e nel picker (P28). Prefisso e lista dei comandi stanno in `src/commands.rs`, senza
     dipendenze, incluso anche dal CLI: un test controlla che i sottocomandi di `clap` siano
     quelli del plugin.
  7. Help in inglese, come sesh e i messaggi del plugin; README in italiano.
- **Prove** (2026-10-31, test.md): `list-clients` risponde anche senza client; con un client
  in un PTY la pipe da fuori risponde; prototipi `bridge.sh` (client visibile, 4 casi PASS) e
  `bridge2.sh` (fantasma: `list -c` in 0,27 s con 37 byte nel terminale, `connect` diretto nella
  destinazione). Script nella scratchpad della sessione `70982b5d`:
  `~/.claude/tmp/claude-1001/-Dati-AI-Claude-Trinity/70982b5d-f66e-4f7d-8739-97a617878df0/scratchpad/proto/`.
- **Parere esterno** (gpt-bridge, deep-reasoner su GPT): stessa impostazione a client sottile;
  ha proposto il relay come primo pannello del bridge, scartato per P27; ha segnalato storico e
  liste da proteggere (decisione 6) e i test con un `zellij` finto (F19.3).
- **Scartate**:
  - un crate `zeshij-core` estratto da `app.rs`, con il binario che risolve e crea da solo
    (refactor ampio: risoluzione e creazione sono intrecciate con eventi asincroni e dati di Zellij);
  - un fallback nel binario con fzf, `zeshij.toml` e zoxide (duplica alias, import, wildcard,
    nomi git e layout);
  - un comando `resolve` nel plugin con `attach -c` nel binario (nome e path non bastano per
    startup command, finestre e layout);
  - il relay come primo pannello del bridge (P27);
  - il client visibile nel bridge anche per i comandi (flash di 0,29 s, rifiutato dall'utente);
  - una pipe "di riscaldamento" persa di proposito verso una sessione senza client (P12, D31):
    serve solo ai comandi senza switch e dipende da un comportamento di Zellij;
  - l'help solo nella funzione zsh (non viaggia con il repository) o solo nel plugin (non
    funziona fuori da Zellij).

## D36 — Implementazione dell'eseguibile `zeshij` (Fase 19, D35)

- **Contesto**: D35 fissa l'impostazione; qui le scelte prese durante F19.1–F19.9.
- **Decisioni**:
  1. `src/commands.rs` ha `COMMANDS` sotto `#[cfg(test)]`: plugin e CLI la usano solo nei test
     di parità (`every_shared_command_has_a_handler`, `the_subcommands_are_the_plugin_commands`).
     `BRIDGE_PREFIX` entra al primo uso (F19.4). Così clippy resta pulito a ogni passo senza
     `allow(dead_code)`.
  2. Payload (F19.2): `<comando>`, poi i flag in ordine fisso, poi l'argomento; `-s`, `-w` e
     `--interval` (solo con `-w`) passano al plugin, che li accetta senza effetto;
     `--icons-exclude=<v>` senza spazi (il plugin divide il payload sugli spazi); `--format`
     per ultimo e sempre fra apici singoli: il plugin toglie esattamente una coppia di apici,
     quindi il modello arriva identico anche quando contiene apici.
  3. `-c`/`--command` → `--args command=<cmd>`; una virgola è un errore di `clap` (exit 2),
     perché Zellij divide `--args` sulle virgole (`PluginUserConfiguration::from_str`); `=` resta.
  4. Una risposta di **una riga** che inizia con `zeshij: ` è un errore: va su stderr, exit 1
     (gli errori del plugin sono una riga, `App::reply`). Una risposta più lunga che inizia allo
     stesso modo è output (una preview, un `--format 'zeshij: …'`): review R10.6. Limite
     accettato (R12.1, R14.10): una risposta legittima di una riga che inizia con `zeshij: ` è
     indistinguibile da un errore; README, codici di uscita.
  5. Ogni chiamata a `zellij`: stdin da `/dev/null` (P6), timeout di 10 s anche dentro Zellij
     (un plugin senza permessi non risponde mai: il messaggio suggerisce `zeshij`, il picker),
     fino a 2 ripetizioni su `There is no active session!` (P23).
  6. Man page unica come `sesh man`: le sezioni di `clap_mangen` per `zeshij`, poi una sezione
     COMMANDS scritta con `roff` (uso, alias, opzioni). `clap_mangen` da solo rimanda a pagine
     `zeshij-<comando>(1)` che nessuno installa.
  7. `SIGPIPE` di default all'avvio: `zeshij completion zsh | head` finisce senza panic.
  8. Nessun modulo `inside.rs`: la strada "dentro Zellij" sono poche righe in `main.rs`, e gli
     helper `zellij()` e `deliver()` servono anche alla strada "fuori".
  9. "`-r` senza sessione corrente → errore" (PLAN): `connect` vuole sempre un target (`clap`),
     come sesh; fuori da Zellij è `root` senza path a dare l'errore, senza chiamare `zellij`.
  10. Fuori da Zellij (F19.4) i segnali SIGINT, SIGTERM e SIGHUP hanno un handler che scrive
      in una self-pipe `O_CLOEXEC`; un thread la legge, rimuove il bridge ed esce con
      `128 + segnale`. Niente maschera bloccata: std la lascia ai figli e anche dopo `exec`
      (P29), e i client di Zellij non sentirebbero più SIGHUP. Gli handler tornano di default
      con `exec`.
  11. Arrivo del fantasma: il bridge non ha più client e la destinazione è viva con almeno un
      client. "Più client di prima" (PLAN) contava dopo la risposta, quando il fantasma può
      essere già arrivato: l'attesa sarebbe finita in timeout. Una sessione nuova è viva solo
      dopo l'arrivo del fantasma; con una sessione già aperta da un altro client (C14) il
      fantasma può essere ancora in viaggio, senza danni.
  12. Stop del fantasma dopo l'arrivo: SIGKILL al suo gruppo, mai SIGTERM (review R10.1): su
      SIGTERM un client di Zellij manda al server `on_force_close` dell'utente
      (`zellij-client/src/lib.rs:1311`), e `"quit"` chiuderebbe la sessione appena creata; un
      socket chiuso è uno stacco (`route.rs:2941`). Provato dal vivo con `on_force_close "quit"`.
      Il PID esce dallo stato condiviso prima della raccolta (anche nel ramo "fantasma uscito"),
      così un segnale tardivo non colpisce un processo nuovo con lo stesso PID.
  13. Il bridge sparisce prima di stampare la risposta: uno stdout chiuso (SIGPIPE) non lascia
      bridge. Fuori da Zellij `connect` stampa la risposta del plugin (`creating session X`)
      prima di `exec zellij attach X`, come dentro Zellij.
  14. Destinazione: `creating session X`, `switching to session X`; dal nome si toglie solo il
      suffisso ` (window W is not defined in config)`, l'unico avviso del plugin: i nomi con
      spazi o parentesi restano interi.
  15. Picker fuori: quando il pannello del picker sparisce, il thread aspetta fino a 0,5 s che il
      client lasci il bridge (il plugin si chiude subito dopo lo switch); se il client resta, è un
      annullo e il bridge viene rimosso. Pannello cercato in `list-panes -j` con `serde_json`:
      `is_plugin` vero e `id` uguale al numero di `plugin_N` (plugin e terminali hanno id separati).
  16. Plugin (F19.6): `on_sessions` legge la sessione corrente, poi toglie i bridge da `live` e
      `dead`: lista e picker non li vedono, e il plugin sa ancora di essere nel bridge.
      `record_left` non registra un bridge nello storico; `launch` non scrive un bridge in
      `/cache/paths`.
  17. `scripts/zt.sh cli` (F19.7): sessione tmux `c` con un pannello inattivo, `pipe-pane`, poi
      `respawn-pane` con il binario (nessun byte perso); `env -u ZELLIJ…`; `ZT_TARGET=c` per
      `screen`, `keys`, `wait`, `grant`. Senza `ZT_CLI` lo script compila prima il CLI: `cargo
      build` nella radice scrive il plugin nativo nello stesso `target/debug/zeshij`.
  18. Plugin (C7, P18): `connect`, `preview` e `list` con la sorgente dei layout aspettano che
      `get_session_list` abbia la sessione corrente (i suoi layout): `RefreshSessions` ogni 0,2 s,
      al massimo 2 s, poi rispondono con quello che c'è. Zellij scrive `session-metadata.kdl`
      ogni 1000 ms (`SESSION_METADATA_WRITE_INTERVAL_MS`) e il bridge è sempre nuovo. `list -c`,
      `last`, `mkdir` e `root` non aspettano: `list -c` resta sotto 1 s (C3). Scartata l'attesa
      per tutte le richieste: ogni comando fuori da Zellij costerebbe circa 1 s.
  19. `zellij()` tratta come errore (exit 1, stdout vuoto) la risposta di Zellij per una sessione
      non viva quando altre sono vive (P31). Il PTY del fantasma è `FD_CLOEXEC` (P30). Se il
      fantasma non parte, il messaggio distingue "uscito (stato)" da "nessun client dopo 15 s" (5 s prima della review,
      R10.3).
  20. Review avversaria (R10 binario, R11 contratto e plugin, 2026-10-31): nessun finding alto.
      | Finding | Gravità | Esito |
      | --- | --- | --- |
      | R11.1 `zt.sh cli` con cwd mancante gira nella HOME reale (tmux ripiega su `$HOME`) | media | corretto: errore se la cartella manca |
      | R10.1 SIGTERM al fantasma esegue `on_force_close` | media | corretto: SIGKILL (D36.12) |
      | R10.2 una sonda fallita chiudeva il picker | media | corretto: contano solo le risposte (`clients == Some(0)`, `picker_open` → `Option`) |
      | R10.3 il picker si arrendeva dopo 5 s | media | corretto: attesa finché il client visibile vive; fantasma: 15 s |
      | R10.4 gara `kill-session`/`delete-session` | bassa | corretto: `delete-session --force` (sonda comunque l'uscita del server) |
      | R10.5 PID riusabile nel ramo "fantasma uscito" | bassa | corretto: `forget_ghost` |
      | R10.6 risposta che inizia con `zeshij: ` = errore | bassa | corretto: errore solo su una riga (D36.4) |
      | R10.7, R11.3 flag nel target, spazi doppi | bassa | corretto: il binario manda `--` prima del target; il plugin capisce `--` e toglie i flag in testa senza toccare il resto |
      | R10.8 sonde con 3 tentativi da 10 s | bassa | corretto: `probe()`, un tentativo da 2 s |
      | R11.2 `--interval` non validato | bassa | corretto: durata di Go come cobra |
      | R11.4 test del payload senza andata e ritorno | bassa | corretto: parser del plugin in `src/commands.rs`, test `the_plugin_reads_back_what_was_typed` |
      | R11.5 test di parità quasi vacuo | bassa | lasciato: serve solo alla parità dei nomi |
      | R11.6 flag di sesh rifiutati da clap | bassa | documentato nel README |
      | R11 sospetto: `disable_session_metadata` → ogni richiesta con i layout aspetta 2 s | — | non corretto: con i metadati spenti il plugin non vede già le sessioni (`get_session_list` legge da disco) |
      | R11 sospetto: pipe parallele dentro Zellij → `zeshij: closed` | — | comportamento D15 di prima, non cambiato |
      | R10 da verificare: nomi di sessione che iniziano con `-` (`zellij attach -x`) | — | non corretto: raro (cartella che inizia con `-`) |
  21. Secondo giro di review (R12 fix del primo giro, R13 ciclo di vita di `bridge.rs`, R14
      documentazione e fedeltà a sesh, 2026-10-31): 1 finding medio, 17 bassi, nessuno alto.
      | Finding | Gravità | Esito |
      | --- | --- | --- |
      | R13.1 `cleanup()` lascia il mutex prima di `remove()`; Ctrl-C uccide anche `zellij kill-session` | media | corretto: rimozione sotto il lock, `zellij_shielded()` (gruppo di processi proprio, solo per `remove`). Dal vivo con Ctrl-C a 80–160 ms: binario di `8a529c8` 1 bridge rimasto su 18, binario nuovo 0 su 45 |
      | R13.2 picker senza plugin: bridge rimosso, exit 0 e nessun messaggio | bassa | dal vivo Zellij mostra un pannello `Failed to resolve plugin alias` (nessun bridge perso); messaggio ed exit 1 solo se `launch-or-focus-plugin` non risponde; README |
      | R13.3 segnale nei primi 50 ms: bridge fino allo sweep | bassa | lasciato: lo sweep del comando dopo lo rimuove |
      | R12.1, R14.10 risposta di una riga che inizia con `zeshij: ` | bassa | documentato (D36.4, README) |
      | R12.2 `--` dopo il target in un payload a mano | bassa | corretto: nel ramo di ripiego `--` chiude i flag e sparisce, come in cobra |
      | R12.3 nessun test del plugin con il payload del binario | bassa | corretto: `the_binary_payloads_reach_their_target` |
      | R12.4 l'ultimo poll dei layout usa i dati del precedente (1,8 s invece di 2) | bassa | lasciato: aspettare il refresh dopo l'ultimo poll si blocca se `get_session_list` fallisce |
      | R12.5 spazi iniziali e finali del target persi (`trim` di `on_pipe`) | bassa | lasciato: invariato da prima |
      | R14.1 `zellij` assente: messaggio non chiaro | bassa | corretto: `zellij not found in PATH` (test), README Requisiti |
      | R14.2 l'help lungo diceva che il bridge non si vede mai | bassa | corretto: tranne il picker e la sessione di arrivo |
      | R14.3 D36.19 con 5 s | bassa | corretto |
      | R14.4 `man` nascosto ma nel completamento | bassa | documentato (README) |
      | R14.5 man page senza default e valori possibili | bassa | corretto, con test |
      | R14.6 help di `list -n` incompleto | bassa | corretto |
      | R14.7 installazione del completamento senza `mkdir -p` e `fpath` | bassa | corretto (README) |
      | R14.8 messaggi del bridge poco utili | bassa | corretto: `try: zellij attach X`, `zellij setup --check` |
      | R14.9 `-C/--config` non elencato | bassa | corretto (README) |
      | R14 da verificare: `PERMISSION_HINT` per ogni silenzio | — | testo cambiato: "within 10 s: on first use, …" |
  22. P32 (causa: panic di Zellij su `RemoveClient` prima del primo client): bridge creato con
      `zellij attach --create-background` e poi `zellij attach` del fantasma o del client
      visibile; `wait_for_quiet_servers()` prima di ogni chiamata `zellij` e di ogni `attach`
      (cartella dei socket come `naming::name_budget`; un socket di meno di 300 ms blocca, al
      massimo 3 s; esente il bridge della run, `READY_SESSION`); dopo `creating session X` la
      prima sonda aspetta il socket di X. Test: `the_socket_dir_is_zellijs`,
      `calls_wait_until_every_socket_is_quiet`.
  23. Compatibilità con un `.wasm` più vecchio di `--` (sessioni aperte prima dell'installazione,
      che tengono il modulo in memoria): il binario manda `--` solo se il target ha una parola
      che inizia con `-`; gli altri payload sono quelli della funzione zsh.
  24. P33 (strada 1 scelta dall'utente tra: pulizia nel binario, issue a zj-radar, solo README):
      `remove()` chiama `forget_radar(name)` dopo `delete-session`, che torna a server chiuso.
      `forget_radar` cerca nella cache di Zellij (`cache_dir`, come `ProjectDirs::cache_dir`:
      `$XDG_CACHE_HOME` assoluta, poi `$HOME/.cache`, più `zellij`; macOS
      `~/Library/Caches/org.Zellij-Contributors.Zellij`) i file `zj-radar.presence.*.json` con
      `session_name` uguale al bridge e li cancella. La ricerca non segue i link simbolici; gli
      altri file di zj-radar (`*.presence-writer`, `*.permissions`) restano, come per le sessioni
      chiuse normalmente. Dipende dal formato interno di zj-radar 0.11.0: se cambia, la pulizia
      non trova niente e torna il comportamento di P33, senza errori. Test:
      `the_cache_dir_is_zellijs`, `only_the_bridges_radar_presence_goes`.

## D37 — Rinomina delle sessioni con `ctrl+r` (Fase 20)

1. Solo le sessioni vive, corrente compresa (richiesta dell'utente). Le sessioni EXITED, le voci
   di config, i layout e le directory zoxide danno "Only live Zellij sessions can be renamed".
2. Un solo percorso per tutte: `run_command(["zellij", "-s", <vecchio>, "action",
   "rename-session", <nuovo>])`. `rename_session()` del plugin rinomina solo la sessione corrente,
   e la CLI con `-s` copre anche quella (provato dal vivo: socket e barra di Zellij aggiornati).
3. Controlli prima del comando, con il prompt che resta aperto: nome vuoto dopo `trim`, `/`,
   `.`, `..`, nome di una sessione viva o EXITED. Il controllo sui nomi esistenti serve perché
   Zellij lo fa solo sulle sue cache, che possono essere vuote (zellij-api.md sezione 5, E5b).
4. Dopo il rename riuscito: `RefreshSessions`, `current` aggiornato, e la riga di `/cache/paths`
   passa al nome nuovo (`RecordPath`). Lo storico di `last` non cambia: `pick_last` salta già i
   nomi che non esistono più.

## D38 — Sessione nuova con `ctrl+n` (Fase 21)

1. Tasti (decisi dall'utente): `ctrl+n` = sessione nuova; `ctrl+j`/`ctrl+k` e le frecce muovono
   il cursore, `ctrl+p` resta su. `ctrl+n` parte solo quando `can_connect()` (liste caricate).
2. Flusso come `new_session_info.rs` del session-manager di Zellij v0.45.1: passo 1 il nome,
   passo 2 il layout. Struttura `NewPrompt { name, filter, cursor }`: `filter == None` = passo 1.
   La riga del prompt e la riga di aiuto cambiano con il passo; un incolla va nel prompt.
3. Passo 1: `trim`; `/`, `.`, `..` → "Invalid session name: …" con il prompt aperto. Un nome di una
   sessione viva o EXITED fa `switch_to` (deciso dall'utente, come sesh `connect`): viva = switch,
   EXITED = resurrezione, corrente = chiude il picker. Nome vuoto = `name: None`, nome casuale di
   Zellij (provato dal vivo: `arcadian-echidna`).
4. Passo 2: la lista è `self.layouts` nell'ordine di Zellij. `Layout::list_available_layouts`
   ordina già con il `default_layout` della config per primo, poi per nome, built-in compresi; il
   session-manager non riordina. Per questo non c'è una riga "default" in più: sarebbe un doppione.
   Filtro fuzzy con `matcher::filter` (il session-manager usa lo stesso SkimMatcherV2 e ordina per
   punteggio). I built-in hanno l'etichetta "(built-in)": un file utente può avere lo stesso nome.
   I layout con errori non ci sono (Zellij li scarta). Con la lista ancora vuota (primo secondo di
   una sessione, P18) c'è una sola riga, "default", e la sessione usa il layout di default di Zellij.
5. Effetto nuovo `Effect::NewSession { name: Option<String>, layout: Option<String>, builtin }`
   al posto di `Option<String>` nei campi di `Create`/`CreateFromLayout` previsto dal piano: stesso
   risultato, nessun cambio ai percorsi di creazione esistenti e ai loro test. `main.rs`:
   `switch_session_with_layout(name, BuiltIn|File, None)`, o `switch_session_with_cwd(name, None)`
   senza layout. `cwd = None` come il session-manager senza `ctrl+f` (deciso dall'utente). Passa da
   `launch` (D15): storico, risposta, chiusura; nessun `RecordPath` né `zoxide add` (nessun path).
6. `scripts/zt.sh`: `unbind "Ctrl n"` nei `keybinds` di test, come la config dell'utente
   (`clear-defaults=true` senza `Ctrl n`); con il preset di default Zellij lo prende per il resize
   mode. Il README lo dice.
7. Review avversaria (R15, `trinity:reviewer`, chiesta dall'utente): 4 finding. F1 (alta) nome di
   `ctrl+n` oltre `naming::name_budget`: Zellij fa uscire il client (`check_ipc_pipe_length`) →
   rifiutato con "Session name too long (max N bytes)", prompt aperto; stesso controllo aggiunto a
   `ctrl+r`. F2 (bassa) cursore oltre la lista dopo un refresh → clamp in `new_prompt_create`.
   F3 (bassa) con `cwd = None` Zellij usa la `plugin_cwd`, non una "directory di default" → README
   corretto. F4 (bassa) il filtro dei layout passa da `matcher::mode`: un `#` iniziale è il sigillo
   dell'index mode e viene tolto; lasciato (nomi di layout con `#` rari). Anche il fix di `on_paste`
   durante `ctrl+r` (commit `01c8757`): prima il testo andava nella query.

## D39 — Fix della review R16–R19 (Fase 22)

1. F22.1 (P34): il CLI trova il socket di una sessione nuova per confronto tra i nomi della
   cartella dei socket prima e dopo (`new_sockets`, funzione pura in `cli/src/bridge.rs`). Dopo
   `creating session X` aspetta un socket assente prima della pipe. `create_bridge` mette in
   `READY_SOCKET` (prima `READY_SESSION`) l'unico socket nuovo, oppure il nome del bridge se i
   socket nuovi non sono esattamente uno. Vale per 0.45 (socket = nome) e per 0.46 (socket = id).
   Contano solo i file di tipo socket (`session_sockets`, come `is_ipc_socket` di Zellij), anche
   in `wait_for_quiet_servers`: 0.46 crea un file `.<id>.lock` accanto a ogni socket.
   Scartato: leggere `session_index.sqlite` (dipendenza SQLite e formato interno di Zellij).
   Limite (commento `ponytail:`): una sessione creata da un altro processo nello stesso istante
   conta come quella attesa; allora una sonda può arrivare prima del socket vero (P32, solo 0.45).
2. README "Requisiti": Zellij 0.45.x o 0.46.x (deciso dall'utente, a condizione che la prova dal
   vivo su 0.46.0 passasse: passata). Nota "Sessione appena nata": il panic vale per 0.45.1, non
   per 0.46.0.
3. F22.2 (P35): per una sessione che non è viva (quindi EXITED) `switch_to` risponde
   `resurrecting session X` al posto di `switching to session X`. Il CLI accetta il prefisso in
   `destination` e aspetta il socket nuovo dopo `creating session` e dopo `resurrecting session`
   (`starts_server`, funzione pura in `cli/src/bridge.rs`). Una sessione EXITED non ha socket: il
   socket del server resuscitato conta come socket nuovo, con l'id conservato (0.46) o con il
   nome (0.45). Il plugin controlla la lista delle sessioni vive, non quella EXITED:
   `get_resurrectable_sessions` di `zellij-utils` non toglie i nomi vivi, e un nome vivo con la
   risposta `resurrecting` farebbe aspettare al CLI tutti i 10 s di `SWITCH_WAIT`. Scartato:
   lasciare il testo e decidere nel CLI, che conosce il nome della sessione solo dalla risposta
   del plugin e servirebbe un'altra chiamata a Zellij. README: risposta nell'elenco degli esiti.
4. F22.3 (P36): dopo un segnale il binario muore per lo stesso segnale, non con un codice di
   uscita. Il gestore `on_signal` salva il numero in `SIGNALED` (atomico) prima di scrivere
   nella pipe. `cleanup()` rimuove il bridge; poi rimette `SigHandler::SigDfl` per SIGINT,
   SIGTERM e SIGHUP (`GUARDED`) e, se `SIGNALED` è impostato, chiama `raise`. La chiamano tutte
   le uscite di `run()` e `picker()`, il thread del picker e il thread dei segnali.
   - `raise` e non `kill(Pid::this())`: il segnale va al thread corrente e arriva prima del
     ritorno, quindi l'`exit` che segue non vince la corsa. `exit(128 + n)` resta nel thread dei
     segnali come ripiego.
   - Il ritorno al default dentro `cleanup()` (review R20, finding 1): dopo la rimozione non c'è
     più niente da proteggere. Un segnale che arriva dopo `cleanup()` (risposta, `exec`,
     `deliver`, ritorno da `main`) termina il processo da solo; prima il gestore lo consumava e
     un `exec` del thread principale poteva arrivare prima del `raise` del thread dei segnali
     (R20: 13 su 900 in una finestra di circa 85 µs).
   - `create_bridge` chiama `cleanup()` prima di stampare l'errore (R20, finding 3): il Ctrl-C
     uccide anche `attach --create-background`, e il messaggio `couldn't create the bridge
     session` era fuorviante. Le altre uscite d'errore chiamavano già `cleanup()` prima.
   - Scartato: il rilancio solo nel thread dei segnali (fix proposto dalla review R19), che perde
     la corsa con il thread principale quando il Ctrl-C uccide anche la chiamata a `zellij` in
     corso (P36, causa 2).
   - Limite: resta una finestra di nanosecondi, un gestore già partito su un altro thread che
     scrive `SIGNALED` dopo il controllo di `cleanup()`.
   - Test `ctrl_c_outside_zellij_removes_the_bridge_and_dies_by_the_signal`: SIGINT al gruppo di
     processi, come il terminale, 30 giri (con 5 il codice regredito passava nel 57% delle
     esecuzioni, R20 finding 2); stderr vuoto; lo `zellij` finto resta appeso con `FAKE_HANG`.
     La finestra prima dell'`exec` non ha un test: serve uno `zellij` finto a stati (R20 l'ha
     provata così, fuori dal repository).
5. F22.4 (P37): nuovo campo `FilterOptions::separator: Option<char>`, riempito in
   `filter_opts` con `session_separator` solo se è un solo carattere; `None` per i layout di
   `ctrl+n`. `searchable` cambia quel carattere in `/` nella query e nel nome, prima della
   regola di `separator_aware` (con `separator_aware` diventa spazio, come `/`). La
   sostituzione è carattere per carattere: le posizioni dell'evidenziazione restano valide.
   - Scartato: normalizzare solo il nome. Con `session_separator = "_"` la query `my_app` non
     troverebbe più `my_app`. Effetto accettato del confronto simmetrico: con `_` come
     separatore, `my/app` e `my_app` si trovano a vicenda.
   - Limite (commento `ponytail:`): un separatore di più caratteri non conta come `/`; la query
     deve scriverlo.
   - Alias sempre confrontati crudi. Dopo la review R21 (finding 1) anche il modo alias (`/`
     iniziale) legge il separatore come `/`, solo nel nome e nella parte della query confrontata
     con il nome (`slashed`): `/repo/s` trova `repo∕sub` come in sesh, e l'alias `a_b` resta
     trovato da `/a_b` con il separatore `_`.
   - Review R21 (Sonnet, effort max, chiesta dall'utente): 3 finding bassa, tutti corretti: il
     modo alias (sopra), il test `a_separator_of_more_characters_is_not_read_as_a_slash` per il
     limite `ponytail:` (prima nessun test lo fissava), `memorie/reference/architettura.md`.
6. F22.7 (P38): `is_blacklisted(blacklist, name, separator)` prova la regex sul nome e sul nome
   con `separator` riportato a `/` (`str::replace`: niente posizioni da conservare, quindi vale
   anche per un separatore di più caratteri). Il nome crudo resta provato: niente di ciò che era
   in blacklist ne esce, e un pattern scritto con `∕` funziona ancora. Correzione nella funzione
   condivisa, quindi vale per `list`, il picker, `list -b` e `last` (`pick_last` riceve il
   separatore). Effetto accettato: con `_` come separatore, `^my/app$` nasconde anche la
   sessione `my_app`.

## D40 — Le tab delle sessioni vive come sotto-righe del picker (Fase 23)

- **Contesto** (2026-11-18): l'utente vuole le tab di una sessione viva come sotto-menu della
  lista. Enter su una tab apre quella sessione su quella tab. Accanto al nome vuole solo la tab
  corrente, non tutte (`show_windows`).
- **Decisioni** (scelte dell'utente: 1 A, 2 sì, 3 sì):
  1. Sotto-righe sempre aperte (A): una riga per tab (`├`, `└` sotto il nome) per ogni sessione
     viva (`Source::Zellij`) con 2 o più tab. Il rientro è la larghezza di icona e chip
     dell'alias (`badges`, come in `row_line`): il ramo sta sotto il nome. Con 1 tab la riga resta sola. Con una query la
     lista resta piatta, come i separatori dei gruppi (`sub_tabs`). Scartata la variante B, tab
     chiuse e aperte con `→`/`←` come il session-manager di Zellij e `tmux choose-tree`.
  2. Cursore: `App.tab: Option<usize>` accanto a `cursor` (hit). `selectable` elenca le righe
     in ordine, `move_cursor` (anche `ctrl+u`/`ctrl+d`) le percorre. `set_query` azzera la tab;
     `refilter` la azzera se l'entry non c'è più. `rebuild` ritrova la tab per nome (R22): lo
     stesso indice finché ha quel nome (due tab possono averne uno uguale), altrimenti la
     posizione del nome; tab sparita o sessione con 1 tab → la riga della sessione.
  3. Enter su una riga di tab: `switch_to(…, Some(tab))` → `Effect::Switch { name, tab }` →
     `switch_session_with_focus(name, tab, None)` (con `None` uguale a `switch_session`).
     Sessione corrente: `unblock_all`, `Effect::GoToTab(tab)` → `go_to_tab`, poi `Close`: le pipe
     bloccate ricevono risposta prima che il client si muova (D15, R22). Come il
     session-manager di Zellij (`default-plugins/session-manager/src/main.rs:1068-1085`, v0.45.1).
  4. L'indice in `SessionData.tabs` (ordinate per `position`) è la `position` di Zellij: le
     posizioni restano contigue (`screen.rs:2314` di v0.45.1 scala quelle dopo una tab chiusa).
  5. A destra del nome (`show_windows`): solo la tab corrente, intera o niente (come sesh mostra
     il nome di una finestra; R22: `windows_text` mostrava ` +1` e ora non serve, rimossa). Con
     1 tab quella; con 2 o più `active_tab`, che senza client manca (P16): allora niente. Limite
     (`ponytail:` in `session_data`): con client su tab diverse vince la prima tab attiva.
  6. Preview: il guscio cattura i pannelli di ogni tab (`SessionData.panes: Vec<Vec<PaneBox>>`,
     `capture_panes(tab, manifest)`). Una riga di tab mostra la miniatura di quella tab; la riga
     della sessione la tab attiva, senza client la prima (D20). La chiave della preview
     (`preview_key`) è la coppia (chiave dell'entry, tab), non un testo: `zellij:work#1` era
     anche la chiave della sessione `work#1` (R22).
  7. `ctrl+x` e `ctrl+r` su una riga di tab agiscono sulla sessione (il dialogo mostra il suo
     nome): il plugin non ha una API per chiudere o rinominare una tab di un'altra sessione.
- **Fuori perimetro**: ricerca per nome di tab, `zeshij connect sessione:tab`, chiusura di una
  tab. `zeshij list` (anche `-j` `WindowNames`) non cambia.
- **Review R22** (Sonnet, effort xhigh, chiesta dall'utente; Fable era al limite): nessun
  finding alto o medio. 4 bassi, tutti corretti con un test che fallisce con la mutazione: tab
  per posizione al refresh, chiave della preview come testo, ordine D15 di `GoToTab`, ` +1`.
  Test mancanti aggiunti: sessione senza client con 2 tab (preview e testo a destra),
  `GoToTab(1)`. Lasciato con `ponytail:`: più client su tab diverse (plausibile, non provato).
