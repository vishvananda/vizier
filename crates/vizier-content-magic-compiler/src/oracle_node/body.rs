//! Owner of `ir::Program` and `ir::Instruction`: the body sequencer.

#[path = "draw_settlement.rs"]
pub(super) mod draw_settlement;

#[path = "paid_untap.rs"]
mod paid_untap;

#[path = "repeated_choice.rs"]
pub(super) mod repeated_choice;

use oracle_ir_grammar::model::ir;

use super::bindings::{Extent, Scope};
use super::context::{Lowered, Lowering, NodeCapability, PathStep, Refused};
use super::{flow, offered_copies, operation, players, return_after, search, sequence};

/// Independently read the instruction operands for the recurring cleanup action.
pub(super) fn marked_land_cleanup_fact(program: &ir::Program) -> Option<crate::CounterKind> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    operation::marked_land_removal(operation)
}

/// Lower each instruction of a linked sacrifice payload to its receipt operand.
pub(super) fn sacrifice_receipts(program: &ir::Program) -> Option<Vec<u32>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, .. } = instruction {
                operation::sacrificed_transition(operation)
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn singleton_sacrifice_receipts(program: &ir::Program) -> Option<Vec<u32>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, .. } = instruction {
                operation::sacrificed_single_result(operation)
            } else {
                None
            }
        })
        .collect()
}

/// Read each replacement instruction in order before the event owner
/// validates the deployed procedure's operand slots.
pub(super) fn untap_replacement_facts(
    body: &ir::Program,
) -> Option<Vec<super::bindings::UntapReplacementFact>> {
    body.instructions
        .iter()
        .map(|instruction| {
            let ir::Instruction::Effect { operation, .. } = instruction else {
                return None;
            };
            operation::untap_replacement_fact(operation)
        })
        .collect()
}

#[cfg(test)]
#[path = "life_loss_repeat_tests.rs"]
mod life_loss_repeat_tests;

#[cfg(test)]
#[path = "combat_partition_tests.rs"]
mod combat_partition_tests;

#[test]
fn freerunning_top_receipts_compile_and_link() {
    use super::CompilePath;
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/monastery-raid-v240.json")).unwrap();
    let mut source: crate::CardSource = serde_json::from_value(fixture["source"].clone()).unwrap();
    source.audit_sidecar.clear();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let cost = card.card.faces[0].freerunning_cost.as_ref().unwrap();
    assert!(
        cost.symbols
            .iter()
            .any(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
    );
    let spell = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Spell)
        .unwrap();
    assert!(
        matches!(vizier_rules::top_exile_play(&spell.program), Some(vizier_rules::TopExilePlay::FreerunningTimed { ordinary_count: 2, maximum }) if maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn freerunning_top_receipts_refuse_unrelated_operands() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/monastery-raid-v240.json")).unwrap();
    let body = fixture["readings"][0]["card"]["abilities"][1]["args"]["body"].clone();
    let original: ir::Program = serde_json::from_value(body.clone()).unwrap();
    let mut scope = Scope {
        resolution: super::bindings::Resolution::Spell,
        ..Scope::default()
    };
    assert!(lower_program(&mut Lowering::default(), &mut scope, &original).is_err());
    let mut scope = Scope {
        resolution: super::bindings::Resolution::Spell,
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    lowering.freerunning_x_costs = 1;
    lower_program(&mut lowering, &mut scope, &original).unwrap();
    let executable = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(matches!(
        vizier_rules::top_exile_play(&executable),
        Some(vizier_rules::TopExilePlay::FreerunningTimed {
            ordinary_count: 2,
            ..
        })
    ));
    for (pointer, value) in [
        (
            "/instructions/0/args/then/instructions/0/args/operation/args/objects/args/count/kind",
            serde_json::json!("EventAmount"),
        ),
        (
            "/instructions/0/args/otherwise/instructions/0/args/operation/args/destination/Exile/visibility",
            serde_json::json!("FaceDown"),
        ),
        (
            "/instructions/1/args/operation/args/results/0",
            serde_json::json!(99),
        ),
        (
            "/instructions/3/args/operation/args/changes/0/args/PlayPermission/cards/args/result",
            serde_json::json!(99),
        ),
        (
            "/instructions/3/args/operation/args/duration",
            serde_json::json!("EndOfTurn"),
        ),
    ] {
        let mut changed = body.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let program: ir::Program = serde_json::from_value(changed).unwrap();
        let mut scope = Scope {
            resolution: super::bindings::Resolution::Spell,
            ..Scope::default()
        };
        let mut lowering = Lowering::default();
        lowering.freerunning_x_costs = 1;
        assert!(
            lower_program(&mut lowering, &mut scope, &program).is_err(),
            "{pointer}"
        );
    }
}

/// Lower the instructions of a delayed combat payload separately, preserving
/// the payment receipt and both branches for the runtime contract check.
pub(super) fn delayed_combat_facts(
    program: &ir::Program,
) -> Option<Vec<super::bindings::DelayedCombatFact>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect {
                result,
                operation:
                    ir::Operation::PayCost {
                        player: ir::PlayerRef::AbilityController,
                        cost,
                        optional: true,
                    },
            } = instruction
            {
                if let [
                    ir::CostPart::PlayerAction {
                        player: ir::PlayerRef::AbilityController,
                        body,
                    },
                ] = cost.parts.as_slice()
                {
                    return Some(super::bindings::DelayedCombatFact::OptionalAction {
                        result: result.0,
                        action: delayed_combat_facts(body)?,
                    });
                }
                return None;
            }
            if let ir::Instruction::Effect { operation, .. } = instruction {
                return operation::delayed_combat_fact(operation);
            }
            if let ir::Instruction::If {
                condition: ir::Condition::PaymentChosen(result),
                then,
                otherwise,
            } = instruction
            {
                return Some(super::bindings::DelayedCombatFact::PaymentChoice {
                    result: result.0,
                    paid: delayed_combat_facts(then)?,
                    declined: delayed_combat_facts(otherwise)?,
                });
            }
            None
        })
        .collect()
}

/// Read a conditional's independent guard and ordered branch instructions.
pub(super) fn point_replacement_facts(
    lowering: &mut Lowering,
    program: &ir::Program,
) -> Option<(
    crate::CounterKind,
    Vec<super::bindings::PointReplacementFact>,
)> {
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let counter = flow::positive_source_counter(lowering, condition)?;
    let facts = then
        .instructions
        .iter()
        .map(|instruction| {
            let ir::Instruction::Effect { operation, .. } = instruction else {
                return None;
            };
            operation::point_replacement_fact(lowering, operation)
        })
        .collect::<Option<Vec<_>>>()?;
    Some((counter, facts))
}

/// Lower each modification without inspecting the replacement event.
pub(super) fn damage_replacement_facts(
    program: &ir::Program,
) -> Option<Vec<super::bindings::DamageReplacementFact>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, .. } = instruction {
                operation::damage_replacement_fact(operation)
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn destruction_replacement_facts(
    program: &ir::Program,
) -> Option<Vec<super::bindings::DestructionReplacementFact>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, .. } = instruction {
                operation::destruction_replacement_fact(operation)
            } else {
                None
            }
        })
        .collect()
}

/// Lower replacement instructions separately, retaining ordering for the
/// consumer that owns the deployed continuation's operand contract.
pub(super) fn draw_replacement_facts(
    program: &ir::Program,
) -> Option<Vec<super::bindings::DrawReplacementFact>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, result } = instruction {
                return operation::draw_replacement_fact(operation, result.0);
            }
            if let ir::Instruction::If {
                condition: ir::Condition::PaymentChosen(result),
                then,
                otherwise,
            } = instruction
            {
                return Some(super::bindings::DrawReplacementFact::PaymentChoice {
                    result: result.0,
                    paid: draw_replacement_facts(then)?,
                    declined: draw_replacement_facts(otherwise)?,
                });
            }
            if let ir::Instruction::If {
                condition:
                    ir::Condition::Compare {
                        left,
                        test:
                            ir::NumberTest::Compare {
                                comparison: ir::Comparison::GreaterOrEqual,
                                value: ir::Expr::Constant(1),
                            },
                    },
                then,
                otherwise,
            } = instruction
                && let Some(result) = super::values::observed_creature_count(left)
            {
                return Some(
                    super::bindings::DrawReplacementFact::CreatureObservedChoice {
                        result,
                        matched: draw_replacement_facts(then)?,
                        otherwise: draw_replacement_facts(otherwise)?,
                    },
                );
            }
            None
        })
        .collect()
}

/// Collect each instruction's typed operands for an alternative-cost branch.
pub(super) fn counted_branch_facts(
    lowering: &mut Lowering,
    program: &ir::Program,
) -> Option<Vec<super::bindings::CountedBranchFact>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, .. } = instruction {
                operation::counted_branch_fact(lowering, operation)
            } else {
                None
            }
        })
        .collect()
}

/// Collect the destination rewrite from a created replacement body.
pub(super) fn departure_exile_fact(body: &ir::Program) -> bool {
    if let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() {
        super::operation::departure_exile_fact(operation)
    } else {
        false
    }
}

/// What the instruction after an effect asks of it.
fn note_next(scope: &mut Scope, result: u32, next: Option<&ir::Instruction>) {
    scope.continuous_next = matches!(
        next,
        Some(ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect { .. },
            ..
        })
    );
    scope.revealed_next = matches!(
        next,
        Some(ir::Instruction::Effect {
            operation: ir::Operation::Reveal { objects },
            ..
        }) if super::objects::selected_result(objects) == Some(result)
    );
}

/// End the frame of one effect, and note what a lowered one did.
fn finish_effect(
    scope: &mut Scope,
    (result, operation, mark): (u32, &ir::Operation, super::emit::Mark),
    next: Option<&ir::Instruction>,
    lowered: bool,
) {
    scope.result = None;
    scope.milled = None;
    scope.revealed_next = false;
    scope.continuous_next = false;
    scope.choosing_opponent = None;
    if lowered {
        if scope.discovered.is_some() {
            scope.emitter.guard_discovered_read(mark);
        }
        super::milled_measure::bind(scope, operation, next);
        super::receipt::note(scope, result, operation, mark);
    }
}

/// Lower each instruction in order. A refused instruction does not stop the
/// ones after it, so one run names every refusal in the body. A payment
/// lowers together with the instruction that tests it.
pub fn lower_program(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<()> {
    if scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == Extent::Whole
        && let Some(arrival) = super::continuous::aura_arrival(program)
    {
        return lower_program(lowering, scope, &arrival);
    }
    if let Some(flat) = super::optional_exile::offered_move(program) {
        return lower_program(lowering, scope, &flat);
    }
    if let Some((slot, _)) = sequence::choose_sacrifice_counter(program) {
        return sequence::chosen_pair_emit::emit(
            scope,
            slot,
            1,
            crate::CounterKind::MinusOneMinusOne,
        )
        .ok_or_else(|| {
            lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("choice without a shared-controller pair of targets"),
            )
        });
    }
    if super::flow::ownership::conditional_life(scope, program) {
        return Ok(());
    }
    if let Some(result) = super::mana::mana_choice::choice_among(lowering, scope, program) {
        return result;
    }
    if let Some(result) = return_after::arrival(lowering, scope, program) {
        return result;
    }
    if let Some(result) = super::object_payments::lower(lowering, scope, program) {
        return result;
    }
    if let Some(result) = super::public_choice::lower(lowering, scope, program) {
        return result;
    }
    if super::role::reflexive_fight(scope, program).is_some() {
        return Ok(());
    }
    if let Some(result) = super::tokens::scheduled(lowering, scope, program) {
        return result;
    }
    if let Some(result) = super::hands::lower(lowering, scope, program) {
        return result;
    }
    if scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && let Some(result) = super::inspection::lower(lowering, scope, program)
    {
        return result;
    }
    let outer_numbers = scope.bound_numbers.len();
    let outer_destroyed = scope.destroyed;
    let outer_removal = scope.removal;
    // Each block owns its snapshot results. A choice of branch cannot
    // publish a register that is undefined along the other path, and it
    // reads each set that was bound before it.
    let outer_affected = scope.affected_sets.clone();
    let outer_cards = scope.card_sets.enter();
    let outer_search = super::search::enter_block(scope);
    let entered_with_guess = scope.guess.is_some();
    let unread = scope.unread_choice.is_some();
    let mut result = lower_sequence(lowering, scope, program);
    result = finish::check(lowering, scope, program, result);
    if result.is_ok() && !entered_with_guess && scope.guess.is_some() {
        result = Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("a guess without its result test"),
        ));
    }
    // A choice whose answer nothing reads would lose the printed meaning.
    if result.is_ok() && !unread && scope.unread_choice.is_some() {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("chosen value that no instruction reads"),
        );
        result = Err(Refused);
    }
    scope.affected_sets = outer_affected;
    scope.card_sets.leave(&outer_cards, scope.emitter.depth());
    super::search::leave_block(scope, &outer_search);
    scope.bound_numbers.truncate(outer_numbers);
    scope.destroyed = outer_destroyed;
    scope.removal = outer_removal;
    result
}

fn check_receipt_consumer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    position: usize,
) -> bool {
    let mut refused = false;
    if scope.prevention_receipt.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateDelayedTrigger { .. },
                ..
            }
        )
    {
        scope.prevention_receipt = None;
    }
    if let Some(stage) = scope.library_decision
        && !stage.accepts(instruction)
        && !super::card_sets::adopt_look(scope, stage)
    {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("private library decision continuation"),
        );
        scope.library_decision = None;
        refused = true;
    }
    if matches!(
        scope.library_transfer,
        Some(super::library_transfer::LibraryTransfer::Pending { .. })
    ) && !matches!(
        instruction,
        ir::Instruction::Effect {
            operation: ir::Operation::Shuffle { .. },
            ..
        }
    ) {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("library transfer shuffle"),
            );
        });
        scope.library_transfer = None;
        refused = true;
    }
    if scope.object_coins.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Destroy { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |l| {
            l.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("object coin consumer"),
            )
        });
        scope.object_coins = None;
        refused = true;
    }
    if scope.attached_artifact_copy.is_some() && !matches!(instruction, ir::Instruction::If { .. })
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("attached artifact copy consumer"),
            );
        });
        scope.attached_artifact_copy = None;
        refused = true;
    }
    // A candidate grant is optional; a consumed skip, however, must
    // be completed by the next instruction in the deployed contract.
    if scope.source_untap == Some(super::bindings::SourceUntapFact::Shroud)
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect { .. },
                ..
            }
        )
    {
        scope.source_untap = None;
    }
    if scope.source_untap == Some(super::bindings::SourceUntapFact::Skip)
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::SetTapped {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    tapped: true
                },
                ..
            }
        )
    {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("source untap completion"),
        );
        refused = true;
        scope.source_untap = None;
    }
    refused
}

fn check_pending_step(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instructions: &[ir::Instruction],
    position: usize,
) -> Lowered<()> {
    if let Some(stage) = scope.hand_exchange {
        let expected = match stage {
            super::bindings::HandExchange::Moved { .. } => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::Search { .. },
                    ..
                }
            ),
            super::bindings::HandExchange::Searched { .. } => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::Move { .. },
                    ..
                }
            ),
            super::bindings::HandExchange::Returned { .. } => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::Shuffle { .. },
                    ..
                }
            ),
        };
        if !expected {
            return Err(lowering.refuse(
                "Instruction",
                &instructions[position],
                NodeCapability::Binding("hand exchange continuation"),
            ));
        }
    }
    if scope.extent == Extent::Whole
        && scope.source_ante_payment.is_some()
        && !matches!(&instructions[position], ir::Instruction::If { .. })
    {
        return Err(lowering.refuse(
            "Instruction",
            &instructions[position],
            NodeCapability::Binding("source ante receipt"),
        ));
    }
    if let Some(stage) = scope.private_hand_choice {
        let expected = match stage {
            super::bindings::PrivateHandChoice::Observed { .. } => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::ChooseObjects { .. },
                    ..
                }
            ),
            super::bindings::PrivateHandChoice::Selected { .. } => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::DiscardObjects { .. },
                    ..
                }
            ),
        };
        if !expected {
            return Err(lowering.refuse(
                "Instruction",
                &instructions[position],
                NodeCapability::Binding("private hand choice continuation"),
            ));
        }
    }
    if let Some(stage) = scope.hand_symbols {
        let expected = match stage {
            super::bindings::HandSymbols::Selected(_) => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::Reveal { .. },
                    ..
                }
            ),
            super::bindings::HandSymbols::Revealed(_) => matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::GainLife { .. },
                    ..
                }
            ),
        };
        if !expected {
            return Err(lowering.at(PathStep::Index(position), |lowering| {
                lowering.refuse(
                    "Instruction",
                    &instructions[position],
                    NodeCapability::Engine(
                        "hand selection with no settlement but the deployed ones",
                    ),
                )
            }));
        }
    }
    if scope
        .compound_search
        .as_ref()
        .is_some_and(|binding| binding.step == super::bindings::SearchStep::Complete)
    {
        return Err(lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                &instructions[position],
                NodeCapability::Binding("completed library search continuation"),
            )
        }));
    }
    if !matches!(
        &instructions[position],
        ir::Instruction::Effect {
            operation: ir::Operation::DealDamage { .. },
            ..
        }
    ) && !super::move_results::reads_revealed_hand(&instructions[position])
        && !super::guess::tests_answer(&instructions[position])
    {
        scope.revealed_hand = None;
    }
    if matches!(scope.guess, Some(super::guess::Receipt::Card { .. }))
        && !super::guess::tests_answer(&instructions[position])
    {
        return Err(lowering.refuse(
            "Instruction",
            &instructions[position],
            NodeCapability::Binding("the result of a private card guess"),
        ));
    }
    if let Some(stakes) = scope.life_stakes
        && !super::coin::accepts_stakes(stakes, &instructions[position])
    {
        return Err(lowering.refuse(
            "Instruction",
            &instructions[position],
            NodeCapability::Binding("life stakes sequence"),
        ));
    }
    if let Some(process) = scope.coin_process
        && !super::coin::accepts(process, &instructions[position])
    {
        return Err(lowering.refuse(
            "Instruction",
            &instructions[position],
            NodeCapability::Binding("coin process sequence"),
        ));
    }
    if scope.color_choice_payment.is_some()
        && !matches!(&instructions[position], ir::Instruction::If { .. })
    {
        return Err(lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                &instructions[position],
                NodeCapability::Binding("color choice payment consumer"),
            )
        }));
    }
    if scope.exile_draw.is_some()
        && !matches!(
            &instructions[position],
            ir::Instruction::ForEachPlayer { .. }
        )
    {
        return Err(lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                &instructions[position],
                NodeCapability::Binding("exile transition consumer"),
            )
        }));
    }
    if let Some(payment) = scope.tap_mana_payment {
        let expected = if payment.in_branch {
            matches!(
                &instructions[position],
                ir::Instruction::Effect {
                    operation: ir::Operation::AddMana { .. },
                    ..
                }
            )
        } else {
            matches!(&instructions[position], ir::Instruction::If { .. })
        };
        if !expected {
            return Err(lowering.at(PathStep::Index(position), |lowering| {
                lowering.refuse(
                    "Instruction",
                    &instructions[position],
                    NodeCapability::Binding("tap payment consumer"),
                )
            }));
        }
    }

    Ok(())
}

/// Whether the instruction is a loop in which each player draws.
fn draws_by_player(instruction: Option<&ir::Instruction>) -> bool {
    let Some(ir::Instruction::ForEachPlayer { body, .. }) = instruction else {
        return false;
    };
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Draw { .. },
            ..
        }]
    )
}

fn top_play_candidate(scope: &Scope, instructions: &[ir::Instruction]) -> bool {
    // The permission that a later exile ends has a resolver that accepts a
    // complete procedure only. Mark a possible consumer; the two node owners
    // validate its operands.
    scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && instructions.len() == 2
        && matches!(&instructions[1], ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect {
                    changes,
                    duration: ir::Duration::UntilAnotherExiled { .. },
                    ..
                }, ..
            } if matches!(changes.as_slice(), [ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { .. })]))
}

/// Check the next consumer before emitting it. A rejected instruction must
/// not consume any receipt from the previous operation.
fn accepts_pending_input(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    position: usize,
) -> Lowered<bool> {
    if scope.counter_mana_conversion.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Keyword {
                    action: ir::KeywordAction::Convert { .. },
                    ..
                },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("counter mana conversion continuation"),
        ));
    }
    if !scope.in_repeated_choice
        && scope.repeated_choice.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Move { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("repeated choice with no destination but a move"),
            );
        });
        scope.repeated_choice = None;
        return Ok(false);
    }
    if scope.attached_payment.is_some() && !matches!(instruction, ir::Instruction::If { .. }) {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("attached payment consumer"),
            );
        });
        scope.attached_payment = None;
        return Ok(false);
    }
    if scope.batch_payment.is_some() && !matches!(instruction, ir::Instruction::If { .. }) {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("batch payment consumer"),
            );
        });
        scope.batch_payment = None;
        return Ok(false);
    }
    if scope.random_opponent
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("random opponent that only a continuous effect can read"),
            );
        });
        return Ok(false);
    }
    if scope.variable_payment.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::DealDamage { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("variable payment consumer"),
            );
        });
        return Ok(false);
    }
    if scope.creature_damage_protection
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::DealDamage { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("creature damage protection consumer"),
            );
        });
        scope.creature_damage_protection = false;
        return Ok(false);
    }
    if let Some(pile) = scope.cloak_disguise_pile
        && !pile.accepts(instruction)
    {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("cloak disguise pile consumer"),
        );
        scope.cloak_disguise_pile = None;
        return Ok(false);
    }
    if scope.cloak_target_pile.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Manifest { .. },
                ..
            }
        )
    {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("cloak pile consumer"),
        );
        scope.cloak_target_pile = None;
        return Ok(false);
    }
    if scope.face_down_top_exile.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateDelayedTrigger { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("face-down top exile that only a delayed trigger can read"),
            );
        });
        scope.face_down_top_exile = None;
        return Ok(false);
    }
    if scope.chosen_damage_source.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateReplacement { .. },
                ..
            }
        )
    {
        lowering.at(PathStep::Index(position), |lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("chosen damage source consumer"),
            );
        });
        return Ok(false);
    }

    Ok(true)
}

/// The tests that a position in a sequence must pass before its owner runs.
fn check_sequence_position(
    lowering: &mut Lowering,
    scope: &mut Scope,
    sequence: super::event_successor::Sequence,
    instructions: &[ir::Instruction],
    position: usize,
) -> Lowered<()> {
    let current = &instructions[position];
    sequence.at(scope, instructions, position);
    super::event_successor::check_after_move(lowering, scope, current, position)?;
    check_spent_x(lowering, scope, current)
}

/// Whether the last of these instructions creates a trigger.
fn ends_with_new_trigger(instructions: &[ir::Instruction]) -> bool {
    matches!(
        instructions,
        [
            ..,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateDelayedTrigger { .. }
                    | ir::Operation::CreateTrigger { .. },
                ..
            }
        ]
    )
}

// A group shares its enclosing receipt scope. Branches enter through
// lower_program so a result from an unchosen arm cannot escape.
pub(super) fn lower_sequence(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<()> {
    let sequence = super::event_successor::Sequence::enter(scope);
    if scope.named_takers.is_none() {
        scope.named_takers = Some(super::loop_takers::Named::of(program));
    }
    let lowered = lowering.field("instructions", |lowering| {
        let joined = super::permitted_after::joined(&program.instructions);
        let instructions = &*super::keyword_gains::written(&joined);
        scope.top_play_candidate = top_play_candidate(scope, instructions);
        let mut refused = false;
        let mut group = None;
        let mut position = 0;
        let outer_follows = lowering.follows;
        while position < instructions.len() {
            let current = &instructions[position];
            // Payments of one colored or generic cost and their damage.
            if position == 0
                && let Some(result) =
                    super::individual_payment::lower(lowering, scope, instructions)
            {
                result?;
                position = instructions.len();
                continue;
            }
            lowering.follows = outer_follows || position + 1 < instructions.len();
            lowering.exit_unobserved =
                !outer_follows && super::spell_self::exit_unobserved(instructions, position);
            check_sequence_position(lowering, scope, sequence, instructions, position)?;
            let outer_final = scope.final_step;
            scope.final_step = scope.extent == Extent::Whole && position + 1 == instructions.len();
            let spent_x = super::flow::payment::spent_x_instruction(lowering, scope, current);
            scope.final_step = outer_final;
            if let Some(result) = spent_x {
                result?;
                position += 1;
                continue;
            }
            if let Some((consumed, result)) =
                super::operation::unpreventable_branches(lowering, scope, instructions, position)
            {
                result?;
                position += consumed;
                continue;
            }
            if scope.linked_payment.is_some() || (position == 0 && scope.extent == Extent::Whole) {
                let outer_final = scope.final_step;
                scope.final_step =
                    scope.extent == Extent::Whole && position + 1 == instructions.len();
                let result = super::linked_payment::instruction(lowering, scope, current);
                scope.final_step = outer_final;
                if let Some(result) = result {
                    result?;
                    position += 1;
                    continue;
                }
            }
            if scope.alternate_top_branch
                && !matches!(
                    current,
                    ir::Instruction::Effect {
                        operation: ir::Operation::Move { .. },
                        ..
                    }
                )
            {
                return Err(lowering.refuse(
                    "Instruction",
                    current,
                    NodeCapability::Slot("alternate top branch effect"),
                ));
            }
            if position == 0
                && scope.extent == Extent::Whole
                && let Some(start) = super::aura_group::Pending::start(lowering, scope, current)
            {
                group = Some(start);
                position += 1;
                continue;
            }
            if let Some(pending) = group.take() {
                group = lowering.at(PathStep::Index(position), |l| {
                    pending
                        .consume(scope, current, position + 1 == instructions.len())
                        .map_err(|()| {
                            l.refuse(
                                "Instruction",
                                current,
                                NodeCapability::Binding("linked exile group"),
                            )
                        })
                })?;
                position += 1;
                continue;
            }
            check_next_consumer(lowering, scope, current)?;
            if scope.coordinated_taps.is_some() || super::coordinated_taps::start(scope, current) {
                lowering.at(PathStep::Index(position), |l| {
                    super::coordinated_taps::instruction(
                        l,
                        scope,
                        current,
                        position + 1 == instructions.len(),
                    )
                })?;
                position += 1;
                continue;
            }
            if scope.permanent_round.is_some() {
                lowering.at(PathStep::Index(position), |l| {
                    super::permanent_round::instruction(l, scope, &instructions[position])
                })?;
                position += 1;
                continue;
            }
            if scope.consultation.is_some()
                && !matches!(&instructions[position], ir::Instruction::Effect { .. })
            {
                return Err(lowering.refuse(
                    "Instruction",
                    &instructions[position],
                    NodeCapability::Binding("named library consultation continuation"),
                ));
            }
            check_pending_step(lowering, scope, instructions, position)?;
            if scope.opponent_sacrifice_pending {
                return Err(lowering.at(PathStep::Index(position), |l| {
                    l.refuse(
                        "Instruction",
                        &instructions[position],
                        NodeCapability::Binding("opponent sacrifice must end its continuation"),
                    )
                }));
            }
            if lowering
                .meld
                .as_ref()
                .is_some_and(|stage| !stage.accepts(&instructions[position]))
            {
                return Err(lowering.at(PathStep::Index(position), |l| {
                    l.refuse(
                        "Instruction",
                        &instructions[position],
                        NodeCapability::Engine(
                            "meld beside an instruction that is none of its steps",
                        ),
                    )
                }));
            }
            refused |= check_receipt_consumer(lowering, scope, &instructions[position], position);
            if !accepts_pending_input(lowering, scope, current, position)? {
                refused = true;
                position += 1;
                continue;
            }
            if let Some(result) = operation::damage_receipt_tap(scope, &instructions[position..]) {
                refused |= result.is_err();
                position += 2;
                continue;
            }
            refused |=
                super::loop_takers::record(lowering, scope, &instructions[position]).is_err();
            // An exile of all creatures waits for a draw that reads it only
            // when that draw comes next.
            scope.draw_loop_follows = draws_by_player(instructions.get(position + 1));
            let parent = scope.extent;
            let outer_follows = lowering.damage_follows;
            lowering.damage_follows |=
                super::operation::deals_damage(&instructions[position + 1..]);
            let outer_final = scope.final_step;
            let outer_whole_step = scope.whole_step;
            let outer_delay = scope.before_delay;
            let outer_registration = scope.pending_registration;
            scope.pending_registration =
                parent == Extent::Whole && contains_registration(&instructions[position + 1..]);
            // A single contribution group can consume multiple instructions.
            // Each member shares the later registration's capture layout.
            scope.before_delay =
                parent == Extent::Whole && ends_with_new_trigger(&instructions[position + 1..]);
            scope.final_step = parent == Extent::Whole && position + 1 == instructions.len();
            scope.whole_step = parent == Extent::Whole;
            scope.test_follows = matches!(
                instructions.get(position + 1),
                Some(ir::Instruction::If { .. })
            );
            scope.counter_sacrifice_follows = instructions
                .get(position + 1)
                .is_some_and(super::flow::sacrifices_emptied_source);
            let (consumed, lowered) = lower_step(lowering, scope, parent, instructions, position);
            if scope.counter_mana_conversion.is_some()
                && position != 0
                && scope
                    .counter_mana_conversion
                    .is_some_and(|(_, _, complete)| !complete)
            {
                return Err(lowering.refuse(
                    "Instruction",
                    current,
                    NodeCapability::Binding("counter mana production position"),
                ));
            }
            lowering.damage_follows = outer_follows;
            scope.final_step = outer_final;
            scope.whole_step = outer_whole_step;
            scope.before_delay = outer_delay;
            scope.pending_registration = outer_registration;
            scope.extent = parent;
            refused |= lowered.is_err();
            position += consumed;
        }
        lowering.follows = outer_follows;
        if scope.extent == Extent::Whole
            && scope.linked_payment.is_some()
            && scope.linked_payment != Some(super::linked_payment::Stage::Complete)
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("unfinished linked exile payment"),
            ));
        }
        if group.is_some() {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("unreturned Aura group"),
            ));
        }
        refused |= super::life_payment::close(lowering, scope, program);
        refused |= unused_bindings::check(lowering, scope, program);

        if refused { Err(Refused) } else { Ok(()) }
    });
    sequence.leave(scope);
    lowered
}

/// Lower the instruction at `position` with its own owner. The result is the
/// count of instructions that it consumed.
fn lower_step(
    lowering: &mut Lowering,
    scope: &mut Scope,
    parent: Extent,
    instructions: &[ir::Instruction],
    position: usize,
) -> (usize, Lowered<()>) {
    match &instructions[position] {
        // The flow owner lowers a payment together with the test
        // that reads it.
        ir::Instruction::Effect {
            operation: ir::Operation::PayCost { .. } | ir::Operation::BatchOptionalPayments { .. },
            ..
        }
        | ir::Instruction::If { .. }
        | ir::Instruction::Optional { .. } => {
            // A conditional guards only its own branch. Flow checks
            // whether a payment pair or optional instruction is sole.
            if matches!(instructions[position], ir::Instruction::If { .. }) {
                scope.extent = Extent::Branch;
            }
            super::play_offered_exile::note(scope, &instructions[position..]);
            flow::lower_at(lowering, scope, instructions, position)
        }
        ir::Instruction::Effect { .. }
        | ir::Instruction::Group(..)
        | ir::Instruction::Repeatable(..)
        | ir::Instruction::ForEachPlayer { .. }
        | ir::Instruction::ChooseOne { .. }
        | ir::Instruction::RepeatableWithLimit { .. }
        | ir::Instruction::ForEachObject { .. }
        | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        | ir::Instruction::ForEachPlayerInChosenOrder { .. } => {
            super::play_offered_exile::note(scope, &instructions[position..]);
            // A complete temporary exile is one atomic effect.
            let temporary_exile = parent == Extent::Whole
                && instructions.len() == 2
                && return_after::pair(instructions).is_some();
            if instructions.len() != 1 && !temporary_exile {
                scope.extent = Extent::Step;
            }
            // Pass only the consumer's typed dependency to the producer.
            // A nested block cannot inherit the outer sequence's binding.
            let dependency =
                operation::source_count::dependency(scope, parent, position, instructions);
            let outer = std::mem::replace(&mut scope.source_count_dependency, dependency);
            let result = lowering.at(PathStep::Index(position), |lowering| {
                lower_instruction(lowering, scope, &instructions[position..])
            });
            scope.source_count_dependency = outer;
            match result {
                Ok(consumed) => (consumed, Ok(())),
                Err(error) => (1, Err(error)),
            }
        }
    }
}

#[path = "unused_bindings.rs"]
mod unused_bindings;

/// A body that repeats for each point of the amount of the event.
fn event_amount_repetition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (amount, body): (&ir::Expr, &ir::Program),
) -> Lowered<usize> {
    if scope.extent != Extent::Whole
        || scope.resolution != super::bindings::Resolution::Triggered
        || scope.life_loss_repeat.is_some()
        || !scope.emitter.program_is_empty()
        || !matches!(amount, ir::Expr::EventAmount)
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("event amount repetition"),
        ));
    }
    scope.life_loss_repeat = Some(super::bindings::LifeLossRepeat::Start);
    let lowered = lowering.field("body", |lowering| lower_sequence(lowering, scope, body));
    let completed =
        scope.life_loss_repeat.take() == Some(super::bindings::LifeLossRepeat::Complete);
    lowered?;
    if !completed {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("completed event amount repetition"),
        ));
    }
    Ok(1)
}

/// An Aura change and a chosen damage source each wait for one operation.
fn check_announced_consumer(
    lowering: &mut Lowering,
    scope: &Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    if scope.aura_change.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Attach { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("expected Aura attachment"),
        ));
    }
    if scope.chosen_damage_source.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateReplacement { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("chosen damage source consumer"),
        ));
    }
    Ok(())
}

/// Lower the first instruction of `rest` and return how many instructions
/// it consumed. A library search consumes the instructions that reveal,
/// move and shuffle what it found, because the engine resumes the search
/// and the shuffle after it as one effect.
pub(super) fn lower_instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rest: &[ir::Instruction],
) -> Lowered<usize> {
    let instruction = &rest[0];
    super::keyword_action::note_card_result(lowering, scope, instruction);
    if scope.combat_partition == Some(super::bindings::CombatPartition::Divided)
        && !matches!(instruction, ir::Instruction::ForEachObject { .. })
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("combat partition consumer"),
        ));
    }
    if matches!(
        scope.combat_partition,
        Some(
            super::bindings::CombatPartition::Defender(_)
                | super::bindings::CombatPartition::Attacker(_)
                | super::bindings::CombatPartition::Chosen(_)
                | super::bindings::CombatPartition::Complete
        )
    ) && !matches!(instruction, ir::Instruction::Effect { .. })
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("combat partition operand"),
        ));
    }
    if matches!(
        scope.counter_control,
        Some(
            super::bindings::CounterControl::Announced { .. }
                | super::bindings::CounterControl::Counters { .. }
                | super::bindings::CounterControl::Control { .. }
                | super::bindings::CounterControl::Untapped { .. }
        )
    ) {
        if let ir::Instruction::Effect { operation, .. } = instruction {
            return operation::lower_operation(lowering, scope, operation).map(|()| 1);
        }
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("counter and control operands"),
        ));
    }
    if scope.draw_settlement.is_some()
        && let Some(result) = draw_settlement::instruction(lowering, scope, instruction, None)
    {
        return result.map(|()| 1);
    }
    if scope.in_repeated_choice
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::ChooseValue { .. } | ir::Operation::RepeatProcess,
                ..
            }
        )
    {
        // A pass starts again from the state, so no amount or set adds up
        // over the passes.
        let gap = if matches!(
            instruction,
            ir::Instruction::ForEachPlayer { .. }
                | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        ) {
            "an amount kept for each player across the passes of a repeat"
        } else {
            "this instruction inside a repeat of a chosen card"
        };
        return Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)));
    }
    if !scope.in_repeated_choice
        && scope.repeated_choice.is_some()
        && !matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Move { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("repeated choice with no destination but a move"),
        ));
    }
    check_announced_consumer(lowering, scope, instruction)?;
    if let Some(result) = super::voting_choices::advance(lowering, scope, instruction) {
        return result.map(|()| 1);
    }
    // This host payment is offered before the program and its receipt must
    // be consumed by the immediately following final instruction.
    if matches!(
        scope.payment.as_ref().map(|payment| &payment.cost),
        Some(crate::ResolutionPaymentCostSpec::PerSelectedPermanent { .. })
    ) && !scope.selections.is_empty()
    {
        let ir::Instruction::Effect {
            operation: operation @ ir::Operation::SetTapped { .. },
            ..
        } = instruction
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("paid selection consumer"),
            ));
        };
        return paid_untap::set_tapped(lowering, scope, operation).map(|()| 1);
    }
    if let Some(sequence) = super::continuous::combine(lowering, scope, rest) {
        return sequence;
    }
    // The runtime stages relocation before a library reorder or populate.
    // Keep the announcement's target validation ahead of both effects.
    if scope.resolution == super::bindings::Resolution::Spell
        && scope.emitter.body_is_empty()
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Move {
                        objects,
                        destination,
                        qualifiers,
                    },
                ..
            },
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Surveil {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        ..
                    }
                    | ir::Operation::Keyword {
                        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        action: ir::KeywordAction::Populate { times: None },
                    },
                ..
            },
        ] = rest
        && (!matches!(
            &rest[1],
            ir::Instruction::Effect {
                operation: ir::Operation::Keyword { .. },
                ..
            }
        ) || scope.bindings.first_target_type == Some(crate::PermanentType::Creature))
        && super::movement::staged_target_move(
            lowering,
            scope,
            objects,
            destination,
            qualifiers,
            matches!(
                &rest[1],
                ir::Instruction::Effect {
                    operation: ir::Operation::Keyword { .. },
                    ..
                }
            ),
        )?
    {
        return Ok(1);
    }
    match instruction {
        ir::Instruction::Effect {
            result,
            operation: operation @ ir::Operation::ChooseAndPay { .. },
        } => paid_untap::choose(lowering, scope, operation, result.0).map(|()| 1),
        // The copies are made where the offer that casts them starts.
        ir::Instruction::Effect {
            result,
            operation: operation @ ir::Operation::CopyCards { .. },
        } if offered_copies::cast_next(rest, result.0) => {
            offered_copies::record(lowering, scope, operation, result.0).map(|()| 1)
        }
        // The move and its return are one effect, not a delayed trigger.
        ir::Instruction::Effect { .. } if return_after::pair(rest).is_some() => {
            let (objects, ends) = return_after::pair(rest).expect("checked temporary exile");
            return_after::lower(lowering, scope, rest, objects, ends)?;
            Ok(2)
        }
        ir::Instruction::Effect { .. }
            if scope.whole_step
                && scope.emitter.body_is_empty()
                && sequence::opponent_drain(rest).is_some() =>
        {
            let amount = sequence::opponent_drain(rest).expect("checked loss receipt");
            lowering.field("operation", |lowering| {
                sequence::emit_opponent_drain(lowering, scope, amount)
            })?;
            Ok(2)
        }
        // The draw and the discard that follows it are one action, which
        // waits for the discard as the engine resumes it.
        ir::Instruction::Effect { .. }
            if scope.whole_step
                && matches!(
                    scope.resolution,
                    super::bindings::Resolution::Activated | super::bindings::Resolution::Spell
                )
                && scope.bindings.single_player_target()
                && scope.emitter.body_is_empty()
                && sequence::targeted_draw_then_discard(rest).is_some() =>
        {
            let (player, draw, discard) =
                sequence::targeted_draw_then_discard(rest).expect("checked player pair");
            let player = players::lower_player(lowering, scope, player)?;
            sequence::emit_player_draw_discard(scope, player, draw, discard, false);
            Ok(2)
        }
        ir::Instruction::Effect { .. } if sequence::draw_then_discard(rest).is_some() => {
            let (draw, discard) = sequence::draw_then_discard(rest).expect("checked pair");
            super::receipt::draw_then_discard(scope, rest, draw, discard);
            Ok(2)
        }
        ir::Instruction::Effect { .. }
            if rest.len() == 2
                && scope.emitter.body_is_empty()
                && sequence::color_draw_then_discard(rest).is_some() =>
        {
            let (draw, discard) = sequence::color_draw_then_discard(rest).expect("checked pair");
            sequence::emit_color_draw_then_discard(lowering, scope, draw, discard)?;
            Ok(2)
        }
        ir::Instruction::Effect {
            result,
            operation: operation @ ir::Operation::Search { .. },
        } => {
            let mark = scope.emitter.mark();
            let consumed = lowering.field("operation", |lowering| {
                search::lower(lowering, scope, result, operation, &rest[1..])
            })?;
            super::receipt::elected::note(scope, result.0, operation, mark);
            Ok(consumed)
        }
        // A result nobody reads needs no binding. A later reference to an
        // unbound result is refused where it reads it.
        ir::Instruction::Effect { result, operation } => {
            if scope
                .removal
                .is_some_and(|removal| removal.result == result.0)
            {
                return Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Binding("duplicate counter removal result"),
                ));
            }
            if scope.destroyed.is_some_and(|set| set.result == result.0) {
                return Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Binding("duplicate destruction result"),
                ));
            }
            scope.batch_moves.remove(&result.0);
            scope.result = Some(result.0);
            super::amass_result::note_readers(scope, result.0, operation, &rest[1..]);
            note_next(scope, result.0, rest.get(1));
            let mark = scope.emitter.mark();
            let lowered = lowering.field("operation", |lowering| {
                super::reflexive::after_excess(lowering, scope, operation)
                    .unwrap_or_else(|| operation::lower_operation(lowering, scope, operation))
            });
            finish_effect(
                scope,
                (result.0, operation, mark),
                rest.get(1),
                lowered.is_ok(),
            );
            lowered.map(|()| 1)
        }
        ir::Instruction::Group(program) => lower_group(lowering, scope, program),
        ir::Instruction::Repeatable(program) => {
            super::repeat_process::lower(lowering, scope, program).map(|()| 1)
        }
        ir::Instruction::RepeatableWithLimit { amount, body }
            if !matches!(amount, ir::Expr::EventAmount) =>
        {
            super::repeat_process::lower_capped(lowering, scope, instruction, amount, body)
                .map(|()| 1)
        }
        ir::Instruction::RepeatableWithLimit { amount, body } => {
            event_amount_repetition(lowering, scope, instruction, (amount, body))
        }
        ir::Instruction::ForEachObject {
            objects,
            binding,
            body,
        } if scope.combat_partition == Some(super::bindings::CombatPartition::Divided) => {
            partition_attackers(lowering, scope, instruction, objects, binding, body).map(|()| 1)
        }
        ir::Instruction::ForEachObject {
            objects,
            binding,
            body,
        } => super::object_loop::lower(lowering, scope, instruction, objects, binding, body)
            .map(|()| 1),
        ir::Instruction::ForEachPlayer { .. } => {
            if partition_defenders_applies(scope, instruction) {
                partition_defenders(lowering, scope, instruction).map(|()| 1)
            } else if scope.coin_process.is_some() {
                super::coin::each_player(lowering, scope, instruction).map(|()| 1)
            } else if let Some(lowered) =
                super::player_loop::permitted_exile(lowering, scope, instruction, &rest[1..])
            {
                lowered
            } else if let Some(lowered) = super::secret_choice::lower(lowering, scope, rest) {
                lowered
            } else if let Some(lowered) =
                super::each_player_choice::lower_passed(lowering, scope, rest)
            {
                lowered
            } else if let Some(lowered) =
                super::assimilate::of_each_opponent(lowering, scope, instruction)
            {
                lowered.map(|()| 1)
            } else {
                for_each_player(lowering, scope, instruction).map(|()| 1)
            }
        }
        ir::Instruction::ForEachPlayerInTurnOrder { .. }
            if matches!(scope.coin_process, Some(super::coin::Process::Start)) =>
        {
            scope.coin_process = None;
            super::permanent_round::instruction(lowering, scope, instruction).map(|()| 1)
        }
        ir::Instruction::ChooseOne {
            decider,
            options,
            offered,
        } => super::resolution_choice::lower(
            lowering,
            scope,
            instruction,
            decider,
            options,
            offered.as_ref(),
        )
        .map(|()| 1),
        ir::Instruction::ForEachPlayerInChosenOrder { .. } => {
            super::play_cards::lower_per_owner(lowering, scope, instruction)
                .unwrap_or_else(|| {
                    Err(lowering.refuse(
                        "Instruction",
                        instruction,
                        NodeCapability::Engine(
                            "a loop over players in an order that the controller chooses",
                        ),
                    ))
                })
                .map(|()| 1)
        }
        ir::Instruction::ForEachPlayerInTurnOrder { .. } => {
            super::player_loop::lower(lowering, scope, instruction).map(|()| 1)
        }
        ir::Instruction::If { .. } | ir::Instruction::Optional { .. } => {
            Err(lowering.refuse("Instruction", instruction, NodeCapability::Lowering))
        }
    }
}

fn partition_defenders_applies(scope: &Scope, instruction: &ir::Instruction) -> bool {
    scope.controlled_attack_declaration
        && scope.whole_step
        && scope.combat_partition.is_none()
        && matches!(
            instruction,
            ir::Instruction::ForEachPlayer {
                players: ir::PlayerSet::Matching { .. },
                ..
            }
        )
}

fn partition_defenders(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let ir::Instruction::ForEachPlayer {
        players:
            ir::PlayerSet::Matching {
                binding: scoped,
                condition,
            },
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("defending players"),
        ));
    };
    if !scope.emitter.program_is_empty()
        || scope.bindings.announces()
        || !matches!(condition.as_ref(), ir::Condition::PlayerIn { player: ir::PlayerRef::Bound(player), players: ir::PlayerSet::Scoped } if player.0 == scoped.0)
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("defending players"),
        ));
    }
    scope.combat_partition = Some(super::bindings::CombatPartition::Defender(binding.0));
    lowering.field("body", |lowering| lower_sequence(lowering, scope, body))?;
    if scope.combat_partition != Some(super::bindings::CombatPartition::Divided) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("defender piles"),
        ));
    }
    Ok(())
}

fn partition_attackers(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: &ir::LoopBinding,
    body: &ir::Program,
) -> Lowered<()> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    if !scope.whole_step
        || !scope.final_step
        || !matches!(objects.battlefield_filter(),
        Some(ir::ObjectFilter::AllOf(parts)) if matches!(parts.as_slice(),
            [ir::ObjectFilter::CardType(CardType::Creature),
             ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
             ir::ObjectFilter::Attacking]))
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("attacking creatures"),
        ));
    }
    scope.combat_partition = Some(super::bindings::CombatPartition::Attacker(binding.0));
    lowering.field("body", |lowering| lower_sequence(lowering, scope, body))?;
    if scope.combat_partition.take() != Some(super::bindings::CombatPartition::Complete) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("labeled block restriction"),
        ));
    }
    Ok(())
}

/// A player-specific amount is evaluated inside the loop. A shared
/// amount, in contrast, is evaluated before visiting the recipient set
/// (608.2h, 121.2c). The body owns no choices or exported results.
fn for_each_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    if scope
        .destruction_payment
        .as_ref()
        .is_some_and(|stage| stage.payment.is_some() && stage.player.is_none())
    {
        return destruction_payment_loop(lowering, scope, instruction);
    }
    if let Some((receipt, None, false)) = scope.subgame {
        let ir::Instruction::ForEachPlayer {
            players:
                ir::PlayerSet::Matching {
                    binding: matched,
                    condition,
                },
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        } = instruction
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Slot("subgame result loop"),
            ));
        };
        let (condition, result_players) = if let ir::Condition::Not(inner) = condition.as_ref() {
            (inner.as_ref(), crate::SubgameResultPlayers::Nonwinners)
        } else {
            (condition.as_ref(), crate::SubgameResultPlayers::Winners)
        };
        if !scope.final_step
            || body.instructions.len() != 1
            || scope.loop_player.is_some()
            || !matches!(condition, ir::Condition::WonSubgame { player: ir::PlayerRef::Bound(player), result } if player.0 == matched.0 && result.0 == receipt)
        {
            return Err(lowering.refuse(
                "PlayerSet",
                instruction,
                NodeCapability::Binding("subgame result players"),
            ));
        }
        let players = scope.emitter.parameter(vizier_rules::ValueType::PlayerSet);
        let player = scope.emitter.register(vizier_rules::ValueType::Player);
        scope.subgame = Some((receipt, Some(result_players), false));
        scope.loop_player = Some((binding.0, player));
        scope.emitter.open_block();
        let result = lowering.field("body", |lowering| lower_program(lowering, scope, body));
        scope.loop_player = None;
        let operations = scope.emitter.close_block();
        result?;
        scope.emitter.push(vizier_rules::Operation::ForEach {
            collection: players,
            item: player,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations,
        });
        return Ok(());
    }
    if scope.exile_draw.is_some() {
        let ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        } = instruction
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Slot("exile draw player domain"),
            ));
        };
        let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("an exile-until loop outside the draw form"),
            ));
        };
        if !scope.final_step || scope.exile_draw_loop.is_some() {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("exile draw loop"),
            ));
        }
        scope.exile_draw_loop = Some(binding.0);
        let lowered = lowering.field("body", |lowering| {
            operation::lower_operation(lowering, scope, operation)
        });
        scope.exile_draw_loop = None;
        return lowered;
    }
    if let Some(ballot) = super::voting::controller_ordered_ballot(instruction) {
        return lowering.field("body", |lowering| {
            super::voting::begin(lowering, scope, ballot, None)
        });
    }
    if let Some((ballot, opponents_only)) = super::voting::secret_ballot(instruction) {
        return lowering.field("body", |lowering| {
            super::voting::begin(lowering, scope, ballot, Some(opponents_only))
        });
    }
    if let Some(domain) = super::secret_number::domain(instruction) {
        return lowering.field("body", |lowering| {
            super::voting::begin_numbers(lowering, scope, instruction, domain)
        });
    }
    super::player_loop::lower(lowering, scope, instruction)?;
    super::player_loop::note_own_cards(scope, instruction);
    Ok(())
}

#[test]
fn individual_counts_use_the_player_inside_each_visit() {
    use super::CompilePath;
    use vizier_rules::Operation;

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Each player loses 1 life for each creature they control.",
        "Each player draws a card for each creature card in their graveyard.",
    ] {
        let source = super::tests::probe_source("Sorcery", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.effects.is_empty());
        let program = &ability.program;
        let Some(Operation::ForEach {
            item, operations, ..
        }) = program
            .operations
            .iter()
            .find(|op| matches!(op, Operation::ForEach { .. }))
        else {
            panic!("missing player loop: {program:?}")
        };
        assert!(
            operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectSetSize,
                    ..
                }
            )),
            "{operations:?}"
        );
        assert!(operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { inputs, .. } if inputs.first() == Some(item))));
        assert!(!program.parameters.contains(item));
    }
}

#[test]
fn the_outcomes_of_a_coin_flip_are_branches_of_its_program() {
    use vizier_rules::{Operation, ProposalKind};

    let source = super::tests::probe_source(
        "Artifact",
        "{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to you.",
    );
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, compiled) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{compiled:?}");
    let card = compiled.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("one ability holds the flip and its outcomes")
    };
    assert!(ability.link.is_none());
    let branches = ability
        .program
        .operations
        .iter()
        .flat_map(vizier_rules::register_flow::blocks)
        .collect::<Vec<_>>();
    for wanted in [ProposalKind::CreateToken, ProposalKind::Damage] {
        assert!(
            branches.iter().any(|branch| branch.iter().any(
                |operation| matches!(operation, Operation::ProposeEvent { kind, .. } if *kind == wanted)
            )),
            "{wanted:?}"
        );
    }
    let linked_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked_rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
}

#[test]
fn loop_bindings_are_lexical_and_require_the_declared_turn_order() {
    let mut scope = Scope::default();
    let player = ir::PlayerRef::Bound(ir::LoopBinding(8));
    let effect = ir::Instruction::Effect {
        operation: ir::Operation::Draw {
            players: ir::PlayerSet::One(player.clone()),
            amount: ir::Expr::Constant(1),
        },
        result: ir::ResultId(0),
    };
    let visit = |id, starting_with, in_chosen_direction| ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::All,
        binding: ir::LoopBinding(id),
        starting_with,
        in_chosen_direction,
        body: ir::Program {
            instructions: vec![effect.clone()],
        },
    };
    let mut lowering = Lowering::default();
    assert!(for_each_player(&mut lowering, &mut scope, &visit(8, None, false)).is_ok());
    assert!(players::lower_player(&mut lowering, &mut scope, &player).is_err());
    // A stated first player is the order of the visits (rule 101.4).
    assert!(
        for_each_player(
            &mut lowering,
            &mut scope,
            &visit(8, Some(ir::PlayerRef::AbilityController), false)
        )
        .is_ok()
    );
    assert!(scope.loop_player.is_none());
    for refused in [visit(7, None, false), visit(8, None, true)] {
        assert!(for_each_player(&mut lowering, &mut scope, &refused).is_err());
        assert!(scope.loop_player.is_none());
    }
}

#[test]
fn individual_damage_amounts_share_one_simultaneous_batch() {
    use super::CompilePath;
    use vizier_rules::{IntegerDivisionRounding, Operation, ProposalKind, QueryKind};

    let source = super::tests::probe_source(
        "Creature",
        "{T}: Node Probe deals damage to each player equal to half that player's life total, rounded down.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    let [
        _,
        Operation::Simultaneous { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{program:?}")
    };
    let [
        Operation::ForEach {
            item, operations, ..
        },
    ] = operations.as_slice()
    else {
        panic!("{program:?}")
    };
    assert!(operations.iter().any(|op| matches!(op, Operation::Query {
        kind: QueryKind::PlayerLifeTotal, inputs, ..
    } if inputs.as_slice() == [*item])));
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::CheckedDivide {
            rounding: IntegerDivisionRounding::Floor,
            ..
        }
    )));
    assert!(matches!(operations.last(), Some(Operation::ProposeEvent {
        kind: ProposalKind::Damage, inputs
    }) if inputs.first() == Some(item)));
}

#[test]
fn a_called_flip_asks_before_it_flips() {
    use vizier_rules::{ActionKind, DecisionKind, Operation};

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"61bebdfa-5df0-4952-abf9-dc5e0e4f57ea",
        "name":"Mijae Djinn", "layout":"normal", "mana_cost":"{R}{R}{R}",
        "type_line":"Creature — Djinn", "power":"6", "toughness":"3",
        "oracle_text":"Whenever this creature attacks, flip a coin. If you lose the flip, remove this creature from combat and tap it."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("one ability")
    };
    let order =
        |wanted: &dyn Fn(&Operation) -> bool| ability.program.operations.iter().position(wanted);
    let call = order(&|op| {
        matches!(
            op,
            Operation::Choose {
                kind: DecisionKind::Boolean,
                ..
            }
        )
    });
    let flip = order(&|op| {
        matches!(op, Operation::ApplyAction { kind: ActionKind::FlipCalledCoins, inputs, .. }
            if inputs.len() == 3)
    });
    assert!(call.is_some() && call < flip);
    let linked_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked_rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
}

#[test]
fn exile_transition_draw_preserves_receipt_and_previous_controller() {
    use vizier_rules::{ActionKind, ObjectSetZoneChangeMode, Operation, ProgramKind};
    let value = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"Color","args":"White"}]}}},
            "destination":{"Exile":{"visibility":"FaceUp","arrival":{"counters":[],"states":[]}}},"qualifiers":[]}}}},
        {"kind":"ForEachPlayer","args":{"binding":0,"players":{"kind":"All"},"starting_with":null,"in_chosen_direction":false,"body":{"instructions":[
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Draw","args":{
                "players":{"kind":"One","args":{"kind":"Bound","args":0}},
                "amount":{"kind":"CountObjects","args":{"kind":"Matching","args":{
                    "objects":{"kind":"TransitionWhere","args":{"phase":"Before","result":0,"from":"Battlefield","to":"Exile"}},
                    "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Bound","args":0}}}]}
                }}}
            }}}}
        ]}}}
    ]});
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: super::bindings::Resolution::Spell,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        lower_program(&mut Lowering::default(), &mut scope, &program)
            .map(|()| scope.emitter.finish(ProgramKind::Resolution))
    };
    let program = lower(value.clone()).unwrap();
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == i64::from(ObjectSetZoneChangeMode::ExileAndDraw.tag()))));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSetZoneChange,
            ..
        }
    )));
    let mut wrong = value.clone();
    wrong["instructions"][1]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]
        ["args"]["args"]["objects"]["args"]["result"] = serde_json::json!(1);
    assert!(lower(wrong).is_err());
    for (operand, other) in [
        ("phase", "After"),
        ("to", "Graveyard"),
        ("from", "Graveyard"),
    ] {
        let mut wrong = value.clone();
        wrong["instructions"][1]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]
            ["amount"]["args"]["args"]["objects"]["args"][operand] = serde_json::json!(other);
        assert!(lower(wrong).is_err(), "{operand}");
    }
}

#[test]
fn exile_creatures_previous_controller_draw_compiles_to_catalog() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(
        "Sorcery",
        "Exile all white creatures. For each creature exiled this way, its controller draws a card.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ObjectSetZoneChange,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// Lower entry instructions and branches to facts before the replacement
/// consumer checks the deployed action's operand contract.
pub(super) fn entry_exile_facts(
    program: &ir::Program,
) -> Option<Vec<super::bindings::EntryExileFact>> {
    use super::bindings::EntryExileFact as Fact;
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, result } = instruction {
                super::entry_exile::entry_exile_fact(operation, result.0)
            } else if let ir::Instruction::If {
                condition,
                then,
                otherwise,
            } = instruction
            {
                Some(Fact::CompareExiledToCastX {
                    result: flow::entry_exile_condition(condition)?,
                    then: entry_exile_facts(then)?,
                    otherwise: entry_exile_facts(otherwise)?,
                })
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod sacrifice_subtype_tests {
    use super::*;
    use vizier_rules::{Operation, ProposalKind, SelectorKind, ValueType};

    fn program() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Sacrifice","args":{
                "choose":{"AsManyAsCan":{"kind":"Constant","args":1}},
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Land"}}},
                "players":{"kind":"One","args":{"kind":"AbilityController"}}}}}},
            {"kind":"If","args":{"condition":{"kind":"ObjectMatches","args":{
                "object":{"kind":"Result","args":{"result":0,"index":0,"phase":"Before"}},
                "filter":{"kind":"Subtype","args":"Island"}}},
                "otherwise":{"instructions":[]},"then":{"instructions":[
                    {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"DealDamage","args":{
                        "source":{"kind":"Source"},"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}},
                        "amount":{"kind":"Constant","args":3},"rider":null,"preventable":true,"additional":[]}}}}
                ]}}}
        ]})
    }

    #[test]
    fn sacrifice_subtype_receipt_checks_identity_phase_and_actor() {
        let valid = program();
        let lower = |json: serde_json::Value| {
            let program: ir::Program = serde_json::from_value(json).unwrap();
            let mut scope = Scope {
                resolution: super::super::bindings::Resolution::Triggered,
                extent: Extent::Whole,
                ..Default::default()
            };
            let result = lower_program(&mut Lowering::default(), &mut scope, &program);
            (result, scope)
        };
        let (result, scope) = lower(valid.clone());
        assert!(result.is_ok());
        assert!(scope.controller_sacrifice.is_some());
        let output = scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution);
        assert_eq!(
            output
                .parameters
                .iter()
                .map(|p| p.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Player, ValueType::ObjectSet]
        );
        assert!(
            matches!(output.operations.as_slice(), [Operation::ConstSubtype { value, .. }, Operation::Select { selector: SelectorKind::ObjectsInSetWithSubtype, maximum: 1, .. }, Operation::ConstInt { value: 3, .. }, Operation::ForEach { operations, maximum: 1, .. }, Operation::Return] if value == "Island" && matches!(operations.as_slice(), [Operation::ProposeEvent { kind: ProposalKind::Damage, .. }]))
        );
        for (path, replacement) in [
            (
                "/instructions/1/args/condition/args/object/args/result",
                serde_json::json!(1),
            ),
            (
                "/instructions/1/args/condition/args/object/args/phase",
                serde_json::json!("After"),
            ),
            (
                "/instructions/0/args/operation/args/players/args/kind",
                serde_json::json!("EventSubject"),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/recipients/args/args/kind",
                serde_json::json!("EventSubject"),
            ),
        ] {
            let mut changed = valid.clone();
            *changed.pointer_mut(path).unwrap() = replacement;
            assert!(lower(changed).0.is_err(), "{path}");
        }
    }

    #[test]
    fn serendib_djinn_normal_compiles_sacrifice_subtype_program() {
        let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"683e7135-de54-49c8-a978-4f84628a6a91","name":"Serendib Djinn","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Creature — Djinn","oracle_text":"Flying\nAt the beginning of your upkeep, sacrifice a land. If you sacrifice an Island this way, this creature deals 3 damage to you.\nWhen you control no lands, sacrifice this creature.","power":"5","toughness":"6","keywords":["Flying"]}"#).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert!(card.abilities.iter().any(|ability| {
            matches!(ability.program.operations.as_slice(), [Operation::ConstSubtype { value, .. }, Operation::Select { selector: SelectorKind::ObjectsInSetWithSubtype, maximum: 1, .. }, Operation::ConstInt { value: 3, .. }, Operation::ForEach { .. }, Operation::Return] if value == "Island")
                && ability.spec.trigger.as_ref().is_some_and(|trigger| trigger.resolution_sacrifice.as_ref().is_some_and(|sacrifice| sacrifice.controller == crate::TriggerPlayer::AbilityController && sacrifice.minimum == 1))
        }));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
#[test]
fn subgame_result_binding_emits_catalog_aftermath() {
    use super::CompilePath;
    use vizier_rules::{IntegerDivisionRounding, Operation, ValueType};

    let mut source = super::tests::probe_source(
        "Sorcery",
        "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.",
    );
    source.name = "Shahrazad".into();
    source.oracle_id = "fc04f621-338b-4d4c-bf57-5e5a00d990f0".into();
    source.mana_cost = Some("{W}{W}".into());
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        card.abilities[0].resolution_subgame,
        Some(crate::ResolutionSubgameDefinition {
            decks: crate::SubgameDeckSource::Libraries,
            result_players: crate::SubgameResultPlayers::Nonwinners,
        })
    );
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let ability = &pack.catalog.abilities[0];
    assert_eq!(
        ability.resolution_subgame.unwrap().result_players,
        crate::SubgameResultPlayers::Nonwinners
    );
    let program = pack
        .catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert_eq!(program.parameters[0].value_type, ValueType::PlayerSet);
    if let [
        Operation::ForEach {
            item, operations, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        assert_eq!(
            crate::decode_life_fraction(operations, *item),
            Some(crate::LifeFraction {
                divisor: 2,
                rounding: IntegerDivisionRounding::Ceiling
            })
        );
    } else {
        panic!("unexpected subgame aftermath: {program:?}");
    }
}

#[test]
fn subgame_result_binding_rejects_unrelated_receipts_and_players() {
    let value = serde_json::json!({"kind":"Spell","args":{
        "announcement":{"modes":null,"targets":[]},"body":{"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Keyword","args":{"action":"PlaySubgame","actor":{"kind":"One","args":{"kind":"AbilityController"}}}}}},
        {"kind":"ForEachPlayer","args":{"binding":0,"starting_with":null,"in_chosen_direction":false,
        "players":{"kind":"Matching","args":{"binding":0,"condition":{"kind":"Not","args":{"kind":"WonSubgame","args":{"player":{"kind":"Bound","args":0},"result":0}}}}},
        "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"LoseLife","args":{"players":{"kind":"One","args":{"kind":"Bound","args":0}},"amount":{"kind":"Divide","args":{"numerator":{"kind":"PlayerNumber","args":{"player":{"kind":"Bound","args":0},"number":"Life"}},"denominator":{"kind":"Constant","args":2},"rounding":"Up"}}}}}}]}}}]}}});
    let lower = |value| {
        let ability = serde_json::from_value::<ir::Ability>(value).unwrap();
        super::frame::lower_ability(&mut Lowering::default(), &ability)
    };
    assert!(lower(value.clone()).is_ok());
    for path in ["receipt", "matched", "recipient", "life"] {
        let mut changed = value.clone();
        let loop_args = &mut changed["args"]["body"]["instructions"][1]["args"];
        match path {
            "receipt" => {
                loop_args["players"]["args"]["condition"]["args"]["args"]["result"] = 1.into();
            }
            "matched" => {
                loop_args["players"]["args"]["condition"]["args"]["args"]["player"]["args"] =
                    1.into();
            }
            "recipient" => {
                loop_args["body"]["instructions"][0]["args"]["operation"]["args"]["players"]["args"]
                    ["args"] = 1.into();
            }
            "life" => {
                loop_args["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]["args"]
                    ["numerator"]["args"]["player"]["args"] = 1.into();
            }
            _ => unreachable!(),
        }
        assert!(lower(changed).is_err(), "{path}");
    }
}

/// Collect independent instruction facts, retaining ordering and nested scopes.
pub(super) fn energy_cast_facts(
    program: &ir::Program,
) -> Option<Vec<super::bindings::EnergyCastFact>> {
    program
        .instructions
        .iter()
        .map(|instruction| {
            if let ir::Instruction::Effect { operation, result } = instruction {
                super::operation::energy_cast_fact(operation, result.0)
            } else {
                super::flow::energy_cast_fact(instruction)
            }
        })
        .collect()
}

/// The existing procedure consumes one energy proposal, one guarded exile
/// receipt and its optional cast. It has no slots for other instructions.
pub(super) fn energy_cast_program(program: &ir::Program) -> Option<vizier_rules::Program> {
    use super::bindings::EnergyCastFact;
    let facts = energy_cast_facts(program)?;
    let [
        EnergyCastFact::Gain(amount),
        EnergyCastFact::CastFromHand { then, otherwise },
    ] = facts.as_slice()
    else {
        return None;
    };
    if !otherwise.is_empty() {
        return None;
    }
    let [
        EnergyCastFact::ExileNonland(produced),
        EnergyCastFact::OptionalController(optional),
    ] = then.as_slice()
    else {
        return None;
    };
    let [EnergyCastFact::CastForEnergy(consumed)] = optional.as_slice() else {
        return None;
    };
    (produced == consumed).then(|| vizier_content_magic::energy_cast::program(*amount))
}

#[cfg(test)]
mod energy_cast_tests {
    use super::super::CompilePath;
    use oracle_ir_grammar::model::ir;

    #[test]
    fn energy_cast_entry_compiles_with_source_cast_capture() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id": "3ed14ea7-ee62-4604-af3b-deafb00108c3",
            "name": "Amped Raptor", "layout": "normal", "mana_cost": "{1}{R}",
            "type_line": "Creature — Dinosaur", "power": "2", "toughness": "1",
            "keywords": ["First strike"],
            "oracle_text": "First strike\nWhen this creature enters, you get {E}{E} (two energy counters). Then if you cast it from your hand, exile cards from the top of your library until you exile a nonland card. You may cast that card by paying an amount of {E} equal to its mana value rather than paying its mana cost."
        })).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| ability.kind == crate::AbilityKind::Triggered)
            .unwrap();
        assert_eq!(
            ability.trigger.as_ref().unwrap().captures,
            [crate::TriggerCapture::SourceCastFromHand]
        );
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(program, &vizier_content_magic::energy_cast::program(2));
    }

    #[test]
    fn energy_cast_requires_the_same_exile_receipt_and_exact_cost() {
        let mut body: serde_json::Value = serde_json::from_str(r#"{"instructions":[
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":{"GainEnergy":{"amount":{"kind":"Constant","args":2}}}}}}},
            {"kind":"If","args":{"condition":{"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Cast","args":{"by":{"kind":"One","args":{"kind":"AbilityController"}},"from":{"Players":{"zone":"Hand","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}}},"otherwise":{"instructions":[]},"then":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"ExileLibraryUntil","args":{"actor":{"kind":"AbilityController"},"library":{"kind":"AbilityController"},"stop":{"Matching":{"count":{"kind":"Constant","args":1},"filter":{"kind":"Not","args":{"kind":"CardType","args":"Land"}}}}}}}},
                {"kind":"Optional","args":{"decider":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":{"kind":"PlayCards","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":"CastSpell","cards":{"kind":"ExileUntilMatches","args":0},"count":{"Exactly":{"kind":"Constant","args":1}},"group":null,"terms":{"cast_filter":null,"condition":null,"cost":{"Alternate":{"kind":"Cost","args":{"parts":["EnergyEqualToOwnManaValue"]}}},"during":null,"effects":[],"face_down":null,"flash":false,"into_exile":false,"limit":null,"may_look":false,"spend_as":null,"then":null}}}}}]}}}
            ]}}}
        ]}"#).unwrap();
        let parse = |value: &serde_json::Value| {
            serde_json::from_value::<ir::Program>(value.clone()).unwrap()
        };
        assert_eq!(
            super::energy_cast_program(&parse(&body)),
            Some(vizier_content_magic::energy_cast::program(2))
        );
        body["instructions"][1]["args"]["then"]["instructions"][1]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"]["cards"]["args"] = 3.into();
        assert!(super::energy_cast_program(&parse(&body)).is_none());
        body["instructions"][1]["args"]["then"]["instructions"][1]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"]["cards"]["args"] = 0.into();
        body["instructions"][1]["args"]["then"]["instructions"][1]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"]["terms"]["flash"] = true.into();
        assert!(super::energy_cast_program(&parse(&body)).is_none());
    }
}

fn destruction_payment_loop(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::All,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("destroyed object payment loop"),
        ));
    };
    if !scope.final_step || body.instructions.len() != 1 {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("destroyed object payment loop"),
        ));
    }
    if let Some(stage) = scope.destruction_payment.as_mut() {
        stage.player = Some(binding.0);
    }
    lowering.field("body", |lowering| lower_sequence(lowering, scope, body))?;
    if scope.destruction_payment.is_some() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("destroyed object payment damage"),
        ));
    }
    Ok(())
}

fn check_next_consumer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    current: &ir::Instruction,
) -> Lowered<()> {
    if scope.conditional_grant_counter_prefix.is_some()
        && !matches!(current, ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect { changes, .. }, ..
        } if matches!(changes.as_slice(), [ir::Change::GrantAbilityIfAbsent(_)]))
    {
        scope.conditional_grant_counter_prefix = None;
    }
    if scope.damage_death_move.is_some()
        && !matches!(
            current,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateDelayedTrigger { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Binding("damage death move consumer"),
        ));
    }
    if matches!(
        scope.life_loss_repeat,
        Some(super::bindings::LifeLossRepeat::Payment | super::bindings::LifeLossRepeat::Complete)
    ) && !matches!(
        (scope.life_loss_repeat, current),
        (
            Some(super::bindings::LifeLossRepeat::Payment),
            ir::Instruction::Effect {
                operation: ir::Operation::RepeatProcess,
                ..
            }
        )
    ) {
        return Err(lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Binding("repeated payment continuation"),
        ));
    }
    if let Some((_, stage)) = scope.target_mana_payment {
        let valid = match stage {
            0 => matches!(current, ir::Instruction::If { .. }),
            1 => matches!(
                current,
                ir::Instruction::Effect {
                    operation: ir::Operation::CreateContinuousEffect { .. },
                    ..
                }
            ),
            2 => matches!(
                current,
                ir::Instruction::Effect {
                    operation: ir::Operation::CreateDelayedTrigger { .. },
                    ..
                }
            ),
            3..=u8::MAX => false,
        };
        if !valid {
            return Err(lowering.refuse(
                "Instruction",
                current,
                NodeCapability::Binding("target payment continuation"),
            ));
        }
    }
    if let Some(stage) = &scope.destruction_payment {
        if stage.payment.is_none()
            && !matches!(
                current,
                ir::Instruction::Effect {
                    operation: ir::Operation::AllocateObjectPayments { .. },
                    ..
                }
            )
        {
            scope.destruction_payment = None;
        } else if stage.payment.is_some()
            && stage.player.is_none()
            && !matches!(current, ir::Instruction::ForEachPlayer { .. })
        {
            return Err(lowering.refuse(
                "Instruction",
                current,
                NodeCapability::Binding("destroyed object payment consumer"),
            ));
        }
    }
    if scope.sacrifice_power_damage.is_some()
        && !matches!(
            current,
            ir::Instruction::Effect {
                operation: ir::Operation::Move { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Binding("sacrifice receipt exile"),
        ));
    }
    if scope.aura_host_return.is_some()
        && !matches!(
            current,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateDelayedTrigger { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Binding("returned host schedule"),
        ));
    }
    if scope.registered_attack_player.is_some()
        && !matches!(
            current,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateDelayedTrigger { .. },
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Binding("registered attack player consumer"),
        ));
    }
    Ok(())
}

fn check_spent_x(lowering: &mut Lowering, scope: &Scope, current: &ir::Instruction) -> Lowered<()> {
    use super::bindings::SpentXFaceDown as SpentX;
    if matches!(scope.spent_x_face_down, Some(SpentX::Complete))
        || (matches!(
            scope.spent_x_face_down,
            Some(SpentX::Choosing | SpentX::Selected(_) | SpentX::Casting(_) | SpentX::Cast(_))
        ) && !matches!(current, ir::Instruction::Effect { .. }))
    {
        return Err(lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Binding("spent X choice continuation"),
        ));
    }
    Ok(())
}

fn contains_registration(steps: &[ir::Instruction]) -> bool {
    steps.iter().any(|step| {
        matches!(
            step,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateTrigger { .. },
                ..
            }
        )
    })
}

#[path = "body_aura_return.rs"]
mod aura_return;
#[path = "body_finish.rs"]
mod finish;
pub(super) use aura_return::{aura_return_damage, aura_return_facts};

fn lower_group(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<usize> {
    let outer_destroyed = scope.destroyed;
    let outer_removal = scope.removal;
    let outer_transitions = scope.transitions_after.clone();
    let outer_producers = scope.transition_producers.clone();
    let outer_battlefield_producers = scope.battlefield_transition_producers.clone();
    let outer_pending = scope.emitter.pending_moves();
    let outer_batches: std::collections::BTreeSet<u32> =
        scope.batch_moves.keys().copied().collect();
    scope.emitter.enter_creation_group();
    let lowered = lowering.field("Group", |lowering| lower_sequence(lowering, scope, program));
    scope.emitter.leave_creation_group();
    scope
        .batch_moves
        .retain(|result, _| outer_batches.contains(result));
    scope.removal = outer_removal;
    scope.transitions_after = outer_transitions;
    scope.destroyed = outer_destroyed;
    scope.transition_producers = outer_producers;
    scope.battlefield_transition_producers = outer_battlefield_producers;
    scope.emitter.restore_pending_moves(&outer_pending);
    lowered.map(|()| 1)
}
