use crate::{
    GrantedKeyword, ManaColor, PermanentType, TargetSpecPredicate, compile_json_line,
    default_ruleset,
};

pub(crate) const ICE_ACTIVATED_SOURCES: [&str; 4] = [
    r#"{"oracle_id":"d37fb8bf-d293-4ac3-b744-74e4caade975","name":"Fyndhorn Bow","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{3}, {T}: Target creature gains first strike until end of turn."}"#,
    r#"{"oracle_id":"a65fadeb-c9bc-409f-8e90-ff8e55485a4c","name":"Whalebone Glider","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{2}, {T}: Target creature with power 3 or less gains flying until end of turn."}"#,
    r#"{"oracle_id":"4d47e598-690e-4850-97e4-7136bc7b497e","name":"Kelsinko Ranger","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human Ranger","oracle_text":"{1}{W}: Target green creature gains first strike until end of turn.","power":"1","toughness":"1"}"#,
    r#"{"oracle_id":"bc3576fb-3c08-456e-b3b6-9eb01b2366d6","name":"Hyalopterous Lemure","layout":"normal","mana_cost":"{4}{B}","type_line":"Creature — Spirit","oracle_text":"{0}: This creature gets -1/-0 and gains flying until end of turn.","power":"4","toughness":"3"}"#,
];

pub(crate) fn assert_targeted_keyword_and_combined_self_effect_clauses() {
    crate::compiler_ninjutsu::tests::assert_ninjutsu_regressions();
    let ruleset = default_ruleset().expect("ruleset");
    let [bow, glider, ranger, lemure] = ICE_ACTIVATED_SOURCES
        .map(|source| compile_json_line(source, &ruleset).expect("ICE activated clause"));
    // Node lowering: the target gains first strike.
    assert_eq!(
        bow.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    );
    assert_eq!(bow.abilities[0].keywords, [GrantedKeyword::FirstStrike]);
    assert_eq!(
        glider.abilities[0].spec.targets[0].predicate,
        crate::oracle_node::bindings_tests::creature_with_power_at_most(3)
    );
    assert_eq!(glider.abilities[0].keywords, [GrantedKeyword::Flying]);
    let creature = vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
    assert_eq!(
        ranger.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                creature.clone(),
                vizier_rules::ObjectPredicate::Colors(ManaColor::Green.runtime_bit()),
            ]),
            inputs: vec![],
        }
    );
    let original_hash = ranger.abilities[0].evidence_hash();
    let mut unrestricted = ranger.abilities[0].clone();
    unrestricted.spec.targets[0].predicate = TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: creature,
        inputs: vec![],
    };
    assert_ne!(original_hash, unrestricted.evidence_hash());
    // Node lowering: one effect on the source changes it and grants flying.
    assert_eq!(lemure.abilities[0].keywords, [GrantedKeyword::Flying]);
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&lemure.abilities[0]),
        [
            crate::compiler_drk_capability_tests::Step::Int(-1),
            crate::compiler_drk_capability_tests::Step::Int(0),
            crate::compiler_drk_capability_tests::Step::Int(GrantedKeyword::Flying.runtime_tag()),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::CreateContinuousEffect
            ),
        ]
    );
    assert_targeted_keyword_grants_bind_to_the_target();
    assert_targeted_keyword_removal_and_wall_restriction();
}

fn assert_targeted_keyword_grants_bind_to_the_target() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, (name, expected)) in [
        ("flying", GrantedKeyword::Flying),
        ("vigilance", GrantedKeyword::Vigilance),
    ]
    .into_iter()
    .enumerate()
    {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{index:012}"),
            "name": "Generic Keyword Grant",
            "layout": "normal",
            "type_line": "Artifact",
            "oracle_text": format!("{{0}}: Target creature gains {name} until end of turn."),
        })
        .to_string();
        let card = compile_json_line(&source, &ruleset).expect("registered keyword grant");
        assert_eq!(
            card.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        assert_eq!(card.abilities[0].keywords, [expected]);
    }
}

pub(crate) fn assert_targeted_keyword_removal_and_wall_restriction() {
    let ruleset = default_ruleset().expect("ruleset");
    let hag = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Scarwood Hag","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Hag","oracle_text":"{T}: Target creature loses forestwalk until end of turn.","power":"2","toughness":"2"}"#,
        &ruleset,
    )
    .expect("keyword removal");
    let removal = &hag.abilities[0];
    assert!(
        removal
            .referenced_keywords()
            .any(|keyword| keyword == GrantedKeyword::Forestwalk)
    );
    assert!(removal.continuous_programs.iter().any(|program| {
        program.operations.iter().any(|op| {
            matches!(
                op,
                vizier_rules::Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::RemoveKeyword,
                    ..
                }
            )
        })
    }));

    let tower = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Generic Tower","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{T}: Target creature can't be blocked by Walls this turn."}"#,
        &ruleset,
    )
    .expect("wall-blocking restriction");
    let restriction = &tower.abilities[0];
    assert!(restriction.continuous_programs.iter().any(|program| {
        program.operations.iter().any(|op| {
            matches!(op,
                vizier_rules::Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::CantBeBlockedByWalls,
                    inputs,
                } if inputs.is_empty()
            )
        })
    }));
}
