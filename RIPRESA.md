# RIPRESA — punto di ripresa della sessione

> Leggi questo file per primo se la sessione si è interrotta o se il contesto è stato
> compattato. Aggiornalo a ogni cambio di fase e prima di ogni operazione lunga.

## Stato attuale

> **Fix da risolvere: nessuno** (controllato il 2026-11-18, dopo il commit `38e1d2c`).
> - Fase 22: tutti i passi sono `FATTO` (F22.1–F22.8). Nessun passo `DA FARE`.
> - `memorie/problemi.md`: nessun problema `APERTO`. P3, P4, P5 e P10 (`AGGIRATO`), P7
>   (`MITIGATO`), P11 e P12 (`LIMITE`) sono limiti di Zellij con un workaround già attivo, non
>   difetti del codice.
> - Restano 2 casi rari scartati dalla review (sezione "Scartati come rari", in fondo alla
>   Fase 22): correggili solo se l'utente lo chiede.
> - Cose in sospeso che non sono fix: sul PC forse il binario (`chezmoi apply
>   ~/.local/bin/zeshij`; il plugin l'utente l'ha aggiornato, vedi "Fase corrente"); la
>   release `v0.1.0` non ha il plugin di F22.7 né la Fase 23 (aggiornala solo su richiesta);
>   l'idea del filepicker `ctrl+f`.

- **Fase corrente**: Fase 23 completa (F23.1–F23.8, D40): le tab delle sessioni vive come
  sotto-righe del picker (sezione "Fase 23" qui sotto), con la review R22 (F23.7). F23.8: il
  plugin di `907c29c` (`2960cb28…`, 3 054 398 byte) è nei dotfiles (commit `8b83c67`) e
  installato sulla VPS (chiesto dall'utente); backup `zeshij.wasm.f28d7ff.bak`. PC: l'utente
  dice di averlo aggiornato il 2026-11-18 con
  `chezmoi git pull -- --ff-only && chezmoi apply ~/.config/zellij/plugins/zeshij.wasm` (non
  controllato da qui). Quel comando non applica `~/.local/bin/zeshij`: se il PC non ha ancora il
  binario `10822fe7…` (F22.6), serve `chezmoi apply ~/.local/bin/zeshij`. Il binario non cambia
  nella Fase 23. Release `v0.1.0` non aggiornata.
  Fase 22 completa (F22.1–F22.8, D39): fix di F22.4 nel commit `46d0ad1`,
  fix di F22.7 (blacklist) nel commit `f28d7ff`. F22.8: il plugin di `f28d7ff` (`372be0f7…`)
  è nei dotfiles (commit `98da091`) e installato sulla VPS; la release `v0.1.0` **non** lo
  contiene (l'utente ha chiesto solo i dotfiles), il binario non cambia (`10822fe7…`); backup
  `zeshij.wasm.46d0ad1.bak`.
  La release `v0.1.0` è pubblicata dall'utente (2026-11-17, tag su `ffde62b`); il 2026-11-18,
  per scelta dell'utente, i suoi asset sono stati sostituiti con `--clobber` dalla build di
  `46d0ad1` (F22.5: archivio `202e19f9…`, plugin `8e8e4715…`, binario `10822fe7…`), il tag
  resta su `ffde62b`. F22.6: gli stessi file nei dotfiles (commit `f764c35`) e installati sulla
  VPS `ov-beb073`; backup `zeshij.wasm.ffde62b.bak`, `zeshij.bin.ffde62b.bak` e
  `dist-v0.1.0-ffde62b/` in `~/.claude/tmp/zeshij-install-backup/`. Il PC non è aggiornato da
  questa sessione: lì serve
  `chezmoi git pull -- --ff-only && chezmoi apply ~/.config/zellij/plugins/zeshij.wasm ~/.local/bin/zeshij`.
  Fase 21 completa (D38): `ctrl+n` nel picker crea una sessione nuova, nome
  poi layout; `ctrl+j`/`ctrl+k` muovono il cursore (commit `ae47c60`); fix dell'incolla in
  `ctrl+r` (`01c8757`) e della review R15 (`3f7ce19`, D38.7), 284 test. Plugin `180b672a…` e
  binario `93027d3c…` della release (F21.4) installati sulla VPS `infomaniak` (`ov-beb073`) e nei
  dotfiles (commit `c61d247`); backup in `~/.claude/tmp/zeshij-install-backup/`
  (`zeshij.wasm.f20.bak`, `zeshij.wasm.f21-ae47c60.bak`, `zeshij.wasm.f21-3f7ce19.bak`,
  `zeshij.bin.d2872fb.bak`). Il PC ha ancora il plugin di F19: lì serve
  `chezmoi git pull -- --ff-only && chezmoi apply ~/.config/zellij/plugins/zeshij.wasm ~/.local/bin/zeshij`.
  Le sessioni Zellij aperte prima usano il `.wasm` vecchio fino alla chiusura.
- **Fase 20** completa (D37): `ctrl+r` rinomina la sessione viva selezionata (commit `785d28b`).
- **Fase 19** (PLAN.md, D35, D36): eseguibile `zeshij` con help, man e
  completamento, client sottile del plugin dentro e fuori Zellij. **Fase 19 completa**
  (F19.0–F19.11), due giri di review (D36.20, D36.21), P32 risolto (D36.22). Prove dal vivo: `~/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Personali-20261023-zeshij/2e42e71b-857d-4375-bc1d-7a8639080beb/scratchpad/f19-live.mjs` (59 controlli, 2 giri
  completi PASS dopo i fix del primo e del secondo giro di review); esempi del README: `~/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Personali-20261023-zeshij/2e42e71b-857d-4375-bc1d-7a8639080beb/scratchpad/readme-check.sh`. F19.10: binario, man
  page, completamento e plugin nei dotfiles (commit `cd28bb3`, poi binario con il fix di P33 in
  `ae59804`; funzione zsh tolta, backup in `~/.claude/tmp/zeshij-install-backup/`), applicati
  sul PC e sulla VPS `infomaniak` (stesso backup sulla VPS; lì `man` non è installato).
  F19.11: `scripts/release.sh`, release `v0.1.0` in bozza su GitHub (il tag nasce alla
  pubblicazione). F21.4 (2026-11-17): bozza rigenerata da `ffde62b`, con le Fasi 20 e 21; URL
  provvisorio https://github.com/ichelema/zeshij/releases/tag/untagged-d524933f446a20b1c29f;
  asset scaricato e sha256 uguale al locale. P33 (bridge visibili nella
  barra di zj-radar per 5 minuti) risolto (D36.24). La bozza va pubblicata dall'utente.
  Le sessioni Zellij aperte prima dell'installazione usano il `.wasm` vecchio fino alla chiusura.
  Build del CLI: `cargo build -p zeshij-cli` → `target/debug/zeshij`. Attenzione: `cargo build`
  nella radice compila il plugin nativo con lo stesso nome e sovrascrive quel file
  (`zt.sh cli` compila il CLI da solo).
  Fase 18 completa. La preview di una sessione viva
  è la miniatura della tab attiva, come `tmux choose-tree` (D34); P26: dopo un resize
  `dump-screen` unisce le righe ridistribuite. Config dell'utente: `width = "95%"`,
  `height = "90%"` (commit `3aa4309` dei dotfiles). F18.4: build di `9153c23` (sha256 `3eb59d8d…`)
  nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm`; commit `427bd35` dei dotfiles.
  Fase 17 completa: `[tui] width`/`height` in celle (`130`) o
  percentuale (`"80%"`), come Zellij (D33). F17.4: la build di `f433dea` (sha256 `1e65b200…`)
  è nel sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm`; commit `622a4b5` dei
  dotfiles con push; backup dei `.wasm` di F16 in `~/.claude/tmp/zeshij-install-backup/*.f16.bak`.
  F17.5: il link del tour è stato rimosso; `~/.config/zeshij/zeshij.toml` è ora un file vero
  con i progetti dell'utente (trinity, zeshij, hindsight-mod, dotfiles, claude, obsidian),
  preview con `eza`, `width = 130`; senza `windows` né `[[wildcard]]` (commit `9f5d5c1` dei dotfiles),
  così le sessioni usano il `default_layout "zsh"` dell'utente. Il file è in chezmoi solo per il VPS (dato `vps`, `.chezmoiignore.tmpl`;
  commit `7d70afc` dei dotfiles con push).
  Fase 16 completa: `[tui] width` e `height` (D32); il guard floating evita P25. F16.4: build
  `2b9e68b` (sha256 `7446dd98…`), commit `2533b0d` dei dotfiles.
  Fase 15 completa: fix di P24 (D31), build installata nei dotfiles.
  Fase 14 completa: il file di config è `zeshij.toml`, in
  `$XDG_CONFIG_HOME/zeshij/` (senza `XDG_CONFIG_HOME`: `~/.config/zeshij/`), senza ripiego su
  `sesh.toml` (D30). Fase 13: comando `preview <nome>` della pipe (D29, P22,
  P23). Fase 12: `list --icons-exclude` (D28). Fase 11:
  `list -n`/`--no-color` (D27). Fase 10: `connect -r`/`--root` (D26). Fase 9: il progetto si
  chiama **zeshij** (D25), licenza MIT, remote privato `origin` =
  `https://github.com/ichelema/zeshij`; la cartella locale resta `zesh`.
- **Ultimo passo completato**: F23.8 (plugin di `907c29c` nei dotfiles, commit `8b83c67`, e
  sulla VPS). Prima: F23.7 (review R22 su Sonnet, effort xhigh: 4 finding bassi
  corretti, 298 test del plugin, 6 mutazioni prese, dal vivo 10 su 10). Prima: F23.6 (README,
  D40, registri, commit `055e257`). Prima: F23.5 (299 test del
  plugin, 25 + 12 del CLI, 6 mutazioni prese; dal vivo `f23-live.sh` nella scratchpad della
  sessione `53b4ab00`, 10 su 10 PASS, plugin di F22.8 9 FAIL su 10). Prima: F22.8 (plugin di
  `f28d7ff` nei dotfiles, commit `98da091`).
  Prima: F22.7 (P38, D39.6: la blacklist prova anche il nome con il separatore riportato a `/`;
  292 test del plugin; dal vivo PASS, release FAIL; commit `f28d7ff`). Prima: F22.6 (dotfiles con i file della release aggiornata, commit
  `f764c35`). Prima: F22.5 (asset della `v0.1.0` sostituiti dalla build di `46d0ad1`, note
  aggiornate, download controllato con `sha256sum -c`). Prima: F22.4 (P37, D39.5: nel picker il `session_separator` di un solo
  carattere conta come `/`, nella query e nel nome, anche nel modo alias; review R21: 3 finding
  bassa, corretti; 290 test del plugin, 25 + 12 del CLI; dal vivo 3 su 3, la release
  `180b672a…` FAIL). Prima: F22.3 (P36, D39.4: dopo un segnale il binario rimuove il bridge e
  muore per lo stesso segnale, anche dal thread principale; 285 test del plugin, 25 + 12 del
  CLI; dal vivo 10 su 10). Prima: F22.2 (P35, D39.3: risposta `resurrecting session X` per una
  sessione EXITED, il CLI aspetta il socket del server resuscitato; 285 test del plugin, 25 + 11
  del CLI; dal vivo 10 su 10). Prima: F22.1 (P34, D39.1: il CLI trova il socket di una sessione
  nuova anche con Zellij 0.46; `connect` fuori da Zellij da 11,4 s a 1,8 s). Prima: F21.5 (plugin `180b672a…` e binario `93027d3c…` della release
  nei dotfiles, commit `c61d247`, al posto di `b2d75ab8…` e `f84605ff…`; applicati sulla VPS).
  F21.4: release `v0.1.0` in bozza rigenerata da `ffde62b` con rustc 1.99.1 (archivio
  `6816f7f6…`). F21.3: fix della review R15, plugin nei dotfiles.
- **Storico dei passi** (Fasi 14–19): F19.9. Test: 276 del plugin, 28 del CLI (18 unit, 10
  d'integrazione con un `zellij` finto), clippy pulito (workspace e wasm), `zeshij.wasm`
  3 216 064 byte con rustc 1.92. Commit `77792db`, `070a8be`, `9cc1c9c`, `8a529c8` e quello di
  F19.9.
  Fase 18: F18.4. F18: 267 test PASS, 10 mutazioni prese
  (`~/.claude/tmp/f18/mutate.sh`), clippy pulito (nativo e wasm), `zeshij.wasm` 3 021 987 byte;
  dal vivo `~/.claude/tmp/f18/f18-live.mjs` (11 controlli) PASS.
  F17.5. F17: 265 test PASS, 4 mutazioni prese, clippy pulito,
  `zeshij.wasm` 3 014 137 byte; dal vivo `f17-live.mjs` (22 controlli) PASS; config
  dell'utente provata nel server isolato (`list -j -c`, `preview`, picker 130 colonne,
  `connect zeshij` con la tab `git`). F16.3: 265 test PASS, 3 mutazioni prese, clippy pulito (nativo
  e wasm), `zeshij.wasm` 2 998 627 byte; dal vivo `f16-live.mjs` (15 controlli) e regressione
  `f8-live.mjs` (26) PASS. Lo script è nella scratchpad della sessione `afe7ff06`:
  `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/afe7ff06-2a11-4997-bc7e-36e312ca0896/scratchpad`.
  F15.4: la build di `c54c132` (sha256 `ccf6ac6a…`) è nel
  sorgente chezmoi e in `~/.config/zellij/plugins/zeshij.wasm`; commit `10e86b7` dei dotfiles
  con push. F15.3: commit del fix di P24 (D31) e push di `main`. 263 test
  PASS, 5 mutazioni prese, clippy pulito (nativo e wasm); dal vivo `stuck-repro.mjs` PASS e
  regressioni `f12-live.mjs` (11), `f13-live.mjs` (23) e `fn-live.mjs` (11) PASS. Gli script
  della Fase 15 sono nella scratchpad della sessione `e4aea111`:
  `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/e4aea111-5120-4200-bb89-a239c0581373/scratchpad`.
  F14.5: build di `ff4bfd1` (sha256 `ce831c0c…`, sostituita in F15.4); commit `2794ed2` dei
  dotfiles con push; link del tour
  in `~/.config/zeshij/zeshij.toml` (→ `/mnt/data/test_zeshij/zeshij.toml`); `tour-live.mjs`
  PASS. F14.4: commit "feat!: config file zeshij.toml instead of sesh.toml (phase 14)" e push di
  `main`. 262 test PASS, clippy pulito, `zeshij.wasm` 2 992 284 byte; dal vivo 9 controlli PASS
  con `f14-live.mjs`, regressioni PASS con `f8-live.mjs` (26), `f10-live.mjs` (15),
  `f11-live.mjs` (11), `f12-live.mjs` (11) e `f13-live.mjs` (23). Gli script sono nella
  scratchpad della sessione `552afb26`:
  `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/552afb26-f42a-4992-b54e-c8abe289bdc7/scratchpad`.
- **Prossimo passo**: nessuno pianificato; aspetta una richiesta dell'utente. In sospeso:
  plugin e binario sul PC (comando sopra). Fuori dalla Fase 21, salvo richiesta: la directory
  della sessione nuova con un filepicker (`ctrl+f` del session-manager).
- Prove dal vivo solo con `scripts/zt.sh`: mai pipe, sessioni o comandi verso il
  server Zellij reale (P28).
- **Risposte dell'utente alle domande della Fase 19** (2026-10-31):
  1. Il limite di 20 agenti non vale più: subagenti quando servono, compresa una review
     avversaria a fine fase.
  2. Help del binario in inglese, come sesh e i messaggi del plugin.
- **Push** (2026-10-31): `~/.gitconfig` non ha più l'helper di `gh` di P21; usa
  `git -c credential.helper= -c 'credential.helper=!gh auth git-credential' push`.
- **Prototipi di riferimento** (solo lettura, il binario usa un PTY suo al posto di `script`):
  `~/.claude/tmp/claude-1001/-Dati-AI-Claude-Trinity/70982b5d-f66e-4f7d-8739-97a617878df0/scratchpad/proto/`.
- **Voci di sesh ancora fattibili** (tabella data all'utente nella Fase 10):
  `clone`, `picker --no-alias-auto` (`preview <nome>` fatto nella Fase 13).
  Altre idee: `[default_session] layout`, refresh periodico della preview.
- **Bloccanti**: nessuno.
- **Ambiente di test dal vivo**: sessioni `zt-*` nel server isolato (`~/.claude/tmp/zt`);
  `scripts/zt.sh stop <sessioni>` le chiude. Un server tiene in cache il modulo WASM: dopo
  `cargo wasm` serve una sessione nuova (o `start-or-reload-plugin`). Un `Escape` per comando
  (P14). zt.sh passa sempre `config`: per provare il default, pipe a `file:<wasm>` su un server
  con `XDG_CONFIG_HOME=$ZT/xdg` (`f14-live.mjs`, D30.8).

### Note
- I worktree e i branch della Fase 3 sono stati rimossi (F7).
- Sorgente Zellij v0.45.1 (sola lettura) nella scratchpad della sessione:
  `~/.claude/tmp/claude-1001/-mnt-data-Sviluppo-Progetti-zesh/e4aea111-5120-4200-bb89-a239c0581373/scratchpad/src/zellij`
  (in una nuova sessione la scratchpad cambia: riclona con
  `git clone --depth 1 --branch v0.45.1 https://github.com/zellij-org/zellij`).

## Fase 22 — fix della review R16–R19 (un fix per sessione)

Review di tutto il codice del 2026-11-17 (chiesta dall'utente, agenti 27–30): 4 difetti reali,
3 casi rari scartati (in fondo). L'utente li corregge **uno per sessione**, nell'ordine
F22.1 → F22.4: ogni sessione fa solo il primo passo `DA FARE`.

### Regole di ogni sessione

1. Prendi il primo passo con stato `DA FARE`. Non toccare gli altri.
2. Rileggi il codice citato: le righe sono quelle di `f4339b2` e possono essere cambiate.
   Conferma il difetto prima del fix.
3. Prima il test che fallisce, poi il fix (come F20.1 e F21.1).
4. Controlli: `cargo test --workspace` e `cargo clippy --workspace --all-targets`; se cambia il
   plugin, anche clippy per `wasm32-wasip1` e `cargo wasm`.
5. Prove dal vivo solo con `scripts/zt.sh` (P28). Il server isolato usa lo `zellij` di sistema,
   ora 0.46.0. `f19-live.mjs` non esiste più (scratchpad cancellata): scrivi la prova nella
   scratchpad della sessione.
6. Non copiare `target/` nella scratchpad: è su `/` (20 GB), e R16 l'ha riempito al 100%. Per
   una build separata usa una cartella sotto `/mnt/data`.
7. A fine fix:
   - stato `FATTO` nel passo, con commit e note;
   - riga F22.x in `memorie/task.md`, problema in `memorie/problemi.md` (da P34), decisioni in
     `memorie/decisioni.md` (D39.x) se ce ne sono;
   - "Prossimo passo" in "Stato attuale" → il passo dopo;
   - riscrivi "Consegna al turno dopo".
8. Commit solo con il consenso dell'utente. Non toccare dotfiles, VPS e release. Dopo F22.4
   chiedi all'utente se rigenerare la bozza della release (come F21.4) e aggiornare i dotfiles
   (come F21.5).

### Consegna al turno dopo

- 2026-11-18 (F22.4–F22.6, sessione `4095125f`): la Fase 22 è chiusa. F22.4 nel commit
  `46d0ad1` dopo la review R21 (3 finding bassa, corretti). La bozza non esisteva più:
  l'utente aveva pubblicato `v0.1.0`; per sua scelta gli asset sono stati sostituiti
  (`gh release upload --clobber`, note con sha nuovi, Zellij 0.45.x o 0.46.x e una riga
  "Asset aggiornati il 2026-11-18" con il commit). Dotfiles: commit `f764c35` con push, applicati
  solo i due target sulla VPS. Per il turno dopo:
  - nessun passo aperto nella Fase 22; dopo F22.4–F22.6 l'utente ha chiesto anche F22.7 (caso
    scartato della blacklist, commit `f28d7ff`) e F22.8 (solo dotfiles, commit `98da091`): i
    dotfiles hanno un plugin (`372be0f7…`) più nuovo di quello della release (`8e8e4715…`);
  - nel sorgente chezmoi ci sono modifiche dell'utente in sospeso in
    `dot_claude/mods/jev-skill-suggestion/` (5 file): non toccarle;
  - le cartelle lasciate da R21 (`/mnt/data/review-f224-*`) e il download di controllo della
    release (`/mnt/data/dl-v010.*`) sono state cancellate con il consenso dell'utente;
  - questo host è la VPS `ov-beb073`, rustc 1.99.1 dai pacchetti Arch;
  - `f224-live.sh`, `f221-dist.sh` e `f222-dist.sh` (copie con il binario di `dist/`) sono nella
    scratchpad della sessione `4095125f`; `f223-live.sh` e `loop.sh` in quella di `619cc107`;
    `f221-live.sh` e `f222-live.sh` in quelle di `16be7298` e `ab36ca39`.

### F22.1 — Il CLI cerca il socket con il nome della sessione: con Zellij 0.46 aspetta 10 s (FATTO)

- **Dove**: `cli/src/bridge.rs:368-374` (attesa del socket dopo `creating session X`),
  `cli/src/bridge.rs:269-273` (`create_bridge` → `READY_SESSION`), `cli/src/main.rs:421-438`
  (`wait_for_quiet_servers`, esenzione del bridge per nome).
- **Difetto**: il codice cerca `sockets().join(<nome sessione>)`. Zellij 0.46 chiama il socket
  di una sessione nuova con un id esadecimale: `zellij-utils-0.46.0/src/consts.rs:293`
  (`new_session_socket_path_in` → `sessions::register_session`; mappa nome → id in
  `session_index.sqlite`).
- **Effetto**: fuori da Zellij, ogni `connect`/`mkdir` che crea una sessione aspetta tutti i 10 s
  di `SWITCH_WAIT`, poi fa un solo controllo di `arrived`. Se il controllo fallisce, il comando
  esce con 1 (`no client reached the session`). L'esenzione del bridge non vale più: circa
  300 ms in più a ogni chiamata dopo la creazione del bridge.
- **Prova**: sul PC `zellij --version` = 0.46.0 (`zellij-git`, installato il 2026-11-10). In
  `$XDG_RUNTIME_DIR/zellij/contract_version_1/` i socket di `Shell` e `Default` si chiamano
  `9e6589ead3e0` e `dd72920f1d6a`. Non provato dal vivo.
- **Fix proposto** (vale per 0.45 e 0.46, senza leggere SQLite):
  - leggi i nomi della cartella dei socket prima della pipe; dopo `creating session X` aspetta un
    socket nuovo (assente prima, diverso dal bridge) al posto di `sockets().join(target)`;
  - in `create_bridge` fai lo stesso confronto prima/dopo `attach --create-background` e metti in
    `READY_SESSION` il nome del socket nuovo (ripiego: il nome della sessione, se i socket nuovi
    non sono esattamente uno);
  - il confronto in una funzione pura, con test come quelli di `quiet_wait`.
- **Da controllare**: se il panic di P32 (`RemoveClient` senza sessione) c'è ancora in
  `zellij-server` 0.46 (sorgente non nel registry: `git clone --depth 1 --branch v0.46.0
  https://github.com/zellij-org/zellij` nella scratchpad); se il plugin compilato con
  `zellij-tile =0.45.1` funziona tutto sulla 0.46 (non analizzato); la versione di Zellij sulla VPS.
- **Prova dal vivo**: `scripts/zt.sh cli`, `zeshij connect <cartella nuova>` da fuori Zellij;
  misura il tempo prima e dopo il fix (atteso circa 1 s, oggi più di 10 s).
- **Fatto** (2026-11-17, P34, D39): `socket_names`, `new_sockets` (funzione pura, test
  `a_new_session_is_a_socket_that_was_not_there`), `READY_SESSION` → `READY_SOCKET`,
  `session_sockets` (solo i file di tipo socket: 0.46 crea anche `.<id>.lock`). Dal vivo
  (`f221-live.sh`): prima 11,4 s, dopo 1,7–1,8 s; 0 bridge, 0 panic. README: Zellij 0.45.x o
  0.46.x. Da controllare: P32 assente in `zellij-server` 0.46.0 (crate di crates.io, nessun
  `unwrap` su `session_data` in `RemoveClient`); plugin con `zellij-tile =0.45.1` su 0.46.0:
  pipe, permessi, creazione e switch funzionano dal vivo, nessuna analisi completa delle API;
  Zellij sulla VPS: 0.46.0. Commit `38dfc17`.

### F22.2 — `connect` a una sessione EXITED da fuori Zellij non aspetta il socket del server nuovo (FATTO)

- **Dove**: `cli/src/bridge.rs:368` (`if answer.starts_with("creating session ")`); risposta del
  plugin in `src/app.rs:1296` (`switch_to`); la sessione EXITED arriva da `find_session`
  (`src/app.rs:964-975`).
- **Difetto**: per una sessione EXITED il plugin risponde `switching to session X`, ma lo switch
  la resuscita e avvia un server nuovo (E5). Il CLI non aspetta il suo socket e sonda subito con
  `clients()` ogni 50 ms: è la corsa di P32, che D36.22 ha chiuso solo per `creating session`.
- **Effetto**: a volte la sessione resuscitata muore (panic `zellij-server/src/lib.rs:1462` in
  0.45.1) e il comando esce con 1 dopo 10 s. Dedotto dal meccanismo di P32, non provato dal vivo.
- **Fix proposto**: il plugin risponde `resurrecting session X` per una sessione EXITED;
  `destination()` (`cli/src/bridge.rs:212`) accetta il prefisso; l'attesa del socket nuovo di
  F22.1 vale anche per questa risposta. Da aggiornare: `README.md:462` (elenco delle risposte), i
  test di `app.rs` e di `destination`. Se l'utente non vuole cambiare il testo della risposta,
  cerca un'altra strada che non sondi prima del socket nuovo.
- **Prova dal vivo**: in `zt.sh` una sessione EXITED (come S5 in `memorie/test.md`:
  `save-session`, poi `Ctrl q`), poi `zeshij connect <sessione>` da fuori, 10 volte; nessun
  `panicked` in `scripts/zt.sh log`.
- **Fatto** (2026-11-17, P35, D39.3): `switch_to` risponde `resurrecting session X` se la
  sessione non è viva; `destination` accetta il prefisso; `starts_server` decide l'attesa del
  socket nuovo. Test `connect_to_an_exited_session_answers_resurrecting` e
  `a_created_or_resurrected_session_starts_a_server`. Dal vivo (`f222-live.sh`, sessione
  `ab36ca39`): 10 su 10 in 1,7–2,7 s, 0 bridge, 0 panic; regressione `f221-live.sh` 3 su 3.
  README: elenco delle risposte. Commit `87112ef` con il consenso dell'utente.

### F22.3 — Ctrl-C su `zeshij` fuori da Zellij non ferma il ciclo o lo script che lo chiama (FATTO)

- **Dove**: `cli/src/bridge.rs:157-162` (thread di `guard_signals`).
- **Difetto**: dopo `cleanup()` il thread esce con `std::process::exit(128 + n)`. La shell vede
  un'uscita normale (130), non una morte per segnale, e continua il ciclo. Il commento alla riga
  144 promette invece "end the run as the signal would".
- **Prova** (2026-11-17, zsh interattivo in un pty, un figlio che fa come il binario): con
  `exit(130)` il ciclo `for i in 1 2 3` arriva alla fine; con il segnale rilanciato si ferma al
  primo Ctrl-C. Lo stesso vale per bash.
- **Fix proposto**: dopo `cleanup()`, rimetti `SigHandler::SigDfl` per quel segnale e mandalo a
  sé stessi (`nix::sys::signal::kill(Pid::this(), sig)`); `exit(128 + n)` resta come ripiego.
- **Test**: in `cli/tests/`, con lo `zellij` finto che resta appeso su
  `attach --create-background` (nuova variabile `FAKE_*`): manda SIGINT al binario e controlla
  `status.signal() == Some(2)`. Prova dal vivo solo con `zt.sh cli` (P28).
- **Fatto** (2026-11-18, P36, D39.4): `SIGNALED` salvato da `on_signal`; `cleanup()` rimuove il
  bridge, poi rimette `SigDfl` e chiama `raise`. Secondo caso trovato dal vivo: il Ctrl-C del
  terminale uccide anche la chiamata a `zellij` in corso, e il thread principale usciva con 1.
  Test `ctrl_c_outside_zellij_removes_the_bridge_and_dies_by_the_signal` (SIGINT al gruppo, 5
  giri, `FAKE_HANG`). Dal vivo (`f223-live.sh` con `loop.sh`, sessione `619cc107`): 10 su 10, il
  ciclo bash si ferma al giro 1, 0 bridge, 0 panic; binario di `313a0d3`: `LOOP-RC 1 130`, il
  ciclo continua. Regressioni `f221-live.sh` e `f222-live.sh` 3 su 3. Review R20 (agente 31): 3
  finding bassa, tutti corretti: `cleanup()` rimette i gestori al default (segnale perso prima
  dell'`exec`), `create_bridge` chiama `cleanup()` prima dell'errore, test a 30 giri con stderr
  vuoto. Stessi risultati dal vivo dopo i fix. Commit `ced11ca` e push con il consenso
  dell'utente.

### F22.4 — Nel picker una query con `/` non trova le sessioni nominate con `∕` (FATTO)

- **Dove**: `src/matcher.rs:180-188` (`searchable`), `FilterOptions` (`src/matcher.rs:59`),
  `filter_opts` (`src/app.rs:859`).
- **Difetto**: `naming::zellij_session_name` scrive `/` come `session_separator` (default `∕`,
  U+2215). Il filtro confronta la query così com'è: né `/` né lo spazio di `separator_aware`
  corrispondono a `∕`.
- **Effetto**: la sessione `repo∕sub` (namer git su una sottocartella del repo, oppure
  `dir_length` ≥ 2) non compare se scrivi `repo/sub` o `o/s`. Con `hide_duplicates` è già tolta
  anche la riga zoxide o `[[session]]` con lo stesso path: non resta nessuna riga. Con sesh la
  query trova la sessione. Provato da R18 con un test nativo.
- **Fix proposto**: normalizza nello stesso modo la query e il nome. Se `session_separator` è un
  solo carattere, quel carattere diventa `/` (con `separator_aware` diventa spazio, come `/`).
  Nuovo campo in `FilterOptions` (per esempio `separator: Option<char>`), riempito da
  `self.opts.session_separator` in `filter_opts`; `None` in `src/app.rs:2052` e nei test. La
  sostituzione è carattere per carattere: le posizioni dell'evidenziazione restano valide.
- **Attenzione**: non normalizzare solo il nome: con `session_separator = "_"` la query `my_app`
  non troverebbe più `my_app`. Un separatore di più caratteri resta com'è, con un commento
  `ponytail:`.
- **Test**: `repo∕sub` trovato da `repo/sub` e da `o/s`, con `separator_aware` falso e vero; con
  il separatore `_` la query `my_app` trova ancora `my_app`.
- **Fatto** (2026-11-18, P37, D39.5): `FilterOptions::separator`, `searchable` riceve le opzioni
  e cambia il separatore in `/` prima di `separator_aware`; `filter_opts` lo riempie solo con un
  separatore di un solo carattere (commento `ponytail:`). Test
  `slash_in_the_query_matches_the_session_separator` (anche le posizioni),
  `an_ascii_session_separator_still_matches_itself` e, nel picker,
  `a_slash_in_the_query_finds_a_session_named_with_the_separator`: prima del fix 3 FAIL. 288 test
  del plugin, 25 + 12 del CLI, clippy pulito (workspace e wasm), `cargo wasm` (3 049 262 byte,
  rustc 1.99.1). Dal vivo (`f224-live.sh`, sessione `4095125f`): 2 su 2 PASS, plugin della
  release `180b672a…` FAIL. README non cambiato (non descrive il confronto). Review R21 (agente
  32, Sonnet, effort max, chiesta dall'utente): 3 finding bassa, tutti corretti (D39.5): il modo
  alias legge il separatore come `/` nei nomi (`slashed`, `/repo/s` trova `repo∕sub`), test del
  separatore `::` per il limite `ponytail:`, `architettura.md`. Dopo i fix: 290 test del plugin,
  clippy pulito (workspace e wasm), `zeshij.wasm` 3 050 107 byte, `f224-live.sh` PASS.

### F22.7 — La blacklist con `/` non nasconde la sessione viva nominata con `∕` (FATTO)

- **Richiesta**: l'utente ha chiesto di correggere il caso scartato della blacklist
  (2026-11-18, "si ok" alla proposta).
- **Difetto**: `config::is_blacklisted` confrontava le regex con il nome così com'è. sesh vede i
  nomi tmux, che hanno `/`: `blacklist = ["^work/scratch$"]` nasconde la riga `[[session]]` ma
  non la sessione viva `work∕scratch`. Stessa causa in `history::pick_last` (`zeshij last`).
- **Fatto** (P38, D39.6): `is_blacklisted(blacklist, name, separator)` prova il nome e il nome con
  il separatore riportato a `/`; `pick_last` riceve il separatore da `last`. Test
  `the_blacklist_reads_the_session_separator_as_slash`, `a_blacklist_with_a_slash_hides_the_live_session_too`
  e un caso nuovo in `last_skips_current_missing_and_blacklisted`: prima del fix 3 FAIL. 292
  test del plugin, 25 + 12 del CLI, clippy pulito (workspace e wasm). Dal vivo (`bl-live.sh`,
  sessione `4095125f`): plugin nuovo PASS, plugin della release `8e8e4715…` FAIL (`bl∕x` in
  `list -t`). Commit `f28d7ff` con push, con il consenso dell'utente. F22.8: plugin nei
  dotfiles (commit `98da091`), non nella release.

### Scartati come rari (non correggere salvo richiesta)

- `src/app.rs:1285-1290`: `connect` verso la sessione corrente chiude l'istanza nascosta anche
  con altre pipe in coda, che ricevono `zeshij: closed`. Serve una pipe simultanea durante
  l'avvio dell'istanza.
- ~~`src/sources.rs:233`: la blacklist confronta il nome con `∕` delle sessioni vive, mentre le
  voci `[[session]]` hanno `/`.~~ Corretto su richiesta dell'utente: F22.7 (P38, D39.6).
- `src/sources.rs:298`: con due `[[session]]` con lo stesso `path` e icone diverse, zeshij prende
  la prima icona e sesh l'ultima.

## Fase 23 — le tab delle sessioni vive come sotto-righe nel picker (D40)

Chiesta dall'utente il 2026-11-18 (sessione `53b4ab00`). Scelte dell'utente: 1 A, 2 sì, 3 sì.

1. Una sessione viva con 2 o più tab mostra sotto il nome una riga per tab (`├`/`└`), sempre
   aperte (A, non `→`/`←`). Con 1 tab resta una riga sola. Con una query la lista resta piatta.
2. Enter su una riga di tab: `switch_session_with_focus(nome, Some(position), None)`; nella
   sessione corrente `go_to_tab(position)` e chiusura del picker (come il session-manager di
   Zellij, `default-plugins/session-manager/src/main.rs:1068-1085`, v0.45.1).
3. Il testo grigio a destra del nome (`show_windows`) mostra solo la tab corrente (con 1 tab:
   quella; senza client e con 2+ tab: niente, P16).
4. La preview di una riga di tab è la miniatura di quella tab: il guscio cattura i pannelli di
   ogni tab. Il refresh della lista conserva la tab selezionata.
5. `ctrl+x` e `ctrl+r` su una riga di tab agiscono sulla sessione. CLI (`list`, `connect`) non
   cambia.

Passi (tutti FATTO): F23.1 guscio · F23.2 cursore · F23.3 render · F23.4 connect e preview ·
F23.5 test e prova dal vivo · F23.6 documenti, commit e push (dotfiles solo su richiesta) ·
F23.7 review R22 e fix (D40, sezione "Review R22") · F23.8 plugin nei dotfiles e sulla VPS.
Rileggendo il diff: il ramo `├` finiva sotto il chip dell'alias, non sotto il nome; corretto
con `badges` (test `icons_and_alias_chips_keep_the_branch_under_the_name`, fallito con la
mutazione). Prova dal vivo: `bash <scratchpad 53b4ab00>/f23-live.sh` (con `ZT_WASM=…` per un
altro plugin).

## Budget agenti

Limite dell'utente fino alla Fase 19: **20 agenti in totale**, tutti usati (20 = parere esterno
della Fase 19). Dal 2026-10-31 il limite non vale più (risposta 1 della Fase 19): subagenti quando
servono, compresa una review avversaria a fine fase. La tabella continua a registrarli.
Le Fasi 14–18 non hanno usato agenti.

| # | Fase | Agente | Scopo | Esito |
| --- | --- | --- | --- | --- |
| 1 | F1 | sesh-liste-ui (deep-reasoner) | Inventario liste, config, nomi, picker, preview → `reference/sesh-liste-ui.md` | fatto |
| 2 | F1 | sesh-connect (deep-reasoner) | Inventario connect, startup, last, clone, layer tmux → `reference/sesh-connect.md` | fatto |
| 3 | F1 | zellij-api (deep-reasoner) | Mappa API Zellij 0.45.1 + esperimenti CLI → `reference/zellij-api.md` | fatto |
| 4 | F1 | prior-art (deep-reasoner) | Progetti simili + harness test → `reference/prior-art.md` | fatto |
| 5 | F2.2 | critica (deep-reasoner) | Critica avversaria di architettura.md | fatto: 3 alta, 5 media, 8 bassa → §13 |
| 6–10 | F3.5 | A1 naming, A2 sources, A3 layout, A4 matcher, A5 ui (subagente del workflow, worktree) | Implementazione dei 5 moduli | fatto: 5/5 PASS, uniti in `ad08047` |
| 11–13 | F6 | R1 fedeltà a sesh, R2 Zellij e sicurezza, R3 UI e prestazioni (`trinity:reviewer`) | Review avversaria in sola lettura | fatto: 15 finding (3 media, 12 bassa) → D19 |
| 14–15 | F6 bis | R4 API Zellij e robustezza, R5 fedeltà a sesh e macchina a stati (`trinity:reviewer`) | Review di F5.3–F5.4 in sola lettura | fatto: 6 finding (2 media, 4 bassa) → D22 |
| 16–17 | F8.7 | R6 fedeltà a sesh e README, R7 robustezza e macchina a stati (`trinity:reviewer`, workflow `zesh-review-f8`, run `wf_725ad846-8b8`) | Review della Fase 8 in sola lettura | fatto: 3 finding bassa → D24; nota di R7 provata dal vivo → P20 |
| 18 | F11.2 | R8 fedeltà di `list -n` a sesh (`trinity:reviewer`, workflow `zeshij-review-f11`, run `wf_771a803b-bde`; ultracode attivo) | Review della Fase 11 in sola lettura | fatto: 1 finding bassa (commento superato in `format.rs`) → corretto; nessun file scritto |
| 19 | F13.2 | R9 pipe `preview` (`trinity:reviewer`, workflow `zeshij-review-f13`, run `wf_bff1e4c5-c7a`; ultracode attivo) | Review della Fase 13 in sola lettura | fatto: 4 finding bassa, tutti corretti (D29.7); nota sulle istanze chiuse non riprodotta (P23); nessun file scritto |
| 20 | F19.0 | parere esterno (`gpt-bridge:deep-reasoner`, modello GPT, chiesto dall'utente) | Architettura del binario: tre contesti, opzioni A/B/C, rischi | fatto: relay come primo pannello (scartato, P27), storico e liste da proteggere (D35.6), test con `zellij` finto |
| 21–22 | F19.8 bis | R10 binario (processi, segnali, PTY, pulizia), R11 contratto binario↔plugin e modifiche al plugin (`trinity:reviewer`, chiesti dall'utente: "fai fare una revisione del codice quando hai finito") | Review avversaria in sola lettura | fatto: 13 finding (5 media, 8 bassa), 11 corretti, 1 lasciato, 1 documentato (D36.20); nessun file scritto |
| 23–25 | F19.8 ter | R12 fix del primo giro, R13 ciclo di vita di `bridge.rs`, R14 documentazione, help e fedeltà a sesh (`trinity:reviewer`, chiesti dall'utente: "fai un altro giro di review") | Secondo giro di review in sola lettura | fatto: 18 finding (1 media, 17 bassa), 13 corretti (D36.21); nessun file scritto nel repository |
| 26 | F21.3 | R15 `ctrl+n` e fix dell'incolla (`trinity:reviewer`, chiesto dall'utente) | Review avversaria in sola lettura | fatto: 4 finding (1 alta, 3 bassa), 3 corretti, 1 lasciato (D38.7); nessun file scritto |
| 27–30 | Fase 22 | R16 `app.rs`, R17 sources/config/paths/history, R18 naming/layout/commands/main/format/matcher/ui, R19 CLI e script (`trinity:reviewer` su Opus, chiesti dall'utente: "fai la review del codice") | Review di tutto il codice in sola lettura, solo casi realistici | fatto: 4 difetti reali → F22.1–F22.4, 3 rari scartati; nessun file scritto nel repository; R16 ha riempito `/` con copie di `target/` nella scratchpad (copie cancellate) |
| 31 | F22.3 | R20 fix dei segnali (`trinity:reviewer` su Sonnet, effort max, chiesto dall'utente: "lancia una review e usa Sonnet Effort Max") | Review avversaria in sola lettura del changeset di F22.3 | fatto: 3 finding bassa, tutti corretti (D39.4); nessun file scritto nel repository; cartelle `/mnt/data/review-f223-target` e `/mnt/data/review-f223-tmp` lasciate fuori dal repository, poi cancellate con il consenso dell'utente |
| 32 | F22.4 | R21 fix del separatore nel picker (`trinity:reviewer` su Sonnet, effort max, chiesto dall'utente: "lancia una review con Sonnet effort max") | Review avversaria in sola lettura del changeset di F22.4 | fatto: 3 finding bassa, tutti corretti (D39.5); nessun file scritto nel repository; cartelle `/mnt/data/review-f224-src`, `/mnt/data/review-f224-target` (1,6 GB) e il file `/mnt/data/review-f224-build.log` lasciati fuori dal repository, poi cancellati con il consenso dell'utente |

Nota: un primo lancio dello stesso workflow è stato fermato dall'utente prima di partire
(nessun agente avviato, non conta nel budget). Nella Fase 19 un primo lancio di gpt-bridge si è
fermato due volte senza lavoro (30 token, nessun tool: collegamento LiteLLM): non conta.
Nella Fase 22 un primo lancio dei 4 reviewer si è fermato subito per il limite d'uso del modello
Fable: non conta; il secondo lancio è girato su Opus.

## Come riprendere

1. Leggi questo file fino in fondo.
2. Leggi [PLAN.md](PLAN.md): le checkbox mostrano cosa è fatto fino alla Fase 19. Le Fasi 20 e
   21 sono solo in `memorie/task.md` e `memorie/decisioni.md` (D37, D38).
3. Leggi [memorie/INDEX.md](memorie/INDEX.md), poi `problemi.md` e `decisioni.md`.
4. Controlla lo stato reale:
   - `git -C /mnt/data/Sviluppo/Progetti/Personali/20261023_zeshij log --oneline | head`
   - `ls /usr/lib/rustlib/` (serve `wasm32-wasip1` per la build)
   - `cargo test` nella radice del progetto e `cargo test -p zeshij-cli`
5. Riprendi dal "Prossimo passo" qui sopra.

## Richieste dell'utente (fonte di verità)

1. Scaricare sesh in locale e pianificare lo stesso progetto come plugin Zellij al posto di tmux.
2. Sistema di memorie strutturato nella cartella del progetto: indice + reference per lavoro
   svolto, task eseguiti, test, problemi incontrati.
3. `PLAN.md` con il piano da eseguire; `RIPRESA.md` per riprendere la sessione.
4. Lavoro autonomo, massimo 20 agenti.
5. Alla fine: report dettagliato all'utente e `README.md`.
6. Dopo il report: portare `mkdir`, `list -b`, `list --json`, `list --format` (Fase 8, D23).
7. "cambiamo nome in zeshij se disponibile aggiungi licenza MIT con il copyright di sesh, si
   remote Github privato per ora" (Fase 9, D25).
8. "porta connect -r" (Fase 10, D26).
9. "adesso porta anche list -n" (Fase 11, D27).
10. "aggiungi il supporto per --icons-exclude" (Fase 12, D28).
11. "adesso aggiungi il supporto alla preview" (Fase 13, D29).
12. "il file di configurazione non deve più chiamarsi sesh.toml ma zeshij.toml" (Fase 14, D30).
13. Nel tour: "quando do il comando zeshij last il prompt si blocca" (Fase 15, P24, D31).
14. "e possibile aumentare la larghezza del pannelo che si apre con picker di zeshij" (Fase 16,
    D32); poi "metti whidh 130" (Fase 17, D33).
15. "ma vedo solo la preview del panel attivo non di tutta la sessione": miniatura in scala
    scelta dall'utente (Fase 18, D34).
16. Un `zeshij help` che si rilasci con il sorgente, come sesh; poi "potrei creare anche io un
    eseguibile in rust che gestisce le sessioni sia fuori sia dentro zellij", con l'help nel
    binario e i comandi inoltrati al plugin; "preferisco più codice ma evitare quell'effetto"
    (il flash del client visibile); "scrivi il piano per la implementazione" (Fase 19, D35).
17. "un tasto ctrl+n per creare una nuova sessione per nome, e se il nome lo lascio vuoto crea un
    nome a caso", "sempre dentro il picker"; poi "mappare ctrl+j e ctrl+k per spostarmi e ctrl+n
    per nuova sessione, e quando si apre nuova sessione mi propone anche il layout da usare come
    va adesso il gestore di sessioni di Zellij" (Fase 21, D38).
18. "fai la review del codice e verifica se ci sono bug", solo casi che possono capitare davvero;
    poi "mettili tutti nel file ripresa e lo fixo uno alla volta in sessioni separate, ogni
    ripresa ne fixa uno, e lascia le istruzioni per il turno dopo" (Fase 22).

## Ambiente

- Remote `origin` = `https://github.com/ichelema/zeshij` (privato). Dal 2026-10-31
  `~/.gitconfig` non ha più l'helper di `gh` (P21): push con
  `git -c credential.helper= -c 'credential.helper=!gh auth git-credential' push`.
- Dal 2026-10-31 Rust viene da `rustup` (stable, rustc 1.92.0; il pacchetto Arch `rust` 1.99.1
  non c'è più); target `wasm32-wasip1` aggiunto con `rustup target add`. 284 test PASS (Fase 21).
  Sulla VPS `ov-beb073` (2026-11-17) `rustup` non c'è: Rust viene dai pacchetti Arch `rust` e
  `rust-wasm` 1:1.99.1-4 (aggiornati il 2026-11-13); con rustc 1.99.1 passano 284 test del
  plugin e 33 del CLI. Un compilatore diverso cambia lo sha256 di `.wasm` e binario.
  Build: `cargo wasm` → `target/wasm32-wasip1/release/zeshij.wasm`.
  Test unitari: `cargo test` (nativo).
- Cartella del progetto: `/Dati/Sviluppo/Progetti/Personali/20261023_zeshij` (`/Dati` è un link
  a `/mnt/data`).
- zellij 0.46.0 dal 2026-11-10 (pacchetto `zellij-git` 0.44.1.r209.gd06f87a-1; prima 0.45.1):
  i socket delle sessioni nuove hanno un id esadecimale, non il nome (F22.1).
- tmux 3.8 (reinstallato il 2026-10-31 con `sudo -A pacman -S tmux`: mancava),
  zoxide 0.10.0, fzf 0.74.5, go 1.27.3, git, gh, bun, mise,
  python 3.13 (mise).
- `sudo` chiede la password: le installazioni di sistema le fa l'utente.
- Nessun display grafico: test dal vivo con `scripts/zt.sh` (zellij in tmux, ambiente isolato
  sotto `~/.claude/tmp/zt`). Lo schermo dei plugin si legge solo con `scripts/zt.sh screen`
  (`dump-screen` è vuoto sui pannelli plugin, problemi.md P3).
- Installazione dell'utente: plugin da chezmoi (`dot_config/zellij/plugins/zeshij.wasm`, alias
  `zeshij` senza `config` in `config.kdl.tmpl`); funzione zsh `zeshij`
  (`dot_config/zsh/functions/zeshij`, `autoload -Uz zeshij`, commit `b4290e4` dei dotfiles;
  dal 2026-10-31, senza argomenti, apre il picker: plugin dentro Zellij, fzf fuori, commit
  `9600345` dei dotfiles; la Fase 19 la sostituisce con il binario, F19.10);
  config `~/.config/zeshij/zeshij.toml`, file vero dei progetti dell'utente (F17.5).
  `~/.config/sesh/` non esiste più. `chezmoi status` ha una modifica dell'utente in
  sospeso su `~/.claude/settings.json` (`MM`): applica solo i target di zeshij, mai un
  `chezmoi apply` completo.
