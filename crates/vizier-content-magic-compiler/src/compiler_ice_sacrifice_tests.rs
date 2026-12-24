use crate::{
    ActivationSourceDisposition, AdditionalCostSpec, PermanentType, ProposalKind,
    TargetSpecPredicate, compile_json_line, default_ruleset,
};
use vizier_rules::{Operation, QueryKind};

pub(crate) fn freyalise_supplicant_compiler_assertions() {
    let source = r#"{"oracle_id":"c28a7641-49e3-43b1-a366-8d6e9c8dab9c","name":"Freyalise Supplicant","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Human Cleric","oracle_text":"{T}, Sacrifice a red or white creature: This creature deals damage to any target equal to half the sacrificed creature's power, rounded down.","power":"1","toughness":"1"}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Freyalise Supplicant");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentTypeColors {
                card_types: permanent_types,
                colors,
            }
        )] if permanent_types == &[PermanentType::Creature]
            && colors == &[crate::ManaColor::White, crate::ManaColor::Red]
    ));
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    assert!(
        matches!(
            ability.program.operations.as_slice(),
            [
                ..,
                Operation::Query { kind: QueryKind::ObjectPower, inputs, out: power },
                Operation::ConstInt { value: 2, out: two },
                Operation::CheckedDivide { dividend, divisor, rounding: vizier_rules::IntegerDivisionRounding::Floor, out: half },
                Operation::ConstInt { value: 0, out: zero },
                Operation::CheckedSubtractFloorZero { left, right, out: amount },
                Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: damage },
                Operation::Return,
            ] if matches!(inputs.as_slice(), [paid] if paid.value_type == vizier_rules::ValueType::Object && ability.program.parameters.contains(paid))
                && dividend == power && divisor == two && left == half && right == zero && damage.last() == Some(amount)
        ),
        "{:?}",
        ability.program
    );
    assert_rendered(
        source,
        compiled,
        &ruleset,
        "{T}, Sacrifice a red or white creature: This creature deals damage to any target equal to half the sacrificed creature's power, rounded down.",
    );
}

pub(crate) fn sunstone_compiler_assertions() {
    let source = r#"{"oracle_id":"300ad0f7-92a7-450d-a9de-b658836fe3cb","name":"Sunstone","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{2}, Sacrifice a snow land: Prevent all combat damage that would be dealt this turn."}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compiler::compile_oracle_fixture(source, &ruleset).expect("Sunstone");
    let [ability] = compiled.abilities.as_slice() else {
        panic!("Sunstone activation");
    };
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_supertypes,
                controller: crate::TargetSpecControllerRelation::SourceController,
                ..
            }
        )] if required_types == &[PermanentType::Land]
            && required_supertypes == &["Snow"]
    ));
    assert_rendered(
        source,
        compiled,
        &ruleset,
        "{2}, Sacrifice a snow land: Prevent all combat damage that would be dealt this turn.",
    );
}

pub(crate) fn gangrenous_zombies_compiler_assertions() {
    let source = r#"{"oracle_id":"d0d844f2-6cf4-49f2-95db-64e932a15b17","name":"Gangrenous Zombies","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Zombie","oracle_text":"{T}, Sacrifice this creature: This creature deals 1 damage to each creature and each player. If you control a snow Swamp, this creature deals 2 damage to each creature and each player instead.","power":"2","toughness":"2"}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let current = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let node = &current.abilities[0];
    assert!(node.display.is_some());
    let operations = &node.program.operations;
    assert!(operations.iter().any(
        |op| matches!(op, vizier_rules::Operation::ConstSubtype { value, .. } if value == "Swamp")
    ));
    assert!(operations.iter().any(|op| matches!(op, Operation::If { then_operations, else_operations, .. } if !then_operations.is_empty() && !else_operations.is_empty())));
    assert_rendered(
        source,
        current,
        &ruleset,
        "{T}, Sacrifice this creature: This creature deals 1 damage to each creature and each player. If you control a snow Swamp, this creature deals 2 damage to each creature and each player instead.",
    );
}

pub(crate) fn hecatomb_compiler_assertions() {
    let source = r#"{"oracle_id":"0ec153ee-2a91-4196-9105-212dd1864aea","name":"Hecatomb","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Enchantment","oracle_text":"When this enchantment enters, sacrifice this enchantment unless you sacrifice four creatures.\nTap an untapped Swamp you control: This enchantment deals 1 damage to any target."}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(source, &ruleset).expect("Hecatomb");
    let [trigger, activated] = compiled.abilities.as_slice() else {
        panic!("Hecatomb trigger and activation");
    };
    assert!(matches!(
        trigger.spec.trigger.as_ref(),
        Some(crate::TriggerSpec {
            subject: crate::TriggerSubject::Source,
            object_filter: None,
            ..
        })
    ));
    assert!(matches!(
        activated.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Exhaust(
            TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_subtypes,
                controller: crate::TargetSpecControllerRelation::SourceController,
                ..
            }
        )] if required_types == &[PermanentType::Land]
            && required_subtypes == &["Swamp"]
    ));
    let payment = trigger
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .unwrap();
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert!(matches!(&payment.cost,
        crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            destination: crate::AbilityZone::Graveyard,
            selection, mandatory: false, minimum: 4, maximum: 4, ..
        } if selection.permanent_types == [PermanentType::Creature]
            && selection.controller == Some(crate::TriggerPlayer::AbilityController)
    ));
    assert!(matches!(trigger.program.operations.as_slice(), [
        vizier_rules::Operation::ValidateTarget { target, target_spec: u32::MAX },
        vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::SacrificeObject, inputs, .. },
        vizier_rules::Operation::Return,
    ] if inputs.as_slice() == [*target] && *target == trigger.program.parameters[0]));
    assert_rendered(
        source,
        compiled,
        &ruleset,
        "When this enchantment enters, sacrifice this enchantment unless you sacrifice four creatures.\nTap an untapped Swamp you control: This enchantment deals 1 damage to any target.",
    );
}

pub(crate) fn goblin_lyre_compiler_assertions() {
    let source = r#"{"oracle_id":"0709e9c8-dbe7-4806-ae75-d2e2d745d6a4","name":"Goblin Lyre","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Sacrifice this artifact: Flip a coin. If you win the flip, this artifact deals damage to target opponent or planeswalker equal to the number of creatures you control. If you lose the flip, this artifact deals damage to you equal to the number of creatures that opponent or that planeswalker's controller controls."}"#;
    let compiled =
        compile_json_line(source, &default_ruleset().expect("ruleset")).expect("Goblin Lyre");
    let [primary] = compiled.abilities.as_slice() else {
        panic!("one ability holds the flip and its outcomes");
    };
    assert!(matches!(
        primary
            .spec
            .activation
            .as_ref()
            .map(|activation| activation.source_disposition),
        Some(ActivationSourceDisposition::Sacrifice)
    ));
    assert!(matches!(
        primary.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::OpponentPlayerOrPlaneswalker,
            ..
        }]
    ));
    // Each outcome counts one set of creatures and deals that damage.
    let outcomes = primary
        .program
        .operations
        .iter()
        .flat_map(vizier_rules::register_flow::blocks)
        .filter(|branch| {
            branch.iter().any(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        ..
                    }
                )
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(outcomes.len(), 2);
    let counted = outcomes
        .iter()
        .map(|branch| {
            assert!(branch.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::ObjectSetSize,
                    ..
                }
            )));
            branch
                .iter()
                .find_map(|op| match op {
                    Operation::SelectMatching { inputs, .. } => Some(inputs.clone()),
                    _ => None,
                })
                .expect("the creatures of one player")
        })
        .collect::<Vec<_>>();
    assert_ne!(counted[0], counted[1], "you and the opponent");
}

pub(crate) fn time_bomb_compiler_assertions() {
    let source = r#"{"oracle_id":"29062094-594d-4557-9496-11a15d7e3bb0","name":"Time Bomb","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a time counter on this artifact.\n{1}, {T}, Sacrifice this artifact: This artifact deals damage equal to the number of time counters on it to each creature and each player."}"#;
    let compiled =
        compile_json_line(source, &default_ruleset().expect("ruleset")).expect("Time Bomb");
    let [_entry, resolution] = compiled.abilities.as_slice() else {
        panic!("Time Bomb trigger and activation");
    };
    assert!(
        compiled
            .abilities
            .iter()
            .all(crate::catalog_builder::display::is_node_lowered)
    );
    assert_eq!(
        resolution
            .spec
            .activation
            .as_ref()
            .map(|activation| activation.source_disposition),
        Some(ActivationSourceDisposition::Sacrifice)
    );
    assert!(resolution.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectReferenceCounterCount,
            ..
        }
    )));
}

fn assert_rendered(
    source: &str,
    compiled: crate::CompiledCard,
    ruleset: &vizier_rules::Ruleset,
    expected: &str,
) {
    let linked_ruleset =
        crate::ruleset_for_cards(ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect(source), expected);
}
