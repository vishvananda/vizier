use crate::GrantedKeyword;
use vizier_rules::{ActionKind, Operation, ProgramKind, ScheduleBoundaryKind, ScheduleStep};

fn compiles_delayed_token_creation_as_a_next_end_step_trigger() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000152","name":"Any Caterpillar","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Insect","oracle_text":"{G}, Sacrifice this creature: Create a 1/1 green Insect creature token with flying named Butterfly at the beginning of the next end step."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled =
        crate::compile_json_line(source, &ruleset).expect("delayed token activation compiles");
    let activation = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .expect("activated ability");
    assert!(activation.spec.effects.is_empty());
    assert_eq!(activation.program.kind, ProgramKind::Resolution);
    assert!(
        activation
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                }
            ))
    );
    assert!(activation.program.operations.iter().any(|op| matches!(op,
        Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::End)
    )));
    let delayed = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .expect("delayed end-step ability");
    assert_eq!(delayed.program.kind, ProgramKind::TriggerResolution);
    assert_eq!(
        delayed
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.step),
        Some(crate::TriggerStep::End)
    );
    assert!(delayed.spec.effects.is_empty());
    assert!(matches!(delayed.tokens.as_slice(), [token]
        if token.name == "Butterfly" && token.keywords == [GrantedKeyword::Flying]));

    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let artifact =
        crate::compile_cardpack_artifact(source, &evidence).expect("scheduled token cardpack");
    let pack = crate::load_cardpack(&artifact).expect("scheduled token cardpack loads");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let rendered = report.blocks[0]
        .plain_text(&pack.catalog)
        .expect("rendered Oracle text");
    assert_eq!(
        rendered,
        "{G}, Sacrifice this creature: Create a 1/1 green Insect creature token with flying named Butterfly at the beginning of the next end step."
    );
}

pub(crate) fn verify_end_step_token_support() {
    compiles_delayed_token_creation_as_a_next_end_step_trigger();
}
