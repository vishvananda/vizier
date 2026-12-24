//! Bind standalone casting declarations that accompany authored ability IR.

use super::super::{StructuredAbility, reject_structured_text};
use super::{OracleGrammarCompiler, read_face, source_faces};
use super::{casting, node};
use crate::source::NormalizedFace;
use crate::{CardCoverage, CardSource, Layout, NormalizedCard};
use crate::{
    CompiledAbility,
    oracle_node::{self, NodeAbility, NodeDeclaration},
};
use vizier_rules::Ruleset;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum StructuredOrder {
    Miracle,
    Evoke,
    Madness,
    FrameOnly,
}

pub(in crate::compiler) fn bind(
    source: &CardSource,
    card: &mut NormalizedCard,
    structured: &[StructuredAbility],
    coverage: &mut CardCoverage,
    ruleset: &Ruleset,
) -> Vec<CompiledAbility> {
    let face_count = card.faces.len();
    let exported = source_faces(source, card.layout).and_then(|faces| {
        if faces.len() == face_count {
            Ok(faces)
        } else {
            Err("Oracle face count differs from the source".into())
        }
    });
    let mut programs = Vec::new();
    for (index, face) in card.faces.iter_mut().enumerate() {
        if face.oracle_text.trim().is_empty() {
            continue;
        }
        let result = exported.as_ref().map_err(Clone::clone).and_then(|faces| {
            let grammar = OracleGrammarCompiler::shared().map_err(ToString::to_string)?;
            let parsed = read_face(index, face, &faces[index], &mut |face| grammar.read(face))?;
            bind_face(
                face,
                (index, card.layout, face_count),
                &parsed.card,
                structured,
                coverage,
                ruleset,
                || node::standalone_display(&grammar.0, &faces[index], &parsed),
            )
            .map_err(str::to_owned)
        });
        match result {
            Ok(program) => programs.extend(program),
            Err(detail) => reject_structured_text(coverage, index, face.oracle_text.len(), &detail),
        }
    }
    casting::retain_keywords(card);
    programs.sort_unstable_by_key(|(order, request)| (*order, request.face_index));
    programs.into_iter().map(|(_, request)| request).collect()
}

fn bind_face(
    face: &mut NormalizedFace,
    (index, layout, count): (usize, Layout, usize),
    card: &oracle_ir_grammar::model::ir::Card,
    structured: &[StructuredAbility],
    coverage: &mut CardCoverage,
    ruleset: &Ruleset,
    display: impl FnOnce() -> Result<crate::SourceDisplay, String>,
) -> Result<Option<(StructuredOrder, CompiledAbility)>, &'static str> {
    let [ability] = card.abilities.as_slice() else {
        return Err("expected one standalone casting declaration");
    };
    let Ok(NodeAbility::Group(group)) = oracle_node::lower_in(0, ability, card) else {
        return Err("the AST does not declare a supported casting cost");
    };
    let declaration = group.declaration.as_ref().ok_or("missing casting cost")?;
    let order = match declaration {
        NodeDeclaration::Miracle(_) => StructuredOrder::Miracle,
        NodeDeclaration::Evoke { .. } => StructuredOrder::Evoke,
        NodeDeclaration::Madness(_) => StructuredOrder::Madness,
        NodeDeclaration::ConvertedCast(_) | NodeDeclaration::Disturb(_)
            if (index, layout, count) == (0, Layout::Transform, 2) =>
        {
            StructuredOrder::FrameOnly
        }
        NodeDeclaration::Escape { .. }
        | NodeDeclaration::Flashback(..)
        | NodeDeclaration::BeamMeUp(_)
        | NodeDeclaration::Suspend { .. }
        | NodeDeclaration::Harmonize(_) => StructuredOrder::FrameOnly,
        _ => return Err("this casting cost or face layout is unsupported for structured input"),
    };
    let printed = crate::compiler_reminder::strip(&face.oracle_text)
        .map_err(|_| "malformed casting reminder text")?
        .trim()
        .to_owned();
    if crate::compiler_modal::source_clauses(&printed).len() != 1 {
        return Err("expected one standalone casting declaration");
    }
    node::bind_declaration(declaration, face, index, &printed, None, coverage).ok_or(
        "the casting cost does not bind to this face and its complete printed declaration",
    )?;
    if order == StructuredOrder::FrameOnly {
        return Ok(None);
    }
    let ordinal = structured
        .iter()
        .filter(|ability| usize::try_from(ability.face_index).ok() == Some(index))
        .map(|ability| ability.ordinal)
        .max()
        .map_or(Some(0), |ordinal| ordinal.checked_add(1))
        .ok_or("casting ability ordinal exceeds its domain")?;
    let compiled = oracle_node::compiled::compiled_ability(
        index,
        usize::try_from(ordinal).map_err(|_| "ability ordinal exceeds platform size")?,
        ordinal,
        face.oracle_text.clone(),
        display().map_err(|_| "missing casting declaration display")?,
        NodeAbility::Group(group),
        ruleset,
    )
    .map_err(|_| "casting declaration program did not verify")?;
    let [linked] = <[_; 1]>::try_from(compiled)
        .map_err(|_| "the casting declaration requires one linked ability")?;
    Ok(Some((order, linked)))
}
