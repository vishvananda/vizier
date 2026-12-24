use std::collections::BTreeSet;

use crate::{
    CardCoverage, CoverageReport, CoverageStatus, DefinitionCatalog, Diagnostic, Layout,
    UnsupportedReason,
};

use super::ArtifactError;
use super::codec::{Decoder, Encoder};
use super::ruleset::{decode_capabilities, encode_capabilities};

pub(super) fn encode(report: &CoverageReport, local: bool) -> Result<Vec<u8>, ArtifactError> {
    let mut encoder = Encoder::default();
    encoder.len(report.cards.len())?;
    for card in &report.cards {
        encoder.string(&card.oracle_id)?;
        if local {
            super::local_identity::encode(&mut encoder, card.local_id.as_ref())?;
        }
        encoder.u8(layout_tag(card.layout));
        encoder.u8(status_tag(card.status));
        encode_strings(&mut encoder, &card.syntax_forms)?;
        // Node lowering often gives both sets the same identifiers.
        let shared = card.mechanic_ids == card.syntax_forms;
        encoder.bool(shared);
        if !shared {
            encode_strings(&mut encoder, &card.mechanic_ids)?;
        }
        encode_capabilities(&mut encoder, &card.required_capabilities)?;
        encoder.len(card.diagnostics.len())?;
        for diagnostic in &card.diagnostics {
            encoder.u8(reason_tag(diagnostic.reason));
            encode_option_usize(&mut encoder, diagnostic.face)?;
            encode_option_usize(&mut encoder, diagnostic.ability)?;
            encoder.u64(
                diagnostic
                    .source_start
                    .try_into()
                    .map_err(|_| ArtifactError::Capacity)?,
            );
            encoder.u64(
                diagnostic
                    .source_end
                    .try_into()
                    .map_err(|_| ArtifactError::Capacity)?,
            );
            encoder.string(&diagnostic.detail)?;
        }
    }
    Ok(encoder.finish())
}

pub(super) fn decode(bytes: &[u8], local: bool) -> Result<CoverageReport, ArtifactError> {
    let mut decoder = Decoder::new(bytes)?;
    let cards = decoder.vec(|decoder| decode_card(decoder, local))?;
    decoder.finish()?;
    Ok(CoverageReport::from_cards(cards))
}

pub(super) fn validate(
    report: &CoverageReport,
    catalog: &DefinitionCatalog,
) -> Result<(), ArtifactError> {
    if report.cards.len() != catalog.cards.len()
        || report.cards.iter().any(|coverage| {
            coverage.status
                != if coverage.local_id.is_some() {
                    CoverageStatus::LocalValidated
                } else {
                    CoverageStatus::Verified
                }
        })
    {
        return Err(ArtifactError::CoverageMismatch);
    }
    let coverage_ids: BTreeSet<_> = report
        .cards
        .iter()
        .map(|coverage| crate::card_identity(&coverage.oracle_id, coverage.local_id.as_ref()))
        .collect::<Option<_>>()
        .ok_or(ArtifactError::CoverageMismatch)?;
    let catalog_ids: BTreeSet<_> = catalog
        .cards
        .iter()
        .map(|card| crate::card_identity(&card.oracle_id, card.local_id.as_ref()))
        .collect::<Option<_>>()
        .ok_or(ArtifactError::CoverageMismatch)?;
    if coverage_ids.len() != report.cards.len() || coverage_ids != catalog_ids {
        return Err(ArtifactError::CoverageMismatch);
    }
    Ok(())
}

fn decode_card(decoder: &mut Decoder<'_>, local: bool) -> Result<CardCoverage, ArtifactError> {
    let oracle_id = decoder.string()?;
    let local_id = if local {
        super::local_identity::decode(decoder)?
    } else {
        None
    };
    let layout = decode_layout(decoder.u8()?)?;
    let status = decode_status(decoder.u8()?)?;
    let syntax_forms: BTreeSet<_> = decoder.vec(Decoder::string)?.into_iter().collect();
    let mechanic_ids = if decoder.bool()? {
        syntax_forms.clone()
    } else {
        let ids = decoder.vec(Decoder::string)?.into_iter().collect();
        if ids == syntax_forms {
            return Err(ArtifactError::CoverageMismatch);
        }
        ids
    };
    Ok(CardCoverage {
        oracle_id,
        local_id,
        layout,
        status,
        syntax_forms,
        mechanic_ids,
        required_capabilities: decode_capabilities(decoder)?,
        diagnostics: decoder.vec(decode_diagnostic)?,
    })
}

fn decode_diagnostic(decoder: &mut Decoder<'_>) -> Result<Diagnostic, ArtifactError> {
    Ok(Diagnostic {
        reason: decode_reason(decoder.u8()?)?,
        face: decode_option_usize(decoder)?,
        ability: decode_option_usize(decoder)?,
        source_start: usize::try_from(decoder.u64()?).map_err(|_| ArtifactError::Capacity)?,
        source_end: usize::try_from(decoder.u64()?).map_err(|_| ArtifactError::Capacity)?,
        detail: decoder.string()?,
    })
}

fn encode_strings(encoder: &mut Encoder, values: &BTreeSet<String>) -> Result<(), ArtifactError> {
    encoder.len(values.len())?;
    for value in values {
        encoder.string(value)?;
    }
    Ok(())
}

fn encode_option_usize(encoder: &mut Encoder, value: Option<usize>) -> Result<(), ArtifactError> {
    encoder.bool(value.is_some());
    if let Some(value) = value {
        encoder.u64(value.try_into().map_err(|_| ArtifactError::Capacity)?);
    }
    Ok(())
}

fn decode_option_usize(decoder: &mut Decoder<'_>) -> Result<Option<usize>, ArtifactError> {
    decoder
        .option(Decoder::u64)?
        .map(|value| usize::try_from(value).map_err(|_| ArtifactError::Capacity))
        .transpose()
}

const fn status_tag(value: CoverageStatus) -> u8 {
    match value {
        CoverageStatus::DataOnly => 1,
        CoverageStatus::Parsed => 2,
        CoverageStatus::Native => 3,
        CoverageStatus::Unsupported => 4,
        CoverageStatus::Verified => 5,
        CoverageStatus::LocalValidated => 6,
    }
}

fn decode_status(tag: u8) -> Result<CoverageStatus, ArtifactError> {
    Ok(match tag {
        1 => CoverageStatus::DataOnly,
        2 => CoverageStatus::Parsed,
        3 => CoverageStatus::Native,
        4 => CoverageStatus::Unsupported,
        5 => CoverageStatus::Verified,
        6 => CoverageStatus::LocalValidated,
        _ => return Err(unknown("coverage_status", tag)),
    })
}

const fn reason_tag(value: UnsupportedReason) -> u8 {
    match value {
        UnsupportedReason::InvalidSource => 1,
        UnsupportedReason::UnsupportedLayout => 2,
        UnsupportedReason::UnsupportedKeyword => 3,
        UnsupportedReason::UnsupportedSyntax => 4,
        UnsupportedReason::InvalidIr => 5,
        UnsupportedReason::MissingFixture => 6,
        UnsupportedReason::UnrenderableRulesText => 7,
        UnsupportedReason::UnpayableCost => 8,
    }
}

fn decode_reason(tag: u8) -> Result<UnsupportedReason, ArtifactError> {
    Ok(match tag {
        1 => UnsupportedReason::InvalidSource,
        2 => UnsupportedReason::UnsupportedLayout,
        3 => UnsupportedReason::UnsupportedKeyword,
        4 => UnsupportedReason::UnsupportedSyntax,
        5 => UnsupportedReason::InvalidIr,
        6 => UnsupportedReason::MissingFixture,
        7 => UnsupportedReason::UnrenderableRulesText,
        8 => UnsupportedReason::UnpayableCost,
        _ => return Err(unknown("unsupported_reason", tag)),
    })
}

pub(super) const fn layout_tag(value: Layout) -> u8 {
    match value {
        Layout::Adventure => 1,
        Layout::ArtSeries => 2,
        Layout::Augment => 3,
        Layout::Case => 4,
        Layout::Class => 5,
        Layout::DoubleFacedToken => 6,
        Layout::Emblem => 7,
        Layout::Flip => 8,
        Layout::FrontCard => 9,
        Layout::Host => 10,
        Layout::Leveler => 11,
        Layout::Meld => 12,
        Layout::ModalDfc => 13,
        Layout::Mutate => 14,
        Layout::Normal => 15,
        Layout::Planar => 16,
        Layout::Prepare => 17,
        Layout::Prototype => 18,
        Layout::Saga => 19,
        Layout::Scheme => 20,
        Layout::Split => 21,
        Layout::Token => 22,
        Layout::Transform => 23,
        Layout::Vanguard => 24,
    }
}

pub(super) fn decode_layout(tag: u8) -> Result<Layout, ArtifactError> {
    Ok(match tag {
        1 => Layout::Adventure,
        2 => Layout::ArtSeries,
        3 => Layout::Augment,
        4 => Layout::Case,
        5 => Layout::Class,
        6 => Layout::DoubleFacedToken,
        7 => Layout::Emblem,
        8 => Layout::Flip,
        9 => Layout::FrontCard,
        10 => Layout::Host,
        11 => Layout::Leveler,
        12 => Layout::Meld,
        13 => Layout::ModalDfc,
        14 => Layout::Mutate,
        15 => Layout::Normal,
        16 => Layout::Planar,
        17 => Layout::Prepare,
        18 => Layout::Prototype,
        19 => Layout::Saga,
        20 => Layout::Scheme,
        21 => Layout::Split,
        22 => Layout::Token,
        23 => Layout::Transform,
        24 => Layout::Vanguard,
        _ => return Err(unknown("layout", tag)),
    })
}

fn unknown(kind: &'static str, tag: u8) -> ArtifactError {
    ArtifactError::UnknownTag {
        kind,
        tag: u32::from(tag),
    }
}
