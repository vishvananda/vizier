use super::*;
use crate::game::test_support::{FOREST, engine_with_decks};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
pub(super) fn repeated_elections_count_and_fence_each_payment_and_refuse_overflow() {
    let engine = engine_with_decks(MatchId([71; 16]), &[FOREST; 40], &[FOREST; 40]);
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let mut pending = InFlightAction::new(
        &engine.state,
        meta,
        PlayerId(1),
        InFlightSubject::TurnBoundary,
        InFlightStage::Payment(StackChoices::default()),
    )
    .unwrap();
    for count in 1..=3 {
        let before = pending.resume_hash;
        let revision = pending.decision_revision;
        pending.record_kicker(true).unwrap();
        assert!(
            matches!(&pending.stage, InFlightStage::Payment(choices) if choices.times_kicked == count)
        );
        assert_eq!(pending.decision_revision.0, revision.0 + 1);
        assert_ne!(pending.resume_hash, before);
        assert!(pending.validate_fence_in(&engine).is_ok());
    }
    assert!(pending.record_kicker(false).is_err());
    let InFlightStage::Payment(choices) = &mut pending.stage else {
        unreachable!()
    };
    choices.times_kicked = u32::MAX;
    assert!(pending.record_kicker(true).is_err());
}
