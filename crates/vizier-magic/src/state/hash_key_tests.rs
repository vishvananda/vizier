use vizier_core::{DeterministicRng, MatchId, PlayerId};

use super::*;

#[test]
fn rules_key_ignores_cursors_and_keeps_the_canonical_hash() {
    let match_id = MatchId([31; 16]);
    let rng = DeterministicRng::new(match_id, [47; 32], 0).snapshot();
    let state = MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng)
        .expect("known-answer state");
    let canonical = state.canonical_hash();
    let key = state.rules_key();
    let mut advanced = state.clone();
    advanced.revision.0 += 5;
    advanced.next_event.0 += 5;
    advanced.next_transaction.0 += 5;
    advanced.event_chain_hash = Hash256([9; 32]);
    assert_ne!(advanced.canonical_hash(), canonical);
    assert_eq!(advanced.rules_key(), key);
    assert_ne!(key, canonical);
}

/// The key of every bench board, written down in
/// `fixtures/bench/board-keys.txt`.
///
/// A transposition key has no visible behavior of its own: get it wrong
/// and nothing fails, the search merely answers one position with
/// another's value. So a change meant to make it *faster* needs a gate
/// that says it computed the same thing, and this is it. The recorded
/// keys are not a specification of what the key should be -- if the key
/// is ever meant to change, rewrite them in the same commit and say why.
///
/// Rewritten three times, each for a rules vocabulary change reaching
/// main: `0c22c42d7` added the LEG blocker and entry restrictions,
/// `43d3fbe8f` reworked contribution kinds for snow and player
/// sequences, and the rules history made what happened in a turn state
/// the key covers. The key hashes what the rules can read, so extending
/// that vocabulary moves every board. That is the gate working rather than
/// failing: a rules change should move the key and a performance change
/// should not, and the numbers exist to keep the two apart.
/// The unified base also records Mask payments, ordered floating mana
/// and the rules-history vocabulary. Their empty encodings are part of
/// the traversal too; the 1 October refresh records those intended
/// changes using the same supported pack as captured main.
///
/// The boards are built from the supported card fixture, so every
/// verified card batch renumbers the definitions and moves every key
/// too, and the integrator rewrote the record by hand in each batch.
/// `scripts/bench_board_keys.py` now rewrites it during publication
/// preparation, and only when this same code computes the target's
/// recorded keys for the target's pack: then the pack alone moved them.
/// A key that moves for the target's pack as well is this gate firing,
/// and stays a failure for a person to explain.
#[test]
fn the_bench_boards_keys_are_what_they_were() {
    let pack = crate::bench_boards::pack();
    let mut lines = Vec::new();
    for name in crate::bench_boards::NAMES {
        let engine = crate::bench_boards::engine(&pack, name);
        lines.push(format!("{name} {}", hex(engine.state.rules_key())));
    }
    // Profile 40 adds persistent speed and inherent trigger origin facts.
    // Keep the previous profile's publication fixture frozen; these
    // measured vectors belong to the new semantics, not a faster key.
    // The current profile reads only `fixtures/bench/board-keys.txt`, the
    // record publication preparation rewrites; a second record selected
    // by pack contents would go stale with every later card batch.
    let expected = match super::super::MTG_STATE_HASH_PROFILE {
        39
        | 42
        | 43
        | 44
        | 45
        | 46
        | 47
        | 48
        | 49
        | 50
        | 51
        | 52
        | 53
        | 54
        | 55
        | 56
        | 57
        | 58
        | 59
        | 60
        | 61
        | 62
        | 63
        | 64
        | 65
        | 66
        | 67
        | 68
        | 69
        | 70
        | 71
        | 72
        | 73
        | 74
        | 75
        | 76
        | 77
        | 78
        | 79
        | 80
        | 81
        | 82
        | 83
        | 84
        | 85
        | 86
        | 87
        | 88
        | 89
        | 90
        | 91
        | 92
        | 93
        | 94
        | 95
        | 96
        | 97
        | 98
        | 99
        | 100
        | 101
        | 102
        | 103
        | 104
        | 105
        | 106
        | 107
        | 108..=110
        | 112..=130 => BENCH_BOARD_KEYS,

        111 => include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hash-vectors/bench-board-keys-profile-111.txt"
        )),

        40 => super::super::speed_hash_tests::BENCH_BOARD_KEYS_PROFILE_40,
        41 => include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hash-vectors/bench-board-keys-profile-41.txt"
        )),
        profile => panic!("record vectors for new state hash profile {profile}"),
    };
    assert_eq!(lines.join("\n"), expected.trim());
}

fn hex(hash: Hash256) -> String {
    use std::fmt::Write as _;
    hash.0.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

const BENCH_BOARD_KEYS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/bench/board-keys.txt"
));
