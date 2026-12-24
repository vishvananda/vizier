use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

const RETURN: &str =
    "When this Aura is put into a graveyard from the battlefield, return it to its owner's hand.";

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f180",
        "name": "Generic Returning Aura", "layout": "normal", "mana_cost": "{1}{W}",
        "type_line": "Enchantment — Aura", "oracle_text": text, "keywords": ["Enchant"],
    })
    .to_string()
}

pub(crate) fn aura_return_compiles_renders_and_roundtrips_composed_clauses() {
    for modifier in [
        "Enchanted creature has fear.",
        "Enchanted creature gets +1/+2.",
        "Enchanted creature gets -2/-0.",
        "Enchanted creature has flying.",
    ] {
        let text = format!("Enchant creature\n{modifier}\n{RETURN}");
        let source = source(&text);
        let card =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let trigger = loaded
            .catalog
            .abilities
            .iter()
            .find_map(|a| a.trigger.as_ref())
            .unwrap();
        assert_eq!(
            trigger.captures,
            [crate::TriggerCapture::ZoneChangeSuccessor]
        );
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&text, &[]).unwrap(),
            crate::normalize_oracle_for_comparison(&rendered, &[]).unwrap()
        );
    }
}
