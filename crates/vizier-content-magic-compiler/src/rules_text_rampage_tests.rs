use vizier_rules::{DurationKind, Operation, Program, Register, ValueType};

use crate::{AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, DefinitionCatalog};

fn catalog() -> DefinitionCatalog {
    let source = include_str!("../../../fixtures/cards/supported-playtest.jsonl")
        .lines()
        .find(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == "Frost Giant"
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

fn trigger(catalog: &mut DefinitionCatalog) -> &mut AbilityDefinition {
    catalog
        .abilities
        .iter_mut()
        .find(|ability| ability.traits.contains(&AbilityTrait::Rampage))
        .unwrap()
}

fn grant(catalog: &mut DefinitionCatalog) -> &mut AbilityDefinition {
    catalog
        .abilities
        .iter_mut()
        .find(|ability| ability.kind == AbilityKind::Static)
        .unwrap()
}

fn decoded(catalog: &DefinitionCatalog) -> Option<crate::RampageKeyword> {
    crate::decode_rampage_keyword(
        catalog,
        catalog
            .abilities
            .iter()
            .find(|ability| ability.kind == AbilityKind::Static)
            .unwrap(),
    )
}

fn resolution(catalog: &mut DefinitionCatalog) -> &mut Program {
    let id = trigger(catalog).programs.resolution.unwrap();
    &mut catalog.programs[usize::try_from(id.index()).unwrap()]
}

#[test]
fn rampage_renderer_rejects_changed_duration() {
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
        "changed duration still renders Rampage"
    );
}

#[test]
fn rampage_renderer_rejects_changed_grant_selector() {
    let mut changed = catalog();
    grant(&mut changed).static_contributions[0].selector.tapped = Some(true);
    assert!(
        text(&changed).is_none(),
        "conditional grant still renders Rampage"
    );
}

#[test]
fn rampage_decoder_reads_amounts_and_preserves_real_card_rendering() {
    for name in [
        "Frost Giant",
        "Wolverine Pack",
        "Aerathi Berserker",
        "Craw Giant",
    ] {
        let source = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl")
            .lines()
            .find(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == name)
            .unwrap();
        let catalog = super::catalog(source);
        assert!(text(&catalog).is_some(), "{name}");
        assert!(decoded(&catalog).is_some(), "{name}");
    }
    let original = catalog();
    let original_text = text(&original).unwrap();
    for amount in [1, 2, 3, 16] {
        let mut changed = original.clone();
        let Operation::ConstInt { value, .. } = &mut resolution(&mut changed).operations[5] else {
            panic!("rampage amount");
        };
        *value = amount;
        assert_eq!(decoded(&changed).unwrap().amount, amount);
        assert_eq!(
            text(&changed).unwrap(),
            original_text.replace('2', &amount.to_string())
        );
    }
}

type AbilityMutation = (&'static str, fn(&mut AbilityDefinition));

fn condition() -> crate::PermanentSetCondition {
    crate::PermanentSetCondition {
        predicate: crate::PermanentSetPredicate {
            controller: Some(crate::PermanentSetController::SourceController),
            ..crate::PermanentSetPredicate::default()
        },
        quantifier: crate::PermanentSetQuantifier::AnyPermanent,
        negated: false,
    }
}

#[test]
fn rampage_decoder_rejects_extra_trigger_behavior() {
    let mutations: &[AbilityMutation] = &[
        ("extra zone", |a| {
            a.active_zones.zones.push(AbilityZone::Graveyard);
        }),
        ("extra trait", |a| {
            a.traits.insert(AbilityTrait::OptionalResolution);
        }),
        ("capture kind", |a| {
            a.captures[0].kind = vizier_rules::CaptureKind::ChosenValue;
        }),
        ("payment", |a| {
            a.resolution_payment = Some(Box::new(crate::ResolutionPaymentDefinition {
                cost: crate::ResolutionPaymentCost::Life { amount: 1 },
                payer: crate::TriggerPlayer::AbilityController,
                effect_on: crate::ResolutionPaymentOutcome::Paid,
                preparation_program: None,
                alternate_program: None,
            }));
        }),
        ("extra program", |a| {
            a.programs.condition = a.programs.resolution;
        }),
        ("extra contribution", |a| {
            a.programs.continuous.push(a.programs.continuous[0]);
        }),
        ("additional event", |a| {
            a.trigger
                .as_mut()
                .unwrap()
                .additional_events
                .push(crate::TriggerEventKind::CombatBlock);
        }),
        ("controller filter", |a| {
            a.trigger.as_mut().unwrap().exclude_source = true;
        }),
        ("tap filter", |a| {
            a.trigger.as_mut().unwrap().source_tap_condition = crate::SourceTapCondition::Tapped;
        }),
        ("zone filter", |a| {
            a.trigger.as_mut().unwrap().from_zone = Some(AbilityZone::Battlefield);
        }),
        ("intervening condition", |a| {
            a.trigger.as_mut().unwrap().intervening_condition =
                Some(crate::TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat);
        }),
        ("observation condition", |a| {
            a.trigger.as_mut().unwrap().observation_condition =
                Some(vizier_content_magic::TriggerObservationCondition::PermanentSet(condition()));
        }),
    ];
    let original = catalog();
    for (label, mutate) in mutations {
        let mut changed = original.clone();
        mutate(trigger(&mut changed));
        assert!(decoded(&changed).is_none(), "{label}");
        assert!(text(&changed).is_none(), "{label}");
    }
}

#[test]
fn rampage_decoder_rejects_extra_grant_behavior() {
    let mutations: &[AbilityMutation] = &[
        ("extra zone", |a| {
            a.active_zones.zones.push(AbilityZone::Graveyard);
        }),
        ("extra contribution", |a| {
            a.static_contributions
                .push(a.static_contributions[0].clone());
        }),
        ("layer", |a| a.static_contributions[0].layer = Some(7)),
        ("condition", |a| {
            a.static_contributions[0].condition = Some(condition());
        }),
        ("non-source grant", |a| {
            a.static_contributions[0].selector.object_relation = crate::StaticObjectRelation::Any;
        }),
        ("color", |a| {
            a.static_contributions[0].selector.color = Some(crate::ManaColor::Red);
        }),
        ("source tap", |a| {
            a.static_contributions[0].selector.source_tapped = Some(false);
        }),
        ("attacking", |a| {
            a.static_contributions[0].selector.attacking = true;
        }),
        ("blocking", |a| {
            a.static_contributions[0].selector.blocking = true;
        }),
        ("creature restriction", |a| {
            a.static_contributions[0].selector.permanent_types.clear();
        }),
    ];
    let original = catalog();
    for (label, mutate) in mutations {
        let mut changed = original.clone();
        mutate(grant(&mut changed));
        assert!(decoded(&changed).is_none(), "{label}");
        assert!(text(&changed).is_none(), "{label}");
    }
}

#[test]
fn rampage_decoder_checks_resolution_wiring_and_continuous_effect() {
    let original = catalog();
    for mutation in 0..9 {
        let mut changed = original.clone();
        let program = resolution(&mut changed);
        match mutation {
            0 => program.parameters[1].value_type = ValueType::Object,
            1 => program.captures[0].kind = vizier_rules::CaptureKind::ChosenValue,
            2 | 3 => {
                let Operation::ConstInt { value, .. } = &mut program.operations[5] else {
                    panic!("amount")
                };
                *value = if mutation == 2 { 0 } else { -1 };
            }
            4 => {
                let Operation::Capture { value, .. } = &mut program.operations[9] else {
                    panic!("capture")
                };
                *value = Register::new(7, ValueType::Int);
            }
            5 | 6 => {
                let Operation::ApplyAction {
                    inputs, item_bound, ..
                } = &mut program.operations[11]
                else {
                    panic!("effect")
                };
                if mutation == 5 {
                    inputs[0] = Register::new(42, ValueType::Ability);
                } else {
                    *item_bound = 2;
                }
            }
            7 => program.operations.insert(0, Operation::Return),
            _ => {
                let id = trigger(&mut changed).programs.continuous[0];
                let program = &mut changed.programs[usize::try_from(id.index()).unwrap()];
                let Operation::EmitContribution { kind, .. } = &mut program.operations[2] else {
                    panic!("pump")
                };
                *kind = vizier_rules::ContributionKind::SetBasePowerToughness;
            }
        }
        assert!(decoded(&changed).is_none(), "mutation {mutation}");
        assert!(text(&changed).is_none(), "mutation {mutation}");
    }
}
