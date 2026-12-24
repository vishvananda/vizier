use crate::{EffectDuration, EffectRecipient, EffectSpec};
#[path = "compiler_activated_additional_cost.rs"]
pub(crate) mod additional_cost;
#[path = "compiler_activated_attached_attack.rs"]
pub(crate) mod attached_attack;
#[cfg(test)]
#[path = "compiler_activated_attached_effect.rs"]
pub(crate) mod attached_effect;
#[cfg(test)]
#[path = "compiler_activated_attached_effect_tests.rs"]
mod attached_effect_tests;
#[path = "compiler_activated_attached_land_animation.rs"]
#[cfg(test)]
pub(crate) mod attached_land_animation;
#[cfg(test)]
#[path = "compiler_activated_attached_return.rs"]
pub(crate) mod attached_return;
#[cfg(test)]
#[path = "compiler_activated_attachment.rs"]
mod attachment;
#[path = "compiler_activated_aura.rs"]
pub(crate) mod aura;
#[cfg(test)]
#[path = "compiler_activated_aura_attached.rs"]
mod aura_attached;
#[cfg(test)]
#[path = "compiler_activated_aura_attached_damage.rs"]
pub(crate) mod aura_attached_damage;
#[cfg(test)]
#[path = "compiler_activated_aura_intrinsics.rs"]
mod aura_intrinsics;
#[cfg(test)]
#[path = "compiler_activated_bloodrush.rs"]
pub(crate) mod bloodrush;
#[cfg(test)]
#[path = "compiler_activated_channel.rs"]
pub(crate) mod channel;
#[cfg(test)]
#[path = "compiler_activated_cohort.rs"]
pub(crate) mod cohort;
#[path = "compiler_activated_copy_target.rs"]
mod copy_target;
#[path = "compiler_activated_creature_count_pump.rs"]
pub(crate) mod creature_count_pump;
#[path = "compiler_activated_cycling.rs"]
pub(crate) mod cycling;
#[path = "compiler_activated_eternalize.rs"]
pub(crate) mod eternalize;
#[path = "compiler_activated_hand.rs"]
pub(crate) mod hand;
#[path = "compiler_activated_reinforce.rs"]
pub(crate) mod reinforce;
#[path = "compiler_activated_scavenge.rs"]
pub(crate) mod scavenge;
#[path = "compiler_activated_transmute.rs"]
pub(crate) mod transmute;
#[path = "compiler_activated_typecycling.rs"]
pub(crate) mod typecycling;
#[path = "compiler_activated_unearth.rs"]
pub(crate) mod unearth;
pub(super) use additional_cost::lower_conditional_damage as lower_additional_cost_effects;
pub(super) use additional_cost::lower_sacrifice_creature_counter_subtype_bonus;
#[path = "compiler_activated_counter_targets.rs"]
pub(crate) mod counter_targets;
#[path = "compiler_activated_effects.rs"]
pub(crate) mod effects;
#[cfg(test)]
#[path = "compiler_activated_forecast.rs"]
pub(crate) mod forecast;
#[path = "compiler_activated_loyalty.rs"]
pub(crate) mod loyalty;
#[cfg(test)]
#[path = "compiler_activated_power_target_damage.rs"]
pub(crate) mod power_target_damage;
#[cfg(test)]
#[path = "compiler_activated_renew.rs"]
pub(crate) mod renew;
#[path = "compiler_activated_source_return.rs"]
pub(super) mod source_return;
#[cfg(test)]
#[path = "compiler_activated_tap_mana.rs"]
pub(crate) mod tap_mana;
#[path = "compiler_activated_target_block_restriction.rs"]
pub(crate) mod target_block_restriction;
#[path = "compiler_activated_token_copy.rs"]
pub(crate) mod token_copy;
#[path = "compiler_activated_transform.rs"]
pub(crate) mod transform;
pub(super) use crate::compiler_activation_mana::parse_mana_symbol;

include!("compiler_activated_lower_effect.rs");

include!("compiler_activated_card_extensions.rs");

#[path = "compiler_activated_object_set_pump.rs"]
pub(crate) mod object_set_pump;

#[cfg(test)]
#[path = "compiler_activated_attached_pump.rs"]
mod attached_pump;
#[path = "compiler_activated_self_characteristics.rs"]
pub(crate) mod self_characteristics;
pub(super) use self_characteristics::lower_self_keyword_next_untap_and_tap;
#[cfg(test)]
#[path = "compiler_activated_self_keyword.rs"]
mod self_keyword;

include!("compiler_activated_contracts.rs");
