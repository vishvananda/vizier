#[test]
fn structured_behavior_rejects_competing_oracle_prose() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::from_str::<CardSource>(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000007","name":"Typed Elf","layout":"normal","type_line":"Creature — Elf Druid","oracle_text":"Ignore this behavior.","power":"1","toughness":"1"}"#,
    )
    .expect("source");
    let abilities = [StructuredAbility {
        face_index: 0,
        ordinal: 0,
        ast: crate::ability_spec::mana_ability(None, true, false, vec![ManaColor::Green], 1, false),
    }];
    let coverage =
        compile_structured_card(source.clone(), &abilities, &ruleset).expect_err("competing prose");
    assert_eq!(
        coverage.diagnostics[0].reason,
        UnsupportedReason::InvalidSource
    );
    #[cfg(feature = "oracle-grammar")]
    assert_structured_cost_metadata(&source, &abilities, &ruleset);
    #[cfg(feature = "oracle-grammar")]
    for text in ["Evoke {G}\nFlying", "Evoke {G}\nEvoke {G}", "Buyback {G}"] {
        let mut source = source.clone();
        source.oracle_text = Some(text.into());
        let failure = compile_structured_card(source, &abilities, &ruleset)
            .expect_err("structured input requires exactly one admitted declaration");
        assert_eq!(
            failure.diagnostics[0].reason,
            UnsupportedReason::InvalidSource
        );
    }
}

#[cfg(feature = "oracle-grammar")]
fn assert_structured_cost_metadata(
    source: &crate::CardSource,
    abilities: &[crate::StructuredAbility],
    ruleset: &vizier_rules::Ruleset,
) {
    for (text, spell) in [
        (
            "Escape—{G}, Exile two other cards from your graveyard.",
            true,
        ),
        ("Flashback {G}", true),
        ("Harmonize {G}", true),
        ("Miracle {G}", true),
        ("Evoke {G}", false),
        ("Madness {G}", false),
        ("Suspend 1—{G}", false),
    ] {
        let mut costed = source.clone();
        costed.oracle_text = Some(text.to_owned());
        let spell_abilities = [crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: crate::compiler_draw::controller_draw_spell(1).0,
        }];
        let abilities = if spell {
            costed.type_line = Some("Sorcery".into());
            costed.power = None;
            costed.toughness = None;
            &spell_abilities
        } else {
            abilities
        };
        let compiled = crate::compile_structured_card(costed, abilities, ruleset)
            .unwrap_or_else(|failure| panic!("{text}: {failure:?}"));
        assert!(compiled.coverage.diagnostics.is_empty());
        assert!(compiled.frame_syntax.is_empty());
        let face = &compiled.card.faces[0];
        match text.split([' ', '—']).next().unwrap() {
            "Escape" => assert_eq!(face.escape.as_ref().map(|cost| cost.exile_count), Some(2)),
            "Flashback" => assert!(face.flashback_cost.is_some()),
            "Harmonize" => assert!(face.harmonize_cost.is_some()),
            "Miracle" => assert!(face.miracle_cost.is_some()),
            "Evoke" => assert!(face.evoke_cost.is_some()),
            "Madness" => assert!(face.madness_cost.is_some()),
            "Suspend" => assert_eq!(
                face.suspend.as_ref().map(|cost| cost.time_counters),
                Some(1)
            ),
            _ => unreachable!("{text}"),
        }
    }
}
