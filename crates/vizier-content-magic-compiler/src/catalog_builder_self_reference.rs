//! Retains printed self-reference wording on typed ability definitions.
#[path = "catalog_builder_meld_reference.rs"]
mod meld_reference;

use crate::{AbilityTrait, CompiledAbility};

pub(super) fn card_name_self_reference_trait(
    ability: &CompiledAbility,
    source_name: &str,
) -> Option<AbilityTrait> {
    if ability.syntax_form == "activated.self_regenerate"
        && matches!(
            ability.spec.effects.as_slice(),
            [crate::EffectSpec::Regenerate {
                recipient: crate::EffectRecipient::Source,
                rider: None,
            }]
        )
        && let Some((_, text)) = ability.source.rsplit_once(": Regenerate ")
        && let Some(reference) = text.strip_suffix('.')
    {
        if reference == source_name {
            return Some(AbilityTrait::CardNameSelfReference);
        }
        if reference == crate::short_card_name(source_name) {
            return Some(AbilityTrait::ShortCardNameSelfReference);
        }
    }
    if let Some(trait_) = activated_damage_reference_trait(ability, source_name) {
        return Some(trait_);
    }
    if let Some(trait_) = meld_reference::printed_trait(ability, source_name) {
        return Some(trait_);
    }
    let event_suffix = match ability.syntax_form.as_str() {
        "trigger.source_entry_or_attack_modal" | "trigger.source_entry_or_attack_role" => {
            Some(("Whenever ", " enters or attacks, "))
        }
        "trigger.source_enters_choose_exile_until_end_step"
        | "trigger.source_enters_target_return"
        | "trigger.source_entry_object_set_eot"
        | "trigger.source_entry_named_conjure"
        | "trigger.source_entry_counted_draw" => Some(("When ", " enters, ")),
        "trigger.source_attack_object_set_eot"
        | "trigger.source_attacks_target_characteristics" => Some(("Whenever ", " attacks, ")),
        "trigger.source_tapped_fixed_token" => Some(("Whenever ", " becomes tapped, ")),
        "trigger.source_leaves_fixed_token" => Some(("When ", " leaves the battlefield, ")),
        "trigger.source_or_nontoken_death_fixed_token" => {
            Some(("Whenever ", " or another nontoken "))
        }
        "trigger.source_death_object_set_eot" => Some(("When ", " dies, ")),
        "trigger.source_combat_damage_player_named_conjure" => {
            Some(("Whenever ", " deals combat damage to a player, "))
        }
        _ => None,
    };
    if let Some((prefix, suffix)) = event_suffix {
        let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(&ability.source);
        cursor.take(prefix).then_some(())?;
        let reference = cursor.take_until(suffix)?;
        if reference == source_name {
            return Some(AbilityTrait::CardNameSelfReference);
        }
        if reference == crate::short_card_name(source_name) {
            return Some(AbilityTrait::ShortCardNameSelfReference);
        }
        return None;
    }
    if ability.syntax_form == "trigger.source_enters_target_cant_block" {
        let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(&ability.source);
        cursor.take("When ").then_some(())?;
        let reference = cursor.take_until(" enters, ")?;
        if reference == source_name {
            return Some(AbilityTrait::CardNameSelfReference);
        }
        return (reference == crate::short_card_name(source_name))
            .then_some(AbilityTrait::ShortCardNameSelfReference);
    }
    if matches!(
        ability.syntax_form.as_str(),
        "activated.convert_source"
            | "activated.remove_counters_mana_convert"
            | "activated.convert_then_adapt"
            | "trigger.convert_parity_token"
            | "trigger.controlled_token_damage_copy_cast_convert"
    ) {
        return crate::compiler_convert::reference_trait(&ability.source, source_name);
    }
    if matches!(
        ability.syntax_form.as_str(),
        "static.conditional_permanent_set_short_named"
            | "static.descend_short_named"
            | "static.power_toughness_equal_to_count_short_named"
            | "trigger.departure_source_counter_short_named"
            | "trigger.step_add_source_counter_short_named"
            | "trigger.controlled_entry_counter_short_named"
            | "static.turn_scoped_source_keyword_short_named"
            | "trigger.life_gain_short_named_source_counter"
            | "activated.put_source_counter_short_named"
            | "trigger.source_or_subtype_entry_short_named"
            | "trigger.source_with_two_other_attackers_short_named"
            | "trigger.source_short_named_venture_into_dungeon"
            | "trigger.other_controlled_creature_entry_short_named"
            | "trigger.source_entry_modal_short_named"
            | "trigger.second_main_tapped_short_named"
    ) {
        return Some(AbilityTrait::ShortCardNameSelfReference);
    }
    let reference = match ability.syntax_form.as_str() {
        "trigger.random_opponent_directed_attack" => {
            let (_, effect) = ability.source.split_once("at random. ")?;
            Some(effect.split_once(" attacks ")?.0)
        }
        "trigger.source_enters_copy_target_spell" => Some(
            ability
                .source
                .strip_prefix("When ")?
                .split_once(" enters, ")?
                .0,
        ),
        _ => None,
    };
    if let Some(reference) = reference {
        if reference == source_name {
            return Some(AbilityTrait::CardNameSelfReference);
        }
        if reference == crate::short_card_name(source_name) {
            return Some(AbilityTrait::ShortCardNameSelfReference);
        }
        return None;
    }
    if ability.syntax_form == "trigger.land_zone_change_damage" {
        let source = ability
            .source
            .split_once(", ")
            .and_then(|(_, effect)| effect.split_once(" deals "))
            .map(|(source, _)| source)?;
        if source
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("this "))
        {
            return None;
        }
        if source.eq_ignore_ascii_case(source_name) {
            return Some(AbilityTrait::CardNameSelfReference);
        }
        let suffix = source_name.get(source.len()..)?;
        return (source_name
            .get(..source.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(source))
            && (suffix.starts_with(", ") || suffix.starts_with(" the ")))
        .then_some(AbilityTrait::ShortCardNameSelfReference);
    }
    let named = match ability.syntax_form.as_str() {
        "spell.teamwork" => ability
            .source
            .strip_prefix(source_name)
            .is_some_and(|tail| tail.starts_with(" deals ")),
        "static.conditional_permanent_set_named"
        | "spell.ordered_gift_phase_named"
        | "static.descend_named"
        | "static.turn_scoped_source_keyword_named"
        | "trigger.departure_source_counter_named"
        | "trigger.step_add_source_counter_named"
        | "trigger.controlled_entry_counter_named"
        | "activated.put_source_counter_named"
        | "activated.gain_control_and_delayed_destroy_on_source_release"
        | "trigger.source_combat_role_pump_by_count"
        | "trigger.life_gain_named_source_counter"
        | "trigger.source_or_subtype_entry_named"
        | "trigger.source_with_two_other_attackers_named"
        | "trigger.source_named_venture_into_dungeon"
        | "trigger.other_controlled_creature_entry_named"
        | "trigger.aura_named_legacy_enters_damage_attached_creature"
        | "trigger.source_entry_modal_named"
        | "trigger.second_main_tapped_named" => true,
        "static.does_not_untap_during_controller_untap_step" => !matches!(
            ability.source.as_str(),
            "This artifact doesn't untap during your untap step."
                | "This creature doesn't untap during your untap step."
        ),
        "trigger.permanent_set_absence_sacrifice_source" => {
            !ability.source.contains("sacrifice this ")
        }
        _ => false,
    };
    named.then_some(AbilityTrait::CardNameSelfReference)
}

fn activated_damage_reference_trait(
    ability: &CompiledAbility,
    source_name: &str,
) -> Option<AbilityTrait> {
    let activation = ability.spec.activation.as_ref()?;
    ability
        .spec
        .effects
        .iter()
        .any(|effect| match effect {
            crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { .. }) => true,
            crate::EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                excluded_subtypes,
                ..
            }) => {
                !excluded_subtypes.is_empty()
                    || activation.loyalty_cost
                        == Some(vizier_content_magic::LoyaltyCost::RemoveChosenX)
            }
            _ => false,
        })
        .then_some(())?;
    let (_, effect) = ability.source.split_once(": ")?;
    let (reference, _) = effect.split_once(" deals ")?;
    if reference == source_name {
        return Some(AbilityTrait::CardNameSelfReference);
    }
    let mut name = crate::compiler_clause_parts::ClauseCursor::new(source_name);
    (name.take(reference) && (name.take(", ") || name.take(" the ")))
        .then_some(AbilityTrait::ShortCardNameSelfReference)
}
