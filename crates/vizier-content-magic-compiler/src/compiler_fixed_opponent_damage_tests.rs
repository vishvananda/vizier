use crate::{TargetSpecPredicate, build_catalog, default_ruleset, ruleset_for_cards};

pub(crate) fn assert_activated_fixed_damage_targets_opponent_and_renders() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000005101",
        "name": "Generic Opponent Pinger", "layout": "normal",
        "mana_cost": "{1}{R}", "type_line": "Creature — Archer",
        "oracle_text": "{1}, {T}: This creature deals 1 damage to target opponent.",
        "power": "1", "toughness": "3"
    })
    .to_string();
    let compiled =
        crate::compile_oracle_fixture(&source, &ruleset).expect("opponent damage activation");
    let spec = &compiled.abilities[0].spec;
    assert!(spec.activation.is_some());
    let targets = &spec.targets;
    check_proposal(&compiled.abilities[0]);
    assert!(
        matches!(targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::OpponentPlayer)
    );
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "{1}, {T}: This creature deals 1 damage to target opponent."
    );
}

pub(crate) fn assert_fixed_opponent_damage_triggers_compile_and_render() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, text) in [
        "Whenever another creature you control enters, this creature deals 1 damage to target opponent.",
        "Whenever a player casts their second spell each turn, this creature deals 2 damage to target opponent.",
        "Whenever another Villain and/or artifact you control enters, this creature deals 1 damage to target opponent.",
    ].into_iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 5102 + index),
            "name": "Generic Opponent Damager", "layout": "normal",
            "mana_cost": "{1}{R}", "type_line": "Creature — Archer",
            "oracle_text": text, "power": "1", "toughness": "3"
        }).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
        let spec = &compiled.abilities[0].spec;
        assert!(spec.trigger.is_some());
        assert!(matches!(spec.targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::OpponentPlayer));
        check_proposal(&compiled.abilities[0]);
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

fn check_proposal(ability: &crate::CompiledAbility) {
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
}

/// Cast ordinal `0` is each cast but the first one, for one spell quality or
/// for any spell.
#[test]
fn a_cast_other_than_the_first_renders_its_exception() {
    use vizier_content_magic::{SpellCastQualifier, TriggerObservationCondition as Observed};
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000005110",
        "name": "Generic Cast Watcher", "layout": "normal",
        "mana_cost": "{1}{R}", "type_line": "Creature — Archer",
        "oracle_text": "Whenever a player casts their second spell each turn, this creature deals 2 damage to target opponent.",
        "power": "1", "toughness": "3"
    })
    .to_string();
    let mut compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("cast watcher");
    // Exercise the typed renderer: the stored display would hide the trigger.
    for ability in &mut compiled.abilities {
        ability.display = None;
        "trigger.second_spell_target_opponent_damage".clone_into(&mut ability.mechanic_id);
    }
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let mut catalog = build_catalog(vec![compiled], &linked).unwrap();
    let watchers: Vec<usize> = catalog
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, ability)| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition == Some(Observed::SpellCastOrdinal(2))
            })
        })
        .map(|(index, _)| index)
        .collect();
    assert!(!watchers.is_empty());
    for (observed, subject) in [
        (
            Observed::SpellCastOrdinal(0),
            "a spell other than the first spell that player casts each turn",
        ),
        (
            Observed::QualifiedSpellCastOrdinal {
                qualifier: SpellCastQualifier::Instant,
                ordinal: 0,
            },
            "an instant spell other than the first instant spell that player casts each turn",
        ),
    ] {
        for watcher in &watchers {
            let ability = &mut catalog.abilities[*watcher];
            ability.trigger.as_mut().unwrap().observation_condition = Some(observed.clone());
        }
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            format!(
                "Whenever a player casts {subject}, this creature deals 2 damage to target opponent."
            )
        );
    }
}
