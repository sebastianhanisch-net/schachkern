//! Kleines Netz 768 → H je Sicht → 1 in Ganzzahlen; die erste Schicht (Akkumulator) lässt sich bei jedem Zug fortschreiben.
use crate::brett::felder;

/// Obergrenze der verdeckten Werte (entspricht 1,0 im Training).
pub const QA: i32 = 255;
/// Skala der Ausgabegewichte.
pub const QB: i32 = 64;
/// Ausgabe 1,0 entspricht so vielen Hundertstelbauern.
pub const SKALA: i64 = 400;

pub struct Netz {
    pub h: usize,
    w: Vec<i16>,
    b: Vec<i16>,
    out: Vec<i16>,
    ob: i32,
}

/// Eingabe einer Figur aus Sicht `v` (0 Weiß, 1 Schwarz): erst die eigenen, dann die fremden Figurenarten, je 64 Felder.
#[inline]
pub fn merkmal(figur: u8, sq: usize, v: usize) -> usize {
    let t = usize::from(figur & 7) - 1;
    let farbe = usize::from(figur >> 3);
    let s64 = (sq >> 4) * 8 + (sq & 7);
    (usize::from(farbe != v) * 6 + t) * 64 + if v == 1 { s64 ^ 56 } else { s64 }
}

impl Netz {
    /// Format: "NN01", u32 H, dann little-endian i16: w[768·H], b[H], out[2H]; zuletzt i32 Ausgabe-Achsenabschnitt.
    pub fn lesen(daten: &[u8]) -> Result<Netz, String> {
        if daten.len() < 8 || &daten[..4] != b"NN01" {
            return Err("keine Netzdatei".into());
        }
        let h = u32::from_le_bytes(daten[4..8].try_into().unwrap()) as usize;
        if h == 0 || h > 1024 {
            return Err("Netzbreite außerhalb 1 bis 1024".into());
        }
        let n = 768 * h + h + 2 * h;
        if daten.len() != 8 + 2 * n + 4 {
            return Err("Netzdatei hat die falsche Länge".into());
        }
        let mut werte = daten[8..8 + 2 * n].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]));
        let w: Vec<i16> = werte.by_ref().take(768 * h).collect();
        let b: Vec<i16> = werte.by_ref().take(h).collect();
        let out: Vec<i16> = werte.collect();
        let ob = i32::from_le_bytes(daten[8 + 2 * n..].try_into().unwrap());
        Ok(Netz { h, w, b, out, ob })
    }

    /// Akkumulator (erst Sicht Weiß, dann Sicht Schwarz) vom Brett neu rechnen; gibt die Zahl der Figuren zurück.
    pub fn frisch(&self, board: &[u8; 128], acc: &mut [i32]) -> u64 {
        let h = self.h;
        for v in 0..2 {
            for j in 0..h {
                acc[v * h + j] = i32::from(self.b[j]);
            }
        }
        let mut figuren = 0;
        for sq in felder() {
            let p = board[sq];
            if p != 0 {
                self.aendere(acc, p, sq, 1);
                figuren += 1;
            }
        }
        figuren
    }

    #[inline]
    pub fn aendere(&self, acc: &mut [i32], figur: u8, sq: usize, vorzeichen: i32) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: nur aufgerufen, wenn der Prozessor AVX2 hat.
            return unsafe { self.aendere_avx2(acc, figur, sq, vorzeichen) };
        }
        self.aendere_allgemein(acc, figur, sq, vorzeichen);
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn aendere_avx2(&self, acc: &mut [i32], figur: u8, sq: usize, vorzeichen: i32) {
        self.aendere_allgemein(acc, figur, sq, vorzeichen);
    }

    #[inline(always)]
    fn aendere_allgemein(&self, acc: &mut [i32], figur: u8, sq: usize, vorzeichen: i32) {
        let h = self.h;
        for v in 0..2 {
            let i = merkmal(figur, sq, v) * h;
            for (a, &w) in acc[v * h..(v + 1) * h].iter_mut().zip(&self.w[i..i + h]) {
                *a += vorzeichen * i32::from(w);
            }
        }
    }

    /// Wert in Hundertstelbauern aus Sicht der Seite am Zug.
    pub fn wert(&self, acc: &[i32], seite: usize) -> i32 {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: nur aufgerufen, wenn der Prozessor AVX2 hat.
            return unsafe { self.wert_avx2(acc, seite) };
        }
        self.wert_allgemein(acc, seite)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn wert_avx2(&self, acc: &[i32], seite: usize) -> i32 {
        self.wert_allgemein(acc, seite)
    }

    #[inline(always)]
    fn wert_allgemein(&self, acc: &[i32], seite: usize) -> i32 {
        let h = self.h;
        let mut summe = i64::from(self.ob);
        for (k, v) in [seite, seite ^ 1].into_iter().enumerate() {
            // Je 128 Summanden bleiben sicher in i32 (128 · 255 · 32768 < 2^31).
            for (a, w) in acc[v * h..(v + 1) * h].chunks(128).zip(self.out[k * h..(k + 1) * h].chunks(128)) {
                let teil: i32 = a.iter().zip(w).map(|(&a, &w)| a.clamp(0, QA) * i32::from(w)).sum();
                summe += i64::from(teil);
            }
        }
        (summe * SKALA / i64::from(QA * QB)).clamp(-28_000, 28_000) as i32
    }
}
