//! Per-object uncalled coin receipts and their destruction consumer.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, SelectorKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

/// Select each object before sampling; the result remains bound to its
/// incarnation until the following operation consumes the coin outcomes.
pub(super) fn series(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    protocol: ir::CoinProtocol,
    repetition: &ir::CoinRepetition,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no coin for each object of this population"),
        )
    };
    let ir::CoinRepetition::EachObject(objects) = repetition else {
        return Err(invalid(lowering));
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return Err(invalid(lowering));
    };
    let ([
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::Not(excluded),
    ]
    | [
        ir::ObjectFilter::Not(excluded),
        ir::ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let ir::ObjectFilter::AnyOf(types) = excluded.as_ref() else {
        return Err(invalid(lowering));
    };
    let mut names = Vec::new();
    for ty in types {
        let ir::ObjectFilter::Subtype(ty) = ty else {
            return Err(invalid(lowering));
        };
        let Some(name) = super::vocabulary::creature_type_name(ty) else {
            return Err(invalid(lowering));
        };
        names.push(name);
    }
    if names.is_empty()
        || !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        || !matches!(protocol, ir::CoinProtocol::Uncalled)
        || scope.resolution != Resolution::Triggered
        || !scope.source_entry
        || scope.bindings.announces()
        || !scope.emitter.program_is_empty()
        || scope.object_coins.is_some()
        || scope.final_step
    {
        return Err(invalid(lowering));
    }
    let region = super::movement::resolve_region(scope, RegionKind::Battlefield, None);
    let mask = scope
        .emitter
        .constant(i64::from(crate::PermanentType::Creature.runtime_bit()));
    let mut selected = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: selected,
        selector: SelectorKind::ObjectsInRegionByCardType,
        inputs: vec![region, mask],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    for name in names {
        let subtype = scope.emitter.register(ValueType::Subtype);
        scope.emitter.push(Operation::ConstSubtype {
            out: subtype,
            value: name.to_owned(),
        });
        let next = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::Select {
            out: next,
            selector: SelectorKind::ObjectsInSetWithoutSubtype,
            inputs: vec![selected, subtype],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        selected = next;
    }
    scope.object_coins = Some(selected);
    Ok(())
}

/// The deployed batch samples the bound set and destroys precisely its tails.
pub(super) fn destroy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    regeneration: bool,
) -> Lowered<()> {
    let selected = scope.object_coins.take().expect("object coin consumer");
    let valid = if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    {
        matches!(filters.as_slice(),
            [ir::ObjectFilter::CardType(CardType::Creature), ir::ObjectFilter::Condition(condition)] | [ir::ObjectFilter::Condition(condition), ir::ObjectFilter::CardType(CardType::Creature)]
            if matches!(condition.as_ref(), ir::Condition::CoinCameUp { player: None, outcome: ir::CoinOutcome::Tails }))
    } else {
        false
    };
    if !valid || !scope.final_step {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("no use of a coin for each object but to destroy its tails"),
        ));
    }
    let allowed = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: allowed,
        value: regeneration,
    });
    scope.emitter.require(Capability::CoreAction(
        ActionKind::SampleUncalledCoinsPerObject,
    ));
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::SampleUncalledCoinsPerObject,
        inputs: vec![selected, allowed],
        continuation_slot: None,
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn body() -> ir::Program {
        serde_json::from_value(json!({"instructions":[
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"FlipCoinSeries","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},"protocol":"Uncalled",
                "repetition":{"EachObject":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                    "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"Not","args":{"kind":"AnyOf","args":[{"kind":"Subtype","args":"Demon"},{"kind":"Subtype","args":"Devil"},{"kind":"Subtype","args":"Imp"}]}}]}}}}
            }}}},
            {"kind":"Effect","args":{"result":u32::MAX - 1,"operation":{"kind":"Destroy","args":{
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"Condition","args":{"kind":"CoinCameUp","args":{"player":null,"outcome":"Tails"}}}]} }},"regeneration":true
            }}}}
        ]})).unwrap()
    }

    fn lower(program: &ir::Program) -> Lowered<Scope> {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_entry: true,
            ..Scope::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, program)?;
        Ok(scope)
    }

    #[test]
    fn object_coins_bind_exact_candidates_and_tails() {
        let program = lower(&body())
            .unwrap()
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution);
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(op, Operation::ConstSubtype { .. }))
                .count(),
            3
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                ..,
                Operation::ConstBool { value: true, .. },
                Operation::ApplyAction {
                    kind: ActionKind::SampleUncalledCoinsPerObject,
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                    ..
                },
                Operation::Return
            ]
        ));
        for pointer in [
            "/instructions/0/args/operation/args/protocol",
            "/instructions/1/args/operation/args/objects/args/filter/args/1/args/args/outcome",
        ] {
            let mut input = serde_json::to_value(body()).unwrap();
            *input.pointer_mut(pointer).unwrap() = if pointer.contains("protocol") {
                json!("Called")
            } else {
                json!("Heads")
            };
            assert!(lower(&serde_json::from_value(input).unwrap()).is_err());
        }
        let mut missing = body();
        missing.instructions.pop();
        assert!(lower(&missing).is_err());
    }

    #[test]
    fn rakdos_object_coins_compile_with_catalog() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"03a4b997-4738-41a9-933f-e1f765e3a75a", "name":"Rakdos, the Showstopper",
            "layout":"normal", "mana_cost":"{4}{B}{R}", "type_line":"Legendary Creature — Demon",
            "power":"6", "toughness":"6", "keywords":["Flying","Trample"],
            "oracle_text":"Flying, trample\nWhen Rakdos enters, flip a coin for each creature that isn't a Demon, Devil, or Imp. Destroy each creature whose coin comes up tails."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            super::super::CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        assert!(
            card.abilities
                .iter()
                .any(
                    |ability| ability.program.operations.iter().any(|op| matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::SampleUncalledCoinsPerObject,
                            ..
                        }
                    ))
                )
        );
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        assert!(
            catalog
                .abilities
                .iter()
                .any(
                    |ability| ability.trigger.as_ref().is_some_and(|trigger| trigger.event
                        == crate::TriggerEventKind::ZoneChange
                        && trigger.subject == crate::TriggerSubject::Source
                        && trigger.to_zone == Some(crate::AbilityZone::Battlefield))
                )
        );
    }
}

/// Intermediate facts for the fixed two-player uncalled coin action. Each
/// instruction contributes one fact; no instruction reads its siblings.
#[derive(Clone, Copy, Debug)]
pub(super) enum Process {
    Start,
    Flipping {
        binding: u32,
        controller: vizier_rules::Register,
        opponent: vizier_rules::Register,
    },
    Flipped {
        controller: vizier_rules::Register,
        opponent: vizier_rules::Register,
    },
    Damaged {
        controller: vizier_rules::Register,
        opponent: vizier_rules::Register,
    },
    Testing {
        controller: vizier_rules::Register,
        opponent: vizier_rules::Register,
    },
    Complete {
        controller: vizier_rules::Register,
        opponent: vizier_rules::Register,
    },
}

pub(super) fn accepts(state: Process, instruction: &ir::Instruction) -> bool {
    match state {
        Process::Start => matches!(
            instruction,
            ir::Instruction::ForEachPlayer { .. }
                | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        ),
        Process::Flipping { .. } => matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::FlipCoin { .. },
                ..
            }
        ),
        Process::Flipped { .. } => matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::DealDamage { .. },
                ..
            }
        ),
        Process::Damaged { .. } => matches!(instruction, ir::Instruction::If { .. }),
        Process::Testing { .. } => matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::RepeatProcess,
                ..
            }
        ),
        Process::Complete { .. } => false,
    }
}

pub(super) fn repeat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Lowered<()> {
    if scope.coin_process.is_some() || !scope.emitter.body_is_empty() {
        return Err(lowering.refuse(
            "Instruction",
            body,
            NodeCapability::Engine("no repeated coin process of this form"),
        ));
    }
    scope.coin_process = Some(Process::Start);
    let result = super::body::lower_sequence(lowering, scope, body);
    let state = scope.coin_process.take();
    let permanent = scope.permanent_round.take();
    result?;
    if matches!(permanent, Some(super::permanent_round::State::Complete)) {
        if !scope.emitter.install_unbound_sole_program(
            crate::compiler_discard::lower_each_player_resource_sequence(
                vizier_rules::ResourceSequenceKind::<u16>::EachPlayerMayPutPermanentFromHand,
            ),
        ) {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("no repeated permanent entry here"),
            ));
        }
        return Ok(());
    }
    let Some(Process::Complete {
        controller,
        opponent,
    }) = state
    else {
        return Err(lowering.refuse(
            "Instruction",
            body,
            NodeCapability::Engine("no repeated coin process of this form"),
        ));
    };
    let opponent = super::objects::as_target(scope, opponent);
    super::operation::apply(
        scope,
        ActionKind::RepeatCoinFlipDamage,
        vec![controller, opponent],
        1,
    );
    Ok(())
}

pub(super) fn each_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no coin process for these players"),
        )
    };
    let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::Union(sets),
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return Err(invalid(lowering));
    };
    if !matches!(scope.coin_process, Some(Process::Start)) {
        return Err(invalid(lowering));
    }
    let [first, second] = sets.as_slice() else {
        return Err(invalid(lowering));
    };
    let controller = super::players::lower_single_player(lowering, scope, first)?;
    let opponent = super::players::lower_single_player(lowering, scope, second)?;
    if controller != scope.controller() || !scope.bindings.opponent_targets.contains(&opponent) {
        return Err(invalid(lowering));
    }
    scope.coin_process = Some(Process::Flipping {
        binding: binding.0,
        controller,
        opponent,
    });
    super::body::lower_sequence(lowering, scope, body)?;
    if !matches!(scope.coin_process, Some(Process::Flipped { .. })) {
        return Err(invalid(lowering));
    }
    Ok(())
}

pub(super) fn flip(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    player: &ir::PlayerRef,
    protocol: ir::CoinProtocol,
) -> Lowered<()> {
    if let Some(Process::Flipping {
        binding,
        controller,
        opponent,
    }) = scope.coin_process
        && matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding)
        && matches!(protocol, ir::CoinProtocol::Uncalled)
    {
        scope.coin_process = Some(Process::Flipped {
            controller,
            opponent,
        });
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no repeated coin process of this form"),
    ))
}

pub(super) fn damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let Some(Process::Flipped {
        controller,
        opponent,
    }) = scope.coin_process
        && let ir::Operation::DealDamage {
            source: ir::ObjectRef::Source,
            recipients: ir::Recipients::Players(ir::PlayerSet::Matching { binding, condition }),
            amount: ir::Expr::Constant(1),
            rider: None,
            additional,
            preventable: true,
        } = operation
        && additional.is_empty()
        && matches!(condition.as_ref(), ir::Condition::CoinCameUp { player: Some(ir::PlayerRef::Bound(id)), outcome: ir::CoinOutcome::Tails } if id.0 == binding.0)
    {
        scope.coin_process = Some(Process::Damaged {
            controller,
            opponent,
        });
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no repeated coin process of this form"),
    ))
}

pub(super) fn conditional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<()> {
    fn heads(condition: &ir::Condition) -> Option<&ir::PlayerRef> {
        if let ir::Condition::CoinCameUp {
            player: Some(player),
            outcome: ir::CoinOutcome::Heads,
        } = condition
        {
            Some(player)
        } else {
            None
        }
    }
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no repeated coin process of this form"),
        )
    };
    let Some(Process::Damaged {
        controller,
        opponent,
    }) = scope.coin_process
    else {
        return Err(invalid(lowering));
    };
    let ir::Condition::Not(inner) = condition else {
        return Err(invalid(lowering));
    };
    let ir::Condition::AllOf(conditions) = inner.as_ref() else {
        return Err(invalid(lowering));
    };
    let [first, second] = conditions.as_slice() else {
        return Err(invalid(lowering));
    };
    let (Some(first), Some(second)) = (heads(first), heads(second)) else {
        return Err(invalid(lowering));
    };
    let first = super::players::lower_player(lowering, scope, first)?;
    let second = super::players::lower_player(lowering, scope, second)?;
    if !((first == controller && second == opponent) || (first == opponent && second == controller))
        || !otherwise.instructions.is_empty()
    {
        return Err(invalid(lowering));
    }
    scope.coin_process = Some(Process::Testing {
        controller,
        opponent,
    });
    super::body::lower_sequence(lowering, scope, then)?;
    if !matches!(scope.coin_process, Some(Process::Complete { .. })) {
        return Err(invalid(lowering));
    }
    Ok(())
}

pub(super) fn again(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let Some(Process::Testing {
        controller,
        opponent,
    }) = scope.coin_process
    {
        scope.coin_process = Some(Process::Complete {
            controller,
            opponent,
        });
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no repeated coin process of this form"),
    ))
}

#[cfg(test)]
mod repeat_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use serde_json::json;

    fn process() -> ir::Program {
        serde_json::from_value(json!({"instructions":[
            {"kind":"ForEachPlayer","args":{"binding":0,"starting_with":null,"in_chosen_direction":false,
                "players":{"kind":"Union","args":[{"kind":"One","args":{"kind":"AbilityController"}},{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}]},
                "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"FlipCoin","args":{"player":{"kind":"Bound","args":0},"protocol":"Uncalled"}}}}]}}},
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},"amount":{"kind":"Constant","args":1},"preventable":true,"rider":null,"additional":[],"recipients":{"kind":"Players","args":{"kind":"Matching","args":{"binding":0,"condition":{"kind":"CoinCameUp","args":{"player":{"kind":"Bound","args":0},"outcome":"Tails"}}}}}}}}},
            {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"AllOf","args":[{"kind":"CoinCameUp","args":{"player":{"kind":"Target","args":{"slot":0,"index":0}},"outcome":"Heads"}},{"kind":"CoinCameUp","args":{"player":{"kind":"AbilityController"},"outcome":"Heads"}}]}},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_293_u32,"operation":{"kind":"RepeatProcess"}}}]}}}
        ]})).unwrap()
    }

    fn lower(body: &ir::Program) -> Lowered<Scope> {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Player);
        scope.bindings.bind_target(0, 0, target, false);
        scope.bindings.opponent_targets.insert(target);
        repeat(&mut Lowering::default(), &mut scope, body)?;
        Ok(scope)
    }

    #[test]
    fn repeated_coins_require_matching_receipts_and_stopping_condition() {
        assert!(lower(&process()).is_ok());
        for (path, value) in [
            (
                "/instructions/0/args/body/instructions/0/args/operation/args/protocol",
                json!("Called"),
            ),
            (
                "/instructions/1/args/operation/args/recipients/args/args/condition/args/outcome",
                json!("Heads"),
            ),
            ("/instructions/1/args/operation/args/amount/args", json!(2)),
            (
                "/instructions/2/args/condition/args/args/0/args/outcome",
                json!("Tails"),
            ),
        ] {
            let mut input = serde_json::to_value(process()).unwrap();
            *input.pointer_mut(path).unwrap() = value;
            assert!(
                lower(&serde_json::from_value(input).unwrap()).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn mana_clash_normal_node_program_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"a2f5a5fd-14dc-48e8-bdb0-984a83288023", "name":"Mana Clash",
            "layout":"normal", "mana_cost":"{R}", "type_line":"Sorcery",
            "oracle_text":"You and target opponent each flip a coin. Mana Clash deals 1 damage to each player whose coin comes up tails. Repeat this process until both players' coins come up heads on the same flip."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::OpponentPlayer
        );
        let program = &ability.program;
        let Operation::ValidateTarget {
            target,
            target_spec: 1,
        } = program.operations[0]
        else {
            panic!("{program:?}")
        };
        let adapted = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::AsTarget { out, input } = op {
                    (*input == target).then_some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::RepeatCoinFlipDamage, inputs, item_bound: 1, continuation_slot: None } if inputs.len() == 2 && inputs[1] == adapted && inputs[0] != target)));
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        rules.verify(&ability.program).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        assert!(
            catalog
                .id_for_oracle("a2f5a5fd-14dc-48e8-bdb0-984a83288023")
                .is_some()
        );
    }
}

/// Facts accumulated by the owners of a called, repeating life-stake process.
#[derive(Clone, Copy, Debug)]
pub(super) enum LifeStakes {
    Initialized,
    Round,
    Flipped(u32),
    Branch {
        won: bool,
        step: u8,
        opponent: Option<vizier_rules::Register>,
    },
    BranchDone {
        opponent: vizier_rules::Register,
    },
    Complete,
}

pub(super) fn starts_stakes(scope: &Scope, operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::Keyword {
            action: ir::KeywordAction::SetStake { .. },
            ..
        }
    ) && scope.life_stakes.is_none()
}

pub(super) fn accepts_stakes(state: LifeStakes, instruction: &ir::Instruction) -> bool {
    match state {
        LifeStakes::Initialized => matches!(instruction, ir::Instruction::Repeatable(..)),
        LifeStakes::Round | LifeStakes::Branch { step: 0..=2, .. } => {
            matches!(instruction, ir::Instruction::Effect { .. })
        }
        LifeStakes::Flipped(_) => matches!(instruction, ir::Instruction::If { .. }),
        LifeStakes::Branch { step: 3, .. } => {
            matches!(instruction, ir::Instruction::Optional { .. })
        }
        LifeStakes::Branch { step: 4, .. } => matches!(instruction, ir::Instruction::Effect { .. }),
        LifeStakes::Branch { .. } | LifeStakes::BranchDone { .. } | LifeStakes::Complete => false,
    }
}

pub(super) fn stake_operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no life stake process of this form"),
        )
    };
    match scope.life_stakes {
        None => {
            if !matches!(
                operation,
                ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    action: ir::KeywordAction::SetStake {
                        amount: ir::Expr::Constant(1)
                    }
                }
            ) || scope.resolution != Resolution::Spell
                || !scope.whole_step
                || scope.final_step
                || !scope.emitter.body_is_empty()
                || scope.bindings.single_target().is_none()
                || scope.bindings.opponent_targets.len() != 1
                || scope.scheduled.is_some()
            {
                return Err(invalid(lowering));
            }
            scope.life_stakes = Some(LifeStakes::Initialized);
        }
        Some(LifeStakes::Round) => {
            if !matches!(
                operation,
                ir::Operation::FlipCoin {
                    player: ir::PlayerRef::AbilityController,
                    protocol: ir::CoinProtocol::Called
                }
            ) {
                return Err(invalid(lowering));
            }
            let Some(receipt) = scope.result.filter(|id| *id != u32::MAX) else {
                return Err(invalid(lowering));
            };
            scope.life_stakes = Some(LifeStakes::Flipped(receipt));
        }
        Some(LifeStakes::Branch {
            won,
            step,
            opponent,
        }) => {
            if step <= 1 {
                let (players, amount, gain) =
                    if let ir::Operation::GainLife { players, amount } = operation {
                        (players, amount, true)
                    } else if let ir::Operation::LoseLife { players, amount } = operation {
                        (players, amount, false)
                    } else {
                        return Err(invalid(lowering));
                    };
                if !matches!(amount, ir::Expr::Game(ir::GameValue::Stake))
                    || gain != (won == (step == 0))
                {
                    return Err(invalid(lowering));
                }
                let player = super::players::lower_single_player(lowering, scope, players)?;
                let other = if step == 0 {
                    if player != scope.controller() {
                        return Err(invalid(lowering));
                    }
                    opponent
                } else {
                    if !scope.bindings.opponent_targets.contains(&player)
                        || opponent.is_some_and(|old| old != player)
                    {
                        return Err(invalid(lowering));
                    }
                    Some(player)
                };
                scope.life_stakes = Some(LifeStakes::Branch {
                    won,
                    step: step + 1,
                    opponent: other,
                });
            } else if step == 2
                && matches!(
                    operation,
                    ir::Operation::Keyword {
                        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        action: ir::KeywordAction::DoubleStake
                    }
                )
            {
                scope.life_stakes = Some(LifeStakes::Branch {
                    won,
                    step: 3,
                    opponent,
                });
            } else if step == 4 && matches!(operation, ir::Operation::RepeatProcess) {
                let Some(opponent) = opponent else {
                    return Err(invalid(lowering));
                };
                scope.life_stakes = Some(LifeStakes::BranchDone { opponent });
            } else {
                return Err(invalid(lowering));
            }
        }
        Some(
            LifeStakes::Initialized
            | LifeStakes::Flipped(_)
            | LifeStakes::BranchDone { .. }
            | LifeStakes::Complete,
        ) => return Err(invalid(lowering)),
    }
    Ok(())
}

pub(super) fn repeat_stakes(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Lowered<()> {
    if !matches!(scope.life_stakes, Some(LifeStakes::Initialized)) || !scope.final_step {
        return Err(lowering.refuse(
            "Instruction",
            body,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    }
    scope.life_stakes = Some(LifeStakes::Round);
    super::body::lower_sequence(lowering, scope, body)?;
    if !matches!(scope.life_stakes.take(), Some(LifeStakes::Complete)) {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    }
    // The runtime consumes the repeating flag itself; its linked Boolean
    // continuation is retained to satisfy the random ability contract.
    let mut linked = Scope::default();
    linked.emitter.parameter(ValueType::Target);
    linked.emitter.parameter(ValueType::Player);
    linked.emitter.parameter(ValueType::Object);
    let outcome = linked.emitter.parameter(ValueType::Bool);
    linked.emitter.push(Operation::If {
        condition: outcome,
        then_operations: Vec::new(),
        else_operations: Vec::new(),
    });
    super::body::called_flip::sample_repeating(
        scope,
        super::frame::NodeBody::from_program(
            linked.emitter.finish(vizier_rules::ProgramKind::Resolution),
        ),
    );
    Ok(())
}

pub(super) fn stake_conditional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<()> {
    let Some(LifeStakes::Flipped(receipt)) = scope.life_stakes else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    };
    let ir::Condition::CoinFlip { result, outcome } = condition else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    };
    if result.0 != receipt {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    }
    let (won, lost) = match outcome {
        ir::CoinOutcome::Won => (then, otherwise),
        ir::CoinOutcome::Lost => (otherwise, then),
        ir::CoinOutcome::Heads | ir::CoinOutcome::Tails => {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no life stake process of this form"),
            ));
        }
    };
    scope.life_stakes = Some(LifeStakes::Branch {
        won: true,
        step: 0,
        opponent: None,
    });
    super::body::lower_sequence(lowering, scope, won)?;
    let Some(LifeStakes::BranchDone { opponent }) = scope.life_stakes else {
        return Err(lowering.refuse(
            "Program",
            won,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    };
    scope.life_stakes = Some(LifeStakes::Branch {
        won: false,
        step: 0,
        opponent: Some(opponent),
    });
    super::body::lower_sequence(lowering, scope, lost)?;
    if !matches!(scope.life_stakes, Some(LifeStakes::BranchDone { opponent: other }) if other == opponent)
    {
        return Err(lowering.refuse(
            "Program",
            lost,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    }
    scope.life_stakes = Some(LifeStakes::Complete);
    Ok(())
}

pub(super) fn stake_optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Lowered<()> {
    let Some(LifeStakes::Branch {
        won,
        step: 3,
        opponent: Some(opponent),
    }) = scope.life_stakes
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    };
    let player = super::players::lower_player(lowering, scope, decider)?;
    if player != if won { scope.controller() } else { opponent } {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    }
    scope.life_stakes = Some(LifeStakes::Branch {
        won,
        step: 4,
        opponent: Some(opponent),
    });
    super::body::lower_sequence(lowering, scope, body)?;
    if !matches!(scope.life_stakes, Some(LifeStakes::BranchDone { .. })) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no life stake process of this form"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod life_stake_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use serde_json::json;

    fn program() -> ir::Program {
        let controller = json!({"kind":"AbilityController"});
        let target = json!({"kind":"Target","args":{"slot":0,"index":0}});
        let life = |kind: &str, player: serde_json::Value| json!({"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":kind,"args":{"players":{"kind":"One","args":player},"amount":{"kind":"Game","args":"Stake"}}}}});
        let branch = |won: bool| {
            json!({"instructions":[
                life(if won { "GainLife" } else { "LoseLife" }, controller.clone()),
                life(if won { "LoseLife" } else { "GainLife" }, target.clone()),
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":controller.clone()},"action":"DoubleStake"}}}},
                {"kind":"Optional","args":{"decider":if won { controller.clone() } else { target.clone() },"body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"RepeatProcess"}}}]}}}
            ]})
        };
        serde_json::from_value(json!({"instructions":[
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":controller.clone()},"action":{"SetStake":{"amount":{"kind":"Constant","args":1}}}}}}},
            {"kind":"Repeatable","args":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"FlipCoin","args":{"player":controller.clone(),"protocol":"Called"}}}},
                {"kind":"If","args":{"condition":{"kind":"CoinFlip","args":{"result":0,"outcome":"Won"}},"then":branch(true),"otherwise":branch(false)}}
            ]}}
        ]})).unwrap()
    }

    fn lower(program: &ir::Program) -> Lowered<Scope> {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Player);
        scope.bindings.bind_target(0, 0, target, false);
        scope.bindings.opponent_targets.insert(target);
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, program)?;
        Ok(scope)
    }

    #[test]
    fn stake_nodes_require_the_same_receipt_opponent_and_deciders() {
        assert!(lower(&program()).is_ok());
        for (path, value) in [
            (
                "/instructions/0/args/operation/args/action/SetStake/amount/args",
                json!(2),
            ),
            (
                "/instructions/1/args/instructions/0/args/operation/args/protocol",
                json!("Uncalled"),
            ),
            (
                "/instructions/1/args/instructions/1/args/condition/args/result",
                json!(1),
            ),
            (
                "/instructions/1/args/instructions/1/args/then/instructions/0/args/operation/args/amount",
                json!({"kind":"Constant","args":2}),
            ),
            (
                "/instructions/1/args/instructions/1/args/otherwise/instructions/3/args/decider",
                json!({"kind":"AbilityController"}),
            ),
        ] {
            let mut input = serde_json::to_value(program()).unwrap();
            *input.pointer_mut(path).unwrap() = value;
            let changed = serde_json::from_value(input).unwrap();
            assert!(lower(&changed).is_err(), "{path}");
        }
    }

    #[test]
    fn game_of_chaos_normal_node_program_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"b6756608-a618-4e26-a090-ea8fc992def1", "name":"Game of Chaos",
            "layout":"normal", "mana_cost":"{R}{R}{R}", "type_line":"Sorcery", "keywords":["Double"],
            "oracle_text":"Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::OpponentPlayer
        );
        let flag = ability
            .program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ConstBool { out, value: true } = op {
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::ResolveRandomBinaryOutcome, inputs, item_bound: 1, continuation_slot: None } if inputs.len() == 2 && inputs[1] == flag)));
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        assert!(
            catalog
                .id_for_oracle("b6756608-a618-4e26-a090-ea8fc992def1")
                .is_some()
        );
    }
}

/// A fixed batch receipt and the count tests that consume it, in order.
#[derive(Clone, Debug)]
pub(super) struct FixedBatch {
    receipt: u32,
    count: u16,
    branches: Vec<(i64, crate::GrantedKeyword)>,
}

/// Whether the linked batch can run these coins. Every other batch is a
/// receipt that ordinary instructions read.
pub(super) fn takes_batch(
    scope: &Scope,
    players: &ir::PlayerSet,
    count: &ir::Expr,
    protocol: ir::CoinProtocol,
) -> bool {
    matches!(count, ir::Expr::Constant(count)
        if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(count))
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(protocol, ir::CoinProtocol::Uncalled)
        && scope.resolution == Resolution::Triggered
        && !scope.bindings.announces()
        && scope.emitter.program_is_empty()
        && scope.continuous.is_empty()
        && scope.whole_step
        && scope.scheduled.is_none()
        && scope.fixed_coins.is_none()
        && !scope.final_step
        && !scope.optional_resolution
}

pub(super) fn fixed_batch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    count: &ir::Expr,
) -> Lowered<()> {
    let count = if let ir::Expr::Constant(count) = count {
        u16::try_from(*count).ok()
    } else {
        None
    };
    let Some(count) = count else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no coin batch of a computed number here"),
        ));
    };
    let Some(receipt) = scope.result.filter(|id| *id != u32::MAX) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no result of these flips"),
        ));
    };
    scope.fixed_coins = Some(FixedBatch {
        receipt,
        count,
        branches: Vec::new(),
    });
    Ok(())
}

/// Each condition binds its own receipt test and passes its effect to the
/// continuous-effect owner. No condition inspects another instruction.
pub(super) fn fixed_condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(
                "no payoff of a coin batch but one keyword for a count of heads",
            ),
        )
    };
    let Some(mut batch) = scope.fixed_coins.take() else {
        return Err(invalid(lowering));
    };
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return Err(invalid(lowering));
    };
    let Some(heads) = super::values::fixed_coin_heads(left, batch.receipt, batch.count, *value)
    else {
        return Err(invalid(lowering));
    };
    if !otherwise.instructions.is_empty() {
        return Err(invalid(lowering));
    }
    let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return Err(invalid(lowering));
    };
    let keyword = super::continuous::fixed_coin_keyword(lowering, operation)?;
    batch.branches.push((heads, keyword));
    if !scope.final_step {
        scope.fixed_coins = Some(batch);
        return Ok(());
    }
    let mut linked = super::emit::Emitter::default();
    let result = linked.parameter(ValueType::Int);
    let source = linked.parameter(ValueType::Object);
    let ability = linked.parameter(ValueType::Ability);
    let target = linked.register(ValueType::Target);
    linked.push(Operation::AsTarget {
        out: target,
        input: source,
    });
    for (heads, keyword) in batch.branches {
        let value = linked.constant(heads);
        let matches = linked.register(ValueType::Bool);
        linked.push(Operation::CompareInt {
            out: matches,
            left: result,
            right: value,
            comparison: vizier_rules::IntegerComparison::Equal,
        });
        linked.open_block();
        let tag = linked.constant(keyword.runtime_tag());
        linked.push(Operation::Capture {
            capture_tag: 0,
            value: target,
        });
        linked.push(Operation::Capture {
            capture_tag: 1,
            value: tag,
        });
        let duration = linked.register(ValueType::Duration);
        linked.push(Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        });
        linked.push(Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        let then_operations = linked.close_block();
        linked.push(Operation::If {
            condition: matches,
            then_operations,
            else_operations: Vec::new(),
        });
        if !scope.keywords.contains(&keyword) {
            scope.keywords.push(keyword);
        }
    }
    let captures = crate::compiler_continuous_effect::captured_keyword_captures();
    for capture in captures {
        linked.capture(capture);
        scope.emitter.capture(capture);
    }
    linked.require(Capability::CoreAction(ActionKind::CreateContinuousEffect));
    let body = super::frame::NodeBody::from_program(
        linked.finish(vizier_rules::ProgramKind::TriggerResolution),
    );
    scope.scheduled = Some(Box::new(super::group::part(
        super::frame::NodeAbility::Spell(body),
        super::group::PartRole::RandomOutcome,
    )));
    scope.continuous = vec![crate::compiler_continuous_effect::captured_keyword_contribution()];
    let ability = scope.ability();
    let count = scope.emitter.constant(i64::from(batch.count));
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::SampleFixedCoinBatch));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::SampleFixedCoinBatch,
        inputs: vec![ability, count],
        continuation_slot: None,
        item_bound: batch.count,
    });
    Ok(())
}

#[cfg(test)]
mod fixed_batch_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use serde_json::json;

    fn body() -> serde_json::Value {
        json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"FlipCoins","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"count":{"kind":"Constant","args":2},"protocol":"Uncalled"}}}},
            {"kind":"If","args":{"condition":{"kind":"Compare","args":{"left":{"kind":"CountCoinOutcomes","args":{"source":{"Receipt":0},"outcome":"Heads"}},"test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":2}}}}},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"DoubleStrike"}}],"duration":"EndOfTurn","evaluation":"Snapshot"}}}}]}}},
            {"kind":"If","args":{"condition":{"kind":"Compare","args":{"left":{"kind":"CountCoinOutcomes","args":{"source":{"Receipt":0},"outcome":"Heads"}},"test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":0}}}}},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"Menace"}}],"duration":"EndOfTurn","evaluation":"Snapshot"}}}}]}}}
        ]})
    }

    fn lower(input: serde_json::Value) -> Lowered<Scope> {
        let program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)?;
        Ok(scope)
    }

    #[test]
    fn fixed_batch_refuses_incorrect_receipts_and_operands() {
        assert!(lower(body()).is_ok());
        for (path, value) in [
            (
                "/instructions/0/args/operation/args/protocol",
                json!("Called"),
            ),
            ("/instructions/0/args/operation/args/count/args", json!(0)),
            (
                "/instructions/1/args/condition/args/left/args/source/Receipt",
                json!(9),
            ),
            (
                "/instructions/1/args/condition/args/test/args/comparison",
                json!("Greater"),
            ),
            (
                "/instructions/2/args/then/instructions/0/args/operation/args/duration",
                json!("EndOfCombat"),
            ),
        ] {
            let mut input = body();
            *input.pointer_mut(path).unwrap() = value;
            assert!(lower(input).is_err(), "{path}");
        }
    }

    #[test]
    fn two_headed_giant_fixed_batch_node_program_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"e0efb48b-e7e5-4ed0-a7de-c8f72d357319", "name":"Two-Headed Giant",
            "layout":"normal", "mana_cost":"{2}{R}{R}", "type_line":"Creature — Giant Warrior",
            "power":"4", "toughness":"4",
            "oracle_text":"Whenever this creature attacks, flip two coins. If both coins come up heads, this creature gains double strike until end of turn. If both coins come up tails, this creature gains menace until end of turn."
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
        let [primary, linked] = card.abilities.as_slice() else {
            panic!("fixed batch must link one outcome program")
        };
        assert_eq!(
            primary.link.as_ref().unwrap().group,
            linked.link.as_ref().unwrap().group
        );
        assert_eq!(
            linked.link.as_ref().unwrap().role,
            crate::AbilityLinkRole::Pair
        );
        assert!(primary.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::SampleFixedCoinBatch,
                item_bound: 2,
                ..
            }
        )));
        assert_eq!(
            linked
                .program
                .parameters
                .iter()
                .map(|r| r.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Int, ValueType::Object, ValueType::Ability]
        );
        let branches: Vec<_> = linked
            .program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = op
                {
                    Some((then_operations, else_operations))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(branches.len(), 2);
        assert!(branches.iter().all(|(then, otherwise)| otherwise.is_empty()
            && then.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            ))));
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        assert!(
            catalog
                .id_for_oracle("e0efb48b-e7e5-4ed0-a7de-c8f72d357319")
                .is_some()
        );
        let ability = catalog
            .abilities
            .iter()
            .find(|a| a.trigger.is_some())
            .unwrap();
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::SampleFixedCoinBatch,
                item_bound: 2,
                ..
            }
        )));
        let linked = catalog
            .ability(catalog.linked_ability_pair(ability.id).unwrap())
            .unwrap();
        let outcome = catalog
            .program(linked.programs.resolution.unwrap())
            .unwrap();
        let cases: Vec<_> = outcome
            .operations
            .windows(3)
            .filter_map(|window| {
                if let [
                    Operation::ConstInt { out, value },
                    Operation::CompareInt {
                        right,
                        comparison: vizier_rules::IntegerComparison::Equal,
                        ..
                    },
                    Operation::If {
                        then_operations, ..
                    },
                ] = window
                    && out == right
                {
                    let keyword = then_operations.iter().find_map(|op| {
                        if let Operation::ConstInt { value, .. } = op {
                            Some(*value)
                        } else {
                            None
                        }
                    })?;
                    let until_turn = then_operations.iter().any(|op| {
                        matches!(
                            op,
                            Operation::ConstDuration {
                                value: vizier_rules::DurationKind::UntilEndOfTurn,
                                ..
                            }
                        )
                    });
                    Some((*value, keyword, until_turn))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            cases,
            vec![
                (2, crate::GrantedKeyword::DoubleStrike.runtime_tag(), true),
                (0, crate::GrantedKeyword::Menace.runtime_tag(), true),
            ]
        );
    }
}
