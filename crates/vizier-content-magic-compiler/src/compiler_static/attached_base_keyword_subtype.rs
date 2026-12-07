use super::ParsedClause;
use crate::{CardTypeChangeMode, StaticPermanentEffect};

pub(crate) fn base_keyword_subtype(
    selector: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
    keyword: crate::GrantedKeyword,
    subtype: &str,
) -> Vec<ParsedClause> {
    vec![
        super::change_types(
            selector.clone(),
            Vec::new(),
            Some(subtype.to_owned()),
            CardTypeChangeMode::RetainExisting,
        ),
        super::selected_characteristics(
            selector.clone(),
            vec![StaticPermanentEffect::SetBasePowerToughness { power, toughness }],
        ),
        super::selected_characteristics(
            selector,
            vec![StaticPermanentEffect::GrantKeyword(keyword)],
        ),
    ]
}

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::generic_assassin_aura_compiles_and_renders_all_three_characteristic_changes();
}

#[cfg(test)]
pub(super) mod tests {
    pub(super) fn generic_assassin_aura_compiles_and_renders_all_three_characteristic_changes() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009342","name":"Generic Assassin Aura","layout":"normal","mana_cost":"{3}{U}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.\nEnchanted creature has base power and toughness 1/1, has deathtouch, and is an Assassin in addition to its other types.","keywords":["Enchant"]}"#;
        let row: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(render_card(source), row["oracle_text"].as_str().unwrap());
        let mut varied = row;
        varied["name"] = "Independent Characteristic Aura".into();
        varied["oracle_text"] = varied["oracle_text"]
            .as_str()
            .unwrap()
            .replace(
                "1/1, has deathtouch, and is an Assassin",
                "2/3, has flying, and is a Wall",
            )
            .into();
        assert_eq!(
            render_card(&varied.to_string()),
            varied["oracle_text"].as_str().unwrap()
        );
    }

    fn render_card(source: &str) -> String {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("generic Assassin Aura");
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let text = report.plain_text(&loaded.catalog).expect("rendered text");
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        text
    }
}
