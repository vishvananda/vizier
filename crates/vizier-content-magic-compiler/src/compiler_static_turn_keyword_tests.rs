use crate::{
    EffectCondition, GrantedKeyword, PermanentType, ReminderPolicy, RulesTextRenderer,
    SourceControllerTurnScope, StaticObjectRelation, StaticOperation,
};

pub(crate) fn turn_keyword_compiles_lowers_roundtrips_and_renders() {
    let ruleset = crate::default_ruleset().unwrap();
    for (extra, keywords) in [
        ("", vec![]),
        ("Toxic 1\n", vec!["Toxic"]),
        ("Changeling\n", vec!["Changeling"]),
    ] {
        let oracle = format!("{extra}During your turn, this creature has first strike.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008319",
            "name": "Generic Turn Dueler", "layout": "normal", "mana_cost": "{1}{W}",
            "type_line": "Creature — Soldier", "power": "2", "toughness": "1",
            "oracle_text": oracle, "keywords": keywords,
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        let ability = compiled.abilities.last().unwrap();
        let condition = ability.static_condition.as_ref().expect("condition");
        let selector = ability.static_selector.as_ref().expect("selector");
        assert_eq!(*condition, EffectCondition::SourceControllerIsActivePlayer);
        assert_eq!(selector.object_relation, StaticObjectRelation::Source);
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert!(
            ability
                .referenced_keywords()
                .any(|keyword| keyword == GrantedKeyword::FirstStrike)
        );
        assert!(matches!(
            crate::decode_static_operation(&ability.program).unwrap(),
            StaticOperation::ModifyPowerToughness {
                power: 0,
                toughness: 0,
                keyword: Some(GrantedKeyword::FirstStrike)
            }
        ));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
        let catalog = pack.catalog;
        let face = catalog.face(catalog.cards[0].faces[0]).unwrap();
        let contribution = face.abilities.last().unwrap();
        let ability = catalog.ability(*contribution).unwrap();
        let [contribution] = ability.static_contributions.as_slice() else {
            panic!("one static contribution");
        };
        assert_eq!(
            contribution.selector.object_relation,
            StaticObjectRelation::Source
        );
        let condition = contribution.condition.as_ref().unwrap();
        assert!(!condition.negated);
        assert!(!condition.predicate.constrains_permanents());
        assert_eq!(
            condition.predicate.source_controller_turn,
            Some(SourceControllerTurnScope::ActivePlayer)
        );
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        assert_eq!(rendered, oracle);
    }
}
