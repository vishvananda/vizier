//! Static spell restrictions whose Oracle subjects are a spell or its opponents.

use crate::{AbilityAst, AbilityZone, EffectSpec, StaticRuleEffect};

pub(super) fn opponents_bounded(bound: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::OpponentsCantCastSpellsWithManaValueAtMost(bound),
            ),
            vec![AbilityZone::Battlefield],
        ),
        "static.opponents_bounded_spell_prohibition",
        "casting.opponents_bounded_spell_prohibition",
    )
}

pub(super) fn opponents_turn() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::OpponentsCantCastSpellsDuringControllersTurn,
            ),
            vec![AbilityZone::Battlefield],
        ),
        "static.opponents_cant_cast_during_turn",
        "casting.opponents_turn_prohibition",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };
    use vizier_rules::RestrictionKind;

    pub(crate) fn assert_dromoka_clauses_lower_to_separate_restrictions() {
        let source = r#"{"oracle_id":"82cdd612-3322-4372-810f-1ff106ea8e6a","name":"Dragonlord Dromoka","layout":"normal","mana_cost":"{4}{G}{W}","type_line":"Legendary Creature — Elder Dragon","oracle_text":"This spell can't be countered.\nFlying, lifelink\nYour opponents can't cast spells during your turn.","power":"5","toughness":"7","keywords":["Flying","Lifelink"]}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(source, &ruleset).expect("compile");
        let restrictions = compiled
            .abilities
            .iter()
            .filter_map(|ability| {
                ability
                    .program
                    .operations
                    .iter()
                    .find_map(|operation| match operation {
                        vizier_rules::Operation::EmitRestriction { kind, .. } => Some(*kind),
                        _ => None,
                    })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            restrictions,
            [
                RestrictionKind::SpellCantBeCountered,
                RestrictionKind::OpponentsCantCastSpellsDuringControllersTurn
            ]
        );
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let renderer = RulesTextRenderer::new(&catalog, ReminderPolicy::None);
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        let expected = "This spell can't be countered.\nFlying, lifelink\nYour opponents can't cast spells during your turn.";
        let canonical = renderer.render_card(card.id);
        assert!(canonical.is_complete(), "{:?}", canonical.errors);
        assert_eq!(
            canonical.plain_text(&catalog).expect("canonical text"),
            expected
        );
        let current = renderer.render_current(face.name, &face.abilities, &card.keywords, &[]);
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(
            current.plain_text(&catalog).expect("current text"),
            expected
        );
    }
}
