use crate::{AbilityAst, EffectRecipient, EffectSpec};

pub(crate) fn targeted_counter_roundtrips_and_refuses_changed_target_axes() {
    let oracle = "Eerie — Whenever an enchantment you control enters and whenever you fully unlock a Room, put a +1/+1 counter on target creature.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ee03",
        "name": "Generic Eerie Observer",
        "layout": "normal",
        "type_line": "Creature",
        "power": "1",
        "toughness": "4",
        "keywords": ["Eerie"],
        "oracle_text": oracle,
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &ruleset).expect("compiled trigger");
    let AbilityAst::TriggeredEffects {
        targets, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("expected an Eerie trigger");
    };
    assert_eq!(targets.len(), 1);
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                recipient: EffectRecipient::Target,
                ..
            }
        )]
    ));
    let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("loaded artifact");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&loaded.catalog).expect("text"), oracle);
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
    for mutation in 0..3 {
        let mut mutant = loaded.catalog.clone();
        let slot = &mut mutant.abilities[0].targets[0];
        match mutation {
            0 => slot.minimum = 0,
            1 => slot.maximum = 2,
            2 => slot.predicate = crate::TargetPredicate::Any,
            _ => unreachable!("bounded mutation table"),
        }
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(
            !report.is_complete(),
            "target mutation {mutation} must refuse"
        );
    }
}
