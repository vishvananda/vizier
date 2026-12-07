use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};
use vizier_rules::CapturedRuleKind;

#[cfg(test)]
#[path = "compiler_activated_target_block_restriction_cost_tests.rs"]
pub(crate) mod cost_tests;

pub(crate) fn block_restriction(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    only_source: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let (rule, syntax, mechanic) = if only_source {
        (
            CapturedRuleKind::CantBlockSource,
            "activated.target_cant_block_source_eot",
            "combat.target_cannot_block_source_until_end_of_turn",
        )
    } else {
        (
            CapturedRuleKind::CantBlock,
            "activated.target_creature_cant_block_this_turn",
            "combat.activated_cant_block_until_end_of_turn",
        )
    };
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )],
            mode_choice: None,
            effects: vec![EffectSpec::CreateRuleEffect {
                rule,
                recipient: EffectRecipient::Target,
                duration: EffectDuration::UntilEndOfTurn,
            }],
            duration: only_source.then_some(EffectDuration::UntilEndOfTurn),
        },
        syntax,
        mechanic,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{PermanentType, TargetSpecPredicate};

    fn general_block_restrictions_preserve_additional_costs_and_round_trip() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008704",
            "name": "Generic Sacrifice Blocking Restriction",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Creature — Ogre",
            "power": "3",
            "toughness": "3",
            "oracle_text": "{R}, Sacrifice an artifact: Target creature can't block this turn.",
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }

    pub(crate) fn compiles_target_creature_cant_block_the_ability_source() {
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "{2}{R}: Target creature can't block this creature this turn.",
            "Creature — Ogre",
        );
        let ability = &compiled.abilities[0];
        let AbilityAst::ActivatedEffects {
            targets,
            effects,
            duration,
            ..
        } = &ability.ast
        else {
            panic!("expected an activated ability");
        };
        assert_eq!(targets.len(), 1);
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::CreateRuleEffect {
                rule: CapturedRuleKind::CantBlockSource,
                recipient: EffectRecipient::Target,
                duration: EffectDuration::UntilEndOfTurn,
            }]
        ));
    }

    pub(crate) fn targeted_activated_block_restriction_is_typed_and_renderable() {
        general_block_restrictions_preserve_additional_costs_and_round_trip();
        cost_tests::general_target_block_restriction_preserves_discard_activation_cost();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008703",
            "name": "Generic Blocking Hex",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant land\nEnchanted land has \"{T}: Target creature can't block this turn.\"",
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);

        let compiled = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
            .expect("blocking restriction");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("granted activation");
        let AbilityAst::ActivatedEffects {
            activation,
            targets,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("activated effects");
        };
        assert!(activation.taps_source);
        assert_eq!(
            targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::CantBlock,
                recipient: EffectRecipient::Target,
                duration: EffectDuration::UntilEndOfTurn,
            }]
        );
    }
}
