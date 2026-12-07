use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b095",
        "name":"Generic Soulbond Subject", "layout":"normal", "mana_cost":"{1}{G}",
        "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":text,
        "keywords":["Soulbond"]})
    .to_string()
}

pub(super) fn soulbond_compiles_renders_and_artifact_roundtrips() {
    let oracle = "Soulbond (You may pair this creature with another unpaired creature when either enters. They remain paired for as long as you control both of them.)";
    let base = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source(oracle), &base).unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(
        card.abilities[0].program,
        vizier_content_magic::soulbond_program::program()
    );
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), "Soulbond");
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source(oracle), &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
}

pub(super) fn soulbond_rejects_malformed_text_and_decodes_no_mutant() {
    for text in [
        "Soulbond 2",
        "Soulbond with target creature",
        "Soulbond extra",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(text), &crate::default_ruleset().unwrap())
                .is_err()
        );
    }
    let base = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source("Soulbond"), &base).unwrap();
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
    catalog.abilities[0]
        .trigger
        .as_mut()
        .unwrap()
        .intervening_condition = None;
    assert!(
        !RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .is_complete()
    );
}

pub(super) fn paired_grants_compile_render_and_roundtrip_without_name_dispatch() {
    for effect in [
        "has trample.",
        "gets +2/+3.",
        "has \"{2}{U}: Untap this creature.\"",
        "has \"{T}: Target player mills two cards.\"",
        "has \"At the beginning of combat on your turn, create a token that's a copy of this creature, except it has haste and loses soulbond. Exile it at end of combat.\"",
    ] {
        let oracle = format!(
            "Soulbond\nAs long as this creature is paired with another creature, each of those creatures {effect}"
        );
        let text = source(&oracle);
        let base = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&text, &base).unwrap();
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
        let named = oracle.replace(
            "As long as this creature",
            "As long as Generic Soulbond Subject",
        );
        let named_card = crate::compile_oracle_fixture(&source(&named), &base).unwrap();
        assert_eq!(named_card.abilities.len(), card.abilities.len());
        for (named_ability, ability) in named_card.abilities.iter().zip(&card.abilities) {
            assert_eq!(named_ability.ast, ability.ast);
            assert_eq!(named_ability.spec, ability.spec);
            assert_eq!(named_ability.program, ability.program);
        }
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&text, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

pub(crate) fn assert_support() {
    soulbond_compiles_renders_and_artifact_roundtrips();
    soulbond_rejects_malformed_text_and_decodes_no_mutant();
    paired_grants_compile_render_and_roundtrip_without_name_dispatch();
}

#[test]
fn paired_selector_survives_artifact_admission() {
    let text = source(
        "Soulbond\nAs long as this creature is paired with another creature, each of those creatures has trample.",
    );
    let card = crate::compile_oracle_fixture(&text, &crate::default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&text, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert!(
        loaded
            .catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .any(|contribution| contribution.selector.object_relation
                == crate::StaticObjectRelation::PairedWithSource)
    );
    assert!(
        !loaded
            .catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .any(|contribution| contribution.selector.object_relation
                == crate::StaticObjectRelation::ChosenCreatureType)
    );
}

#[test]
fn paired_self_reference_comparison_keeps_identity_and_payload_exact() {
    let named = "As long as Generic Soulbond Subject is paired with another creature, each of those creatures has \"{R}: This creature gets +1/+0 until end of turn.\"";
    let normalize = |text| {
        crate::normalize_oracle_for_card_comparison(
            text,
            &["Soulbond".into()],
            "Generic Soulbond Subject",
        )
        .unwrap()
    };
    let generic = named.replacen("Generic Soulbond Subject", "this creature", 1);
    assert_eq!(normalize(named), normalize(&generic));
    let foreign = named.replacen("Generic Soulbond Subject", "Another Soulbond Subject", 1);
    assert_ne!(normalize(&foreign), normalize(&generic));
    let changed = named.replace("+1/+0", "+2/+0");
    assert_ne!(normalize(&changed), normalize(&generic));
    let malformed = named.replace(" is paired ", " was paired ");
    assert_ne!(normalize(&malformed), normalize(&generic));
}
