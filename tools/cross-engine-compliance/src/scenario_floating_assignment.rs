//! Bind the script's spend-as declarations using the live recipient quote.

use std::collections::{BTreeMap, BTreeSet};
use vizier_magic::state::ManaKind;
use vizier_magic::{
    CardPack, FloatingManaAssignment, PaymentSelection, PlayerView, RecipientPaymentFactsSource,
    quote_floating_mana_assignments,
};

use super::{ComplianceError, Result};

pub(super) fn select(
    recipient: &PlayerView,
    pack: &CardPack,
    selection: &mut PaymentSelection,
    declaration: impl IntoIterator<Item = (ManaKind, Option<ManaKind>)>,
) -> Result<Option<String>> {
    let quoted = quote_floating_mana_assignments(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
    )
    .map_err(|error| ComplianceError::unsupported(format!("named mana assignments: {error:?}")))?;
    let mut used = BTreeMap::<_, i64>::new();
    let mut menu = None;
    for (pick, (actual, as_kind)) in declaration.into_iter().enumerate() {
        let Some(as_kind) = as_kind else { continue };
        let unit = *selection
            .floating
            .get(pick)
            .ok_or_else(|| ComplianceError::fault("named mana has no floating pick"))?;
        let options = quoted.iter().filter(|choice| choice.unit == unit);
        let choice = options
            .clone()
            .find(|choice| {
                choice.as_kind == as_kind
                    && used.get(&choice.requirement).copied().unwrap_or_default() < choice.amount
            })
            .ok_or_else(|| {
                ComplianceError::invalid(format!(
                    "no offered cost component can spend {actual:?} as {as_kind:?}",
                ))
            })?;
        let pick = u32::try_from(pick)
            .map_err(|_| ComplianceError::invalid("too many named mana picks"))?;
        selection.floating_assignments.push(FloatingManaAssignment {
            pick,
            requirement: choice.requirement,
        });
        *used.entry(choice.requirement).or_default() += 1;
        menu.get_or_insert_with(|| {
            let kinds = options
                .map(|choice| (choice.as_kind != actual, choice.as_kind))
                .collect::<BTreeSet<_>>();
            kinds
                .into_iter()
                .map(|(_, kind)| menu_entry(actual, kind))
                .collect::<Vec<_>>()
                .join("; ")
        });
    }
    Ok(menu)
}

fn menu_entry(actual: ManaKind, as_kind: ManaKind) -> String {
    let (symbol, actual_name) = mana_label(actual);
    let (_, as_name) = mana_label(as_kind);
    if actual == as_kind {
        format!("Spend {{{symbol}}} as {actual_name} mana")
    } else {
        format!("Spend {{{symbol}}} as though it were {as_name} mana")
    }
}

fn mana_label(kind: ManaKind) -> (char, &'static str) {
    match kind {
        ManaKind::White => ('W', "white"),
        ManaKind::Blue => ('U', "blue"),
        ManaKind::Black => ('B', "black"),
        ManaKind::Red => ('R', "red"),
        ManaKind::Green => ('G', "green"),
        ManaKind::Colorless => ('C', "colorless"),
    }
}
