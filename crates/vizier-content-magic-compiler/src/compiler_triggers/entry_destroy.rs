//! Source entry composes the existing targeted destruction and trigger owners.
use crate::{AbilityAst, EffectRecipient, EffectSpec, TargetSpecPredicate};

pub(crate) fn entry_destroy(
    predicate: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = super::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed: true,
        }],
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        unreachable!("source entry constructor returns a triggered ability");
    };
    targets.push(crate::ability_spec::one(predicate));
    (
        ast,
        "trigger.source_enters_destroy_target",
        "trigger.source_enters_destroy_target",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        AbilityZone, PermanentType, TargetSpecPredicate, TriggerEventKind, TriggerSubject,
    };

    pub(crate) fn entry_destroy_preserves_target_and_source_axes() {
        for (noun, kind) in [
            ("artifact", PermanentType::Artifact),
            ("creature", PermanentType::Creature),
            ("enchantment", PermanentType::Enchantment),
        ] {
            let text = format!("When this creature enters, destroy target {noun}.");
            let card = crate::compiler_activated_tests::compile_activation_fixture(
                &text,
                "Creature — Ape",
            );
            let ability = &card.abilities[0];
            let trigger = ability.spec.trigger.as_ref().expect("entry trigger");
            assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
            assert_eq!(trigger.subject, TriggerSubject::Source);
            assert_eq!(trigger.from_zone, None);
            assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
            assert_eq!(
                ability.spec.targets,
                [crate::ability_spec::one(
                    TargetSpecPredicate::PermanentTypes(vec![kind])
                )]
            );
            assert_eq!(
                ability.spec.effects,
                [EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                }]
            );
        }
    }

    pub(crate) fn entry_destroy_compiles_and_renders_without_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let oracle = "When this creature enters, destroy target artifact.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000004711",
            "name": "Generic Entry Breaker", "layout": "normal",
            "mana_cost": "{G}", "type_line": "Creature — Ape",
            "oracle_text": oracle, "power": "1", "toughness": "3"
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed shape");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
    }
}
