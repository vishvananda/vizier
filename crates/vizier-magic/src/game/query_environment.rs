//! Immutable rules inputs shared by live and staged-state queries.
//! Transaction owners must retain the cost domain when borrowing a new state.
use super::cost_query_regions::CostQueryRegions;
use super::in_flight::RuleReplacementSelection;
use super::query::RulesQuery;
use crate::state::{CharacteristicRules, FlowAccessError, FlowAddress, MagicState, ObjectLocation};
use crate::{CardPack, MagicEngine};

#[derive(Clone, Copy)]
pub(in crate::game) struct RulesEnvironment<'a> {
    pub(in crate::game) pack: &'a CardPack,
    pub(in crate::game) rules: &'a CharacteristicRules,
    cost_regions: Option<&'a CostQueryRegions>,
    /// The count rules that a player ordered first, in that order.
    count_order: &'a [vizier_core::ObjectId],
    /// The events that are staged do not ask the count rules: the owner of
    /// the events did.
    counts_exempt: bool,
    /// The orders that players stated for the rules of their mills.
    mill_answers: &'a [RuleReplacementSelection],
    /// The player currently paying for a craft activation.
    pub(in crate::game) craft_activator: Option<vizier_core::PlayerId>,
}

impl<'a> RulesEnvironment<'a> {
    #[inline]
    pub(in crate::game) const fn new(
        pack: &'a CardPack,
        rules: &'a CharacteristicRules,
        cost_regions: Option<&'a CostQueryRegions>,
    ) -> Self {
        Self {
            pack,
            rules,
            cost_regions,
            count_order: &[],
            counts_exempt: false,
            mill_answers: &[],
            craft_activator: None,
        }
    }

    pub(in crate::game) const fn ordering(
        mut self,
        count_order: &'a [vizier_core::ObjectId],
    ) -> Self {
        self.count_order = count_order;
        self
    }

    pub(in crate::game) const fn answering(
        mut self,
        mill_answers: &'a [RuleReplacementSelection],
    ) -> Self {
        self.mill_answers = mill_answers;
        self
    }

    pub(in crate::game) const fn without_counts(mut self) -> Self {
        self.counts_exempt = true;
        self
    }

    pub(in crate::game) const fn count_order(self) -> &'a [vizier_core::ObjectId] {
        self.count_order
    }

    pub(in crate::game) const fn counts_exempt(self) -> bool {
        self.counts_exempt
    }

    #[inline]
    pub(in crate::game) fn query(self, state: &'a MagicState) -> RulesQuery<'a> {
        self.for_flow(state, state.active_flow_address())
            .expect("active flow invariant")
    }

    #[inline]
    pub(in crate::game) fn for_flow(
        self,
        state: &'a MagicState,
        address: FlowAddress,
    ) -> Result<RulesQuery<'a>, FlowAccessError> {
        let mut query = RulesQuery::for_flow(state, address, self.pack, self.rules)?;
        query.cost_regions = self.cost_regions;
        query.mill_answers = self.mill_answers;
        if address == state.active_flow_address() {
            query.craft_activator = self.craft_activator;
        }
        Ok(query)
    }

    /// Native ordered/random operations require the whole collection. A sparse
    /// library cannot act empty or put an observed member in an unknown slot.
    pub(in crate::game) fn require_complete_region(
        self,
        state: &'a MagicState,
        location: ObjectLocation,
    ) -> Result<(), super::EngineFault> {
        if self.cost_regions.is_none() {
            return Ok(());
        }
        super::evaluator::RuntimeQueries::objects_in_region(&self.query(state), location)
            .and_then(super::evaluator::RegionObjectKnowledge::into_members)
            .map(|_| ())
            .ok_or(super::EngineFault::ProgramEvaluation)
    }

    /// A sparse native vector is not the full target candidate set. Placement
    /// may discard a trigger only after proving that no legal target exists.
    pub(in crate::game) fn require_target_regions(
        self,
        state: &'a MagicState,
        targets: &[vizier_content_magic::TargetGroupDefinition],
        controller: vizier_core::PlayerId,
    ) -> Result<(), super::EngineFault> {
        use vizier_content_magic::{AbilityZone, TargetPredicate};
        if self.cost_regions.is_none() {
            return Ok(());
        }
        let query = self.query(state);
        for target in targets {
            if target.maximum == 0 {
                continue;
            }
            match &target.predicate {
                TargetPredicate::SourceControllerZoneCards {
                    zone: AbilityZone::Library,
                    ..
                }
                | TargetPredicate::SourceControllerZoneCardsWithColors {
                    zone: AbilityZone::Library,
                    ..
                } => self.require_complete_region(
                    state,
                    query.location(crate::state::ZoneKind::Library, Some(controller)),
                )?,
                TargetPredicate::ZoneCards {
                    zone: AbilityZone::Library,
                    ..
                }
                | TargetPredicate::TargetPlayerZoneCards {
                    zone: AbilityZone::Library,
                    ..
                } => {
                    for player in &query.active_game().player_ring {
                        self.require_complete_region(
                            state,
                            query.location(crate::state::ZoneKind::Library, Some(*player)),
                        )?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl MagicEngine {
    #[inline]
    pub(in crate::game) fn query_environment(&self) -> RulesEnvironment<'_> {
        RulesEnvironment::new(
            &self.pack,
            &self.characteristic_rules,
            self.cost_query_regions.as_deref(),
        )
        .answering(
            self.in_flight
                .as_ref()
                .map_or(&[], |cursor| cursor.rule_replacement_selections.as_slice()),
        )
    }
}
