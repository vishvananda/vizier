use super::super::EngineFault;
use super::super::evaluator::{ProgramCapture, ProgramCaptureValue};
use super::super::query::RulesQuery;
use super::{ContinuousEffectContext, ContinuousEffectRequest, push_continuous_effect};
use crate::state::{EffectId, MagicEventKind, ObjectReference, StackAbilityState, TargetRef};

pub(super) struct Request {
    pub(super) definition: vizier_content_magic::AbilityDefId,
    pub(super) resolution: Option<vizier_content_magic::ProgramId>,
    pub(super) duration: vizier_rules::DurationKind,
    pub(super) captures: Vec<ProgramCapture>,
}

pub(super) fn push(
    engine: RulesQuery<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    source: &ObjectReference,
    ability: &StackAbilityState,
    request: Request,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(attached_object) =
        super::super::query::attached_object_for_reference(engine, &ability.source)
    else {
        return Ok(());
    };
    let mut captures = request.captures;
    captures.push(ProgramCapture {
        tag: 0,
        value: ProgramCaptureValue::Target(TargetRef::Object(attached_object)),
    });
    push_continuous_effect(
        engine,
        effect_ids,
        ContinuousEffectContext::for_stack_ability(engine.pack.catalog(), source, ability),
        &ContinuousEffectRequest {
            resolution: request.resolution,
            ability: request.definition,
            duration: request.duration,
            captures: &captures,
        },
        mutations,
    )
}
