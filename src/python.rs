//! Python-Modul `schachkern` (bauen mit maturin und --features python).
use crate::bewertung::{self, Gewichte};
use crate::brett::{self, move_name, Move, Position, Regeln};
use crate::daten as lerndaten;
use crate::netz::Netz;
use crate::partie::{self, Spieler};
use crate::suche::{self as kernsuche, Optionen, Sucher, GRUND, STATUS};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};
use std::sync::Arc;

fn stellung(fen: &str, regeln: &str) -> PyResult<Position> {
    let mut pos = Position::from_fen(fen).map_err(PyValueError::new_err)?;
    pos.regeln = Regeln::lesen(regeln).map_err(PyValueError::new_err)?;
    Ok(pos)
}

fn optionen(text: &str) -> PyResult<Optionen> {
    Optionen::lesen(text).map_err(PyValueError::new_err)
}

fn netz_lesen(daten: &[u8]) -> PyResult<Arc<Netz>> {
    Netz::lesen(daten).map(Arc::new).map_err(PyValueError::new_err)
}

fn spieler(einstellungen: &str, gewichte: Option<Vec<i32>>, netz: Option<&[u8]>) -> PyResult<Spieler> {
    let o = optionen(einstellungen)?;
    let gewichte = gewichte.map(|w| Gewichte::aus_liste(&w)).transpose().map_err(PyValueError::new_err)?;
    let netz = netz.map(netz_lesen).transpose()?;
    if o.netz && netz.is_none() {
        return Err(PyValueError::new_err("eval=netz braucht eine Netzdatei"));
    }
    Ok(Spieler { o, gewichte, netz: if o.netz { netz } else { None } })
}

fn stellung_nach(fen: &str, zuege: &[String]) -> PyResult<Position> {
    let mut pos = stellung(fen, "")?;
    for z in zuege {
        pos.play_uci(z).map_err(PyValueError::new_err)?;
    }
    Ok(pos)
}

fn feldname(sq: usize) -> String {
    format!("{}{}", (b'a' + (sq & 7) as u8) as char, (sq >> 4) + 1)
}

fn figurzeichen(p: u8) -> String {
    let c = b" pnbrqk"[usize::from(p & 7)] as char;
    (if p >> 3 == 0 { c.to_ascii_uppercase() } else { c }).to_string()
}

fn statistik<'py>(py: Python<'py>, s: &kernsuche::Statistik) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    for (name, wert) in [
        ("tt_anfragen", s.tt_anfragen), ("tt_treffer", s.tt_treffer), ("tt_abschluesse", s.tt_abschluesse),
        ("schnitte", s.schnitte), ("schnitte_erster", s.schnitte_erster), ("null_versuche", s.null_versuche),
        ("null_schnitte", s.null_schnitte), ("rfp", s.rfp), ("fut", s.fut), ("lmp", s.lmp), ("see_weg", s.see_weg),
        ("lmr_gekuerzt", s.lmr_gekuerzt), ("lmr_nach", s.lmr_nach), ("pvs_nach", s.pvs_nach), ("asp_fehl", s.asp_fehl),
        ("netz_bewertungen", s.netz_bewertungen), ("netz_aenderungen", s.netz_aenderungen),
    ] {
        d.set_item(name, wert)?;
    }
    Ok(d)
}

fn namen(zuege: &[Move]) -> Vec<String> {
    zuege.iter().map(|&m| move_name(m)).collect()
}

/// Anzahl der Zugfolgen bis zur Tiefe.
#[pyfunction]
#[pyo3(signature = (fen, tiefe, regeln=""))]
fn perft(py: Python<'_>, fen: &str, tiefe: u32, regeln: &str) -> PyResult<u64> {
    let mut pos = stellung(fen, regeln)?;
    Ok(py.detach(|| brett::perft(&mut pos, tiefe)))
}

/// Anzahl der Zugfolgen je erstem Zug.
#[pyfunction]
#[pyo3(signature = (fen, tiefe, regeln=""))]
fn perft_teile(py: Python<'_>, fen: &str, tiefe: u32, regeln: &str) -> PyResult<Vec<(String, u64)>> {
    let mut pos = stellung(fen, regeln)?;
    Ok(py.detach(|| brett::perft_teile(&mut pos, tiefe).into_iter().map(|(m, n)| (move_name(m), n)).collect()))
}

#[pyfunction]
#[pyo3(signature = (fen, regeln=""))]
fn legale_zuege(fen: &str, regeln: &str) -> PyResult<Vec<String>> {
    Ok(namen(&stellung(fen, regeln)?.legal_moves()))
}

/// Führt die Züge ab der Stellung aus und beschreibt, wo die Partie dann steht.
#[pyfunction]
#[pyo3(signature = (fen, zuege=Vec::new(), regeln=""))]
fn stand<'py>(py: Python<'py>, fen: &str, zuege: Vec<String>, regeln: &str) -> PyResult<Bound<'py, PyDict>> {
    let mut pos = stellung(fen, regeln)?;
    for z in &zuege {
        pos.play_uci(z).map_err(PyValueError::new_err)?;
    }
    let d = PyDict::new(py);
    d.set_item("fen", pos.to_fen())?;
    d.set_item("legal", namen(&pos.legal_moves()))?;
    d.set_item("schach", pos.in_check())?;
    d.set_item("ende", pos.ende())?;
    d.set_item("wiederholungen", pos.repetitions())?;
    d.set_item("halbzuege", pos.half)?;
    Ok(d)
}

/// Bewertung der Stellung ohne Suche, aus Sicht der Seite am Zug.
#[pyfunction]
#[pyo3(signature = (fen, einstellungen="", gewichte=None, netz=None))]
fn bewerte(fen: &str, einstellungen: &str, gewichte: Option<Vec<i32>>, netz: Option<&[u8]>) -> PyResult<i32> {
    let s = spieler(einstellungen, gewichte, netz)?;
    let pos = stellung(fen, "")?;
    Ok(match &s.netz {
        Some(n) => {
            let mut acc = vec![0; 2 * n.h];
            n.frisch(&pos.board, &mut acc);
            n.wert(&acc, pos.side)
        }
        None => {
            let w = s.gewichte.unwrap_or_else(Gewichte::von_hand).ohne(s.o.ohne);
            bewertung::bewerte(&pos, s.o.bewertung, &w)
        }
    })
}

/// Die Handbewertung zerlegt: (Phase 0..24, [(Merkmalsart, Feld oder "", "w"/"b", Mittelspiel, Endspiel)]),
/// Werte aus Sicht von Weiß, mit Vorzeichen.
#[pyfunction]
#[pyo3(signature = (fen, einstellungen="eval=full", gewichte=None))]
#[allow(clippy::type_complexity)]
fn bewerte_teile(fen: &str, einstellungen: &str, gewichte: Option<Vec<i32>>) -> PyResult<(i32, Vec<(String, String, String, i32, i32)>)> {
    let s = spieler(einstellungen, gewichte, None)?;
    let pos = stellung(fen, "")?;
    let w = s.gewichte.unwrap_or_else(Gewichte::von_hand).ohne(s.o.ohne);
    let mut teile = Vec::new();
    let phase = bewertung::merkmale(&pos, s.o.bewertung, |i, n, sq| {
        let feld = if sq < 128 { feldname(sq) } else { String::new() };
        let farbe = if n > 0 { "w" } else { "b" };
        teile.push((bewertung::merkmal_art(i).to_string(), feld, farbe.to_string(), n * w.mg[i], n * w.eg[i]));
    });
    Ok((phase, teile))
}

/// Die handgesetzten Gewichte als Liste [Mittelspiel …, Endspiel …].
#[pyfunction]
fn gewichte_von_hand() -> Vec<i32> {
    let g = Gewichte::von_hand();
    g.mg.iter().chain(g.eg.iter()).copied().collect()
}

/// Bestandteile des Zobrist-Schlüssels: (Schlüssel, [(Beschreibung, Zahl)]).
#[pyfunction]
#[pyo3(signature = (fen, zuege=Vec::new()))]
fn schluessel(fen: &str, zuege: Vec<String>) -> PyResult<(u64, Vec<(String, u64)>)> {
    let pos = stellung_nach(fen, &zuege)?;
    Ok((pos.key, pos.schluessel_teile()))
}

/// Abtauschwert eines Zugs: (Wert, [(Feld, Figur, Bilanz aus Sicht des Schlagenden)]).
#[pyfunction]
fn abtausch(fen: &str, zug: &str) -> PyResult<(i32, Vec<(String, String, i32)>)> {
    let mut pos = stellung(fen, "")?;
    let m = pos.legal_moves().into_iter().find(|&m| move_name(m) == zug).ok_or_else(|| PyValueError::new_err(format!("illegaler Zug {zug}")))?;
    let mut folge = Vec::new();
    let wert = kernsuche::see_folge(&mut pos, m, Some(&mut folge));
    Ok((wert, folge.into_iter().map(|(sq, p, g)| (feldname(sq), figurzeichen(p), g)).collect()))
}

/// Suche mit schrittweisem Vertiefen. Ergebnis als Wörterbuch; `verlauf` hat je Tiefe
/// (Tiefe, Zug, Wert, Knoten, Ruheknoten, Hauptvariante), Knoten jeweils aufsummiert.
#[pyfunction]
#[pyo3(signature = (fen, einstellungen="", tiefe=6, knoten=0, zuege=Vec::new(), gewichte=None, netz=None))]
#[allow(clippy::too_many_arguments)]
fn suche<'py>(
    py: Python<'py>,
    fen: &str,
    einstellungen: &str,
    tiefe: i32,
    knoten: u64,
    zuege: Vec<String>,
    gewichte: Option<Vec<i32>>,
    netz: Option<&[u8]>,
) -> PyResult<Bound<'py, PyDict>> {
    let s = spieler(einstellungen, gewichte, netz)?;
    let mut pos = stellung_nach(fen, &zuege)?;
    let (r, verlauf, stat) = py.detach(|| {
        let mut verlauf = Vec::new();
        let mut sucher = s.sucher();
        let r = sucher.suche(&mut pos, tiefe, knoten, true, |z, pv| {
            verlauf.push((z.tiefe, move_name(z.zug), z.wert, z.knoten, z.ruheknoten, namen(pv)));
        });
        (r, verlauf, sucher.stat)
    });
    let d = PyDict::new(py);
    d.set_item("zug", if r.zug == 0 { String::new() } else { move_name(r.zug) })?;
    d.set_item("wert", r.wert)?;
    d.set_item("tiefe", r.tiefe)?;
    d.set_item("knoten", r.knoten)?;
    d.set_item("ruheknoten", r.ruheknoten)?;
    d.set_item("variante", verlauf.last().map(|v| v.5.clone()).unwrap_or_default())?;
    d.set_item("verlauf", verlauf)?;
    d.set_item("statistik", statistik(py, &stat)?)?;
    Ok(d)
}

/// Protokoll eines Knotens: die Züge in Prüfreihenfolge mit Grund, Fenster und Schicksal.
/// ebene=0: die Wurzel der letzten Tiefe. ebene=1: die Stellung als innerer Knoten mit dem Fenster (alpha, beta);
/// nur dort greifen Beschneiden und Null-Zug. Ergebnis: wert, knoten, statisch, abbruch, null, zeilen, statistik.
#[pyfunction]
#[pyo3(signature = (fen, einstellungen="", tiefe=4, ebene=0, alpha=-32000, beta=32000, zuege=Vec::new()))]
fn protokoll<'py>(py: Python<'py>, fen: &str, einstellungen: &str, tiefe: i32, ebene: i32, alpha: i32, beta: i32, zuege: Vec<String>) -> PyResult<Bound<'py, PyDict>> {
    let s = spieler(einstellungen, None, None)?;
    let mut pos = stellung_nach(fen, &zuege)?;
    if !(0..=1).contains(&ebene) || !(1..=20).contains(&tiefe) || alpha >= beta {
        return Err(PyValueError::new_err("ebene 0 oder 1, tiefe 1 bis 20, alpha < beta"));
    }
    let (wert, knoten, spur, stat) = py.detach(|| {
        let mut sucher = s.sucher();
        let wert = if ebene == 0 {
            sucher.spur_ply = 0;
            sucher.suche(&mut pos, tiefe, 0, true, |_, _| {}).wert
        } else {
            sucher.knoten_protokoll(&mut pos, tiefe, alpha, beta)
        };
        let knoten = sucher.knoten();
        (wert, knoten, std::mem::take(&mut sucher.spur), sucher.stat)
    });
    let zeilen: Vec<Bound<'py, PyDict>> = spur
        .zeilen
        .iter()
        .map(|z| {
            let d = PyDict::new(py);
            d.set_item("zug", move_name(z.zug))?;
            d.set_item("grund", GRUND[z.grund])?;
            d.set_item("status", STATUS[z.status])?;
            d.set_item("ruhig", z.ruhig)?;
            d.set_item("knoten", z.knoten)?;
            d.set_item("versuche", z.versuche.iter().map(|v| (v.tiefe, v.alpha, v.beta, v.wert)).collect::<Vec<_>>())?;
            Ok(d)
        })
        .collect::<PyResult<_>>()?;
    let d = PyDict::new(py);
    d.set_item("wert", wert)?;
    d.set_item("knoten", knoten)?;
    d.set_item("statisch", spur.statisch)?;
    d.set_item("abbruch", spur.abbruch)?;
    d.set_item("null", spur.null)?;
    d.set_item("zeilen", zeilen)?;
    d.set_item("statistik", statistik(py, &stat)?)?;
    Ok(d)
}

/// Exakter Wert jedes ersten Zugs bei fester Tiefe: (Zug, Wert, Variante, Knoten).
#[pyfunction]
#[pyo3(signature = (fen, einstellungen="", tiefe=3, zuege=Vec::new()))]
#[allow(clippy::type_complexity)]
fn wurzelzuege(py: Python<'_>, fen: &str, einstellungen: &str, tiefe: i32, zuege: Vec<String>) -> PyResult<Vec<(String, i32, Vec<String>, u64)>> {
    let o = optionen(einstellungen)?;
    let mut pos = stellung_nach(fen, &zuege)?;
    if tiefe < 1 {
        return Err(PyValueError::new_err("Tiefe mindestens 1"));
    }
    Ok(py.detach(|| Sucher::new(o).wurzelzuege(&mut pos, tiefe).into_iter().map(|(m, w, v, n)| (move_name(m), w, namen(&v), n)).collect()))
}

/// Je Eröffnung zwei Partien mit getauschten Farben; Punkte von A in halben Punkten (0, 1, 2).
#[pyfunction]
#[pyo3(signature = (a, b, eroeffnungen, knoten, threads, gewichte_a=None, gewichte_b=None, netz_a=None, netz_b=None))]
#[allow(clippy::too_many_arguments)]
fn duell(
    py: Python<'_>,
    a: &str,
    b: &str,
    eroeffnungen: Vec<Vec<String>>,
    knoten: u64,
    threads: usize,
    gewichte_a: Option<Vec<i32>>,
    gewichte_b: Option<Vec<i32>>,
    netz_a: Option<&[u8]>,
    netz_b: Option<&[u8]>,
) -> PyResult<Vec<(u8, u8)>> {
    let (a, b) = (spieler(a, gewichte_a, netz_a)?, spieler(b, gewichte_b, netz_b)?);
    py.detach(|| partie::duell(&a, &b, &eroeffnungen, knoten, threads))
        .map(|v| v.into_iter().map(|[x, y]| (x, y)).collect())
        .map_err(PyValueError::new_err)
}

/// Lerndaten aus Partien gegen sich selbst: Sätze zu 72 Byte (siehe src/daten.rs).
#[pyfunction]
#[pyo3(signature = (einstellungen, eroeffnungen, knoten, threads, netz=None))]
fn daten<'py>(py: Python<'py>, einstellungen: &str, eroeffnungen: Vec<Vec<String>>, knoten: u64, threads: usize, netz: Option<&[u8]>) -> PyResult<Bound<'py, PyBytes>> {
    let s = spieler(einstellungen, None, netz)?;
    let aus = py.detach(|| lerndaten::daten(&s, &eroeffnungen, knoten, threads)).map_err(PyValueError::new_err)?;
    Ok(PyBytes::new(py, &aus))
}

/// Zu Datensätzen die Merkmale der vollen Bewertung: Sätze zu 194 Byte.
#[pyfunction]
fn merkmale<'py>(py: Python<'py>, saetze: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
    let aus = lerndaten::merkmalsaetze(saetze).map_err(PyValueError::new_err)?;
    Ok(PyBytes::new(py, &aus))
}

/// Alle Stellungen bis zur Tiefe: stimmt der fortgeschriebene Akkumulator mit dem neu gerechneten überein?
/// Gibt (geprüfte Stellungen, Abweichungen) zurück.
#[pyfunction]
fn netz_pruefen(fen: &str, netz: &[u8], tiefe: u32) -> PyResult<(u64, u64)> {
    let n = netz_lesen(netz)?;
    let mut o = Optionen::default();
    o.netz = true;
    let mut s = Sucher::new(o);
    s.setze_netz(n);
    Ok(s.pruefe_akkumulator(&mut stellung(fen, "")?, tiefe))
}

#[pymodule]
fn schachkern(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(perft, m)?)?;
    m.add_function(wrap_pyfunction!(perft_teile, m)?)?;
    m.add_function(wrap_pyfunction!(legale_zuege, m)?)?;
    m.add_function(wrap_pyfunction!(stand, m)?)?;
    m.add_function(wrap_pyfunction!(bewerte, m)?)?;
    m.add_function(wrap_pyfunction!(bewerte_teile, m)?)?;
    m.add_function(wrap_pyfunction!(gewichte_von_hand, m)?)?;
    m.add_function(wrap_pyfunction!(schluessel, m)?)?;
    m.add_function(wrap_pyfunction!(abtausch, m)?)?;
    m.add_function(wrap_pyfunction!(protokoll, m)?)?;
    m.add_function(wrap_pyfunction!(daten, m)?)?;
    m.add_function(wrap_pyfunction!(merkmale, m)?)?;
    m.add_function(wrap_pyfunction!(netz_pruefen, m)?)?;
    m.add_function(wrap_pyfunction!(suche, m)?)?;
    m.add_function(wrap_pyfunction!(wurzelzuege, m)?)?;
    m.add_function(wrap_pyfunction!(duell, m)?)?;
    Ok(())
}
