use super::super::decode::ProgramDecoder;
use crate::{
    AbilityDefinition, DefinitionCatalog, GrantedKeyword, RulesTextErrorKind, StaticOperation,
    decode_static_operations,
};

pub(super) fn decode_removed_keywords(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    operations: &[StaticOperation],
) -> Result<Vec<GrantedKeyword>, RulesTextErrorKind> {
    let mut keywords = operations
        .iter()
        .filter_map(|operation| match operation {
            StaticOperation::RemoveSelectedKeyword(keyword) => Some(*keyword),
            _ => None,
        })
        .collect::<Vec<_>>();
    let removals = operations
        .iter()
        .filter_map(|operation| match operation {
            StaticOperation::RemoveCapturedKeywordFromTarget {
                target_capture,
                keyword_capture,
            } => Some((*target_capture, *keyword_capture)),
            _ => None,
        })
        .collect::<Vec<_>>();
    keywords.reserve(removals.len());
    for (target_capture, keyword_capture) in removals {
        let mut keyword = None;
        for program_id in &ability.programs.continuous {
            let program =
                catalog
                    .program(*program_id)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "registered attached keyword loss program",
                    ))?;
            let decoded = decode_static_operations(program).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("typed attached keyword loss program")
            })?;
            if decoded.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::RemoveCapturedKeywordFromTarget {
                        target_capture: candidate_target,
                        keyword_capture: candidate_keyword,
                    } if *candidate_target == target_capture
                        && *candidate_keyword == keyword_capture
                )
            }) {
                keyword = Some(ProgramDecoder::new(program)?.captured_keyword(keyword_capture)?);
                break;
            }
        }
        keywords.push(keyword.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "captured attached keyword loss",
        ))?);
    }
    Ok(keywords)
}
