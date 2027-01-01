//! Predicates of one color, type or subtype.

use oracle_ir_grammar::model::ir;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::vocabulary;
use super::super::{objects, player_types};
use super::{Filter, Input, Inputs, gaps};
use vizier_content_magic::ColorSet;
use vizier_rules::{ObjectPredicate, SelectorKind};

/// "The color that its controller chose".
pub(super) fn chosen_color_of_controller(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    Ok({
        let Some(answers) = scope.chosen_colors else {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine(gaps::gap(filter)),
            ));
        };
        let permanents = objects::select_region(
            lowering,
            scope,
            objects::Region::Battlefield,
            Filter::default(),
        )?;
        let matches = player_types::matching(
            scope,
            permanents,
            answers,
            SelectorKind::ObjectsWithControllersChosenColor,
        );
        ObjectPredicate::InSet {
            input: inputs.index(Input::Register(matches)),
        }
    })
}

/// A subtype that the engine names.
pub(super) fn subtype_predicate(
    lowering: &mut Lowering,
    inputs: &mut Inputs,
    subtype: &oracle_ir_grammar::model::mtg_types::SubType,
) -> Lowered<ObjectPredicate> {
    Ok({
        let name = lowering.field("Subtype", |lowering| {
            let name = if inputs.reads.card_subtypes {
                vocabulary::spell_subtype_name(subtype)
            } else {
                vocabulary::permanent_subtype_name(subtype)
            };
            name.ok_or_else(|| {
                lowering.refuse("SubType", subtype, vocabulary::unnamed_subtype(subtype))
            })
        })?;
        ObjectPredicate::Subtype(inputs.index(Input::Subtype(name.to_owned())))
    })
}

/// A color, or colorless.
pub(super) fn color_predicate(
    lowering: &mut Lowering,
    color: &ir::ManaColor,
) -> Lowered<ObjectPredicate> {
    Ok({
        match lowering.field("Color", |lowering| vocabulary::color(lowering, color))? {
            Some(color) => {
                let mut colors = ColorSet::default();
                colors.insert(color);
                ObjectPredicate::Colors(colors.bits())
            }
            None => ObjectPredicate::Colorless,
        }
    })
}

/// A card type with a runtime type bit.
pub(super) fn card_type_predicate(
    lowering: &mut Lowering,
    card_type: &oracle_ir_grammar::model::mtg_types::CardType,
) -> Lowered<ObjectPredicate> {
    Ok({
        let card_type = vocabulary::card_type(card_type).ok_or_else(|| {
            lowering.refuse(
                "CardType",
                card_type,
                NodeCapability::Engine("a card type without a runtime type bit"),
            )
        })?;
        ObjectPredicate::CardTypes(card_type.runtime_bit())
    })
}
