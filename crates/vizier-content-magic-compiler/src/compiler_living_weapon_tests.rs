use super::*;

pub(crate) fn living_weapon_compiles_renders_and_round_trips() {
    for text in [
        "Living weapon",
        "Living weapon (When this Equipment enters, create a 0/0 black Phyrexian Germ creature token, then attach this to it.)",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007292", "name":"Generic Living Equipment", "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact — Equipment", "oracle_text":format!("{text}\n{{3}}: Return this Equipment to its owner's hand."), "keywords":["Living weapon"]}).to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let AbilityAst::TriggeredEffects {
            trigger,
            targets,
            effects,
            ..
        } = &compiled.abilities[0].ast
        else {
            panic!("entry trigger");
        };
        assert!(targets.is_empty());
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(
                EffectPrimitive::TokenCreationWithSourceAttachment { .. }
            )]
        ));
        assert_eq!(compiled.tokens.len(), 1);
        let token = &compiled.tokens[0].spec;
        assert_eq!(token.colors, [crate::ManaColor::Black]);
        assert_eq!(token.subtypes, ["Phyrexian", "Germ"]);
        assert_eq!((token.power, token.toughness), (0, 0));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "Living weapon\n{3}: Return this Equipment to its owner's hand."
        );
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::Standard)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "Living weapon (When this Equipment enters, create a 0/0 black Phyrexian Germ creature token, then attach this to it.)\n{3}: Return this Equipment to its owner's hand."
        );
    }
}
