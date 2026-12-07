use vizier_content_magic::{ManaCostExpr, ManaSymbol};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{positive_i64_operand, rule_key_operand};
use crate::ComplianceError;

pub(in crate::content) fn fixed_mana_cost(
    operands: &[proto::Value],
) -> Result<ManaCostExpr, ComplianceError> {
    let (pairs, remainder) = operands.as_chunks::<2>();
    if pairs.is_empty() || !remainder.is_empty() {
        return Err(ComplianceError::invalid(
            "local upkeep payment requires mana-kind and amount pairs",
        ));
    }
    let mut symbols = Vec::new();
    for pair in pairs {
        let Some(proto::value::Kind::ManaKind(kind)) = pair[0].kind else {
            return Err(ComplianceError::invalid(
                "local upkeep payment component requires a mana kind",
            ));
        };
        let amount = u32::try_from(positive_i64_operand(
            &pair[1],
            "local upkeep payment component amount",
        )?)
        .ok()
        .filter(|amount| *amount <= 1_024)
        .ok_or_else(|| ComplianceError::invalid("local upkeep payment cost is too large"))?;
        let kind = proto::ManaKind::try_from(kind)
            .map_err(|_| ComplianceError::invalid("local upkeep payment mana kind is unknown"))?;
        match kind {
            proto::ManaKind::Generic => symbols.push(ManaSymbol::Generic(amount)),
            proto::ManaKind::White => extend_symbols(
                &mut symbols,
                ManaSymbol::Kind(vizier_content_magic::ManaKind::White),
                amount,
            )?,
            proto::ManaKind::Blue => extend_symbols(
                &mut symbols,
                ManaSymbol::Kind(vizier_content_magic::ManaKind::Blue),
                amount,
            )?,
            proto::ManaKind::Black => extend_symbols(
                &mut symbols,
                ManaSymbol::Kind(vizier_content_magic::ManaKind::Black),
                amount,
            )?,
            proto::ManaKind::Red => extend_symbols(
                &mut symbols,
                ManaSymbol::Kind(vizier_content_magic::ManaKind::Red),
                amount,
            )?,
            proto::ManaKind::Green => extend_symbols(
                &mut symbols,
                ManaSymbol::Kind(vizier_content_magic::ManaKind::Green),
                amount,
            )?,
            proto::ManaKind::Colorless => extend_symbols(
                &mut symbols,
                ManaSymbol::Kind(vizier_content_magic::ManaKind::Colorless),
                amount,
            )?,
            proto::ManaKind::Snow => extend_symbols(&mut symbols, ManaSymbol::Snow, amount)?,
            proto::ManaKind::Variable => {
                return Err(ComplianceError::unsupported(
                    "variable upkeep payment is outside this operation",
                ));
            }
            proto::ManaKind::Unspecified => {
                return Err(ComplianceError::invalid(
                    "local upkeep payment mana kind is unspecified",
                ));
            }
        }
    }
    Ok(ManaCostExpr { symbols })
}

fn extend_symbols(
    symbols: &mut Vec<ManaSymbol>,
    symbol: ManaSymbol,
    amount: u32,
) -> Result<(), ComplianceError> {
    let amount = usize::try_from(amount)
        .map_err(|_| ComplianceError::invalid("local upkeep payment cost is too large"))?;
    if symbols.len().saturating_add(amount) > 1_024 {
        return Err(ComplianceError::invalid(
            "local upkeep payment cost is too large",
        ));
    }
    symbols.extend(std::iter::repeat_n(symbol, amount));
    Ok(())
}

pub(super) fn zone_operand(
    value: &proto::Value,
) -> Result<Option<vizier_content_magic::AbilityZone>, ComplianceError> {
    match rule_key_operand(value) {
        Some("any") => Ok(None),
        Some("battlefield") => Ok(Some(vizier_content_magic::AbilityZone::Battlefield)),
        Some("graveyard") => Ok(Some(vizier_content_magic::AbilityZone::Graveyard)),
        _ => Err(ComplianceError::invalid(
            "local trigger has an invalid zone",
        )),
    }
}
