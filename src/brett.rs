//! 0x88-Brett, Zugerzeugung, Ziehen und Zurücknehmen. Reihenfolgen wie in der JavaScript-Vorlage.
//! Daneben Bitmengen je Figur und Farbe (bits.rs), damit nur besetzte Felder angefasst werden.
use crate::bits::*;


pub const PAWN: u8 = 1;
pub const KNIGHT: u8 = 2;
pub const BISHOP: u8 = 3;
pub const ROOK: u8 = 4;
pub const QUEEN: u8 = 5;
pub const KING: u8 = 6;

pub const F_DOUBLE: u32 = 1;
pub const F_EP: u32 = 2;
pub const F_CASTLE: u32 = 3;

pub const KNIGHT_OFF: [i32; 8] = [-33, -31, -18, -14, 14, 18, 31, 33];
pub const BISHOP_OFF: [i32; 4] = [-17, -15, 15, 17];
pub const ROOK_OFF: [i32; 4] = [-16, -1, 1, 16];
pub const KING_OFF: [i32; 8] = [-17, -16, -15, -1, 1, 15, 16, 17];

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Zug: von | nach << 7 | Umwandlung << 14 | Art << 17
pub type Move = u32;

#[inline]
pub fn m_from(m: Move) -> usize {
    (m & 127) as usize
}
#[inline]
pub fn m_to(m: Move) -> usize {
    ((m >> 7) & 127) as usize
}
#[inline]
pub fn m_promo(m: Move) -> u8 {
    ((m >> 14) & 7) as u8
}
#[inline]
pub fn m_flag(m: Move) -> u32 {
    (m >> 17) & 3
}
#[inline]
fn mk(from: usize, to: usize, promo: u8, flag: u32) -> Move {
    from as u32 | (to as u32) << 7 | (promo as u32) << 14 | flag << 17
}

#[inline]
pub fn off(sq: i32) -> bool {
    sq & 0x88 != 0
}

/// 0..119 ohne die Lücken des 0x88-Bretts
pub fn felder() -> impl Iterator<Item = usize> {
    (0..64usize).map(|s| (s >> 3) * 16 + (s & 7))
}

pub fn move_name(m: Move) -> String {
    let name = |s: usize| format!("{}{}", (b'a' + (s & 7) as u8) as char, (s >> 4) + 1);
    let mut out = name(m_from(m)) + &name(m_to(m));
    if m_promo(m) != 0 {
        out.push(b"  nbrq"[m_promo(m) as usize] as char);
    }
    out
}

// ---------- Zobrist (SplitMix64, gleiche Schlüssel wie die Mess-Engine) ----------
pub struct Zobrist {
    pub piece: [[u64; 128]; 15],
    pub side: u64,
    pub castle: [u64; 16],
    pub ep: [u64; 8],
}

const fn splitmix(state: u64) -> (u64, u64) {
    let s = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (s, z ^ (z >> 31))
}

const fn zobrist() -> Zobrist {
    let mut z = Zobrist { piece: [[0; 128]; 15], side: 0, castle: [0; 16], ep: [0; 8] };
    let mut s = 20_261_228u64;
    let mut p = 0;
    while p < 15 {
        let mut i = 0;
        while i < 64 {
            let (ns, v) = splitmix(s);
            s = ns;
            z.piece[p][(i >> 3) * 16 + (i & 7)] = v;
            i += 1;
        }
        p += 1;
    }
    let (ns, v) = splitmix(s);
    s = ns;
    z.side = v;
    let mut i = 0;
    while i < 16 {
        let (ns, v) = splitmix(s);
        s = ns;
        z.castle[i] = v;
        i += 1;
    }
    let mut i = 0;
    while i < 8 {
        let (ns, v) = splitmix(s);
        s = ns;
        z.ep[i] = v;
        i += 1;
    }
    z
}

pub static Z: Zobrist = zobrist();

const fn castle_mask() -> [u8; 128] {
    let mut m = [15u8; 128];
    m[0] = 15 & !2;
    m[7] = 15 & !1;
    m[4] = 15 & !3;
    m[112] = 15 & !8;
    m[119] = 15 & !4;
    m[116] = 15 & !12;
    m
}
const CASTLE_MASK: [u8; 128] = castle_mask();

/// Abschaltbare Sonderregeln (Stück „Zugerzeugung“). Alle an = Schachregeln.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Regeln {
    /// aus: Ist der König nicht im Schach, darf auch eine gefesselte Figur ziehen
    pub fesselung: bool,
    /// aus: Rochade auch aus dem Schach und über ein angegriffenes Feld
    pub rochade: bool,
    /// aus: en passant wird nicht erzeugt
    pub en_passant: bool,
}

impl Default for Regeln {
    fn default() -> Self {
        Regeln { fesselung: true, rochade: true, en_passant: true }
    }
}

impl Regeln {
    /// "ohne_fesselung,ohne_rochade,ohne_ep". Unbekannte Wörter sind ein Fehler.
    pub fn lesen(text: &str) -> Result<Regeln, String> {
        let mut r = Regeln::default();
        for wort in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match wort {
                "ohne_fesselung" => r.fesselung = false,
                "ohne_rochade" => r.rochade = false,
                "ohne_ep" => r.en_passant = false,
                _ => return Err(format!("unbekannte Regel {wort}")),
            }
        }
        Ok(r)
    }
}

/// Zugliste fester Größe, damit die Suche ohne Speicheranforderungen auskommt.
pub struct Moves {
    pub m: [Move; 256],
    pub n: usize,
}

impl Moves {
    pub fn new() -> Self {
        Moves { m: [0; 256], n: 0 }
    }
    #[inline]
    fn push(&mut self, m: Move) {
        self.m[self.n] = m;
        self.n += 1;
    }
    pub fn as_slice(&self) -> &[Move] {
        &self.m[..self.n]
    }
}

impl Default for Moves {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct Undo {
    m: Move,
    cap: u8,
    castle: u8,
    ep: i16,
    half: u16,
    key: u64,
}

#[derive(Clone)]
pub struct Position {
    /// Figur = Art | Farbe << 3, 0 = leer
    pub board: [u8; 128],
    pub king: [usize; 2],
    pub side: usize,
    pub castle: u8,
    pub ep: i16,
    pub half: u16,
    pub key: u64,
    pub regeln: Regeln,
    /// je Figurencode (Art | Farbe << 3) die besetzten Felder
    pub(crate) bb: [u64; 16],
    pub(crate) belegt: [u64; 2],
    stack: Vec<Undo>,
    history: Vec<u64>,
}

impl Position {
    pub fn from_fen(fen: &str) -> Result<Position, String> {
        let mut pos = Position {
            board: [0; 128],
            king: [usize::MAX; 2],
            side: 0,
            castle: 0,
            ep: -1,
            half: 0,
            key: 0,
            regeln: Regeln::default(),
            bb: [0; 16],
            belegt: [0; 2],
            stack: Vec::with_capacity(256),
            history: Vec::with_capacity(256),
        };
        let mut teile = fen.split_whitespace();
        let platz = teile.next().ok_or("leere FEN")?;
        let (mut r, mut f) = (7i32, 0i32);
        for c in platz.chars() {
            if c == '/' {
                r -= 1;
                f = 0;
                continue;
            }
            if let Some(d) = c.to_digit(10) {
                f += d as i32;
                continue;
            }
            let t = "pnbrqk".find(c.to_ascii_lowercase()).ok_or_else(|| format!("unbekannte Figur {c}"))? as u8 + 1;
            let col = usize::from(c.is_ascii_lowercase());
            if !(0..8).contains(&r) || !(0..8).contains(&f) {
                return Err("Brett in der FEN ist zu groß".into());
            }
            let sq = (r * 16 + f) as usize;
            pos.board[sq] = t | (col as u8) << 3;
            if t == KING {
                if pos.king[col] != usize::MAX {
                    return Err("zwei Könige einer Farbe".into());
                }
                pos.king[col] = sq;
            }
            f += 1;
        }
        if pos.king.contains(&usize::MAX) {
            return Err("beide Könige werden gebraucht".into());
        }
        pos.bitmengen_neu();
        pos.side = usize::from(teile.next() == Some("b"));
        let rechte = teile.next().unwrap_or("-");
        for (i, c) in "KQkq".chars().enumerate() {
            if rechte.contains(c) {
                pos.castle |= 1 << i;
            }
        }
        if let Some(ep) = teile.next() {
            let b = ep.as_bytes();
            if b.len() == 2 && (b'a'..=b'h').contains(&b[0]) && (b[1] == b'3' || b[1] == b'6') {
                let sq = (b[1] - b'1') as usize * 16 + (b[0] - b'a') as usize;
                if pos.ep_capturable(sq, pos.side) {
                    pos.ep = sq as i16;
                }
            }
        }
        pos.half = teile.next().and_then(|h| h.parse().ok()).unwrap_or(0);
        pos.compute_key();
        Ok(pos)
    }

    /// FEN der Stellung (Vollzugnummer wird nicht mitgeführt und steht immer auf 1).
    pub fn to_fen(&self) -> String {
        let mut s = String::new();
        for r in (0..8).rev() {
            let mut leer = 0;
            for f in 0..8 {
                let p = self.board[r * 16 + f];
                if p == 0 {
                    leer += 1;
                    continue;
                }
                if leer > 0 {
                    s.push_str(&leer.to_string());
                    leer = 0;
                }
                let c = b" pnbrqk"[usize::from(p & 7)] as char;
                s.push(if p >> 3 == 0 { c.to_ascii_uppercase() } else { c });
            }
            if leer > 0 {
                s.push_str(&leer.to_string());
            }
            if r > 0 {
                s.push('/');
            }
        }
        s.push_str(if self.side == 0 { " w " } else { " b " });
        let rechte: String = "KQkq".chars().enumerate().filter(|(i, _)| self.castle & (1 << i) != 0).map(|(_, c)| c).collect();
        s.push_str(if rechte.is_empty() { "-" } else { &rechte });
        if self.ep >= 0 {
            let e = self.ep as usize;
            s.push_str(&format!(" {}{}", (b'a' + (e & 7) as u8) as char, (e >> 4) + 1));
        } else {
            s.push_str(" -");
        }
        s.push_str(&format!(" {} 1", self.half));
        s
    }

    /// Spielende: "matt", "patt", "50" (50-Züge-Regel), "dreifach", "material"; sonst `None`.
    pub fn ende(&mut self) -> Option<&'static str> {
        if self.legal_moves().is_empty() {
            return Some(if self.in_check() { "matt" } else { "patt" });
        }
        if self.half >= 100 {
            return Some("50");
        }
        if self.repetitions() >= 2 {
            return Some("dreifach");
        }
        if self.insufficient() {
            return Some("material");
        }
        None
    }

    /// Bestandteile des Schlüssels, die per XOR verrechnet werden: (Beschreibung, Zahl).
    pub fn schluessel_teile(&self) -> Vec<(String, u64)> {
        let feld = |s: usize| format!("{}{}", (b'a' + (s & 7) as u8) as char, (s >> 4) + 1);
        let mut aus = Vec::new();
        for sq in felder() {
            let p = self.board[sq] as usize;
            if p != 0 {
                let c = b" pnbrqk"[p & 7] as char;
                let c = if p >> 3 == 0 { c.to_ascii_uppercase() } else { c };
                aus.push((format!("{c} {}", feld(sq)), Z.piece[p][sq]));
            }
        }
        if self.side == 1 {
            aus.push(("schwarz".to_string(), Z.side));
        }
        aus.push((format!("rochaderechte {}", self.castle), Z.castle[self.castle as usize]));
        if self.ep >= 0 {
            aus.push((format!("en passant {}", (b'a' + (self.ep & 7) as u8) as char), Z.ep[(self.ep & 7) as usize]));
        }
        aus
    }

    pub fn compute_key(&mut self) {
        let mut h = 0u64;
        for sq in felder() {
            let p = self.board[sq] as usize;
            if p != 0 {
                h ^= Z.piece[p][sq];
            }
        }
        if self.side == 1 {
            h ^= Z.side;
        }
        h ^= Z.castle[self.castle as usize];
        if self.ep >= 0 {
            h ^= Z.ep[(self.ep & 7) as usize];
        }
        self.key = h;
    }

    fn ep_capturable(&self, sq: usize, by: usize) -> bool {
        let d: i32 = if by == 0 { -16 } else { 16 };
        let pawn = PAWN | (by as u8) << 3;
        [sq as i32 + d - 1, sq as i32 + d + 1].iter().any(|&x| !off(x) && self.board[x as usize] == pawn)
    }

    /// Nach direktem Schreiben in `board` die Bitmengen neu aufbauen.
    pub(crate) fn bitmengen_neu(&mut self) {
        self.bb = [0; 16];
        self.belegt = [0; 2];
        for sq in felder() {
            let p = self.board[sq];
            if p != 0 {
                self.bit(p, sq);
            }
        }
    }

    /// Figur `p` auf `sq` in den Bitmengen ein- bzw. austragen.
    #[inline]
    fn bit(&mut self, p: u8, sq: usize) {
        let b = 1u64 << s64(sq);
        self.bb[usize::from(p)] ^= b;
        self.belegt[usize::from(p >> 3)] ^= b;
    }

    pub fn attacked(&self, sq: usize, by: usize) -> bool {
        let c = by << 3;
        let s = s64(sq);
        if BAUER_VON[by][s] & self.bb[c | usize::from(PAWN)] != 0
            || SPRINGER[s] & self.bb[c | usize::from(KNIGHT)] != 0
            || KOENIG[s] & self.bb[c | usize::from(KING)] != 0
        {
            return true;
        }
        let dame = self.bb[c | usize::from(QUEEN)];
        let mut gleiter = (DIAGONAL[s] & (self.bb[c | usize::from(BISHOP)] | dame)) | (GERADE[s] & (self.bb[c | usize::from(ROOK)] | dame));
        let alle = self.belegt[0] | self.belegt[1];
        while gleiter != 0 {
            let x = gleiter.trailing_zeros() as usize;
            if ZWISCHEN[s][x] & alle == 0 {
                return true;
            }
            gleiter &= gleiter - 1;
        }
        false
    }

    #[inline]
    pub fn in_check(&self) -> bool {
        self.attacked(self.king[self.side], self.side ^ 1)
    }

    /// Pseudolegale Züge; `tactical` = nur Schlagzüge und Umwandlungen zur Dame.
    pub fn gen(&self, tactical: bool, out: &mut Moves) {
        out.n = 0;
        let b = &self.board;
        let us = self.side as u8;
        // Nur mit abgeschalteter Fesselung kann ein König geschlagen werden; dort endet die Zugfolge.
        if !self.regeln.fesselung && b[self.king[self.side]] != KING | us << 3 {
            return;
        }
        let alle = self.belegt[0] | self.belegt[1];
        let fremd = self.belegt[usize::from(us ^ 1)];
        let mut eigene = self.belegt[usize::from(us)];
        while eigene != 0 {
            let von = eigene.trailing_zeros() as usize;
            eigene &= eigene - 1;
            let sq = s88(von);
            let p = b[sq];
            let s = sq as i32;
            let t = p & 7;
            if t == PAWN {
                let (dir, start, last): (i32, i32, i32) = if us == 0 { (16, 1, 7) } else { (-16, 6, 0) };
                let umwandeln = |out: &mut Moves, to: usize| {
                    if tactical {
                        out.push(mk(sq, to, QUEEN, 0));
                    } else {
                        for pr in [QUEEN, ROOK, BISHOP, KNIGHT] {
                            out.push(mk(sq, to, pr, 0));
                        }
                    }
                };
                let to = (s + dir) as usize;
                if b[to] == 0 {
                    if (to as i32) >> 4 == last {
                        umwandeln(out, to);
                    } else if !tactical {
                        out.push(mk(sq, to, 0, 0));
                        if s >> 4 == start && b[(s + 2 * dir) as usize] == 0 {
                            out.push(mk(sq, (s + 2 * dir) as usize, 0, F_DOUBLE));
                        }
                    }
                }
                for d in [dir - 1, dir + 1] {
                    let x = s + d;
                    if off(x) {
                        continue;
                    }
                    let c = b[x as usize];
                    if c != 0 && c >> 3 != us {
                        if x >> 4 == last {
                            umwandeln(out, x as usize);
                        } else {
                            out.push(mk(sq, x as usize, 0, 0));
                        }
                    } else if x == i32::from(self.ep) && self.regeln.en_passant {
                        out.push(mk(sq, x as usize, 0, F_EP));
                    }
                }
                continue;
            }
            if t == KNIGHT || t == KING {
                let dirs = if t == KNIGHT { &KNIGHT_OFF } else { &KING_OFF };
                for &d in dirs {
                    let x = s + d;
                    if off(x) {
                        continue;
                    }
                    let c = b[x as usize];
                    if c == 0 {
                        if !tactical {
                            out.push(mk(sq, x as usize, 0, 0));
                        }
                    } else if c >> 3 != us {
                        out.push(mk(sq, x as usize, 0, 0));
                    }
                }
                if t == KING && !tactical {
                    self.gen_castle(sq, out);
                }
                continue;
            }
            let folge: &[usize] = match t {
                BISHOP => &[0, 1, 2, 3],
                ROOK => &[4, 5, 6, 7],
                _ => &KOENIGSFOLGE,
            };
            for &d in folge {
                let erster = erstes(d, von, alle);
                if !tactical {
                    let (dr, df) = RICHTUNG[d];
                    let schritt = dr * 16 + df;
                    let bis = erster.map_or(-1, |x| s88(x) as i32);
                    let mut x = s + schritt;
                    while !off(x) && x != bis {
                        out.push(mk(sq, x as usize, 0, 0));
                        x += schritt;
                    }
                }
                if let Some(x) = erster {
                    if fremd & (1 << x) != 0 {
                        out.push(mk(sq, s88(x), 0, 0));
                    }
                }
            }
        }
    }

    fn gen_castle(&self, sq: usize, out: &mut Moves) {
        let us = self.side;
        let them = us ^ 1;
        let b = &self.board;
        let base = if us == 0 { 0 } else { 112 };
        if sq != base + 4 {
            return;
        }
        let (k_bit, q_bit) = if us == 0 { (1, 2) } else { (4, 8) };
        let rook = ROOK | (us as u8) << 3;
        if self.castle & k_bit != 0
            && b[base + 7] == rook
            && b[base + 5] == 0
            && b[base + 6] == 0
            && (!self.regeln.rochade || (!self.attacked(sq, them) && !self.attacked(base + 5, them)))
        {
            out.push(mk(sq, base + 6, 0, F_CASTLE));
        }
        if self.castle & q_bit != 0
            && b[base] == rook
            && b[base + 1] == 0
            && b[base + 2] == 0
            && b[base + 3] == 0
            && (!self.regeln.rochade || (!self.attacked(sq, them) && !self.attacked(base + 3, them)))
        {
            out.push(mk(sq, base + 2, 0, F_CASTLE));
        }
    }

    /// Führt den Zug aus. `false`: der eigene König steht im Schach (der Zug bleibt ausgeführt).
    pub fn make(&mut self, m: Move) -> bool {
        let (from, to, flag, promo) = (m_from(m), m_to(m), m_flag(m), m_promo(m));
        let us = self.side;
        let p = self.board[from];
        let ungeprueft = !self.regeln.fesselung && p & 7 != KING && !self.in_check();
        let mut cap = self.board[to];
        let mut cap_sq = to;
        if flag == F_EP {
            cap_sq = if us == 0 { to - 16 } else { to + 16 };
            cap = self.board[cap_sq];
        }
        self.stack.push(Undo { m, cap, castle: self.castle, ep: self.ep, half: self.half, key: self.key });
        self.history.push(self.key);
        let mut h = self.key;
        if cap != 0 {
            self.bit(cap, cap_sq);
            self.board[cap_sq] = 0;
            h ^= Z.piece[cap as usize][cap_sq];
        }
        let np = if promo != 0 { promo | (us as u8) << 3 } else { p };
        self.board[from] = 0;
        self.board[to] = np;
        self.bit(p, from);
        self.bit(np, to);
        h ^= Z.piece[p as usize][from] ^ Z.piece[np as usize][to];
        if p & 7 == KING {
            self.king[us] = to;
        }
        if flag == F_CASTLE {
            let (rf, rt) = if to > from { (from + 3, from + 1) } else { (from - 4, from - 1) };
            let r = self.board[rf];
            self.board[rf] = 0;
            self.board[rt] = r;
            self.bit(r, rf);
            self.bit(r, rt);
            h ^= Z.piece[r as usize][rf] ^ Z.piece[r as usize][rt];
        }
        h ^= Z.castle[self.castle as usize];
        self.castle &= CASTLE_MASK[from] & CASTLE_MASK[to];
        h ^= Z.castle[self.castle as usize];
        if self.ep >= 0 {
            h ^= Z.ep[(self.ep & 7) as usize];
        }
        self.ep = -1;
        if flag == F_DOUBLE {
            let mid = (from + to) >> 1;
            if self.ep_capturable(mid, us ^ 1) {
                self.ep = mid as i16;
                h ^= Z.ep[mid & 7];
            }
        }
        self.half = if cap != 0 || p & 7 == PAWN { 0 } else { self.half + 1 };
        self.side = us ^ 1;
        self.key = h ^ Z.side;
        ungeprueft || !self.attacked(self.king[us], us ^ 1)
    }

    pub fn unmake(&mut self) {
        let u = self.stack.pop().expect("kein Zug zum Zurücknehmen");
        self.history.pop();
        self.side ^= 1;
        let (from, to, flag) = (m_from(u.m), m_to(u.m), m_flag(u.m));
        let us = self.side;
        let mut p = self.board[to];
        self.bit(p, to);
        if m_promo(u.m) != 0 {
            p = PAWN | (us as u8) << 3;
        }
        self.board[from] = p;
        self.board[to] = 0;
        self.bit(p, from);
        if u.cap != 0 {
            let sq = if flag == F_EP {
                if us == 0 {
                    to - 16
                } else {
                    to + 16
                }
            } else {
                to
            };
            self.board[sq] = u.cap;
            self.bit(u.cap, sq);
        }
        if flag == F_CASTLE {
            let (rf, rt) = if to > from { (from + 3, from + 1) } else { (from - 4, from - 1) };
            let r = self.board[rt];
            self.board[rf] = r;
            self.board[rt] = 0;
            self.bit(r, rf);
            self.bit(r, rt);
        }
        if p & 7 == KING {
            self.king[us] = from;
        }
        self.castle = u.castle;
        self.ep = u.ep;
        self.half = u.half;
        self.key = u.key;
    }

    pub fn make_null(&mut self) {
        self.stack.push(Undo { m: 0, cap: 0, castle: self.castle, ep: self.ep, half: self.half, key: self.key });
        self.history.push(self.key);
        if self.ep >= 0 {
            self.key ^= Z.ep[(self.ep & 7) as usize];
        }
        self.ep = -1;
        self.half = 0;
        self.side ^= 1;
        self.key ^= Z.side;
    }

    pub fn unmake_null(&mut self) {
        let u = self.stack.pop().expect("kein Null-Zug zum Zurücknehmen");
        self.history.pop();
        self.ep = u.ep;
        self.half = u.half;
        self.key = u.key;
        self.side ^= 1;
    }

    /// Wie oft stand diese Stellung schon da (seit dem letzten Schlag- oder Bauernzug).
    pub fn repetitions(&self) -> u32 {
        let n = self.history.len();
        let mut k = 2;
        let mut anzahl = 0;
        while k <= n && k <= self.half as usize {
            if self.history[n - k] == self.key {
                anzahl += 1;
            }
            k += 2;
        }
        anzahl
    }

    pub fn insufficient(&self) -> bool {
        let beide = |t: u8| self.bb[usize::from(t)] | self.bb[usize::from(t) | 8];
        beide(PAWN) | beide(ROOK) | beide(QUEEN) == 0 && (beide(KNIGHT) | beide(BISHOP)).count_ones() <= 1
    }

    pub fn has_pieces(&self, color: usize) -> bool {
        let c = color << 3;
        self.belegt[color] & !(self.bb[c | usize::from(PAWN)] | self.bb[c | usize::from(KING)]) != 0
    }

    pub fn legal_moves(&mut self) -> Vec<Move> {
        let mut alle = Moves::new();
        self.gen(false, &mut alle);
        let mut out = Vec::with_capacity(alle.n);
        for &m in alle.as_slice() {
            if self.make(m) {
                out.push(m);
            }
            self.unmake();
        }
        out
    }

    pub fn play_uci(&mut self, zug: &str) -> Result<(), String> {
        let m = self.legal_moves().into_iter().find(|&m| move_name(m) == zug).ok_or_else(|| format!("illegaler Zug {zug}"))?;
        self.make(m);
        Ok(())
    }
}

/// perft aufgeteilt nach dem ersten Zug.
pub fn perft_teile(pos: &mut Position, depth: u32) -> Vec<(Move, u64)> {
    let mut out = Vec::new();
    if depth == 0 {
        return out;
    }
    for m in pos.legal_moves() {
        pos.make(m);
        out.push((m, perft(pos, depth - 1)));
        pos.unmake();
    }
    out
}

pub fn perft(pos: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut zuege = Moves::new();
    pos.gen(false, &mut zuege);
    let mut n = 0;
    for &m in zuege.as_slice() {
        if pos.make(m) {
            n += if depth == 1 { 1 } else { perft(pos, depth - 1) };
        }
        pos.unmake();
    }
    n
}
