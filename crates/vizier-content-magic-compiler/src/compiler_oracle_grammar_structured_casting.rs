//! Bind standalone casting declarations that accompany authored ability IR.

use super::super::{LowerRequest, StructuredAbility, reject_structured_text};
use super::casting::{self, StructuredOrder};
use super::{OracleGrammarCompiler, read_face, source_faces};
use crate::source::NormalizedFace;
use crate::{CardCoverage, CardSource, Layout, NormalizedCard};

pub(in crate::compiler) fn bind(
    source: &CardSource,
    card: &mut NormalizedCard,
    structured: &[StructuredAbility],
    coverage: &mut CardCoverage,
) -> Vec<LowerRequest> {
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
                index,
                (card.layout, face_count),
                &parsed.abilities,
                structured,
                coverage,
            )
            .map_err(str::to_owned)
        });
        match result {
            Ok(program) => programs.extend(program),
            Err(detail) => reject_structured_text(coverage, index, face.oracle_text.len(), &detail),
        }
    }
    casting::retain_keywords(card);
    programs.sort_unstable_by_key(|(order, request)| (*order, request.face));
    programs.into_iter().map(|(_, request)| request).collect()
}

fn bind_face(
    face: &mut NormalizedFace,
    index: usize,
    topology: (Layout, usize),
    abilities: &[oracle_ir_grammar::model::ir::Ability],
    structured: &[StructuredAbility],
    coverage: &mut CardCoverage,
) -> Result<Option<(StructuredOrder, LowerRequest)>, &'static str> {
    let [ability] = abilities else {
        return Err("expected one standalone casting declaration");
    };
    let (declaration, program) = casting::declaration(ability, &face.name)
        .ok_or("the AST does not declare a supported casting cost")?;
    let order = declaration
        .structured_order(topology.0, topology.1)
        .ok_or("this casting cost or face layout is unsupported for structured input")?;
    let printed = crate::compiler_reminder::strip(&face.oracle_text)
        .map_err(|_| "malformed casting reminder text")?;
    // Match the whole declaration after stripping reminders. A matching line
    // within a larger source would silently discard the other abilities.
    declaration
        .bind(
            face,
            index,
            &[(0, printed.trim())],
            None,
            &mut None,
            coverage,
        )
        .ok_or(
            "the casting cost does not bind to this face and its complete printed declaration",
        )?;
    if order == StructuredOrder::FrameOnly {
        return Ok(None);
    }
    let (ast, syntax, mechanic) =
        program.ok_or("the casting declaration is missing its linked ability")?;
    let ability = structured
        .iter()
        .filter(|ability| usize::try_from(ability.face_index).ok() == Some(index))
        .filter_map(|ability| usize::try_from(ability.ordinal).ok())
        .max()
        .map_or(0, |ordinal| ordinal.saturating_add(1));
    Ok(Some((
        order,
        LowerRequest {
            ast,
            syntax,
            mechanic,
            source: face.oracle_text.clone(),
            face: index,
            ability,
        },
    )))
}
