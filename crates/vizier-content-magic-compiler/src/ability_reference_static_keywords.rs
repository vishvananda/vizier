//! Keywords named by node-lowered selected static contributions.
use vizier_content_magic::{GrantedKeyword, StaticOperation, decode_static_operations};

/// The registry must contain the keyword even when no card naturally has it.
pub(super) fn referenced(
    ability: &crate::CompiledAbility,
) -> impl Iterator<Item = GrantedKeyword> + '_ {
    std::iter::once(&ability.program)
        .chain(&ability.continuous_programs)
        .chain(
            ability
                .modes
                .iter()
                .flat_map(|mode| std::iter::once(&mode.program).chain(&mode.continuous_programs)),
        )
        .filter(|program| program.kind == vizier_rules::ProgramKind::ContinuousContribution)
        .flat_map(|program| decode_static_operations(program).unwrap_or_default())
        .filter_map(|operation| match operation {
            StaticOperation::GrantSelectedKeyword(keyword)
            | StaticOperation::RemoveSelectedKeyword(keyword)
            | StaticOperation::ModifyPowerToughness {
                keyword: Some(keyword),
                ..
            } => Some(keyword),
            _ => None,
        })
}
