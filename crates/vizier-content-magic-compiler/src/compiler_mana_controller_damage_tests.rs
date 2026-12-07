use vizier_rules::{Operation, ProposalKind};

use crate::{
    CoverageStatus, EffectPrimitive, EffectRecipient, EffectSpec, ManaColor, NumberExpr,
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};

fn source(text: &str, kind: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000001",
        "name": "Generic Painful Mana Source",
        "layout": "normal",
        "type_line": kind,
        "oracle_text": text,
        "power": "1",
        "toughness": "1",
    })
    .to_string()
}

fn choices_and_damage_use_existing_typed_owners_and_round_trip() {
    let ruleset = default_ruleset().expect("ruleset");
    for (first, second, colors) in [
        ("U", "B", [ManaColor::Blue, ManaColor::Black]),
        ("R", "G", [ManaColor::Red, ManaColor::Green]),
        ("B", "R", [ManaColor::Black, ManaColor::Red]),
        ("W", "U", [ManaColor::White, ManaColor::Blue]),
        ("G", "W", [ManaColor::Green, ManaColor::White]),
    ] {
        for (kind, subject) in [
            ("Artifact", "artifact"),
            ("Land", "land"),
            ("Creature", "creature"),
        ] {
            for amount in [1, 3] {
                let text = format!(
                    "{{T}}: Add {{C}}.\n{{T}}: Add {{{first}}} or {{{second}}}. This {subject} deals {amount} damage to you."
                );
                let compiled =
                    compile_oracle_fixture(&source(&text, kind), &ruleset).expect("compile");
                assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
                assert_eq!(compiled.abilities.len(), 2);
                let ability = &compiled.abilities[1];
                assert_eq!(ability.mechanic_id, "mana.and_controller_damage");
                let activation = ability.spec.activation.as_ref().expect("activation");
                assert!(activation.mana_ability);
                assert!(activation.taps_source);
                assert_eq!(activation.mana_kind_choices, colors);
                assert!(ability.spec.targets.is_empty());
                assert!(matches!(
                    ability.spec.effects.as_slice(),
                    [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { choices, .. }), EffectSpec::Primitive(EffectPrimitive::DealDamage {
                        kind: (), amount: NumberExpr::Constant(damage),
                        recipient: EffectRecipient::AbilityController,
                    })] if *damage == amount && choices == &vec![vec![colors[0]], vec![colors[1]]]
                ));
                assert!(ability.program.operations.iter().any(|op| matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        ..
                    }
                )));
                let linked =
                    ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
                let catalog = build_catalog(vec![compiled.clone()], &linked).expect("catalog");
                let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                    .render_card(catalog.cards[0].id)
                    .plain_text(&catalog)
                    .expect("render");
                assert_eq!(rendered, text);
            }
        }
    }
}

fn fixed_mana_and_harmless_mana_remain_distinct() {
    let ruleset = default_ruleset().expect("ruleset");
    let text = "{T}: Add {B}{B}. This creature deals 2 damage to you.";
    let compiled = compile_oracle_fixture(&source(text, "Creature"), &ruleset).expect("fixed mana");
    assert!(matches!(compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { choices, .. }), EffectSpec::Primitive(EffectPrimitive::DealDamage { .. })]
        if choices == &vec![vec![ManaColor::Black, ManaColor::Black]]
    ));
    let harmless =
        compile_oracle_fixture(&source("{T}: Add {C}.", "Artifact"), &ruleset).expect("harmless");
    assert!(matches!(
        harmless.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ProduceResources { .. }
        )]
    ));
}

pub(crate) fn assert_foundation() {
    choices_and_damage_use_existing_typed_owners_and_round_trip();
    fixed_mana_and_harmless_mana_remain_distinct();
    class_decoder_reads_damage_and_refuses_restricted_mana();
}

fn class_decoder_reads_damage_and_refuses_restricted_mana() {
    let ruleset = default_ruleset().unwrap();
    for production in ["{U} or {R}", "{G} or {W}", "one mana of any color"] {
        let text = format!("{{T}}: Add {production}. This land deals 2 damage to you.");
        let compiled = compile_oracle_fixture(&source(&text, "Land"), &ruleset).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let ability = catalog.abilities.first().unwrap();
        let (choices, amount) = crate::decode_activated_tap_mana_damage(&catalog, ability).unwrap();
        assert_eq!(amount, 2);
        assert_eq!(
            choices.len(),
            if production == "one mana of any color" {
                5
            } else {
                2
            }
        );
        for taps in [true, false] {
            let mut restricted = ability.clone();
            let activation = restricted.activation.as_mut().unwrap();
            if taps {
                activation.tracking = crate::ActivationTracking::OnceEachTurn;
            } else {
                activation.taps_source = false;
            }
            assert!(crate::decode_activated_tap_mana_damage(&catalog, &restricted).is_none());
        }
        let mut extra_effect = ability.clone();
        extra_effect.programs.resolution = None;
        assert!(crate::decode_activated_tap_mana_damage(&catalog, &extra_effect).is_none());
    }
}
