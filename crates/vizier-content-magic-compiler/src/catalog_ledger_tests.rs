use super::{IdLedger, LedgerError};
use std::path::Path;

const LEDGER: &str = "vizier-id-ledger 1\n\
    name\tsubtype\t1\tBear\n\
    name\tsubtype\t0\tElf\n\
    rows\tcard:a\tcard=0\tcost=0,2\n\
    rows\tcard:b\tcard=1\tcost=1\n";

fn refused(from: &str, to: &str) -> String {
    assert!(LEDGER.contains(from), "{from:?}");
    IdLedger::parse(&LEDGER.replacen(from, to, 1))
        .unwrap_err()
        .to_string()
}

#[test]
fn a_ledger_is_written_in_one_order() {
    let ledger = IdLedger::parse(LEDGER).unwrap();
    assert_eq!(ledger.to_text(), LEDGER);
    let shuffled = "vizier-id-ledger 1\n\
        rows\tcard:b\tcard=1\tcost=1\n\
        name\tsubtype\t0\tElf\n\
        rows\tcard:a\tcost=0,2\tcard=0\n\
        name\tsubtype\t1\tBear\n";
    assert_eq!(IdLedger::parse(shuffled).unwrap().to_text(), LEDGER);
    assert_eq!(
        IdLedger::parse("vizier-id-ledger 1\n").unwrap(),
        IdLedger::default()
    );
}

#[test]
fn a_wrong_or_duplicate_id_is_refused_by_name() {
    assert_eq!(
        refused("card:b\tcard=1", "card:b\tcard=0"),
        "the ID ledger gives card ID 0 to both card:a and card:b"
    );
    assert_eq!(
        refused("1\tBear", "0\tBear"),
        "the ID ledger gives subtype ID 0 to both Bear and Elf"
    );
    assert_eq!(
        refused("cost=1\n", "cost=3\n"),
        "the ID ledger has no key for cost ID 1; a key that is gone keeps its line"
    );
    assert_eq!(
        refused("card:b", "card:a"),
        "the ID ledger lists card:a twice"
    );
    assert_eq!(
        refused("0\tElf", "0\tBear"),
        "the ID ledger lists subtype `Bear` twice"
    );
}

#[test]
fn a_malformed_ledger_is_refused_by_line() {
    assert_eq!(IdLedger::parse(""), Err(LedgerError::Header));
    assert_eq!(
        IdLedger::parse("vizier-id-ledger 2\n"),
        Err(LedgerError::Header)
    );
    for line in [
        "<<<<<<< ours",
        "=======",
        "",
        "name\tcolor\t0\tRed",
        "name\tsubtype\tone\tElf",
        "rows\tcard:c\tpage=1",
        "rows\tcard:c\tcard=1\tcard=2",
        "rows\tcard:c\tcard=-1",
    ] {
        assert_eq!(
            IdLedger::parse(&format!("vizier-id-ledger 1\n{line}\n")),
            Err(LedgerError::Line(2)),
            "{line:?}"
        );
    }
}

#[test]
fn only_a_first_release_starts_without_a_ledger_file() {
    let absent = Path::new(env!("CARGO_MANIFEST_DIR")).join("no-such-ledger.txt");
    assert_eq!(IdLedger::read(&absent, true), Ok(IdLedger::default()));
    let error = IdLedger::read(&absent, false).unwrap_err();
    assert_eq!(error, LedgerError::Absent(absent.clone()));
    assert_eq!(
        error.to_string(),
        format!(
            "there is no ID ledger at {}; only a first release starts without one",
            absent.display()
        )
    );
    // A file that is there is never dropped for an empty ledger.
    let present = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert_eq!(
        IdLedger::read(&present, true),
        Err(LedgerError::Present(present.clone()))
    );
    assert_eq!(IdLedger::read(&present, false), Err(LedgerError::Header));
}
