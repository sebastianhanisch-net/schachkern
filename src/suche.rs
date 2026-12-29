//! Negamax mit einzeln schaltbaren Techniken, Knoten für Knoten wie die JavaScript-Vorlage.
use crate::bewertung::*;
use crate::brett::*;
use crate::netz::Netz;
use std::sync::Arc;

pub const INF: i32 = 32000;
pub const MATE: i32 = 30000;
pub const MATE_BOUND: i32 = 29000;

#[derive(Clone, Copy, Debug)]
pub struct Optionen {
    pub qs: bool,
    /// Zugsortierung in drei Stufen: Schlagzüge, Killer, History ("order" schaltet alle)
    pub sort_schlag: bool,
    pub sort_killer: bool,
    pub sort_hist: bool,
    /// ohne schrittweises Vertiefen: gleich in der Zieltiefe suchen
    pub direkt: bool,
    pub tt: bool,
    pub pvs: bool,
    pub asp: bool,
    pub nmp: bool,
    pub lmr: bool,
    pub chk: bool,
    /// Beschneiden in drei Regeln ("prune" schaltet alle): schon weit über der Schranke, Zug bringt nicht genug, späte ruhige Züge
    pub rfp: bool,
    pub fut: bool,
    pub lmp: bool,
    /// späte Züge kürzen erst ab diesem Zug (Zahl der voll gerechneten Züge davor)
    pub lmr_ab: u32,
    /// feste Kürzung in Halbzügen, 0 = Stufenregel
    pub lmr_r: i32,
    /// abgeschaltete Gruppen der Bewertung (Bits wie bewertung::GRUPPEN)
    pub ohne: u32,
    /// Netz statt Handbewertung
    pub netz: bool,
    /// Netz bei jeder Bewertung neu rechnen statt fortzuschreiben (Vergleich)
    pub netz_frisch: bool,
    pub see: bool,
    pub nmp_unsafe: bool,
    /// volles Minimax ohne Alpha-Beta (Vergleich); Zugsortierung und Tabelle haben dann keine Wirkung
    pub minimax: bool,
    pub bewertung: Art,
    pub tt_bits: u32,
}

impl Default for Optionen {
    fn default() -> Self {
        Optionen {
            qs: false,
            sort_schlag: false,
            sort_killer: false,
            sort_hist: false,
            direkt: false,
            tt: false,
            pvs: false,
            asp: false,
            nmp: false,
            lmr: false,
            chk: false,
            rfp: false,
            fut: false,
            lmp: false,
            lmr_ab: 3,
            lmr_r: 0,
            ohne: 0,
            netz: false,
            netz_frisch: false,
            see: false,
            nmp_unsafe: false,
            minimax: false,
            bewertung: Art::Material,
            tt_bits: 18,
        }
    }
}

impl Optionen {
    /// Kurzschreibweise: "qs,order,tt,eval=voll". Unbekannte Wörter sind ein Fehler.
    pub fn lesen(text: &str) -> Result<Optionen, String> {
        let mut o = Optionen::default();
        for wort in text.split(',').map(str::trim).filter(|w| !w.is_empty() && *w != "-") {
            match wort {
                "qs" => o.qs = true,
                "order" => (o.sort_schlag, o.sort_killer, o.sort_hist) = (true, true, true),
                "sort_schlag" => o.sort_schlag = true,
                "sort_killer" => o.sort_killer = true,
                "sort_history" => o.sort_hist = true,
                "direkt" => o.direkt = true,
                "tt" => o.tt = true,
                "pvs" => o.pvs = true,
                "asp" => o.asp = true,
                "nmp" => o.nmp = true,
                "lmr" => o.lmr = true,
                "chk" => o.chk = true,
                "prune" => (o.rfp, o.fut, o.lmp) = (true, true, true),
                "rfp" => o.rfp = true,
                "fut" => o.fut = true,
                "lmp" => o.lmp = true,
                "eval=netz" => o.netz = true,
                "netz_frisch" => o.netz_frisch = true,
                "see" => o.see = true,
                "nmp_unsafe" => o.nmp_unsafe = true,
                "minimax" => o.minimax = true,
                "eval=mat" => o.bewertung = Art::Material,
                "eval=pst" => o.bewertung = Art::Felder,
                "eval=full" => o.bewertung = Art::Voll,
                _ => {
                    let zahl = |vor: &str| wort.strip_prefix(vor).and_then(|n| n.parse::<u32>().ok());
                    if let Some(k) = wort.strip_prefix("ohne_").and_then(|g| GRUPPEN.iter().position(|&x| x == g)) {
                        o.ohne |= 1 << k;
                    } else if let Some(n) = zahl("ttbits=").filter(|n| (8..=24).contains(n)) {
                        o.tt_bits = n;
                    } else if let Some(n) = zahl("lmr_ab=").filter(|n| (1..=60).contains(n)) {
                        o.lmr_ab = n;
                    } else if let Some(n) = zahl("lmr_r=").filter(|n| *n <= 8) {
                        o.lmr_r = n as i32;
                    } else {
                        return Err(format!("unbekannte Einstellung {wort}"));
                    }
                }
            }
        }
        Ok(o)
    }
}

#[derive(Clone, Copy, Default)]
struct Eintrag {
    key: u64,
    mv: Move,
    score: i16,
    depth: i8,
    flag: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Ergebnis {
    pub zug: Move,
    pub wert: i32,
    pub tiefe: i32,
    pub knoten: u64,
    pub ruheknoten: u64,
}

/// Zähler, die eine Suche nebenbei führt; sie ändern nichts am Ergebnis.
#[derive(Clone, Copy, Default, Debug)]
pub struct Statistik {
    pub tt_anfragen: u64,
    pub tt_treffer: u64,
    pub tt_abschluesse: u64,
    pub schnitte: u64,
    pub schnitte_erster: u64,
    pub null_versuche: u64,
    pub null_schnitte: u64,
    pub rfp: u64,
    pub fut: u64,
    pub lmp: u64,
    pub see_weg: u64,
    pub lmr_gekuerzt: u64,
    pub lmr_nach: u64,
    pub pvs_nach: u64,
    pub asp_fehl: u64,
    pub netz_bewertungen: u64,
    pub netz_aenderungen: u64,
}

/// Warum ein Zug an seinem Platz in der Reihenfolge steht.
pub const GRUND: [&str; 5] = ["tabelle", "schlagzug", "killer", "history", "erzeugung"];
/// Was mit einem Zug im protokollierten Knoten geschehen ist.
pub const STATUS: [&str; 4] = ["gerechnet", "bringt_nicht_genug", "spaeter_zug", "nach_schnitt"];

#[derive(Clone, Copy, Debug)]
pub struct Versuch {
    pub tiefe: i32,
    pub alpha: i32,
    pub beta: i32,
    pub wert: i32,
}

#[derive(Clone, Debug)]
pub struct SpurZeile {
    pub zug: Move,
    pub grund: usize,
    pub status: usize,
    pub ruhig: bool,
    pub versuche: Vec<Versuch>,
    pub knoten: u64,
}

/// Protokoll eines Knotens: die Züge in Prüfreihenfolge.
#[derive(Clone, Debug, Default)]
pub struct Spur {
    pub statisch: Option<i32>,
    /// "", "tabelle", "weit_ueber_schranke" oder "null_zug": der Knoten endete, bevor ein Zug gerechnet wurde
    pub abbruch: &'static str,
    /// (Tiefe, Wert) des Null-Zugs, falls versucht
    pub null: Option<(i32, i32)>,
    pub zeilen: Vec<SpurZeile>,
}

/// Änderungen eines Zugs am Akkumulator: (Figur, Feld, Vorzeichen).
type Aenderung = ([(u8, usize, i32); 6], usize);

pub struct Sucher {
    pub stat: Statistik,
    /// Ebene, deren Knoten protokolliert wird (-1 = keiner)
    pub spur_ply: i32,
    pub spur: Spur,
    netz: Option<Arc<Netz>>,
    acc: Vec<i32>,
    acc_stapel: Vec<Aenderung>,
    pub o: Optionen,
    pub w: Gewichte,
    tabelle: Vec<Eintrag>,
    killers: [[Move; 2]; 128],
    hist: Vec<i32>,
    knoten: u64,
    ruheknoten: u64,
    stop: bool,
    limit: u64,
    root_depth: i32,
    root_prev: Move,
    root_best: Move,
    /// Hauptvariante je Ebene (Dreieckstabelle) und ihre Längen
    pv: Vec<[Move; EBENEN]>,
    pvn: [usize; EBENEN],
}

const EBENEN: usize = 128;

/// Feld der billigsten Figur der Farbe `by`, die auf `sq` zielt.
fn least_attacker(b: &[u8; 128], sq: usize, by: usize) -> Option<usize> {
    let c = (by as u8) << 3;
    let s = sq as i32;
    let ist = |x: i32, p: u8| !off(x) && b[x as usize] == p;
    let bauern = if by == 0 { [s - 17, s - 15] } else { [s + 15, s + 17] };
    for x in bauern {
        if ist(x, PAWN | c) {
            return Some(x as usize);
        }
    }
    for d in KNIGHT_OFF {
        if ist(s + d, KNIGHT | c) {
            return Some((s + d) as usize);
        }
    }
    let (mut queen, mut rook) = (None, None);
    for d in BISHOP_OFF {
        let mut x = s + d;
        while !off(x) {
            let p = b[x as usize];
            if p != 0 {
                if p == (BISHOP | c) {
                    return Some(x as usize);
                }
                if p == (QUEEN | c) {
                    queen = Some(x as usize);
                }
                break;
            }
            x += d;
        }
    }
    for d in ROOK_OFF {
        let mut x = s + d;
        while !off(x) {
            let p = b[x as usize];
            if p != 0 {
                if p == (ROOK | c) {
                    rook = Some(x as usize);
                } else if p == (QUEEN | c) {
                    queen = Some(x as usize);
                }
                break;
            }
            x += d;
        }
    }
    rook.or(queen).or_else(|| KING_OFF.iter().map(|d| s + d).find(|&x| ist(x, KING | c)).map(|x| x as usize))
}

/// Abtauschwert eines Schlagzugs; Fesselungen bleiben unbeachtet.
pub fn see(pos: &mut Position, m: Move) -> i32 {
    see_folge(pos, m, None)
}

/// Wie `see`, schreibt zusätzlich jeden Schläger mit (Feld, Figur, Bilanz bis hierher aus seiner Sicht).
pub fn see_folge(pos: &mut Position, m: Move, mut folge: Option<&mut Vec<(usize, u8, i32)>>) -> i32 {
    let (from, to) = (m_from(m), m_to(m));
    let ep = m_flag(m) == F_EP;
    let mut gain = [0i32; 40];
    let mut n = 1;
    gain[0] = VAL[if ep { usize::from(PAWN) } else { usize::from(pos.board[to] & 7) }];
    let mut undo = [(0usize, 0u8); 40];
    let mut u = 1;
    undo[0] = (from, pos.board[from]);
    let mut piece = usize::from(pos.board[from] & 7);
    let mut side = pos.side ^ 1;
    if let Some(f) = folge.as_deref_mut() {
        f.push((from, pos.board[from], gain[0]));
    }
    pos.board[from] = 0;
    if ep {
        let ep_sq = if pos.side == 0 { to - 16 } else { to + 16 };
        undo[u] = (ep_sq, pos.board[ep_sq]);
        u += 1;
        pos.board[ep_sq] = 0;
    }
    while let Some(sq) = least_attacker(&pos.board, to, side) {
        let t = pos.board[sq] & 7;
        undo[u] = (sq, pos.board[sq]);
        u += 1;
        pos.board[sq] = 0;
        if t == KING && least_attacker(&pos.board, to, side ^ 1).is_some() {
            break;
        }
        gain[n] = VAL[piece] - gain[n - 1];
        if let Some(f) = folge.as_deref_mut() {
            f.push((sq, undo[u - 1].1, gain[n]));
        }
        n += 1;
        piece = usize::from(t);
        side ^= 1;
    }
    for &(sq, p) in &undo[..u] {
        pos.board[sq] = p;
    }
    for d in (1..n).rev() {
        gain[d - 1] = -(-gain[d - 1]).max(gain[d]);
    }
    gain[0]
}

#[inline]
fn opfer(pos: &Position, m: Move) -> usize {
    if m_flag(m) == F_EP {
        usize::from(PAWN)
    } else {
        usize::from(pos.board[m_to(m)] & 7)
    }
}

/// Stabil nach fallendem Schlüssel: bei Gleichstand bleibt die Erzeugungsreihenfolge.
fn sortiere(zuege: &mut Moves, key: &mut [i32; 256]) {
    for i in 1..zuege.n {
        let (m, k) = (zuege.m[i], key[i]);
        let mut j = i;
        while j > 0 && key[j - 1] < k {
            key[j] = key[j - 1];
            zuege.m[j] = zuege.m[j - 1];
            j -= 1;
        }
        key[j] = k;
        zuege.m[j] = m;
    }
}

impl Sucher {
    pub fn new(o: Optionen) -> Sucher {
        Sucher {
            o,
            w: Gewichte::von_hand().ohne(o.ohne),
            stat: Statistik::default(),
            spur_ply: -1,
            spur: Spur::default(),
            netz: None,
            acc: Vec::new(),
            acc_stapel: Vec::new(),
            tabelle: if o.tt { vec![Eintrag::default(); 1 << o.tt_bits] } else { Vec::new() },
            killers: [[0; 2]; 128],
            hist: vec![0; 15 * 128],
            knoten: 0,
            ruheknoten: 0,
            stop: false,
            limit: 0,
            root_depth: 0,
            root_prev: 0,
            root_best: 0,
            pv: vec![[0; EBENEN]; EBENEN],
            pvn: [0; EBENEN],
        }
    }

    pub fn setze_netz(&mut self, netz: Arc<Netz>) {
        self.acc = vec![0; 2 * netz.h];
        self.netz = Some(netz);
    }

    /// Akkumulator für die Ausgangsstellung einer Suche aufbauen.
    fn netz_start(&mut self, pos: &Position) {
        self.acc_stapel.clear();
        if let Some(n) = &self.netz {
            self.stat.netz_aenderungen += n.frisch(&pos.board, &mut self.acc);
        }
    }

    /// Zug ausführen und, mit Netz, den Akkumulator fortschreiben: nur die geänderten Felder.
    fn ziehe(&mut self, pos: &mut Position, m: Move) -> bool {
        if self.netz.is_none() || self.o.netz_frisch {
            return pos.make(m);
        }
        let (from, to, flag) = (m_from(m), m_to(m), m_flag(m));
        let mut felder = [from, to, 0, 0];
        let mut anzahl = 2;
        if flag == F_EP {
            felder[2] = if pos.side == 0 { to - 16 } else { to + 16 };
            anzahl = 3;
        } else if flag == F_CASTLE {
            let (rf, rt) = if to > from { (from + 3, from + 1) } else { (from - 4, from - 1) };
            (felder[2], felder[3]) = (rf, rt);
            anzahl = 4;
        }
        let vorher = felder.map(|s| pos.board[s]);
        let gueltig = pos.make(m);
        let netz = self.netz.as_ref().unwrap();
        let mut a: Aenderung = ([(0, 0, 0); 6], 0);
        for i in 0..anzahl {
            let (s, alt, neu) = (felder[i], vorher[i], pos.board[felder[i]]);
            if alt == neu {
                continue;
            }
            for (figur, vz) in [(alt, -1), (neu, 1)] {
                if figur != 0 {
                    netz.aendere(&mut self.acc, figur, s, vz);
                    a.0[a.1] = (figur, s, vz);
                    a.1 += 1;
                }
            }
        }
        self.stat.netz_aenderungen += a.1 as u64;
        self.acc_stapel.push(a);
        gueltig
    }

    fn zurueck(&mut self, pos: &mut Position) {
        pos.unmake();
        if self.netz.is_none() || self.o.netz_frisch {
            return;
        }
        let a = self.acc_stapel.pop().expect("Akkumulator ohne Zug");
        let netz = self.netz.as_ref().unwrap();
        for &(figur, s, vz) in &a.0[..a.1] {
            netz.aendere(&mut self.acc, figur, s, -vz);
        }
    }

    pub fn neue_partie(&mut self) {
        self.tabelle.iter_mut().for_each(|e| *e = Eintrag::default());
        self.killers = [[0; 2]; 128];
        self.hist.fill(0);
    }

    #[inline]
    fn merke(&mut self, ply: usize, m: Move) {
        if ply + 1 >= EBENEN {
            return;
        }
        let n = self.pvn[ply + 1].min(EBENEN - 1);
        let (oben, unten) = self.pv.split_at_mut(ply + 1);
        oben[ply][0] = m;
        oben[ply][1..=n].copy_from_slice(&unten[0][..n]);
        self.pvn[ply] = n + 1;
    }

    fn zuruecksetzen(&mut self, knoten: u64) {
        self.knoten = 0;
        self.ruheknoten = 0;
        self.stop = false;
        self.limit = knoten;
        self.killers = [[0; 2]; 128];
        self.hist.fill(0);
        self.root_prev = 0;
        self.root_best = 0;
        self.stat = Statistik::default();
        self.spur = Spur::default();
    }

    pub fn ruheknoten(&self) -> u64 {
        self.ruheknoten
    }

    /// Wert jedes ersten Zugs bei fester Tiefe, jeweils mit vollem Fenster (also exakt, nicht nur eine Schranke):
    /// (Zug, Wert, Variante, Knoten).
    pub fn wurzelzuege(&mut self, pos: &mut Position, tiefe: i32) -> Vec<(Move, i32, Vec<Move>, u64)> {
        self.zuruecksetzen(0);
        self.netz_start(pos);
        self.root_depth = tiefe;
        let mut out = Vec::new();
        for m in pos.legal_moves() {
            let vorher = self.knoten;
            self.ziehe(pos, m);
            let s = if self.o.minimax { -self.minimax(pos, tiefe - 1, 1) } else { -self.negamax(pos, tiefe - 1, -INF, INF, 1, true) };
            self.zurueck(pos);
            let mut variante = vec![m];
            variante.extend_from_slice(&self.pv[1][..self.pvn[1]]);
            out.push((m, s, variante, self.knoten - vorher));
        }
        out
    }

    /// Alles durchrechnen: jeder Zug, jede Antwort, ohne Abschneiden.
    fn minimax(&mut self, pos: &mut Position, depth: i32, ply: i32) -> i32 {
        let p = ply as usize;
        self.pvn[p] = 0;
        // Matt geht der 50-Züge-Regel vor.
        let fuenfzig = pos.half >= 100 && !(pos.in_check() && pos.legal_moves().is_empty());
        if ply > 0 && (fuenfzig || pos.repetitions() >= 1 || pos.insufficient()) {
            self.knoten += 1;
            return 0;
        }
        let schach = pos.in_check();
        if depth <= 0 || ply >= 60 {
            if self.o.qs {
                return self.ruhesuche(pos, -INF, INF, ply);
            }
            if self.zaehle() {
                return 0;
            }
            return self.bewerte(pos);
        }
        if self.zaehle() {
            return 0;
        }
        let mut zuege = Moves::new();
        pos.gen(false, &mut zuege);
        if ply == 0 && self.root_prev != 0 {
            // wie Alpha-Beta: der beste Zug der vorigen Tiefe zuerst, damit bei Gleichstand derselbe Zug gewinnt
            if let Some(i) = zuege.as_slice().iter().position(|&m| m == self.root_prev) {
                zuege.m[..=i].rotate_right(1);
            }
        }
        let (mut best, mut legal) = (-INF, 0);
        for i in 0..zuege.n {
            let m = zuege.m[i];
            if !self.ziehe(pos, m) {
                self.zurueck(pos);
                continue;
            }
            legal += 1;
            let s = -self.minimax(pos, depth - 1, ply + 1);
            self.zurueck(pos);
            if self.stop {
                return 0;
            }
            if s > best {
                best = s;
                self.merke(p, m);
                if ply == 0 {
                    self.root_best = m;
                }
            }
        }
        if legal == 0 {
            return if schach { -MATE + ply } else { 0 };
        }
        best
    }

    /// Schrittweises Vertiefen bis `max_tiefe` oder bis `knoten` erreicht ist (0 = ohne Grenze).
    /// `je_tiefe` bekommt nach jeder abgeschlossenen Tiefe den Zwischenstand und die Hauptvariante.
    pub fn suche(&mut self, pos: &mut Position, max_tiefe: i32, knoten: u64, vertiefen: bool, mut je_tiefe: impl FnMut(&Ergebnis, &[Move])) -> Ergebnis {
        self.zuruecksetzen(knoten);
        self.netz_start(pos);
        let (mut best, mut wert, mut fertig) = (0, 0i32, 0);
        for d in if vertiefen && !self.o.direkt { 1 } else { max_tiefe }..=max_tiefe {
            self.root_depth = d;
            self.root_prev = best;
            self.root_best = 0;
            let (mut alpha, mut beta) = (-INF, INF);
            if self.o.asp && d >= 4 && wert.abs() < MATE_BOUND {
                alpha = wert - 40;
                beta = wert + 40;
            }
            let mut s = if self.o.minimax { self.minimax(pos, d, 0) } else { self.negamax(pos, d, alpha, beta, 0, false) };
            if !self.o.minimax && !self.stop && (s <= alpha || s >= beta) {
                self.root_best = 0;
                self.stat.asp_fehl += 1;
                s = self.negamax(pos, d, -INF, INF, 0, false);
            }
            if self.stop {
                break;
            }
            best = self.root_best;
            wert = s;
            fertig = d;
            let stand = Ergebnis { zug: best, wert, tiefe: d, knoten: self.knoten, ruheknoten: self.ruheknoten };
            je_tiefe(&stand, &self.pv[0][..self.pvn[0]]);
            if wert.abs() >= MATE_BOUND && d >= MATE - wert.abs() + 2 {
                break;
            }
        }
        if best == 0 {
            best = if self.root_best != 0 { self.root_best } else { pos.legal_moves().first().copied().unwrap_or(0) };
        }
        Ergebnis { zug: best, wert, tiefe: fertig, knoten: self.knoten, ruheknoten: self.ruheknoten }
    }

    /// Protokolliert den Knoten dieser Stellung als inneren Knoten mit dem Fenster (alpha, beta). Vorher wird die Stellung
    /// eine Tiefe flacher gesucht, damit Tabelle, Killer und History wie in einer laufenden Suche gefüllt sind.
    pub fn knoten_protokoll(&mut self, pos: &mut Position, tiefe: i32, alpha: i32, beta: i32) -> i32 {
        self.spur_ply = -1;
        if tiefe > 1 {
            self.suche(pos, tiefe - 1, 0, true, |_, _| {});
        } else {
            self.zuruecksetzen(0);
        }
        self.netz_start(pos);
        self.stat = Statistik::default();
        self.knoten = 0;
        self.stop = false;
        self.limit = 0;
        self.root_depth = tiefe;
        self.spur_ply = 1;
        let s = self.negamax(pos, tiefe, alpha, beta, 1, true);
        self.spur_ply = -1;
        s
    }

    /// Alle Zugfolgen bis zur Tiefe: (Stellungen, Abweichungen des fortgeschriebenen Akkumulators).
    pub fn pruefe_akkumulator(&mut self, pos: &mut Position, tiefe: u32) -> (u64, u64) {
        self.netz_start(pos);
        let mut aus = (0, 0);
        self.pruefe(pos, tiefe, &mut aus);
        aus
    }

    fn pruefe(&mut self, pos: &mut Position, tiefe: u32, aus: &mut (u64, u64)) {
        let netz = self.netz.clone().expect("ohne Netz");
        let mut neu = vec![0; self.acc.len()];
        netz.frisch(&pos.board, &mut neu);
        aus.0 += 1;
        aus.1 += u64::from(neu != self.acc);
        if tiefe == 0 {
            return;
        }
        let mut zuege = Moves::new();
        pos.gen(false, &mut zuege);
        for &m in zuege.as_slice() {
            if self.ziehe(pos, m) {
                self.pruefe(pos, tiefe - 1, aus);
            }
            self.zurueck(pos);
        }
    }

    pub fn knoten(&self) -> u64 {
        self.knoten
    }

    #[inline]
    fn bewerte(&mut self, pos: &Position) -> i32 {
        match &self.netz {
            Some(n) => {
                self.stat.netz_bewertungen += 1;
                if self.o.netz_frisch {
                    self.stat.netz_aenderungen += n.frisch(&pos.board, &mut self.acc);
                }
                n.wert(&self.acc, pos.side)
            }
            None => bewerte(pos, self.o.bewertung, &self.w),
        }
    }

    #[inline]
    fn zaehle(&mut self) -> bool {
        self.knoten += 1;
        if self.limit != 0 && self.knoten > self.limit {
            self.stop = true;
        }
        self.limit != 0 && self.knoten > self.limit
    }

    fn ordne(&self, pos: &Position, zuege: &mut Moves, tt_move: Move, ply: usize) {
        let mut key = [0i32; 256];
        let k = self.killers[ply];
        for i in 0..zuege.n {
            let m = zuege.m[i];
            let victim = opfer(pos, m);
            key[i] = if m == tt_move {
                1_000_000_000
            } else if victim != 0 || m_promo(m) != 0 {
                if self.o.sort_schlag {
                    100_000_000 + VAL[victim] * 16 + VAL[usize::from(m_promo(m))] - i32::from(pos.board[m_from(m)] & 7)
                } else {
                    0
                }
            } else if self.o.sort_killer && m == k[0] {
                90_000_000
            } else if self.o.sort_killer && m == k[1] {
                80_000_000
            } else if self.o.sort_hist {
                self.hist[usize::from(pos.board[m_from(m)]) * 128 + m_to(m)]
            } else {
                0
            };
        }
        sortiere(zuege, &mut key);
    }

    fn ruhesuche(&mut self, pos: &mut Position, mut alpha: i32, beta: i32, ply: i32) -> i32 {
        self.pvn[ply as usize] = 0;
        self.ruheknoten += 1;
        if self.zaehle() {
            return 0;
        }
        let schach = pos.in_check();
        let mut best = -INF;
        if !schach {
            best = self.bewerte(pos);
            if best >= beta || ply >= 60 {
                return best;
            }
            alpha = alpha.max(best);
        } else if ply >= 60 {
            return self.bewerte(pos);
        }
        let mut zuege = Moves::new();
        pos.gen(!schach, &mut zuege);
        let mut key = [0i32; 256];
        for i in 0..zuege.n {
            let m = zuege.m[i];
            key[i] = VAL[opfer(pos, m)] * 16 + VAL[usize::from(m_promo(m))] - i32::from(pos.board[m_from(m)] & 7);
        }
        sortiere(&mut zuege, &mut key);
        let mut legal = 0;
        for i in 0..zuege.n {
            let m = zuege.m[i];
            // Ist das Opfer mindestens so viel wert wie der Schläger, ist der Abtauschwert nie negativ: nicht rechnen.
            if self.o.see && !schach && VAL[opfer(pos, m)] < VAL[usize::from(pos.board[m_from(m)] & 7)] && see(pos, m) < 0 {
                self.stat.see_weg += 1;
                continue;
            }
            if !self.ziehe(pos, m) {
                self.zurueck(pos);
                continue;
            }
            legal += 1;
            let s = -self.ruhesuche(pos, -beta, -alpha, ply + 1);
            self.zurueck(pos);
            if self.stop {
                return 0;
            }
            if s > best {
                best = s;
                if s > alpha {
                    alpha = s;
                    self.merke(ply as usize, m);
                    if s >= beta {
                        break;
                    }
                }
            }
        }
        if schach && legal == 0 {
            return -MATE + ply;
        }
        best
    }

    /// Ein Zug ist ausgeführt: die Folgestellung mit dem Fenster (alpha, beta) aus Sicht des Ziehenden suchen.
    #[inline]
    fn kind(&mut self, pos: &mut Position, tiefe: i32, alpha: i32, beta: i32, ply: i32, zeile: Option<usize>) -> i32 {
        let s = -self.negamax(pos, tiefe, -beta, -alpha, ply + 1, true);
        if let Some(z) = zeile {
            self.spur.zeilen[z].versuche.push(Versuch { tiefe, alpha, beta, wert: s });
        }
        s
    }

    /// Protokollzeilen in Prüfreihenfolge; der Grund steht so fest, wie er beim Sortieren galt.
    fn zeilen_anlegen(&mut self, pos: &mut Position, zuege: &Moves, tt_move: Move, ply: usize) {
        let k = self.killers[ply];
        for &m in zuege.as_slice() {
            let schlag = opfer(pos, m) != 0 || m_promo(m) != 0;
            let grund = if m == tt_move {
                0
            } else if schlag {
                if self.o.sort_schlag { 1 } else { 4 }
            } else if self.o.sort_killer && (m == k[0] || m == k[1]) {
                2
            } else if self.o.sort_hist && self.hist[usize::from(pos.board[m_from(m)]) * 128 + m_to(m)] > 0 {
                3
            } else {
                4
            };
            let ruhig = pos.board[m_to(m)] == 0 && m_flag(m) != F_EP && m_promo(m) == 0;
            let gueltig = pos.make(m);
            pos.unmake();
            if gueltig {
                self.spur.zeilen.push(SpurZeile { zug: m, grund, status: 3, ruhig, versuche: Vec::new(), knoten: 0 });
            }
        }
    }

    fn negamax(&mut self, pos: &mut Position, mut depth: i32, mut alpha: i32, beta: i32, ply: i32, can_null: bool) -> i32 {
        let o = self.o;
        self.pvn[ply as usize] = 0;
        // Matt geht der 50-Züge-Regel vor.
        let fuenfzig = pos.half >= 100 && !(pos.in_check() && pos.legal_moves().is_empty());
        if ply > 0 && (fuenfzig || pos.repetitions() >= 1 || pos.insufficient()) {
            self.knoten += 1;
            return 0;
        }
        let schach = pos.in_check();
        if o.chk && schach && ply < 2 * self.root_depth {
            depth += 1;
        }
        if depth <= 0 || ply >= 60 {
            if o.qs {
                return self.ruhesuche(pos, alpha, beta, ply);
            }
            if self.zaehle() {
                return 0;
            }
            return self.bewerte(pos);
        }
        if self.zaehle() {
            return 0;
        }

        let protokoll = self.spur_ply == ply;
        if protokoll {
            self.spur = Spur::default();
        }
        let p = ply as usize;
        let mut tt_move = 0;
        let mut idx = 0;
        if o.tt {
            idx = (pos.key >> 32) as usize & ((1 << o.tt_bits) - 1);
            let e = self.tabelle[idx];
            self.stat.tt_anfragen += 1;
            if e.flag != 0 && e.key == pos.key {
                self.stat.tt_treffer += 1;
                tt_move = e.mv;
                if ply > 0 && i32::from(e.depth) >= depth {
                    let mut s = i32::from(e.score);
                    if s >= MATE_BOUND {
                        s -= ply;
                    } else if s <= -MATE_BOUND {
                        s += ply;
                    }
                    if e.flag == 1 || (e.flag == 2 && s >= beta) || (e.flag == 3 && s <= alpha) {
                        self.stat.tt_abschluesse += 1;
                        if protokoll {
                            self.spur.abbruch = "tabelle";
                        }
                        return s;
                    }
                }
            }
        }
        if ply == 0 && tt_move == 0 {
            tt_move = self.root_prev;
        }

        let mut statisch = 0;
        if (o.nmp || o.rfp || o.fut) && !schach {
            statisch = self.bewerte(pos);
            if protokoll {
                self.spur.statisch = Some(statisch);
            }
        }
        if ply > 0 && !schach && beta.abs() < MATE_BOUND {
            if o.rfp && depth <= 3 && statisch - 120 * depth >= beta {
                self.stat.rfp += 1;
                if protokoll {
                    self.spur.abbruch = "weit_ueber_schranke";
                }
                return statisch;
            }
            if o.nmp && can_null && depth >= 3 && statisch >= beta && (o.nmp_unsafe || pos.has_pieces(pos.side)) {
                let red = 2 + (depth >> 2);
                pos.make_null();
                self.stat.null_versuche += 1;
                let s = -self.negamax(pos, depth - 1 - red, -beta, -beta + 1, ply + 1, false);
                pos.unmake_null();
                if self.stop {
                    return 0;
                }
                if protokoll {
                    self.spur.null = Some((depth - 1 - red, s));
                }
                if s >= beta {
                    self.stat.null_schnitte += 1;
                    if protokoll {
                        self.spur.abbruch = "null_zug";
                    }
                    return if s >= MATE_BOUND { beta } else { s };
                }
            }
        }

        let mut zuege = Moves::new();
        pos.gen(false, &mut zuege);
        self.ordne(pos, &mut zuege, tt_move, p);
        if protokoll {
            self.zeilen_anlegen(pos, &zuege, tt_move, p);
        }
        let alpha0 = alpha;
        let (mut best, mut best_move, mut legal, mut ruhige) = (-INF, 0, 0, 0);
        for i in 0..zuege.n {
            let m = zuege.m[i];
            let ruhig = pos.board[m_to(m)] == 0 && m_flag(m) != F_EP && m_promo(m) == 0;
            if !self.ziehe(pos, m) {
                self.zurueck(pos);
                continue;
            }
            legal += 1;
            let zeile = if protokoll { self.spur.zeilen.iter().position(|z| z.zug == m) } else { None };
            let gibt_schach = (o.lmr || o.fut || o.lmp) && pos.in_check();
            if ruhig {
                ruhige += 1;
            }
            if (o.fut || o.lmp) && ply > 0 && !schach && ruhig && !gibt_schach && legal > 1 && best > -MATE_BOUND {
                let bringt_nichts = o.fut && depth <= 2 && statisch + 100 + 150 * (depth - 1) <= alpha;
                let zu_spaet = o.lmp && depth <= 3 && ruhige > 3 + 2 * depth * depth;
                if bringt_nichts || zu_spaet {
                    if bringt_nichts {
                        self.stat.fut += 1;
                    } else {
                        self.stat.lmp += 1;
                    }
                    if let Some(z) = zeile {
                        self.spur.zeilen[z].status = if bringt_nichts { 1 } else { 2 };
                    }
                    self.zurueck(pos);
                    continue;
                }
            }
            let nd = depth - 1;
            let vorher = self.knoten;
            if let Some(z) = zeile {
                self.spur.zeilen[z].status = 0;
            }
            let s = if legal == 1 {
                self.kind(pos, nd, alpha, beta, ply, zeile)
            } else {
                let mut red = 0;
                let k = self.killers[p];
                if o.lmr && depth >= 3 && legal > o.lmr_ab && ruhig && !schach && !gibt_schach && m != k[0] && m != k[1] {
                    red = if o.lmr_r > 0 { o.lmr_r } else { 1 + i32::from(legal > 8) + i32::from(depth >= 8 && legal > 16) };
                    if red > nd - 1 {
                        red = (nd - 1).max(0);
                    }
                    if red > 0 {
                        self.stat.lmr_gekuerzt += 1;
                    }
                }
                if o.pvs {
                    let mut s = self.kind(pos, nd - red, alpha, alpha + 1, ply, zeile);
                    if s > alpha && red != 0 {
                        self.stat.lmr_nach += 1;
                        s = self.kind(pos, nd, alpha, alpha + 1, ply, zeile);
                    }
                    if s > alpha && s < beta {
                        self.stat.pvs_nach += 1;
                        s = self.kind(pos, nd, alpha, beta, ply, zeile);
                    }
                    s
                } else if red != 0 {
                    let mut s = self.kind(pos, nd - red, alpha, alpha + 1, ply, zeile);
                    if s > alpha {
                        self.stat.lmr_nach += 1;
                        s = self.kind(pos, nd, alpha, beta, ply, zeile);
                    }
                    s
                } else {
                    self.kind(pos, nd, alpha, beta, ply, zeile)
                }
            };
            self.zurueck(pos);
            if let Some(z) = zeile {
                self.spur.zeilen[z].knoten = self.knoten - vorher;
            }
            if self.stop {
                return 0;
            }
            if s > best {
                best = s;
                best_move = m;
                if s > alpha {
                    alpha = s;
                    self.merke(p, m);
                    if ply == 0 {
                        self.root_best = m;
                    }
                    if s >= beta {
                        self.stat.schnitte += 1;
                        if legal == 1 {
                            self.stat.schnitte_erster += 1;
                        }
                        if ruhig {
                            let k = &mut self.killers[p];
                            if k[0] != m {
                                k[1] = k[0];
                                k[0] = m;
                            }
                            let h = usize::from(pos.board[m_from(m)]) * 128 + m_to(m);
                            self.hist[h] = (self.hist[h] + depth * depth).min(10_000_000);
                        }
                        break;
                    }
                }
            }
        }
        if legal == 0 {
            return if schach { -MATE + ply } else { 0 };
        }
        if ply == 0 && self.root_best == 0 {
            self.root_best = best_move;
        }
        if o.tt {
            let mut s = best;
            if s >= MATE_BOUND {
                s += ply;
            } else if s <= -MATE_BOUND {
                s -= ply;
            }
            self.tabelle[idx] = Eintrag {
                key: pos.key,
                mv: best_move,
                score: s as i16,
                depth: depth.min(127) as i8,
                flag: if best >= beta {
                    2
                } else if best > alpha0 {
                    1
                } else {
                    3
                },
            };
        }
        best
    }
}
