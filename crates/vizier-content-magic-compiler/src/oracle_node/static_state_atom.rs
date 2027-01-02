//! The state atoms of a static ability's affected set. An attachment state is
//! a relation of the selector; another settled state filters it.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::StaticObjectFilter;
use vizier_rules::ObjectStateFact;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::filter::Reads;
use super::super::filter_state;
use super::{Atoms, StaticObjectRelation};

impl Atoms {
    pub(super) fn add_state(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
        state: ir::ObjectState,
    ) -> Lowered<()> {
        // A static ability affects permanents, which keep no cast record.
        let fact = filter_state::lower(lowering, filter, state, Reads::default())?;
        let repeated = match fact {
            ObjectStateFact::Enchanted => self
                .relation
                .replace(StaticObjectRelation::EnchantedByAnyAura)
                .is_some(),
            ObjectStateFact::Equipped => self
                .relation
                .replace(StaticObjectRelation::EquippedByAnyEquipment)
                .is_some(),
            ObjectStateFact::Commander
            | ObjectStateFact::FaceDown
            | ObjectStateFact::Blocked
            | ObjectStateFact::Unblocked
            | ObjectStateFact::Suspected
            | ObjectStateFact::Harnessed
            | ObjectStateFact::Prepared
            | ObjectStateFact::Renowned
            | ObjectStateFact::Monstrous
            | ObjectStateFact::Saddled
            | ObjectStateFact::RingBearer
            // Only a rule reads these, and admission checks that.
            | ObjectStateFact::Goaded
            | ObjectStateFact::PowerBelowToughness
            | ObjectStateFact::PowerEqualsToughness
            | ObjectStateFact::PowerAboveBase
            | ObjectStateFact::PowerDiffersFromBase
            // Only a rule or a layer-7 modifier reads this, and admission
            // checks that.
            | ObjectStateFact::NoAbilities => self
                .object_filter
                .replace(StaticObjectFilter::State(fact))
                .is_some(),
            // No object state names this fact, so no selector reaches it.
            ObjectStateFact::LandCouldProduceColorless
            | ObjectStateFact::Nameless
            | ObjectStateFact::EnteredThisTurn
            | ObjectStateFact::AttackedThisTurn
            | ObjectStateFact::TurnedFaceUpThisTurn
            | ObjectStateFact::WasDealtDamageThisTurn
            | ObjectStateFact::WasDealtNoncombatDamageThisTurn
            | ObjectStateFact::DealtDamageThisTurn
            | ObjectStateFact::HasDealtDamage
            | ObjectStateFact::PutIntoGraveyardThisTurn
            | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
            | ObjectStateFact::MilledThisTurn
            | ObjectStateFact::DiscardedThisTurn
            | ObjectStateFact::OnBattlefield
            | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
            | ObjectStateFact::AttackingAlone
            | ObjectStateFact::Kicked
            | ObjectStateFact::KickedTwice
            | ObjectStateFact::Warped
            | ObjectStateFact::Bargained
            | ObjectStateFact::SpectaclePaid
            | ObjectStateFact::TeamworkPaid
            | ObjectStateFact::SurgePaid
            | ObjectStateFact::SneakPaid
            | ObjectStateFact::EmergePaid
            | ObjectStateFact::MadnessPaid
            | ObjectStateFact::ProwlPaid
            | ObjectStateFact::WebSlingingPaid
            | ObjectStateFact::AlternativeCostPaid
            | ObjectStateFact::Foretold
            | ObjectStateFact::KickedWithFirst
            | ObjectStateFact::KickedWithSecond
            | ObjectStateFact::Escaped
            | ObjectStateFact::HasAdventure
            | ObjectStateFact::ControlledSinceTurnBegan
            | ObjectStateFact::OneTarget
            | ObjectStateFact::Damaged => {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Engine("predicate in a static selector"),
                ));
            }
            // Layer 6 cannot select by a fact that a later layer sets.
            ObjectStateFact::Suspended => {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Engine(
                        "static selector that reads a fact which a later layer sets",
                    ),
                ));
            }
        };
        if repeated {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("static selector with two atoms of one kind"),
            ));
        }
        Ok(())
    }

    /// A union whose branches each name subtypes and, apart from them, the
    /// same atoms: "Goblins you control and Elementals you control". It is
    /// those atoms with either subtype. A branch that differs in anything
    /// else is refused, because one selector cannot state it.
    pub(super) fn add_distributed_union(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
        filters: &[ir::ObjectFilter],
    ) -> Lowered<()> {
        let refused = |lowering: &mut Lowering| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("static selector union of these parts"),
            )
        };
        let mut shared: Option<Self> = None;
        let mut names = Vec::new();
        for part in filters {
            let mut branch = Self::default();
            lowering.field("AnyOf", |lowering| branch.add(lowering, part, false))?;
            let subtypes = std::mem::take(&mut branch.subtypes);
            if subtypes.is_empty() || shared.as_ref().is_some_and(|shared| *shared != branch) {
                return Err(refused(lowering));
            }
            names.extend(subtypes);
            shared = Some(branch);
        }
        // Every branch has the same other atoms, so the first states them.
        if let Some(ir::ObjectFilter::AllOf(members)) = filters.first() {
            for member in members {
                if !names_subtypes(member) {
                    self.add(lowering, member, false)?;
                }
            }
        }
        if !self.subtypes.is_empty() {
            return Err(refused(lowering));
        }
        let mut seen = std::collections::BTreeSet::new();
        names.retain(|name| seen.insert(*name));
        self.subtypes = names;
        Ok(())
    }
}

fn names_subtypes(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AnyOf(members) = filter {
        return members
            .iter()
            .all(|member| matches!(member, ir::ObjectFilter::Subtype(_)));
    }
    matches!(filter, ir::ObjectFilter::Subtype(_))
}
