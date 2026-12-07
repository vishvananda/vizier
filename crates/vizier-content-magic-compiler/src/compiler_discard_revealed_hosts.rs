//! Existing activation and entry-trigger envelopes around the shared discard rule.
use crate::{AbilityAst, TargetSpecPredicate};

pub(crate) fn activation(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    (ast, _, mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = ast else {
        return None;
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: spell.targets,
            mode_choice: None,
            effects: spell.effects,
            duration: None,
        },
        "activated.revealed_nonland_discard",
        mechanic,
    ))
}

pub(super) fn source_entry(
    spell: crate::SpellEffectSpec,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        Some(TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ])),
        spell.effects,
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        unreachable!("source entry constructor returns a triggered ability");
    };
    *targets = spell.targets;
    (
        ast,
        "trigger.source_enters_revealed_nonland_discard",
        mechanic,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn a_modal_spell_reuses_the_same_discard_lowering() {
        let source=serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009992","name":"Generic Modal Discard","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Choose one —\n• Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.\n• Draw a card."}).to_string();
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        assert!(compiled.abilities[0].spec.mode_choice.is_some());
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert!(
            crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .is_complete()
        );
    }
    pub(crate) fn ability_hosts_share_the_discard_primitive_and_render_their_costs_and_trigger() {
        let clause = "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.";
        for text in [
            format!(
                "{{1}}{{B}}, {{T}}, Sacrifice this creature: {clause} Activate only as a sorcery."
            ),
            format!("When this creature enters, target {}", {
                clause.strip_prefix("Target ").expect("targeted discard")
            }),
        ] {
            let source=serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009991","name":"Generic Discard Host","layout":"normal","mana_cost":"{0}","type_line":"Creature", "power":"1","toughness":"1","oracle_text":text}).to_string();
            let ruleset = crate::default_ruleset().unwrap();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            assert!(matches!(
                compiled.abilities[0].spec.effects.as_slice(),
                [crate::EffectSpec::Primitive(
                    crate::EffectPrimitive::RevealHandAndChooseDiscard { .. }
                )]
            ));
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}
