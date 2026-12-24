//! Lower scalar decisions to typed registers and ordinary ordered proposals.

use crate::ability_spec::{ChosenValueUse, EffectRecipient, ValueChoiceSpec};
use crate::compiler_continuous_captures::source_chosen_color_effect_captures;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DecisionKind, DurationKind,
    IterationAuthority, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, ScalarChoiceKind, SelectorKind, ValueType,
};

use crate::compiler_continuous_captures::SOURCE_CHOSEN_COLOR_CAPTURE;

pub(super) fn source_color() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::Color,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::Record {
            recipient: EffectRecipient::Source,
        },
        optional: false,
    }
}

pub(super) fn optional_source_colors() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::Color,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::SetSourceColors,
        optional: true,
    }
}

pub(super) fn target_color_and_set() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::Color,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::SetTargetColor,
        optional: false,
    }
}

pub(super) fn source_land_type() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::LandType,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::Record {
            recipient: EffectRecipient::Source,
        },
        optional: false,
    }
}

pub(crate) fn target_land_type() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::LandType,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::Record {
            recipient: EffectRecipient::Target,
        },
        optional: false,
    }
}

pub(super) fn landwalk_contributions(spec: &crate::AbilitySpec) -> Option<Vec<Program>> {
    let contribution = match spec.effects.as_slice() {
        [
            crate::EffectSpec::ScalarValueChoice(choice),
            crate::EffectSpec::GiveAbility {
                recipient: EffectRecipient::Source,
                ..
            },
        ] if *choice == source_land_type() => {
            crate::compiler_static::ice::captured_land_type_landwalk_program()
        }
        [
            crate::EffectSpec::ScalarValueChoice(choice),
            crate::EffectSpec::GiveAbility {
                recipient: EffectRecipient::Target,
                granted,
                ..
            },
        ] if *choice == target_land_type() && is_snow_landwalk_grant(granted) => {
            crate::compiler_static::ice::captured_snow_land_type_landwalk_program()
        }
        _ => return None,
    };
    (spec.duration == Some(crate::EffectDuration::UntilEndOfTurn)).then(|| vec![contribution])
}

pub(super) fn lower_chosen_landwalk_effect(spec: &crate::AbilitySpec) -> Option<Program> {
    landwalk_contributions(spec).map(|_| {
        if matches!(
            spec.effects.as_slice(),
            [
                crate::EffectSpec::ScalarValueChoice(choice),
                crate::EffectSpec::GiveAbility {
                    recipient: EffectRecipient::Target,
                    ..
                },
            ] if *choice == target_land_type()
        ) {
            lower_target_snow_land_type_ability()
        } else {
            lower_source_land_type_ability()
        }
    })
}

pub(crate) fn is_snow_landwalk_grant(granted: &crate::AbilityAst) -> bool {
    let crate::AbilityAst::StaticEffects { effects, .. } = granted else {
        return false;
    };
    let [crate::EffectSpec::StaticSelectedPermanentEffects { effects, .. }] = effects.as_slice()
    else {
        return false;
    };
    effects.as_slice() == [crate::StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk]
}

pub(super) fn lower(choice: &ValueChoiceSpec) -> Option<Program> {
    if *choice == crate::compiler_chosen_creature_type::choice() {
        return Some(vizier_content_magic::chosen_creature_type::resolution());
    }
    if *choice == crate::compiler_chosen_creature_type::attached_choice() {
        return Some(vizier_content_magic::chosen_creature_type::attached_resolution());
    }
    if let Some(program) = crate::compiler_value_choice_attached::lower(choice) {
        return Some(program);
    }
    match (&choice.domain, &choice.chooser, &choice.use_value) {
        (
            ScalarChoiceKind::Color,
            EffectRecipient::AbilityController,
            ChosenValueUse::Record {
                recipient: EffectRecipient::Source,
            },
        ) => Some(record_color()),
        (
            ScalarChoiceKind::Color,
            EffectRecipient::AbilityController,
            ChosenValueUse::SetTargetColor,
        ) => Some(set_target_color()),
        (
            ScalarChoiceKind::BasicLandType,
            EffectRecipient::AbilityController,
            ChosenValueUse::Record {
                recipient: EffectRecipient::Source,
            },
        ) => Some(record_basic_land_type()),
        (
            ScalarChoiceKind::CardName,
            EffectRecipient::Target,
            ChosenValueUse::CompareTopCard { missed_damage },
        ) if *missed_damage >= 0 => Some(compare_top_card(*missed_damage)),
        (
            ScalarChoiceKind::CardName,
            EffectRecipient::AbilityController,
            ChosenValueUse::ConsultLibrary { initial_exile },
        ) => Some(consult_library(*initial_exile)),
        _ => None,
    }
}

pub(super) fn lower_source_land_type_ability() -> Program {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let options = Register::new(3, ValueType::DecisionOptionSet);
    let chosen = Register::new(4, ValueType::Int);
    let duration = Register::new(5, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, player, ability],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::LandTypeOptions,
                inputs: vec![],
                maximum: 17,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::LandType,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Capture {
                capture_tag: 1,
                value: chosen,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn lower_target_snow_land_type_ability() -> Program {
    lower_target_snow_land_type_ability_with_captures(0, 1)
}

pub(crate) fn lower_target_snow_land_type_ability_with_captures(
    target_capture: u16,
    land_type_capture: u16,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let options = Register::new(3, ValueType::DecisionOptionSet);
    let chosen = Register::new(4, ValueType::Int);
    let duration = Register::new(5, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, ability],
        captures: vec![
            CaptureSpec {
                tag: target_capture,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: land_type_capture,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::LandTypeOptions,
                inputs: vec![],
                maximum: 17,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::LandType,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::Capture {
                capture_tag: target_capture,
                value: target,
            },
            Operation::Capture {
                capture_tag: land_type_capture,
                value: chosen,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn program(
    parameters: Vec<Register>,
    capabilities: impl IntoIterator<Item = Capability>,
    mut operations: Vec<Operation>,
) -> Program {
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from_iter(capabilities),
        operations,
    }
}

fn record_color() -> Program {
    let source = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let chosen = Register::new(3, ValueType::Color);
    program(
        vec![source, player],
        [
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ChoiceRecordProposal,
        ],
        vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs: vec![],
                maximum: 5,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::RecordChosenValue,
                inputs: vec![source, chosen],
            },
        ],
    )
}

pub(crate) fn set_target_color() -> Program {
    color_choice(EffectRecipient::Target, DurationKind::Permanent).expect("target color choice")
}

/// Only an announced target needs validation. A source grant captures the
/// original object and never turns the activation into a targeted ability.
pub(crate) fn color_choice(recipient: EffectRecipient, lifetime: DurationKind) -> Option<Program> {
    let subject = crate::compiler_continuous_captures::recipient_capture(recipient)?;
    let target = Register::new(0, subject.value_type);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let options = Register::new(3, ValueType::DecisionOptionSet);
    let chosen = Register::new(4, ValueType::Color);
    let duration = Register::new(5, ValueType::Duration);
    let mut capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::CreateContinuousEffect),
    ]);
    let mut operations = Vec::new();
    if subject.kind == CaptureKind::LockedTarget {
        capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
    }
    operations.extend([
        Operation::Select {
            out: options,
            selector: SelectorKind::ColorOptions,
            inputs: vec![],
            maximum: 5,
        },
        Operation::Choose {
            out: chosen,
            player,
            options,
            kind: DecisionKind::Color,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::Capture {
            capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
            value: target,
        },
        Operation::Capture {
            capture_tag: SOURCE_CHOSEN_COLOR_CAPTURE,
            value: chosen,
        },
        Operation::ConstDuration {
            out: duration,
            value: lifetime,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let mut captures = source_chosen_color_effect_captures();
    captures[0] = subject;
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, ability],
        captures,
        required_capabilities: capabilities,
        operations,
    })
}

fn record_basic_land_type() -> Program {
    let source = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let chosen = Register::new(3, ValueType::BasicLandType);
    program(
        vec![source, player],
        [
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ChoiceRecordProposal,
        ],
        vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BasicLandTypeOptions,
                inputs: vec![],
                maximum: 5,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::BasicLandType,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::RecordChosenValue,
                inputs: vec![source, chosen],
            },
        ],
    )
}

pub(crate) fn compare_top_card(missed_damage: i64) -> Program {
    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let chosen = Register::new(2, ValueType::CardName);
    let library = Register::new(3, ValueType::Region);
    let count = Register::new(4, ValueType::Int);
    let cards = Register::new(5, ValueType::ObjectSet);
    let viewers = Register::new(6, ValueType::PlayerSet);
    let card = Register::new(7, ValueType::Object);
    let matches = Register::new(8, ValueType::Bool);
    let target = Register::new(9, ValueType::Target);
    let hand = Register::new(10, ValueType::Region);
    let graveyard = Register::new(11, ValueType::Region);
    let damage = Register::new(12, ValueType::Int);
    program(
        vec![player],
        [
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
            Capability::DamageProposal,
        ],
        vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::CardNameOptions,
                inputs: vec![],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::NameCard,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(player),
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![library, count],
                maximum: 1,
            },
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: vec![],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: vec![cards, viewers],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(player),
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(player),
            },
            Operation::ConstInt {
                out: damage,
                value: missed_damage,
            },
            Operation::ForEach {
                collection: cards,
                item: card,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: matches,
                        kind: QueryKind::ObjectHasCardName,
                        inputs: vec![card, chosen],
                    },
                    Operation::AsTarget {
                        out: target,
                        input: card,
                    },
                    Operation::If {
                        condition: matches,
                        then_operations: vec![Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs: vec![target, hand, player],
                        }],
                        else_operations: vec![
                            Operation::ProposeEvent {
                                kind: ProposalKind::ZoneMove,
                                inputs: vec![target, graveyard, player],
                            },
                            Operation::ProposeEvent {
                                kind: ProposalKind::Damage,
                                inputs: vec![player, damage],
                            },
                        ],
                    },
                ],
            },
        ],
    )
}

fn consult_library(initial_exile: u32) -> Program {
    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let chosen = Register::new(2, ValueType::CardName);
    let count = Register::new(3, ValueType::Int);
    program(
        vec![player],
        [
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::ConsultLibraryForNamedCard),
        ],
        vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::CardNameOptions,
                inputs: vec![],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::NameCard,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ConstInt {
                out: count,
                value: i64::from(initial_exile),
            },
            Operation::ApplyAction {
                kind: ActionKind::ConsultLibraryForNamedCard,
                inputs: vec![player, chosen, count],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
        ],
    )
}
