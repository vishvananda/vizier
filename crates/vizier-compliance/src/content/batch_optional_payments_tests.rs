//! Independent roots resume an APNAP collection and its simultaneous payment.
use vizier_content_magic::{
    AbilityAst, AbilityZone, CardCompilerInput, CardSource, CatalogRulesTextPolicy, EffectSpec,
    PermanentType, SourceTapCondition, StructuredAbility, TriggerControllerScope, TriggerStep,
    compile_catalog, compile_inputs, default_ruleset,
};
use vizier_magic::{
    CardPack,
    state::{MagicEventKind, ZoneKind},
};

use crate::{
    CaseCategory, ExecutionPath, build_fixture, elaborate_input, execute_fixture_with_path,
};

const MIXED_PAYMENT: &str = r#"
compliance = 3;
id = "foundation.turn.batch_optional_payments";
case = "All APNAP elections precede payment and entirely prevented damage still pays";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:7", "boundary:recipient-root-order", "persistence:batch-optional-payments-mixed"];
covers = ["101.4", "118.11", "608.2c", "615.1a", "616.1", "701.8a"];

definitions {
  card @shield {
    name = "Generic Batch Payment Shield";
    types = [instant];
    abilities {
      spell modal_life_gain_or_prevent_damage 5;
    }
  }
  card @land {
    name = "Generic Batch Payment Land";
    types = [land];
  }
}

state {
  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, C, D, A]; }
  player B { life = 20; }
  player C { life = 20; }
  player D { life = 20; }
  card "Generic Batch Payment Source" as $source { owner = A; controller = A; zone = battlefield; }
  card @shield as $shield_one { owner = B; zone = B.hand; }
  card @shield as $shield_two { owner = B; zone = B.hand; }
  card @land as $land_one { owner = C; controller = C; zone = battlefield; }
  card @land as $land_two { owner = C; controller = C; zone = battlefield; }
}

actions {
  A pass priority; B pass priority; C pass priority; D pass priority;
  B cast $shield_one hold choosing { mode_group 1 = [mode 2]; target_group 1 = [B]; };
  B pass priority; C pass priority; D pass priority; A pass priority;
  B cast $shield_two hold choosing { mode_group 1 = [mode 2]; target_group 1 = [B]; };
  B pass priority; C pass priority; D pass priority; A pass priority;
  B pass priority; C pass priority; D pass priority; A pass priority;
  B choose for $source choice 0 = [];
  checkpoint;
  C choose for $source choice 0 = [$land_one, $land_two];
  checkpoint;
  D choose for $source choice 0 = [];
  A cancel decision;
  checkpoint;
  B choose for $source choice 0 = 1;
}
"#;

fn structured_payment_source() -> CardCompilerInput {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "local_id": {
            "namespace": "80000000-0000-4000-8000-000000000001",
            "card": "80000000-0000-4000-8000-000000265001",
            "revision": 1,
        },
        "name": "Generic Batch Payment Source",
        "layout": "normal",
        "type_line": "Enchantment",
    }))
    .unwrap();
    let trigger = super::trigger::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    CardCompilerInput::Structured {
        source,
        abilities: vec![StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: AbilityAst::TriggeredEffects {
                trigger: Box::new(trigger),
                active_zones: vec![AbilityZone::Battlefield],
                targets: Vec::new(),
                mode_choice: None,
                effects: vec![EffectSpec::BatchOptionalSacrificeOrDamage {
                    permanent_type: PermanentType::Land,
                    count: 2,
                    damage: 5,
                    opponents_only: false,
                    sacrifice_source: false,
                }],
                duration: None,
            },
        }],
    }
}

#[test]
fn batch_optional_payments_restore_collected_choices_and_prevention_order() {
    let parsed = crate::parse_input(MIXED_PAYMENT, "batch-optional-payments.mtg").unwrap();
    let mut cards = parsed
        .definitions
        .iter()
        .map(|definition| super::local_card_input(definition).unwrap())
        .collect::<Vec<_>>();
    cards.push(structured_payment_source());
    let ruleset = default_ruleset().unwrap();
    let cards = compile_inputs(cards, &ruleset).unwrap();
    let compiled = compile_catalog(
        &ruleset,
        cards,
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    let pack = CardPack::from_compiled_catalog(
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();

    let observations = [ExecutionPath::Native, ExecutionPath::PlayerView].map(|path| {
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let executed = execute_fixture_with_path(fixture, &input, path)
            .unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);

        let fixture = &executed.fixture;
        let state = fixture.engine.state().root_instance();
        for (alias, expected_life) in [("A", 20), ("B", 20), ("C", 20), ("D", 15)] {
            assert_eq!(
                state.players[&fixture.players[alias]].life.get(),
                expected_life,
                "{alias}"
            );
        }
        let view = fixture.engine.project(fixture.players["A"]);
        for (owner, count) in [("A", 1), ("C", 2)] {
            let zone = view
                .zones
                .iter()
                .find(|zone| {
                    zone.kind == ZoneKind::Graveyard && zone.owner == Some(fixture.players[owner])
                })
                .unwrap();
            assert_eq!(zone.cards.len(), count, "{owner}");
        }
        assert!(fixture.engine.batches().iter().any(|batch| {
            batch.events.iter().any(|event| {
                matches!(&event.kind, MagicEventKind::ZoneChanged(zone) if zone.transitions.len() == 2)
            }) && batch.events.iter().any(|event| {
                matches!(&event.kind, MagicEventKind::DamageDealt(_))
            })
        }));
        crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap()
    });
    assert_eq!(observations[0], observations[1]);
}

const DAMAGE_ONLY: &str = r#"
compliance = 3;
id = "foundation.turn.batch_optional_damage_only";
case = "Each opponent chooses damage or declines without a permanent selection";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:7", "boundary:recipient-root-order", "persistence:batch-optional-damage-only"];
covers = ["101.4", "118.11", "608.2c", "701.17a"];

state {
  player B { life = 20; }
  player C { life = 20; }
  mana A = { red: 1 };
  card "Vexing Devil" as $source { owner = A; zone = hand; }
}

actions {
  A cast $source hold;
  A pass priority; B pass priority; C pass priority;
  A pass priority; B pass priority; C pass priority;
  B choose for $source choice 0 = [];
  checkpoint;
  C choose for $source choice 0 = [];
}
"#;

#[test]
fn opponents_elect_damage_without_searching_for_permanents() {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id": "b582e485-c024-47f0-ad6f-b918d32288ba",
        "name": "Vexing Devil",
        "type_line": "Creature — Devil",
        "layout": "normal",
        "mana_cost": "{R}",
        "power": "4",
        "toughness": "3",
        "oracle_text": "When this creature enters, any opponent may have it deal 4 damage to them. If a player does, sacrifice this creature.",
    }))
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Vexing Devil",
            "Ray of Command",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &[source],
    )
    .unwrap();
    let pack = compiler.compile(&[]).unwrap();
    let id = pack.id_for_name("Vexing Devil").unwrap();
    let resolution = pack
        .abilities(id)
        .into_iter()
        .find(|ability| ability.trigger.is_some())
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| pack.catalog().program(program))
        .unwrap();
    assert_eq!(resolution.required_capabilities.len(), 2);

    for (accepts, transfers_control) in [(true, false), (false, false), (true, true)] {
        let mut script = if accepts {
            DAMAGE_ONLY.to_owned()
        } else {
            DAMAGE_ONLY.replace("choose for $source choice 0 = []", "cancel decision")
        };
        if transfers_control {
            script = script
                .replace(
                    "  mana A = { red: 1 };",
                    "  mana A = { red: 1 };\n  mana B = { blue: 1, colorless: 3 };\n  card \"Ray of Command\" as $borrow { owner = B; zone = hand; }",
                )
                .replacen(
                    "  A pass priority; B pass priority; C pass priority;\n  A pass priority;",
                    "  A pass priority; B pass priority; C pass priority;\n  A pass priority;\n  B cast $borrow targeting $source hold;\n  B pass priority; C pass priority; A pass priority;\n  A pass priority;",
                    1,
                );
        }
        let parsed = crate::parse_input(&script, "batch-optional-damage-only.mtg").unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let observations = [ExecutionPath::Native, ExecutionPath::PlayerView].map(|path| {
            let fixture = build_fixture(&input, pack.clone()).unwrap();
            let executed = execute_fixture_with_path(fixture, &input, path)
                .unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
            assert_eq!(
                executed.report.category,
                CaseCategory::Legal,
                "{path:?}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked);
            let fixture = &executed.fixture;
            let state = fixture.engine.state().root_instance();
            let opponent_life = if accepts { 16 } else { 20 };
            for (alias, life) in [("A", 20), ("B", opponent_life), ("C", opponent_life)] {
                assert_eq!(state.players[&fixture.players[alias]].life.get(), life);
            }
            let view = fixture.engine.project(fixture.players["A"]);
            assert_eq!(
                view.battlefield.len(),
                usize::from(!accepts || transfers_control)
            );
            if transfers_control {
                assert_eq!(view.battlefield[0].controller, fixture.players["B"]);
            }
            crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap()
        });
        assert_eq!(observations[0], observations[1]);
    }
}

#[test]
fn exact_destruction_payment_keeps_each_damage_redirect_choice() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "destruction-payment-damage-order-original-selected",
            include_bytes!("../testdata/destruction-payment-damage-order-original-selected.mtg")
                .as_slice(),
            include_str!("../testdata/destruction-payment-damage-order-original-selected.check"),
        ),
        (
            "destruction-payment-damage-order-original-other",
            include_bytes!("../testdata/destruction-payment-damage-order-original-other.mtg")
                .as_slice(),
            include_str!("../testdata/destruction-payment-damage-order-original-other.check"),
        ),
    ]);
}
