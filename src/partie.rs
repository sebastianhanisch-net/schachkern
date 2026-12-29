//! Partien zwischen zwei Einstellungen, Regeln wie in der JavaScript-Vorlage.
use crate::bewertung::Gewichte;
use crate::brett::Position;
use crate::netz::Netz;
use crate::suche::{Optionen, Sucher};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Eine Seite eines Vergleichs: Einstellungen, wahlweise eigene Gewichte oder ein Netz.
#[derive(Clone)]
pub struct Spieler {
    pub o: Optionen,
    pub gewichte: Option<Gewichte>,
    pub netz: Option<Arc<Netz>>,
}

impl From<Optionen> for Spieler {
    fn from(o: Optionen) -> Spieler {
        Spieler { o, gewichte: None, netz: None }
    }
}

impl Spieler {
    pub fn sucher(&self) -> Sucher {
        let mut s = Sucher::new(self.o);
        if let Some(g) = &self.gewichte {
            s.w = g.clone().ohne(self.o.ohne);
        }
        if let Some(n) = &self.netz {
            s.setze_netz(n.clone());
        }
        s
    }
}

/// Ergebnis aus Sicht von Weiß: 2 = Sieg, 1 = remis, 0 = Niederlage
pub fn partie(weiss: &mut Sucher, schwarz: &mut Sucher, eroeffnung: &[String], knoten: u64) -> Result<u8, String> {
    let mut pos = Position::from_fen(crate::brett::START_FEN)?;
    for z in eroeffnung {
        pos.play_uci(z)?;
    }
    weiss.neue_partie();
    schwarz.neue_partie();
    for _ in 0..240 {
        if pos.legal_moves().is_empty() {
            return Ok(if !pos.in_check() {
                1
            } else if pos.side == 1 {
                2
            } else {
                0
            });
        }
        if pos.half >= 100 || pos.repetitions() >= 2 || pos.insufficient() {
            return Ok(1);
        }
        let s = if pos.side == 1 { &mut *schwarz } else { &mut *weiss };
        let zug = s.suche(&mut pos, 64, knoten, true, |_, _| {}).zug;
        pos.make(zug);
    }
    Ok(1)
}

/// Je Eröffnung zwei Partien mit getauschten Farben; Ergebnisse aus Sicht von A, in Reihenfolge der Eröffnungen.
pub fn duell(a: &Spieler, b: &Spieler, eroeffnungen: &[Vec<String>], knoten: u64, threads: usize) -> Result<Vec<[u8; 2]>, String> {
    let naechste = AtomicUsize::new(0);
    let fertig = Mutex::new(vec![[0u8; 2]; eroeffnungen.len()]);
    let fehler = Mutex::new(None);
    std::thread::scope(|raum| {
        for _ in 0..threads.max(1) {
            raum.spawn(|| {
                let (mut ea, mut eb) = (a.sucher(), b.sucher());
                loop {
                    let i = naechste.fetch_add(1, Ordering::Relaxed);
                    let Some(e) = eroeffnungen.get(i) else { break };
                    let erste = partie(&mut ea, &mut eb, e, knoten);
                    let zweite = partie(&mut eb, &mut ea, e, knoten);
                    match (erste, zweite) {
                        (Ok(x), Ok(y)) => fertig.lock().unwrap()[i] = [x, 2 - y],
                        (Err(t), _) | (_, Err(t)) => *fehler.lock().unwrap() = Some(t),
                    }
                }
            });
        }
    });
    match fehler.into_inner().unwrap() {
        Some(t) => Err(t),
        None => Ok(fertig.into_inner().unwrap()),
    }
}
