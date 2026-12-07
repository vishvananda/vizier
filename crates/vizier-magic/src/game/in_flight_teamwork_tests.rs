use super::super::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::test_support::{FOREST, engine_with_decks};
use crate::game::{CommandOrigin, MagicCommandMeta};
use crate::state::StackChoices;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(crate) fn teamwork_election_commits_to_the_pending_fence_once() {
    let engine = engine_with_decks(MatchId([166; 16]), &[FOREST; 40], &[FOREST; 40]);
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
    pending.record_teamwork().expect("elect");
    assert!(
        matches!(&pending.stage, InFlightStage::Payment(choices) if choices.teamwork_paid.is_paid() && choices.times_kicked == 0)
    );
    assert_eq!(pending.decision_revision.0, revision.0 + 1);
    assert_ne!(pending.resume_hash, hash);
    assert!(pending.validate_fence_in(&engine).is_ok());
    assert!(pending.record_teamwork().is_err());
    if let InFlightStage::Payment(choices) = &mut pending.stage {
        choices.teamwork_paid = crate::state::TeamworkPayment::Declined;
    }
    let revision = pending.decision_revision;
    assert!(pending.record_teamwork().is_err());
    assert_eq!(pending.decision_revision, revision);
}
