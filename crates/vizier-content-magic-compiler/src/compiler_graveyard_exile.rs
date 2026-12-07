//! Typed source-specific and spell-card graveyard-to-exile replacements.
use crate::{AbilityAst, AbilityZone, EffectSpec, StaticRuleEffect};

pub(crate) fn source_graveyard_exile() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::ExileSourceInsteadOfGraveyard,
            ),
            vec![AbilityZone::Any],
        ),
        "replacement.source_graveyard_exile",
        "zone.source_graveyard_exile",
    )
}

pub(crate) fn instant_or_sorcery_cards() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::ExileInstantOrSorceryCardsInsteadOfGraveyard,
            ),
            vec![AbilityZone::Battlefield],
        ),
        "replacement.graveyard_spell_card_exile",
        "zone.graveyard_spell_card_exile",
    )
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod tests {
    use vizier_content_magic::{StaticRestriction, decode_static_restriction};

    const DRYAD: &str = r#"{"oracle_id":"b8ca5877-ac9e-4b15-8c23-c70f61b01895","name":"Dryad Militant","layout":"normal","mana_cost":"{G/W}","type_line":"Creature — Dryad Soldier","oracle_text":"({G/W} can be paid with either {G} or {W}.)\nIf an instant or sorcery card would be put into a graveyard from anywhere, exile it instead.","power":"2","toughness":"1","keywords":[]}"#;

    #[test]
    fn printed_dryad_militant_roundtrips_as_a_battlefield_spell_card_replacement() {
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(DRYAD, &rules).expect("printed Dryad Militant");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("Dryad has exactly one ability");
        };
        assert_eq!(
            decode_static_restriction(&ability.program),
            Ok(StaticRestriction::ExileInstantOrSorceryCardsInsteadOfGraveyard)
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("typed evidence");
        let bytes = crate::compile_cardpack_artifact(DRYAD, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("roundtrip");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("typed rules text"),
            "If an instant or sorcery card would be put into a graveyard from anywhere, exile it instead."
        );
    }
}
