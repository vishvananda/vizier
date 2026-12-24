use vizier_core::ObjectId;

use super::command::{BoundaryPlan, faulted};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    DamageEvent, DamageRecipient, MagicEventKind, ObjectReference, RulesSource, StackAbilityState,
    TargetRef, ZoneChangeRequest,
};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    request: &Request<'_>,
) -> MagicOutcome {
    resolve_checked(engine, meta, stack_object, ability, request).unwrap_or_else(faulted)
}

pub(super) struct Request<'a> {
    pub(super) target: &'a TargetRef,
    pub(super) amount: i64,
    pub(super) object: &'a ObjectReference,
    pub(super) tapped: bool,
}

fn resolve_checked(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    request: &Request<'_>,
) -> Result<MagicOutcome, EngineFault> {
    let mut recipients = Vec::new();
    if let Some(recipient) = engine.damage_recipient(request.target, request.amount)? {
        recipients.push(recipient);
    }
    let resolution = super::trigger_damage::resolve(engine, &ability.source, recipients)?;
    let super::prevention::DamageResolution::Complete {
        damage,
        mutations: mut middle,
    } = resolution
    else {
        let super::prevention::DamageResolution::Choice(choice) = resolution else {
            unreachable!("damage resolution variants")
        };
        return Ok(engine.suspend_damage_order(
            meta,
            super::in_flight::InFlightSubject::ResolutionAbility(stack_object),
            &choice,
        ));
    };
    let dealt_to_target = damage
        .as_ref()
        .is_some_and(|damage| damage_dealt_to_target(damage, request.target));
    if let Some(damage) = damage {
        middle.push(MagicEventKind::DamageDealt(damage));
    }
    if dealt_to_target && let ObjectReference::Live(object) = request.object {
        super::trigger_tapped::push_mutation(
            engine.rules_query(),
            None,
            &TargetRef::Object(*object),
            request.tapped,
            Some(ability.controller),
            &mut middle,
        )?;
    }
    if matches!(
        engine.in_flight.as_ref().map(|in_flight| &in_flight.stage),
        Some(super::in_flight::InFlightStage::DamageOrder { .. })
    ) {
        engine.in_flight = None;
    }
    let plan = BoundaryPlan {
        lifelink: None,
        reveal_grants: Vec::new(),
        payment_prefix: Vec::new(),
        before: vec![super::resolve::start_resolving(engine, stack_object)],
        before_zone_change_batches: Vec::new(),
        middle,
        middle_zone_change_batches: Vec::new(),
        post_middle: Vec::new(),
        conditional_zone_moves: Vec::new(),
        library_edits: Vec::new(),
        ordered_draws: Vec::new(),
        draws: Vec::new(),
        random_discards: Vec::new(),
        zone_change_batches: vec![vec![ZoneChangeRequest::retire(stack_object)]],
        post_zone_change_library_edits: Vec::new(),
        after: vec![super::resolve::stop_resolving(engine, stack_object)],
        mana_activations: Vec::new(),
    };
    Ok(engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        plan,
        engine.priority_starter(),
    ))
}

fn damage_dealt_to_target(damage: &DamageEvent, target: &TargetRef) -> bool {
    damage
        .assignments
        .iter()
        .flat_map(|assignment| &assignment.recipients)
        .any(|recipient| match (recipient, target) {
            (DamageRecipient::Player { player, amount, .. }, TargetRef::Player(target)) => {
                player == target && amount.get() > 0
            }
            (DamageRecipient::Object { object, amount }, TargetRef::Object(target)) => {
                object == target && amount.get() > 0
            }
            (
                DamageRecipient::Player { .. } | DamageRecipient::Object { .. },
                TargetRef::Team(_),
            )
            | (DamageRecipient::Player { .. }, TargetRef::Object(_))
            | (DamageRecipient::Object { .. }, TargetRef::Player(_)) => false,
        })
}
