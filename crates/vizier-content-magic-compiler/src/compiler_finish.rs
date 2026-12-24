//! Final catalog preparation, source obligations, and gift augmentation.
#[allow(
    clippy::wildcard_imports,
    reason = "private compiler shard shares its parent imports"
)]
use super::*;
pub(super) fn finish_card(
    mut card: NormalizedCard,
    mut abilities: Vec<CompiledAbility>,
    kicker_costs: Vec<Option<crate::KickerCost<crate::ManaCostExpr>>>,
    frames: input::FrameInput,
    mut coverage: CardCoverage,
    ruleset: &Ruleset,
) -> Result<CompiledCard, Box<CardCoverage>> {
    #[cfg(feature = "oracle-grammar")]
    let mut links = None;
    match &frames {
        #[cfg(feature = "oracle-grammar")]
        input::FrameInput::OracleGrammar {
            frames,
            faces,
            token_links,
        } => {
            links = Some(token_links);
            let declared = faces
                .iter()
                .flat_map(input::AstFace::declared_keywords)
                .collect::<Vec<_>>();
            crate::compiler_keywords::retain_intrinsic_flags(&mut card, frames, &declared);
        }
        input::FrameInput::Structured => {}
    }
    crate::compiler_bloodthirst::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_riot::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_tribute::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_amplify::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_devour::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_dredge::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_backup::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_toxic::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_ward::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_echo::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_sunburst::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_graft::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_modular::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_triggers::provoke::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_ravenous::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_fading::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_flanking::validate_source_keyword(&card, &abilities, &mut coverage);
    crate::compiler_sneak::validate_source_keyword(&card, &mut coverage);
    crate::compiler_evoke::validate_source_keyword(&card, &mut coverage);
    crate::compiler_gift::augment(&card, &mut abilities, ruleset, &mut coverage);
    let tokens = token_definitions::compile(
        &abilities,
        ruleset,
        &mut coverage,
        #[cfg(feature = "oracle-grammar")]
        links,
    );
    if !coverage.diagnostics.is_empty() {
        coverage.status = CoverageStatus::Unsupported;
        return Err(Box::new(coverage));
    }
    coverage.status = if abilities
        .iter()
        .chain(tokens.iter().flat_map(|token| &token.abilities))
        .any(CompiledAbility::uses_native_mechanic)
    {
        CoverageStatus::Native
    } else {
        CoverageStatus::Parsed
    };
    let (provenance, frame_syntax) = match frames {
        #[cfg(feature = "oracle-grammar")]
        input::FrameInput::OracleGrammar { frames, faces, .. } => (
            input::InputProvenance::OracleGrammar(input::OracleGrammarOrigins::capture(
                &card, faces,
            )),
            frames,
        ),
        input::FrameInput::Structured => (input::InputProvenance::Structured, Vec::new()),
    };
    let ability_sources = match provenance {
        #[cfg(feature = "oracle-grammar")]
        input::InputProvenance::OracleGrammar(_) => {
            input::AbilitySources::capture(&abilities, &tokens)
        }
        input::InputProvenance::Structured => input::AbilitySources::structured(),
    };
    let frame_sources = input::FrameSources::capture(&card, &kicker_costs, &frame_syntax)
        .map_err(|error| input::source_failure(&coverage, error))?;
    Ok(CompiledCard {
        card,
        selection_names: std::collections::BTreeSet::new(),
        emblems: std::collections::BTreeMap::new(),
        abilities,
        kicker_costs,
        frame_syntax,
        tokens,
        coverage,
        provenance,
        ability_sources,
        frame_sources,
    })
}
