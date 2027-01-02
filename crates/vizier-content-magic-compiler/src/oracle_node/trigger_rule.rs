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
use super::context::{Lowered, Lowering, NodeCapability, same_ir};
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
    let own_rooms = matches!(rule, ir::TriggerRule::TriggersAgain)
        && abilities.as_ref().is_some_and(own_room_abilities);
    // Both operands lower, so that each refusal has its own place.
    let abilities = lowering.field("abilities", |lowering| {
        abilities
            .as_ref()
            .filter(|_| !own_rooms)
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
        own_rooms,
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

/// "Room abilities of dungeons you own". A player controls the room abilities
/// of the dungeon that the player owns (rule 309.4c).
fn own_room_abilities(abilities: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = abilities else {
        return false;
    };
    let room = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::OnStack(ir::StackTrait::DungeonRoom)
        )
    };
    let yours = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    parts.len() == 2 && parts.iter().any(room) && parts.iter().any(yours)
}

/// "A triggered ability of a ...": the permanent that has the ability. The
/// other forms name spells, emblems or one kind of ability, and no predicate
/// of the engine reads those.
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
            | Input::EventAmount
            | Input::EventSuccessor
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::ControllerGraveyardSize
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
    if let ir::EventSpec::Object {
        event: ir::ObjectEvent::TurnsFaceUp,
        objects,
    } = event
    {
        // "Turning a face-down permanent face up": the rule reads the
        // permanent after the turn, so the printed state before it is not
        // a test.
        let face_down = |filter: &ir::ObjectFilter| {
            matches!(filter, ir::ObjectFilter::State(ir::ObjectState::FaceDown))
        };
        if face_down(objects) {
            return Ok(TriggerCauseSpec {
                event: TriggerCauseEvent::TurnsFaceUp,
                object: None,
            });
        }
        if let ir::ObjectFilter::AllOf(parts) = objects {
            let rest = parts.iter().filter(|part| !face_down(part)).cloned();
            let rest = ir::ObjectFilter::AllOf(rest.collect());
            return caused(lowering, "Object", TriggerCauseEvent::TurnsFaceUp, &rest);
        }
        return caused(lowering, "Object", TriggerCauseEvent::TurnsFaceUp, objects);
    }
    if let ir::EventSpec::Player {
        event: player_event,
        players,
        objects: None,
    } = event
    {
        if matches!(
            player_event,
            ir::PlayerEvent::Draws | ir::PlayerEvent::DrawsCard
        ) && matches!(players, ir::PlayerSet::All)
        {
            return Ok(TriggerCauseSpec {
                event: TriggerCauseEvent::Draws,
                object: None,
            });
        }
        if matches!(player_event, ir::PlayerEvent::GainsLife) && you(players) {
            return Ok(TriggerCauseSpec {
                event: TriggerCauseEvent::ControllerGainsLife,
                object: None,
            });
        }
    }
    if let Some(spells) = cast_or_copy(event) {
        // "You casting or copying": the spell is one that you control.
        let spells = ir::ObjectFilter::AllOf(vec![
            spells.clone(),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]);
        return caused(lowering, "Spell", TriggerCauseEvent::CastsOrCopies, &spells);
    }
    Err(lowering.refuse(
        "EventSpec",
        event,
        NodeCapability::Engine("cause event that a trigger rule does not hold"),
    ))
}

fn you(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
}

/// The spells of "you cast or copy": both events of one description. A cast
/// alone is not this cause, since a copy would count too.
fn cast_or_copy(event: &ir::EventSpec) -> Option<&ir::ObjectFilter> {
    let ir::EventSpec::AnyOf(events) = event else {
        return None;
    };
    let [
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: casters,
            spells: cast,
            ..
        },
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Copy,
            players: copiers,
            spells: copied,
            ..
        },
    ] = events.as_slice()
    else {
        return None;
    };
    (you(casters) && you(copiers) && same_ir(cast, copied)).then_some(cast)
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

#[cfg(test)]
mod room_tests {
    use super::*;

    /// The rule speaks of the dungeons that the controller owns. Room
    /// abilities of every dungeon are another rule, which no card prints.
    #[test]
    fn only_the_own_room_abilities_are_a_room_rule() {
        let rooms = || ir::ObjectFilter::OnStack(ir::StackTrait::DungeonRoom);
        let yours =
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
        assert!(own_room_abilities(&ir::ObjectFilter::AllOf(vec![
            rooms(),
            yours
        ])));
        assert!(!own_room_abilities(&rooms()));
        assert!(!own_room_abilities(&ir::ObjectFilter::AllOf(vec![rooms()])));
    }
}
