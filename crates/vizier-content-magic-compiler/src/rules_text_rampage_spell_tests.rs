use vizier_rules::{CaptureKind, DurationKind, Operation, Program, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, DefinitionCatalog, TargetPredicate,
};

fn catalog() -> DefinitionCatalog {
    let source = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl")
        .lines()
        .find(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == "Rapid Fire"
        })
        .unwrap();
    super::catalog(source)
}

fn text(catalog: &DefinitionCatalog) -> Option<String> {
    let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

fn spell(catalog: &mut DefinitionCatalog) -> &mut AbilityDefinition {
    catalog
        .abilities
        .iter_mut()
        .find(|ability| ability.kind == AbilityKind::Spell)
        .unwrap()
}

fn resolution(catalog: &mut DefinitionCatalog) -> &mut Program {
    let id = spell(catalog).programs.resolution.unwrap();
    &mut catalog.programs[usize::try_from(id.index()).unwrap()]
}

#[test]
fn rampage_spell_renderer_rejects_permanent_grants() {
    let mut changed = catalog();
    assert!(text(&changed).is_some());
    for operation in &mut resolution(&mut changed).operations {
        if let Operation::ConstDuration { value, .. } = operation {
            *value = DurationKind::Permanent;
        }
    }
    crate::default_ruleset()
        .unwrap()
        .verify(resolution(&mut changed))
        .unwrap();
    assert!(
        text(&changed).is_none(),
        "permanent grants still render until end of turn"
    );
}

#[test]
fn rampage_spell_renderer_rejects_an_unmatched_target() {
    let mut changed = catalog();
    assert!(text(&changed).is_some());
    spell(&mut changed).targets[0].predicate = TargetPredicate::Any;
    assert!(
        text(&changed).is_none(),
        "unrestricted target still renders target creature"
    );
}

type AbilityMutation = (&'static str, fn(&mut AbilityDefinition));

#[test]
fn rampage_spell_renderer_checks_all_target_and_staging_metadata() {
    let mutations: &[AbilityMutation] = &[
        ("optional target", |a| a.targets[0].minimum = 0),
        ("extra target", |a| a.targets[0].maximum = 2),
        ("repeated target", |a| a.targets[0].distinct = false),
        ("opponent chooser", |a| {
            a.targets[0].chooser =
                vizier_content_magic::TargetChooser::OpponentChosenByAbilityController;
        }),
        ("extra zone", |a| {
            a.active_zones.zones.push(AbilityZone::Graveyard);
        }),
        ("extra trait", |a| {
            a.traits.insert(AbilityTrait::OptionalResolution);
        }),
        ("extra program", |a| {
            a.programs.condition = a.programs.resolution;
        }),
        ("repeated grant", |a| {
            a.programs.continuous.push(a.programs.continuous[0]);
        }),
        ("capture metadata", |a| {
            a.captures[0].kind = CaptureKind::ChosenValue;
        }),
    ];
    let original = catalog();
    assert!(text(&original).is_some());
    for (label, mutate) in mutations {
        let mut changed = original.clone();
        mutate(spell(&mut changed));
        assert!(text(&changed).is_none(), "{label}");
    }
}

type ProgramMutation = (&'static str, fn(&mut Program));

#[test]
fn rampage_spell_renderer_checks_resolution_wiring() {
    let mutations: &[ProgramMutation] = &[
        ("validation group", |p| {
            let Operation::ValidateTarget { target_spec, .. } = &mut p.operations[0] else {
                panic!("validation");
            };
            *target_spec = 2;
        }),
        ("capture tag", |p| {
            let Operation::Capture { capture_tag, .. } = &mut p.operations[1] else {
                panic!("capture");
            };
            *capture_tag = 1;
        }),
        ("effect inputs", |p| {
            let Operation::ApplyAction { inputs, .. } = &mut p.operations[3] else {
                panic!("effect");
            };
            inputs.swap(0, 1);
        }),
        ("extra action", |p| {
            p.operations.insert(4, p.operations[3].clone());
        }),
        ("capture kind", |p| {
            p.captures[0].kind = CaptureKind::ChosenValue;
        }),
    ];
    let original = catalog();
    for (label, mutate) in mutations {
        let mut changed = original.clone();
        mutate(resolution(&mut changed));
        assert!(text(&changed).is_none(), "{label}");
    }
}

#[test]
fn rampage_spell_renderer_checks_both_continuous_capture_contracts() {
    let original = catalog();
    for index in 0..2 {
        let mut changed = original.clone();
        let id = spell(&mut changed).programs.continuous[index];
        let program = &mut changed.programs[usize::try_from(id.index()).unwrap()];
        program.captures[0].kind = CaptureKind::SourceAtCreation;
        program.captures[0].value_type = ValueType::Object;
        crate::default_ruleset().unwrap().verify(program).unwrap();
        assert!(
            text(&changed).is_none(),
            "source capture in contribution {index}"
        );
    }
}
