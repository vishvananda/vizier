use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ObjectId, PlayerId};
use vizier_content_magic::PermanentType;

pub(super) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<ObjectId> {
    candidate(engine, player, subject).into_iter().collect()
}

pub(super) fn matches(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    object: ObjectId,
) -> bool {
    attached_object(engine, subject) == Some(object)
        && crate::game::evaluator::RuntimeQueries::object_has_permanent_type(
            &engine.rules_query(),
            &crate::state::ObjectReference::Live(object),
            PermanentType::Creature,
        )
        .unwrap_or(false)
        && engine.sacrifice_cost_object_matches(
            player,
            subject,
            &vizier_content_magic::TargetPredicate::Any,
            object,
        )
}

fn candidate(engine: &MagicEngine, player: PlayerId, subject: InFlightSubject) -> Option<ObjectId> {
    let object = attached_object(engine, subject)?;
    matches(engine, player, subject, object).then_some(object)
}

fn attached_object(engine: &MagicEngine, subject: InFlightSubject) -> Option<ObjectId> {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    engine.rules_query().attached_object(activation.source)
}
