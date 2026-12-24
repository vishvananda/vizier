use crate::{compile_json_line, default_ruleset};

#[test]
fn each_player_draw_step_untapped_draw_compiles_as_an_intervening_condition() {
    crate::compiler_triggers::survival::tests::survival_compiles_renders_and_roundtrips_typed_effects();
    crate::compiler_triggers::survival::tests::second_main_phase_has_a_stable_wire_tag();
    crate::compiler_upkeep_counter::tests::optional_upkeep_counter_compiles_and_roundtrips();
    crate::compiler_source_counter_targets::tests::counter_bounded_destruction_roundtrips_and_renders();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000098","name":"Any Drawing Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"At the beginning of each player's draw step, if this artifact is untapped, that player draws an additional card."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("draw-step artifact");
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("trigger metadata");
    assert_eq!(trigger.step, Some(crate::TriggerStep::Draw));
    assert_eq!(
        trigger.source_tap_condition,
        crate::SourceTapCondition::Untapped
    );
    assert_eq!(
        compiled.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
    );

    let pestilence = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"dafe63ef-f3d6-45e7-877a-573da92ba85e","name":"Pestilence","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment","oracle_text":"At the beginning of the end step, if no creatures are on the battlefield, sacrifice this enchantment.\n{B}: This enchantment deals 1 damage to each creature and each player."}"#,
        &ruleset,
    )
    .expect("Pestilence");

    assert_eq!(pestilence.abilities.len(), 2);
    let end_trigger = pestilence.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("end-step trigger metadata");
    assert_eq!(end_trigger.step, Some(crate::TriggerStep::End));
    let condition = pestilence.abilities[0]
        .condition_program
        .as_ref()
        .expect("no-creatures condition program");
    assert_eq!(condition.kind, vizier_rules::ProgramKind::TriggerCondition);
    ruleset.verify(condition).expect("typed condition program");
    let erg_raiders = compile_json_line(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000009f","name":"Any Raiders","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Warrior","oracle_text":"At the beginning of your end step, if this creature didn't attack this turn, it deals 2 damage to you unless it came under your control this turn.","power":"2","toughness":"3"}"#,
        &ruleset,
    )
    .expect("composed source-history trigger");
    assert!(matches!(
        &erg_raiders.abilities[0].spec.trigger,
        Some(crate::TriggerSpec {
            observation_condition: None,
            intervening_condition: Some(crate::TriggerConditionSpec::All(conditions)),
            ..
        }) if conditions == &[crate::EffectCondition::ObjectDidNotAttackThisTurn]
    ));
    assert_eq!(
        erg_raiders.abilities[0].condition_program.as_ref(),
        Some(&vizier_content_magic::source_did_not_attack_condition()),
    );
    assert_eq!(
        erg_raiders.abilities[0].program,
        vizier_content_magic::source_control_damage_program(2),
    );
    end_step_source_trigger_creates_a_defined_token();
    voodoo_doll_step_counter_and_damage_clauses_compile();
}

fn voodoo_doll_step_counter_and_damage_clauses_compile() {
    let source = r#"{"oracle_id":"4d330c40-3d72-4528-a254-d036683958d3","name":"Voodoo Doll","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a pin counter on this artifact.\nAt the beginning of your end step, if this artifact is untapped, destroy this artifact and it deals damage to you equal to the number of pin counters on it.\n{X}{X}, {T}: This artifact deals damage equal to the number of pin counters on it to any target. X is the number of pin counters on this artifact."}"#;
    let rules = default_ruleset().expect("Voodoo Doll ruleset");
    let doll = compile_json_line(source, &rules).expect("Voodoo Doll");
    assert_eq!(doll.abilities.len(), 3);
    assert!(matches!(
        doll.abilities[0].spec.trigger.as_ref(),
        Some(trigger)
            if trigger.step == Some(crate::TriggerStep::Upkeep)
                && trigger.controller_scope == crate::TriggerControllerScope::SourceController
    ));
    assert_eq!(
        doll.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(
        doll.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    }
                )
            })
    );
    assert!(matches!(
        doll.abilities[1].spec.trigger.as_ref(),
        Some(trigger)
            if trigger.step == Some(crate::TriggerStep::End)
                && trigger.source_tap_condition == crate::SourceTapCondition::Untapped
    ));
    assert_eq!(
        doll.abilities[2]
            .spec
            .activation
            .as_ref()
            .and_then(|activation| activation.variable_mana_cost_counter),
        Some(crate::CounterKind::Pin)
    );
    assert_eq!(
        doll.abilities[2]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Target,
            vizier_rules::ValueType::Object
        ],
        "selected targets precede the source fallback in stack bindings"
    );
}

fn end_step_source_trigger_creates_a_defined_token() {
    let source = r#"{"oracle_id":"ddc83b35-cf7c-495b-bd30-e409b622e299","name":"Breeding Pit","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {B}{B}.\nAt the beginning of your end step, create a 0/1 black Thrull creature token."}"#;
    let compiled = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("Breeding Pit");
    assert_eq!(compiled.abilities.len(), 2);
    assert!(compiled.abilities.iter().all(|ability| {
        ability
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::StepOrPhase)
    }));
    assert_eq!(
        compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .expect("upkeep trigger")
            .step,
        Some(crate::TriggerStep::Upkeep)
    );
    let end_step = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.step == Some(crate::TriggerStep::End))
        })
        .expect("end-step trigger");
    assert_eq!(
        end_step.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    let [token] = end_step.tokens.as_slice() else {
        panic!("one token definition");
    };
    assert_eq!(token.colors, [crate::ManaColor::Black]);
    assert_eq!(token.subtypes, ["Thrull"]);
    assert_eq!((token.power, token.toughness), (0, 1));
}

#[test]
fn printed_oteclan_attack_grant_locks_the_legal_target_and_renders() {
    use vizier_rules::{ObjectPredicate as P, Operation as Op};
    let source = r#"{"oracle_id":"2420828e-b886-42d3-81ba-8ee81b6e1eb8","name":"Oteclan Landmark // Oteclan Levitator","layout":"transform","type_line":"Artifact // Artifact Creature — Golem","keywords":["Scry","Flying","Craft","Transform"],"color_identity":["W"],"card_faces":[{"name":"Oteclan Landmark","mana_cost":"{W}","type_line":"Artifact","oracle_text":"When this artifact enters, scry 2.\nCraft with artifact {2}{W} ({2}{W}, Exile this artifact, Exile another artifact you control or an artifact card from your graveyard: Return this card transformed under its owner's control. Craft only as a sorcery.)","colors":["W"]},{"name":"Oteclan Levitator","mana_cost":"","type_line":"Artifact Creature — Golem","oracle_text":"Flying\nWhenever this creature attacks, target attacking creature without flying gains flying until end of turn.","power":"1","toughness":"4","colors":["W"],"color_indicator":["W"]}]}"#;
    let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
        .expect("printed Oteclan");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(ability.spec.trigger.as_ref(), Some(trigger)
            if trigger.event == crate::TriggerEventKind::AttackersDeclared
                && trigger.subject == crate::TriggerSubject::Source)
        })
        .expect("attack trigger");
    let flying = crate::GrantedKeyword::Flying.runtime_tag();
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: crate::TargetObjectDomain::Permanent,
            predicate: P::All(vec![
                P::CardTypes(crate::PermanentType::Creature.runtime_bit()),
                P::Not(Box::new(P::Keyword(flying))),
                P::Attacking,
            ]),
            inputs: vec![],
        }
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Op::ValidateTarget { target, target_spec: 1 },
        Op::ConstInt { out, value },
        Op::Capture { capture_tag: 0, value: locked },
        Op::Capture { capture_tag: 1, value: keyword },
        Op::ConstDuration { value: vizier_rules::DurationKind::UntilEndOfTurn, .. },
        Op::ApplyAction { kind: vizier_rules::ActionKind::CreateContinuousEffect, .. },
        Op::Return,
    ] if *value == flying && out == keyword && target == locked));
    let [grant] = ability.continuous_programs.as_slice() else {
        panic!("one flying grant")
    };
    assert!(matches!(grant.operations.as_slice(), [
        Op::LoadCapture { out, capture_tag: 1 },
        Op::EmitContribution { kind: vizier_rules::ContributionKind::GrantKeyword, inputs },
        Op::Return,
    ] if inputs.as_slice() == [*out]));
    assert_eq!(
        ability.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    let card = &pack.catalog.cards[0];
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_face(card.id, card.faces[1]);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "Flying\nWhenever this creature attacks, target attacking creature without flying gains flying until end of turn."
    );
}

#[test]
fn source_attack_and_acquisition_history_compile_normally() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000009f", "name":"History Probe",
        "layout":"normal", "mana_cost":"{1}{B}", "type_line":"Creature — Human Warrior",
        "oracle_text":"At the beginning of your end step, if this creature didn't attack this turn, it deals 2 damage to you unless it came under your control this turn.",
        "power":"2", "toughness":"3"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.condition_program.as_ref(),
        Some(&vizier_content_magic::source_did_not_attack_condition())
    );
    assert_eq!(
        ability.program,
        vizier_content_magic::source_control_damage_program(2)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
