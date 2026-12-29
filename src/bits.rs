//! Bitmengen über den 64 Feldern (Bit 0 = a1, 7 = h1, 63 = h8), neben dem 0x88-Brett geführt, und feste Angriffstafeln.
//! Aufsteigende Bits entsprechen der Reihenfolge von `felder()`: Die Zugreihenfolge bleibt dieselbe wie beim Absuchen aller Felder.

#[inline]
pub const fn s64(sq: usize) -> usize {
    (sq + (sq & 7)) >> 1
}

#[inline]
pub const fn s88(s: usize) -> usize {
    s + (s & !7)
}

/// Gerade Richtungen als (Reihe, Linie): 0..4 diagonal, 4..8 waagrecht und senkrecht, je wie BISHOP_OFF und ROOK_OFF.
pub const RICHTUNG: [(i32, i32); 8] = [(-1, -1), (-1, 1), (1, -1), (1, 1), (-1, 0), (0, -1), (0, 1), (1, 0)];
/// Index in `RICHTUNG` zu den acht Richtungen in der Reihenfolge von KING_OFF.
pub const KOENIGSFOLGE: [usize; 8] = [0, 4, 1, 5, 6, 2, 7, 3];

const fn sprung(schritte: &[(i32, i32)]) -> [u64; 64] {
    let mut aus = [0u64; 64];
    let mut s = 0;
    while s < 64 {
        let mut i = 0;
        while i < schritte.len() {
            let (r, f) = ((s / 8) as i32 + schritte[i].0, (s % 8) as i32 + schritte[i].1);
            if r >= 0 && r < 8 && f >= 0 && f < 8 {
                aus[s] |= 1 << (r * 8 + f);
            }
            i += 1;
        }
        s += 1;
    }
    aus
}

pub static SPRINGER: [u64; 64] = sprung(&[(-2, -1), (-2, 1), (-1, -2), (-1, 2), (1, -2), (1, 2), (2, -1), (2, 1)]);
pub static KOENIG: [u64; 64] = sprung(&[(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)]);
/// Felder, von denen aus ein Bauer der Farbe das Feld angreift.
pub static BAUER_VON: [[u64; 64]; 2] = [sprung(&[(-1, -1), (-1, 1)]), sprung(&[(1, -1), (1, 1)])];

const fn strahlen() -> [[u64; 64]; 8] {
    let mut aus = [[0u64; 64]; 8];
    let mut d = 0;
    while d < 8 {
        let mut s = 0;
        while s < 64 {
            let (mut r, mut f) = ((s / 8) as i32 + RICHTUNG[d].0, (s % 8) as i32 + RICHTUNG[d].1);
            while r >= 0 && r < 8 && f >= 0 && f < 8 {
                aus[d][s] |= 1 << (r * 8 + f);
                r += RICHTUNG[d].0;
                f += RICHTUNG[d].1;
            }
            s += 1;
        }
        d += 1;
    }
    aus
}

pub static STRAHL: [[u64; 64]; 8] = strahlen();

const fn vereinigt(von: usize, bis: usize) -> [u64; 64] {
    let t = strahlen();
    let mut aus = [0u64; 64];
    let mut s = 0;
    while s < 64 {
        let mut d = von;
        while d < bis {
            aus[s] |= t[d][s];
            d += 1;
        }
        s += 1;
    }
    aus
}

pub static DIAGONAL: [u64; 64] = vereinigt(0, 4);
pub static GERADE: [u64; 64] = vereinigt(4, 8);

const fn zwischen_tafel() -> [[u64; 64]; 64] {
    let t = strahlen();
    let mut aus = [[0u64; 64]; 64];
    let mut a = 0;
    while a < 64 {
        let mut d = 0;
        while d < 8 {
            let mut b = 0;
            while b < 64 {
                if t[d][a] & (1u64 << b) != 0 {
                    aus[a][b] = t[d][a] & !t[d][b] & !(1u64 << b);
                }
                b += 1;
            }
            d += 1;
        }
        a += 1;
    }
    aus
}

/// Felder echt zwischen zwei Feldern auf einer Linie oder Diagonale.
pub static ZWISCHEN: [[u64; 64]; 64] = zwischen_tafel();

/// Erstes besetztes Feld in Richtung `d` von `s` aus, falls es eines gibt.
#[inline]
pub fn erstes(d: usize, s: usize, alle: u64) -> Option<usize> {
    let b = STRAHL[d][s] & alle;
    if b == 0 {
        None
    } else if RICHTUNG[d].0 > 0 || (RICHTUNG[d].0 == 0 && RICHTUNG[d].1 > 0) {
        Some(b.trailing_zeros() as usize)
    } else {
        Some(63 - b.leading_zeros() as usize)
    }
}

/// Felder, auf die ein Gleiter in Richtung `d` wirkt: bis einschließlich des ersten besetzten.
#[inline]
pub fn strahl_bis(d: usize, s: usize, alle: u64) -> u64 {
    match erstes(d, s, alle) {
        Some(x) => STRAHL[d][s] ^ STRAHL[d][x],
        None => STRAHL[d][s],
    }
}
