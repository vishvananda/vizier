use crate::{
    AdditionalCostSpec, EffectSpec, PermanentType, TargetSpecPredicate, ZoneMoveDestination,
    compile_json_line, default_ruleset,
};

pub(super) fn assert_land_sacrifice_is_preserved_on_source_return() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Generic Land Sacrifice Flyer","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Bird","oracle_text":"Flying\nSacrifice a land: Return this creature to its owner's hand.","power":"2","toughness":"1","keywords":["Flying"]}"#;
    let compiled = compile_json_line(source, &ruleset).expect("activated return compiles");
    let ability = compiled
        .abilities
        .iter()
        .map(|ability| &ability.spec)
        .find(|ability| {
            matches!(
                ability.effects.as_slice(),
                [EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                    crate::SourceMovement {
                        object: vizier_content_text::effect::SourceMovementObject::Source,
                        optional: false,
                        followup: None,
                        destination: ZoneMoveDestination::OwnerHand
                    }
                ))]
            )
        })
        .expect("source-return activation");

    assert!(
        matches!(
            ability.additional_costs.as_slice(),
            [AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types))]
                if types == &[PermanentType::Land]
        ),
        "activated ability costs: {:#?}",
        ability.additional_costs
    );
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("decoded artifact");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
    let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("source-blind rules text");
    assert_eq!(
        text,
        "Flying\nSacrifice a land: Return this creature to its owner's hand."
    );
}
