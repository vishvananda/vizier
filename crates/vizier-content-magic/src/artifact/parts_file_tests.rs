//! The file of one match holds the same content as its release directory, and
//! any changed, missing or disordered part is refused.

use super::source_tests::{BOLT, Directory, MOUNTAIN, NOT_RELEASED, WARDEN};
use super::*;

fn field(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// The offset of the first byte that depends on the match.
fn cards_offset(bytes: &[u8]) -> usize {
    let core = 8 + 4 + field(bytes, 8);
    core + 4 + field(bytes, core)
}

#[test]
fn a_match_file_holds_what_the_directory_holds() {
    let directory = Directory::new("file");
    let named = [WARDEN, BOLT, MOUNTAIN, BOLT];
    let bytes = match_file(&directory.0, &named).unwrap();
    assert!(is_match_file(&bytes));
    let file = load_match_file(&bytes).unwrap();
    let release = load_pack_cards(&directory.0, &named).unwrap();
    assert_eq!(file.catalog(), release.catalog());
    assert_eq!(file.ruleset(), release.ruleset());
    assert_eq!(file.reports(), release.reports());
    assert_eq!(file.roots(), release.roots());
    assert_eq!(file.release_flags(), release.release_flags());
    assert_eq!(file.release_root(), release.release_root());
    assert_eq!(file.closure_hash(), release.closure_hash());
    assert_eq!(Ok(file.release_root().0), pack_identity(&directory.0));
}

#[test]
fn matches_of_one_release_share_the_first_bytes() {
    let directory = Directory::new("shared");
    let bolt = match_file(&directory.0, &[BOLT]).unwrap();
    let warden = match_file(&directory.0, &[WARDEN, MOUNTAIN]).unwrap();
    let shared = cards_offset(&bolt);
    assert_eq!(bolt[..shared], warden[..shared]);
    assert_eq!(match_file_head(&directory.0).unwrap(), bolt[..shared]);
    assert_ne!(bolt[shared..], warden[shared..]);
}

#[test]
fn a_release_lists_the_ids_of_its_cards() {
    let directory = Directory::new("cards");
    let cards = release_cards(&directory.0).unwrap();
    let whole = load_pack(&directory.0).unwrap();
    assert_eq!(
        cards.keys().copied().collect::<BTreeSet<_>>(),
        whole.catalog.cards.iter().map(|card| card.id).collect()
    );
    assert_eq!(cards[&whole.catalog.id_for_oracle(BOLT).unwrap()], BOLT);
}

#[test]
fn a_changed_match_file_is_refused() {
    let directory = Directory::new("changed");
    let bytes = match_file(&directory.0, &[BOLT, MOUNTAIN]).unwrap();
    for at in [0, 12, cards_offset(&bytes) - 1, bytes.len() - 1] {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        assert!(load_match_file(&changed).is_err(), "byte {at}");
    }
    assert!(load_match_file(&bytes[..bytes.len() - 1]).is_err());
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(load_match_file(&longer).is_err());
    assert!(!is_match_file(&bytes[1..]));
}

#[test]
fn parts_out_of_order_are_refused() {
    let directory = Directory::new("order");
    let bytes = match_file(&directory.0, &[BOLT, MOUNTAIN]).unwrap();
    // Both shards start with a prefix byte and a section.
    let start = cards_offset(&bytes) + 4;
    let first = start + 1 + 4 + field(&bytes, start + 1);
    let second = first + 1 + 4 + field(&bytes, first + 1);
    let mut swapped = bytes[..start].to_vec();
    swapped.extend_from_slice(&bytes[first..second]);
    swapped.extend_from_slice(&bytes[start..first]);
    swapped.extend_from_slice(&bytes[second..]);
    assert_eq!(swapped.len(), bytes.len());
    assert_eq!(
        load_match_file(&swapped).map(|_| ()),
        Err(PartsError::InvalidIndex)
    );
}

#[test]
fn a_match_file_of_an_unknown_card_is_refused() {
    let directory = Directory::new("unknown-file");
    assert_eq!(
        match_file(&directory.0, &[BOLT, NOT_RELEASED]),
        Err(PartsError::UnknownCard(NOT_RELEASED.to_owned()))
    );
}
