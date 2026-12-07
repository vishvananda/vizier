use crate::{AbilityKind, EffectSpec, ZoneMoveDestination, default_ruleset};
use vizier_rules::{ActionKind, Operation};

pub(crate) fn nonland_return_then_amass_remains_in_one_cast_resolution() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d004","name":"Generic Nonland Return Muster","layout":"normal","type_line":"Sorcery","mana_cost":"{1}{U}","oracle_text":"Return target nonland permanent to its owner's hand.\nAmass Zombies 1. (Put a +1/+1 counter on an Army you control. It's also a Zombie. If you don't control an Army, create a 0/0 black Zombie Army creature token first.)","keywords":["Amass"]}"#;
    let card = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("return plus amass compiles");

    assert_eq!(card.abilities.len(), 1, "one cast resolution");
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.kind, AbilityKind::Spell);
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
            EffectSpec::Amass { subtype, amount: 1, .. }
        ] if movement.destination == ZoneMoveDestination::OwnerHand
            && movement.granted.is_none()
            && !movement.exile_on_departure
            && subtype == "Zombie"
    ));
    assert_eq!(card.tokens.len(), 1, "Zombie Army definition");
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("loaded");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
    let oracle: serde_json::Value = serde_json::from_str(source).expect("source");
    let actual = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::Standard)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("rules text");
    assert_eq!(actual, oracle["oracle_text"].as_str().unwrap());
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::Amass,
            ..
        }
    )));
}
