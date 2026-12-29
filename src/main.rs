//! Kommandozeile für Prüfungen und Messungen.
//!   schachkern perft
//!   schachkern auftraege          (Zeilen "tiefe;knoten;einstellungen;fen" von der Standardeingabe)
//!   schachkern duell <a> <b> <eröffnungen.txt> <knoten> <threads>
use schachkern::brett::{perft, Position, START_FEN};
use schachkern::partie::duell;
use schachkern::suche::{Optionen, Sucher};
use std::io::BufRead;
use std::time::Instant;

const PERFT: [(&str, &str, &[u64]); 6] = [
    ("Start", START_FEN, &[20, 400, 8902, 197281, 4865609]),
    ("Kiwipete", "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", &[48, 2039, 97862, 4085603, 193690690]),
    ("Position 3", "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", &[14, 191, 2812, 43238, 674624]),
    ("Position 4", "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1", &[6, 264, 9467, 422333, 15833292]),
    ("Position 5", "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", &[44, 1486, 62379, 2103487, 89941194]),
    ("Position 6", "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10", &[46, 2079, 89890, 3894594, 164075551]),
];

fn lauf() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("perft") => {
            let (mut fehler, mut summe, t) = (0, 0u64, Instant::now());
            for (name, fen, soll) in PERFT {
                let mut pos = Position::from_fen(fen)?;
                for (i, &s) in soll.iter().enumerate() {
                    let ist = perft(&mut pos, i as u32 + 1);
                    summe += ist;
                    if ist != s {
                        fehler += 1;
                        println!("FEHLER {name} Tiefe {}: {ist} statt {s}", i + 1);
                    }
                }
            }
            let sek = t.elapsed().as_secs_f64();
            println!("{fehler} Fehler, {summe} Blätter in {sek:.1} s = {:.1} Mio./s", summe as f64 / sek / 1e6);
            if fehler > 0 {
                return Err("perft weicht ab".into());
            }
        }
        Some("auftraege") => {
            for zeile in std::io::stdin().lock().lines() {
                let zeile = zeile.map_err(|e| e.to_string())?;
                let teile: Vec<&str> = zeile.splitn(4, ';').collect();
                let [tiefe, knoten, einstellungen, fen] = teile[..] else { return Err(format!("Zeile unvollständig: {zeile}")) };
                let mut s = Sucher::new(Optionen::lesen(einstellungen)?);
                let mut pos = Position::from_fen(fen)?;
                let t = Instant::now();
                let r = s.suche(&mut pos, tiefe.parse().map_err(|_| "Tiefe")?, knoten.parse().map_err(|_| "Knoten")?, true, |_, _| {});
                println!("{} {} {} {} {:.6}", r.zug, r.wert, r.tiefe, r.knoten, t.elapsed().as_secs_f64());
            }
        }
        Some("duell") if a.len() == 6 => {
            let text = std::fs::read_to_string(&a[3]).map_err(|e| e.to_string())?;
            let ops: Vec<Vec<String>> = text.lines().map(|z| z.split_whitespace().map(String::from).collect()).collect();
            let knoten = a[4].parse().map_err(|_| "Knoten")?;
            let threads = a[5].parse().map_err(|_| "Threads")?;
            let (x, y) = (Optionen::lesen(&a[1])?.into(), Optionen::lesen(&a[2])?.into());
            for [x, y] in duell(&x, &y, &ops, knoten, threads)? {
                println!("{x} {y}");
            }
        }
        _ => return Err("Aufruf: perft | auftraege | duell <a> <b> <eröffnungen> <knoten> <threads>".into()),
    }
    Ok(())
}

fn main() {
    if let Err(t) = lauf() {
        eprintln!("{t}");
        std::process::exit(1);
    }
}
