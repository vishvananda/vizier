use super::*;
use crate::game::test_support::{FOREST, engine_with_decks};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(crate) fn assert_kicker_election_updates_the_pending_decision_and_fence() {
    super::multikicker_tests::repeated_elections_count_and_fence_each_payment_and_refuse_overflow();
    super::teamwork::tests::teamwork_election_commits_to_the_pending_fence_once();
    super::bargain::tests::bargain_election_commits_to_the_pending_fence_once();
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
    .expect("payment cursor");
    let revision = pending.decision_revision;
    let hash = pending.resume_hash;

    pending.record_kicker(false).expect("elect kicker");
    assert!(matches!(&pending.stage, InFlightStage::Payment(choices) if choices.times_kicked > 0));
    assert_eq!(pending.decision_revision.0, revision.0 + 1);
    assert_ne!(pending.resume_hash, hash);
    assert!(pending.validate_fence_in(&engine).is_ok());
    assert!(pending.record_kicker(false).is_err());
}
