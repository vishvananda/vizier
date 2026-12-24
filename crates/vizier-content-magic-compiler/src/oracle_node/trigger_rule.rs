//! "If X causes a triggered ability of Y to trigger, that ability triggers an
//! additional time" and "X don't cause abilities to trigger" (rules 603.2 and
//! 603.2d). One static rule with typed operands: the permanent that has the
//! ability, the event that causes it to trigger and the effect.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_content_magic::{TriggerCauseEvent, TriggerRuleEffect};
use vizier_rules::RestrictionKind;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter::{self, Input, Reads};
use super::frame::NodeAbility;
use super::static_ability::NodeStatic;
use crate::{
    EffectSpec, TargetSpecPredicateInput, TriggerCauseSpec, TriggerRuleFilterSpec, TriggerRuleSpec,
};

const TYPE: &str = "Ability";

pub(super) fn lower(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    let ir::Ability::TriggerRule {
        cause,
        abilities,
        rule,
    } = ability
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Lowering));
    };
    // Both operands lower, so that each refusal has its own place.
    let abilities = lowering.field("abilities", |lowering| {
        abilities
            .as_ref()
            .map(|abilities| source_filter(lowering, abilities))
            .transpose()
    });
    let cause = lowering.field("cause", |lowering| {
        cause
            .as_ref()
            .map(|event| trigger_cause(lowering, event))
            .transpose()
    });
    // The engine reads the rule from the permanents on the battlefield.
    if lowering
        .zones
        .as_deref()
        .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("trigger rule outside the battlefield"),
        ));
    }
    let effect = match rule {
        ir::TriggerRule::TriggersAgain => TriggerRuleEffect::AdditionalTime,
        ir::TriggerRule::DoesntTrigger => TriggerRuleEffect::DoesNotTrigger,
    };
    let rule = TriggerRuleSpec {
        abilities: abilities?,
        cause: cause?,
        effect,
    };
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: vec![EffectSpec::StaticEffectDiscardMayTopdeck(
            crate::StaticRuleEffect::Trigger(Box::new(rule)),
        )],
        program: crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::TriggerRule,
        ),
        zones: lowering.zones.clone(),
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// "A triggered ability of a ...": the permanent that has the ability. The
/// other forms name spells, emblems, dungeon rooms or one kind of ability,
/// and no predicate of the engine reads those.
fn source_filter(
    lowering: &mut Lowering,
    abilities: &ir::ObjectFilter,
) -> Lowered<TriggerRuleFilterSpec> {
    let ir::ObjectFilter::AbilityOf(source) = abilities else {
        return Err(lowering.refuse(
            "ObjectFilter",
            abilities,
            NodeCapability::Engine("rule over abilities that no permanent predicate describes"),
        ));
    };
    lowering.field("AbilityOf", |lowering| {
        // Without a predicate the rule would also speak of the abilities of
        // objects that are not permanents.
        let Some(filter) = object_filter(lowering, source)? else {
            return Err(lowering.refuse(
                "ObjectFilter",
                source,
                NodeCapability::Engine("rule over abilities that no permanent predicate describes"),
            ));
        };
        Ok(filter)
    })
}

/// A filter as the predicate and inputs that the rule keeps. No predicate
/// accepts every object.
fn object_filter(
    lowering: &mut Lowering,
    printed: &ir::ObjectFilter,
) -> Lowered<Option<TriggerRuleFilterSpec>> {
    let reads = Reads {
        source: true,
        ..Reads::default()
    };
    let lowered = filter::lower_reading(lowering, &mut Scope::default(), reads, printed)?;
    let inputs = lowered
        .inputs
        .into_iter()
        .map(|input| match input {
            Input::Source => Some(TargetSpecPredicateInput::Source),
            Input::Controller => Some(TargetSpecPredicateInput::Controller),
            Input::Subtype(subtype) => Some(TargetSpecPredicateInput::Subtype(subtype)),
            Input::Register(_)
            | Input::ChosenX
            | Input::Counted(_)
            | Input::SourceSuccessor
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::EventPlayer => None,
        })
        .gather::<Option<Vec<_>>>();
    let Some(inputs) = inputs.filter(|_| lowered.zone.is_none()) else {
        return Err(lowering.refuse(
            "ObjectFilter",
            printed,
            NodeCapability::Engine("trigger rule whose predicate needs a value or a zone"),
        ));
    };
    Ok(lowered
        .predicate
        .map(|predicate| TriggerRuleFilterSpec { predicate, inputs }))
}

fn trigger_cause(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<TriggerCauseSpec> {
    if let ir::EventSpec::ZoneChange { objects, from, to } = event {
        let kind = if from.is_none() && matches!(to, ir::EventZone::Battlefield) {
            TriggerCauseEvent::Enters
        } else if matches!(from, Some(ir::EventZone::Battlefield))
            && matches!(to, ir::EventZone::Graveyard)
        {
            TriggerCauseEvent::Dies
        } else {
            return Err(lowering.refuse(
                "EventSpec",
                event,
                NodeCapability::Slot("trigger cause zones"),
            ));
        };
        return caused(lowering, "ZoneChange", kind, objects);
    }
    if let ir::EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects,
    } = event
    {
        return caused(
            lowering,
            "Object",
            TriggerCauseEvent::LeavesBattlefield,
            objects,
        );
    }
    if let ir::EventSpec::Attack {
        attackers,
        by: None,
        defenders: ir::AttackDefenders::Any,
    } = event
    {
        // One declaration is one event, and its triggers do not name the
        // attacker that caused each of them. The rule is exact only for a
        // description that every attacker satisfies alike (rule 508.1a).
        if !describes_every_attacker(attackers) {
            return lowering.field("Attack", |lowering| {
                Err(lowering.refuse(
                    "ObjectFilter",
                    attackers,
                    NodeCapability::Engine("trigger cause of one attacker"),
                ))
            });
        }
        return caused(lowering, "Attack", TriggerCauseEvent::Attacks, attackers);
    }
    Err(lowering.refuse(
        "EventSpec",
        event,
        NodeCapability::Engine("cause event that a trigger rule does not hold"),
    ))
}

fn caused(
    lowering: &mut Lowering,
    form: &'static str,
    event: TriggerCauseEvent,
    objects: &ir::ObjectFilter,
) -> Lowered<TriggerCauseSpec> {
    let object = lowering.field(form, |lowering| {
        lowering.field("objects", |lowering| object_filter(lowering, objects))
    })?;
    Ok(TriggerCauseSpec { event, object })
}

/// "A creature" or "a creature you control": the attackers of one declaration
/// are creatures of one player.
fn describes_every_attacker(attackers: &ir::ObjectFilter) -> bool {
    let creature = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
    };
    let yours = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    if let ir::ObjectFilter::AllOf(parts) = attackers {
        parts.iter().any(&creature) && parts.iter().all(|part| creature(part) || yours(part))
    } else {
        creature(attackers)
    }
}
