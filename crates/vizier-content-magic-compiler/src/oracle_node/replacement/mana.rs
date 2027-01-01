//! Battlefield mana replacements: the event's producer and recipient are
//! evaluated at production time, either per unit or for the whole event.
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};
use vizier_rules::RestrictionKind;

use super::{Lowered, Lowering, NodeAbility, NodeCapability, modification};
use crate::StaticControllerScope;
use crate::oracle_node::{
    filter, mana, search_quality, static_ability::NodeStaticContribution, vocabulary,
};
use vizier_content_magic::Supertype;

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement from outside the battlefield"),
        ));
    }
    let ir::ReplacementEvent::ProduceMana { by, sources } = event else {
        return Err(lowering.refuse("ReplacementEvent", event, super::gaps::event(event)));
    };
    if let [instruction] = body.instructions.as_slice()
        && let Some(ir::EventChange::SetAmount(amount)) = modification(instruction)
    {
        return multiplier(lowering, event, by.as_ref(), sources, amount);
    }
    if by.is_some() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no mana type replacement for one player"),
        ));
    }
    let [instruction] = body.instructions.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no body run as mana is produced"),
        ));
    };
    let Some(change) = modification(instruction) else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no mana replacement of this change"),
        ));
    };
    let program = if let ir::EventChange::ReplaceManaChoices(options) = change {
        if !matches!(sources, ir::ObjectFilter::Any) || options.is_empty() {
            return Err(lowering.refuse(
                "ObjectFilter",
                sources,
                NodeCapability::Engine("no mana choice replacement for only some producers"),
            ));
        }
        let mut replacements = Vec::with_capacity(options.len());
        for option in options {
            let land = filter::basic_land_type(&option.sources).ok_or_else(|| {
                lowering.refuse(
                    "ObjectFilter",
                    &option.sources,
                    NodeCapability::Engine("no mana choice replacement but by basic land type"),
                )
            })?;
            let color = vocabulary::fixed_color(&option.color)
                .filter(|color| *color != crate::ManaColor::Colorless)
                .ok_or_else(|| {
                    lowering.refuse(
                        "ManaColor",
                        &option.color,
                        NodeCapability::Engine("no mana choice replacement but of one fixed color"),
                    )
                })?;
            if replacements.iter().any(|(previous, _)| *previous == land) {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    &option.sources,
                    NodeCapability::Engine("no two mana replacements for one land type"),
                ));
            }
            replacements.push((land, color));
        }
        crate::compiler_static::ice::basic_land_mana_replacement_program(&replacements)
    } else if let ir::EventChange::AddMana(production) = change {
        if !matches!(sources, ir::ObjectFilter::CardType(CardType::Land)) {
            return Err(lowering.refuse(
                "ObjectFilter",
                sources,
                NodeCapability::Engine("no total mana replacement but for lands"),
            ));
        }
        let color = mana::one_unit(production).ok_or_else(|| {
            lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("no total mana replacement but a single unit"),
            )
        })?;
        let kind = vocabulary::mana_kind(lowering, color)?;
        super::super::mechanic_cast::restriction(
            RestrictionKind::LandTapManaUnit,
            &[crate::compiler_mana::mana_kind_tag(kind)],
        )
    } else if let ir::EventChange::ReplaceMana { units, replacement } = change {
        if !matches!(sources, ir::ObjectFilter::CardType(CardType::Land)) {
            return Err(lowering.refuse(
                "ObjectFilter",
                sources,
                NodeCapability::Engine("no mana unit replacement but for lands"),
            ));
        }
        if !matches!(units, ir::ManaUnitFilter::All) {
            return Err(lowering.refuse(
                "ManaUnitFilter",
                units,
                NodeCapability::Engine("no mana unit replacement of only some units"),
            ));
        }
        let ir::ManaUnitReplacement::Production(production) = replacement else {
            return Err(lowering.refuse(
                "ManaUnitReplacement",
                replacement,
                NodeCapability::Engine("no mana unit replacement but a fixed production"),
            ));
        };
        let color = mana::one_unit(production).ok_or_else(|| {
            lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("no mana unit replacement but one unit of one color"),
            )
        })?;
        let kind = vocabulary::mana_kind(lowering, color)?;
        super::super::mechanic_cast::restriction(
            RestrictionKind::LandManaProduction,
            &[crate::compiler_mana::mana_kind_tag(kind)],
        )
    } else {
        return Err(lowering.refuse(
            "EventChange",
            change,
            NodeCapability::Engine("no mana replacement of this change"),
        ));
    };
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: Some(NodeStaticContribution {
            value: None,
            selector: crate::compiler_static::land_selector(Vec::new(), false),
            condition: None,
            keywords: Vec::new(),
            keyword_only: false,
            material: None,
        }),
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// "It produces N times as much of that mana instead": a static rule over the
/// permanents that are tapped, those of the controller where the event names
/// that player.
fn multiplier(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    by: Option<&ir::PlayerRef>,
    sources: &ir::ObjectFilter,
    amount: &ir::Expr,
) -> Lowered<NodeAbility> {
    let factor = event_amount_factor(amount).ok_or_else(|| {
        lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Engine("no mana amount but a multiple of the produced amount"),
        )
    })?;
    let controller = match by {
        None => StaticControllerScope::Any,
        Some(ir::PlayerRef::AbilityController) => StaticControllerScope::SourceController,
        Some(_) => {
            return Err(lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("no mana multiplier for another player"),
            ));
        }
    };
    let mut selector = crate::compiler_static::land_selector(Vec::new(), false);
    selector.controller = controller;
    if search_quality::all_permanent_types(sources) {
        selector.permanent_types = Vec::new();
    } else if basic_land(sources) {
        selector.supertype = Some(Supertype::Basic);
    } else {
        return Err(lowering.refuse(
            "ObjectFilter",
            sources,
            NodeCapability::Engine("no mana multiplier but for permanents or basic lands"),
        ));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: Some(NodeStaticContribution {
            value: None,
            selector,
            condition: None,
            keywords: Vec::new(),
            keyword_only: false,
            material: None,
        }),
        effects: Vec::new(),
        zones: None,
        program: super::super::mechanic_cast::restriction(
            RestrictionKind::ManaMultiplier,
            &[i64::from(factor)],
        ),
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

fn event_amount_factor(amount: &ir::Expr) -> Option<u8> {
    let ir::Expr::Multiply(left, right) = amount else {
        return None;
    };
    let ((ir::Expr::EventAmount, ir::Expr::Constant(factor))
    | (ir::Expr::Constant(factor), ir::Expr::EventAmount)) = (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    u8::try_from(*factor).ok().filter(|factor| *factor > 1)
}

/// A basic land, named by its supertype and its card type.
fn basic_land(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::AllOf(members) if matches!(
        members.as_slice(),
        [ir::ObjectFilter::Supertype(SuperType::Basic), ir::ObjectFilter::CardType(CardType::Land)]
            | [ir::ObjectFilter::CardType(CardType::Land), ir::ObjectFilter::Supertype(SuperType::Basic)]
    ))
}
