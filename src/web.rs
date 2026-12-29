//! Schmale C-Schnittstelle für den Browser, ohne Zusatzwerkzeuge: Text hinein, Text heraus.
use crate::brett::{self, move_name, Position};
use crate::suche::{Optionen, Sucher};

static mut EINGABE: [u8; 4096] = [0; 4096];
static mut AUSGABE: Vec<u8> = Vec::new();

/// Adresse des Eingabepuffers (4096 Byte).
#[no_mangle]
pub extern "C" fn eingabe() -> *mut u8 {
    &raw mut EINGABE as *mut u8
}

#[no_mangle]
pub extern "C" fn ausgabe() -> *const u8 {
    // Nur ein Thread im Web Worker: kein gleichzeitiger Zugriff.
    unsafe { (*(&raw const AUSGABE)).as_ptr() }
}

fn antworte(text: String) -> usize {
    unsafe {
        let a = &mut *(&raw mut AUSGABE);
        *a = text.into_bytes();
        a.len()
    }
}

fn lies(laenge: usize) -> Result<String, String> {
    if laenge > 4096 {
        return Err("Eingabe zu lang".into());
    }
    let roh = unsafe { &(&*(&raw const EINGABE))[..laenge] };
    String::from_utf8(roh.to_vec()).map_err(|_| "kein Text".into())
}

/// Eingabe "tiefe;knoten;einstellungen;fen", Ausgabe "zug wert tiefe knoten"; gibt die Länge der Ausgabe zurück.
#[no_mangle]
pub extern "C" fn suche(laenge: usize) -> usize {
    let lauf = || -> Result<String, String> {
        let text = lies(laenge)?;
        let teile: Vec<&str> = text.splitn(4, ';').collect();
        let [tiefe, knoten, einstellungen, fen] = teile[..] else { return Err("Eingabe unvollständig".into()) };
        let mut o = Optionen::lesen(einstellungen)?;
        o.tt_bits = o.tt_bits.min(20);
        let mut pos = Position::from_fen(fen)?;
        let r = Sucher::new(o).suche(&mut pos, tiefe.parse().map_err(|_| "Tiefe")?, knoten.parse().map_err(|_| "Knoten")?, true, |_, _| {});
        Ok(format!("{} {} {} {}", move_name(r.zug), r.wert, r.tiefe, r.knoten))
    };
    antworte(lauf().unwrap_or_else(|t| format!("Fehler: {t}")))
}

/// Eingabe "tiefe;fen"
#[no_mangle]
pub extern "C" fn perft(laenge: usize) -> usize {
    let lauf = || -> Result<String, String> {
        let text = lies(laenge)?;
        let (tiefe, fen) = text.split_once(';').ok_or("Eingabe unvollständig")?;
        let mut pos = Position::from_fen(fen)?;
        Ok(brett::perft(&mut pos, tiefe.parse().map_err(|_| "Tiefe")?).to_string())
    };
    antworte(lauf().unwrap_or_else(|t| format!("Fehler: {t}")))
}

fn nach_zuegen(fen: &str, zuege: &str) -> Result<Position, String> {
    let mut pos = Position::from_fen(fen)?;
    for z in zuege.split_whitespace() {
        pos.play_uci(z)?;
    }
    Ok(pos)
}

/// Eingabe "züge;fen" (Züge durch Leerzeichen getrennt). Ausgabe vier Zeilen: FEN danach, legale Züge,
/// "1" bei Schach sonst "0", Spielende ("matt", "patt", "50", "dreifach", "material" oder leer).
#[no_mangle]
pub extern "C" fn stand(laenge: usize) -> usize {
    let lauf = || -> Result<String, String> {
        let text = lies(laenge)?;
        let (zuege, fen) = text.split_once(';').ok_or("Eingabe unvollständig")?;
        let mut pos = nach_zuegen(fen, zuege)?;
        let legal: Vec<String> = pos.legal_moves().into_iter().map(move_name).collect();
        let schach = u8::from(pos.in_check());
        Ok(format!("{}\n{}\n{schach}\n{}", pos.to_fen(), legal.join(" "), pos.ende().unwrap_or("")))
    };
    antworte(lauf().unwrap_or_else(|t| format!("Fehler: {t}")))
}

/// Eingabe "tiefe;knoten;einstellungen;züge;fen". Ausgabe je abgeschlossener Tiefe eine Zeile "tiefe wert knoten variante…"
/// (Wert aus Sicht der Seite am Zug), davor eine Zeile "bester zug wert tiefe knoten".
#[no_mangle]
pub extern "C" fn verlauf(laenge: usize) -> usize {
    let lauf = || -> Result<String, String> {
        let text = lies(laenge)?;
        let teile: Vec<&str> = text.splitn(5, ';').collect();
        let [tiefe, knoten, einstellungen, zuege, fen] = teile[..] else { return Err("Eingabe unvollständig".into()) };
        let mut o = Optionen::lesen(einstellungen)?;
        o.tt_bits = o.tt_bits.min(20);
        let mut pos = nach_zuegen(fen, zuege)?;
        let mut zeilen = Vec::new();
        let r = Sucher::new(o).suche(&mut pos, tiefe.parse().map_err(|_| "Tiefe")?, knoten.parse().map_err(|_| "Knoten")?, true, |z, pv| {
            let pv: Vec<String> = pv.iter().map(|&m| move_name(m)).collect();
            zeilen.push(format!("{} {} {} {}", z.tiefe, z.wert, z.knoten, pv.join(" ")));
        });
        let zug = if r.zug == 0 { "-".to_string() } else { move_name(r.zug) };
        Ok(format!("bester {zug} {} {} {}\n{}", r.wert, r.tiefe, r.knoten, zeilen.join("\n")))
    };
    antworte(lauf().unwrap_or_else(|t| format!("Fehler: {t}")))
}
