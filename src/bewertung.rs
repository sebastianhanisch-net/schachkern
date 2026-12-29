//! Bewertung, linear in Merkmalen. Gleiche Zahlen wie die JavaScript-Vorlage.
use crate::bits::*;
use crate::brett::*;

pub const VAL: [i32; 7] = [0, 100, 320, 330, 500, 900, 0];
pub const PST_BASE: usize = 5;
pub const F_PAIR: usize = PST_BASE + 6 * 64;
pub const F_DOUBLED: usize = F_PAIR + 1;
pub const F_ISOLATED: usize = F_PAIR + 2;
pub const F_PASSED: usize = F_PAIR + 3;
pub const F_OPEN: usize = F_PASSED + 6;
pub const F_HALF: usize = F_OPEN + 1;
pub const F_MOB: usize = F_HALF + 1;
pub const F_SHIELD: usize = F_MOB + 4;
pub const F_TEMPO: usize = F_SHIELD + 1;
pub const NF: usize = F_TEMPO + 1;
const PHASE: [i32; 7] = [0, 0, 1, 1, 2, 4, 0];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Art {
    Material,
    Felder,
    Voll,
}

#[derive(Clone)]
pub struct Gewichte {
    pub mg: [i32; NF],
    pub eg: [i32; NF],
}

impl Gewichte {
    pub fn von_hand() -> Gewichte {
        let mut g = Gewichte { mg: [0; NF], eg: [0; NF] };
        let mut set = |i: usize, a: i32, b: i32| {
            g.mg[i] = a;
            g.eg[i] = b;
        };
        for t in 1..=5 {
            set(t - 1, VAL[t], VAL[t]);
        }
        for s in 0..64usize {
            let (r, f) = ((s >> 3) as i32, (s & 7) as i32);
            let df = f.min(7 - f);
            let c = df + r.min(7 - r);
            let i = |t: u8| PST_BASE + (usize::from(t) - 1) * 64 + s;
            let innen = (1..=6).contains(&r);
            let pawn_mg = if innen { (r - 1) * 5 + if df == 3 && (2..=4).contains(&r) { 15 } else { 0 } } else { 0 };
            set(i(PAWN), pawn_mg, if innen { (r - 1) * 12 } else { 0 });
            set(i(KNIGHT), c * 9 - 27, c * 6 - 18);
            set(i(BISHOP), c * 5 - 13 - if r == 0 { 8 } else { 0 }, c * 4 - 10);
            set(i(ROOK), if r == 6 { 15 } else { 0 } + if df == 3 { 6 } else { 0 }, if r == 6 { 8 } else { 0 });
            set(i(QUEEN), c * 2 - 5, c * 4 - 12);
            let koenig = if r == 0 { if f == 6 || f == 1 || f == 2 { 25 } else { 0 } } else { -12 * r };
            set(i(KING), koenig, c * 8 - 24);
        }
        set(F_PAIR, 25, 45);
        set(F_DOUBLED, -10, -20);
        set(F_ISOLATED, -15, -15);
        for (k, (a, b)) in [(5, 10), (10, 18), (18, 32), (32, 55), (55, 90), (90, 140)].into_iter().enumerate() {
            set(F_PASSED + k, a, b);
        }
        set(F_OPEN, 25, 10);
        set(F_HALF, 12, 6);
        for (k, (a, b)) in [(4, 4), (4, 5), (2, 4), (1, 2)].into_iter().enumerate() {
            set(F_MOB + k, a, b);
        }
        set(F_SHIELD, 12, 0);
        set(F_TEMPO, 10, 5);
        g
    }
}

/// Merkmalsgruppen der Bewertung, die sich einzeln abschalten lassen (Wort "ohne_<gruppe>").
pub const GRUPPEN: [&str; 8] = ["felder", "paar", "bauern", "frei", "turm", "mob", "schild", "tempo"];

impl Gewichte {
    /// Setzt die Gewichte der Gruppen, deren Bit in `maske` steht, auf null (Reihenfolge wie `GRUPPEN`).
    pub fn ohne(mut self, maske: u32) -> Gewichte {
        let bereiche = [(PST_BASE, F_PAIR), (F_PAIR, F_PAIR + 1), (F_DOUBLED, F_PASSED), (F_PASSED, F_OPEN),
                        (F_OPEN, F_MOB), (F_MOB, F_SHIELD), (F_SHIELD, F_TEMPO), (F_TEMPO, NF)];
        for (k, (von, bis)) in bereiche.into_iter().enumerate() {
            if maske & (1 << k) != 0 {
                self.mg[von..bis].fill(0);
                self.eg[von..bis].fill(0);
            }
        }
        self
    }

    /// Aus einer Liste [Mittelspiel …, Endspiel …] mit zusammen 2·NF Zahlen.
    pub fn aus_liste(werte: &[i32]) -> Result<Gewichte, String> {
        if werte.len() != 2 * NF {
            return Err(format!("es werden {} Gewichte erwartet, nicht {}", 2 * NF, werte.len()));
        }
        let mut g = Gewichte { mg: [0; NF], eg: [0; NF] };
        g.mg.copy_from_slice(&werte[..NF]);
        g.eg.copy_from_slice(&werte[NF..]);
        Ok(g)
    }
}

/// Name der Merkmalsart zu einem Index.
pub fn merkmal_art(i: usize) -> &'static str {
    match i {
        _ if i < PST_BASE => "material",
        _ if i < F_PAIR => "felder",
        F_PAIR => "laeuferpaar",
        F_DOUBLED => "doppelbauer",
        F_ISOLATED => "isoliert",
        _ if i < F_OPEN => "freibauer",
        F_OPEN => "offene_linie",
        F_HALF => "halboffene_linie",
        _ if i < F_SHIELD => "beweglichkeit",
        F_SHIELD => "bauernschild",
        _ => "zugrecht",
    }
}

/// Ruft `zu(Merkmal, Anzahl mit Vorzeichen für die Farbe, Feld oder 128)` für jedes Merkmal der Stellung auf
/// und gibt die Spielphase zurück (24 = alle Figuren, 0 = nur Könige und Bauern).
#[inline]
pub fn merkmale<F: FnMut(usize, i32, usize)>(pos: &Position, art: Art, mut zu: F) -> i32 {
    let b = &pos.board;
    let full = art == Art::Voll;
    let mut phase = 0i32;
    let mut bishops = [0i32; 2];
    let alle = pos.belegt[0] | pos.belegt[1];
    let bauern = [pos.bb[usize::from(PAWN)], pos.bb[usize::from(PAWN) | 8]];
    const LINIE_A: u64 = 0x0101_0101_0101_0101;
    let mut rest = alle;
    while rest != 0 {
        let s64 = rest.trailing_zeros() as usize;
        rest &= rest - 1;
        let sq = s88(s64);
        let p = b[sq];
        let t = p & 7;
        let col = usize::from(p >> 3);
        let sign = if col == 0 { 1 } else { -1 };
        if t != KING {
            zu(usize::from(t) - 1, sign, sq);
        }
        phase += PHASE[usize::from(t)];
        if art == Art::Material {
            continue;
        }
        zu(PST_BASE + (usize::from(t) - 1) * 64 + if col == 0 { s64 } else { s64 ^ 56 }, sign, sq);
        if !full {
            continue;
        }
        let f = sq & 7;
        let s = sq as i32;
        if t == PAWN {
            let linie = LINIE_A << f;
            let nachbarn = if f > 0 { linie >> 1 } else { 0 } | if f < 7 { linie << 1 } else { 0 };
            if bauern[col] & nachbarn == 0 {
                zu(F_ISOLATED, sign, sq);
            }
            let reihe = s64 / 8;
            let vorn = if col == 0 {
                if reihe >= 7 { 0 } else { !0u64 << (8 * (reihe + 1)) }
            } else if reihe == 0 {
                0
            } else {
                !0u64 >> (8 * (8 - reihe))
            };
            let r = if col == 0 { sq >> 4 } else { 7 - (sq >> 4) };
            if bauern[col ^ 1] & (linie | nachbarn) & vorn == 0 && (1..=6).contains(&r) {
                zu(F_PASSED + r - 1, sign, sq);
            }
        } else if t == KING {
            let fwd: i32 = if col == 0 { 16 } else { -16 };
            let own = (col as u8) << 3;
            for d in fwd - 1..=fwd + 1 {
                if !off(s + d) && b[(s + d) as usize] == (PAWN | own) {
                    zu(F_SHIELD, sign, sq);
                }
            }
        } else {
            if t == BISHOP {
                bishops[col] += 1;
            }
            if t == ROOK && bauern[col] & (LINIE_A << f) == 0 {
                zu(if bauern[col ^ 1] & (LINIE_A << f) != 0 { F_HALF } else { F_OPEN }, sign, sq);
            }
            let ziele = match t {
                KNIGHT => SPRINGER[s64],
                BISHOP => (0..4).fold(0, |m, d| m | strahl_bis(d, s64, alle)),
                ROOK => (4..8).fold(0, |m, d| m | strahl_bis(d, s64, alle)),
                _ => (0..8).fold(0, |m, d| m | strahl_bis(d, s64, alle)),
            };
            let n = (ziele & !pos.belegt[col]).count_ones() as i32;
            zu(F_MOB + usize::from(t) - 2, sign * n, sq);
        }
    }
    if full {
        for col in 0..2usize {
            let sign = if col == 0 { 1 } else { -1 };
            if bishops[col] >= 2 {
                zu(F_PAIR, sign, 128);
            }
            for f in 0..8 {
                let k = (bauern[col] & (LINIE_A << f)).count_ones() as i32 - 1;
                if k > 0 {
                    zu(F_DOUBLED, sign * k, 128);
                }
            }
        }
        zu(F_TEMPO, if pos.side == 0 { 1 } else { -1 }, 128);
    }
    phase.min(24)
}

/// Wert in Zentibauern aus Sicht der Seite am Zug.
pub fn bewerte(pos: &Position, art: Art, w: &Gewichte) -> i32 {
    let (mut m, mut e) = (0i32, 0i32);
    let phase = merkmale(pos, art, |i, n, _| {
        m += n * w.mg[i];
        e += n * w.eg[i];
    });
    let v = (m * phase + e * (24 - phase)) / 24;
    if pos.side == 0 {
        v
    } else {
        -v
    }
}
