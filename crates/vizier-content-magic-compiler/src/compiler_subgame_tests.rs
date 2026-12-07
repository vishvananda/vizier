use super::*;
use crate::{DefinitionCatalog, LoadedCardPack, ReminderPolicy, RulesTextRenderer};

const SOURCE: &str = include_str!("../../../fixtures/cards/subgame.jsonl");

fn ruleset() -> Ruleset {
    crate::default_ruleset().unwrap()
}

fn pack(source: &str) -> LoadedCardPack {
    let card = crate::compile_oracle_fixture(source, &ruleset()).expect("subgame source");
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    crate::load_cardpack(&bytes).expect("load")
}

fn text(catalog: &DefinitionCatalog) -> Result<String, crate::RulesTextErrorKind> {
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    if let Some(error) = report.errors.first() {
        return Err(error.kind.clone());
    }
    report.plain_text(catalog)
}

#[test]
fn subgame_declaration_round_trips_with_source_blind_aftermath_and_capability() {
    let pack = pack(SOURCE);
    let stage = pack.catalog.abilities[0].resolution_subgame.unwrap();
    assert_eq!(
        stage,
        ResolutionSubgameDefinition {
            decks: SubgameDeckSource::Libraries,
            result_players: SubgameResultPlayers::Nonwinners
        }
    );
    let expected: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    assert_eq!(
        text(&pack.catalog).unwrap(),
        expected["oracle_text"].as_str().unwrap()
    );
    assert!(
        pack.manifest
            .required_capabilities
            .contains(&Capability::Subgames)
    );
    assert!(
        pack.coverage.cards[0]
            .required_capabilities
            .contains(&Capability::Subgames)
    );
    let program = pack
        .catalog
        .program(pack.catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert!(
        !program
            .required_capabilities
            .contains(&Capability::Subgames)
    );
    assert_eq!(program.parameters[0].value_type, ValueType::PlayerSet);
    let bytes = crate::encode_cardpack(&pack).unwrap();
    assert_eq!(
        bytes,
        crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap()
    );
    let renamed = SOURCE.replace("Shahrazad", "Subgame Trial").replace(
        "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
        "00000000-0000-4000-8000-000000000981",
    );
    assert_eq!(
        text(&self::pack(&renamed).catalog).unwrap(),
        text(&pack.catalog).unwrap()
    );
}

#[test]
fn subgame_renderer_tracks_result_fraction_and_rounding_and_rejects_dropped_semantics() {
    let pack = pack(SOURCE);
    let mut frame: crate::CardSource = serde_json::from_str(SOURCE).unwrap();
    let printed = frame.oracle_text.take().unwrap();
    let ruleset = ruleset();
    for (players, divisor, rounding, before, after) in [
        (
            SubgameResultPlayers::Winners,
            2,
            IntegerDivisionRounding::Ceiling,
            "doesn't win",
            "wins",
        ),
        (
            SubgameResultPlayers::Nonwinners,
            3,
            IntegerDivisionRounding::Ceiling,
            "half",
            "a third of",
        ),
        (
            SubgameResultPlayers::Nonwinners,
            2,
            IntegerDivisionRounding::Floor,
            "rounded up",
            "rounded down",
        ),
    ] {
        let card = crate::CardCompilerInput::Structured {
            source: frame.clone(),
            abilities: vec![crate::StructuredAbility {
                face_index: 0,
                ordinal: 0,
                ast: library_subgame_life_loss(players, divisor, rounding).0,
            }],
        }
        .compile(&ruleset)
        .unwrap();
        let changed = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .unwrap()
        .catalog;
        assert_eq!(text(&changed).unwrap(), printed.replace(before, after));
        assert_ne!(pack.catalog.canonical_hash(), changed.canonical_hash());
    }
    for mutation in 0..6 {
        let mut changed = pack.clone();
        let id = changed.catalog.abilities[0].programs.resolution.unwrap();
        let program = &mut changed.catalog.programs[usize::try_from(id.index()).unwrap()];
        let Operation::ForEach {
            operations,
            maximum,
            ..
        } = &mut program.operations[0]
        else {
            panic!("iteration");
        };
        match mutation {
            0 => {
                operations.remove(2);
            }
            1 => {
                if let Operation::ConstInt { value, .. } = &mut operations[3] {
                    *value = 0;
                }
            }
            2 => {
                if let Operation::ProposeEvent { inputs, .. } = &mut operations[6] {
                    inputs[1] = Register::new(6, ValueType::Int);
                }
            }
            3 => {
                operations.push(Operation::ConstInt {
                    out: Register::new(20, ValueType::Int),
                    value: 5,
                });
            }
            4 => {
                *maximum = 1;
            }
            5 => {
                changed.catalog.abilities[0].resolution_subgame = None;
            }
            _ => unreachable!(),
        }
        assert!(
            text(&changed.catalog).is_err(),
            "unconsumed or changed semantics {mutation}"
        );
    }
    let mut changed = pack.clone();
    changed.catalog.abilities[0]
        .resolution_subgame
        .as_mut()
        .unwrap()
        .result_players = SubgameResultPlayers::Participants;
    assert!(
        text(&changed.catalog)
            .unwrap()
            .contains("Each player in the subgame")
    );
    assert_ne!(
        changed.catalog.canonical_hash(),
        pack.catalog.canonical_hash()
    );
}

#[test]
fn subgame_compiler_and_loader_reject_unavailable_or_mixed_resolution_stages() {
    let ruleset = ruleset();
    let compiled = crate::compile_oracle_fixture(SOURCE, &ruleset).unwrap();
    let spec = &compiled.abilities[0].spec;
    let unavailable = vizier_rules::RulesetBuilder::default().freeze().unwrap();
    assert_eq!(
        verify_stage(spec, &unavailable),
        Err(vizier_rules::RulesetError::MissingCapability(
            Capability::Subgames
        ))
    );
    for mutation in 0..5 {
        let mut changed = spec.clone();
        match mutation {
            0 => changed.effects.push(changed.effects[0].clone()),
            1 => {
                let EffectSpec::PlaySubgame { aftermath, .. } = changed.effects.remove(0) else {
                    panic!("stage");
                };
                changed.effects.push(*aftermath);
            }
            2 => changed.kind = AbilityKind::Activated,
            3 => {
                let effect = changed.effects.remove(0);
                changed.effects.push(EffectSpec::ScheduleEffect {
                    unless_paid: None,
                    boundary: vizier_rules::ScheduleBoundaryKind::any(
                        vizier_rules::ScheduleStep::End,
                    ),
                    effect: crate::ScheduledPayload::Resolve(Box::new(effect)),
                });
            }
            4 => {
                let nested = changed.effects[0].clone();
                let EffectSpec::PlaySubgame { aftermath, .. } = &mut changed.effects[0] else {
                    panic!("stage");
                };
                **aftermath = nested;
            }
            _ => unreachable!(),
        }
        assert!(
            verify_stage(&changed, &ruleset).is_err(),
            "mixed stage {mutation}"
        );
    }
    let pack = pack(SOURCE);
    for mutation in 0..3 {
        let mut changed = pack.clone();
        let ability = &mut changed.catalog.abilities[0];
        match mutation {
            0 => ability.kind = AbilityKind::Static,
            1 => {
                ability.resolution_number_choice =
                    Some(Box::new(crate::ResolutionNumberChoiceDefinition {
                        variable: 1,
                        minimum: crate::ResolutionNumberExpression::Constant(0),
                        maximum: crate::ResolutionNumberExpression::Constant(1),
                    }));
            }
            2 => {
                let id = ability.programs.resolution.unwrap();
                changed.catalog.programs[usize::try_from(id.index()).unwrap()].parameters[0]
                    .value_type = ValueType::Player;
            }
            _ => unreachable!(),
        }
        changed.manifest.catalog_hash = changed.catalog.canonical_hash();
        assert!(
            crate::encode_cardpack(&changed).is_err(),
            "catalog stage {mutation}"
        );
    }
    let incomplete = SOURCE.replace(
        " Each player who doesn't win the subgame loses half their life, rounded up.",
        "",
    );
    assert!(crate::compile_oracle_fixture(&incomplete, &ruleset).is_err());
}

#[test]
fn owner_life_fraction_reuses_identical_arithmetic_and_renderer_checks_dataflow() {
    let program = crate::source_owner_life::lose_half_life_rounded_up();
    let owner = Register::new(1, ValueType::Player);
    assert_eq!(
        crate::decode_life_fraction(&program.operations[1..8], owner),
        Some(crate::LifeFraction {
            divisor: 2,
            rounding: IntegerDivisionRounding::Ceiling
        })
    );
    for index in 1..8 {
        let mut changed = program.clone();
        changed.operations.remove(index);
        assert!(crate::decode_life_fraction(&changed.operations[1..7], owner).is_none());
    }
}
