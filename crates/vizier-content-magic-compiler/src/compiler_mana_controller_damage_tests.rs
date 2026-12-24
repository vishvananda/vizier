use vizier_rules::{Operation, ProposalKind};

use crate::{
    CoverageStatus, ManaColor, ReminderPolicy, RulesTextRenderer, build_catalog,
    compile_oracle_fixture, default_ruleset, ruleset_for_cards,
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
                let activation = ability.spec.activation.as_ref().expect("activation");
                assert!(activation.mana_ability);
                assert!(activation.taps_source);
                assert_eq!(activation.mana_kind_choices, colors);
                assert!(ability.spec.targets.is_empty());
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
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            ))
    );
    let harmless =
        compile_oracle_fixture(&source("{T}: Add {C}.", "Artifact"), &ruleset).expect("harmless");
    // Node lowering compiles the harmless ability as a fixed mana ability.
    assert!(
        harmless.abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.mana_ability)
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&harmless.abilities[0]).last(),
        Some(&crate::compiler_drk_capability_tests::Step::Action(
            vizier_rules::ActionKind::AddResource
        ))
    );
}

pub(crate) fn assert_foundation() {
    choices_and_damage_use_existing_typed_owners_and_round_trip();
    fixed_mana_and_harmless_mana_remain_distinct();
    for (production, choices) in [
        ("{U} or {R}", 2),
        ("{G} or {W}", 2),
        ("one mana of any color", 5),
    ] {
        let text = format!("{{T}}: Add {production}. This land deals 2 damage to you.");
        let card = compile_oracle_fixture(&source(&text, "Land"), &default_ruleset().unwrap())
            .expect("mana and damage");
        let activation = card.abilities[0].spec.activation.as_ref().unwrap();
        assert!(activation.mana_ability && activation.taps_source);
        assert_eq!(activation.mana_kind_choices.len(), choices);
    }
}
