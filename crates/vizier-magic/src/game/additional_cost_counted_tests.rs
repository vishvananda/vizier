//! A counted cost bounds X by one pass over the zone that holds its objects.
//! Permanents that the cost cannot take do not change the bounds, and the work
//! grows with their number, not with its square (rules 601.2b and 602.2b).
//! This state is too large for a compliance case.
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

use super::test_support::{crowded_engine, object_in};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000c01","name":"Generic Altar","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Sacrifice X creatures: You gain X life.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000c02","name":"Generic Warrior","layout":"normal","mana_cost":"{G}{G}","type_line":"Creature — Elf Warrior","oracle_text":"","keywords":[],"power":"2","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000c04","name":"Generic Herald","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Reveal X white cards from your hand: You gain X life.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000c05","name":"Generic Soldier","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000c03","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
);
const ALTAR: &str = "00000000-0000-4000-8000-000000000c01";
const WARRIOR: &str = "00000000-0000-4000-8000-000000000c02";
const FOREST: &str = "00000000-0000-4000-8000-000000000c03";
const HERALD: &str = "00000000-0000-4000-8000-000000000c04";
const SOLDIER: &str = "00000000-0000-4000-8000-000000000c05";

/// The bounds of X and the lookups of one activation of `host` beside `lands`
/// Forests, with two payment cards in the zone that the cost reads.
fn activation(host: &str, paid: (&str, ZoneKind), lands: usize) -> (i64, i64, usize) {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let id = |oracle| pack.id_for_oracle(oracle).expect("card");
    let groups = [
        (id(host), ZoneKind::Battlefield, 1),
        (id(paid.0), paid.1, 2),
        (id(FOREST), ZoneKind::Battlefield, lands),
    ];
    let mut engine = crowded_engine(MatchId(*b"counted-cost-sc1"), pack, &groups);
    let source = object_in(&engine, None, ZoneKind::Battlefield, host);
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    crate::state::profile::begin_transition_counts();
    let outcome = engine.submit(
        meta,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let counts = crate::state::profile::finish_transition_counts();
    let MagicOutcome::SuspendedVariables(decision) = outcome else {
        panic!("{outcome:?}");
    };
    let [variable] = decision.variables.as_slice() else {
        panic!("{decision:?}");
    };
    (
        variable.minimum.get(),
        variable.maximum.get(),
        counts.memo_lookup_calls,
    )
}

#[test]
fn a_thousand_other_permanents_neither_change_the_bounds_nor_square_the_work() {
    for (host, paid) in [
        (ALTAR, (WARRIOR, ZoneKind::Battlefield)),
        (HERALD, (SOLDIER, ZoneKind::Hand)),
    ] {
        let (small_minimum, small_maximum, small) = activation(host, paid, 100);
        let (large_minimum, large_maximum, large) = activation(host, paid, 1_000);
        assert_eq!((small_minimum, small_maximum), (0, 2), "{host}");
        assert_eq!((large_minimum, large_maximum), (0, 2), "{host}");
        // Ten times the permanents. Quadratic work would be a hundred times.
        assert!(large <= 20 * small.max(1), "{host}: {small} -> {large}");
    }
}

#[test]
fn a_number_that_makes_a_cost_cheaper_is_bounded_with_few_payment_checks() {
    let calls = std::cell::Cell::new(0);
    let payable = |value: i64| {
        calls.set(calls.get() + 1);
        value >= 600
    };
    let bounds = crate::game::additional_cost::counted::payable_bounds;
    assert_eq!(bounds(0, 1_000, payable), Some((600, 1_000)));
    assert!(calls.get() <= 12, "{}", calls.get());
    calls.set(0);
    assert_eq!(bounds(0, 500, payable), None);
    assert!(calls.get() <= 12, "{}", calls.get());
}
