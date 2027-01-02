//! Shared resumption for resolution object choices. The rule family
//! recomputes its current choice; this owner checks authority and the fence,
//! installs the answer, and resumes the verified resolving object once.

use vizier_core::{ObjectId, PlayerId};

use super::{InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use crate::game::command::{faulted, rejected};
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};

pub(in crate::game) fn resume_spell_object_group(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
    current_choice: fn(&MagicEngine, ObjectId) -> Option<(PlayerId, ObjectGroupChoiceSpec)>,
) -> MagicOutcome {
    resume_object_group(engine, meta, command, current_choice, false)
}

pub(in crate::game) fn resume_resolution_object_group(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
    current_choice: fn(&MagicEngine, ObjectId) -> Option<(PlayerId, ObjectGroupChoiceSpec)>,
) -> MagicOutcome {
    resume_object_group(engine, meta, command, current_choice, true)
}

fn resume_object_group(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
    current_choice: fn(&MagicEngine, ObjectId) -> Option<(PlayerId, ObjectGroupChoiceSpec)>,
    allow_ability: bool,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let stack_object = match in_flight.subject {
        InFlightSubject::ResolutionSpell(object) => object,
        InFlightSubject::ResolutionAbility(object) if allow_ability => object,
        _ => return rejected(CommandRejection::IllegalObjectDecision),
    };
    let Some((player, expected)) = current_choice(engine, stack_object) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !matches_choice(&in_flight.stage, &expected)
        || !in_flight.matches_resume_meta(meta)
        || player != meta.player
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let origin_meta = stored.meta;
    let mut cursor = in_flight.clone();
    match cursor.try_select_object_group(objects.clone()) {
        Ok(true) => {}
        Ok(false) => return rejected(CommandRejection::IllegalObjectDecision),
        Err(error) => return faulted(error),
    }
    let previous = engine
        .in_flight
        .replace(cursor)
        .expect("validated object-group choice");
    // A departure can renew the decision under the concession's command ID.
    // The answer still belongs to the object that was already resolving.
    let outcome =
        crate::game::resolution_evaluation::commander::resume(engine, origin_meta, stack_object)
            .unwrap_or_else(|| engine.resolve_top(origin_meta, stack_object));
    if outcome.refused() {
        engine.in_flight = Some(previous);
        return outcome;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn matches_choice(stage: &InFlightStage, expected: &ObjectGroupChoiceSpec) -> bool {
    matches!(
        stage,
        InFlightStage::ObjectGroupChoice {
            source, kind, minimum, maximum, ordered, candidates,
        } if *source == expected.source
            && *kind == expected.kind
            && *minimum == expected.minimum
            && *maximum == expected.maximum
            && *ordered == expected.ordered
            && if *ordered {
                *candidates == expected.candidates
            } else {
                crate::game::object_choice::same_candidate_set(candidates, &expected.candidates)
            }
    )
}
