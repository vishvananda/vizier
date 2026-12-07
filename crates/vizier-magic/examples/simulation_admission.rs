//! Audit public two-player inventories against the production V8 definition gate.
//! Usage: `simulation_admission CARDPACK.vzc INVENTORIES.tsv`
//! TSV rows: case-id, player (1/2), Oracle UUID, positive copies. No hidden input.

use std::{collections::BTreeMap, error::Error, fmt::Write, fs, io, path::Path};
use vizier_core::PlayerId;
use vizier_magic::{CardPack, MAX_COMBAT_ANALYSIS_CARDS, SimulationDecklist, SimulationProfileId};

const MAX_INPUT_BYTES: u64 = 1_048_576;
const MAX_CASES: usize = 512;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [pack_path, inventory_path] = args.as_slice() else {
        return Err(invalid("usage: simulation_admission CARDPACK.vzc INVENTORIES.tsv").into());
    };
    let pack = CardPack::from_artifact(&bounded_read(Path::new(pack_path), 64 * MAX_INPUT_BYTES)?)?;
    let input = String::from_utf8(bounded_read(Path::new(inventory_path), MAX_INPUT_BYTES)?)?;
    let cases = parse(&pack, &input)?;
    let mut hash = String::with_capacity(64);
    for byte in pack.canonical_hash().0 {
        write!(hash, "{byte:02x}")?;
    }
    println!("cardpack\t{hash}");
    println!(
        "case\tprofile_supported\tadmitted\tplayer1_cards\tplayer2_cards\tunsupported_definitions"
    );
    for (name, decks) in cases {
        let report = SimulationProfileId::DeclaredTargetedSpellsV1.audit_decks(&pack, &decks)?;
        let unsupported = report
            .unsupported_definitions
            .iter()
            .map(|definition| definition.index().to_string())
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "{name}\t{}\t{}\t{}\t{}\t{unsupported}",
            report.profile_supported,
            report.admitted,
            decks[0].definitions.len(),
            decks[1].definitions.len()
        );
    }
    Ok(())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn bounded_read(path: &Path, maximum: u64) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(maximum + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > maximum {
        return Err(invalid("input exceeds byte bound"));
    }
    Ok(bytes)
}

fn parse(pack: &CardPack, input: &str) -> io::Result<BTreeMap<String, [SimulationDecklist; 2]>> {
    let mut cases = BTreeMap::new();
    for line in input.lines() {
        let columns: Vec<_> = line.split('\t').collect();
        let [name, player, oracle, copies] = columns.as_slice() else {
            return Err(invalid("expected case, player, Oracle UUID and copies"));
        };
        if name.is_empty()
            || name.len() > 100
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        {
            return Err(invalid("invalid case identifier"));
        }
        let index = match *player {
            "1" => 0,
            "2" => 1,
            _ => return Err(invalid("player must be 1 or 2")),
        };
        let copies: usize = copies.parse().map_err(|_| invalid("invalid copies"))?;
        if !(1..=MAX_COMBAT_ANALYSIS_CARDS).contains(&copies) {
            return Err(invalid("copies exceed inventory bound"));
        }
        let definition = pack
            .id_for_oracle(oracle)
            .ok_or_else(|| invalid("Oracle UUID missing from pinned pack"))?;
        if !cases.contains_key(*name) && cases.len() == MAX_CASES {
            return Err(invalid("case count exceeds bound"));
        }
        let decks = cases.entry((*name).to_owned()).or_insert_with(|| {
            [
                SimulationDecklist {
                    player: PlayerId(1),
                    definitions: Vec::new(),
                },
                SimulationDecklist {
                    player: PlayerId(2),
                    definitions: Vec::new(),
                },
            ]
        });
        if decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            + copies
            > MAX_COMBAT_ANALYSIS_CARDS
        {
            return Err(invalid("combined inventory exceeds bound"));
        }
        decks[index]
            .definitions
            .extend(std::iter::repeat_n(definition, copies));
    }
    if cases.is_empty()
        || cases
            .values()
            .any(|decks| decks.iter().any(|deck| deck.definitions.is_empty()))
    {
        return Err(invalid("each case requires two nonempty inventories"));
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
    fn pack() -> CardPack {
        CardPack::from_artifact(include_bytes!(
            "../../../fixtures/analysis/printed-combat.vzc"
        ))
        .unwrap()
    }
    #[test]
    fn preserves_copies_and_combines_repeated_rows() {
        let cases = parse(
            &pack(),
            &format!("duel\t2\t{FOREST}\t3\nduel\t1\t{FOREST}\t2\nduel\t1\t{FOREST}\t1\n"),
        )
        .unwrap();
        assert_eq!(cases["duel"][0].definitions.len(), 3);
        assert_eq!(cases["duel"][1].definitions.len(), 3);
    }
    #[test]
    fn rejects_missing_players_unknown_cards_and_oversized_inventory() {
        for input in [
            String::new(),
            format!("duel\t1\t{FOREST}\t1"),
            "duel\t1\tunknown\t1".into(),
            format!("duel\t1\t{FOREST}\t0"),
            format!(
                "duel\t1\t{FOREST}\t{}\nduel\t2\t{FOREST}\t1",
                MAX_COMBAT_ANALYSIS_CARDS
            ),
            format!("bad name\t1\t{FOREST}\t1"),
            format!("duel\t3\t{FOREST}\t1"),
        ] {
            assert!(parse(&pack(), &input).is_err(), "{input}");
        }
    }
}
