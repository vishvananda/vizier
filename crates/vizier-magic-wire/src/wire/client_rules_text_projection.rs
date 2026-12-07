#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, decode_ability_definition_id, decode_counter_kind_id, encode_ability_definition_id,
    encode_counter_kind_id, required,
};
use crate::state::CounterKindId;
use crate::{
    VisibleCounter, VisiblePermanentDetail, VisibleRulesTextBlock, VisibleRulesTextProvenance,
    VisibleRulesTextToken, VisibleRulesTextTokenKind,
};

pub(super) fn encode_permanent_detail(
    value: &VisiblePermanentDetail,
) -> wire::VisiblePermanentDetail {
    wire::VisiblePermanentDetail {
        handle: Some(core::ViewHandle {
            value: value.handle,
        }),
        counters: value
            .counters
            .iter()
            .map(|counter| wire::VisibleCounter {
                kind: Some(encode_counter_kind_id(CounterKindId(counter.kind))),
                amount: counter.amount,
            })
            .collect(),
        phased_out: value.phased_out,
        summoning_sick: value.summoning_sick,
        cant_be_blocked: value.cant_be_blocked,
        blocking_restrictions: value.blocking_restrictions.clone(),
        protection_color_bits: value
            .protection_colors
            .map(|colors| u32::from(colors.bits())),
        attachments: value
            .attachments
            .iter()
            .map(|handle| core::ViewHandle { value: *handle })
            .collect(),
        rules_text: value
            .rules_text
            .iter()
            .map(encode_rules_text_block)
            .collect(),
        rules_text_complete: value.rules_text_complete,
    }
}

pub(super) fn decode_permanent_detail(
    value: wire::VisiblePermanentDetail,
) -> Result<VisiblePermanentDetail, WireError> {
    Ok(VisiblePermanentDetail {
        handle: required(value.handle, "permanent_detail.handle")?.value,
        counters: value
            .counters
            .into_iter()
            .map(|counter| {
                Ok(VisibleCounter {
                    kind: decode_counter_kind_id(counter.kind, "permanent.counter.kind")?.0,
                    amount: counter.amount,
                })
            })
            .collect::<Result<_, WireError>>()?,
        phased_out: value.phased_out,
        summoning_sick: value.summoning_sick,
        cant_be_blocked: value.cant_be_blocked,
        blocking_restrictions: value.blocking_restrictions,
        protection_colors: value
            .protection_color_bits
            .map(super::decode_color_set)
            .transpose()?,
        attachments: value
            .attachments
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
        rules_text: value
            .rules_text
            .into_iter()
            .map(decode_rules_text_block)
            .collect::<Result<_, _>>()?,
        rules_text_complete: value.rules_text_complete,
    })
}

pub(super) fn encode_rules_text_block(
    value: &VisibleRulesTextBlock,
) -> wire::VisibleRulesTextBlock {
    wire::VisibleRulesTextBlock {
        tokens: value
            .tokens
            .iter()
            .map(|token| wire::VisibleRulesTextToken {
                kind: encode_rules_text_token_kind(token.kind) as i32,
                text: token.text.clone(),
            })
            .collect(),
        provenance: encode_rules_text_provenance(value.provenance) as i32,
        ability: value.ability.map(encode_ability_definition_id),
    }
}

pub(super) fn decode_rules_text_block(
    value: wire::VisibleRulesTextBlock,
) -> Result<VisibleRulesTextBlock, WireError> {
    Ok(VisibleRulesTextBlock {
        tokens: value
            .tokens
            .into_iter()
            .map(|token| {
                Ok(VisibleRulesTextToken {
                    kind: decode_rules_text_token_kind(token.kind)?,
                    text: token.text,
                })
            })
            .collect::<Result<_, WireError>>()?,
        provenance: decode_rules_text_provenance(value.provenance)?,
        ability: value
            .ability
            .map(|ability| decode_ability_definition_id(Some(ability), "rules_text_block.ability"))
            .transpose()?,
    })
}

const fn encode_rules_text_token_kind(
    value: VisibleRulesTextTokenKind,
) -> wire::VisibleRulesTextTokenKind {
    match value {
        VisibleRulesTextTokenKind::Text => wire::VisibleRulesTextTokenKind::Text,
        VisibleRulesTextTokenKind::ManaSymbol => wire::VisibleRulesTextTokenKind::ManaSymbol,
        VisibleRulesTextTokenKind::TapSymbol => wire::VisibleRulesTextTokenKind::TapSymbol,
        VisibleRulesTextTokenKind::UntapSymbol => wire::VisibleRulesTextTokenKind::UntapSymbol,
        VisibleRulesTextTokenKind::Number => wire::VisibleRulesTextTokenKind::Number,
        VisibleRulesTextTokenKind::CardName => wire::VisibleRulesTextTokenKind::CardName,
        VisibleRulesTextTokenKind::Keyword => wire::VisibleRulesTextTokenKind::Keyword,
        VisibleRulesTextTokenKind::CardType => wire::VisibleRulesTextTokenKind::CardType,
        VisibleRulesTextTokenKind::Subtype => wire::VisibleRulesTextTokenKind::Subtype,
        VisibleRulesTextTokenKind::Color => wire::VisibleRulesTextTokenKind::Color,
        VisibleRulesTextTokenKind::Zone => wire::VisibleRulesTextTokenKind::Zone,
        VisibleRulesTextTokenKind::PlayerReference => {
            wire::VisibleRulesTextTokenKind::PlayerReference
        }
        VisibleRulesTextTokenKind::Counter => wire::VisibleRulesTextTokenKind::Counter,
    }
}

fn decode_rules_text_token_kind(value: i32) -> Result<VisibleRulesTextTokenKind, WireError> {
    match wire::VisibleRulesTextTokenKind::try_from(value).ok() {
        Some(wire::VisibleRulesTextTokenKind::Text) => Ok(VisibleRulesTextTokenKind::Text),
        Some(wire::VisibleRulesTextTokenKind::ManaSymbol) => {
            Ok(VisibleRulesTextTokenKind::ManaSymbol)
        }
        Some(wire::VisibleRulesTextTokenKind::TapSymbol) => {
            Ok(VisibleRulesTextTokenKind::TapSymbol)
        }
        Some(wire::VisibleRulesTextTokenKind::UntapSymbol) => {
            Ok(VisibleRulesTextTokenKind::UntapSymbol)
        }
        Some(wire::VisibleRulesTextTokenKind::Number) => Ok(VisibleRulesTextTokenKind::Number),
        Some(wire::VisibleRulesTextTokenKind::CardName) => Ok(VisibleRulesTextTokenKind::CardName),
        Some(wire::VisibleRulesTextTokenKind::Keyword) => Ok(VisibleRulesTextTokenKind::Keyword),
        Some(wire::VisibleRulesTextTokenKind::CardType) => Ok(VisibleRulesTextTokenKind::CardType),
        Some(wire::VisibleRulesTextTokenKind::Subtype) => Ok(VisibleRulesTextTokenKind::Subtype),
        Some(wire::VisibleRulesTextTokenKind::Color) => Ok(VisibleRulesTextTokenKind::Color),
        Some(wire::VisibleRulesTextTokenKind::Zone) => Ok(VisibleRulesTextTokenKind::Zone),
        Some(wire::VisibleRulesTextTokenKind::PlayerReference) => {
            Ok(VisibleRulesTextTokenKind::PlayerReference)
        }
        Some(wire::VisibleRulesTextTokenKind::Counter) => Ok(VisibleRulesTextTokenKind::Counter),
        Some(wire::VisibleRulesTextTokenKind::Unspecified) | None => Err(WireError::new(
            super::WireErrorKind::InvalidEnum,
            "rules_text_token.kind",
        )),
    }
}

const fn encode_rules_text_provenance(
    value: VisibleRulesTextProvenance,
) -> wire::VisibleRulesTextProvenance {
    match value {
        VisibleRulesTextProvenance::Printed => wire::VisibleRulesTextProvenance::Printed,
        VisibleRulesTextProvenance::Copied => wire::VisibleRulesTextProvenance::Copied,
        VisibleRulesTextProvenance::Granted => wire::VisibleRulesTextProvenance::Granted,
    }
}

fn decode_rules_text_provenance(value: i32) -> Result<VisibleRulesTextProvenance, WireError> {
    match wire::VisibleRulesTextProvenance::try_from(value).ok() {
        Some(wire::VisibleRulesTextProvenance::Printed) => Ok(VisibleRulesTextProvenance::Printed),
        Some(wire::VisibleRulesTextProvenance::Copied) => Ok(VisibleRulesTextProvenance::Copied),
        Some(wire::VisibleRulesTextProvenance::Granted) => Ok(VisibleRulesTextProvenance::Granted),
        Some(wire::VisibleRulesTextProvenance::Unspecified) | None => Err(WireError::new(
            super::WireErrorKind::InvalidEnum,
            "rules_text_block.provenance",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untap_symbol_has_a_distinct_rules_text_wire_tag() {
        for (kind, tag) in [
            (VisibleRulesTextTokenKind::TapSymbol, 3),
            (VisibleRulesTextTokenKind::UntapSymbol, 13),
        ] {
            assert_eq!(encode_rules_text_token_kind(kind) as i32, tag);
            assert_eq!(decode_rules_text_token_kind(tag).unwrap(), kind);
        }
        assert!(decode_rules_text_token_kind(14).is_err());
    }
}
