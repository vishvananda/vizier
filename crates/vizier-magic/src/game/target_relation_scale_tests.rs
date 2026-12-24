//! A total that the targets of one group share (rules 601.2c and 608.2b) is
//! read once for each candidate. The work of the offer grows with the number
//! of candidates, not with its square.
use super::node_spell_sequence_tests::{PLAYER, SPELL};
use super::test_support::{
    BEARS, CARDS, Driver, engine_with_cardpack_and_opening, move_batch_to_zone, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target, TargetSelection};
use vizier_core::{MatchId, ObjectId};

const TEXT: &str = "Return any number of target creature cards with total mana value 4 or less from your graveyard to the battlefield.";

/// A game with `bears` creature cards of mana value 2 in the graveyard.
fn board(bears: usize) -> (MagicEngine, Driver, Vec<ObjectId>) {
    let spell = serde_json::json!({
        "oracle_id": SPELL,
        "name": "Total Probe",
        "layout": "normal",
        "mana_cost": "{0}",
        "type_line": "Sorcery",
        "oracle_text": TEXT,
        "keywords": [],
    })
    .to_string();
    let card = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let pack = super::test_support::node_fixture_pack(&format!("{spell}\n{card}"));
    let deck: Vec<&str> = std::iter::repeat_n(SPELL, 40)
        .chain(std::iter::repeat_n(BEARS, bears))
        .collect();
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"target-total-sca"),
        pack,
        &deck,
        &[SPELL; 40],
        1,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let (cards, spells): (Vec<ObjectId>, Vec<ObjectId>) = [ZoneKind::Hand, ZoneKind::Library]
        .into_iter()
        .flat_map(|zone| {
            engine
                .objects_in(engine.location(zone, Some(PLAYER)))
                .to_vec()
        })
        .partition(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(BEARS));
    for (objects, zone, command) in [
        (&cards[..], ZoneKind::Graveyard, 1_000_000),
        (&spells[..1], ZoneKind::Hand, 1_000_001),
    ] {
        move_batch_to_zone(
            &mut engine,
            objects,
            zone,
            Some(PLAYER),
            ObjectRole::ZoneCard,
            command,
        );
    }
    let creatures = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PLAYER)))
        .to_vec();
    assert_eq!(creatures.len(), bears);
    (engine, driver, creatures)
}

/// The characteristic lookups of one offer and of one accepted answer.
fn offer_lookups(bears: usize) -> usize {
    let (mut engine, mut driver, creatures) = board(bears);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    crate::state::profile::begin_transition_counts();
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object },
        "cast".to_owned(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let group = &decision.groups[0];
    assert_eq!(group.legal_targets.len(), bears);
    let answer = |count: usize| MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: creatures[..count]
                .iter()
                .copied()
                .map(Target::Object)
                .collect(),
            divisions: Vec::new(),
        }],
    };
    // Three creatures have a total mana value of 6.
    let refused = driver.submit(&mut engine, PLAYER, answer(3), "three".to_owned());
    assert!(
        matches!(refused, MagicOutcome::Rejected(_)),
        "three creatures: {refused:?}"
    );
    driver.commit(&mut engine, PLAYER, answer(2));
    let counts = crate::state::profile::finish_transition_counts();
    driver.resolve(&mut engine);
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .len();
    assert_eq!(returned, 2);
    counts.memo_lookup_calls
}

#[test]
fn a_thousand_cards_keep_a_total_over_targets_linear() {
    let small = offer_lookups(100);
    let large = offer_lookups(1_000);
    // Ten times the cards. Quadratic work would be a hundred times.
    assert!(large <= 20 * small.max(1), "{small} -> {large}");
}
