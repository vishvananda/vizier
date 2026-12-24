use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, Register, Ruleset, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, AbilityLink, AbilityLinkRole, AbilitySpec, BinaryBranchKind,
    CompiledAbility, EffectDuration, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    PermanentType, TokenSpec,
};

const LINKED_ORDINAL_BASE: u32 = u32::MAX / 2;
const LINKED_SYNTAX: &str = "internal.random_binary_outcome";

#[path = "compiler_random_branch.rs"]
mod branch;
#[path = "compiler_called_coin_series.rs"]
mod called_coins;
#[path = "compiler_fixed_coin_batch.rs"]
mod fixed_coin_batch;

#[derive(Debug, Clone)]
pub(super) struct RandomLink {
    kind: BinaryBranchKind,
    success: Vec<EffectSpec>,
    failure: Vec<EffectSpec>,
}

pub(super) fn random_link(spec: &AbilitySpec) -> Option<RandomLink> {
    let [
        EffectSpec::BinaryBranch {
            kind,
            success,
            failure,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    matches!(
        kind,
        BinaryBranchKind::Random
            | BinaryBranchKind::RepeatingLifeStakes
            | BinaryBranchKind::FixedCoinBatch { .. }
            | BinaryBranchKind::CalledUntilLossCounters { .. }
    )
    .then_some(())?;
    Some(RandomLink {
        kind: *kind,
        success: success.clone(),
        failure: failure.clone(),
    })
}

/// Random branches that create a temporary pump use the same captured
/// characteristic contribution as an ordinary pump resolution.  The linked
/// outcome is only a resolver, so the primary ability must own this
/// contribution for the effect-creation action to find it.
pub(super) fn continuous_contributions(spec: &AbilitySpec) -> Vec<Program> {
    let Some(link) = random_link(spec) else {
        return Vec::new();
    };
    if fixed_coin_batch::face_keywords(&link).is_some() {
        return vec![crate::compiler_continuous_effect::captured_keyword_contribution()];
    }
    let pump = link
        .success
        .iter()
        .chain(&link.failure)
        .find(|effect| matches!(effect, EffectSpec::Pump { .. }))
        .cloned();
    let Some(pump) = pump else {
        return Vec::new();
    };
    let mut contribution_spec = spec.clone();
    contribution_spec.effects = vec![pump];
    contribution_spec.duration = Some(EffectDuration::UntilEndOfTurn);
    crate::compiler_continuous_effect::contributions(&contribution_spec)
}

pub(super) fn primary_link(spec: &AbilitySpec, ability: usize) -> Option<AbilityLink> {
    random_link(spec).map(|_| AbilityLink {
        group: u32::try_from(ability).expect("source ability index fits u32"),
        role: AbilityLinkRole::LinkedReference,
    })
}

pub(super) fn lower_primary(spec: &AbilitySpec) -> Option<Program> {
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::RepeatCoinFlipDamageUntilBothHeads]
    ) {
        return Some(repeated_coin_flip_damage_program());
    }
    let link = random_link(spec)?;
    if let BinaryBranchKind::FixedCoinBatch { count } = link.kind {
        return fixed_coin_batch::primary(spec, &link, count);
    }
    if matches!(link.kind, BinaryBranchKind::CalledUntilLossCounters { .. }) {
        return called_coins::primary(spec);
    }
    let ability = Register::new(0, ValueType::Ability);
    let repeating = Register::new(1, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: resolution_kind(spec.kind),
        parameters: vec![ability],
        captures: link
            .success
            .iter()
            .chain(&link.failure)
            .any(|effect| matches!(effect, EffectSpec::Pump { .. }))
            .then(crate::compiler_continuous_captures::effect_captures)
            .unwrap_or_default(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ResolveRandomBinaryOutcome,
        )]),
        operations: vec![
            Operation::ConstBool {
                out: repeating,
                value: link.kind == BinaryBranchKind::RepeatingLifeStakes,
            },
            Operation::ApplyAction {
                kind: ActionKind::ResolveRandomBinaryOutcome,
                inputs: vec![ability, repeating],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

fn repeated_coin_flip_damage_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::RepeatCoinFlipDamage),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::RepeatCoinFlipDamage,
                inputs: vec![controller, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn linked_random_outcome(
    face: usize,
    ability: usize,
    ast: &AbilityAst,
    source: String,
    mechanic: &str,
    link: &RandomLink,
    ruleset: &Ruleset,
) -> Result<CompiledAbility, String> {
    let mut spec = AbilitySpec::from_ast(ast);
    spec.activation = None;
    spec.trigger = None;
    let program = match link.kind {
        BinaryBranchKind::AlternativeCostPaid(_) => {
            return Err("alternative cost branch is not a random outcome".to_owned());
        }
        BinaryBranchKind::FixedCoinBatch { count } => fixed_coin_batch::linked(link, count)?,
        BinaryBranchKind::CalledUntilLossCounters { counter } => called_coins::counters(counter),
        BinaryBranchKind::Random
        | BinaryBranchKind::PermanentCountParity
        | BinaryBranchKind::RepeatingLifeStakes => {
            branch_program(&spec, &link.success, &link.failure)?
        }
    };
    // The primary ability owns target selection and every resolution stage.
    // The linked outcome receives the selected targets as program parameters,
    // but must not publish a second selectable contract in the catalog.
    spec.targets.clear();
    spec.resolution_payment = None;
    spec.resolution_sacrifice = None;
    spec.resolution_object_choice = None;
    spec.resolution_objects.clear();
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    Ok(CompiledAbility {
        face_index: u32::try_from(face).expect("source face index fits u32"),
        ordinal: LINKED_ORDINAL_BASE
            .checked_sub(u32::try_from(ability).expect("source ability index fits u32"))
            .expect("linked ability ordinal"),
        intrinsic: false,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        context_syntax: Vec::new(),
        syntax_form: LINKED_SYNTAX.to_owned(),
        mechanic_id: mechanic.to_owned(),
        link: Some(AbilityLink {
            group: u32::try_from(ability).expect("source ability index fits u32"),
            role: AbilityLinkRole::Pair,
        }),
        ast: ast.clone(),
        spec,
        program,
        condition_program: None,
        activation_cost_adjustment: None,
        activation_mana_colors_among: None,
        static_value: None,
        payment_preparation_program: None,
        payment_alternate_program: None,
        event_body: None,
        continuous_programs: Vec::new(),
        verification,
        modes: Vec::new(),
        display: None,
        tokens: Vec::new(),
        keywords: Vec::new(),
        trigger_captures: None,
        payment_capture: None,
        entry_subtype: None,
        trigger_optional: false,
        uses_attached_object: false,
        resolution_number_choice: None,
        resolution_subgame: None,
        static_selector: None,
        static_condition: None,
        named_conjure: None,
        rampage: false,
    })
}

/// Registers a random branch may read while it lowers its effects.
struct BranchRegisters<'a> {
    /// One register per player target group, bound before the controller so
    /// the resolver's leading player parameters receive those targets.
    target_players: Vec<Register>,
    controller: Register,
    source: Register,
    ability: Option<Register>,
    token_definitions: Vec<(&'a TokenSpec, Register)>,
    targets: Vec<Register>,
}

fn is_player_target(target: &crate::TargetSpec) -> bool {
    matches!(
        target.predicate,
        crate::TargetSpecPredicate::Player | crate::TargetSpecPredicate::OpponentPlayer
    )
}

fn branch_program(
    spec: &AbilitySpec,
    success: &[EffectSpec],
    failure: &[EffectSpec],
) -> Result<Program, String> {
    let mut next = 0;
    let target_players = spec
        .targets
        .iter()
        .filter(|target| is_player_target(target))
        .map(|_| allocate(&mut next, ValueType::Target))
        .collect::<Vec<_>>();
    let controller = allocate(&mut next, ValueType::Player);
    let source = allocate(&mut next, ValueType::Object);
    let has_pump = success
        .iter()
        .chain(failure)
        .any(|effect| matches!(effect, EffectSpec::Pump { .. }));
    let ability = has_pump.then(|| allocate(&mut next, ValueType::Ability));
    let outcome = allocate(&mut next, ValueType::Bool);
    let tokens = success
        .iter()
        .chain(failure)
        .filter_map(|effect| match effect {
            EffectSpec::CreateToken { token, .. } => Some(token),
            _ => None,
        })
        .collect::<Vec<_>>();
    let definitions = tokens
        .iter()
        .map(|_| allocate(&mut next, ValueType::Definition))
        .collect::<Vec<_>>();
    let token_definitions = tokens
        .iter()
        .copied()
        .zip(definitions.iter().copied())
        .collect::<Vec<_>>();
    let targets = spec
        .targets
        .iter()
        .filter(|target| !is_player_target(target))
        .map(|_| allocate(&mut next, ValueType::Target))
        .collect::<Vec<_>>();
    let registers = BranchRegisters {
        target_players: target_players.clone(),
        controller,
        source,
        ability,
        token_definitions,
        targets: targets.clone(),
    };
    let mut capabilities = BTreeSet::new();
    let then_operations = branch::operations(success, &registers, &mut next, &mut capabilities)?;
    let else_operations = branch::operations(failure, &registers, &mut next, &mut capabilities)?;
    let kind = branch_kind(resolution_kind(spec.kind), &capabilities);
    let mut parameters = target_players;
    parameters.extend([controller, source]);
    if let Some(ability) = ability {
        parameters.push(ability);
    }
    parameters.push(outcome);
    parameters.extend(definitions);
    parameters.extend(targets);
    Ok(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: if has_pump {
            crate::compiler_continuous_captures::effect_captures()
        } else {
            Vec::new()
        },
        required_capabilities: capabilities,
        operations: vec![
            Operation::If {
                condition: outcome,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ],
    })
}

fn loss_operations(
    effect: &EffectSpec,
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
) -> Result<Vec<Operation>, String> {
    let BranchRegisters {
        target_players,
        controller,
        ..
    } = registers;
    let controller = *controller;
    let EffectSpec::PlayerLosesGame { recipient } = effect else {
        return Err("loss branch needs a player-loss effect".to_owned());
    };
    let (player, mut operations) = match recipient {
        EffectRecipient::AbilityController => (controller, Vec::new()),
        EffectRecipient::Target => {
            let [target] = target_players.as_slice() else {
                return Err("player loss branch needs one player target".to_owned());
            };
            let player = allocate(next, ValueType::Player);
            capabilities.insert(Capability::StateQuery);
            (
                player,
                vec![Operation::Query {
                    out: player,
                    kind: vizier_rules::QueryKind::TargetController,
                    inputs: vec![*target],
                }],
            )
        }
        _ => return Err("unsupported player-loss recipient".to_owned()),
    };
    operations.push(Operation::ApplyAction {
        kind: ActionKind::LoseGame,
        inputs: vec![player],
        continuation_slot: None,
        item_bound: 1,
    });
    capabilities.insert(Capability::CoreAction(ActionKind::LoseGame));
    Ok(operations)
}

fn dynamic_damage_operations(
    count_target_controller: bool,
    recipient: EffectRecipient,
    controller: Register,
    targets: &[Register],
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
) -> Result<Vec<Operation>, String> {
    let [target] = targets else {
        return Err("random dynamic damage needs one target".to_owned());
    };
    let mut operations = vec![Operation::ValidateTarget {
        target: *target,
        target_spec: 1,
    }];
    let count_player = if count_target_controller {
        let player = allocate(next, ValueType::Player);
        operations.push(Operation::Query {
            out: player,
            kind: vizier_rules::QueryKind::TargetController,
            inputs: vec![*target],
        });
        player
    } else {
        controller
    };
    let battlefield = allocate(next, ValueType::Region);
    let type_mask = allocate(next, ValueType::Int);
    let creatures = allocate(next, ValueType::ObjectSet);
    let controlled_objects = allocate(next, ValueType::ObjectSet);
    let amount = allocate(next, ValueType::Int);
    operations.extend([
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: type_mask,
            value: i64::from(PermanentType::Creature.runtime_bit()),
        },
        Operation::Select {
            out: creatures,
            selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![battlefield, type_mask],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: controlled_objects,
            selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: vec![creatures, count_player],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: amount,
            kind: vizier_rules::QueryKind::ObjectSetSize,
            inputs: vec![controlled_objects],
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![
                match recipient {
                    EffectRecipient::Target => *target,
                    EffectRecipient::AbilityController => controller,
                    _ => return Err("unsupported random dynamic damage recipient".to_owned()),
                },
                amount,
            ],
        },
    ]);
    capabilities.extend([
        Capability::TargetValidation,
        Capability::CandidateSelection,
        Capability::RegionQuery,
        Capability::StateQuery,
        Capability::DamageProposal,
    ]);
    Ok(operations)
}

fn allocate(next: &mut u16, value_type: ValueType) -> Register {
    let register = Register::new(*next, value_type);
    *next = next
        .checked_add(1)
        .expect("random branch register capacity");
    register
}

/// The narrowest resolution kind that admits every action a branch uses.
///
/// Both resolution kinds run a branch as one stack-ability resolution, and
/// `ActionKind::LoseGame` is contracted for trigger resolution alone, so a
/// branch that ends a player's game declares the kind its actions admit rather
/// than the kind its ability would otherwise prefer.
fn branch_kind(preferred: ProgramKind, capabilities: &BTreeSet<Capability>) -> ProgramKind {
    let admitted = |kind: ProgramKind| {
        capabilities.iter().all(|capability| match capability {
            Capability::CoreAction(action) => {
                action.contract().allowed_program_kinds.contains(&kind)
            }
            _ => true,
        })
    };
    if admitted(preferred) {
        preferred
    } else {
        ProgramKind::TriggerResolution
    }
}

const fn resolution_kind(kind: AbilityKind) -> ProgramKind {
    match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Activated | AbilityKind::Spell | AbilityKind::Static => {
            ProgramKind::Resolution
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combat_loss_keeps_its_random_branch_in_the_catalog() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = crate::rule_operand_render_tests::YDWEN_EFREET_SOURCE;
        let compiled = crate::compile_json_line(source, &ruleset).expect("composable combat loss");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact =
            crate::compile_cardpack_artifact(source, &evidence).expect("typed combat artifact");
        let catalog = crate::load_cardpack(&artifact)
            .expect("loaded artifact")
            .catalog;
        let branch = catalog
            .programs
            .iter()
            .flat_map(|program| &program.operations)
            .find_map(|operation| {
                if let Operation::If {
                    else_operations, ..
                } = operation
                {
                    Some(else_operations)
                } else {
                    None
                }
            })
            .expect("random branch");
        assert!(branch.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                ..
            }
        )));
    }

    #[test]
    fn compiles_activated_and_attack_trigger_coin_flips_to_one_action() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (source, expected) in [
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000201","name":"Any Bottle","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to you."}"#,
                "{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to you.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000202","name":"Any Djinn","layout":"normal","mana_cost":"{R}{R}{R}","type_line":"Creature — Djinn","oracle_text":"Whenever this creature attacks, flip a coin. If you lose the flip, remove this creature from combat and tap it.","power":"6","toughness":"3"}"#,
                "Whenever this creature attacks, flip a coin. If you lose the flip, remove this creature from combat and tap it.",
            ),
        ] {
            let compiled =
                crate::compile_oracle_fixture(source, &ruleset).expect("random outcome card");
            let [primary, linked] = compiled.abilities.as_slice() else {
                panic!("primary and linked random outcome ability")
            };
            assert!(primary.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ResolveRandomBinaryOutcome,
                    ..
                }
            )));
            assert!(
                linked
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(operation, Operation::If { .. }))
            );
            let linked_ruleset =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                    .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
            let actual = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .expect("source-blind random outcome text");
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn coin_flip_separates_token_creation_from_opponent_damage() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000203","name":"Any Bottle","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to each opponent."}"#;
        let card = crate::compile_oracle_fixture(source, &ruleset).unwrap();
        let [primary, branch] = card.abilities.as_slice() else {
            panic!("linked flip")
        };
        assert_eq!(
            primary.link.as_ref().unwrap().group,
            branch.link.as_ref().unwrap().group
        );
        let [
            Operation::If {
                then_operations,
                else_operations,
                ..
            },
            Operation::Return,
        ] = branch.program.operations.as_slice()
        else {
            panic!("outcome")
        };
        assert!(matches!(
            then_operations.as_slice(),
            [
                Operation::ConstInt { value: 1, .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            ]
        ));
        let [
            Operation::ConstInt {
                out: damage,
                value: 5,
            },
            Operation::Select {
                out: players,
                selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                ..
            },
            Operation::Simultaneous { operations, .. },
        ] = else_operations.as_slice()
        else {
            panic!("simultaneous damage")
        };
        let [
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            },
        ] = operations.as_slice()
        else {
            panic!("each player")
        };
        assert_eq!(players, collection);
        let [
            Operation::Query {
                kind: vizier_rules::QueryKind::PlayersAreOpponents,
                inputs,
                out,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
        ] = operations.as_slice()
        else {
            panic!("opponent test")
        };
        assert_eq!(inputs, &[branch.program.parameters[0], *item]);
        assert_eq!(condition, out);
        assert!(else_operations.is_empty());
        assert!(matches!(then_operations.as_slice(),[
            Operation::AsTarget{input,out},Operation::ProposeEvent{kind:ProposalKind::Damage,inputs}
        ] if input==item && inputs==&[*out,*damage]));
        let malformed = source.replace("deals 5 damage", "deals fivefold damage");
        assert!(crate::compile_oracle_fixture(&malformed, &ruleset).is_err());
    }

    #[test]
    fn compiles_draw_or_counter_with_composable_spell_target() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"ec85a375-fe38-4b11-af0e-f2b466181dd7","name":"Goblin Artisans","layout":"normal","mana_cost":"{R}","type_line":"Creature — Goblin Artificer","oracle_text":"{T}: Flip a coin. If you win the flip, draw a card. If you lose the flip, counter target artifact spell you control that isn't the target of an ability from another creature named Goblin Artisans.","power":"1","toughness":"1"}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("draw-or-counter card");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("primary and linked random outcome ability")
        };
        assert!(matches!(
            primary.spec.targets.as_slice(),
            [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::SpellCharacteristics {
                    required_types,
                    source_controller_only: true,
                    excluding_abilities_from_other_sources: Some((PermanentType::Creature, name)),
                },
                ..
            }] if required_types == &[PermanentType::Artifact] && name == "Goblin Artisans"
        ));
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } if then_operations.iter().any(|operation| matches!(
                operation,
                Operation::ProposeEvent { kind: ProposalKind::Draw, .. }
            )) && else_operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction { kind: ActionKind::CounterStackObject, .. }
            ))
        )));
        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("canonical rules text");
        assert_eq!(
            rendered,
            "{T}: Flip a coin. If you win the flip, draw a card. If you lose the flip, counter target artifact spell you control that isn't the target of an ability from another creature named Goblin Artisans."
        );
        crate::compiler_ice_tests::goblin_lyre_compiler_assertions();
    }
}
