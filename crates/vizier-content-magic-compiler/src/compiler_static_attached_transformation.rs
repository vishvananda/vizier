use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, StaticPermanentEffect,
};
use vizier_rules::{ContributionKind, Operation, Program, Register, ValueType};

pub(crate) fn attached_with_ability(
    selector: crate::StaticPermanentSelector,
    card_type: crate::PermanentType,
    subtype: Option<String>,
    colorless: bool,
    (granted, granted_syntax, granted_mechanic): (AbilityAst, &'static str, &'static str),
) -> (AbilityAst, &'static str, &'static str) {
    let mut transformations = vec![StaticPermanentEffect::ChangeCardTypes {
        card_types: vec![card_type],
        subtype,
        type_change: crate::CardTypeChangeMode::Replace,
    }];
    if colorless {
        transformations.push(StaticPermanentEffect::SetColors(Vec::new()));
    }
    transformations.push(StaticPermanentEffect::RemoveAllAbilities);
    (
        AbilityAst::StaticEffects {
            active_zones: vec![crate::AbilityZone::Battlefield],
            effects: vec![
                EffectSpec::StaticSelectedPermanentEffects {
                    selector,
                    effects: transformations,
                },
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::AttachedObject,
                    granted: Box::new(granted),
                    granted_syntax,
                    granted_mechanic,
                    granted_ability_ordinal: 0,
                },
            ],
            duration: Some(crate::EffectDuration::WhileSource),
        },
        "static.attached_transformation_with_ability",
        "continuous.attached_transformation_with_ability",
    )
}

pub(crate) fn lower_composed(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Static {
        return None;
    }
    let [
        EffectSpec::StaticSelectedPermanentEffects { selector, effects },
        EffectSpec::GiveAbility {
            recipient: EffectRecipient::AttachedObject,
            granted_ability_ordinal,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if selector.object_relation != crate::StaticObjectRelation::AttachedToSource {
        return None;
    }
    let mut program =
        crate::compiler_static_selected::static_selected_permanent_effects_program(effects);
    program.operations.pop();
    let next = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ConstInt { out, .. } | Operation::ConstBool { out, .. } => Some(out.index),
            _ => None,
        })
        .max()
        .map_or(Some(0), |index| index.checked_add(1))?;
    let ordinal = Register::new(next, ValueType::Int);
    let condition = Register::new(next.checked_add(1)?, ValueType::Bool);
    program.operations.extend([
        Operation::ConstInt {
            out: ordinal,
            value: i64::from(*granted_ability_ordinal),
        },
        Operation::ConstBool {
            out: condition,
            value: false,
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantAbility,
            inputs: vec![ordinal, condition],
        },
        Operation::Return,
    ]);
    Some(program)
}

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    assigned_tests::imprisoned_moon_oracle_text_compiles_through_generic_owners();
    tests::compiles_and_renders_attached_replacement_and_split_second();
    treasure_tests::compiles_and_renders_minimus_treasure_transformation();
}

#[cfg(test)]
#[path = "compiler_static_attached_transformation_assigned_tests.rs"]
mod assigned_tests;

#[cfg(test)]
mod tests {
    pub(super) fn compiles_and_renders_attached_replacement_and_split_second() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000902", "name": "Generic Clue Transformation", "layout": "normal",
            "type_line": "Enchantment — Aura", "mana_cost": "{U}{U}", "keywords": ["Enchant", "Split second"],
            "oracle_text": "Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nEnchant creature, planeswalker, or Clue\nEnchanted permanent is a colorless Clue artifact with \"{2}, Sacrifice this artifact: Draw a card\" and loses all other abilities. (It's no longer a creature or planeswalker.)",
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &rules).expect("compile");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "Split second\nEnchant creature, planeswalker, or Clue\nEnchanted permanent is a colorless Clue artifact with \"{2}, Sacrifice this artifact: Draw a card\" and loses all other abilities."
        );
    }
}

#[cfg(test)]
#[path = "compiler_static_attached_transformation_treasure_tests.rs"]
mod treasure_tests;
