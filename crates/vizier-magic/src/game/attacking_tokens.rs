//! One creation batch and one delayed sacrifice, retaining only its created identities.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::evaluator::{CoreActionEffect, ProgramCapture, ProgramCaptureValue, ProgramEffect};
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, ObjectReference};

pub(super) fn plan(
    engine: &MagicEngine,
    context: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let attacking = matches!(
        action,
        CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
    );
    let (CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice {
        definition,
        controller,
        count,
        ability,
        boundary,
    }
    | CoreActionEffect::CreationBatchWithDelayedEffect {
        definition,
        controller,
        count,
        ability,
        boundary,
    }) = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if *count == 0 {
        return Ok(());
    }
    let creation = ProgramEffect::CreateToken {
        definition: *definition,
        creation_colors: None,
        controller: *controller,
        count: *count,
        tapped: attacking,
        attacking,
    };
    let events =
        super::token_creation::plan_effect(engine, &context.source, &creation, sink.mutations)?;
    let effect_id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let events = vizier_engine::creation_batch::with_followup(
        &mut Followup {
            engine,
            context,
            effect_id,
            controller: *controller,
            ability: *ability,
            boundary: *boundary,
        },
        events,
    )?;
    sink.mutations.extend(events);
    Ok(())
}

struct Followup<'a, 'b> {
    engine: &'a MagicEngine,
    context: &'a CoreActionSource<'b>,
    effect_id: crate::state::EffectId,
    controller: vizier_core::PlayerId,
    ability: vizier_content_magic::AbilityDefId,
    boundary: vizier_rules::ScheduleBoundaryKind,
}
impl vizier_engine::creation_batch::CreationFollowupHooks for Followup<'_, '_> {
    type Identity = vizier_core::ObjectId;
    type Event = MagicEventKind;
    type Error = EngineFault;
    fn created_identity(&self, event: &MagicEventKind) -> Option<Self::Identity> {
        match event {
            MagicEventKind::ObjectCreated { object, .. } => Some(object.id),
            _ => None,
        }
    }
    fn followup(&mut self, identities: Vec<Self::Identity>) -> Result<MagicEventKind, EngineFault> {
        let captures = identities
            .into_iter()
            .enumerate()
            .map(|(index, object)| {
                Ok(ProgramCapture {
                    tag: u16::try_from(index).map_err(|_| EngineFault::Arena)?,
                    value: ProgramCaptureValue::Object(ObjectReference::Live(object)),
                })
            })
            .collect::<Result<Vec<_>, EngineFault>>()?;
        super::schedule::program_event(
            self.engine.rules_query(),
            self.effect_id,
            super::schedule::ScheduledProgramContext {
                source: self.context.source.clone(),
                controller: self.controller,
                provenance_program: self.context.program,
            },
            self.ability,
            self.boundary,
            &captures,
        )
    }
}
