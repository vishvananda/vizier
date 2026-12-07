use crate::{
    AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

#[cfg(test)]
#[path = "compiler_aura_attached_aura.rs"]
pub(crate) mod attached_aura;
#[cfg(test)]
#[path = "compiler_aura_enchant_characteristics.rs"]
pub(crate) mod characteristics;
#[cfg(test)]
#[path = "compiler_aura_color_or.rs"]
mod color_or;
#[cfg(test)]
#[path = "compiler_aura_creature_planeswalker.rs"]
mod creature_planeswalker;
#[cfg(test)]
#[path = "compiler_aura_extra.rs"]
mod extra;
#[cfg(test)]
#[path = "compiler_aura_flying_restriction.rs"]
mod flying_restriction;
#[cfg(test)]
#[path = "compiler_aura_mana_value.rs"]
mod mana_value;
#[cfg(test)]
#[path = "compiler_aura_opponent.rs"]
mod opponent;
#[cfg(test)]
#[path = "compiler_aura_enchant_power.rs"]
pub(crate) mod power;
#[cfg(test)]
#[path = "compiler_aura_subtype_controller.rs"]
mod subtype_controller;
#[path = "compiler_aura_supertype_controller.rs"]
mod supertype_controller;
#[cfg(feature = "oracle-grammar")]
pub(crate) use supertype_controller::basic_land_you_control_target;

#[cfg(test)]
pub(crate) fn assert_color_or_aura_support() {
    color_or::assert_support();
}

#[cfg(test)]
fn compile_aura_fixture(text: &str) -> crate::CompiledCard {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000a46",
        "name": "Generic Enchant Fixture",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "mana_cost": "{2}",
        "oracle_text": text,
        "keywords": ["Enchant"],
    });
    let ruleset = crate::default_ruleset().expect("ruleset");
    crate::compile_oracle_fixture(&source.to_string(), &ruleset)
        .unwrap_or_else(|coverage| panic!("compile {text}: {:?}", coverage.diagnostics))
}

#[cfg(test)]
pub(crate) fn compile_enchant_fixture(text: &str) -> crate::CompiledAbility {
    let mut card = compile_aura_fixture(text);
    assert_eq!(card.abilities.len(), 1, "{text}");
    card.abilities.pop().expect("Aura attachment ability")
}

#[cfg(test)]
pub(crate) fn compile_attached_fixture(enchant: &str, clause: &str) -> crate::CompiledAbility {
    let mut card = compile_aura_fixture(&format!("Enchant {enchant}\n{clause}"));
    assert_eq!(card.abilities.len(), 2, "{clause}");
    card.abilities.pop().expect("attached ability")
}

pub(super) fn aura(predicate: TargetSpecPredicate) -> AbilityAst {
    spell_effects(vec![one(predicate)], vec![EffectSpec::AuraAttachment], None)
}

/// Words that say what a creature is doing, never what it is: "Attacking creatures get -1/-0." names the
/// attacking creatures, and reading it as a subtype anthem registered "Attacking" as a creature type, which
/// renumbered every subtype in the catalog (text-form dry run, 2026-10-16).
pub(super) const STATUS_WORDS: [&str; 4] = ["Attacking", "Blocking", "Tapped", "Untapped"];

pub(super) fn is_subtype_name(value: &str) -> bool {
    value.chars().next().is_some_and(char::is_uppercase)
        && value.split(' ').all(|word| {
            !word.is_empty()
                && !STATUS_WORDS.contains(&word)
                && word
                    .chars()
                    .all(|character| character.is_alphabetic() || character == '-')
        })
}

pub(super) fn tribal_selector(
    subtype: &str,
    creatures_only: bool,
) -> crate::StaticPermanentSelector {
    crate::StaticPermanentSelector {
        permanent_types: if creatures_only {
            vec![PermanentType::Creature]
        } else {
            PermanentType::ALL.to_vec()
        },
        excluded_permanent_types: Vec::new(),
        subtypes: vec![subtype.to_owned()],
        supertype: None,
        color: None,
        color_negated: false,
        controller: crate::StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::OtherThanSource,
    }
}

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    creature_planeswalker::tests::enchant_creature_or_planeswalker_you_control_has_a_typed_controller_target();
    opponent::tests::opponent_aura_targets_an_opponent_player();
    crate::compiler_aura_packet::assert_packet_contracts();
    crate::compiler_aura_noncommander::noncommander_aura_target_builds_and_renders_from_typed_oracle();
    crate::compiler_aura_owner_bound_evasion::attached_power_and_owner_bound_evasion_compile_as_typed_effects();
    assigned_tests::enchant_type_unions_compile_to_typed_disjunctions();
    assigned_tests::leyline_immersion_oracle_text_compiles_and_renders();
    assigned_tests::attached_type_conditions_round_trip_the_complete_oracle_text();
    characteristics::tests::enchant_legendary_creature_requires_both_typed_characteristics();
    crate::compiler_token::assert_source_power_contracts();
    flying_restriction::tests::enchant_creature_without_flying_keeps_the_exclusion_in_the_typed_target();
    crate::compiler_permanent_condition::attached_controller::tests::lonely_attached_creature_gains_intimidate_while_its_controller_has_no_other_creatures();
    crate::compiler_count_scaled::attached::tests::quag_sickness_oracle_line_compiles_to_supported_typed_content();
    crate::compiler_count_scaled::attached::tests::supported_aura_compositions_round_trip_without_source_identity();
    mana_value::assert_packet_contracts();
    extra::assert_packet_contracts();
    subtype_controller::assert_packet_contracts();
}

#[cfg(test)]
#[path = "compiler_aura_status_word_tests.rs"]
mod status_word_tests;

#[cfg(test)]
#[path = "compiler_aura_assigned_tests.rs"]
mod assigned_tests;
