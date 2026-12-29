//! Lerndaten aus Partien gegen sich selbst (Stücke „Gewichte aus Partien“ und „kleines Netz“).
use crate::bewertung::{merkmale, Art, NF};
use crate::brett::{felder, m_flag, m_promo, m_to, Position, F_EP, START_FEN};
use crate::partie::Spieler;
use crate::suche::{Sucher, MATE_BOUND};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Eine Stellung: 64 Byte Brett (a1 … h8, Figurenschlüssel wie im Brett), Zugrecht, Ergebnis für Weiß (0/1/2),
/// Suchwert aus Sicht von Weiß (i16), Nummer der Partie (u32).
pub const SATZ: usize = 72;
/// Merkmale einer Stellung: Phase, Anzahl k, dann 64 × (Merkmal u16, Anzahl i8).
pub const MERKMALSATZ: usize = 194;

fn zufall(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Eine Partie; von den ruhigen Stellungen (kein Schach, kein Schlagzug, keine Umwandlung, kein Matt in Sicht) wird
/// rund die Hälfte aufgehoben.
fn spiele(s: &mut Sucher, nummer: u32, eroeffnung: &[String], knoten: u64) -> Result<Vec<u8>, String> {
    let mut pos = Position::from_fen(START_FEN)?;
    for z in eroeffnung {
        pos.play_uci(z)?;
    }
    s.neue_partie();
    let mut rng = 1_000_000 + u64::from(nummer);
    let mut aus: Vec<u8> = Vec::new();
    let mut ergebnis = 1u8;
    for _ in 0..300 {
        if pos.legal_moves().is_empty() {
            if pos.in_check() {
                ergebnis = if pos.side == 1 { 2 } else { 0 };
            }
            break;
        }
        if pos.half >= 100 || pos.repetitions() >= 2 || pos.insufficient() {
            break;
        }
        let r = s.suche(&mut pos, 64, knoten, true, |_, _| {});
        let m = r.zug;
        let ruhig = !pos.in_check() && pos.board[m_to(m)] == 0 && m_flag(m) != F_EP && m_promo(m) == 0 && r.wert.abs() < MATE_BOUND;
        if ruhig && zufall(&mut rng) % 2 == 0 {
            let wert = if pos.side == 1 { -r.wert } else { r.wert } as i16;
            aus.extend(felder().map(|sq| pos.board[sq]));
            aus.push(pos.side as u8);
            aus.push(1);
            aus.extend(wert.to_le_bytes());
            aus.extend(nummer.to_le_bytes());
        }
        pos.make(m);
    }
    for satz in aus.chunks_exact_mut(SATZ) {
        satz[65] = ergebnis;
    }
    Ok(aus)
}

/// Alle Partien, Sätze in Partiereihenfolge aneinandergehängt.
pub fn daten(spieler: &Spieler, eroeffnungen: &[Vec<String>], knoten: u64, threads: usize) -> Result<Vec<u8>, String> {
    let naechste = AtomicUsize::new(0);
    let fertig = Mutex::new(vec![Vec::new(); eroeffnungen.len()]);
    let fehler = Mutex::new(None);
    std::thread::scope(|raum| {
        for _ in 0..threads.max(1) {
            raum.spawn(|| {
                let mut s = spieler.sucher();
                loop {
                    let i = naechste.fetch_add(1, Ordering::Relaxed);
                    let Some(e) = eroeffnungen.get(i) else { break };
                    match spiele(&mut s, i as u32, e, knoten) {
                        Ok(v) => fertig.lock().unwrap()[i] = v,
                        Err(t) => *fehler.lock().unwrap() = Some(t),
                    }
                }
            });
        }
    });
    if let Some(t) = fehler.into_inner().unwrap() {
        return Err(t);
    }
    Ok(fertig.into_inner().unwrap().concat())
}

/// Zu jedem Satz die Merkmale der vollen Bewertung als dünn besetzter Vektor.
pub fn merkmalsaetze(saetze: &[u8]) -> Result<Vec<u8>, String> {
    if saetze.len() % SATZ != 0 {
        return Err("Länge der Daten passt nicht zum Satz".into());
    }
    let mut pos = Position::from_fen(START_FEN)?;
    let mut aus = vec![0u8; saetze.len() / SATZ * MERKMALSATZ];
    let mut zahl = vec![0i32; NF];
    for (satz, ziel) in saetze.chunks_exact(SATZ).zip(aus.chunks_exact_mut(MERKMALSATZ)) {
        pos.board = [0; 128];
        for (i, sq) in felder().enumerate() {
            pos.board[sq] = satz[i];
        }
        pos.bitmengen_neu();
        pos.side = usize::from(satz[64]);
        zahl.fill(0);
        let phase = merkmale(&pos, Art::Voll, |i, n, _| zahl[i] += n);
        let mut k = 0;
        for (i, &c) in zahl.iter().enumerate() {
            if c != 0 && k < 64 {
                ziel[2 + 3 * k..4 + 3 * k].copy_from_slice(&(i as u16).to_le_bytes());
                ziel[4 + 3 * k] = c as i8 as u8;
                k += 1;
            }
        }
        ziel[0] = phase as u8;
        ziel[1] = k as u8;
    }
    Ok(aus)
}
