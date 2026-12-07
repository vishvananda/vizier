//! Project keyword positions from already admitted Oracle declarations and programs.

use crate::{CompiledAbility, CompiledCard, FrameSource, FrameSyntaxSubject};
use oracle_ir_grammar::model::ir;

pub(super) fn bind_positions(
    abilities: &[ir::Ability],
    programs: &[CompiledAbility],
    clauses: &[(usize, &str)],
) -> Vec<(String, u32)> {
    let labels = abilities
        .iter()
        .filter_map(presentation_label)
        .collect::<Vec<_>>();
    let amass = programs
        .iter()
        .any(|ability| super::keywords::program_matches_keyword("Amass", ability));
    if labels.is_empty() && !amass {
        return Vec::new();
    }
    clauses
        .iter()
        .enumerate()
        .filter_map(|(ordinal, (_, clause))| {
            let label = if amass
                && clause
                    .split_once(' ')
                    .is_some_and(|(head, _)| head.eq_ignore_ascii_case("Amass"))
            {
                "Amass"
            } else {
                let (head, _) = clause.split_once('—')?;
                *labels
                    .iter()
                    .find(|label| head.trim().eq_ignore_ascii_case(label))?
            };
            Some((label.to_owned(), u32::try_from(ordinal).ok()?))
        })
        .collect()
}

pub(super) fn presentation_label(mut ability: &ir::Ability) -> Option<&str> {
    loop {
        match ability {
            ir::Ability::WithPresentation {
                label: Some(label), ..
            } => return Some(label),
            ir::Ability::WithPresentation { ability: inner, .. }
            | ir::Ability::Scoped { ability: inner, .. } => ability = inner,
            _ => return None,
        }
    }
}

fn frames<'a>(
    compiled: &'a CompiledCard,
    face: usize,
    keyword: &'a str,
) -> impl Iterator<Item = &'a FrameSource> {
    compiled
        .frame_syntax
        .iter()
        .map(vizier_content_text::syntax::Registered::value)
        .filter(move |source| {
            source.face_index == face
                && matches!(
                    &source.subject,
                    FrameSyntaxSubject::Keyword(name) | FrameSyntaxSubject::KeywordMetadata(name)
                        if name.eq_ignore_ascii_case(keyword)
                )
        })
}

fn programs<'a>(
    compiled: &'a CompiledCard,
    face: usize,
    keyword: &'a str,
) -> impl Iterator<Item = &'a CompiledAbility> {
    compiled.abilities.iter().filter(move |ability| {
        ability.intrinsic
            && usize::try_from(ability.face_index) == Ok(face)
            && (super::keywords::executable_keyword(keyword, ability)
                || super::keywords::program_matches_keyword(keyword, ability))
    })
}

/// A grouped printed line can own multiple flags and executable keywords.
/// The fragment order refines the clause ordinal for the face's keyword list.
pub(crate) fn bare_position(
    compiled: &CompiledCard,
    face: usize,
    keyword: &str,
) -> Option<(usize, usize)> {
    let fragment = |clause: &str| {
        clause.split([',', ';']).position(|part| {
            part.trim()
                .trim_end_matches('.')
                .eq_ignore_ascii_case(keyword)
        })
    };
    let declarations = frames(compiled, face, keyword)
        .filter_map(|source| Some((source.clause_index, fragment(&source.clause)?)));
    let executables = programs(compiled, face, keyword).filter_map(|ability| {
        Some((
            usize::try_from(ability.ordinal).ok()?,
            fragment(&ability.source)?,
        ))
    });
    declarations.chain(executables).min()
}

/// Presentation rules can leave the position of a parameterized keyword to
/// its program's renderer. Only examine the clause already bound to the AST.
pub(crate) fn ordinal(
    compiled: &CompiledCard,
    face: usize,
    keyword: &str,
    clause_owns_keyword: impl Fn(&str) -> bool,
) -> Option<u32> {
    if let Some(ordinal) = compiled.oracle_keyword_ordinal(face, keyword) {
        return Some(ordinal);
    }
    frames(compiled, face, keyword)
        .filter_map(|source| u32::try_from(source.clause_index).ok())
        .chain(
            programs(compiled, face, keyword).filter_map(|ability| {
                clause_owns_keyword(&ability.source).then_some(ability.ordinal)
            }),
        )
        .min()
}
