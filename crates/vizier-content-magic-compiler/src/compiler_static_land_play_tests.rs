use crate::*;
use vizier_rules::{Operation, ProgramKind, RestrictionKind, ValueType};

pub(crate) fn numeric_land_allowances_compile_render_and_round_trip_generically() {
    for (text, additional, card_type) in [
        (
            "You may play an additional land on each of your turns.",
            1,
            "Enchantment",
        ),
        (
            "You may play two additional lands on each of your turns.",
            2,
            "Creature",
        ),
        (
            "You may play three additional lands on each of your turns.",
            3,
            "Artifact",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000007711","name":"Generic Land Allowance","layout":"normal","type_line":"{card_type}","power":"2","toughness":"3","oracle_text":"{text}"}}"#
        );
        let ruleset = default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect("generic source");
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let report =
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(catalog).unwrap(), text);
        let program = catalog
            .program(catalog.abilities[0].primary_program().unwrap())
            .unwrap();
        assert_eq!(
            decode_static_land_play_permission(program),
            Ok(StaticLandPlayPermission::Additional(additional))
        );
    }
}

pub(crate) fn additional_land_decoder_rejects_noncanonical_operands() {
    let valid = crate::runtime_test_support::constant_restriction_program(
        vec![2],
        RestrictionKind::AdditionalLandPlays,
    );
    assert_eq!(
        decode_static_land_play_permission(&valid),
        Ok(StaticLandPlayPermission::Additional(2))
    );
    for amount in [0, -1, i64::from(u32::MAX) + 1] {
        let invalid = crate::runtime_test_support::constant_restriction_program(
            vec![amount],
            RestrictionKind::AdditionalLandPlays,
        );
        assert!(decode_static_land_play_permission(&invalid).is_err());
    }
    for mutation in 0..5 {
        let mut invalid = valid.clone();
        match mutation {
            0 => invalid.kind = ProgramKind::Resolution,
            1 => {
                if let Operation::ConstInt { out, .. } = &mut invalid.operations[0] {
                    out.value_type = ValueType::Bool;
                }
            }
            2 => {
                if let Operation::EmitRestriction { inputs, .. } = &mut invalid.operations[1] {
                    inputs.clear();
                }
            }
            3 => invalid.operations.push(Operation::Return),
            4 => invalid
                .parameters
                .push(vizier_rules::Register::new(9, ValueType::Int)),
            _ => unreachable!(),
        }
        assert!(decode_static_land_play_permission(&invalid).is_err());
    }
}

#[test]
fn station_grants_land_allowances_through_the_ordinary_static_owner() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000007713",
        "name": "Generic Station Land Allowance",
        "layout": "normal",
        "type_line": "Artifact — Spacecraft",
        "oracle_text": "Station\n3+ | You may play an additional land on each of your turns.",
    })
    .to_string();
    let ruleset = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("station allowance");
    assert!(card.abilities.iter().any(|ability| !ability.intrinsic
        && decode_static_land_play_permission(&ability.program)
            == Ok(StaticLandPlayPermission::Additional(1))));
    assert!(
        card.abilities
            .iter()
            .any(|ability| matches!(ability.spec.effects.as_slice(),
        [EffectSpec::Conditional { condition: EffectCondition::SourceCounterCountAtLeast {
            counter: CounterKind::Charge, count: 3,
        }, effect, otherwise: None }]
        if matches!(effect.as_ref(), EffectSpec::StaticGrantAbility { .. })))
    );
    let evidence = draft_evidence(&[card]).unwrap();
    let bytes =
        crate::compile_oracle_fixture_artifact(&source, &evidence).expect("station artifact");
    load_cardpack(&bytes).expect("admit station artifact");
}
