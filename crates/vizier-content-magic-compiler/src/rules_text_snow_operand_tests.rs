use vizier_rules::{Operation, QueryKind, Register, ValueType};

use crate::{DefinitionCatalog, ReminderPolicy, RulesTextRenderer};

fn catalog(name: &str) -> DefinitionCatalog {
    let source = include_str!("../../../fixtures/cards/supported-playtest.jsonl")
        .lines()
        .find(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == name)
        .unwrap();
    super::catalog(source)
}

fn render(catalog: &DefinitionCatalog) -> Option<String> {
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

fn operations(catalog: &mut DefinitionCatalog, query: QueryKind) -> &mut Vec<Operation> {
    &mut catalog
        .programs
        .iter_mut()
        .find(|program| {
            program.operations.iter().any(
                |operation| matches!(operation, Operation::Query { kind, .. } if *kind == query),
            )
        })
        .unwrap()
        .operations
}

#[test]
fn snow_land_text_reads_amount_and_regeneration_and_rejects_unmatched_operands() {
    for name in ["Icequake", "Thermokarst"] {
        let original = catalog(name);
        let text = render(&original).unwrap();
        for amount in [0, 2, 17] {
            for regeneration_allowed in [false, true] {
                let mut changed = original.clone();
                for operation in operations(&mut changed, QueryKind::TargetIsSnow) {
                    match operation {
                        Operation::ConstInt { value, .. } => *value = amount,
                        Operation::ConstBool { value, .. } => *value = regeneration_allowed,
                        _ => {}
                    }
                }
                let expected = text.replace(" 1 ", &format!(" {amount} "));
                let expected = if regeneration_allowed {
                    expected
                } else {
                    expected.replacen(". If", ". It can't be regenerated. If", 1)
                };
                assert_eq!(render(&changed).as_deref(), Some(expected.as_str()));
            }
        }
        for mutation in 0..10 {
            let mut changed = original.clone();
            let operations = operations(&mut changed, QueryKind::TargetIsSnow);
            mutate_land(operations, mutation);
            assert!(render(&changed).is_none(), "{name}: mutation {mutation}");
        }
    }
}

fn mutate_land(operations: &mut Vec<Operation>, mutation: u8) {
    let mut changed = false;
    for operation in operations.iter_mut() {
        match (mutation, operation) {
            (
                0,
                Operation::Query {
                    kind: QueryKind::TargetIsSnow,
                    inputs,
                    ..
                },
            )
            | (2, Operation::ApplyAction { inputs, .. }) => {
                inputs[0] = Register::new(99, ValueType::Target);
            }
            (1, Operation::ValidateTarget { target_spec, .. }) => *target_spec = 2,
            (3, Operation::ApplyAction { inputs, .. }) => {
                inputs[1] = Register::new(99, ValueType::Bool);
            }
            (4, Operation::If { condition, .. }) => *condition = Register::new(99, ValueType::Bool),
            (
                5 | 6,
                Operation::If {
                    then_operations, ..
                },
            ) => {
                let Operation::ProposeEvent { inputs, .. } = &mut then_operations[0] else {
                    panic!("rider");
                };
                let index = usize::from(mutation - 5);
                inputs[index] = Register::new(99, inputs[index].value_type);
            }
            (
                7,
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                },
            ) => {
                *else_operations = then_operations.clone();
            }
            (8, Operation::ApplyAction { item_bound, .. }) => *item_bound = 2,
            _ => continue,
        }
        changed = true;
    }
    if mutation == 9 {
        operations.insert(0, Operation::Return);
        changed = true;
    }
    assert!(changed, "mutation {mutation} changed no operand");
}

#[test]
fn conditional_snow_damage_text_checks_both_branches_and_recipient_wiring() {
    let original = catalog("Gangrenous Zombies");
    let text = render(&original).unwrap();
    for branch in [false, true] {
        for amount in [0, 3, 19] {
            let mut changed = original.clone();
            let branch_operations = branch_operations(&mut changed, branch);
            let Operation::ConstInt { value, .. } = &mut branch_operations[0] else {
                panic!("damage amount");
            };
            *value = amount;
            let expected = text.replace(if branch { " 2 " } else { " 1 " }, &format!(" {amount} "));
            assert_eq!(render(&changed).as_deref(), Some(expected.as_str()));
        }
        for mutation in 0..8 {
            let mut changed = original.clone();
            mutate_mass(branch_operations(&mut changed, branch), mutation);
            assert!(
                render(&changed).is_none(),
                "branch {branch}: mutation {mutation}"
            );
        }
    }
    for mutation in 0..3 {
        let mut changed = original.clone();
        let ops = operations(&mut changed, QueryKind::PlayerControlsSnowSwamp);
        let Operation::Query { kind, inputs, .. } = &mut ops[0] else {
            panic!("query")
        };
        match mutation {
            0 => {
                *kind = QueryKind::PlayersAreOpponents;
                inputs.push(inputs[0]);
            }
            1 => inputs[0] = Register::new(99, ValueType::Player),
            _ => {
                let Operation::If { condition, .. } = &mut ops[1] else {
                    panic!("branch")
                };
                *condition = Register::new(99, ValueType::Bool);
            }
        }
        assert!(render(&changed).is_none(), "condition mutation {mutation}");
    }
}

fn branch_operations(catalog: &mut DefinitionCatalog, branch: bool) -> &mut Vec<Operation> {
    let operations = operations(catalog, QueryKind::PlayerControlsSnowSwamp);
    let Operation::If {
        then_operations,
        else_operations,
        ..
    } = &mut operations[1]
    else {
        panic!("snow condition");
    };
    if branch {
        then_operations
    } else {
        else_operations
    }
}

fn mutate_mass(operations: &mut [Operation], mutation: u8) {
    if mutation == 0 {
        let Operation::ConstInt { value, .. } = &mut operations[2] else {
            panic!("type mask")
        };
        *value = i64::from(crate::PermanentType::Land.runtime_bit());
        return;
    }
    if mutation == 1 {
        let Operation::Select { inputs, .. } = &mut operations[3] else {
            panic!("selection")
        };
        inputs[1] = Register::new(0, ValueType::Int); // Damage amount is not the type mask.
        return;
    }
    let Operation::Simultaneous {
        operations: loops,
        maximum,
    } = &mut operations[5]
    else {
        panic!("simultaneous damage");
    };
    if mutation == 7 {
        *maximum = 1;
        return;
    }
    let index = usize::from(mutation >= 4);
    let Operation::ForEach {
        collection,
        item,
        operations,
        ..
    } = &mut loops[index]
    else {
        panic!("damage loop");
    };
    let Operation::ProposeEvent { inputs, .. } = &mut operations[0] else {
        panic!("damage")
    };
    match mutation {
        2 | 4 => *collection = Register::new(99, collection.value_type),
        3 | 5 => inputs[0] = Register::new(30, item.value_type),
        6 => inputs[1] = Register::new(2, ValueType::Int), // Type mask is not damage.
        _ => unreachable!(),
    }
}
