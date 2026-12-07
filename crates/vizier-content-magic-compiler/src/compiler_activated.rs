use crate::ability_spec::activated_effects;
use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, ManaCostExpr, NumberExpr,
    TargetSpecPredicate,
};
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
#[path = "compiler_activated_base_power_toughness.rs"]
pub(crate) mod base_power_toughness;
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
#[path = "compiler_activated_boast.rs"]
pub(crate) mod boast;
#[path = "compiler_activated_composed.rs"]
pub(crate) mod composed;
#[path = "compiler_activated_counter_targets.rs"]
pub(crate) mod counter_targets;
#[path = "compiler_activated_effects.rs"]
pub(crate) mod effects;
#[cfg(test)]
#[path = "compiler_activated_forecast.rs"]
pub(crate) mod forecast;
#[path = "compiler_activated_land_animation.rs"]
pub(crate) mod land_animation;
#[path = "compiler_activated_loyalty.rs"]
pub(crate) mod loyalty;
#[cfg(test)]
#[path = "compiler_activated_power_target_damage.rs"]
pub(crate) mod power_target_damage;
#[cfg(test)]
#[path = "compiler_activated_renew.rs"]
pub(crate) mod renew;
#[path = "compiler_activated_schedule.rs"]
pub(crate) mod schedule;
#[path = "compiler_activated_source_return.rs"]
pub(super) mod source_return;
#[cfg(test)]
#[path = "compiler_activated_tap_mana.rs"]
pub(crate) mod tap_mana;
#[path = "compiler_activated_target_block_restriction.rs"]
pub(crate) mod target_block_restriction;
#[cfg(feature = "oracle-grammar")]
pub(crate) use constraints::low_power_unblockable;
#[path = "compiler_activated_threshold.rs"]
pub(crate) mod threshold;
#[path = "compiler_activated_token_copy.rs"]
pub(crate) mod token_copy;
#[path = "compiler_activated_transform.rs"]
pub(crate) mod transform;
pub(super) use crate::compiler_activation_mana::parse_mana_symbol;

pub(crate) fn mana_and_source_counter(
    mana_cost: Option<crate::ManaCostExpr>,
    taps_source: bool,
    sacrifices_source: bool,
    colors: Vec<crate::ManaColor>,
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::ability_spec::mana_ability(
        mana_cost,
        taps_source,
        sacrifices_source,
        colors,
        1,
        true,
    );
    let AbilityAst::ActivatedEffects { effects, .. } = &mut ast else {
        unreachable!("mana ability builder returns an activated ability")
    };
    effects.push(EffectSpec::ChangeSourceCounters {
        counter,
        amount: crate::ResolutionNumberExpression::Constant(1),
        maximum: None,
    });
    (
        ast,
        "activated.tap_add_mana_and_source_counter",
        "mana.add_and_change_source_counter",
    )
}

pub(super) fn exile_top_face_down_until_next_end(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::LibraryTop(
                crate::LibraryTopAction::ExileFaceDownToHandAtNextEndStep,
            )],
            duration: None,
        },
        "activated.exile_top_card_face_down_until_next_end_step",
        "zone.exile_top_card_face_down_until_next_end_step",
    )
}

pub(crate) fn untap_and_prevent_combat_damage(
    activation: crate::ActivationSpec,
    controller: crate::TargetSpecControllerRelation,
    uses_pronoun: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![crate::PermanentType::Creature],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller,
                    owner: crate::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: Some(true),
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
            )],
            mode_choice: None,
            effects: combat_untap_effects(),
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.ordered_effects",
        if uses_pronoun {
            "damage.prevention.combat_to_and_by_target_it"
        } else {
            "damage.prevention.combat_to_and_by_target"
        },
    )
}

pub(crate) fn combat_untap_effects() -> Vec<EffectSpec> {
    vec![
        EffectSpec::SetTapped {
            tapped: false,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::All,
            subject: crate::DamagePreventionSubject::ToAndBy(EffectRecipient::Target),
            source: crate::DamageSourceSpec::Any,
            kind: crate::PreventedDamageKind::Combat,
            rider: crate::DamagePreventionRider::None,
        }),
    ]
}

include!("compiler_activated_lower_effect.rs");

include!("compiler_activated_card_extensions.rs");
include!("compiler_activated_extended.rs");

#[path = "compiler_activated_constraints.rs"]
mod constraints;
#[cfg(feature = "oracle-grammar")]
pub(crate) use constraints::damage_protection_and_exile;

#[path = "compiler_activated_combat_payment.rs"]
pub(crate) mod combat_payment;
#[path = "compiler_granted_upkeep.rs"]
pub(crate) mod granted_upkeep;
#[path = "compiler_activated_object_set_pump.rs"]
pub(crate) mod object_set_pump;
#[path = "compiler_activated_text_change.rs"]
pub(crate) mod text_change;

#[cfg(test)]
#[path = "compiler_activated_attached_pump.rs"]
mod attached_pump;
#[path = "compiler_activated_card_name.rs"]
pub(crate) mod card_name;
#[path = "compiler_activated_self_characteristics.rs"]
pub(crate) mod self_characteristics;
pub(super) use self_characteristics::lower_self_keyword_next_untap_and_tap;
#[cfg(test)]
#[path = "compiler_activated_self_keyword.rs"]
mod self_keyword;

include!("compiler_activated_contracts.rs");
