//! Interchangeable sources and options of the plain payment search.
//!
//! Sources with one capability signature, life cost, protection and required
//! tap can replace each other in any payment. The search therefore takes them
//! in one order and, when no activation has a cost, takes their options in
//! nondecreasing order. It visits multisets of options, not sequences. Every
//! payment that this leaves out has a twin that the search visits first and
//! that ranks no worse, so the chosen payment does not change.

use std::collections::BTreeMap;

use vizier_core::ObjectId;

use super::{
    ManaKind, ManaRequirement, PaymentOption, PlanRequest, SourceCapabilitySignature,
    options_by_source, produced_signature, source_capability_signature,
};
use crate::state::Color;

#[derive(Default)]
pub(super) struct Symmetry {
    /// The class and the rank in source order of each member of a class.
    members: BTreeMap<ObjectId, (usize, usize)>,
}

#[derive(PartialEq, Eq)]
struct ClassKey {
    capability: SourceCapabilitySignature,
    costs: Vec<(u32, super::super::mana::ManaSpendKind)>,
    protected: bool,
    required: bool,
}

impl Symmetry {
    pub(super) fn new(
        request: &PlanRequest<'_>,
        available: &[PaymentOption],
        sources: &[ObjectId],
    ) -> Self {
        let mut classes: Vec<(ClassKey, usize)> = Vec::new();
        let mut members = BTreeMap::new();
        let mut by_source = options_by_source(available);
        for source in sources {
            if request.selected.iter().any(|item| item.source == *source) {
                continue;
            }
            let options = by_source.remove(source).unwrap_or_default();
            let Some(capability) = source_capability_signature(request, *source, &options) else {
                continue;
            };
            let key = ClassKey {
                capability,
                costs: options
                    .into_iter()
                    .map(|option| (option.life_cost, option.spend_kind))
                    .collect(),
                protected: request.ranks.protects(*source),
                required: request.required_taps.contains(source),
            };
            let class = classes
                .iter()
                .position(|(existing, _)| *existing == key)
                .unwrap_or_else(|| {
                    classes.push((key, 0));
                    classes.len() - 1
                });
            members.insert(*source, (class, classes[class].1));
            classes[class].1 += 1;
        }
        Self { members }
    }

    /// Whether `activation` may follow `chosen`: every earlier member of its
    /// class is chosen already and, without activation costs, its option is not
    /// before the option of the previous member.
    pub(super) fn admits(
        &self,
        available: &[PaymentOption],
        order_sensitive: bool,
        chosen: &[PaymentOption],
        activation: &PaymentOption,
    ) -> bool {
        let Some(&(class, rank)) = self.members.get(&activation.activation.source) else {
            return true;
        };
        let mut earlier = 0;
        let mut previous = None;
        for option in chosen {
            let Some(&(other_class, other_rank)) = self.members.get(&option.activation.source)
            else {
                continue;
            };
            if other_class == class && other_rank < rank {
                earlier += 1;
                if other_rank + 1 == rank {
                    previous = Some(option);
                }
            }
        }
        if earlier != rank {
            return false;
        }
        order_sensitive
            || previous.is_none_or(|previous| {
                position(available, previous) <= position(available, activation)
            })
    }
}

/// The place of an option among the options of its source.
fn position(available: &[PaymentOption], wanted: &PaymentOption) -> Option<usize> {
    available
        .iter()
        .filter(|option| option.activation.source == wanted.activation.source)
        .position(|option| option.activation == wanted.activation)
}

/// Makes one option of the options of a source that differ only in a color of
/// one mana that no requirement asks for. The first of them stays. This holds
/// only while no activation has a cost that could tell the colors apart.
pub(super) fn without_twin_colors(
    requirements: &[ManaRequirement],
    available: &[PaymentOption],
) -> Vec<PaymentOption> {
    if available
        .iter()
        .any(|option| !option.requirements.is_empty())
    {
        return available.to_vec();
    }
    let mut kept: Vec<PaymentOption> = Vec::new();
    for option in available {
        let twin = unrequested_color(requirements, option)
            && kept.iter().any(|other| {
                unrequested_color(requirements, other) && differ_only_in_color(option, other)
            });
        if !twin {
            kept.push(option.clone());
        }
    }
    kept
}

fn unrequested_color(requirements: &[ManaRequirement], option: &PaymentOption) -> bool {
    let [unit] = option.produced.as_slice() else {
        return false;
    };
    let color = match unit.kind {
        ManaKind::White => Color::White,
        ManaKind::Blue => Color::Blue,
        ManaKind::Black => Color::Black,
        ManaKind::Red => Color::Red,
        ManaKind::Green => Color::Green,
        ManaKind::Colorless => return false,
    };
    unit.amount.get() == 1
        && !requirements.iter().any(|requirement| match *requirement {
            ManaRequirement::Colored(asked, _) => asked == color,
            ManaRequirement::Hybrid(first, second, _) => first == color || second == color,
            ManaRequirement::Generic(_)
            | ManaRequirement::Colorless(_)
            | ManaRequirement::Snow(_) => false,
        })
}

fn differ_only_in_color(left: &PaymentOption, right: &PaymentOption) -> bool {
    let mut right_units = produced_signature(right);
    let left_units = produced_signature(left);
    for (unit, other) in right_units.iter_mut().zip(&left_units) {
        unit.kind = other.kind;
    }
    let mut activation = right.activation;
    activation.mana_kind = left.activation.mana_kind;
    activation == left.activation
        && left.life_loss == right.life_loss
        && left.life_cost == right.life_cost
        && left.spend_kind == right.spend_kind
        && left_units == right_units
}
