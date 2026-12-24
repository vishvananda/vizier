use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

struct Pack {
    catalog: vizier_content_magic::DefinitionCatalog,
}

fn pack(text: &str) -> Pack {
    let keywords = ["Flying", "Prowess", "Vigilance", "Trample", "Ward"]
        .into_iter()
        .filter(|keyword| {
            text.to_ascii_lowercase()
                .contains(&keyword.to_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f001",
        "name": "Generic Prowess Subject",
        "layout": "normal",
        "mana_cost": "{3}{R}{W}",
        "type_line": "Creature — Hero",
        "oracle_text": text,
        "keywords": keywords,
        "power": "4",
        "toughness": "4"
    })
    .to_string();
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_json_line(&source, &ruleset).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    Pack {
        catalog: loaded.catalog,
    }
}

pub(crate) fn duplicate_prowess_roundtrips_and_respects_reminder_policy() {
    for text in [
        "Flying, vigilance, prowess, prowess",
        "Prowess, prowess",
        "Prowess, prowess, prowess",
        "Trample, ward {2}, prowess, prowess",
        "Ward {4}, prowess, prowess, prowess",
        "Prowess, ward {W}{U}, prowess",
        "Ward {2}, prowess",
    ] {
        let loaded = pack(text);
        let catalog = &loaded.catalog;
        let report =
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(catalog).unwrap(), text);
    }
}

pub(crate) fn separate_prowess_clauses_preserve_ability_positions() {
    let loaded = pack("Prowess\nFlying\nProwess");
    let catalog = &loaded.catalog;
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(catalog).unwrap(),
        "Prowess\nFlying\nProwess"
    );
    assert_eq!(report.blocks.len(), 3);
}
