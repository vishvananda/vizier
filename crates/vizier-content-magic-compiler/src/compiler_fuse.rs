//! CR 702.102: derive the fused casting form from the two admitted halves.
//! The ordered program evaluator executes both bodies as one resolving spell.
use crate::{AbilityAst, CompiledCard, Layout, ModeSpec};

pub(crate) fn augment(card: &mut CompiledCard) -> Result<(), Box<crate::CardCoverage>> {
    if !card.card.keywords.iter().any(|keyword| keyword == "Fuse") {
        return Ok(());
    }
    if card.card.layout != Layout::Split || card.card.faces.len() != 2 {
        return Err(failure(card, "Fuse requires two printed split halves"));
    }
    let halves = [0, 1].map(|index| {
        card.abilities
            .iter()
            .filter(|ability| {
                ability.face_index == index && matches!(ability.ast, AbilityAst::SpellEffects(_))
            })
            .collect::<Vec<_>>()
    });
    let ([left], [right]) = (halves[0].as_slice(), halves[1].as_slice()) else {
        return Err(failure(
            card,
            "Each fused half requires one composed spell body",
        ));
    };
    // Per-body resolution staging is not a modal declaration. Refuse it rather
    // than discarding a continuation or copying one half's contract to the other.
    // A linked half arms a trigger of its own face, which the fused form lacks.
    if [left, right].iter().any(|half| {
        half.spec.mode_choice.is_some()
            || half.spec.resolution_payment.is_some()
            || half.spec.resolution_sacrifice.is_some()
            || half.spec.resolution_object_choice.is_some()
            || !half.spec.additional_costs.is_empty()
    }) {
        return Err(failure(
            card,
            "Fused bodies require ordered per-body staging support",
        ));
    }
    if left.link.is_some() || right.link.is_some() {
        return Err(failure(
            card,
            "a fused spell has no link to the delayed trigger that one half creates (rule 702.102)",
        ));
    }
    let modes = [left, right]
        .map(|half| ModeSpec {
            targets: half.spec.targets.clone(),
            effects: half.spec.effects.clone(),
            duration: half.spec.duration.clone(),
        })
        .to_vec();
    let mut fused = (*left).clone();
    fused.face_index = 2;
    fused.ordinal = 0;
    fused.syntax_origin = None;
    fused.context_syntax.clear();
    fused.continuous_programs.clear();
    "keyword.fuse".clone_into(&mut fused.syntax_form);
    "casting.fuse".clone_into(&mut fused.mechanic_id);
    fused.source = format!("{}\n//\n{}", left.source, right.source);
    let mut ast = crate::ability_spec::modal_spell_effects(
        left.spec.targets.clone(),
        modes,
        left.spec.effects.clone(),
    );
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        unreachable!()
    };
    let choice = spell.mode_choice.as_mut().expect("ordered fused bodies");
    choice.minimum = 2;
    choice.maximum = 2;
    spell.duration.clone_from(&left.spec.duration);
    // Each body keeps the tokens that it creates, as its mode. A body without
    // a node form names them in its effects.
    if !left.tokens.is_empty() || !right.tokens.is_empty() {
        choice.extension.tokens = [left, right]
            .into_iter()
            .map(|half| half.tokens.clone())
            .collect();
    }
    fused.tokens.extend(right.tokens.iter().cloned());
    fused.ast = ast;
    fused.spec = crate::AbilitySpec::from_ast(&fused.ast);
    fused.modes = vizier_content_text::mode::lower_modes(&[left, right], |half| {
        Ok::<_, std::convert::Infallible>(vizier_content_text::mode::LoweredMode {
            targets: half.spec.targets.clone(),
            program: half.program.clone(),
            verification: half.verification,
        })
    })
    .expect("two admitted spell bodies");
    let mut face = card.card.faces[0].clone();
    face.name.clone_from(&card.card.name);
    face.oracle_id = None;
    face.oracle_text.clear();
    face.mana_symbols
        .extend_from_slice(&card.card.faces[1].mana_symbols);
    face.colors = None;
    for kind in &card.card.faces[1].type_line.card_types {
        if !face.type_line.card_types.contains(kind) {
            face.type_line.card_types.push(kind.clone());
        }
    }
    card.card.faces.push(face);
    card.kicker_costs.push(None);
    card.abilities.push(fused);
    card.coverage.syntax_forms.insert("keyword.fuse".to_owned());
    card.coverage.mechanic_ids.insert("casting.fuse".to_owned());
    Ok(())
}

fn failure(card: &CompiledCard, detail: &str) -> Box<crate::CardCoverage> {
    let mut coverage = card.coverage.clone();
    coverage.status = crate::CoverageStatus::Unsupported;
    coverage.diagnostics.push(crate::Diagnostic {
        reason: crate::UnsupportedReason::UnsupportedSyntax,
        face: None,
        ability: None,
        source_start: 0,
        source_end: 0,
        detail: detail.to_owned(),
    });
    Box::new(coverage)
}
