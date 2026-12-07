use std::collections::BTreeSet;
#[path = "compiler_discard_controller.rs"]
mod controller;
#[cfg(test)]
#[path = "compiler_discard_damage.rs"]
mod damage;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, ProposalKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{activated_effects, spell_effects};
use crate::{
    AbilityAst, AbilityKind, ActivationSpec, EffectRecipient, EffectSpec, NumberExpr,
    NumberVariable, RandomHandProcedureKind, ResourceSequenceKind, TargetSpecPredicate,
};

pub(crate) fn random_creature_discard(
    activation: ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::OpponentPlayer,
            )],
            vec![EffectSpec::RandomHandProcedure {
                recipient: EffectRecipient::Target,
                kind: RandomHandProcedureKind::RevealAndDiscardRandomCreature,
            }],
            None,
        ),
        "activated.targeted_random_creature_discard",
        "discard.targeted_random_creature",
    )
}

pub(crate) fn random_card_payment(
    activation: ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            vec![EffectSpec::RandomHandProcedure {
                recipient: EffectRecipient::Target,
                kind: RandomHandProcedureKind::RevealRandomCardForConditionalLife,
            }],
            None,
        ),
        "activated.targeted_random_hand_card_conditional_life",
        "discard.targeted_random_hand_card_conditional_life",
    )
}

pub(crate) fn random_discard_then_draw_activation(
    activation: crate::ActivationSpec,
    discard_count: i64,
    draw_count: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![
                EffectSpec::RandomDiscard {
                    count: NumberExpr::Constant(discard_count),
                    recipient: EffectRecipient::AbilityController,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(draw_count),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            None,
        ),
        "activated.random_discard_then_draw",
        "card_flow.random_discard_then_draw",
    )
}

pub(crate) fn controller_turn_discard(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)],
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ChosenDiscard {
                    count: NumberExpr::Constant(1),
                    player: EffectRecipient::Target,
                    chooser: EffectRecipient::Target,
                },
            )],
            None,
        ),
        "activated.targeted_chosen_discard",
        "discard.targeted_chosen",
    )
}

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::RandomDiscard {
            count: NumberExpr::Constant(discard_count),
            recipient: EffectRecipient::AbilityController,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(draw_count),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let discard = Register::new(1, ValueType::Int);
    let draw = Register::new(2, ValueType::Int);
    let kind = match spec.kind {
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DiscardRandom),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: discard,
                value: *discard_count,
            },
            Operation::ConstInt {
                out: draw,
                value: *draw_count,
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardRandom,
                inputs: vec![player, discard],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, draw],
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn optional_discard_then_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ResourceSequence(
                ResourceSequenceKind::OptionalDiscardThenDamage { maximum: 3 },
            )],
            None,
        ),
        "spell.each_player_may_discard_up_to_damage",
        "resource.each_player_may_discard_up_to_then_damage",
    )
}

pub(crate) fn fractional_resource_sequence(
    divisor: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ResourceSequence(
                ResourceSequenceKind::FractionalLoss { divisor },
            )],
            None,
        ),
        "spell.each_player_fractional_resources",
        "resource.each_player_fractional_loss",
    )
}

pub(super) fn look_and_choose_discard(
    count: NumberExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::LookAtHandAndChooseDiscard {
                    count,
                    player: EffectRecipient::Target,
                    chooser: EffectRecipient::AbilityController,
                    optional: false,
                    excluded_types: Vec::new(),
                },
            )],
            None,
        ),
        "spell.targeted_chosen_discard_count",
        "discard.targeted_chosen_count",
    )
}

pub(super) fn targeted_random(count: NumberExpr) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)],
            vec![EffectSpec::RandomDiscard {
                count,
                recipient: EffectRecipient::Target,
            }],
            None,
        ),
        "spell.targeted_random_discard",
        "discard.targeted_random",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    if let EffectSpec::Primitive(crate::EffectPrimitive::LookAtHandAndChooseDiscard {
        count,
        player: crate::EffectRecipient::Target,
        chooser: crate::EffectRecipient::AbilityController,
        optional,
        excluded_types,
    }) = effect
    {
        return if *optional
            && *count == NumberExpr::Constant(1)
            && excluded_types == &[crate::PermanentType::Land]
        {
            crate::compiler_discard_optional::lower(kind)
        } else if !*optional && excluded_types.is_empty() {
            Some(lower_look_at_hand_and_choose_discard(count))
        } else {
            None
        };
    }
    if let EffectSpec::ResourceSequence(sequence) = effect {
        if *sequence == ResourceSequenceKind::EachPlayerMayPutPermanentFromHand {
            return None;
        }
        return Some(lower_each_player_resource_sequence(*sequence));
    }
    if let EffectSpec::RandomHandProcedure {
        recipient: EffectRecipient::Target,
        kind: procedure,
    } = effect
    {
        return Some(lower_random_hand_procedure(kind, *procedure));
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::DrawThenDiscardChosen {
        only_if_drawn,
        optional: false,
        draw_count,
        discard_count,
        recipient: EffectRecipient::AbilityController,
    }) = effect
    {
        return Some(lower_draw_then_discard(
            *draw_count,
            *discard_count,
            *only_if_drawn,
        ));
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
        count,
        player,
        chooser,
    }) = effect
    {
        if *player == EffectRecipient::AbilityController
            && *chooser == EffectRecipient::AbilityController
        {
            return controller::lower(count, kind);
        }
        return match (count, *player, *chooser) {
            (NumberExpr::Constant(count), EffectRecipient::Target, EffectRecipient::Target) => {
                Some(if *count == 1 {
                    lower_chosen_discard()
                } else {
                    lower_counted_chosen_discard(*count)
                })
            }
            (
                NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower),
                EffectRecipient::Target,
                EffectRecipient::Target,
            ) if kind == AbilityKind::Spell => {
                let mut program = lower_counted_chosen_discard(0);
                crate::compiler_numeric::replace_count_with_paid_power(&mut program, 1);
                Some(program)
            }
            (
                NumberExpr::Constant(1),
                EffectRecipient::TriggerEventPlayer,
                EffectRecipient::AbilityController,
            ) => Some(lower_trigger_event_player_chosen_discard()),
            (
                NumberExpr::Constant(1),
                EffectRecipient::TriggerEventPlayer,
                EffectRecipient::TriggerEventPlayer,
            ) => Some(lower_damaged_player_chosen_discard()),
            (_, EffectRecipient::TriggerEventPlayer, EffectRecipient::TriggerEventPlayer)
                if kind == AbilityKind::Triggered =>
            {
                Some(lower_trigger_event_player_chosen_discard_count(count))
            }
            _ => None,
        };
    }
    let EffectSpec::RandomDiscard { count, recipient } = effect else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let count_register = Register::new(1, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    let validate_target = *recipient == EffectRecipient::Target;
    if validate_target {
        operations.push(Operation::ValidateTarget {
            target: player,
            target_spec: 1,
        });
    }
    match count {
        NumberExpr::Constant(value) => operations.push(Operation::ConstInt {
            out: count_register,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(count_register),
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Add(_, _)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => {
            unreachable!("unsupported discard expressions are rejected before lowering")
        }
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::DiscardRandom,
            inputs: vec![player, count_register],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    let mut required_capabilities =
        BTreeSet::from([Capability::CoreAction(ActionKind::DiscardRandom)]);
    if validate_target {
        required_capabilities.insert(Capability::TargetValidation);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Spell => ProgramKind::Resolution,
            AbilityKind::Activated | AbilityKind::Static => unreachable!("random discard kind"),
        },
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn lower_each_player_resource_sequence<Count: Copy + Into<i64>>(
    sequence: ResourceSequenceKind<Count>,
) -> Program {
    let (mode_value, parameter_value) = sequence.operands();
    let controller = Register::new(0, ValueType::Player);
    let players = Register::new(1, ValueType::PlayerSet);
    let mode = Register::new(2, ValueType::Int);
    let parameter = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::DiscardProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::TapStateProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::EachPlayerResourceSequence),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: mode,
                value: mode_value,
            },
            Operation::ConstInt {
                out: parameter,
                value: parameter_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::EachPlayerResourceSequence,
                inputs: vec![players, mode, parameter, controller],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

fn lower_random_hand_procedure(kind: AbilityKind, procedure: RandomHandProcedureKind) -> Program {
    let player = Register::new(0, ValueType::Player);
    let mode = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: resolution_program_kind(kind),
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::DiscardProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::RandomHandProcedure),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(procedure.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::RandomHandProcedure,
                inputs: vec![player, mode],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

fn resolution_program_kind(kind: AbilityKind) -> ProgramKind {
    match kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => unreachable!("random hand effects are not static"),
    }
}

fn lower_draw_then_discard(draw_count: u16, discard_count: u16, only_if_drawn: bool) -> Program {
    let player = Register::new(0, ValueType::Player);
    let draw = Register::new(1, ValueType::Int);
    let discard = Register::new(2, ValueType::Int);
    let only_drawn = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DrawThenDiscardChosen),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: draw,
                value: i64::from(draw_count),
            },
            Operation::ConstInt {
                out: discard,
                value: i64::from(discard_count),
            },
            Operation::ConstBool {
                out: only_drawn,
                value: only_if_drawn,
            },
            Operation::ApplyAction {
                kind: ActionKind::DrawThenDiscardChosen,
                inputs: vec![player, draw, discard, only_drawn],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

fn lower_chosen_discard() -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DiscardChosen),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardChosen,
                inputs: vec![player, player],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

fn lower_trigger_event_player_chosen_discard() -> Program {
    let observed_spell = Register::new(0, ValueType::Object);
    let chooser = Register::new(1, ValueType::Player);
    let player = Register::new(2, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![observed_spell, chooser],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DiscardChosen),
        ]),
        operations: vec![
            Operation::Query {
                out: player,
                kind: vizier_rules::QueryKind::Controller,
                inputs: vec![observed_spell],
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardChosen,
                inputs: vec![player, chooser],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

/// The damaged player is the damage trigger's only parameter and chooses
/// their own discard.
fn lower_damaged_player_chosen_discard() -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DiscardChosen),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DiscardChosen,
                inputs: vec![player, player],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

fn lower_trigger_event_player_chosen_discard_count(count: &NumberExpr) -> Program {
    let player = Register::new(0, ValueType::Player);
    let count_register = Register::new(1, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    match count {
        NumberExpr::Constant(value) => operations.push(Operation::ConstInt {
            out: count_register,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(count_register),
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Add(_, _)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => {
            unreachable!("unsupported chosen-discard expressions are rejected before lowering")
        }
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs: vec![player, player, count_register],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
            Capability::CoreAction(ActionKind::TargetHandDiscardByChooser),
        ]),
        operations,
    }
}

/// The target player is program parameter 0, so the second `Player` parameter
/// resolves to the ability's controller: the player who looks and chooses.
fn lower_look_at_hand_and_choose_discard(count: &NumberExpr) -> Program {
    let player = Register::new(0, ValueType::Player);
    let chooser = Register::new(1, ValueType::Player);
    let discard = Register::new(2, ValueType::Int);
    let mut parameters = vec![player, chooser];
    let mut operations = vec![Operation::ValidateTarget {
        target: player,
        target_spec: 1,
    }];
    match count {
        NumberExpr::Constant(value) => operations.push(Operation::ConstInt {
            out: discard,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(discard),
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Add(_, _)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => {
            unreachable!("unsupported chosen-discard expressions are rejected before lowering")
        }
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs: vec![player, chooser, discard],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
            Capability::CoreAction(ActionKind::TargetHandDiscardByChooser),
        ]),
        operations,
    }
}

fn lower_counted_chosen_discard(count: i64) -> Program {
    let mut program = lower_chosen_discard();
    let player = program.parameters[0];
    let count_register = Register::new(1, ValueType::Int);
    program
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::DiscardChosen));
    program.required_capabilities.insert(Capability::CoreAction(
        ActionKind::TargetHandDiscardByChooser,
    ));
    program
        .required_capabilities
        .insert(Capability::DiscardProposal);
    program.operations.splice(
        1..2,
        [
            Operation::ConstInt {
                out: count_register,
                value: count,
            },
            Operation::ApplyAction {
                kind: ActionKind::TargetHandDiscardByChooser,
                inputs: vec![player, player, count_register],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
        ],
    );
    program
}

#[cfg(test)]
mod tests {
    use crate::{
        AbilityAst, ActivationTiming, EffectRecipient, EffectSpec, RandomHandProcedureKind,
        ResourceSequenceKind, default_ruleset,
    };
    use vizier_rules::{ActionKind, Capability, Operation, SelectorKind, ValueType};

    fn mind_bomb_each_player_may_discard_then_takes_damage() {
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"fad1562d-0ab9-4a3f-b80a-476d8132f66d","name":"Any Mind Bomb","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Each player may discard up to three cards. Any Mind Bomb deals damage to each player equal to 3 minus the number of cards they discarded this way."}"#,
            &default_ruleset().expect("ruleset"),
        )
        .expect("each-player optional discard spell");

        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if spell.effects
                    == [EffectSpec::ResourceSequence(
                        ResourceSequenceKind::OptionalDiscardThenDamage { maximum: 3 },
                    )]
        ));
        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::Select {
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs,
                    ..
                },
                Operation::ConstInt {
                    value: vizier_rules::EACH_PLAYER_RESOURCE_OPTIONAL_DISCARD_DAMAGE,
                    ..
                },
                Operation::ConstInt { value: 3, .. },
                Operation::ApplyAction {
                    kind: ActionKind::EachPlayerResourceSequence,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ] if inputs.is_empty()
        ));
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
    }

    #[test]
    fn targeted_chosen_discard_compiles_without_card_identity_dispatch() {
        super::damage::tests::damage_discard_compiles_lowers_and_round_trips();
        crate::compiler_triggers::entry_discard_draw::tests::entry_discard_draw_compiles_and_renders();
        crate::compiler_entry_discard::tests::entry_discard_parses_lowers_and_renders_generic_sources();
        crate::compiler_entry_discard::tests::entry_discard_decoder_refuses_a_missing_capture();
        crate::compiler_discard_revealed::tests::oracle_compositions_compile_and_render_without_losing_discard();
        crate::compiler_discard_revealed_hosts::tests::ability_hosts_share_the_discard_primitive_and_render_their_costs_and_trigger();
        crate::compiler_discard_revealed_hosts::tests::a_modal_spell_reuses_the_same_discard_lowering();
        assert_targeted_random_hand_discard_actions_compile_as_typed_rules();
        mind_bomb_each_player_may_discard_then_takes_damage();
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000154","name":"Any Discard Device","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{3}, {T}: Target player discards a card. Activate only during your turn."}"#,
            &ruleset,
        )
        .expect("chosen discard device");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.timing == ActivationTiming::ControllerTurn
                    && matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard { .. })])
        ));
        assert!(
            compiled.abilities[0]
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::DiscardChosen))
        );
        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::DiscardChosen,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        ));
        let spell = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000315","name":"Any Mind Ravel","layout":"normal","mana_cost":"{2}{B}","type_line":"Sorcery","oracle_text":"Target player discards a card."}"#,
            &ruleset,
        )
        .expect("targeted discard spell");
        assert!(matches!(
            &spell.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if spell.targets.len() == 1
                    && spell.targets[0].predicate == crate::TargetSpecPredicate::Player
                    && matches!(spell.effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard { .. })])
        ));
        assert!(matches!(
            spell.abilities[0].program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::DiscardChosen,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        ));

        let triggered = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000155","name":"Typed Specter","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Creature — Specter","oracle_text":"Whenever this creature deals damage to a player, that player discards a card.","power":"2","toughness":"3"}"#,
            &ruleset,
        )
        .expect("damage-triggered chosen discard");
        assert!(matches!(
            &triggered.abilities[0].ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == crate::TriggerEventKind::Damage
                    && trigger.controller_scope == crate::TriggerControllerScope::Any
                    && trigger.subject == crate::TriggerSubject::Source
                    && effects == &[crate::EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
                        count: crate::NumberExpr::Constant(1),
                        player: EffectRecipient::TriggerEventPlayer,
                        chooser: EffectRecipient::TriggerEventPlayer,
                    })]
        ));
        assert!(matches!(
            triggered.abilities[0].program.operations.as_slice(),
            [
                Operation::ApplyAction {
                    kind: ActionKind::DiscardChosen,
                    inputs,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ] if inputs.len() == 2 && inputs[0] == inputs[1]
        ));
    }

    fn assert_targeted_random_hand_discard_actions_compile_as_typed_rules() {
        let ruleset = default_ruleset().expect("ruleset");
        let rag_man = crate::compile_oracle_fixture(
            r#"{"oracle_id":"8132c521-44e2-4fc0-b3de-e5b92d04463a","name":"Rag Man","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Creature — Human Minion","oracle_text":"{B}{B}{B}, {T}: Target opponent reveals their hand and discards a creature card at random. Activate only during your turn.","power":"2","toughness":"1"}"#,
            &ruleset,
        )
        .expect("Rag Man");
        assert!(matches!(
            &rag_man.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.timing == ActivationTiming::ControllerTurn
                    && effects == &[EffectSpec::RandomHandProcedure {
                        recipient: EffectRecipient::Target,
                        kind: RandomHandProcedureKind::RevealAndDiscardRandomCreature,
                    }]
        ));
        assert!(matches!(
            rag_man.abilities[0].program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::ConstInt {
                    value: vizier_rules::RANDOM_HAND_DISCARD_CREATURE,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::RandomHandProcedure,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        ));

        let wand = crate::compile_oracle_fixture(
            r#"{"oracle_id":"3ec1ccd7-4970-4032-be7a-9e76ca6a139e","name":"Wand of Ith","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: Target player reveals a card at random from their hand. If it's a land card, that player discards it unless they pay 1 life. If it isn't a land card, the player discards it unless they pay life equal to its mana value. Activate only during your turn."}"#,
            &ruleset,
        )
        .expect("Wand of Ith");
        assert!(matches!(
            &wand.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.timing == ActivationTiming::ControllerTurn
                    && effects == &[EffectSpec::RandomHandProcedure {
                        recipient: EffectRecipient::Target,
                        kind: RandomHandProcedureKind::RevealRandomCardForConditionalLife,
                    }]
        ));
        assert!(matches!(
            wand.abilities[0].program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::ConstInt {
                    value: vizier_rules::RANDOM_HAND_CONDITIONAL_LIFE,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::RandomHandProcedure,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        ));
    }

    #[test]
    fn draw_then_chosen_discard_compiles_as_one_typed_continuation() {
        let ruleset = default_ruleset().expect("ruleset");
        for (index, name, draw_text, discard_text, draw_count, discard_count) in [
            (1, "Any Bazaar", "two cards", "three cards", 2, 3),
            (2, "Any Tome", "a card", "a card", 1, 1),
            (3, "Any Tome Two", "two cards", "a card", 2, 1),
        ] {
            let oracle_text =
                format!("{{2}}, {{T}}: Draw {draw_text}, then discard {discard_text}.");
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000031{index}","name":"{name}","layout":"normal","mana_cost":"{{3}}","type_line":"Artifact","oracle_text":"{oracle_text}"}}"#
            );
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("draw then discard");
            assert!(matches!(
                &compiled.abilities[0].ast,
                AbilityAst::ActivatedEffects { effects, .. }
                    if effects == &[EffectSpec::Primitive(crate::EffectPrimitive::DrawThenDiscardChosen { only_if_drawn: false, optional: false,
                        draw_count,
                        discard_count,
                        recipient: EffectRecipient::AbilityController,
                    })]
            ));
            assert!(matches!(
                compiled.abilities[0].program.operations.as_slice(),
                [
                    Operation::ConstInt { .. },
                    Operation::ConstInt { .. },
                    Operation::ConstBool { value: false, .. },
                    Operation::ApplyAction {
                        kind: ActionKind::DrawThenDiscardChosen,
                        continuation_slot: Some(0),
                        ..
                    },
                    Operation::Return,
                ]
            ));
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
                .expect("draw and discard evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence)
                .expect("draw and discard artifact");
            let pack = crate::load_cardpack(&bytes).expect("draw and discard cardpack");
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            assert_eq!(
                report.blocks[0]
                    .plain_text(&pack.catalog)
                    .expect("rules text"),
                oracle_text
            );
        }
        mind_warp_compiles_to_a_counted_targeted_discard();
        pox_compiles_to_the_typed_fractional_resource_sequence();
        drawn_card_discard_wording_still_roundtrips();
    }

    fn drawn_card_discard_wording_still_roundtrips() {
        let oracle_text = "{T}, Discard a black card: Draw two cards, then discard one of them.";
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000319","name":"Generic Sorcerer","layout":"normal","type_line":"Creature — Human Wizard","oracle_text":"{oracle_text}","power":"1","toughness":"1"}}"#
        );
        let compiled = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
            .expect("drawn card discard");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("cardpack");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.blocks[0]
                .plain_text(&pack.catalog)
                .expect("rules text"),
            oracle_text
        );
    }

    fn mind_warp_compiles_to_a_counted_targeted_discard() {
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"5109aa76-ca40-44d1-abb4-5e7a23a2c274","name":"Mind Warp","layout":"normal","mana_cost":"{X}{3}{B}","type_line":"Sorcery","oracle_text":"Look at target player's hand and choose X cards from it. That player discards those cards."}"#,
            &ruleset,
        )
        .expect("Mind Warp");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if spell.effects == [EffectSpec::Primitive(crate::EffectPrimitive::LookAtHandAndChooseDiscard {
                    count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                    player: EffectRecipient::Target,
                    chooser: EffectRecipient::AbilityController,
                    optional: false,
                    excluded_types: Vec::new(),
                })]
        ));
        let program = &compiled.abilities[0].program;
        assert!(
            program
                .required_capabilities
                .contains(&Capability::DiscardProposal)
        );
        // The target player is parameter 0; the chooser parameter falls
        // through to the spell's controller.
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|parameter| parameter.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Player, ValueType::Player, ValueType::Int]
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::TargetHandDiscardByChooser,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        ));
    }

    fn pox_compiles_to_the_typed_fractional_resource_sequence() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"539d7c1a-b5e9-4204-9109-ddb2e8dec168","name":"Pox","layout":"normal","mana_cost":"{B}{B}{B}","type_line":"Sorcery","oracle_text":"Each player loses a third of their life, then discards a third of the cards in their hand, then sacrifices a third of the creatures they control of their choice, then sacrifices a third of the lands they control of their choice. Round up each time."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Pox");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if spell.effects
                    == [EffectSpec::ResourceSequence(
                        ResourceSequenceKind::FractionalLoss { divisor: 3 },
                    )]
        ));
        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::Select {
                    selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                    ..
                },
                Operation::ConstInt {
                    value: vizier_rules::EACH_PLAYER_RESOURCE_FRACTIONAL_LOSS,
                    ..
                },
                Operation::ConstInt { value: 3, .. },
                Operation::ApplyAction {
                    kind: ActionKind::EachPlayerResourceSequence,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        ));
        let mismatched_divisors = source.replace("a third of their life", "half of their life");
        assert!(crate::compile_oracle_fixture(&mismatched_divisors, &ruleset).is_err());
    }
}
