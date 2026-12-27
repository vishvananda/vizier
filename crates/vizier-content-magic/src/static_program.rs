use std::fmt;

use vizier_rules::{
    ActionKind, ContributionKind, Operation, Program, ProgramKind, RestrictionKind,
};

use crate::{
    BasicLandType, CharacteristicExpression, CounterKind, GrantedKeyword, ManaColor, PermanentType,
    Supertype,
};

#[path = "static_program_adamant.rs"]
pub(crate) mod adamant;
#[path = "static_program_amplify.rs"]
mod amplify;
#[path = "static_program_artifact_animation.rs"]
mod artifact_animation;
#[path = "static_program_bloodthirst.rs"]
mod bloodthirst;
#[path = "static_program_captured_constant.rs"]
mod captured_constant;
#[path = "static_program_characteristic.rs"]
mod characteristic;
#[path = "static_program_characteristic_change.rs"]
mod characteristic_change;
#[path = "static_program_chosen_color_protection.rs"]
mod chosen_color_protection;
#[path = "static_program_color.rs"]
mod color;
#[path = "static_program_controller.rs"]
mod controller;
#[path = "static_program_converge.rs"]
pub(crate) mod converge;
#[path = "static_program_count_scaled.rs"]
mod count_scaled;
#[path = "static_program_day_entry.rs"]
mod day_entry;
#[path = "static_program_death_history.rs"]
pub(crate) mod death_history;
#[path = "static_program_defined_value.rs"]
mod defined_value;
pub use defined_value::DefinedChoice;
#[path = "static_program_devour.rs"]
mod devour;
#[path = "static_program_entry_copy.rs"]
mod entry_copy;
#[path = "static_program_entry_count.rs"]
mod entry_count;
#[path = "static_program_entry_exile.rs"]
mod entry_exile;
#[path = "static_program_entry_prepared.rs"]
mod entry_prepared;
#[path = "static_program_entry_program.rs"]
mod entry_program;
#[path = "static_program_entry_tapped_life.rs"]
mod entry_tapped_life;
#[path = "static_program_face_up.rs"]
mod face_up;
#[path = "static_program_ferocious.rs"]
pub(crate) mod ferocious;
#[path = "static_program_grant_ability.rs"]
mod grant_ability;
#[path = "static_program_graveyard_abilities.rs"]
mod graveyard_abilities;
#[cfg(test)]
#[path = "static_program_hand_size_tests.rs"]
pub(crate) mod hand_size_tests;
#[path = "static_program_helpers.rs"]
mod helpers;
#[path = "static_program_imprint.rs"]
mod imprint;
#[path = "static_program_kicked_entry.rs"]
mod kicked_entry;
#[path = "static_program_land.rs"]
mod land;
#[path = "static_program_mana.rs"]
mod mana;
#[path = "static_program_object_protection.rs"]
pub(crate) mod object_protection;
#[path = "static_program_protection.rs"]
mod protection;
#[path = "static_program_resolution.rs"]
mod resolution;
#[path = "static_program_revolt.rs"]
pub(crate) mod revolt;
#[path = "static_program_selected.rs"]
pub(crate) mod selected;
#[path = "static_program_selected_count.rs"]
mod selected_count;
#[path = "static_program_value_scaled.rs"]
mod value_scaled;
#[cfg(test)]
pub(crate) use selected::assert_selected_type_change_contract;
#[path = "static_program_stored_integer.rs"]
mod stored_integer;
#[path = "static_program_supertype.rs"]
mod supertype;
#[path = "static_program_toxic.rs"]
mod toxic;
#[cfg(test)]
pub(crate) use toxic::tests::typed_toxic_decoder_rejects_invalid_operands_and_context;
#[path = "static_program_type_change.rs"]
mod type_change;
pub use entry_copy::{
    EntryCopyChanges, EntryCopyCondition, EntryCopyCounter, EntryCopyPool, EntryCopyZone,
};
pub use entry_program::{
    EntryAct, EntryChange, EntryCost, EntryInput, EntryObjects, EntryProgram, EntryQuestion,
    EntryTest, MAXIMUM_ENTRY_SACRIFICES, decode_entry_program, entry_sacrifice_code,
};
use helpers::{basic_land_type, granted_keyword, protection_color};
pub use stored_integer::{
    decode_entry_life_payment, decode_entry_stored_integer, decode_object_stored_integer,
};
pub use type_change::CardTypeChangeMode;

#[path = "static_program_operation.rs"]
mod operation;
pub use operation::{
    DevourQuality, EntryExiledCards, EntryProducer, EntryReader, KeptAttachments, LentAbilities,
    StaticOperation,
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryCharacteristicsChoice {
    pub options: Vec<EntryCharacteristicsOption>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryCharacteristicsOption {
    pub power: i64,
    pub toughness: i64,
    pub add_subtype: Option<String>,
    pub keywords: Vec<GrantedKeyword>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredIntegerChoice {
    pub slot: u16,
    pub minimum: i64,
    pub maximum: i64,
    pub optional: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticProgramError;

impl fmt::Display for StaticProgramError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid static contribution program")
    }
}

impl std::error::Error for StaticProgramError {}
#[must_use]
pub fn is_entry_event_program(program: &Program) -> bool {
    program.kind == ProgramKind::Replacement
        && matches!(program.parameters.as_slice(), [parameter] if parameter.value_type == vizier_rules::ValueType::Player)
        && program
            .required_capabilities
            .contains(&vizier_rules::Capability::LifeChangeProposal)
}
/// "As this enters, ..." with an operation: the replacement program of such
/// an ability is a resolution program, which the entry runs first.
#[must_use]
pub fn is_entry_operation_program(program: &Program) -> bool {
    program.kind == ProgramKind::TriggerResolution
}
fn timed_object_rule_operation(program: &Program) -> Option<StaticOperation> {
    crate::decode_timed_object_rule(program)
        .map(|(target_capture, _)| StaticOperation::TimedObjectRule { target_capture })
        .or_else(|| {
            crate::decode_timed_block_requirement(program).map(|requirement| {
                StaticOperation::TimedBlockRequirement {
                    target_capture: requirement.target_capture,
                }
            })
        })
}

/// The contribution that names the attachments a protection leaves in place.
fn decode_kept_attachments(program: &Program) -> Option<StaticOperation> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionKeepsAttachments,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || out.value_type != vizier_rules::ValueType::Int
        || inputs.as_slice() != [*out]
    {
        return None;
    }
    crate::KeptAttachments::ALL
        .into_iter()
        .find(|kept| kept.code() == *value)
        .map(StaticOperation::ProtectionKeepsAttachments)
}

/// Decodes the bounded execution plan for a verified static contribution.
///
/// # Errors
///
/// Returns an error unless the program has the canonical typed shape for a
/// supported static contribution.
pub fn decode_static_operation(program: &Program) -> Result<StaticOperation, StaticProgramError> {
    if let Some(operation) = timed_object_rule_operation(program) {
        return Ok(operation);
    }
    if let Some(operation) = decode_kept_attachments(program) {
        return Ok(operation);
    }
    if let Some((creation_capture, _)) = crate::decode_player_rule_contribution(program) {
        return Ok(StaticOperation::PlayerRule { creation_capture });
    }
    // A block prohibition without a captured attacker is a static rule.
    if let Some(operation) = crate::static_block_rule::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = artifact_animation::decode_remove_all_abilities(program)? {
        return Ok(operation);
    }
    if let Some(operations) = selected::decode_selected_permanent_effects(program)? {
        let [operation] = operations.as_slice() else {
            return Err(StaticProgramError);
        };
        return Ok(operation.clone());
    }
    if let Some(operations) = value_scaled::decode(program) {
        let [operation] = operations.as_slice() else {
            return Err(StaticProgramError);
        };
        return Ok(operation.clone());
    }
    decode_single_static_operation(program)
}

/// Decodes one or more independently composable static operations.
///
/// # Errors
///
/// Returns an error unless the program has a canonical verified static shape.
pub fn decode_static_operations(
    program: &Program,
) -> Result<Vec<StaticOperation>, StaticProgramError> {
    if let Some(operation) = timed_object_rule_operation(program) {
        return Ok(vec![operation]);
    }
    if let Some(operation) = decode_kept_attachments(program) {
        return Ok(vec![operation]);
    }
    if let Some((creation_capture, _)) = crate::decode_player_rule_contribution(program) {
        return Ok(vec![StaticOperation::PlayerRule { creation_capture }]);
    }
    // A block prohibition without a captured attacker is a static rule.
    if let Some(operation) = crate::static_block_rule::decode(program) {
        return Ok(vec![operation]);
    }
    // A contribution supplies the selector for this identity-free operand.
    // Keep the single-operation decoder's legacy/captured distinction.
    if let Some(keyword) = decode_static_global_keyword_removal(program) {
        return Ok(vec![StaticOperation::RemoveSelectedKeyword(keyword)]);
    }
    if let Some(operation) = artifact_animation::decode_remove_all_abilities(program)? {
        return Ok(vec![operation]);
    }
    if let Some(operations) = land::decode_basic_land_mana_replacements(program)? {
        return Ok(operations);
    }
    if let Some(operations) = selected::decode_selected_permanent_effects(program)? {
        return Ok(operations);
    }
    if let Some(operations) = value_scaled::decode(program) {
        return Ok(operations);
    }
    decode_single_static_operation(program).map(|operation| vec![operation])
}

/// Decodes an identity-free keyword removal. A static contribution supplies
/// its selector; legacy contributions without a selector affect all creatures.
/// This is the canonical decoder for the constant keyword operand, separate
/// from captured keyword removals.
#[must_use]
pub fn decode_static_global_keyword_removal(program: &Program) -> Option<GrantedKeyword> {
    let [
        Operation::ConstInt {
            out: keyword_register,
            value,
        },
        Operation::EmitContribution {
            kind: ContributionKind::RemoveKeyword,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || keyword_register.value_type != vizier_rules::ValueType::Int
        || inputs.as_slice() != [*keyword_register]
    {
        return None;
    }
    GrantedKeyword::from_runtime_tag(*value)
}
fn decode_single_static_operation(
    program: &Program,
) -> Result<StaticOperation, StaticProgramError> {
    if let Some(operation) = entry_copy::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = object_protection::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = crate::static_prohibition::of_recipient(program) {
        return Ok(operation);
    }
    if let Some(operation) = crate::static_prohibition::captured_block(program)? {
        return Ok(operation);
    }
    if let Some(operation) = crate::static_prohibition::captured_matching_rule(program)? {
        return Ok(operation);
    }
    // This exact contribution shape must precede entry recognizers whose
    // scalar prefix can otherwise resemble a zero-mask subtype-only addition.
    if let Some(operation) = characteristic_change::decode_captured_card_type_change(program)? {
        return Ok(operation);
    }
    if let Some(operation) = captured_constant::decode(program) {
        return Ok(operation);
    }
    if program.captures.len() == 6 && *program == crate::chosen_colors::contribution() {
        return Ok(StaticOperation::SetCapturedColors {
            target_capture: 0,
            color_captures: [1, 2, 3, 4, 5],
        });
    }
    if program.kind == ProgramKind::ContinuousContribution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && matches!(program.operations.as_slice(), [Operation::EmitRestriction {
            kind: RestrictionKind::PlayersCantCastSpells, inputs
        }, Operation::Return] if inputs.is_empty())
    {
        return Ok(StaticOperation::PlayersCantCastSpells);
    }
    if program.kind == ProgramKind::ContinuousContribution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && matches!(program.operations.as_slice(), [Operation::EmitRestriction {
            kind: RestrictionKind::OpponentsMustChooseFlagbearer, inputs
        }, Operation::Return] if inputs.is_empty())
    {
        return Ok(StaticOperation::OpponentsMustChooseFlagbearer);
    }
    if let Some(operation) = entry_count::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = day_entry::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = chosen_color_protection::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = protection::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = bloodthirst::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = adamant::decode_entry(program)? {
        return Ok(operation);
    }
    if let Some(operation) = crate::compleated::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = crate::sunburst::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = converge::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = toxic::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = kicked_entry::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = ferocious::decode_entry(program)? {
        return Ok(operation);
    }
    if let Some(operation) = revolt::decode_entry(program)? {
        return Ok(operation);
    }
    if let Some(operation) = death_history::decode_entry(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_typed_entry_operation(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_typed_chosen_basic_land_type(program)? {
        return Ok(operation);
    }
    if let Some(operation) = artifact_animation::decode_noncreature_artifact_animation(program)? {
        return Ok(operation);
    }
    if let Some(operation) =
        characteristic_change::decode_captured_base_power_toughness_to_mana_value(program)?
    {
        return Ok(operation);
    }
    if let Some(operation) = artifact_animation::decode_remove_all_abilities(program)? {
        return Ok(operation);
    }
    if let Some(operation) = characteristic::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = defined_value::decode_characteristics(program) {
        return Ok(operation);
    }
    if let Some(operation) = defined_value::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = decode_attached_half_basic_land_count(program)? {
        return Ok(operation);
    }
    if let Some(operation) = selected_count::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = count_scaled::decode(program) {
        return Ok(operation);
    }
    if let Some(operation) = grant_ability::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = imprint::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = graveyard_abilities::decode(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_source_counter_power_toughness_program(program)? {
        return Ok(operation);
    }
    if !program.parameters.is_empty() {
        return Err(StaticProgramError);
    }
    if let Some(operation) = resolution::decode_captured_target_wall_restriction(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_captured_operation(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_entry_operation(program)? {
        return Ok(operation);
    }
    if program.kind != ProgramKind::ContinuousContribution {
        return Err(StaticProgramError);
    }
    if let Some(operation) = decode_attachment_combat_operation(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_counter_backed_self_prevention(program)? {
        return Ok(operation);
    }
    if let Some(operation) = land::decode_basic_land_type(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_animate_basic_land(program)? {
        return Ok(operation);
    }
    if let Some(operation) = decode_typed_intrinsic_contribution(program)? {
        return Ok(operation);
    }
    decode_static_power_toughness(program)
}
fn decode_typed_chosen_basic_land_type(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{QueryKind, ValueType};

    let [source] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::Query {
            out: land_type,
            kind: QueryKind::ObjectChosenBasicLandType,
            inputs: query_inputs,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetBasicLandType,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    (program.kind == ProgramKind::ContinuousContribution
        && program.captures.is_empty()
        && source.value_type == ValueType::Object
        && land_type.value_type == ValueType::Int
        && query_inputs.as_slice() == [*source]
        && contribution_inputs.as_slice() == [*land_type])
    .then_some(Some(StaticOperation::SetAttachedChosenBasicLandType))
    .ok_or(StaticProgramError)
}

fn decode_typed_entry_operation(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let Some(operation) = crate::tribute::decode(program) {
        return Ok(Some(operation));
    }
    if let Some(operation) = crate::riot::decode(program) {
        return Ok(Some(operation));
    }
    if let Some(operation) = amplify::decode(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = devour::decode(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = face_up::decode(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = entry_prepared::decode(program) {
        return Ok(Some(operation));
    }
    if let Some(operation) = entry_tapped_life::decode(program) {
        return Ok(Some(operation));
    }
    if let Some(minimum) = crate::entry_tap_opponents::decode(program) {
        return Ok(Some(StaticOperation::EntersTappedUnlessOpponentsAtLeast {
            minimum,
        }));
    }
    if let Some(threshold) = crate::entry_permanent_threshold::decode(program) {
        return Ok(Some(
            StaticOperation::EntersTappedUnlessControlledPermanentThreshold(threshold),
        ));
    }
    if let Some(operation) = decode_typed_enters_tapped(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = entry_exile::decode(program) {
        return Ok(Some(operation));
    }
    if let Some(operation) = decode_typed_entry_counters(program)? {
        return Ok(Some(operation));
    }
    // Some entry replacements need the incoming object as a typed query
    // operand.  They are not continuous contributions with an ordinary source
    // parameter, so keep this decoder out of that dispatch path.
    if program.kind == ProgramKind::Replacement {
        decode_entry_operation(program)
    } else {
        Ok(None)
    }
}

fn decode_typed_enters_tapped(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::ValueType;

    let [incoming] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::ConstBool {
            out: tapped_register,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    (program.kind == ProgramKind::Replacement
        && program.captures.is_empty()
        && incoming.value_type == ValueType::Target
        && tapped_register.value_type == ValueType::Bool
        && inputs.as_slice() == [*incoming, *tapped_register])
    .then_some(Some(StaticOperation::EntersTapped))
    .ok_or(StaticProgramError)
}

fn decode_typed_entry_counters(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::ValueType;

    if let [incoming] = program.parameters.as_slice()
        && let [
            Operation::ConstInt {
                out: counter_register,
                value: counter,
            },
            Operation::ConstInt {
                out: count_register,
                value: count,
            },
            Operation::ApplyAction {
                kind: ActionKind::PutEntryCounters,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
    {
        let count = u32::try_from(*count).ok();
        return (program.kind == ProgramKind::Replacement
            && program.captures.is_empty()
            && incoming.value_type == ValueType::Target
            && counter_register.value_type == ValueType::Int
            && count_register.value_type == ValueType::Int
            && inputs.as_slice() == [*incoming, *counter_register, *count_register])
        .then(|| {
            Some(StaticOperation::EntersWithCounters {
                counter: CounterKind::from_runtime_tag(*counter)?,
                count: count?,
            })
        })
        .flatten()
        .map(Some)
        .ok_or(StaticProgramError);
    }

    let [incoming, chosen_x] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::ConstInt {
            out: counter_register,
            value: counter,
        },
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    (program.kind == ProgramKind::Replacement
        && program.captures.is_empty()
        && incoming.value_type == ValueType::Target
        && chosen_x.value_type == ValueType::Int
        && counter_register.value_type == ValueType::Int
        && inputs.as_slice() == [*incoming, *counter_register, *chosen_x])
    .then(|| CounterKind::from_runtime_tag(*counter))
    .flatten()
    .map(|counter| Some(StaticOperation::EntersWithVariableCounters { counter }))
    .ok_or(StaticProgramError)
}

fn decode_typed_intrinsic_contribution(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let [
        Operation::EmitContribution {
            kind: ContributionKind::SetController,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        return inputs
            .is_empty()
            .then_some(Some(StaticOperation::SetControllerToSourceController))
            .ok_or(StaticProgramError);
    }
    if let [
        Operation::EmitContribution {
            kind: ContributionKind::SetControllerToMonarch,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        return inputs
            .is_empty()
            .then_some(Some(StaticOperation::SetControllerToMonarch))
            .ok_or(StaticProgramError);
    }
    if let [
        Operation::ConstInt {
            out: color_register,
            value: color,
        },
        Operation::ConstBool {
            out: exemption_register,
            value: source_attachment_exempt,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromColor,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        if color_register.value_type != vizier_rules::ValueType::Int
            || exemption_register.value_type != vizier_rules::ValueType::Bool
            || inputs.as_slice() != [*color_register, *exemption_register]
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::ProtectionFromColor {
            color: protection_color(*color)?,
            source_attachment_exempt: *source_attachment_exempt,
        }));
    }
    if let [
        Operation::ConstBool {
            out: among_register,
            value: among_controlled,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromSharedColors,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        if among_register.value_type != vizier_rules::ValueType::Bool
            || inputs.as_slice() != [*among_register]
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::ProtectionFromSharedColors {
            among_controlled: *among_controlled,
        }));
    }
    if let [
        Operation::ConstBool {
            out: exemption_register,
            value: source_attachment_exempt,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromMulticolored,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        if exemption_register.value_type != vizier_rules::ValueType::Bool
            || inputs.as_slice() != [*exemption_register]
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::ProtectionFromMulticolored {
            source_attachment_exempt: *source_attachment_exempt,
        }));
    }
    Ok(None)
}

fn decode_static_power_toughness(program: &Program) -> Result<StaticOperation, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: power_register,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_register,
            value: toughness,
        },
        tail @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || power_register.value_type != vizier_rules::ValueType::Int
        || toughness_register.value_type != vizier_rules::ValueType::Int
    {
        return Err(StaticProgramError);
    }
    let keyword = match tail {
        [
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*power_register, *toughness_register] => None,
        [
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: power_toughness_inputs,
            },
            Operation::ConstInt {
                out: keyword_register,
                value,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs: keyword_inputs,
            },
            Operation::Return,
        ] if power_toughness_inputs.as_slice() == [*power_register, *toughness_register]
            && keyword_register.value_type == vizier_rules::ValueType::Int
            && keyword_inputs.as_slice() == [*keyword_register] =>
        {
            Some(granted_keyword(*value)?)
        }
        _ => return Err(StaticProgramError),
    };
    Ok(StaticOperation::ModifyPowerToughness {
        power: *power,
        toughness: *toughness,
        keyword,
    })
}

/// Decodes a static power/toughness modifier whose multiplier is the source's
/// live counter count.
///
/// # Errors
///
/// Returns an error when the program has the source-counter shape but uses
/// invalid register types, operands, or counter tags.
fn decode_source_counter_power_toughness_program(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: counter_register,
            value: counter,
        },
        Operation::ConstInt {
            out: power_register,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_register,
            value: toughness,
        },
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || counter_register.value_type != vizier_rules::ValueType::Int
        || power_register.value_type != vizier_rules::ValueType::Int
        || toughness_register.value_type != vizier_rules::ValueType::Int
        || inputs.as_slice() != [*counter_register, *power_register, *toughness_register]
    {
        return Err(StaticProgramError);
    }
    // Three constants also state an animation, whose first one is a power and
    // names no counter. Only the counter kinds below read it as one.
    if !matches!(
        kind,
        ContributionKind::ModifyPowerToughnessBySourceCounters
            | ContributionKind::ModifyPowerToughnessByOwnCounters
            | ContributionKind::ModifyPowerToughnessByOpponentCounters
    ) {
        return Ok(None);
    }
    let counter = CounterKind::from_runtime_tag(*counter).ok_or(StaticProgramError)?;
    Ok(Some(match kind {
        ContributionKind::ModifyPowerToughnessBySourceCounters => {
            StaticOperation::ModifyPowerToughnessBySourceCounters {
                counter,
                power: *power,
                toughness: *toughness,
            }
        }
        ContributionKind::ModifyPowerToughnessByOwnCounters => {
            StaticOperation::ModifyPowerToughnessByOwnCounters {
                counter,
                power: *power,
                toughness: *toughness,
            }
        }
        ContributionKind::ModifyPowerToughnessByOpponentCounters => {
            StaticOperation::ModifyPowerToughnessByOpponentCounters {
                counter,
                power: *power,
                toughness: *toughness,
            }
        }
        _ => return Ok(None),
    }))
}

fn decode_captured_operation(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let Some(operation) = crate::chosen_creature_type::decode(program) {
        return Ok(Some(operation));
    }
    if program.captures.is_empty() {
        return Ok(None);
    }
    if let Some(operation) = grant_ability::decode(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = decode_captured_power_toughness(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = color::decode_captured_color(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = mana::decode_mana_production_replacement(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = land::decode_captured_land_type_landwalk(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = land::decode_captured_snow_land_type_landwalk(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = controller::decode_captured_controller(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = decode_captured_target_value(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = decode_captured_source_attachment_keyword_removal(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = decode_captured_constant_power_toughness(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = decode_captured_constant_keyword(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = supertype::decode_captured_constant(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = characteristic_change::decode_captured_card_type_change(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = resolution::decode_captured_target_restriction(program)? {
        return Ok(Some(operation));
    }
    if let Some(operation) = color::decode_captured_source_chosen_color(program)? {
        return Ok(Some(operation));
    }
    Err(StaticProgramError)
}

fn decode_captured_constant_power_toughness(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::ValueType;

    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::ConstInt {
            out: power_register,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_register,
            value: toughness,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ModifyPowerToughness,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !valid_object_capture(*target_capture)
        || power_register.value_type != ValueType::Int
        || toughness_register.value_type != ValueType::Int
        || inputs.as_slice() != [*power_register, *toughness_register]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::ModifyConstantPowerToughness {
        target_capture: target_capture.tag,
        power: *power,
        toughness: *toughness,
    }))
}

fn decode_captured_constant_keyword(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::ValueType;

    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::ConstInt {
            out: keyword_register,
            value: keyword,
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !valid_object_capture(*target_capture)
        || keyword_register.value_type != ValueType::Int
        || inputs.as_slice() != [*keyword_register]
    {
        return Err(StaticProgramError);
    }
    let keyword = GrantedKeyword::from_runtime_tag(*keyword).ok_or(StaticProgramError)?;
    Ok(Some(StaticOperation::GrantKeyword {
        target_capture: target_capture.tag,
        keyword,
    }))
}

fn decode_captured_source_attachment_keyword_removal(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{CaptureKind, ValueType};

    let [keyword_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if keyword_capture.kind != CaptureKind::ChosenValue
        || keyword_capture.value_type != ValueType::Int
    {
        return Ok(None);
    }
    let [
        Operation::LoadCapture {
            out: keyword,
            capture_tag,
        },
        Operation::EmitContribution {
            kind: ContributionKind::RemoveKeyword,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || keyword.value_type != ValueType::Int
        || *capture_tag != keyword_capture.tag
        || inputs.as_slice() != [*keyword]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(
        StaticOperation::RemoveCapturedKeywordFromSourceAttachment {
            keyword_capture: keyword_capture.tag,
        },
    ))
}

fn decode_captured_power_toughness(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{CaptureKind, ValueType};

    let [target_capture, power_capture, toughness_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !valid_object_capture(*target_capture)
        || power_capture.kind != CaptureKind::ChosenValue
        || power_capture.value_type != ValueType::Int
        || toughness_capture.kind != CaptureKind::ChosenValue
        || toughness_capture.value_type != ValueType::Int
    {
        return Err(StaticProgramError);
    }
    let [
        Operation::LoadCapture {
            out: power,
            capture_tag: loaded_power,
        },
        Operation::LoadCapture {
            out: toughness,
            capture_tag: loaded_toughness,
        },
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if power.value_type != ValueType::Int
        || toughness.value_type != ValueType::Int
        || *loaded_power != power_capture.tag
        || *loaded_toughness != toughness_capture.tag
        || inputs.as_slice() != [*power, *toughness]
    {
        return Err(StaticProgramError);
    }
    let operation = match kind {
        ContributionKind::ModifyPowerToughness => StaticOperation::ModifyCapturedPowerToughness {
            target_capture: target_capture.tag,
            power_capture: power_capture.tag,
            toughness_capture: toughness_capture.tag,
        },
        ContributionKind::SetBasePowerToughness => StaticOperation::SetCapturedBasePowerToughness {
            target_capture: target_capture.tag,
            power_capture: power_capture.tag,
            toughness_capture: Some(toughness_capture.tag),
        },
        _ => return Err(StaticProgramError),
    };
    Ok(Some(operation))
}

pub(crate) fn valid_object_capture(capture: vizier_rules::CaptureSpec) -> bool {
    matches!(
        (capture.kind, capture.value_type),
        (
            vizier_rules::CaptureKind::LockedTarget,
            vizier_rules::ValueType::Target
        ) | (
            vizier_rules::CaptureKind::SourceAtCreation,
            vizier_rules::ValueType::Object
        )
    )
}

fn decode_captured_target_value(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{CaptureKind, ValueType};

    let [target_capture, value_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution || !valid_object_capture(*target_capture)
    {
        return Err(StaticProgramError);
    }
    if value_capture.kind != CaptureKind::ChosenValue || value_capture.value_type != ValueType::Int
    {
        return Ok(None);
    }
    let [
        Operation::LoadCapture {
            out: value,
            capture_tag: loaded_value,
        },
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if value.value_type != ValueType::Int
        || *loaded_value != value_capture.tag
        || inputs.as_slice() != [*value]
    {
        return Err(StaticProgramError);
    }
    match kind {
        ContributionKind::GrantKeyword => Ok(Some(StaticOperation::GrantCapturedKeyword {
            target_capture: target_capture.tag,
            keyword_capture: value_capture.tag,
        })),
        ContributionKind::GrantSupertype => Ok(Some(StaticOperation::GrantCapturedSupertype {
            target_capture: target_capture.tag,
            supertype_capture: value_capture.tag,
        })),
        ContributionKind::RemoveSupertype => Ok(Some(StaticOperation::RemoveCapturedSupertype {
            target_capture: target_capture.tag,
            supertype_capture: value_capture.tag,
        })),
        // Both land-type contributions apply the same characteristic change.
        // Only their deadline differs, and the decoded operation carries it.
        ContributionKind::SetBasicLandType
        | ContributionKind::SetBasicLandTypeUntilControllerUntap => {
            Ok(Some(StaticOperation::SetCapturedBasicLandType {
                target_capture: target_capture.tag,
                land_type_capture: value_capture.tag,
                until_controller_untap: *kind
                    == ContributionKind::SetBasicLandTypeUntilControllerUntap,
            }))
        }
        ContributionKind::RemoveKeyword => {
            Ok(Some(StaticOperation::RemoveCapturedKeywordFromTarget {
                target_capture: target_capture.tag,
                keyword_capture: value_capture.tag,
            }))
        }
        ContributionKind::SetBasePower => {
            Ok(Some(StaticOperation::SetCapturedBasePowerToughness {
                target_capture: target_capture.tag,
                power_capture: value_capture.tag,
                toughness_capture: None,
            }))
        }
        ContributionKind::SetBaseToughness => Ok(Some(StaticOperation::SetCapturedBaseToughness {
            target_capture: target_capture.tag,
            toughness_capture: value_capture.tag,
        })),
        _ => Err(StaticProgramError),
    }
}

fn decode_counter_backed_self_prevention(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::CounterBackedSelfPrevention,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let counter = (out.value_type == vizier_rules::ValueType::Int && inputs.as_slice() == [*out])
        .then(|| CounterKind::from_runtime_tag(*value))
        .flatten()
        .ok_or(StaticProgramError)?;
    Ok(Some(StaticOperation::CounterBackedSelfPrevention {
        counter,
    }))
}

fn decode_entry_operation(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if decode_entry_characteristics(program)?.is_some() {
        return Ok(Some(StaticOperation::EntersChooseCharacteristics));
    }
    if let Some(steps) = decode_entry_program(program)? {
        return Ok(Some(StaticOperation::EntersByProgram(steps)));
    }
    if let Some(operation) = stored_integer::decode_entry_life_payment_operation(program)? {
        return Ok(Some(operation));
    }
    if let Some(choice) = crate::entry_counter_choice::decode(program)? {
        return Ok(Some(StaticOperation::EntersChooseCounters(choice)));
    }
    if let Some(choice) = decode_entry_stored_integer(program)? {
        return Ok(Some(StaticOperation::EntersChooseStoredInteger {
            slot: choice.slot,
            minimum: choice.minimum,
            maximum: choice.maximum,
        }));
    }
    decode_entry_values(program)
}

fn decode_entry_values(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if !matches!(
        program.operations.first(),
        Some(Operation::ConstEntryValueDomain { .. } | Operation::ConstVoteDomain { .. })
    ) {
        return Ok(None);
    }
    let Some((Operation::Return, declarations)) = program.operations.split_last() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::Replacement
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !(2..=32).contains(&declarations.len())
        || declarations.len() % 2 != 0
    {
        return Err(StaticProgramError);
    }
    let choices = declarations
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .map(|(index, declaration)| {
            let [
                Operation::ConstEntryValueDomain { out, value },
                Operation::ApplyAction {
                    kind: ActionKind::ChooseEntryValue,
                    inputs,
                    continuation_slot: Some(slot),
                    item_bound: 1,
                },
            ] = declaration
            else {
                return Err(StaticProgramError);
            };
            if out.value_type != vizier_rules::ValueType::EntryValueDomain
                || usize::from(out.index) != index
                || inputs.as_slice() != [*out]
                || usize::from(*slot) != index
            {
                return Err(StaticProgramError);
            }
            Ok(*value)
        })
        .collect::<Result<_, _>>()?;
    Ok(Some(StaticOperation::EntersChooseValues { choices }))
}

/// Decodes the reusable characteristic profiles selected as a permanent enters.
///
/// # Errors
///
/// Returns an error when a program uses either entry-characteristics action
/// without the canonical bounded option-table shape.
pub fn decode_entry_characteristics(
    program: &Program,
) -> Result<Option<EntryCharacteristicsChoice>, StaticProgramError> {
    let uses_entry_characteristics = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DefineEntryCharacteristicsOption
                    | ActionKind::ChooseEntryCharacteristics,
                ..
            }
        )
    });
    if !uses_entry_characteristics {
        return Ok(None);
    }
    if program.kind != ProgramKind::Replacement || !program.parameters.is_empty() {
        return Err(StaticProgramError);
    }
    let Some((option_operations, tail)) = program.operations.split_last_chunk::<2>() else {
        return Err(StaticProgramError);
    };
    let (option_chunks, remainder) = option_operations.as_chunks::<6>();
    if !matches!(
        tail,
        [
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryCharacteristics,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ] if inputs.is_empty()
    ) || option_chunks.is_empty()
        || !remainder.is_empty()
    {
        return Err(StaticProgramError);
    }
    let mut options = Vec::with_capacity(option_chunks.len());
    for chunk in option_chunks {
        let [
            Operation::ConstInt {
                out: power_register,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: toughness,
            },
            Operation::ConstBool {
                out: subtype_present_register,
                value: subtype_present,
            },
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype,
            },
            Operation::ConstInt {
                out: keywords_register,
                value: keyword_mask,
            },
            Operation::ApplyAction {
                kind: ActionKind::DefineEntryCharacteristicsOption,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = chunk
        else {
            return Err(StaticProgramError);
        };
        if inputs.as_slice()
            != [
                *power_register,
                *toughness_register,
                *subtype_present_register,
                *subtype_register,
                *keywords_register,
            ]
            || (*subtype_present && subtype.trim().is_empty())
        {
            return Err(StaticProgramError);
        }
        let mut keywords = Vec::new();
        let mut remaining = *keyword_mask;
        if remaining < 0 {
            return Err(StaticProgramError);
        }
        for tag in 1..=62 {
            let bit = 1_i64 << (tag - 1);
            if remaining & bit == 0 {
                continue;
            }
            keywords.push(GrantedKeyword::from_runtime_tag(tag).ok_or(StaticProgramError)?);
            remaining &= !bit;
        }
        if remaining != 0 {
            return Err(StaticProgramError);
        }
        options.push(EntryCharacteristicsOption {
            power: *power,
            toughness: *toughness,
            add_subtype: (*subtype_present).then(|| subtype.clone()),
            keywords,
        });
    }
    (2..=16)
        .contains(&options.len())
        .then_some(Some(EntryCharacteristicsChoice { options }))
        .ok_or(StaticProgramError)
}

fn decode_attached_half_basic_land_count(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{IntegerDivisionRounding, QueryKind, ValueType};

    let [source] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::Query {
            out: controller,
            kind: QueryKind::Controller,
            inputs: controller_inputs,
        },
        Operation::ConstInt {
            out: land_type_register,
            value: land_type,
        },
        Operation::Query {
            out: land_count,
            kind: QueryKind::ControlledBasicLandCount,
            inputs: land_count_inputs,
        },
        Operation::ConstInt {
            out: divisor,
            value: 2,
        },
        Operation::CheckedDivide {
            out: power,
            dividend: power_dividend,
            divisor: power_divisor,
            rounding: IntegerDivisionRounding::Floor,
        },
        Operation::CheckedDivide {
            out: toughness,
            dividend: toughness_dividend,
            divisor: toughness_divisor,
            rounding: IntegerDivisionRounding::Ceiling,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ModifyPowerToughness,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let land_type = basic_land_type(*land_type)?;
    (program.kind == ProgramKind::ContinuousContribution
        && program.captures.is_empty()
        && source.value_type == ValueType::Object
        && controller.value_type == ValueType::Player
        && land_type_register.value_type == ValueType::Int
        && land_count.value_type == ValueType::Int
        && divisor.value_type == ValueType::Int
        && power.value_type == ValueType::Int
        && toughness.value_type == ValueType::Int
        && controller_inputs.as_slice() == [*source]
        && land_count_inputs.as_slice() == [*controller, *land_type_register]
        && *power_dividend == *land_count
        && *power_divisor == *divisor
        && *toughness_dividend == *land_count
        && *toughness_divisor == *divisor
        && contribution_inputs.as_slice() == [*power, *toughness])
    .then_some(Some(
        StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(land_type),
    ))
    .ok_or(StaticProgramError)
}

include!("static_program_animation_tail.rs");

#[cfg(test)]
pub(crate) use selected::assert_characteristic_decoding;
