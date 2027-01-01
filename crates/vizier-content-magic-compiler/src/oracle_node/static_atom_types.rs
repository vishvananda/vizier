//! The type atoms of a static selector.

use oracle_ir_grammar::model::ir;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::vocabulary;
use crate::StaticObjectRelation;

impl super::Atoms {
    /// A required or an excluded card type.
    pub(super) fn add_card_type(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
        card_type: &oracle_ir_grammar::model::mtg_types::CardType,
        negated: bool,
    ) -> Lowered<()> {
        let repeated = |lowering: &mut Lowering| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("static selector with two atoms of one kind"),
            )
        };
        let Some(kind) = vocabulary::permanent_type(card_type) else {
            return Err(lowering.refuse("CardType", card_type, NodeCapability::Slot("card type")));
        };
        // Each positive atom in AllOf is required. A negative atom
        // excludes its type even if another listed type is present.
        if negated {
            if self.types.contains(&kind) {
                return Err(repeated(lowering));
            }
            if !self.excluded_types.contains(&kind) {
                self.excluded_types.push(kind);
            }
        } else {
            if self.type_union {
                return Err(repeated(lowering));
            }
            if self.excluded_types.contains(&kind) {
                return Err(repeated(lowering));
            }
            if !self.types.contains(&kind) {
                self.types.push(kind);
            }
            if self.types.len() > 1 {
                self.type_match = crate::StaticTypeMatch::All;
            }
        }
        Ok(())
    }

    /// The creature type that the source chose as it entered.
    pub(super) fn add_chosen_creature_type(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
    ) -> Lowered<()> {
        let repeated = |lowering: &mut Lowering| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("static selector with two atoms of one kind"),
            )
        };
        if lowering.single_entry_value() != Some(crate::EntryValueKind::CreatureType)
            && lowering.entry_value
                != Some(super::super::replacement::EntryChoice::CreatureTypeAndColor)
        {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Binding("entry creature type"),
            ));
        }
        if self
            .relation
            .replace(StaticObjectRelation::ChosenCreatureType)
            .is_some()
        {
            return Err(repeated(lowering));
        }
        Ok(())
    }
}
