use crate::{
    EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword, ManaColor, NumberExpr,
    PermanentType, StaticOperation, TargetSpecPredicate, compile_json_line, default_ruleset,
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
    assert!(matches!(
        bow.abilities[0].spec.effects.as_slice(),
        [EffectSpec::GrantKeyword {
            keyword: GrantedKeyword::FirstStrike,
            recipient: EffectRecipient::Target,
        }]
    ));
    assert_eq!(
        bow.abilities[0].spec.duration,
        Some(EffectDuration::UntilEndOfTurn)
    );
    assert_eq!(
        glider.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::CreaturePowerAtMost(3)
    );
    assert!(matches!(
        glider.abilities[0].spec.effects.as_slice(),
        [EffectSpec::GrantKeyword {
            keyword: GrantedKeyword::Flying,
            recipient: EffectRecipient::Target,
        }]
    ));
    assert!(matches!(
        ranger.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            ref required_types,
            ref required_colors,
            ..
        } if required_types == &[PermanentType::Creature]
            && required_colors == &[ManaColor::Green]
    ));
    let original_hash = ranger.abilities[0].evidence_hash();
    let mut unrestricted = ranger.abilities[0].clone();
    let TargetSpecPredicate::PermanentCharacteristics {
        required_colors, ..
    } = &mut unrestricted.spec.targets[0].predicate
    else {
        panic!("required-color target")
    };
    required_colors.clear();
    assert_ne!(original_hash, unrestricted.evidence_hash());
    assert!(matches!(
        lemure.abilities[0].spec.effects.as_slice(),
        [
            EffectSpec::Pump {
                power: NumberExpr::Constant(-1),
                toughness: NumberExpr::Constant(0),
                recipient: EffectRecipient::Source,
            },
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Flying,
                recipient: EffectRecipient::Source,
            },
        ]
    ));
    assert_eq!(
        lemure.abilities[0].spec.duration,
        Some(EffectDuration::UntilEndOfTurn)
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
        assert!(matches!(
            card.abilities[0].spec.effects.as_slice(),
            [EffectSpec::GrantKeyword { keyword, recipient: EffectRecipient::Target }]
                if *keyword == expected
        ));
    }
}

pub(crate) fn assert_targeted_keyword_removal_and_wall_restriction() {
    let ruleset = default_ruleset().expect("ruleset");
    let hag = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Scarwood Hag","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Hag","oracle_text":"{T}: Target creature loses forestwalk until end of turn.","power":"2","toughness":"2"}"#,
        &ruleset,
    )
    .expect("keyword removal");
    let removal = hag
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "continuous.remove_keyword_until_end_of_turn")
        .expect("keyword-removal ability");
    assert_eq!(
        removal.spec.effects,
        vec![EffectSpec::RemoveKeyword {
            keyword: GrantedKeyword::Forestwalk,
            recipient: EffectRecipient::Target,
        }]
    );
    assert_eq!(
        removal
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>(),
        [Ok(StaticOperation::RemoveCapturedKeywordFromTarget {
            target_capture: 0,
            keyword_capture: 1,
        })]
    );

    let tower = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Generic Tower","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{T}: Target creature can't be blocked by Walls this turn."}"#,
        &ruleset,
    )
    .expect("wall-blocking restriction");
    let restriction = &tower.abilities[0];
    assert_eq!(
        restriction.spec.effects,
        vec![EffectSpec::WallEvasionUntilEndOfTurn]
    );
    assert_eq!(
        restriction
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>(),
        [Ok(StaticOperation::CantBeBlockedByWallsForTarget {
            target_capture: 0,
        })]
    );
}
