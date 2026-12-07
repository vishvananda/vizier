//! The typed optional pregame battlefield permission (CR 103.6).
use crate::{AbilityAst, AbilityZone, EffectSpec, StaticRuleEffect};

pub(crate) fn begin_game_on_battlefield() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::BeginGameOnBattlefield),
            vec![AbilityZone::Hand],
        ),
        "static.begin_game_on_battlefield",
        "pregame.begin_game_on_battlefield",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

    pub(crate) fn permission_compiles_and_round_trips_without_card_identity() {
        for (name, types) in [
            ("Generic Opening Artifact", "Artifact"),
            ("Generic Opening Enchantment", "Enchantment"),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009801",
                "name":name,"type_line":types,"mana_cost":"{4}","layout":"normal",
                "oracle_text":vizier_content_magic::OPENING_BATTLEFIELD_TEXT})
            .to_string();
            let compiled = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
            assert!(vizier_content_magic::is_opening_battlefield_program(
                &compiled.abilities[0].program
            ));
            assert_eq!(
                compiled.abilities[0].spec.active_zones,
                [crate::AbilityZone::Hand]
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&loaded.catalog).unwrap(),
                vizier_content_magic::OPENING_BATTLEFIELD_TEXT
            );
        }
    }
}
