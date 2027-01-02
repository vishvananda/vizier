//! A static rule about how often an ability triggers (rules 603.2 and 603.2d).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::ObjectPredicate;

use crate::{
    AbilityDefinition, AbilityKind, DefinitionCatalog, StaticRestriction, TargetPredicateInput,
};

/// What the rule does to an ability that triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerRuleEffect {
    /// The ability triggers one additional time (rule 603.2d). Each rule that
    /// applies adds one time.
    AdditionalTime,
    /// The ability does not trigger.
    DoesNotTrigger,
}

/// The kind of event that must cause the ability to trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerCauseEvent {
    /// An object enters the battlefield. The rule reads the object as it
    /// exists there (rule 603.6a).
    Enters,
    /// A permanent is put into a graveyard from the battlefield. The rule
    /// reads it as it last existed there (rule 603.10a).
    Dies,
    /// A permanent leaves the battlefield, read as it last existed there.
    LeavesBattlefield,
    /// Creatures are declared as attackers.
    Attacks,
    /// A spell is cast or copied. The rule reads the spell.
    CastsOrCopies,
    /// A face-down permanent turns face up.
    TurnsFaceUp,
    /// A player draws a card. No object.
    Draws,
    /// The controller of the rule gains life. No object.
    ControllerGainsLife,
}

/// A predicate on one object. Its inputs name the source of the rule, the
/// controller of the rule and subtype words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerRuleFilter {
    pub predicate: ObjectPredicate,
    pub inputs: Vec<TargetPredicateInput>,
}

/// The event that must cause the ability to trigger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerCause {
    pub event: TriggerCauseEvent,
    /// The object of the event. No filter accepts every object.
    pub object: Option<TriggerRuleFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerRuleDefinition {
    /// The permanent that has the triggered ability. No filter accepts every
    /// ability, of any source.
    pub abilities: Option<TriggerRuleFilter>,
    /// The rule speaks of the room abilities of the dungeons that its
    /// controller owns, and of no other ability.
    pub own_rooms: bool,
    /// No cause accepts every event.
    pub cause: Option<TriggerCause>,
    pub effect: TriggerRuleEffect,
}

/// A rule is data of a static ability whose program states that it is one.
#[must_use]
pub(crate) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let marked = ability.programs.continuous.iter().any(|id| {
        catalog.program(*id).is_some_and(|program| {
            matches!(
                crate::decode_static_restriction(program),
                Ok(StaticRestriction::TriggerRule)
            )
        })
    });
    let Some(rule) = ability.trigger_rule.as_deref() else {
        return !marked;
    };
    let subtypes_known = rule
        .abilities
        .iter()
        .chain(rule.cause.iter().filter_map(|cause| cause.object.as_ref()))
        .flat_map(|filter| &filter.inputs)
        .all(|input| match input {
            TargetPredicateInput::Source | TargetPredicateInput::Controller => true,
            TargetPredicateInput::Subtype(subtype) => {
                catalog.registries.subtypes.get(*subtype).is_some()
            }
            // A rule about triggered abilities reads no computed value.
            TargetPredicateInput::ChosenX
            | TargetPredicateInput::Counted { .. }
            | TargetPredicateInput::EventPlayer
            | TargetPredicateInput::SourceSuccessor
            | TargetPredicateInput::EventSuccessor
            | TargetPredicateInput::DefendingPlayer
            | TargetPredicateInput::ActivePlayer
            | TargetPredicateInput::EventObject(_)
            | TargetPredicateInput::ControllerGraveyardSize
            | TargetPredicateInput::SourceTimesKicked
            | TargetPredicateInput::ScaledX { .. }
            | TargetPredicateInput::EventAmount => false,
        });
    marked && ability.kind == AbilityKind::Static && subtypes_known
}
