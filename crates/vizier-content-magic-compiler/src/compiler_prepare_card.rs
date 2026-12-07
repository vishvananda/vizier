//! Validate and normalize the source face layout before clause lowering.
use crate::source::{CardSource, NormalizedCard, normalize};
use crate::{CardCoverage, CoverageStatus, Diagnostic, Layout, UnsupportedReason};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Structured,
    #[cfg(feature = "oracle-grammar")]
    Grammar,
}

pub(super) fn prepare_card(
    source: CardSource,
) -> Result<(NormalizedCard, CardCoverage), Box<CardCoverage>> {
    let card = normalize(source).map_err(|error| Box::new(invalid_source(error.to_string())))?;
    Ok(prepare_normalized_card(card, Input::Structured))
}

#[cfg(feature = "oracle-grammar")]
pub(super) fn prepare_grammar_card(
    source: CardSource,
) -> Result<(NormalizedCard, CardCoverage), Box<CardCoverage>> {
    let card = crate::source::normalize_for_grammar(source)
        .map_err(|error| Box::new(invalid_source(error.to_string())))?;
    Ok(prepare_normalized_card(card, Input::Grammar))
}

fn prepare_normalized_card(
    mut card: NormalizedCard,
    input: Input,
) -> (NormalizedCard, CardCoverage) {
    #[cfg(feature = "oracle-grammar")]
    let grammar = input == Input::Grammar;
    #[cfg(not(feature = "oracle-grammar"))]
    let grammar = false;
    #[cfg(not(feature = "oracle-grammar"))]
    let _ = input;
    crate::compiler_keywords::filter_keyword_metadata(&mut card);
    let mut coverage = crate::coverage::for_card(&card);
    if !card.unconsumed_source_keys.is_empty() {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::InvalidSource,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: format!(
                "unclassified source fields: {}",
                card.unconsumed_source_keys.join(", ")
            ),
        });
    }

    if matches!(card.layout, Layout::Adventure | Layout::Prepare) {
        let validation = match card.layout {
            Layout::Adventure => crate::compiler_adventure::validate(&card),
            Layout::Prepare => crate::compiler_prepare::validate(&card),
            _ => unreachable!(),
        };
        if let Err(detail) = validation {
            coverage.diagnostics.push(Diagnostic {
                reason: UnsupportedReason::InvalidSource,
                face: None,
                ability: None,
                source_start: 0,
                source_end: 0,
                detail: detail.to_owned(),
            });
        }
    } else if card.layout == Layout::Meld {
        if let Err(detail) = crate::compiler_meld::validate_layout(&card) {
            coverage.diagnostics.push(Diagnostic {
                reason: UnsupportedReason::InvalidSource,
                face: None,
                ability: None,
                source_start: 0,
                source_end: 0,
                detail: detail.to_owned(),
            });
        }
    } else if !(matches!(
        card.layout,
        Layout::Normal
            | Layout::Case
            | Layout::Class
            | Layout::Saga
            | Layout::Leveler
            | Layout::Prototype
    ) || (card.layout == Layout::Mutate && card.faces.len() == 1)
        || (!grammar && card.layout == Layout::Emblem && card.faces.len() == 1)
        || (matches!(
            card.layout,
            Layout::Flip | Layout::Transform | Layout::ModalDfc
        ) && card.faces.len() == 2)
        || crate::compiler_split::has_two_halves(&card))
    {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::UnsupportedLayout,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: format!("initial compiler does not lower {:?}", card.layout),
        });
    }
    for keyword in card.keywords.iter().filter(|keyword| {
        !(crate::compiler_keywords::supported_source_keyword(keyword)
            || card.faces.iter().any(|face| {
                face.type_line
                    .subtypes
                    .iter()
                    .any(|subtype| subtype == "Saga")
            }) && keyword.eq_ignore_ascii_case("Read ahead")
            || card.layout == Layout::Meld && keyword.as_str() == "Meld"
            || grammar && keyword.as_str() == "Reconfigure"
            || matches!(
                keyword.as_str(),
                "Prototype" | "Awaken" | "Cleave" | "Overload"
            ))
    }) {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: keyword.len(),
            detail: format!("keyword {keyword:?} has no mechanic package"),
        });
    }
    (card, coverage)
}

fn invalid_source(detail: String) -> CardCoverage {
    CardCoverage {
        oracle_id: String::new(),
        local_id: None,
        layout: Layout::Normal,
        status: CoverageStatus::Unsupported,
        syntax_forms: BTreeSet::new(),
        mechanic_ids: BTreeSet::new(),
        required_capabilities: BTreeSet::new(),
        diagnostics: vec![Diagnostic {
            reason: UnsupportedReason::InvalidSource,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail,
        }],
    }
}
