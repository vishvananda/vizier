use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::ProgramKind;

fn body() -> ir::Program {
    serde_json::from_str(
        r#"{
  "instructions": [
    {
      "args": {
        "operation": {
          "args": {
            "objects": {
              "args": {
                "filter": {
                  "args": "Plains",
                  "kind": "Subtype"
                },
                "kind": "Permanent",
                "scope": {
                  "Shared": "Battlefield"
                }
              },
              "kind": "Zone"
            },
            "regeneration": true
          },
          "kind": "Destroy"
        },
        "result": 0
      },
      "kind": "Effect"
    },
    {
      "args": {
        "operation": {
          "args": {
            "controllers_only": true,
            "cost": {
              "parts": [
                {
                  "Mana": [
                    {
                      "Generic": 2
                    }
                  ]
                }
              ]
            },
            "objects": {
              "args": {
                "filter": {
                  "args": "Land",
                  "kind": "CardType"
                },
                "objects": {
                  "args": {
                    "phase": "Before",
                    "result": 0
                  },
                  "kind": "Transition"
                }
              },
              "kind": "Matching"
            },
            "players": {
              "kind": "All"
            }
          },
          "kind": "AllocateObjectPayments"
        },
        "result": 1
      },
      "kind": "Effect"
    },
    {
      "args": {
        "binding": 0,
        "body": {
          "instructions": [
            {
              "args": {
                "operation": {
                  "args": {
                    "additional": [],
                    "amount": {
                      "args": [
                        {
                          "args": 1,
                          "kind": "Constant"
                        },
                        {
                          "args": {
                            "args": {
                              "filter": {
                                "args": {
                                  "args": {
                                    "args": 0,
                                    "kind": "Bound"
                                  },
                                  "kind": "One"
                                },
                                "kind": "ControlledBy"
                              },
                              "objects": {
                                "args": 1,
                                "kind": "Unpaid"
                              }
                            },
                            "kind": "Matching"
                          },
                          "kind": "CountObjects"
                        }
                      ],
                      "kind": "Multiply"
                    },
                    "preventable": true,
                    "recipients": {
                      "args": {
                        "args": {
                          "args": 0,
                          "kind": "Bound"
                        },
                        "kind": "One"
                      },
                      "kind": "Players"
                    },
                    "rider": null,
                    "source": {
                      "kind": "Source"
                    }
                  },
                  "kind": "DealDamage"
                },
                "result": 4294967295
              },
              "kind": "Effect"
            }
          ]
        },
        "in_chosen_direction": false,
        "players": {
          "kind": "All"
        },
        "starting_with": null
      },
      "kind": "ForEachPlayer"
    }
  ]
}"#,
    )
    .unwrap()
}

fn lower(body: &ir::Program) -> Lowered<vizier_rules::Program> {
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Spell,
        ..Scope::default()
    };
    super::super::body::lower_program(&mut Lowering::default(), &mut scope, body)?;
    Ok(scope.emitter.finish(ProgramKind::Resolution))
}

#[test]
fn destroyed_object_payment_checks_receipt_and_controller() {
    let program = lower(&body()).unwrap();
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::PayOrTakeDamageForDestroyedObjects, inputs, .. } if inputs.len() == 4)));
    let mut wrong = body();
    if let ir::Instruction::Effect {
        operation:
            ir::Operation::AllocateObjectPayments {
                controllers_only, ..
            },
        ..
    } = &mut wrong.instructions[1]
    {
        *controllers_only = false;
    } else {
        panic!("payment");
    }
    assert!(lower(&wrong).is_err());
    let mut wrong = body();
    if let ir::Instruction::Effect {
        operation:
            ir::Operation::AllocateObjectPayments {
                objects: ir::ObjectSet::Matching { objects, .. },
                ..
            },
        ..
    } = &mut wrong.instructions[1]
        && let ir::ObjectSet::Transition { result, .. } = objects.as_mut()
    {
        result.0 = 2;
    } else {
        panic!("transition");
    }
    assert!(lower(&wrong).is_err());
}

#[test]
fn stench_of_evil_uses_destroyed_object_payments() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"14062abe-14df-4dbe-ad7b-530e5f6c4988", "name":"Stench of Evil",
            "layout":"normal", "mana_cost":"{2}{B}{B}", "type_line":"Sorcery", "keywords":[],
            "oracle_text":"Destroy all Plains. For each land destroyed this way, Stench of Evil deals 1 damage to that land's controller unless they pay {2}."
        })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    let Some(Operation::ApplyAction {
        inputs,
        continuation_slot: Some(0),
        ..
    }) = program.operations.iter().find(|op| {
        matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::PayOrTakeDamageForDestroyedObjects,
                ..
            }
        )
    })
    else {
        panic!("destruction payment action");
    };
    assert_eq!(inputs.len(), 4);
    for (register, expected) in [(inputs[2], 1), (inputs[3], 2)] {
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == register && *value == expected)));
    }
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstBool { out, value: true } if *out == inputs[1]))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
