//! The most mana that a board can produce bounds X. One announcement reads it
//! once, and the work grows with the number of lands, also beside an ability
//! that triggers for each land (rules 601.2b, 602.2b and 605.4a).
//! This state is too large for a compliance case.
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CardPack, CommandOrigin, ExecutionMode, MagicCommand, MagicCommandMeta,
    MagicOutcome,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

use super::test_support::{crowded_engine, object_in};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000d01","name":"Generic Fount","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{X}: You gain X life.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000d02","name":"Generic Flare","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Whenever a player taps a land for mana, that player adds one mana of any type that land produced.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000d03","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
);
const FOUNT: &str = "00000000-0000-4000-8000-000000000d01";
const FLARE: &str = "00000000-0000-4000-8000-000000000d02";
const FOREST: &str = "00000000-0000-4000-8000-000000000d03";

/// The maximum of X, the reads of the mana maximum and the lookups of one
/// activation beside `lands` Forests and `flares` copies of the trigger.
fn activation(lands: usize, flares: usize) -> (i64, usize, usize) {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let id = |oracle| pack.id_for_oracle(oracle).expect("card");
    let mut groups = vec![
        (id(FOUNT), ZoneKind::Battlefield, 1),
        (id(FOREST), ZoneKind::Battlefield, lands),
    ];
    if flares > 0 {
        groups.push((id(FLARE), ZoneKind::Battlefield, flares));
    }
    let mut engine = crowded_engine(MatchId(*b"mana-maximum-sc1"), pack, &groups);
    // A checked engine derives each remembered answer again.
    engine.set_execution_mode(ExecutionMode::Search);
    let source = object_in(&engine, None, ZoneKind::Battlefield, FOUNT);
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
        variable.maximum.get(),
        counts.available_mana_maximums,
        counts.memo_lookup_calls,
    )
}

#[test]
fn a_thousand_lands_are_counted_once_and_in_linear_work() {
    for (flares, per_land) in [(0, 1), (1, 2)] {
        let (small_maximum, small_reads, small) = activation(100, flares);
        let (large_maximum, large_reads, large) = activation(1_000, flares);
        assert_eq!(
            (small_maximum, large_maximum),
            (100 * per_land, 1_000 * per_land)
        );
        assert_eq!((small_reads, large_reads), (1, 1), "{flares}");
        // Ten times the lands. Quadratic work would be a hundred times.
        assert!(large <= 20 * small.max(1), "{flares}: {small} -> {large}");
    }
}
