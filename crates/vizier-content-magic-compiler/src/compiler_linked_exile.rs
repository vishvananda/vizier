use crate::{AbilityKind, EffectRecipient, EffectSpec, LinkedExileProcedureKind};
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
        recipient,
        kind: procedure,
    }) = effect
    else {
        return None;
    };
    if *procedure == LinkedExileProcedureKind::SacrificeSourceAndReturn {
        return None;
    }
    if *procedure == LinkedExileProcedureKind::ExileLinkedTarget {
        return (kind == AbilityKind::Triggered)
            .then(vizier_content_magic::linked_target_exile_program::entry);
    }
    program(*recipient, *procedure, kind)
}

pub(crate) fn program(
    recipient: EffectRecipient,
    procedure: LinkedExileProcedureKind,
    kind: AbilityKind,
) -> Option<Program> {
    let mut required_capabilities = BTreeSet::from([
        Capability::ZoneMoveProposal,
        Capability::CoreAction(ActionKind::ManageLinkedExile),
    ]);
    let mut operations = Vec::new();
    match recipient {
        EffectRecipient::Target => {
            required_capabilities.insert(Capability::TargetValidation);
            operations.push(Operation::ValidateTarget {
                target: Register::new(0, ValueType::Target),
                target_spec: 1,
            });
        }
        EffectRecipient::AttachedObject => {}
        EffectRecipient::TriggerEventObject
        | EffectRecipient::Source
        | EffectRecipient::OtherCreatures
        | EffectRecipient::AdditionalCostObject
        | EffectRecipient::AbilityController
        | EffectRecipient::GrantingSourceController
        | EffectRecipient::AllPlayers
        | EffectRecipient::OpponentsOfAbilityController
        | EffectRecipient::NotAbilityController
        | EffectRecipient::SubjectController
        | EffectRecipient::TriggerEventPlayer
        | EffectRecipient::ActivePlayer
        | EffectRecipient::TargetController
        | EffectRecipient::ChosenPlayer { .. }
        | EffectRecipient::ResolutionObject { .. }
        | EffectRecipient::TargetCannotBePreventedOrRedirectedIfCreature
        | EffectRecipient::AnnouncedTargets => return None,
    }
    let mode_value = i64::from(procedure.tag());
    let target = Register::new(0, ValueType::Target);
    let mode = Register::new(1, ValueType::Int);
    operations.extend([
        Operation::ConstInt {
            out: mode,
            value: mode_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ManageLinkedExile,
            inputs: vec![target, mode],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn source_optional_sacrifice_and_return_program() -> Program {
    let source = Register::new(0, ValueType::Target);
    let mode = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ManageLinkedExile),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(LinkedExileProcedureKind::SacrificeSourceAndReturn.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs: vec![source, mode],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn delayed_plan(
    spec: &crate::AbilitySpec,
) -> Option<crate::compiler_schedule::ScheduledPlan> {
    let [
        effect @ EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
            recipient: EffectRecipient::AttachedObject,
            kind: LinkedExileProcedureKind::ReturnAtNextEndStep,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(crate::compiler_schedule::ScheduledPlan::new(
        lower_effect(effect, spec.kind)?,
        crate::compiler_schedule::DelayedTiming::Boundary(vizier_rules::ScheduleBoundaryKind::any(
            vizier_rules::ScheduleStep::End,
        )),
        crate::compiler_schedule::ScheduledAction::Effect(EffectSpec::Primitive(
            crate::EffectPrimitive::ManageLinkedExile {
                recipient: EffectRecipient::Source,
                kind: LinkedExileProcedureKind::ReturnDelayedGroup,
            },
        )),
    ))
}

pub(crate) fn delayed_payload(effect: &EffectSpec) -> Option<Program> {
    if *effect
        != EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
            recipient: EffectRecipient::Source,
            kind: LinkedExileProcedureKind::ReturnDelayedGroup,
        })
    {
        return None;
    }
    Some(return_group_program())
}

/// The scheduled child acts on the group retained by its producer.
pub(crate) fn return_group_program() -> Program {
    let target = Register::new(1, ValueType::Target);
    let mode = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ManageLinkedExile),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: mode,
                value: i64::from(LinkedExileProcedureKind::ReturnDelayedGroup.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs: vec![target, mode],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_exile_group_compiles_without_card_identity() {
        crate::compiler_triggers::assert_linked_target_exile_support();
        crate::compiler_champion::assert_support();
        crate::compiler_imprint_tests::linked_imprint_compiles_and_renders_without_card_identity();
        crate::compiler_imprint_tests::linked_and_global_activation_sources_have_distinct_hashes();
        assert_linked_exile_returns_only_after_the_source_is_sacrificed();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Generic Coffin","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent."}"#;
        let base = crate::default_ruleset().expect("base ruleset");
        let card = crate::compile_oracle_fixture(source, &base).expect("linked exile card");
        let ruleset =
            crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
        assert_eq!(catalog.abilities.len(), 2);
        let program = catalog
            .abilities
            .iter()
            .find_map(|ability| ability.programs.resolution)
            .and_then(|program| catalog.program(program))
            .expect("linked exile resolution");
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                ..
            }
        )));
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("linked exile rendering");
        assert_eq!(
            rendered,
            "You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent."
        );
        crate::compiler_linked_exile_mana::tests::linked_exile_mana_effects_use_shared_rule_action(
        );
    }

    fn assert_linked_exile_returns_only_after_the_source_is_sacrificed() {
        let source = r#"{"oracle_id":"8f7f4061-8998-40e9-b980-c63f27e7a5cd","name":"Safe Haven","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{2}, {T}: Exile target creature you control.\nAt the beginning of your upkeep, you may sacrifice this land. If you do, return each card exiled with this land to the battlefield under its owner's control."}"#;
        let base = crate::default_ruleset().expect("base ruleset");
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let input = serde_json::from_str(source).unwrap();
        let (path, result) = compiler.compile_with_path(&input, &base);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let card = result.expect("Safe Haven card");
        assert_eq!(
            card.abilities[0].program,
            program(
                EffectRecipient::Target,
                LinkedExileProcedureKind::RetainTarget,
                AbilityKind::Activated,
            )
            .unwrap()
        );
        assert_eq!(
            card.abilities[1].program,
            source_optional_sacrifice_and_return_program()
        );
        assert!(card.abilities[1].trigger_optional);
        assert!(card.abilities.iter().all(|ability| ability.link.is_none()));
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&card))
            .expect("Safe Haven ruleset");
        let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
        assert_eq!(catalog.abilities.len(), 2);
        assert!(
            catalog.abilities[1]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution)
        );
        assert!(catalog.abilities[1].resolution_sacrifice.is_none());
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.errors.is_empty(),
            "render errors: {:?}",
            report.errors
        );
        let rendered = report.plain_text(&catalog).expect("Safe Haven rendering");
        assert_eq!(
            rendered,
            "{2}, {T}: Exile target creature you control.\nAt the beginning of your upkeep, you may sacrifice this land. If you do, return each card exiled with this land to the battlefield under its owner's control."
        );
    }
}
