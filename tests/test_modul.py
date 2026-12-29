"""Das gebaute Wheel rechnet auf jeder Plattform dasselbe (Sollwerte vom Windows-Bau)."""

import pytest
import schachkern

VOLL = "qs,order,tt,pvs,asp,nmp,lmr,chk,prune,see,eval=full"


@pytest.mark.parametrize(
    ("fen", "zug", "wert", "knoten", "zugfolgen", "bewertung"),
    [
        ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", "b1c3", 12, 3692, 8902, 10),
        ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", "e2a6", -63, 23462, 97862, 53),
        ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", "b4c4", 31, 5020, 2812, -53),
    ],
)
def test_gleiche_ergebnisse_wie_unter_windows(fen, zug, wert, knoten, zugfolgen, bewertung):
    r = schachkern.suche(fen, VOLL, 6, 0)
    assert (r["zug"], r["wert"], r["tiefe"], r["knoten"]) == (zug, wert, 6, knoten)
    assert schachkern.perft(fen, 3) == zugfolgen
    assert schachkern.bewerte(fen, "eval=full") == bewertung


def test_version_passt_zur_cargo_toml():
    from pathlib import Path

    text = (Path(__file__).resolve().parents[1] / "Cargo.toml").read_text(encoding="utf-8")
    assert f'version = "{schachkern.__version__}"' in text


def test_matt_geht_der_50_zuege_regel_vor():
    r = schachkern.suche("6k1/5ppp/8/8/8/8/8/R5K1 w - - 99 80", "", 2, 0)
    assert r["zug"] == "a1a8" and r["wert"] > 29_000


def test_wurzelzuege_kennen_die_gespielten_zuege():
    fen = "4k3/8/8/8/8/8/4PP2/4K3 w - - 0 1"
    zuege = ["e1d1", "e8d8", "d1e1"]
    mit = dict((z, w) for z, w, _, _ in schachkern.wurzelzuege(fen, "", 2, zuege))
    ohne = schachkern.stand(fen, zuege)["fen"]
    assert mit["d8e8"] == 0
    assert dict((z, w) for z, w, _, _ in schachkern.wurzelzuege(ohne, "", 2))["d8e8"] != 0
