use crate::{
    GrantedKeyword, ManaColor, ManaKind, ManaSymbol, PermanentType, ReminderPolicy, RulesTextCache,
    RulesTextRenderer, TargetSpecPredicate, artifact_hash, build_catalog, default_ruleset,
    draft_evidence, encode_cardpack, load_cardpack, ruleset_for_cards,
};
use vizier_rules::Operation;

const PACKET: &str = r#"{"collector_number": "242", "keywords": [], "mana_cost": "{2}{G}", "oracle_text": "{2}{G}, {T}: Untap target creature.", "power": "1", "set": "ICE", "toughness": "1", "type_line": "Creature — Ouphe", "oracle_id": "6d1f8073-4da2-4abc-abb4-2053c4a40bbf", "name": "Fyndhorn Brownie", "layout": "normal"}
{"collector_number": "131", "keywords": [], "mana_cost": "{3}{B}", "oracle_text": "{B}: This creature gets +1/+1 until end of turn.", "power": "1", "set": "ICE", "toughness": "2", "type_line": "Creature — Shade", "oracle_id": "23c74c42-11bd-4fba-b1cb-93b96f5a11fb", "name": "Hoar Shade", "layout": "normal"}
{"collector_number": "152", "keywords": [], "mana_cost": "{2}{B}", "oracle_text": "You may choose not to untap this creature during your untap step.\n{T}: Tap target land. It doesn't untap during its controller's untap step for as long as this creature remains tapped.", "power": "1", "set": "ICE", "toughness": "1", "type_line": "Creature — Worm", "oracle_id": "b86ccfc1-a26b-4942-9d77-fef7676c77be", "name": "Mole Worms", "layout": "normal"}
{"collector_number": "263", "keywords": [], "mana_cost": "{4}{G}{G}", "oracle_text": "{R}{G}: This creature gets +1/-1 until end of turn.", "power": "5", "set": "ICE", "toughness": "5", "type_line": "Creature — Yeti", "oracle_id": "fd65468c-d75a-4be2-8a0c-9c4e808e3dd0", "name": "Shambling Strider", "layout": "normal"}"#;

#[test]
fn canonical_packet_typed_clauses() {
    crate::compiler_activated_self_pump::tests::ordinary_costs_preserve_source_modifier_and_round_trip();
    crate::compiler_activated_self_pump::tests::invalid_mana_symbols_are_refused();
    crate::compiler_activated_self_pump::tests::additional_cost_and_identity_do_not_change_the_rule(
    );
    let rules = default_ruleset().unwrap();
    for (index, line) in PACKET.lines().enumerate() {
        let card = crate::compile_oracle_fixture(line, &rules).unwrap();
        assert_eq!(card.abilities.len(), if index == 2 { 2 } else { 1 });
        for ability in &card.abilities {
            assert!(
                !ability
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::NativeCall { .. }))
            );
        }
        let spec = &card.abilities[usize::from(index == 2)].spec;
        let activation = spec.activation.as_ref().unwrap();
        assert_eq!(activation.taps_source, index == 0 || index == 2);
        let symbols = match index {
            0 => vec![ManaSymbol::Generic(2), ManaSymbol::Kind(ManaKind::Green)],
            1 => vec![ManaSymbol::Kind(ManaKind::Black)],
            2 => vec![],
            3 => vec![
                ManaSymbol::Kind(ManaKind::Red),
                ManaSymbol::Kind(ManaKind::Green),
            ],
            _ => unreachable!(),
        };
        assert_eq!(
            activation
                .mana_cost
                .as_ref()
                .map_or(&[][..], |cost| cost.symbols.as_slice()),
            symbols
        );
        if index == 0 || index == 2 {
            assert_eq!(spec.targets.len(), 1);
            assert_eq!(
                spec.targets[0].predicate,
                TargetSpecPredicate::PermanentTypes(vec![if index == 0 {
                    PermanentType::Creature
                } else {
                    PermanentType::Land
                }])
            );
            if index == 0 {
                // Node lowering: the untap is one tap state event.
                assert_eq!(
                    crate::compiler_drk_capability_tests::steps(&card.abilities[0]),
                    [
                        crate::compiler_drk_capability_tests::Step::Bool(false),
                        crate::compiler_drk_capability_tests::Step::Event(
                            vizier_rules::ProposalKind::TapState
                        ),
                    ]
                );
            } else {
                assert_eq!(
                    crate::decode_static_restriction(&card.abilities[0].program),
                    Ok(crate::StaticRestriction::MayChooseNotToUntapSource)
                );
                assert!(card.abilities[1].display.is_some());
                assert!(
                    card.abilities[1]
                        .program
                        .operations
                        .iter()
                        .any(|op| matches!(
                            op,
                            Operation::ConstDuration {
                                value: vizier_rules::DurationKind::WhileSourceRemainsTapped,
                                ..
                            }
                        ))
                );
                assert!(matches!(
                    vizier_content_magic::decode_created_replacement(&card.abilities[1].program),
                    Some(
                        vizier_content_magic::CreatedReplacement::UntapDuringControllersUntapStep { .. }
                    )
                ));
            }
        } else {
            // Node lowering: the source's change until end of turn.
            assert!(spec.targets.is_empty());
            assert_eq!(
                crate::compiler_drk_capability_tests::steps(&card.abilities[0]),
                [
                    crate::compiler_drk_capability_tests::Step::Int(1),
                    crate::compiler_drk_capability_tests::Step::Int(if index == 1 {
                        1
                    } else {
                        -1
                    }),
                    crate::compiler_drk_capability_tests::Step::Action(
                        vizier_rules::ActionKind::CreateContinuousEffect
                    ),
                ]
            );
        }
        let mut varied: serde_json::Value = serde_json::from_str(line).unwrap();
        varied["name"] = "Independent Semantic Consumer".into();
        varied["oracle_id"] = format!("00000000-0000-4000-8000-{:012}", 7100 + index).into();
        let control = crate::compile_oracle_fixture(&varied.to_string(), &rules).unwrap();
        assert_eq!(
            card.abilities
                .iter()
                .map(|a| (&a.spec, &a.program))
                .collect::<Vec<_>>(),
            control
                .abilities
                .iter()
                .map(|a| (&a.spec, &a.program))
                .collect::<Vec<_>>()
        );
        varied["oracle_text"] = format!(
            "{} This unsupported clause must not disappear.",
            varied["oracle_text"].as_str().unwrap()
        )
        .into();
        assert!(crate::compile_oracle_fixture(&varied.to_string(), &rules).is_err());
    }
    let paired = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000024c",
        "name": "Generic Paired Pump",
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Instant",
        "oracle_text": "Target creature gets -3/-0 until end of turn.\nTarget creature gets -0/-3 until end of turn.",
        "colors": ["U"],
    });
    let card =
        crate::compile_oracle_fixture(&paired.to_string(), &rules).expect("paired targeted pumps");
    let [ability] = card.abilities.as_slice() else {
        panic!("paired pumps form one spell ability");
    };
    assert_eq!(ability.spec.targets.len(), 2);
    assert_eq!(
        ability
            .program
            .operations
            .iter()
            .filter(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
            .count(),
        2
    );
    assert_eq!(ability.continuous_programs.len(), 1);
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = build_catalog(vec![card], &linked).expect("paired pump catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("paired pump text"),
        "Target creature gets -3/-0 until end of turn.\nTarget creature gets -0/-3 until end of turn."
    );
    let mut repeated = paired;
    repeated["oracle_text"] = "Target creature gets +1/+0 until end of turn.\nTarget creature gets +1/+0 until end of turn.".into();
    let repeated =
        crate::compile_oracle_fixture(&repeated.to_string(), &rules).expect("repeated clauses");
    assert_eq!(repeated.abilities.len(), 1);
    assert_eq!(repeated.abilities[0].spec.targets.len(), 2);

    let token_spell = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000024d",
        "name": "Generic Lifelink Token Spell",
        "layout": "normal",
        "mana_cost": "{2}{W}{B}",
        "type_line": "Sorcery",
        "oracle_text": "Create three 1/1 white Vampire creature tokens with lifelink.",
        "colors": ["W", "B"],
    });
    let token_spell =
        crate::compile_oracle_fixture(&token_spell.to_string(), &rules).expect("token spell");
    assert!(matches!(
        token_spell.abilities[0].created_tokens().as_slice(),
        [(3, token)] if token.colors == [ManaColor::White]
            && token.subtypes == ["Vampire"]
            && token.power == 1
            && token.toughness == 1
            && token.keywords == [GrantedKeyword::Lifelink]
    ));
}

#[test]
fn canonical_packet_artifact_oracle_roundtrip() {
    let rules = default_ruleset().unwrap();
    let cards = PACKET
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = draft_evidence(&cards).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(PACKET, &evidence).unwrap();
    let loaded = load_cardpack(&bytes).unwrap();
    assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
    assert_eq!(loaded.artifact_hash, artifact_hash(&bytes));
    let renderer = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None);
    for line in PACKET.lines() {
        let source: serde_json::Value = serde_json::from_str(line).unwrap();
        let name = source["name"].as_str().unwrap();
        let definition = loaded
            .catalog
            .cards
            .iter()
            .find(|card| {
                let face = loaded.catalog.face(card.default_face).unwrap();
                loaded.catalog.registries.card_names.id_for(name) == Some(face.name)
            })
            .unwrap();
        let text = renderer
            .render_card(definition.id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(text, source["oracle_text"].as_str().unwrap());
        let face = loaded.catalog.face(definition.default_face).unwrap();
        let mut cache = RulesTextCache::default();
        let effective = cache.render_current(
            loaded.artifact_hash,
            &renderer,
            face.name,
            &face.abilities,
            &[],
            &[],
        );
        assert_eq!(effective.plain_text(&loaded.catalog).unwrap(), text);
    }
}
