//! Profile-certified source symmetry for an explicitly incomplete bot policy.
//!
//! This does not change legal actions or identify complete private states. A
//! caller may retain one source from each group for this decision only, must
//! report any omission, and must regroup after every production transition.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CardDefId;

use super::simulation_actions::{Context, context_actions};
use super::{
    HypotheticalPosition, MAX_SIMULATION_ACTIONS, SimulationAction, SimulationActionKind,
    SimulationError, SimulationProfileId,
};
use crate::state::{ManaExpiry, ManaKind};
use crate::{
    AnalysisHandle, AnalysisPermanentFacts, ManaAbilityActivation, VisiblePermanent,
    VisiblePermanentDefinition,
};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct SourceFacts {
    permanent: AnalysisPermanentFacts,
    controlled_since_turn_start: bool,
    ordinal: u32,
    option: Option<crate::state::ManaPick>,
    output: ManaKind,
}

/// Typed payment facts for optional bot ordering or pruning. They are copied
/// from the production payment projection and fixed-source mana owner.
pub struct SimulationBasicPaymentOptions {
    pub remaining: Vec<crate::VisibleManaRequirement>,
    /// Includes singleton groups. Every action belongs to the supplied prefix.
    pub groups: Vec<SimulationBasicPaymentGroup>,
}

pub struct SimulationBasicPaymentGroup {
    pub actions: Vec<SimulationAction>,
    pub output: ManaKind,
}

impl HypotheticalPosition {
    /// Groups interchangeable fixed basic-land choices from a bounded supplied
    /// action prefix. Every returned group contains at least two distinct exact
    /// supplied actions, in canonical action order; groups are disjoint.
    ///
    /// The current admitted profile excludes consumers of basic-land identity
    /// other than the retained visible facts. Different printed definitions,
    /// colors and activation options never share a group; public readiness
    /// separates two sources only while they are creatures, the one thing
    /// it changes for a {T} ability.
    /// Existing staged source order is neither changed nor normalized. Selecting
    /// one representative leaves the remaining copies available at the next
    /// decision, including for repeated colored requirements.
    ///
    /// This is a policy capability, not a transposition/value-equivalence key.
    /// A policy that omits actions must mark its result incomplete, and cannot
    /// treat a filtered singleton as a forced production continuation. The
    /// ordinary `legal_actions` API retains every source choice.
    ///
    /// # Errors
    /// Rejects an oversized input, duplicates, or actions not offered at the
    /// current payment decision. Uncertified profiles return no groups.
    pub fn basic_payment_source_groups(
        &self,
        candidates: &[SimulationAction],
    ) -> Result<Vec<Vec<SimulationAction>>, SimulationError> {
        Ok(self
            .basic_payment_options(candidates)?
            .into_iter()
            .flat_map(|options| options.groups)
            .filter(|group| group.actions.len() > 1)
            .map(|group| group.actions)
            .collect())
    }

    /// Exposes typed remaining requirements and ordinary fixed basic sources.
    /// This offers no payment plan and never omits or reorders a legal action.
    /// Uncertified or non-payment positions return no policy facts.
    ///
    /// # Errors
    /// Rejects oversized, duplicate, foreign or stale offered-action prefixes.
    pub fn basic_payment_options(
        &self,
        candidates: &[SimulationAction],
    ) -> Result<Option<SimulationBasicPaymentOptions>, SimulationError> {
        if candidates.len() > MAX_SIMULATION_ACTIONS {
            return Err(SimulationError::InvalidAction);
        }
        if !certified(self) {
            return Ok(None);
        }
        let player = self.actor();
        let context = Context::new(self, player)?;
        let Some(payment) = &context.view.payment else {
            return if candidates
                .iter()
                .any(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            {
                Err(SimulationError::InvalidAction)
            } else {
                Ok(None)
            };
        };
        let offered = context_actions(&context, player, MAX_SIMULATION_ACTIONS)?
            .actions
            .into_iter()
            .collect::<BTreeSet<_>>();
        let mut seen = BTreeSet::new();
        let mut admitted = BTreeMap::new();
        let battlefield = context
            .view
            .battlefield
            .iter()
            .map(|card| Ok((context.handle(card.handle)?, card)))
            .collect::<Result<BTreeMap<_, _>, SimulationError>>()?;
        let mut groups: BTreeMap<SourceFacts, Vec<SimulationAction>> = BTreeMap::new();
        for action in candidates {
            if !seen.insert(action) || !offered.contains(action) {
                return Err(SimulationError::InvalidAction);
            }
            if let Some(facts) = source_facts(self, &context, action, &mut admitted, &battlefield)?
            {
                groups.entry(facts).or_default().push(action.clone());
            }
        }
        let mut result = groups
            .into_iter()
            .map(|(facts, mut actions)| {
                actions.sort();
                SimulationBasicPaymentGroup {
                    actions,
                    output: facts.output,
                }
            })
            .collect::<Vec<_>>();
        result.sort_by(|left, right| left.actions.cmp(&right.actions));
        Ok(Some(SimulationBasicPaymentOptions {
            remaining: payment.remaining.clone(),
            groups: result,
        }))
    }

    /// Internal fast path for `payment_choices` when `context` and `candidates`
    /// were already derived from `legal_actions` at this payment prompt.
    pub(super) fn basic_payment_options_in_context(
        &self,
        context: &Context,
        candidates: &[SimulationAction],
    ) -> Result<Option<SimulationBasicPaymentOptions>, SimulationError> {
        if candidates.len() > MAX_SIMULATION_ACTIONS {
            return Err(SimulationError::InvalidAction);
        }
        if !certified(self) {
            return Ok(None);
        }
        let Some(payment) = &context.view.payment else {
            return Ok(None);
        };
        let mut admitted = BTreeMap::new();
        let battlefield = context.battlefield_by_handle()?;
        let mut groups: BTreeMap<SourceFacts, Vec<SimulationAction>> = BTreeMap::new();
        for action in candidates {
            if let Some(facts) = source_facts(self, context, action, &mut admitted, &battlefield)? {
                groups.entry(facts).or_default().push(action.clone());
            }
        }
        let mut result = groups
            .into_iter()
            .map(|(facts, mut actions)| {
                actions.sort();
                SimulationBasicPaymentGroup {
                    actions,
                    output: facts.output,
                }
            })
            .collect::<Vec<_>>();
        result.sort_by(|left, right| left.actions.cmp(&right.actions));
        Ok(Some(SimulationBasicPaymentOptions {
            remaining: payment.remaining.clone(),
            groups: result,
        }))
    }

    /// Assigns each candidate in `candidates` its certified basic-land
    /// equivalence group index (`0..group_count`), or `None` for non-basic or
    /// uncertified sources. Computed once at the root of a simple mana payment
    /// walk so recursive staging steps need only a bitmask.
    pub(super) fn basic_payment_source_group_ids(
        &self,
        context: &Context,
        candidates: &[SimulationAction],
    ) -> Result<(Vec<Option<usize>>, usize), SimulationError> {
        if !certified(self) || context.view.payment.is_none() {
            return Ok((vec![None; candidates.len()], 0));
        }
        self.basic_payment_source_group_ids_in_context(context, candidates)
    }

    /// Assigns certified basic-land equivalence group indices directly from
    /// `context` without requiring an open payment view (for analytical
    /// priority-window payment planning).
    pub(super) fn basic_payment_source_group_ids_in_context(
        &self,
        context: &Context,
        candidates: &[SimulationAction],
    ) -> Result<(Vec<Option<usize>>, usize), SimulationError> {
        if !certified(self) {
            return Ok((vec![None; candidates.len()], 0));
        }
        let mut admitted = BTreeMap::new();
        let battlefield = context.battlefield_by_handle()?;
        let mut fact_to_id: BTreeMap<SourceFacts, usize> = BTreeMap::new();
        let mut ids = Vec::with_capacity(candidates.len());
        for action in candidates {
            let id = if let Some(facts) =
                source_facts(self, context, action, &mut admitted, &battlefield)?
            {
                let next = fact_to_id.len();
                Some(*fact_to_id.entry(facts).or_insert(next))
            } else {
                None
            };
            ids.push(id);
        }
        Ok((ids, fact_to_id.len()))
    }
}

impl HypotheticalPosition {
    /// Whether `source` is a certified fixed basic source: an untapped land
    /// whose only ability taps for one unrestricted unit of a fixed color.
    ///
    /// # Errors
    /// Rejects a source outside the context's bindings.
    /// Whether the mana activation is a basic source's fixed output, which
    /// a payment prompt names in its own terms. `battlefield` is the view's
    /// battlefield by handle, from [`Context::battlefield_by_handle`], built
    /// once for every activation a decision asks about.
    pub(super) fn fixed_basic_source(
        &self,
        context: &Context,
        battlefield: &BTreeMap<AnalysisHandle, &VisiblePermanent>,
        source: AnalysisHandle,
        ordinal: u32,
        mana: Option<crate::state::ManaPick>,
    ) -> Result<bool, SimulationError> {
        if !certified(self) {
            return Ok(false);
        }
        let action = SimulationAction {
            player: context.view.viewer,
            kind: SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            },
        };
        let mut admitted = BTreeMap::new();
        Ok(source_facts(self, context, &action, &mut admitted, battlefield)?.is_some())
    }
}

impl Context {
    /// The viewer's own hand by analysis handle: each card's definition and
    /// owner, which are all a card in hand is to the rules.
    ///
    /// # Errors
    /// Fails when a card has no handle in this context.
    pub(super) fn own_hand_by_handle(
        &self,
    ) -> Result<BTreeMap<AnalysisHandle, (CardDefId, vizier_core::PlayerId)>, SimulationError> {
        self.view
            .zones
            .iter()
            .filter(|zone| {
                zone.kind == crate::state::ZoneKind::Hand && zone.owner == Some(self.view.viewer)
            })
            .flat_map(|zone| &zone.cards)
            .map(|card| Ok((self.handle(card.handle)?, (card.definition, card.owner))))
            .collect()
    }

    /// The view's battlefield by analysis handle.
    ///
    /// # Errors
    /// Fails when a permanent has no handle in this context.
    pub(super) fn battlefield_by_handle(
        &self,
    ) -> Result<BTreeMap<AnalysisHandle, &VisiblePermanent>, SimulationError> {
        self.view
            .battlefield
            .iter()
            .map(|card| Ok((self.handle(card.handle)?, card)))
            .collect()
    }
}

pub(super) fn certified(position: &HypotheticalPosition) -> bool {
    position.planning_certified
        && position.semantic_pending.is_none()
        && match position.profile {
            SimulationProfileId::PrintedCombatV1
            | SimulationProfileId::DeclaredPrintedCombatV1
            | SimulationProfileId::DeclaredTapDamageV1
            | SimulationProfileId::DeclaredTargetedSpellsV1 => true,
            SimulationProfileId::Unsupported => false,
        }
}

fn source_facts(
    position: &HypotheticalPosition,
    context: &Context,
    action: &SimulationAction,
    admitted: &mut BTreeMap<CardDefId, bool>,
    battlefield: &BTreeMap<AnalysisHandle, &VisiblePermanent>,
) -> Result<Option<SourceFacts>, SimulationError> {
    let SimulationActionKind::PaySource {
        source,
        ordinal,
        mana,
        accepted: None,
        sacrifice: None,
        counters_removed: None,
    } = action.kind
    else {
        return Ok(None);
    };
    let object = context.object(source)?;
    if !position
        .engine
        .optional_triggered_mana_selections(ManaAbilityActivation {
            source: object,
            ability_ordinal: ordinal,
            mana_kind: mana,
            sacrifice: None,
            counters_removed: None,
        })
        .map_err(SimulationError::RulesFault)?
        .is_empty()
    {
        return Ok(None);
    }
    let card = battlefield
        .get(&source)
        .copied()
        .ok_or(SimulationError::InvalidAction)?;
    let VisiblePermanentDefinition::Card(definition) = card.definition else {
        return Ok(None);
    };
    if card.tapped || card.face_down {
        return Ok(None);
    }
    let pack = &position.engine.pack;
    let basic = admitted.entry(definition).or_insert_with(|| {
        // These profiles already admitted Basic/normal/single-face land types.
        // Recheck the local cost/output contract once per encountered definition,
        // without a catalog scan or any dependence on the sampled hidden cards.
        pack.is_land(definition)
            && !pack.is_creature(definition)
            && super::super::pool_mechanics::basic_mana_only(pack, definition)
            && super::profile::unit_mana_only(pack, definition)
    });
    if !*basic {
        return Ok(None);
    }
    let Some(unit) = position.engine.mana_unit(ManaAbilityActivation {
        source: object,
        ability_ordinal: ordinal,
        mana_kind: mana,
        sacrifice: None,
        counters_removed: None,
    }) else {
        return Ok(None);
    };
    if unit.amount.get() != 1
        || unit.is_restricted()
        || !unit.riders.is_empty()
        || unit.snow
        || unit.expires != ManaExpiry::Step
    {
        return Ok(None);
    }
    let permanent = position
        .engine
        .analysis_permanent_fact(object, card)
        .ok_or(SimulationError::InvalidAction)?;
    if permanent.phased_out {
        return Ok(None);
    }
    // Whether a permanent has been controlled since its controller's turn
    // began matters to a creature, which cannot use a {T} ability before
    // then (CR 302.6), and to nothing else a land tapping for mana does. Two
    // basic lands, one played this turn, are the same source; keeping them
    // apart doubled every payment the turn a second land came down, and the
    // doubling lasted until the controller's next turn. A land made a
    // creature later in the line would care which copy was left untapped,
    // which this gives up.
    let creature = position
        .engine
        .pack
        .creature_type()
        .is_some_and(|creature| {
            position
                .engine
                .current_characteristics_shared(object)
                .is_ok_and(|current| current.type_line.card_types.contains(&creature))
        });
    Ok(Some(SourceFacts {
        permanent,
        controlled_since_turn_start: creature
            && position
                .engine
                .rules_query()
                .continuously_controlled_since_controllers_turn(object, card.controller),
        ordinal,
        option: mana,
        output: unit.kind,
    }))
}
