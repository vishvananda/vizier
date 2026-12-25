//! A change of what activated abilities cost, over the shared object
//! predicate (rules 602.2b and 601.2f).
//!
//! The predicate reads the object whose ability is activated, and the payer
//! is the player who activates it. One evaluation visits each predicate atom
//! once: at most `MAXIMUM_PREDICATE_NODES` per candidate modifier.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityTrait, ActivationClass, ActivationSourceControl, ActivationSourceDisposition,
    ActivationTracking, SpellCostPayer, SpellFilterWords,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ObjectPredicate;

use super::evaluator::{PredicateInput, predicate_holds};
use super::in_flight::InFlightSubject;
use super::{AbilityActivation, MagicEngine};
use crate::state::{ObjectReference, ObjectRole};

/// The operands of one modifier and the permanent it comes from.
pub(super) struct Filter<'a> {
    pub source: ObjectId,
    pub payer: SpellCostPayer,
    pub predicate: Option<&'a ObjectPredicate>,
    pub words: SpellFilterWords<'a>,
    pub control: ActivationSourceControl,
    pub class: ActivationClass,
}

pub(super) fn matches(
    engine: &MagicEngine,
    subject: InFlightSubject,
    activation: AbilityActivation,
    filter: &Filter<'_>,
) -> bool {
    // Before announcement only the priority holder can begin an activation.
    // Once announced, keep its actual actor.
    let actor = engine
        .in_flight
        .as_ref()
        .filter(|action| action.subject == subject)
        .map(|action| action.meta.player)
        .or_else(|| engine.priority_holder());
    let Some(actor) = actor else {
        return false;
    };
    let Some(controller) = engine.controller(filter.source) else {
        return false;
    };
    let pays = match filter.payer {
        SpellCostPayer::Any => true,
        SpellCostPayer::SourceController => actor == controller,
        SpellCostPayer::Opponent => opponents(engine, controller, actor),
    };
    if !pays || !class_holds(engine, activation, filter.class) {
        return false;
    }
    // A description of an object without a zone names a permanent (rule
    // 109.2).
    if (filter.predicate.is_some() || filter.control != ActivationSourceControl::Any)
        && !engine.state.objects().get(activation.source).is_some_and(
            |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
        )
    {
        return false;
    }
    let matches_control = match filter.control {
        ActivationSourceControl::Any => true,
        ActivationSourceControl::You => engine.controller(activation.source) == Some(controller),
        ActivationSourceControl::Opponent => engine
            .controller(activation.source)
            .is_some_and(|other| opponents(engine, controller, other)),
    };
    if !matches_control {
        return false;
    }
    let Some(predicate) = filter.predicate else {
        return true;
    };
    // Color words of the source can be changed (rule 612.2).
    let Ok(source) = engine.current_characteristics_shared(filter.source) else {
        return false;
    };
    // The input after the words is the source, which an atom can name.
    let source_object = ObjectReference::Live(filter.source);
    let mut inputs = filter
        .words
        .iter()
        .map(PredicateInput::SubtypeName)
        .collect::<Vec<_>>();
    inputs.push(PredicateInput::Object(&source_object));
    predicate_holds(
        &engine.rules_query(),
        &ObjectReference::Live(activation.source),
        predicate,
        &inputs,
        &source.text_substitutions,
    )
    .unwrap_or(false)
}

fn opponents(engine: &MagicEngine, one: PlayerId, other: PlayerId) -> bool {
    engine.rules_query().players_are_opponents(one, other)
}

fn class_holds(engine: &MagicEngine, action: AbilityActivation, class: ActivationClass) -> bool {
    let Some(ability) =
        engine.effective_activated_ability_definition(action.source, action.ability_ordinal)
    else {
        return false;
    };
    let Some(activation) = ability.activation.as_ref() else {
        return false;
    };
    match class {
        ActivationClass::Any => true,
        ActivationClass::Nonmana => !activation.is_mana_ability,
        ActivationClass::Equip => ability.traits.contains(&AbilityTrait::Equip),
        ActivationClass::Cycling => {
            activation.source_disposition == ActivationSourceDisposition::Cycle
        }
        ActivationClass::Exhaust => activation.tracking == ActivationTracking::Exhaust,
        ActivationClass::PowerUp => activation.tracking == ActivationTracking::PowerUp,
        ActivationClass::Loyalty => activation.loyalty_cost.is_some(),
        ActivationClass::Ninjutsu => super::ninjutsu::is_ability(ability),
    }
}
