# Indice delle memorie — zeshij

Questa cartella registra il lavoro sul progetto **zeshij** (fino alla Fase 8 `zesh`, D25): il port di
[sesh](https://github.com/joshmedeski/sesh) come plugin per Zellij al posto di tmux.

Regola d'uso: ogni file ha un solo scopo. Aggiorna il file giusto subito dopo ogni passo,
non a fine sessione. Una voce deve essere comprensibile senza il contesto della chat.

## Registri del lavoro

| File | Contenuto | Quando aggiornarlo |
| --- | --- | --- |
| [lavoro-svolto.md](lavoro-svolto.md) | Diario cronologico: cosa è stato fatto e quando | A fine di ogni fase o blocco di lavoro |
| [task.md](task.md) | Registro dei task: ID, stato, esito, riferimenti | Quando un task parte, cambia stato o finisce |
| [test.md](test.md) | Registro dei test: comando, data, esito, note | Dopo ogni esecuzione di test significativa |
| [problemi.md](problemi.md) | Problemi incontrati: sintomo, causa, soluzione o workaround | Appena un problema è capito, anche se non è risolto |
| [decisioni.md](decisioni.md) | Decisioni tecniche con motivazione e alternative scartate | Quando prendi una decisione non ovvia |

## Reference tecniche (`reference/`)

| File | Contenuto |
| --- | --- |
| [reference/sesh-liste-ui.md](reference/sesh-liste-ui.md) | sesh: sorgenti delle liste, config, naming, ordinamento, dedup, picker, tasti, preview |
| [reference/sesh-connect.md](reference/sesh-connect.md) | sesh: catena di connect, startup command, finestre, wildcard, last, clone, root, layer tmux |
| [reference/zellij-api.md](reference/zellij-api.md) | Mappa operazioni tmux → API plugin Zellij 0.45.1, con firme e permessi verificati |
| [reference/prior-art.md](reference/prior-art.md) | Plugin e tool esistenti per gestire sessioni Zellij: cosa fanno, lezioni utili |
| [reference/architettura.md](reference/architettura.md) | **Contratto di progetto**: vincoli Zellij, moduli e API, flussi, config, nomi, layout KDL, picker, test, deviazioni da sesh |

## Altri file nella radice del progetto

| File | Contenuto |
| --- | --- |
| [../RIPRESA.md](../RIPRESA.md) | Punto di ripresa: stato attuale, prossimo passo, budget agenti |
| [../PLAN.md](../PLAN.md) | Piano da eseguire, con fasi e checkbox |
| [../README.md](../README.md) | Documentazione utente del plugin |
| `../upstream/sesh/` | Clone di sesh usato come riferimento (non versionato) |
