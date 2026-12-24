//! Typed optional casting payments shared by casting mechanics.
use oracle_ir_grammar::model::ir;

use super::super::casting::components;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::cost;
use crate::{AdditionalCostExtension, AdditionalCostSpec, ManaCostExpr, ManaSymbol};

/// Lower one fixed payment without silently omitting any part. The empty mana
/// expression is the engine representation of a payment entirely in nonmana.
pub(crate) fn lower(
    lowering: &mut Lowering,
    payment: &ir::Cost,
) -> Lowered<(ManaCostExpr, Vec<AdditionalCostSpec>)> {
    let [part] = payment.parts.as_slice() else {
        return list(lowering, payment);
    };
    if let ir::CostPart::Mana(symbols) = part {
        let mana = super::declared_mana(lowering, payment, symbols)?;
        if mana
            .symbols
            .iter()
            .any(|symbol| matches!(symbol, ManaSymbol::Variable | ManaSymbol::Generic(0)))
        {
            return Err(lowering.refuse(
                "Cost",
                payment,
                NodeCapability::Slot("fixed optional casting mana"),
            ));
        }
        return Ok((mana, Vec::new()));
    }
    let additional = if let ir::CostPart::Sacrifice { objects, choose } = part {
        let mut cost = cost::lower_sacrifice(lowering, part, objects, choose.as_ref())?;
        // This is the catalog's existing cost predicate for a basic land
        // subtype; it also preserves the printed noun in rules text.
        let mut predicate = if let AdditionalCostSpec::Sacrifice(predicate) = &mut cost {
            Some(predicate)
        } else if let AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificePermanents { predicate, .. },
        ) = &mut cost
        {
            Some(predicate)
        } else {
            None
        };
        // The sacrifice payment already restricts its pool to controlled
        // permanents. Do not repeat that implicit controller in the noun.
        if let Some(crate::TargetSpecPredicate::PermanentCharacteristics { controller, .. }) =
            predicate.as_deref_mut()
        {
            *controller = crate::TargetSpecControllerRelation::Any;
        }
        if let Some(predicate) = predicate
            && let crate::TargetSpecPredicate::PermanentSubtype(name) = predicate
        {
            *predicate = crate::TargetSpecPredicate::PermanentCharacteristics {
                required_types: Vec::new(),
                required_colors: Vec::new(),
                required_subtypes: vec![name.clone()],
                required_keywords: Vec::new(),
                required_supertypes: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: crate::TargetSpecControllerRelation::Any,
                owner: crate::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            };
        }
        cost
    } else if let ir::CostPart::Life(amount) = part {
        cost::lower_life(lowering, part, amount)?
    } else if let ir::CostPart::Move {
        selections,
        destination,
    } = part
    {
        let Some((ir::ObjectFilter::Any, count)) = cost::graveyard_exile(selections, destination)
        else {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Slot("optional casting exile"),
            ));
        };
        AdditionalCostSpec::Extension(AdditionalCostExtension::ExileCardsFromYourGraveyard {
            count,
            card_types: Vec::new(),
            exclude_source: false,
        })
    } else {
        return list(lowering, payment);
    };
    Ok((
        ManaCostExpr {
            symbols: Vec::new(),
        },
        vec![additional],
    ))
}

/// A list without mana lowers part by part, with the readers that spell costs
/// use, when one payment can fill it.
fn list(
    lowering: &mut Lowering,
    payment: &ir::Cost,
) -> Lowered<(ManaCostExpr, Vec<AdditionalCostSpec>)> {
    let mut costs = Vec::new();
    for part in &payment.parts {
        if let ir::CostPart::Discard {
            count,
            filter,
            random: true,
        } = part
        {
            costs.push(cost::lower_discard(lowering, part, count, filter, true)?);
        } else if let Some(mut lowered) = components::lower(lowering, part)? {
            costs.append(&mut lowered);
        } else if matches!(part, ir::CostPart::PlayerAction { .. }) {
            // The payer makes a choice that the payment then reads.
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Engine("a choice made as a part of an optional additional cost"),
            ));
        } else {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Engine("an optional additional cost with a part of this kind"),
            ));
        }
    }
    if costs.is_empty() {
        return Err(lowering.refuse(
            "Cost",
            payment,
            NodeCapability::Engine("an optional additional cost with a part of this kind"),
        ));
    }
    if !components::combinable(&costs) {
        return Err(lowering.refuse("Cost", payment, components::UNPAYABLE_LIST));
    }
    Ok((
        ManaCostExpr {
            symbols: Vec::new(),
        },
        costs,
    ))
}

/// Splice also permits a fixed return of controlled permanents or a
/// payment in which a single opponent gains life.
pub(super) fn splice(
    lowering: &mut Lowering,
    payment: &ir::Cost,
) -> Lowered<(ManaCostExpr, Vec<AdditionalCostSpec>)> {
    let additional = match payment.parts.as_slice() {
        [
            part @ ir::CostPart::Move {
                selections,
                destination: destination @ ir::MovementDestination::OwnersHand(_),
            },
        ] => cost::activation_move(lowering, part, selections, destination)?,
        _ => return lower(lowering, payment),
    };
    Ok((
        ManaCostExpr {
            symbols: Vec::new(),
        },
        vec![additional],
    ))
}
