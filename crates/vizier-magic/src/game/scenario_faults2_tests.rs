//! Faults that the scenario writers found on printed cards.

use vizier_core::{MatchId, PlayerId};

use crate::game::test_support::{Driver, node_fixture_pack};
use crate::game::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target};
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup};

const MAGMA_MINE: &str = r#"{"oracle_id":"8a2726a4-29b7-4836-bd0a-9c0d914ed915","name":"Magma Mine","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{4}: Put a pressure counter on this artifact.\n{T}, Sacrifice this artifact: It deals damage equal to the number of pressure counters on it to any target."}"#;

/// Rules 602.2 and 608.2h. The ability reads the counters of the source that
/// its own cost sacrificed.
#[test]
fn a_sacrificed_source_with_no_counters_deals_its_damage() {
    let pack = node_fixture_pack(MAGMA_MINE);
    let definition = pack.id_for_name("Magma Mine").unwrap();
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: player,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    crate::fault_capture::arm();
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        let notes = crate::fault_capture::notes();
        panic!("target decision: {outcome:?} {notes:?}");
    };
    let command = decision
        .choose_single(Target::Player(PlayerId(2)))
        .expect("legal target");
    let outcome = driver.submit(&mut engine, player, command, String::new());
    let notes = crate::fault_capture::notes();
    crate::fault_capture::disarm();
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "{outcome:?} {notes:?}"
    );
}
