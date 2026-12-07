use super::test_support::{self, Driver};
use super::{MagicEngine, MagicOutcome};
use crate::state::RulesSource;
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn grant(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) {
    let events = super::monarch::acquire(engine.rules_query(), player).unwrap();
    let starter = engine.priority_starter();
    let result = engine.commit_with_state_based(
        driver.meta(engine, starter),
        RulesSource::Rule(super::monarch::RULE),
        events,
        starter,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
}

pub(crate) fn unique_monarch_is_persistent_and_transfers_without_disturbing_player_state() {
    super::aura_packet_tests::flagbearer_target_refusal_survives_checkpoint_and_accepts_a_flagbearer();
    super::aura_packet_tests::flagbearer_in_a_graveyard_does_not_constrain_a_graveyard_target();
    super::aura_packet_tests::monarch_transfer_back_to_base_controller_records_actual_control_time(
    );
    let (mut engine, _, mut driver, _, _) =
        test_support::setup_battlefield(MatchId([72; 16]), test_support::CARDS, &[], &[]);
    driver.enter_main(&mut engine);
    assert_eq!(super::monarch::holder(engine.rules_query()), None);
    grant(&mut engine, &mut driver, A);
    assert_eq!(super::monarch::holder(engine.rules_query()), Some(A));
    assert!(
        super::monarch::acquire(engine.rules_query(), A)
            .unwrap()
            .is_empty()
    );
    grant(&mut engine, &mut driver, B);
    assert_eq!(super::monarch::holder(engine.rules_query()), Some(B));
    assert!(engine.player(A).unwrap().designations.is_empty());
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(restored.state, engine.state);
    for viewer in [A, B] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert!(
            graph
                .players
                .iter()
                .find(|player| player.id == B)
                .unwrap()
                .designations
                .iter()
                .any(|record| record.kind == crate::state::MONARCH_DESIGNATION)
        );
    }
}
