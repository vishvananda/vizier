//! Validate the production life-payment continuation, including its frozen set.
use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::{InFlightStage, InFlightSubject, MagicEngine, PaymentContext, Phase, ProgramEffect};
use crate::game::query::AbilityTargetQueries;
use crate::state::{ObjectReference, StackChoices};

pub(in crate::game) fn payment_life(engine: &MagicEngine, subject: InFlightSubject) -> Option<u32> {
    let InFlightSubject::ResolutionSpell(object) = subject else {
        return None;
    };
    u32::try_from(super::current(engine, object)?.life).ok()
}

pub(in crate::game) fn current_payer(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<PlayerId> {
    validated_context(engine, object, choices)?.current_player()
}

pub(in crate::game) fn valid_payment_choices(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> bool {
    if validated_context(engine, object, choices).is_some() {
        return true;
    }
    let Some(cursor) = &engine.in_flight else {
        return false;
    };
    let InFlightStage::ObjectChoice { chosen, .. } = &cursor.stage else {
        return false;
    };
    cursor.subject == InFlightSubject::ResolutionSpell(object)
        && super::choice::current(engine, object, chosen).is_some()
}

pub(super) fn validated_context(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<PaymentContext> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionSpell(object)
        || !matches!(cursor.stage, InFlightStage::Payment(_))
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
    {
        return None;
    }
    let context = validated_progress(engine, object, choices)?;
    (context.phase == Phase::Payment && context.current_player() == Some(cursor.decision_player))
        .then_some(context)
}

pub(super) fn validated_progress(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<PaymentContext> {
    let spell = engine.rules_query().stack_spell(object)?;
    if !engine.rules_query().is_resolving_object(object) || choices != &spell.choices {
        return None;
    }
    let context = super::parse_choices(choices)?;
    let recorded = context.objects.iter().copied().collect::<BTreeSet<_>>();
    let mut base = choices.clone();
    base.variables.retain(|key, _| !super::is_marker(*key));
    // The native marker writer defines the exact domain; arbitrary marker
    // values, duplicate players and trailing history are not accepted.
    if super::marked_choices(&base, &context) != *choices
        || (context.phase != Phase::Destruction
            && context.players != super::eligible_players(engine, context.life))
        || context.objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || recorded.len() != context.objects.len()
    {
        return None;
    }
    let ability = engine.rules_query().spell_ability(object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    let parameters =
        crate::game::resolve::spell_program_inputs(program, ability, &base, spell.controller)?;
    let effects = crate::game::evaluator::evaluate_verified(
        &AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query: engine.rules_query(),
            ability: ability.id,
            groups: &ability.targets,
            choices: &base,
            source_controller: spell.controller,
            source: ObjectReference::Live(object),
            variables: Some(&base.variables),
            settled: None,
        },
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    let [
        ProgramEffect::LifePaymentProtectedObjectSet {
            objects,
            regeneration_allowed,
            life,
        },
    ] = effects.as_slice()
    else {
        return None;
    };
    if *life != context.life || *regeneration_allowed != context.regeneration_allowed {
        return None;
    }
    let expected = objects
        .iter()
        .map(|object| match object {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<BTreeSet<_>>>()?;
    (expected == recorded).then_some(context)
}
