use crate::{AbilityAst, EffectRecipient, EffectSpec};

pub(crate) fn append_restriction_draw(
    (mut ast, _, _): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        return None;
    };
    if !matches!(
        spell.effects.as_slice(),
        [EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::CantBlock,
            recipient: EffectRecipient::Target,
            duration: crate::EffectDuration::UntilEndOfTurn,
        } | EffectSpec::CantBeRegeneratedUntilEndOfTurn]
    ) {
        return None;
    }
    spell.duration = Some(crate::EffectDuration::UntilEndOfTurn);
    spell
        .effects
        .push(crate::compiler_schedule::delayed_draw_effect());
    Some((
        ast,
        "spell.target_restriction_and_delayed_draw",
        "effects.ordered",
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ReminderPolicy, RulesTextRenderer};

    pub(crate) fn assert_delayed_draw_support() {
        crate::compiler_delayed_draw_all_tests::assigned_all_cards_compile_and_render();
        assigned_cards_compile_and_render_from_oracle_text();
    }

    fn assigned_cards_compile_and_render_from_oracle_text() {
        for (source, expected) in [
            (
                r#"{"oracle_id":"857f9a8d-ba77-4afd-922d-994f66e478ef","name":"Pyknite","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Ouphe","oracle_text":"When this creature enters, draw a card at the beginning of the next turn's upkeep.","power":"1","toughness":"1"}"#,
                "When this creature enters, draw a card at the beginning of the next turn's upkeep.",
            ),
            (
                r#"{"oracle_id":"20c7630d-a97f-4f09-9ec5-b7a1739107de","name":"Krovikan Fetish","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, draw a card at the beginning of the next turn's upkeep.\nEnchanted creature gets +1/+1.","keywords":["Enchant"]}"#,
                "Enchant creature\nWhen this Aura enters, draw a card at the beginning of the next turn's upkeep.\nEnchanted creature gets +1/+1.",
            ),
            (
                r#"{"oracle_id":"0ce01e24-42db-42db-9ba2-38f653383991","name":"Gravebind","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"Target creature can't be regenerated this turn.\nDraw a card at the beginning of the next turn's upkeep."}"#,
                "Target creature can't be regenerated this turn.\nDraw a card at the beginning of the next turn's upkeep.",
            ),
            (
                r#"{"oracle_id":"e98429a7-a83f-4b69-afad-9eb68b09e38e","name":"Panic","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Cast this spell only during combat before blockers are declared.\nTarget creature can't block this turn.\nDraw a card at the beginning of the next turn's upkeep."}"#,
                "Cast this spell only during combat before blockers are declared.\nTarget creature can't block this turn.\nDraw a card at the beginning of the next turn's upkeep.",
            ),
        ] {
            let base = crate::default_ruleset().expect("ruleset");
            let card = crate::compile_oracle_fixture(source, &base).expect("assigned card");
            let scheduled = card
                .abilities
                .iter()
                .find(|ability| {
                    ability
                        .spec
                        .effects
                        .iter()
                        .any(|effect| matches!(effect, EffectSpec::ScheduleEffect { .. }))
                })
                .expect("delayed draw belongs to a compiled ability");
            if expected.starts_with("When") || expected.starts_with("Enchant") {
                let trigger = scheduled
                    .spec
                    .trigger
                    .as_ref()
                    .expect("source entry trigger");
                assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
                assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
            } else {
                assert_eq!(scheduled.spec.effects.len(), 2);
            }
            let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&card))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{source}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
        }
    }
}
