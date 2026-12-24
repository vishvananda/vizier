use vizier_core::{ObjectId, PlayerId};

use super::super::query::RulesQuery;
use super::{
    ContinuousEffectContext, EffectId, EngineFault, MagicEventKind, ObjectReference,
    ProgramCapture, RulesSource, TypedValue, captured_int, locked_affected_set,
};
use crate::state::{ContinuousEffect, ContinuousLayer, EffectKind, EffectState, LayerPart};

#[derive(Clone, Copy)]
pub(super) struct TargetSupertypeLayer {
    pub(super) target: ObjectId,
    pub(super) supertype: vizier_content_magic::Supertype,
    pub(super) remove: bool,
}

pub(super) fn captured_supertype_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    captures: &[ProgramCapture],
    target: Option<ObjectId>,
    supertype_capture: u16,
    remove: bool,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    let supertype = vizier_content_magic::Supertype::from_runtime_tag(captured_int(
        captures,
        supertype_capture,
    )?)
    .ok_or(EngineFault::Characteristics)?;
    Ok(Some(engine.target_supertype_layer_effect(
        effect_id,
        context.source_object,
        context.controller,
        context.provenance_program,
        TargetSupertypeLayer {
            target: target.ok_or(EngineFault::Characteristics)?,
            supertype,
            remove,
        },
    )))
}

impl RulesQuery<'_> {
    pub(super) fn target_supertype_layer_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        layer: TargetSupertypeLayer,
    ) -> MagicEventKind {
        let TargetSupertypeLayer {
            target,
            supertype,
            remove,
        } = layer;
        let operation = if remove {
            super::super::command::REMOVE_SUPERTYPE_EFFECT
        } else {
            super::super::command::GRANT_SUPERTYPE_EFFECT
        };
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(source_object.clone()),
            controller: Some(controller),
            created_at: self.next_timestamp(),
            duration: crate::state::Duration::Permanent,
            program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Type,
                    operation,
                    capture_range: 0..2,
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::Integer(supertype.runtime_tag().into()),
            ],
        }))
    }
}
