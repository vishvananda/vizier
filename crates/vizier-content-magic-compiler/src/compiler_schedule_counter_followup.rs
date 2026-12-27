use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, Ruleset, ValueType,
};

use super::{
    AbilityKind, AbilityLink, AbilityLinkRole, AbilitySpec, AbilityZone, CompiledAbility,
    EffectSpec, LINKED_SYNTAX, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerStep,
    TriggerSubject,
};
use crate::TriggerEffect;

pub(super) fn ability(
    face: usize,
    ability: usize,
    source: String,
    role: AbilityLinkRole,
    ruleset: &Ruleset,
) -> Result<CompiledAbility, String> {
    let program = program();
    let spec = spec();
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    Ok(CompiledAbility {
        face_index: u32::try_from(face).expect("source face index fits u32"),
        ordinal: super::followup_ordinal(
            u32::try_from(ability).expect("source ability index fits u32"),
        ),
        intrinsic: false,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        x_not_zero: false,
        chosen_cost_objects: None,
        context_syntax: Vec::new(),
        syntax_form: LINKED_SYNTAX.to_owned(),
        mechanic_id: "counter.destroyed_this_way_next_end_step".to_owned(),
        link: Some(AbilityLink {
            group: u32::try_from(ability).expect("source ability index fits u32"),
            role,
        }),
        ast: crate::ability_spec::trigger_ast(
            trigger_spec(),
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PutCounterOnSubject {
                    counter: crate::CounterKind::PlusOnePlusOne,
                    amount: 1,
                },
            }],
        ),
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
        resolves_with_illegal_targets: false,
        uses_attached_object: false,
        resolution_number_choice: None,
        resolution_subgame: None,
        static_selector: None,
        static_condition: None,
        named_conjure: Vec::new(),
        rampage: false,
    })
}

fn spec() -> AbilitySpec {
    AbilitySpec {
        kind: AbilityKind::Triggered,
        active_zones: vec![AbilityZone::Battlefield],
        activation: None,
        additional_costs: Vec::new(),
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_mana_life_gain_bound: None,
        variable_maximum: None,
        variable_definition: None,
        targets: Vec::new(),
        mode_choice: None,
        trigger: Some(trigger_spec()),
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
        resolution_mana_spend_restrictions: Vec::new(),
        effects: vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::PutCounterOnSubject {
                counter: crate::CounterKind::PlusOnePlusOne,
                amount: 1,
            },
        }],
        duration: None,
    }
}

fn trigger_spec() -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::StepOrPhase,
        step: Some(TriggerStep::End),
        source_tap_condition: crate::SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

pub(crate) fn program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}
