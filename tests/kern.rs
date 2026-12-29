//! Schnelle Tests des Kerns; die großen Vergleiche gegen die JavaScript-Vorlage liegen nicht in diesem Repo.
use schachkern::brett::{move_name, perft, Position, Regeln, START_FEN};
use schachkern::suche::{see, Optionen, Sucher, MATE};

const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
const VOLL: &str = "qs,order,tt,pvs,asp,nmp,lmr,chk,prune,see,eval=full";

fn stellung(fen: &str) -> Position {
    Position::from_fen(fen).unwrap()
}

fn suche(fen: &str, einstellungen: &str, tiefe: i32) -> (String, i32) {
    let r = Sucher::new(Optionen::lesen(einstellungen).unwrap()).suche(&mut stellung(fen), tiefe, 0, true, |_, _| {});
    (move_name(r.zug), r.wert)
}

#[test]
fn zugfolgen_wie_veroeffentlicht() {
    assert_eq!(perft(&mut stellung(START_FEN), 4), 197_281);
    assert_eq!(perft(&mut stellung(KIWIPETE), 3), 97_862);
    assert_eq!(perft(&mut stellung("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"), 5), 674_624);
    assert_eq!(perft(&mut stellung("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1"), 4), 422_333);
}

#[test]
fn zuruecknehmen_stellt_alles_wieder_her() {
    let mut pos = stellung(KIWIPETE);
    let vorher = (pos.board, pos.king, pos.side, pos.castle, pos.ep, pos.half, pos.key);
    for zug in pos.legal_moves() {
        assert!(pos.make(zug));
        let mut frisch = pos.clone();
        frisch.compute_key();
        assert_eq!(pos.key, frisch.key, "Schlüssel nach {}", move_name(zug));
        pos.unmake();
        assert_eq!(vorher, (pos.board, pos.king, pos.side, pos.castle, pos.ep, pos.half, pos.key), "{}", move_name(zug));
    }
}

#[test]
fn wiederholung_nach_vier_halbzuegen() {
    let mut pos = stellung(START_FEN);
    for zug in ["g1f3", "g8f6", "f3g1", "f6g8"] {
        pos.play_uci(zug).unwrap();
    }
    assert_eq!(pos.repetitions(), 1);
}

#[test]
fn matt_in_eins_und_patt() {
    assert_eq!(suche("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", VOLL, 4), ("a1a8".to_string(), MATE - 1));
    assert_eq!(suche("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", VOLL, 4).1, 0);
}

#[test]
fn ruhesuche_sieht_den_rueckschlag() {
    // Die Dame kann einen gedeckten Bauern schlagen: ohne Ruhesuche sieht das bei Tiefe 1 wie ein Gewinn aus.
    let fen = "4k3/8/4p3/3p4/8/8/3Q4/4K3 w - - 0 1";
    assert_eq!(suche(fen, "eval=mat", 1).0, "d2d5");
    assert_ne!(suche(fen, "qs,eval=mat", 1).0, "d2d5");
    let mut pos = stellung(fen);
    let schlag = pos.legal_moves().into_iter().find(|&m| move_name(m) == "d2d5").unwrap();
    assert_eq!(see(&mut pos, schlag), 100 - 900);
}

#[test]
fn fehlerhafte_eingaben_werden_abgelehnt() {
    for fen in ["", "8/8/8/8/8/8/8/8 w - - 0 1", "xyz", "kk6/8/8/8/8/8/8/K7 w - - 0 1"] {
        assert!(Position::from_fen(fen).is_err(), "{fen}");
    }
    assert!(Optionen::lesen("qs,quatsch").is_err());
    assert!(Optionen::lesen("ttbits=40").is_err());
}

#[test]
fn fen_hin_und_zurueck() {
    for fen in [START_FEN, KIWIPETE, "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1"] {
        assert_eq!(stellung(fen).to_fen(), fen);
    }
}

#[test]
fn abgeschaltete_regeln_aendern_die_zahlen() {
    let zahl = |fen: &str, regeln: &str, tiefe| {
        let mut p = stellung(fen);
        p.regeln = Regeln::lesen(regeln).unwrap();
        perft(&mut p, tiefe)
    };
    let drei = "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1";
    assert!(zahl(drei, "ohne_fesselung", 2) > zahl(drei, "", 2));
    assert!(zahl(drei, "ohne_ep", 3) < zahl(drei, "", 3));
    assert!(zahl(KIWIPETE, "ohne_rochade", 2) > zahl(KIWIPETE, "", 2));
    // Schlägt jemand bei abgeschalteter Fesselung den König, endet die Folge dort, ohne Absturz.
    assert!(zahl("4r1k1/8/8/8/8/8/4N3/4K3 w - - 0 1", "ohne_fesselung", 4) > 0);
}

#[test]
fn minimax_und_alpha_beta_haben_denselben_wert_und_zug() {
    for fen in [KIWIPETE, "4k3/8/2p5/3p4/8/8/3Q4/4K3 w - - 0 1", START_FEN] {
        assert_eq!(suche(fen, "eval=mat", 3), suche(fen, "minimax,eval=mat", 3), "{fen}");
    }
}

#[test]
fn hauptvariante_ist_spielbar_und_beginnt_mit_dem_besten_zug() {
    let mut letzte = Vec::new();
    let r = Sucher::new(Optionen::lesen("qs,eval=mat").unwrap()).suche(&mut stellung(KIWIPETE), 3, 0, true, |_, pv| letzte = pv.to_vec());
    assert_eq!(letzte.first(), Some(&r.zug));
    let mut pos = stellung(KIWIPETE);
    for m in letzte {
        pos.play_uci(&move_name(m)).unwrap();
    }
}
