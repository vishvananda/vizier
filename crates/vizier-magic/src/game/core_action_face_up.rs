use super::core_action_plan::CoreActionSink;
use super::{EngineFault, MagicEngine};
use crate::state::TargetRef;

pub(super) fn plan(
    engine: &MagicEngine,
    action: &super::evaluator::CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let super::evaluator::CoreActionEffect::TurnSourceFaceUp {
        target,
        plus_one_counter,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    if forbidden_face_up(engine, *object) {
        sink.mutations.extend(super::knowledge::objects_mutations(
            engine,
            &crate::state::RulesSource::Rule(super::cloak::CLOAK_FACE_DOWN),
            &engine.participating_players(),
            &[*object],
        )?);
        return Ok(());
    }
    if let Some(mutation) = super::face_down_cast::turn_face_up_mutation(engine, *object) {
        sink.mutations.push(mutation);
        if *plus_one_counter {
            add_counter(engine, *object, sink.mutations)?;
        }
    }
    Ok(())
}

/// Counter placement belongs to the same transaction as revealing the object.
pub(super) fn add_counter(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    mutations: &mut Vec<crate::state::MagicEventKind>,
) -> Result<(), EngineFault> {
    super::source_counter::change_target(
        engine,
        &TargetRef::Object(object),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        1,
        mutations,
    )
}

// Rule 708.4: an instant or sorcery is revealed and stays face down.
fn forbidden_face_up(engine: &MagicEngine, object: vizier_core::ObjectId) -> bool {
    engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .and_then(crate::state::CardLikeRepresentation::card_definition)
        .and_then(|definition| engine.pack.default_face(definition))
        .is_some_and(|face| {
            ["Instant", "Sorcery"].iter().any(|word| {
                engine
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for(word)
                    .is_some_and(|kind| face.type_line.card_types.contains(&kind))
            })
        })
}
