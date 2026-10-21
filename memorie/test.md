# Registro dei test

Formato: una riga per esecuzione significativa. Per i fallimenti, riporta solo le righe
d'errore utili e il link al problema in [problemi.md](problemi.md).

| Data | Tipo | Comando | Esito | Note |
| --- | --- | --- | --- | --- |
| 2026-10-21 | build nativa | `cargo check -q` (scheletro) | PASS | prima build 48 s: scarica e compila zellij-tile 0.45.1 |
| 2026-10-21 | unit test | `cargo test -q` (scheletro) | PASS | 0 test; conferma che `register_plugin!` compila in nativo |
