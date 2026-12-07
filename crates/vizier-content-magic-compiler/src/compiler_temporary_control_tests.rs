use super::*;
use crate::default_ruleset;

const CLAUSE: &str = "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn.";

pub(crate) fn temporary_control_is_typed_and_round_trips_with_scry() {
    let ruleset = default_ruleset().unwrap();
    for (kind, prefix, tail) in [
        ("Sorcery", "", ""),
        ("Instant", "", " Scry 1."),
        ("Sorcery", "", " Scry 3."),
        ("Artifact", "{2}, {T}: ", ""),
    ] {
        let text = format!("{prefix}{CLAUSE}{tail}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000e731",
            "name": "Generic Temporary Control", "layout": "normal",
            "type_line": kind, "mana_cost": "{2}{R}", "oracle_text": text,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect("shared control spell");
        assert_eq!(card.abilities.len(), 1);
        let program = &card.abilities[0].program;
        let actions: Vec<_> = program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ApplyAction { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect();
        let mut expected = vec![
            ActionKind::CreateContinuousEffect,
            ActionKind::SetObjectTapped,
        ];
        if !tail.is_empty() {
            expected.push(ActionKind::ReorderRegionTop);
        }
        assert_eq!(actions, expected);
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(catalog).unwrap(), text);
    }
}

pub(crate) fn temporary_control_and_optional_wicked_role_share_spell_targets() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e732",
        "name": "Generic Borrowing and Role",
        "layout": "normal",
        "type_line": "Sorcery",
        "mana_cost": "{2}{R}",
        "set": "WOE",
        "collector_number": "154",
        "keywords": ["Role token"],
        "oracle_text": "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn.\nCreate a Wicked Role token attached to up to one target creature. (If you control another Role on it, put that one into the graveyard. Enchanted creature gets +1/+1. When this token is put into a graveyard, each opponent loses 1 life.)",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("temporary control and Role text");

    assert_eq!(card.abilities.len(), 1, "{:#?}", card.abilities);
    let ability = &card.abilities[0].spec;
    assert_eq!(ability.duration, Some(EffectDuration::UntilEndOfTurn));
    assert_eq!(ability.targets.len(), 2);
    assert_eq!(ability.targets[0].minimum, 1);
    assert_eq!(ability.targets[0].maximum, 1);
    assert_eq!(
        ability.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert_eq!(ability.targets[1].minimum, 0);
    assert_eq!(ability.targets[1].maximum, 1);
    assert_eq!(
        ability.targets[1].predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert!(matches!(
        ability.effects.as_slice(),
        [
            crate::EffectSpec::SetController {
                recipient: crate::EffectRecipient::Target,
                controller: crate::EffectPlayer::AbilityController,
            },
            crate::EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Target,
            },
            crate::EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Haste,
                recipient: crate::EffectRecipient::Target,
            },
            crate::EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
                recipient: crate::EffectRecipient::Target,
                ..
            }),
        ]
    ));

    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("card evidence");
    let bytes =
        crate::compile_oracle_fixture_artifact(&source, &evidence).expect("cardpack artifact");
    let pack = crate::load_cardpack(&bytes).expect("cardpack round trip");
    assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).expect("render text"),
        "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn.\nCreate a Wicked Role token attached to up to one target creature."
    );
}

#[test]
fn printed_captivating_crew_binds_opponent_creature_and_sorcery_timing() {
    let source = r#"{"oracle_id":"1049bc06-83de-4ed6-ae38-f259e5038a95","name":"Captivating Crew","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Human Pirate","oracle_text":"{3}{R}: Gain control of target creature an opponent controls until end of turn. Untap that creature. It gains haste until end of turn. Activate only as a sorcery.","power":"4","toughness":"3","colors":["R"],"keywords":[]}"#;
    let card = crate::compile_oracle_fixture(source, &default_ruleset().unwrap())
        .expect("printed Captivating Crew");
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .expect("printed activation");
    let activation = ability.spec.activation.as_ref().expect("activation");
    assert_eq!(activation.timing, crate::ActivationTiming::Sorcery);
    assert_eq!(
        activation.mana_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(3),
            crate::ManaSymbol::Kind(crate::ManaKind::Red)
        ]
    );
    assert!(matches!(&ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentCharacteristics { required_types, controller: crate::TargetSpecControllerRelation::OpponentOfSourceController, .. }
            if required_types == &[crate::PermanentType::Creature]));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            crate::EffectSpec::SetController {
                recipient: crate::EffectRecipient::Target,
                ..
            },
            crate::EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Target
            },
            crate::EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Haste,
                recipient: crate::EffectRecipient::Target
            }
        ]
    ));
    assert_eq!(
        ability.spec.duration,
        Some(crate::EffectDuration::UntilEndOfTurn)
    );
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "{3}{R}: Gain control of target creature an opponent controls until end of turn. Untap that creature. It gains haste until end of turn. Activate only as a sorcery."
    );
}
