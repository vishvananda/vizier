//! What a bot may know about the decks, and what it may not.
//!
//! These are the composition plan's first gate: equivalent permitted
//! disclosure produces an identical context whatever the concealed cards
//! actually are, a context bound to other content rejects, and a fully
//! disclosed match behaves exactly as it did before the type existed.

use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::{Hash256, MatchId, PlayerId};

use super::{BotMatchContext, ContextError, DeckDisclosure};
use crate::{CardPack, MagicEngine, PinnedMatchDecks, PinnedMatchScenario, PinnedOpeningPermanent};

const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/unlimited-playtest.vzc"
));

fn pack() -> CardPack {
    CardPack::from_artifact(PACK).expect("pack")
}

fn deck(pack: &CardPack, names: &[(&str, usize)]) -> Vec<CardDefId> {
    let mut cards = Vec::new();
    for (name, count) in names {
        let id = pack.id_for_name(name).expect("card");
        cards.extend(std::iter::repeat_n(id, *count));
    }
    cards
}

/// The property the gate names. A seat the bot was not told about
/// contributes its size and nothing else, so two matches whose concealed
/// decks differ entirely produce one context.
#[test]
fn an_undisclosed_seat_reads_the_same_whatever_it_actually_holds() {
    let pack = pack();
    let mine = deck(&pack, &[("Plains", 24), ("Savannah Lions", 16)]);
    let context = |_hidden: Vec<CardDefId>| {
        BotMatchContext::new(
            &pack,
            BTreeMap::from([
                (PlayerId(1), DeckDisclosure::Exact(mine.clone())),
                (PlayerId(2), DeckDisclosure::Undisclosed { cards: 40 }),
            ]),
        )
        .expect("context")
    };
    // Two utterly different opponents, one permitted view of the match.
    let against_red = context(deck(&pack, &[("Mountain", 40)]));
    let against_green = context(deck(&pack, &[("Forest", 20), ("Craw Wurm", 20)]));
    assert_eq!(against_red.digest(), against_green.digest());
    assert_eq!(against_red, against_green);
    assert!(!against_red.fully_disclosed());
}

#[test]
fn starting_sideboards_follow_the_same_private_default() {
    let pack = pack();
    let forest = pack.id_for_name("Forest").expect("Forest");
    let mountain = pack.id_for_name("Mountain").expect("Mountain");
    let plains = pack.id_for_name("Plains").expect("Plains");
    let players = [PlayerId(1), PlayerId(2)];
    let topology = crate::state::TopologyDescriptor::standard_two_player(players, 20_i64.into());
    let game = |opponent_sideboard: Vec<CardDefId>| {
        MagicEngine::new_with_topology_and_outside_game(
            MatchId([82; 16]),
            [83; 32],
            pack.clone(),
            &topology,
            vec![
                (players[0], vec![plains; 5]),
                (players[1], vec![mountain; 5]),
            ],
            vec![
                (players[0], vec![forest; 2]),
                (players[1], opponent_sideboard),
            ],
            2,
        )
        .expect("match")
    };
    let red = game(vec![mountain; 2]);
    let green = game(vec![forest; 2]);
    let private_red = BotMatchContext::for_recipient(&red, players[0], false).expect("private");
    let private_green = BotMatchContext::for_recipient(&green, players[0], false).expect("private");
    assert_eq!(private_red, private_green);
    assert_eq!(private_red.digest(), private_green.digest());
    assert_eq!(
        private_red.sideboard_disclosure(players[0]),
        Some(&DeckDisclosure::Exact(vec![forest; 2]))
    );
    assert_eq!(
        private_red.sideboard_disclosure(players[1]),
        Some(&DeckDisclosure::Undisclosed { cards: 2 })
    );
    let public_red = BotMatchContext::for_recipient(&red, players[0], true).expect("public");
    let public_green = BotMatchContext::for_recipient(&green, players[0], true).expect("public");
    assert_ne!(public_red.digest(), public_green.digest());
    assert_eq!(
        public_red.declared_sideboards().expect("sideboards")[&players[1]],
        vec![mountain; 2]
    );
}

/// A decklist is a multiset. Two orderings of one deck are one disclosure,
/// so a shuffle cannot change what the bot is allowed to condition on.
#[test]
fn an_exact_list_is_read_as_a_multiset() {
    let pack = pack();
    let ordered = deck(&pack, &[("Plains", 3), ("Savannah Lions", 2)]);
    let mut shuffled = ordered.clone();
    shuffled.reverse();
    let build = |cards: Vec<CardDefId>| {
        BotMatchContext::new(
            &pack,
            BTreeMap::from([(PlayerId(1), DeckDisclosure::Exact(cards))]),
        )
        .expect("context")
    };
    assert_eq!(build(ordered.clone()).digest(), build(shuffled).digest());
    // A different multiset is a different disclosure.
    let mut fewer = ordered;
    fewer.pop();
    assert_ne!(
        build(fewer).digest(),
        build(deck(&pack, &[("Plains", 3), ("Savannah Lions", 2)])).digest()
    );
}

/// A dense card identity indexes one pack, so a context bound to other
/// content is refused rather than read as decks nobody registered.
#[test]
fn a_context_bound_to_other_content_is_refused() {
    let pack = pack();
    let context = BotMatchContext::new(
        &pack,
        BTreeMap::from([(
            PlayerId(1),
            DeckDisclosure::Exact(deck(&pack, &[("Plains", 4)])),
        )]),
    )
    .expect("context");
    assert_eq!(context.bound_to(&pack), Ok(()));
    let other = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .expect("other pack");
    assert!(matches!(
        context.bound_to(&other),
        Err(ContextError::Content { .. })
    ));
}

/// A card outside the pack is refused when the context is built, not when a
/// search later fails to find it.
#[test]
fn a_card_the_pack_does_not_define_is_refused() {
    let pack = pack();
    let missing = CardDefId::from_index(u32::MAX - 1);
    assert!(matches!(
        BotMatchContext::new(
            &pack,
            BTreeMap::from([(PlayerId(1), DeckDisclosure::Exact(vec![missing]))]),
        ),
        Err(ContextError::UnknownCard { .. })
    ));
}

/// The shape the search takes today comes back unchanged when every seat is
/// disclosed, and a seat without a list names itself instead of vanishing.
#[test]
fn declared_lists_round_trip_and_an_undisclosed_seat_names_itself() {
    let pack = pack();
    let mine = deck(&pack, &[("Forest", 20)]);
    let theirs = deck(&pack, &[("Mountain", 20)]);
    let full = BotMatchContext::new(
        &pack,
        BTreeMap::from([
            (PlayerId(1), DeckDisclosure::Exact(mine.clone())),
            (PlayerId(2), DeckDisclosure::Exact(theirs.clone())),
        ]),
    )
    .expect("context");
    assert!(full.fully_disclosed());
    assert_eq!(
        full.declared().expect("lists"),
        BTreeMap::from([(PlayerId(1), mine.clone()), (PlayerId(2), theirs)])
    );
    let partial = BotMatchContext::new(
        &pack,
        BTreeMap::from([
            (PlayerId(1), DeckDisclosure::Exact(mine)),
            (PlayerId(2), DeckDisclosure::Undisclosed { cards: 20 }),
        ]),
    )
    .expect("context");
    assert_eq!(
        partial.declared(),
        Err(ContextError::Undisclosed {
            player: PlayerId(2)
        })
    );
    assert_eq!(
        partial.disclosure(PlayerId(2)).map(DeckDisclosure::size),
        Some(20)
    );
}

#[test]
fn recipient_context_uses_starting_cards_and_private_policy() {
    let pack = pack();
    let mine = deck(&pack, &[("Plains", 3), ("Savannah Lions", 2)]);
    let make = |opponent: Vec<CardDefId>| {
        MagicEngine::new_with_opening_hands(
            MatchId([41; 16]),
            [41; 32],
            pack.clone(),
            [(PlayerId(1), mine.clone()), (PlayerId(2), opponent)],
            2,
        )
        .expect("game")
    };
    let red = make(deck(&pack, &[("Mountain", 5)]));
    let green = make(deck(&pack, &[("Forest", 5)]));
    let private_red = BotMatchContext::for_recipient(&red, PlayerId(1), false).expect("private");
    let private_green =
        BotMatchContext::for_recipient(&green, PlayerId(1), false).expect("private");
    assert_eq!(private_red, private_green);
    let mut expected_mine = mine.clone();
    expected_mine.sort_unstable();
    let mut reordered_mine = mine.clone();
    reordered_mine.reverse();
    let reordered = MagicEngine::new_with_opening_hands(
        MatchId([41; 16]),
        [41; 32],
        pack.clone(),
        [
            (PlayerId(1), reordered_mine),
            (PlayerId(2), deck(&pack, &[("Mountain", 5)])),
        ],
        2,
    )
    .expect("reordered game");
    assert_eq!(
        BotMatchContext::for_recipient(&reordered, PlayerId(1), false).expect("reordered context"),
        private_red
    );
    assert_ne!(
        private_red.digest(),
        private_red
            .clone()
            .with_format_policy_hash(Hash256([77; 32]))
            .digest()
    );
    assert_eq!(
        private_red.disclosure(PlayerId(1)),
        Some(&DeckDisclosure::Exact(expected_mine))
    );
    assert_eq!(
        private_red.disclosure(PlayerId(2)),
        Some(&DeckDisclosure::Undisclosed { cards: 5 })
    );
    let public_red = BotMatchContext::for_recipient(&red, PlayerId(1), true).expect("public");
    let public_green = BotMatchContext::for_recipient(&green, PlayerId(1), true).expect("public");
    assert_ne!(public_red, public_green);
    assert!(public_red.fully_disclosed());
    assert_eq!(
        public_red.disclosure(PlayerId(2)),
        Some(&DeckDisclosure::Exact(deck(&pack, &[("Mountain", 5)])))
    );
}

#[test]
fn scenario_permanents_do_not_extend_starting_deck_context() {
    let pack = pack();
    let forest = pack.id_for_name("Forest").expect("forest");
    let mountain = pack.id_for_name("Mountain").expect("mountain");
    let lion = pack.id_for_name("Savannah Lions").expect("lion");
    let players = [PlayerId(1), PlayerId(2)];
    let engine = MagicEngine::new_shuffled_pinned_scenario(
        MatchId([92; 16]),
        [93; 32],
        pack,
        PinnedMatchDecks {
            main: [
                (players[0], vec![forest; 5]),
                (players[1], vec![mountain; 5]),
            ],
            sideboards: [(players[0], vec![]), (players[1], vec![])],
        },
        &PinnedMatchScenario {
            opening_ante: None,
            opening_hand: 2,
            starting_life: [20; 2],
            ante: false,
            opening_permanents: vec![
                PinnedOpeningPermanent {
                    player: players[0],
                    definition: forest,
                },
                PinnedOpeningPermanent {
                    player: players[1],
                    definition: lion,
                },
            ],
        },
        Hash256([94; 32]),
    )
    .expect("scenario");
    let private = BotMatchContext::for_recipient(&engine, players[0], false).expect("private");
    assert_eq!(
        private.disclosure(players[0]),
        Some(&DeckDisclosure::Exact(vec![forest; 5]))
    );
    assert_eq!(
        private.disclosure(players[1]),
        Some(&DeckDisclosure::Undisclosed { cards: 5 })
    );
}
