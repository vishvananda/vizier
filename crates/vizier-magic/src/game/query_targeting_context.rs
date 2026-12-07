//! Targeting facts carried across choices and resolution.

use vizier_core::{ObjectId, PlayerId};

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::game) enum TargetObservation {
    #[default]
    None,
    Damage(PlayerId, i64),
    DefendingPlayer(Option<PlayerId>),
    AttachedAttacker(Option<ObjectId>),
}

impl TargetObservation {
    pub(in crate::game) fn for_ability(
        ability: &vizier_content_magic::AbilityDefinition,
        captured: &[crate::state::TypedValue],
    ) -> Self {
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
            Self::None | Self::DefendingPlayer(_) | Self::AttachedAttacker(_) => None,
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
