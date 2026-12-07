use crate::{AbilityAst, AbilityZone, EffectRecipient, EffectSpec, NumberExpr};

pub(crate) fn entry_draw(count: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        super::event_ast::source_zone_change_effect_ast(
            None,
            Some(AbilityZone::Battlefield),
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(i64::from(count)),
                recipient: EffectRecipient::AbilityController,
            }),
        ),
        "trigger.source_enters_draw",
        "trigger.source_enters_draw",
    )
}

/// Canonical source-entry trigger shared by ordinary and conditional effects.
pub(crate) fn source_entry_effects(
    effects: Vec<EffectSpec>,
    targets: Vec<crate::TargetSpec>,
) -> AbilityAst {
    let mut ast = super::source_entry_trigger_ast(None, None, effects);
    let AbilityAst::TriggeredEffects {
        targets: entry_targets,
        ..
    } = &mut ast
    else {
        unreachable!("source entry constructs a triggered ability");
    };
    *entry_targets = targets;
    ast
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{AbilityAst, TriggerEventKind, TriggerSubject};

    pub(crate) fn assert_enters_draw_contract() {
        enters_draw_compiles_and_renders_each_subject_without_card_identity();
    }

    fn enters_draw_compiles_and_renders_each_subject_without_card_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (subject, type_line, stats, prefix) in [
            (
                "creature",
                "Creature — Bear",
                r#", "power":"2", "toughness":"2""#,
                "",
            ),
            ("artifact", "Artifact", "", ""),
            ("Aura", "Enchantment — Aura", "", "Enchant creature\n"),
            ("land", "Land", "", ""),
        ] {
            let oracle = format!("{prefix}When this {subject} enters, draw a card.");
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Entry Draw Source","layout":"normal","type_line":"{type_line}","oracle_text":"{}"{stats}}}"#,
                oracle.replace('\n', "\\n"),
            );
            let compiled = crate::compile_oracle_fixture(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{subject}: {error:?}"));
            let ability = compiled.abilities.last().expect("entry draw");
            assert_eq!(ability.mechanic_id, "trigger.source_enters_draw");
            assert!(matches!(
                &ability.ast,
                AbilityAst::TriggeredEffects { trigger, effects, .. }
                    if trigger.event == TriggerEventKind::ZoneChange
                        && trigger.subject == TriggerSubject::Source
                        && trigger.to_zone == Some(AbilityZone::Battlefield)
                        && effects.as_slice() == [EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                            count: NumberExpr::Constant(1),
                            recipient: EffectRecipient::AbilityController,
                        })]
            ));
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("valid typed ability");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{subject}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
        }
    }
}
