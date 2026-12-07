use crate::{AbilityKind, default_ruleset};

pub(crate) fn verdant_embrace_compiles_its_granted_upkeep_token_trigger() {
    let source = r#"{"oracle_id":"f0bbd988-50b7-476c-9183-dfabd4a95079","name":"Verdant Embrace","layout":"normal","mana_cost":"{3}{G}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/+3 and has \"At the beginning of each upkeep, create a 1/1 green Saproling creature token.\"","keywords":["Enchant"]}"#;
    crate::compiler::assert_packet_artifact_round_trip(source);
    let compiled =
        crate::compile_oracle_fixture(source, &default_ruleset().expect("default ruleset"))
            .expect("Verdant Embrace compiles");
    assert!(compiled.abilities.iter().any(|ability| {
        ability.spec.kind == AbilityKind::Triggered
            && ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.step == Some(crate::TriggerStep::Upkeep)
                    && trigger.controller_scope == crate::TriggerControllerScope::Any
            })
            && matches!(
                ability.spec.effects.as_slice(),
                [crate::EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(1),
                    token,
                }] if token.subtypes == ["Saproling"]
            )
            && ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CreateToken,
                        ..
                    }
                )
            })
    }));
}

pub(crate) fn animal_friend_compiles_its_attack_token_and_attachment_counter_trigger() {
    let source = r#"{"oracle_id":"ae4249de-1b8c-4b15-8960-180557a15065","name":"Animal Friend","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"Whenever this creature attacks, create a 1/1 green Squirrel creature token. Put a +1/+1 counter on that token for each Aura and Equipment attached to this creature other than Animal Friend.\"","keywords":["Enchant"]}"#;
    crate::compiler::assert_packet_artifact_round_trip(source);
    let compiled =
        crate::compile_oracle_fixture(source, &default_ruleset().expect("default ruleset"))
            .expect("Animal Friend compiles");
    assert!(compiled.abilities.iter().any(|ability| {
        ability.spec.kind == AbilityKind::Triggered
            && ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateTokenWithAttachmentCounters,
                        ..
                    }
                )
            })
    }));
}

pub(crate) fn assert_packet_contracts() {
    crate::compiler_granted_aura_trigger_tests::verdant_embrace_compiles_its_granted_upkeep_token_trigger();
    crate::compiler_granted_aura_trigger_tests::animal_friend_compiles_its_attack_token_and_attachment_counter_trigger();
    crate::compiler_triggers::attached_upkeep_sacrifice_token::tests::parasitic_implant_oracle_text_compiles_to_the_composed_trigger();
    crate::compiler_triggers::aura_entry_tap_token::tests::sleep_with_the_fishes_compiles_all_three_clauses();
}
