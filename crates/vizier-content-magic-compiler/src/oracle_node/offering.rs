//! "Fox offering" (rule 702.48): cast the card at instant speed by sacrificing
//! a permanent of the quality, and pay the difference in mana cost. The
//! declaration names the sacrifice; the engine reads the card's mana cost.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::activation::{self, NodeActivation};
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::frame::{NodeAbility, NodeActivated, NodeBody};
use super::{mechanic_cast, vocabulary};
use crate::{
    AbilityZone, AdditionalCostSpec, PermanentType, TargetSpecControllerRelation,
    TargetSpecOwnerRelation, TargetSpecPredicate,
};

/// The quality as one type or one subtype of a permanent.
fn quality(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<(Vec<PermanentType>, Vec<String>)> {
    let found = if let ir::ObjectFilter::CardType(kind) = filter {
        vocabulary::permanent_type(kind).map(|kind| (vec![kind], Vec::new()))
    } else if let ir::ObjectFilter::Subtype(subtype) = filter {
        vocabulary::permanent_subtype_name(subtype).map(|name| (Vec::new(), vec![name.to_owned()]))
    } else {
        None
    };
    found.ok_or_else(|| {
        lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("an offering of another quality"),
        )
    })
}

pub(super) fn lower(lowering: &mut Lowering, filter: &ir::ObjectFilter) -> Lowered<NodeAbility> {
    let (required_types, required_subtypes) = quality(lowering, filter)?;
    let none = ir::Cost { parts: Vec::new() };
    let mut declared: NodeActivation =
        activation::cost_with_variable_mana(lowering, &none, false, false, false)?;
    declared.zones = Some(vec![AbilityZone::Hand]);
    declared
        .additional_costs
        .push(AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_supertypes: Vec::new(),
                required_subtypes,
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: TargetSpecControllerRelation::SourceController,
                owner: TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            },
        ));
    Ok(mechanic_cast::cast(
        "Offering",
        vec![NodeAbility::Activated(NodeActivated {
            equip: false,
            activation: declared,
            body: NodeBody::from_program(
                Emitter::default().finish(vizier_rules::ProgramKind::Resolution),
            ),
            mana_ability: false,
            keyword: None,
        })],
    ))
}
