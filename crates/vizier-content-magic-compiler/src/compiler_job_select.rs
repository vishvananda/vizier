//! CR 702.182: the Equipment keyword has one fixed Hero body and entry trigger.
use crate::{AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn job_select() -> (AbilityAst, &'static str, &'static str) {
    let token = crate::compiler_token::creature_token("Hero Token", Vec::new(), &["Hero"], 1, 1);
    (
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(AbilityZone::Battlefield),
            EffectSpec::JobSelect(token),
        ),
        "keyword.job_select",
        "keyword.job_select",
    )
}

pub(crate) fn remove_lowered_keyword(
    card: &mut crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
) {
    if abilities.iter().any(|ability| {
        ability
            .spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::JobSelect(_)))
    }) {
        card.keywords
            .retain(|keyword| !keyword.eq_ignore_ascii_case("Job select"));
    }
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::JobSelect(_)] = spec.effects.as_slice() else {
        return None;
    };
    (spec.kind == AbilityKind::Triggered).then_some(())?;
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![definition, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::JobSelect),
        ]
        .into_iter()
        .collect(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::JobSelect,
                inputs: vec![definition, controller],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
