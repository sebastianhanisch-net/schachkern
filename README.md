# schachkern

Rechenkern der Demo-Reihe „Schachengines“, in Rust. Ein Kern, drei Wege: Kommandozeile (Messungen), Python-Modul (Streamlit-Demos), WebAssembly (Browser).

| Datei | Inhalt |
|---|---|
| `src/brett.rs` | 0x88-Brett, Zugerzeugung, Ziehen und Zurücknehmen, Zobrist-Schlüssel |
| `src/bewertung.rs` | Material, Feldtabellen, volle Bewertung, Merkmale und Gewichte |
| `src/netz.rs` | kleines Netz mit fortgeschriebener erster Schicht (Ganzzahlen) |
| `src/suche.rs` | Negamax mit einzeln schaltbaren Techniken, Ruhesuche, Tabelle, Abtauschwert, Protokoll eines Knotens |
| `src/partie.rs` | Partien zwischen zwei Spielern (Einstellungen, Gewichte, Netz) |
| `src/daten.rs` | Lerndaten aus Partien gegen sich selbst, Merkmalssätze |
| `src/python.rs` | Modul `schachkern` (0.3.0), siehe unten |
| `src/web.rs` | C-Schnittstelle für den Browser: Text hinein, Text heraus, keine Importe |

## Python-Modul

`perft`, `perft_teile`, `legale_zuege`, `stand`, `bewerte`, `bewerte_teile`, `gewichte_von_hand`, `schluessel`, `abtausch`, `suche`, `protokoll`, `wurzelzuege`, `duell`, `daten`, `merkmale`, `netz_pruefen`.

## Bauen (Windows, GNU-Variante, ohne Visual Studio)

```powershell
cargo build --release
```
```powershell
cargo test --release
```
```powershell
cargo build --release --target wasm32-unknown-unknown --lib
```

Python-Modul: In der GNU-Variante fehlt für die übliche Anbindung ein Hilfsprogramm (`as.exe`, von `dlltool` gebraucht). Deshalb wird voll gegen die Bibliothek der Python-Installation gelinkt:

```powershell
$env:PYO3_USE_RAW_DYLIB = "0"; $env:RUSTFLAGS = "-L native=$env:LOCALAPPDATA\Programs\Python\Python314\libs"; maturin build --release --features python
```

Unter Linux (GitHub CI, Streamlit) ist diese Umgehung nicht nötig. `.github/workflows/tests.yml` baut das Linux-Wheel, prüft es mit `tests/test_modul.py` (Sollwerte vom Windows-Bau) und legt bei einem Tag `v*` das Release an.

## Prüfen

`cargo test --release` und, mit installiertem Wheel, `python -m pytest tests`. Vor der Veröffentlichung wurde der Kern zusätzlich Knoten für Knoten gegen eine getrennt geschriebene JavaScript-Fassung verglichen (nicht Teil dieses Repos).
