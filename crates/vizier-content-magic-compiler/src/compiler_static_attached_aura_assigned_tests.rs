//! Recipient impact review: numeric and union Aura targets reuse existing
//! target vocabulary. Composite keyword loss adds the decoded
//! `vizier_content_magic::StaticOperation::RemoveSelectedKeyword` shape, owned by
//! `static_program::selected` and MTG `characteristics::keyword_removal`.
//! Native positive proof: `foundation.effects.attached_keyword_loss_latest_grant_wins`;
//! negative proof: `foundation.effects.attached_keyword_loss_removes_flying`.
//! `PlayerView` support is unverified on this base, including initial views,
//! casting/payment continuations, resolution and Aura departure boundaries.

use crate::{GrantedKeyword, StaticObjectRelation};

pub(crate) fn tightening_coils_oracle_source_compiles_with_both_attached_effects() {
    let source = r#"{"oracle_id":"71af7e54-e22d-4354-a35c-80e4e5f4031c","name":"Tightening Coils","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -6/-0 and loses flying.","keywords":["Enchant"],"colors":["U"],"color_identity":["U"],"set":"BFZ","collector_number":"86"}"#;
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(source, &ruleset).unwrap_or_else(|coverage| {
        panic!("assigned Oracle source failed to compile: {coverage:#?}")
    });
    let ability = &compiled.abilities[1];
    assert!(ability.spec.effects.is_empty());
    assert_eq!(
        ability.static_selector.as_ref().unwrap().object_relation,
        StaticObjectRelation::AttachedToSource
    );
    assert!(matches!(
        vizier_content_magic::decode_static_operations(&ability.program)
            .unwrap()
            .as_slice(),
        [
            vizier_content_magic::StaticOperation::ModifyPowerToughness {
                power: -6,
                toughness: 0,
                keyword: None
            },
            vizier_content_magic::StaticOperation::RemoveSelectedKeyword(GrantedKeyword::Flying),
        ]
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("Tightening Coils ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("Tightening Coils catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered
            .plain_text(&catalog)
            .expect("Tightening Coils text"),
        "Enchant creature\nEnchanted creature gets -6/-0 and loses flying."
    );
}

pub(crate) fn assigned_auras_roundtrip_oracle_and_cardpack() {
    for (name, cost, text) in [
        (
            "Threads of Disloyalty",
            "{1}{U}{U}",
            "Enchant creature with mana value 2 or less\nYou control enchanted creature.",
        ),
        (
            "Tightening Coils",
            "{1}{U}",
            "Enchant creature\nEnchanted creature gets -6/-0 and loses flying.",
        ),
        (
            "Tractor Beam",
            "{2}{U}{U}",
            "Enchant creature or Spacecraft\nWhen this Aura enters, tap enchanted permanent.\nYou control enchanted permanent.\nEnchanted permanent doesn't untap during its controller's untap step.",
        ),
        (
            "Uncontrolled Infestation",
            "{1}{R}",
            "Enchant nonbasic land\nWhen enchanted land becomes tapped, destroy it.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000921",
            "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": "Enchantment — Aura", "oracle_text": text,
        });
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes, "{name}");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        let rendered = rendered.plain_text(&catalog).unwrap();
        assert_eq!(rendered, text, "{name}");
    }
}

pub(super) fn assert_contracts() {
    tightening_coils_oracle_source_compiles_with_both_attached_effects();
    assigned_auras_roundtrip_oracle_and_cardpack();
}
