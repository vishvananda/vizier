use super::special::hash_effect_player;
use super::{CanonicalHasher, hash_effect_recipient, hash_mana_color, hash_number};

pub(super) fn hash_damage_redirection_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount,
            recipient,
            source,
            outcome,
        }) => {
            hash.tag(91);
            match amount {
                crate::DamageReplacementAmount::Next(amount) => {
                    hash.tag(1);
                    hash_number(hash, Some(amount));
                }
                crate::DamageReplacementAmount::All => hash.tag(2),
            }
            hash_effect_recipient(hash, *recipient);
            match source {
                crate::DamageSourceSpec::Any => hash.tag(1),
                crate::DamageSourceSpec::Source => hash.tag(5),
                crate::DamageSourceSpec::Target => hash.tag(7),
                crate::DamageSourceSpec::FlyingCreatures => hash.tag(8),
                crate::DamageSourceSpec::AttackingCreaturesWithoutFlying => hash.tag(10),
                crate::DamageSourceSpec::Chosen { color } => {
                    hash.tag(2);
                    hash.bool(color.is_some());
                    if let Some(color) = color {
                        hash_mana_color(hash, *color);
                    }
                }
                crate::DamageSourceSpec::ChosenColors(mask) => {
                    hash.tag(12);
                    hash.tag(*mask);
                }
                crate::DamageSourceSpec::ChosenPermanentType(permanent_type) => {
                    hash.tag(4);
                    hash.tag(permanent_type.runtime_bit());
                }
                crate::DamageSourceSpec::ChosenUnblockedCreature => hash.tag(3),
                crate::DamageSourceSpec::UnblockedCombatCreatures => hash.tag(6),
                crate::DamageSourceSpec::AttackingCreaturesOfColor(color) => {
                    hash.tag(9);
                    hash_mana_color(hash, *color);
                }
            }
            match outcome {
                crate::DamageReplacementOutcome::RedirectTo(player) => {
                    hash.tag(1);
                    hash_effect_player(hash, *player);
                }
                crate::DamageReplacementOutcome::RedirectToSource => hash.tag(3),
                crate::DamageReplacementOutcome::RedirectToTarget => hash.tag(5),
                crate::DamageReplacementOutcome::RedirectToOpponentChosenTarget => hash.tag(4),
                crate::DamageReplacementOutcome::ReflectToSourceController => {
                    hash.tag(crate::semantic_tag::damage::EFFECT_CHOSEN_SOURCE_DAMAGE_REFLECTION);
                }
            }
        }
        crate::EffectSpec::SourceOwnerLosesHalfLifeRoundedUp => hash.tag(93),
        crate::EffectSpec::PumpPowerByTargetPower { recipient } => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_PUMP_POWER_BY_TARGET_POWER);
            hash_effect_recipient(hash, *recipient);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount,
            recipient,
        }) => {
            hash.tag(crate::semantic_tag::damage::EFFECT_DEAL_DAMAGE);
            hash_number(hash, Some(amount));
            hash_effect_recipient(hash, *recipient);
        }
        crate::EffectSpec::CreateDyingCreatureExileReplacement { recipient } => {
            hash.tag(crate::semantic_tag::damage::EFFECT_DYING_CREATURE_EXILE_REPLACEMENT);
            hash_effect_recipient(hash, *recipient);
        }
        crate::EffectSpec::GainLifeEqualToDamageDealt { recipient, limit } => {
            hash.tag(crate::semantic_tag::damage::EFFECT_GAIN_LIFE_EQUAL_TO_DAMAGE_DEALT);
            hash_effect_recipient(hash, *recipient);
            match limit {
                crate::DamageLifeGainLimit::DamagedRecipientBeforeDamage => hash.tag(1),
                crate::DamageLifeGainLimit::DamagedRecipientAndManaSpentOnVariable(spent) => {
                    hash.tag(2);
                    super::types::hash_mana_kind(hash, *spent);
                }
            }
        }
        _ => return false,
    }
    true
}
