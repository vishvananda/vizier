//! Owned capture layouts of replacement and prevention effects. State validation
//! rejects any other shape for a produced predicate and class, so readers can rely
//! on these slots. The recipient graph discloses only effects with a layout.
use super::{
    ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE, CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    COMBAT_DAMAGE_PREVENTION_PREDICATE, CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE,
    DAMAGE_PREVENTION_REPLACEMENT_CLASS, DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE,
    DAMAGED_CREATURE_DIES_EXILE_PREDICATE, DESTRUCTION_REMOVE_DAMAGE_CLASS,
    DESTRUCTION_REMOVE_DAMAGE_PREDICATE, DIES_EXILE_REPLACEMENT_CLASS, EffectKind,
    FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE, LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS,
    LOCKED_DAMAGE_PREVENTION_PREDICATE, OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS, REGENERATION_DESTROY_PREDICATE,
    REGENERATION_REPLACEMENT_CLASS, SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE, TypedValue,
    UNTAP_NEXT_CONTROLLER_PREDICATE, UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE,
    UNTAP_STEP_RESTRICTION_CLASS, UNTAP_STEP_RESTRICTION_PREDICATE,
    UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE,
};

/// One operand slot of an effect's owned captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureSlot {
    AbilityDefinition,
    Component,
    Player,
    Object,
    /// A player or an object, such as a locked damage recipient.
    Recipient,
    Integer,
    Bool,
    /// A locked player or object, or a number that names a selection.
    Operand,
    /// An operand of a live rule: also a creature type chosen as the effect
    /// resolved.
    LiveOperand,
    /// A card name that a resolving player chose.
    CardName,
    /// A color that a resolving player chose.
    Color,
}

impl CaptureSlot {
    #[must_use]
    pub fn matches<O, C>(self, value: &TypedValue<O, C>) -> bool {
        matches!(
            (self, value),
            (Self::Player | Self::Recipient, TypedValue::Player(_))
                | (Self::Object | Self::Recipient, TypedValue::Object(_))
                | (Self::Integer, TypedValue::Integer(_))
                | (Self::Color, TypedValue::Color(_))
                | (
                    Self::Operand | Self::LiveOperand,
                    TypedValue::Player(_) | TypedValue::Object(_) | TypedValue::Integer(_)
                )
                | (Self::LiveOperand, TypedValue::CreatureType(_))
                | (Self::Bool, TypedValue::Bool(_))
                | (Self::AbilityDefinition, TypedValue::AbilityDefinition(_))
                | (Self::Component, TypedValue::Component(_))
                | (Self::CardName, TypedValue::CardName(_))
        )
    }
}

/// A complete capture shape: fixed slots and zero or more repeated pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureLayout {
    Fixed(&'static [CaptureSlot]),
    Pairs([CaptureSlot; 2]),
    PrefixedPairs(&'static [CaptureSlot], [CaptureSlot; 2]),
}

impl CaptureLayout {
    #[must_use]
    pub fn matches<V, C>(self, captured: &[TypedValue<V, C>]) -> bool {
        match self {
            Self::Fixed(layout) => layout_matches(layout, captured),
            Self::Pairs(pair) => {
                let (pairs, rest) = captured.as_chunks::<2>();
                rest.is_empty()
                    && pairs
                        .iter()
                        .all(|values| pair[0].matches(&values[0]) && pair[1].matches(&values[1]))
            }
            Self::PrefixedPairs(prefix, pair) => captured
                .split_at_checked(prefix.len())
                .is_some_and(|(head, tail)| {
                    layout_matches(prefix, head) && Self::Pairs(pair).matches(tail)
                }),
        }
    }
}

/// Returns the capture layout of a replacement or prevention effect. Other
/// families, and predicate and class pairs that no producer creates, have none.
#[must_use]
pub fn interception_layout<O, T, I, E>(
    kind: &EffectKind<O, T, I, E>,
) -> Option<&'static [CaptureSlot]> {
    use CaptureSlot::{AbilityDefinition, Bool, Integer, Object, Operand, Player, Recipient};
    match kind {
        EffectKind::Prevention(value) if value.priority == DAMAGE_PREVENTION_REPLACEMENT_CLASS => {
            match value.predicate? {
                LOCKED_DAMAGE_PREVENTION_PREDICATE => Some(&[Recipient]),
                super::CREATED_DAMAGE_EFFECT_PREDICATE => Some(&[
                    Integer, Integer, Integer, Integer, Operand, Operand, Operand, Bool, Integer,
                    Integer,
                ]),
                super::FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE => {
                    Some(&[Player, Object, Integer, Integer])
                }
                super::CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE => {
                    Some(&[Player, Object, Object])
                }
                CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE => Some(&[Player, Object]),
                CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE => {
                    Some(&[Player, Object, Integer])
                }
                COMBAT_DAMAGE_PREVENTION_PREDICATE => Some(&[]),
                OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE
                | SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE
                | super::OBJECT_DAMAGE_PREVENTION_PREDICATE => Some(&[Object]),
                FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE
                | super::ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE => {
                    Some(&[Player])
                }
                _ => None,
            }
        }
        EffectKind::Replacement(value) => match (value.priority, value.predicate) {
            (
                DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                Some(ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE),
            ) => Some(&[Player, Object, Recipient]),
            (
                DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                Some(
                    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE
                    | DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE
                    | super::TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE,
                ),
            ) => Some(&[Player, Object]),
            (
                DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                Some(
                    CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE
                    | CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
                ),
            ) => Some(&[Player, Object, Object]),
            (
                super::LEAVES_BATTLEFIELD_EXILE_CLASS,
                Some(super::LEAVES_BATTLEFIELD_EXILE_PREDICATE),
            )
            | (REGENERATION_REPLACEMENT_CLASS, Some(REGENERATION_DESTROY_PREDICATE))
            | (DESTRUCTION_REMOVE_DAMAGE_CLASS, Some(DESTRUCTION_REMOVE_DAMAGE_PREDICATE))
            | (DIES_EXILE_REPLACEMENT_CLASS, Some(DAMAGED_CREATURE_DIES_EXILE_PREDICATE))
            | (
                UNTAP_STEP_RESTRICTION_CLASS,
                Some(
                    UNTAP_STEP_RESTRICTION_PREDICATE
                    | UNTAP_NEXT_CONTROLLER_PREDICATE
                    | UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE,
                ),
            ) => Some(&[Object]),
            (
                DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                Some(
                    CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE
                    | super::UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE,
                ),
            ) => Some(&[Player]),
            (
                UNTAP_STEP_RESTRICTION_CLASS,
                Some(UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE),
            ) => Some(&[Object, Integer]),
            (OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS, None) => Some(&[]),
            (LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS, None) => Some(&[Integer]),
            (super::NEXT_DRAW_BODY_CLASS, None) => Some(&[AbilityDefinition]),
            _ => None,
        },
        _ => None,
    }
}

/// Checks captures against their interception layout, slot for slot. A kind
/// without a layout never matches.
#[must_use]
pub fn interception_captures_match<O, T, I, E, V, C>(
    kind: &EffectKind<O, T, I, E>,
    captured: &[TypedValue<V, C>],
) -> bool {
    interception_layout(kind).is_some_and(|layout| layout_matches(layout, captured))
        || next_draw_body_with_target(kind, captured)
        || super::regeneration_receipt::rider(kind, captured).is_some()
        || chosen_source_damage_effect(kind, captured)
}

/// Validation form: produced predicate and class pairs must match their layout;
/// other pairs are left to their family's own checks.
pub(in crate::state) fn interception_shape_valid<O, T, I, E, V, C>(
    kind: &EffectKind<O, T, I, E>,
    captured: &[TypedValue<V, C>],
) -> bool {
    if matches!(kind, EffectKind::Prevention(value)
        if value.predicate == Some(super::FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE))
    {
        let [
            TypedValue::Player(_),
            TypedValue::Object(_),
            TypedValue::Integer(kind),
            TypedValue::Integer(mask),
        ] = captured
        else {
            return false;
        };
        if !super::ChosenSourceFilter::from_operands(kind.get(), mask.get())
            .is_some_and(|filter| filter != super::ChosenSourceFilter::Any)
        {
            return false;
        }
    }
    interception_layout(kind).is_none() || interception_captures_match(kind, captured)
}

/// A created replacement of a draw whose body names a target keeps it after
/// the ability.
fn next_draw_body_with_target<O, T, I, E, V, C>(
    kind: &EffectKind<O, T, I, E>,
    captured: &[TypedValue<V, C>],
) -> bool {
    matches!(
        kind,
        EffectKind::Replacement(value)
            if value.priority == super::NEXT_DRAW_BODY_CLASS && value.predicate.is_none()
    ) && matches!(
        captured,
        [
            TypedValue::AbilityDefinition(_),
            TypedValue::Player(_) | TypedValue::Object(_)
        ]
    )
}

/// A created damage effect on a chosen source also holds the kind and the
/// mask of the properties that the source must have, and one on described
/// sources the value that it keeps. An effect with a body
/// rider ends with the ability that owns the body.
fn chosen_source_damage_effect<O, T, I, E, V, C>(
    kind: &EffectKind<O, T, I, E>,
    captured: &[TypedValue<V, C>],
) -> bool {
    let EffectKind::Prevention(value) = kind else {
        return false;
    };
    if value.priority != DAMAGE_PREVENTION_REPLACEMENT_CLASS
        || value.predicate != Some(super::CREATED_DAMAGE_EFFECT_PREDICATE)
    {
        return false;
    }
    let Some(layout) = interception_layout(kind) else {
        return false;
    };
    let body = matches!(
        captured.get(8),
        Some(TypedValue::Integer(rider))
            if rider.get() == vizier_rules::PreventionRider::Body.tag()
    );
    let captured = if body {
        let [rest @ .., TypedValue::AbilityDefinition(_)] = captured else {
            return false;
        };
        rest
    } else {
        captured
    };
    if body && layout_matches(layout, captured) {
        return true;
    }
    // Described sources or recipients can keep one value that their
    // predicate reads: its register, then the chosen color, the player or
    // the excepted object.
    if let [
        created @ ..,
        TypedValue::Integer(_),
        TypedValue::Color(_) | TypedValue::Player(_) | TypedValue::Object(_),
    ] = captured
        && (matches!(created.get(4), Some(TypedValue::Integer(_)))
            || matches!(created.get(5), Some(TypedValue::Integer(_))))
        && layout_matches(layout, created)
    {
        return true;
    }
    let [
        created @ ..,
        TypedValue::Integer(filter_kind),
        TypedValue::Integer(mask),
    ] = captured
    else {
        return false;
    };
    layout_matches(layout, created)
        && matches!(created.get(4), Some(TypedValue::Object(_)))
        && super::ChosenSourceFilter::from_operands(filter_kind.get(), mask.get())
            .is_some_and(|filter| filter != super::ChosenSourceFilter::Any)
}

fn layout_matches<V, C>(layout: &[CaptureSlot], captured: &[TypedValue<V, C>]) -> bool {
    layout.len() == captured.len()
        && layout
            .iter()
            .zip(captured)
            .all(|(slot, value)| slot.matches(value))
}

#[cfg(test)]
#[path = "interception_layout_tests.rs"]
mod tests;
