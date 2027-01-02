//! The spell or ability that an event puts on the stack, observed as that
//! object (rules 601.2i, 602.2b and 603.2).
//!
//! "Whenever you activate an ability that targets a creature or player" and
//! "when you next cast an instant spell or activate a loyalty ability this
//! turn" state one predicate over objects on the stack. The observer reads it
//! as the announcement ends. It keeps the object for the body, also after the
//! object left the stack (rule 608.2h).
//!
//! A mana ability never uses the stack (rule 605.3b), so a description that a
//! mana ability can satisfy names an event without such an object and is
//! refused here.
//!
//! Work: one lowering of the description.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{EventRole, StackKinds, tag_event_parameter};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::event_subject::Role;
use super::frame::NodeBody;
use super::trigger::{self, NodeTrigger};
use super::{event_activated, filter, targets};
use crate::{
    TargetSpecPredicate, TriggerActivationKindFilter, TriggerCapture, TriggerEventKind,
    TriggerSubject,
};

/// "An ability that targets a creature or player", "an exhaust ability that
/// isn't a mana ability": what an activation observer reads from the ability
/// on the stack.
pub(super) fn activation(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    abilities: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let mut kind = TriggerActivationKindFilter::Any;
    let mut rest = Vec::new();
    for part in event_activated::conjuncts(abilities) {
        if excludes_mana(part) {
            // No ability on the stack is a mana ability.
        } else if kind == TriggerActivationKindFilter::Any
            && let Some(named) = counted_kind(part)
        {
            kind = named;
        } else {
            rest.push(part.clone());
        }
    }
    if !observable(abilities) {
        return Err(lowering.field("abilities", |lowering| {
            lowering.refuse(
                "ObjectFilter",
                abilities,
                NodeCapability::Engine(event_activated::activation_gap(abilities)),
            )
        }));
    }
    let controller_scope = scope_of(lowering, players)?;
    let filter = lowering.field("abilities", |lowering| {
        described(lowering, StackKinds::ACTIVATED, abilities, rest)
    })?;
    let mut spec = trigger::spec(TriggerEventKind::AbilityActivated, TriggerSubject::Any);
    spec.controller_scope = controller_scope;
    spec.activation_kind_filter = kind;
    spec.object_filter = Some(filter);
    Ok(NodeTrigger::single(spec, true))
}

/// "Whenever you cast an instant or sorcery spell ... or activate an ability
/// ...": one trigger of two events, so that one limit and one "next" count
/// both (rules 603.2h and 603.7b).
pub(super) fn cast_or_activation(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
) -> Lowered<NodeTrigger> {
    let ir::EventSpec::SpellOrActivation {
        players,
        spells,
        abilities,
    } = event
    else {
        return Err(lowering.refuse("EventSpec", event, NodeCapability::Lowering));
    };
    if lowering
        .zones
        .as_deref()
        .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
    {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("activation observer outside the battlefield"),
        ));
    }
    if !observable(abilities) {
        return Err(lowering.field("abilities", |lowering| {
            lowering.refuse(
                "ObjectFilter",
                abilities,
                NodeCapability::Engine("an observed activation that can be of a mana ability"),
            )
        }));
    }
    let controller_scope = scope_of(lowering, players)?;
    let one = |kind, filter: &ir::ObjectFilter| {
        ir::ObjectFilter::AllOf(vec![ir::ObjectFilter::OnStack(kind), filter.clone()])
    };
    let either = ir::ObjectFilter::AnyOf(vec![
        one(ir::StackTrait::Spell, spells),
        one(ir::StackTrait::Activated, abilities),
    ]);
    let Some(kinds) =
        StackKinds::from_bits(StackKinds::SPELL.bits() | StackKinds::ACTIVATED.bits())
    else {
        return Err(lowering.field("spells", |lowering| {
            lowering.refuse("ObjectFilter", spells, NodeCapability::Lowering)
        }));
    };
    let filter = lowering.field("spells", |lowering| {
        described(lowering, kinds, spells, vec![either])
    })?;
    let mut spec = trigger::spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    spec.additional_events = vec![TriggerEventKind::AbilityActivated];
    spec.controller_scope = controller_scope;
    spec.object_filter = Some(filter);
    Ok(NodeTrigger::single(spec, true))
}

fn scope_of(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
) -> Lowered<crate::TriggerControllerScope> {
    trigger::scope_of(players).ok_or_else(|| {
        lowering.field("players", |lowering| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Slot("activation player"),
            )
        })
    })
}

/// The predicate that every part of `parts` states about an object of one of
/// the `kinds` on the stack. `whole` is the description that a refusal names.
fn described(
    lowering: &mut Lowering,
    kinds: StackKinds,
    whole: &ir::ObjectFilter,
    mut parts: Vec<ir::ObjectFilter>,
) -> Lowered<TargetSpecPredicate> {
    let stated = if parts.len() == 1 {
        parts.remove(0)
    } else {
        ir::ObjectFilter::AllOf(parts)
    };
    let filter = filter::lower_reading(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            card_subtypes: true,
            stack: true,
            on_stack: true,
            names: true,
            // The collector resolves the inputs as a target check does.
            target: true,
            ..filter::Reads::default()
        },
        &stated,
    )?;
    targets::stack_object_matching(kinds, filter).map_or_else(
        || {
            Err(lowering.refuse(
                "ObjectFilter",
                whole,
                NodeCapability::Engine("test of an observed spell or ability on the stack"),
            ))
        },
        |(_, predicate)| Ok(predicate),
    )
}

/// The kinds of activated ability that a count of activations names. The
/// observer reads them from the ability and not from the stack.
fn counted_kind(part: &ir::ObjectFilter) -> Option<TriggerActivationKindFilter> {
    event_activated::named_kind(part).filter(|kind| {
        matches!(
            kind,
            TriggerActivationKindFilter::Exhaust | TriggerActivationKindFilter::PowerUp
        )
    })
}

fn excludes_mana(part: &ir::ObjectFilter) -> bool {
    matches!(part, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::OnStack(ir::StackTrait::Mana)))
}

/// Whether the description names activated abilities on the stack alone.
fn observable(abilities: &ir::ObjectFilter) -> bool {
    uses_the_stack(abilities)
        && !event_activated::conjuncts(abilities)
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::OnStack(kind) if !of_activation(*kind)))
}

/// Whether an activated ability on the stack can have the trait.
fn of_activation(kind: ir::StackTrait) -> bool {
    use ir::StackTrait as K;
    match kind {
        K::Activated
        | K::Loyalty
        | K::XInCost
        | K::TapSymbolInCost
        | K::SingleTarget
        | K::Keyword(_)
        | K::OfEmblem => true,
        K::Spell | K::Triggered | K::Mana | K::DungeonRoom | K::ThisAbility => false,
    }
}

/// Whether only an ability that uses the stack satisfies the description. A
/// mana ability has no target and no loyalty cost (rule 605.1a).
fn uses_the_stack(abilities: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    if let F::AllOf(parts) = abilities {
        parts.iter().any(uses_the_stack)
    } else if let F::AnyOf(parts) = abilities {
        !parts.is_empty() && parts.iter().all(uses_the_stack)
    } else {
        excludes_mana(abilities)
            || matches!(
                abilities,
                F::TargetsAny(_)
                    | F::OnStack(ir::StackTrait::Loyalty | ir::StackTrait::SingleTarget)
            )
    }
}

/// Whether the trigger observes a cast or an activation as the object that it
/// put on the stack.
pub(super) fn observes(spec: &crate::TriggerSpec) -> bool {
    matches!(
        spec.object_filter,
        Some(TargetSpecPredicate::StackObject { .. })
    ) && std::iter::once(&spec.event)
        .chain(&spec.additional_events)
        .any(|event| *event == TriggerEventKind::AbilityActivated)
}

/// The observer keeps the object, and a body that reads it names it by its
/// role: an activation also keeps its player, and the source is another
/// object.
pub(super) fn bind(trigger: &mut NodeTrigger, body: &mut NodeBody) {
    if Role::of(trigger) != Role::StackObject {
        return;
    }
    if let Some(observed) = body.event_spell {
        tag_event_parameter(&mut body.program, EventRole::Object, observed);
        trigger.captures = Some(vec![TriggerCapture::ActivatedStackAbility]);
    }
}

#[cfg(test)]
#[path = "event_stack_object_tests.rs"]
mod tests;
