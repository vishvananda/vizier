//! Targeting facts carried across choices and resolution.

use vizier_core::{ObjectId, PlayerId};

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::game) enum TargetObservation {
    #[default]
    None,
    Damage(PlayerId, i64),
    DefendingPlayer(Option<PlayerId>),
    AttachedAttacker(Option<ObjectId>),
    /// A target predicate reads the player that the trigger stored first
    /// (rules 603.2 and 603.7c).
    /// A count of targets reads the amount of the event the same way.
    Event {
        player: Option<PlayerId>,
        amount: Option<i64>,
        object: Option<EventObject>,
    },
}

/// The object that a trigger stored first.
#[derive(Clone, Copy, Debug)]
pub(in crate::game) enum EventObject {
    Live(ObjectId),
    LastKnown(crate::state::LastKnownId),
}

/// Whether a target of `ability`, in any mode, reads the player or the amount
/// of the event.
fn targets_read_event(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    use vizier_content_magic::{TargetPredicate, TargetPredicateInput};
    fn reads(mut predicate: &TargetPredicate) -> bool {
        while let TargetPredicate::SameController(inner)
        | TargetPredicate::SameOwner(inner)
        | TargetPredicate::UpToCount { inner, .. }
        | TargetPredicate::Related { inner, .. } = predicate
        {
            if let TargetPredicate::UpToCount { count, .. } = predicate
                && *count == TargetPredicateInput::EventAmount
            {
                return true;
            }
            if let TargetPredicate::Related { relation, .. } = predicate
                && relation.input() == Some(&TargetPredicateInput::EventAmount)
            {
                return true;
            }
            predicate = inner;
        }
        // A test of a player can read the player of the event. The pack
        // holds its program, so this reader takes every such test.
        if matches!(predicate, TargetPredicate::PlayerHolding { .. }) {
            return true;
        }
        let (TargetPredicate::ObjectMatching { inputs, .. }
        | TargetPredicate::KindsMatching { inputs, .. }) = predicate
        else {
            return false;
        };
        inputs.iter().any(|input| {
            matches!(
                input,
                TargetPredicateInput::EventPlayer
                    | TargetPredicateInput::EventObject(_)
                    | TargetPredicateInput::EventSuccessor
                    | TargetPredicateInput::EventAmount
            )
        })
    }
    ability
        .targets
        .iter()
        .chain(
            ability
                .mode_choice
                .iter()
                .flat_map(|choice| &choice.modes)
                .flat_map(|mode| &mode.targets),
        )
        .any(|group| reads(&group.predicate))
}

/// Whether the player or the object of the event chooses a target.
fn chosen_by_event(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    use vizier_content_magic::TargetChooser;
    ability
        .targets
        .iter()
        .chain(
            ability
                .mode_choice
                .iter()
                .flat_map(|choice| &choice.modes)
                .flat_map(|mode| &mode.targets),
        )
        .any(|group| {
            matches!(
                group.chooser,
                TargetChooser::EventPlayer | TargetChooser::EventObjectController
            )
        })
}

/// The defending player where an attached creature attacks (rule 508.5). A
/// creature that left combat keeps that player only where one player defends.
fn attached_defender(
    ability: &vizier_content_magic::AbilityDefinition,
    captured: &[crate::state::TypedValue],
    combat: Option<&crate::state::CombatState>,
) -> Option<PlayerId> {
    let trigger = ability.trigger.as_ref()?;
    if trigger.subject != vizier_content_magic::TriggerSubject::AttachedObject
        || trigger.event != vizier_content_magic::TriggerEventKind::AttackersDeclared
    {
        return None;
    }
    let [crate::state::TypedValue::Object(crate::state::ObjectReference::Live(attacker))] =
        captured
    else {
        return None;
    };
    let combat = combat?;
    let declared = combat
        .attackers
        .iter()
        .find(|assignment| assignment.attacker == *attacker)
        .map(|assignment| assignment.defending_player);
    declared.or_else(|| {
        let mut players = combat.defending_players.iter();
        match (players.next(), players.next()) {
            (Some(only), None) => Some(*only),
            _ => None,
        }
    })
}

impl TargetObservation {
    pub(in crate::game) fn for_ability(
        ability: &vizier_content_magic::AbilityDefinition,
        captured: &[crate::state::TypedValue],
        combat: Option<&crate::state::CombatState>,
    ) -> Self {
        if targets_read_event(ability) || chosen_by_event(ability) {
            let player = captured
                .iter()
                .find_map(|value| {
                    if let crate::state::TypedValue::Player(player) = value {
                        Some(*player)
                    } else {
                        None
                    }
                })
                .or_else(|| attached_defender(ability, captured, combat));
            let amount = captured.iter().find_map(|value| {
                if let crate::state::TypedValue::Integer(amount) = value {
                    Some(amount.get())
                } else {
                    None
                }
            });
            let object = captured.iter().find_map(|value| {
                if let crate::state::TypedValue::Object(object) = value {
                    Some(match object {
                        crate::state::ObjectReference::Live(id) => EventObject::Live(*id),
                        crate::state::ObjectReference::LastKnown(id) => EventObject::LastKnown(*id),
                    })
                } else {
                    None
                }
            });
            return Self::Event {
                player,
                amount,
                object,
            };
        }
        if vizier_content_magic::attached_combat_power_damage_program::observes_attached_attacker(
            ability,
        ) {
            let attacker = match captured {
                [
                    crate::state::TypedValue::Player(_),
                    crate::state::TypedValue::Object(crate::state::ObjectReference::Live(attacker)),
                ] => Some(*attacker),
                _ => None,
            };
            return Self::AttachedAttacker(attacker);
        }
        if let Some(trigger) = ability.source_attack_defender_target_trigger() {
            let defender = match captured {
                [crate::state::TypedValue::Player(player)]
                    if trigger.captures
                        == [vizier_content_magic::TriggerCapture::DefendingPlayer] =>
                {
                    Some(*player)
                }
                _ => None,
            };
            return Self::DefendingPlayer(defender);
        }
        Self::from_damage(captured)
    }

    pub(in crate::game) fn from_damage(captured: &[crate::state::TypedValue]) -> Self {
        crate::game::token_damage_target::captured(captured)
            .map_or(Self::None, |(player, amount)| Self::Damage(player, amount))
    }

    pub(in crate::game) fn damage(self) -> Option<(PlayerId, i64)> {
        match self {
            Self::Damage(player, amount) => Some((player, amount)),
            Self::None
            | Self::DefendingPlayer(_)
            | Self::AttachedAttacker(_)
            | Self::Event { .. } => None,
        }
    }

    pub(in crate::game) fn event_player(self) -> Option<PlayerId> {
        match self {
            Self::Event { player, .. } => player,
            Self::None
            | Self::Damage(_, _)
            | Self::DefendingPlayer(_)
            | Self::AttachedAttacker(_) => None,
        }
    }

    pub(in crate::game) fn event_object(self) -> Option<crate::state::ObjectReference> {
        match self {
            Self::Event { object, .. } => object.map(|object| match object {
                EventObject::Live(id) => crate::state::ObjectReference::Live(id),
                EventObject::LastKnown(id) => crate::state::ObjectReference::LastKnown(id),
            }),
            Self::None
            | Self::Damage(_, _)
            | Self::DefendingPlayer(_)
            | Self::AttachedAttacker(_) => None,
        }
    }

    pub(in crate::game) fn event_amount(self) -> Option<i64> {
        match self {
            Self::Event { amount, .. } => amount,
            Self::None
            | Self::Damage(_, _)
            | Self::DefendingPlayer(_)
            | Self::AttachedAttacker(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::game) struct TargetingContext {
    pub(in crate::game) observation: TargetObservation,
    pub(in crate::game) gift_promised: bool,
    pub(in crate::game) teamwork_paid: bool,
    pub(in crate::game) ability_kind: Option<vizier_content_magic::AbilityKind>,
    pub(in crate::game) source_colors: Option<vizier_content_magic::ColorSet>,
    pub(in crate::game) source_controller: Option<PlayerId>,
    pub(in crate::game) target_player: Option<PlayerId>,
    pub(in crate::game) matching_target: Option<ObjectId>,
}
