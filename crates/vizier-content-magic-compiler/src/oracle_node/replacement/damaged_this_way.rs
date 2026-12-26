//! "If a creature would die this turn, exile it instead", for every creature,
//! the opponents' creatures, or those dealt damage this way by a resolving
//! spell (rules 614.1a and 614.6). The creatures that the spell dealt damage
//! to this turn are the creatures dealt damage this way.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{CapturedRuleKind, DurationKind, Operation, ValueType};

use super::super::bindings::{DamageSource, Resolution, Scope};
use super::super::{continuous, event_subject, objects as object_values};
use super::{Lowered, Lowering, NodeCapability};

/// Lower the replacement, or say that it is not this one.
pub(super) fn created(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    let ir::ReplacementEvent::ZoneChange {
        objects,
        from,
        to: ir::EventZone::Graveyard,
    } = event
    else {
        return Ok(false);
    };
    if !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(body.instructions.as_slice(), [instruction] if matches!(
            super::modification(instruction),
            Some(ir::EventChange::SetDestination(ir::Destination::Exile))
        ))
    {
        return Ok(false);
    }
    // "A card put into your graveyard from anywhere" and "a creature that
    // would die" are two events.
    let rule = match from {
        None => {
            if !own_cards(objects) {
                return Ok(false);
            }
            Some(CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard)
        }
        Some(ir::EventZone::Battlefield) => every_creature(objects),
        Some(
            ir::EventZone::Graveyard
            | ir::EventZone::Hand
            | ir::EventZone::Library
            | ir::EventZone::Exile
            | ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck,
        ) => return Ok(false),
    };
    if let Some(rule) = rule {
        let controller = scope.controller();
        let subject = object_values::as_target(scope, controller);
        continuous::apply_rule(scope, rule, subject, DurationKind::UntilEndOfTurn);
        return Ok(true);
    }
    if scope.resolution != Resolution::Spell {
        return Ok(false);
    }
    // A permanent of any type: by this instruction, or by the spell this turn.
    let filters = if let ir::ObjectFilter::DamagedBy(_) = objects {
        require_one_instruction(lowering, scope, event)?;
        return install(
            lowering,
            scope,
            event,
            CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying,
        );
    } else if let ir::ObjectFilter::History {
        event: ir::ObjectHistory::DamagedBy(ir::ObjectRef::Source),
        window: ir::ObjectWindow::ThisTurn,
    } = objects
    {
        return install(
            lowering,
            scope,
            event,
            CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying,
        );
    } else if let ir::ObjectFilter::AllOf(filters) = objects {
        filters
    } else {
        return Ok(false);
    };
    let history = matches!(
        event_subject::creature_damage_history(filters),
        Some(ir::ObjectRef::Source)
    );
    let ([
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::DamagedBy(_),
    ]
    | [
        ir::ObjectFilter::DamagedBy(_),
        ir::ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        if history {
            return install(
                lowering,
                scope,
                event,
                CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
            );
        }
        return Ok(false);
    };
    require_one_instruction(lowering, scope, event)?;
    install(
        lowering,
        scope,
        event,
        CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
    )
}

/// The cards of the controller: not tokens or copies of spells.
fn own_cards(objects: &ir::ObjectFilter) -> bool {
    let owned = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let card = |filter: &ir::ObjectFilter| matches!(filter, ir::ObjectFilter::IsCard);
    matches!(objects, ir::ObjectFilter::AllOf(filters) if matches!(
        filters.as_slice(),
        [first, second] if (card(first) && owned(second)) || (owned(first) && card(second))
    ))
}

/// The rule of an event filter that needs no damage.
fn every_creature(objects: &ir::ObjectFilter) -> Option<CapturedRuleKind> {
    let creature = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
    };
    let opposing = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController
            ))
        )
    };
    if creature(objects) {
        return Some(CapturedRuleKind::ExileDyingCreatures);
    }
    let ir::ObjectFilter::AllOf(filters) = objects else {
        return None;
    };
    let [first, second] = filters.as_slice() else {
        return None;
    };
    ((creature(first) && opposing(second)) || (opposing(first) && creature(second)))
        .then_some(CapturedRuleKind::ExileDyingOpposingCreatures)
}

/// "This way" names one instruction. The rule reads all the damage of the
/// spell, so the program holds no other damage.
fn require_one_instruction(
    lowering: &mut Lowering,
    scope: &Scope,
    event: &ir::ReplacementEvent,
) -> Lowered<()> {
    if scope.damage_source != DamageSource::Implicit || scope.emitter.damage_proposals() != 1 {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("damaged recipients of one of several damage instructions"),
            )
        }));
    }
    Ok(())
}

/// The rule names the resolving spell, whose damage this turn is read when a
/// creature would die.
fn install(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    rule: CapturedRuleKind,
) -> Lowered<bool> {
    // A chosen cost object takes the parameter that names the spell, so a
    // spell with one names itself as its implicit target.
    let subject = if lowering.casting_input.is_some() {
        scope.spell_target_beside_cost_object()
    } else {
        scope.spell_source_count().map(|spell| {
            let subject = scope.emitter.register(ValueType::Target);
            scope.emitter.push(Operation::AsTarget {
                out: subject,
                input: spell,
            });
            subject
        })
    };
    let Some(subject) = subject else {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("no resolving spell to name as the damage source"),
            )
        }));
    };
    scope.emitter.read_spell_damage();
    continuous::apply_rule(scope, rule, subject, DurationKind::UntilEndOfTurn);
    Ok(true)
}
