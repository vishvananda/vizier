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
    if let CoreActionEffect::CreateCopiesForEachOpponent {
        copied,
        definition,
        ability,
        boundary,
    } = action
    {
        return copies_for_each_opponent(
            engine,
            context,
            (copied, *definition),
            (*ability, *boundary),
            sink,
        );
    }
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
        creation_x: None,
        creation_toughness: None,
        controller: *controller,
        count: *count,
        tapped: attacking,
        attacking: if attacking {
            crate::game::evaluator::TokenAttack::Chosen
        } else {
            crate::game::evaluator::TokenAttack::Not
        },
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

/// One token copy for each opponent, with haste, that must attack that player
/// this turn if able, and one delayed instruction on all of them (rule
/// 702.141a). Work is linear in the tokens.
fn copies_for_each_opponent(
    engine: &MagicEngine,
    context: &CoreActionSource<'_>,
    (copied, definition): (&ObjectReference, vizier_content_magic::TokenDefId),
    (ability, boundary): (
        vizier_content_magic::AbilityDefId,
        vizier_rules::ScheduleBoundaryKind,
    ),
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let mut created = Vec::new();
    for player in engine.legal_defenders(context.controller) {
        let events = super::token_creation::plan_copy_reference_after(
            engine,
            &context.source,
            context.controller,
            definition,
            copied,
            sink.mutations,
        )?;
        created.extend(events.iter().filter_map(|event| match event {
            MagicEventKind::ObjectCreated { object, .. } => Some((object.id, player)),
            _ => None,
        }));
        sink.mutations.extend(events);
    }
    if created.is_empty() {
        return Ok(());
    }
    let count = created
        .len()
        .checked_mul(2)
        .and_then(|count| count.checked_add(1))
        .ok_or(EngineFault::EffectIdentity)?;
    let mut ids = engine
        .state
        .effects()
        .next_ids_with_limit(count, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?
        .into_iter();
    let haste = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Haste")
        .ok_or(EngineFault::Characteristics)?;
    let mut captures = Vec::with_capacity(created.len());
    for (index, (object, player)) in created.into_iter().enumerate() {
        let token = ObjectReference::Live(object);
        let MagicEventKind::EffectCreated(mut grant) = engine.rules_query().keyword_effect(
            ids.next().ok_or(EngineFault::EffectIdentity)?,
            &token,
            context.controller,
            context.program,
            object,
            haste,
        ) else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        grant.duration = crate::state::Duration::Permanent;
        sink.mutations.push(MagicEventKind::EffectCreated(grant));
        sink.mutations
            .push(super::rule_query_effect::entering_attack_requirement(
                engine.rules_query(),
                super::rule_query_effect::QueryEffectRequest {
                    id: ids.next().ok_or(EngineFault::EffectIdentity)?,
                    source: &context.source,
                    controller: context.controller,
                    program: context.program,
                    subject: super::rule_query_effect::Subject::DirectedAttack(
                        token.clone(),
                        player,
                    ),
                    duration: vizier_rules::DurationKind::UntilEndOfTurn,
                    rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                },
            ));
        captures.push(ProgramCapture {
            tag: u16::try_from(index).map_err(|_| EngineFault::Arena)?,
            value: ProgramCaptureValue::Object(token),
        });
    }
    sink.mutations.push(super::schedule::program_event(
        engine.rules_query(),
        ids.next().ok_or(EngineFault::EffectIdentity)?,
        super::schedule::ScheduledProgramContext {
            source: context.source.clone(),
            controller: context.controller,
            provenance_program: context.program,
        },
        ability,
        boundary,
        &captures,
    )?);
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
