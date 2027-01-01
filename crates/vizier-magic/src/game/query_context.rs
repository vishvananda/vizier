use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use crate::CardPack;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, CharacteristicError, CharacteristicQuery, CharacteristicRules,
    CurrentCharacteristics, FlowAccessError, FlowAddress, FlowContext, GameFlowState,
    GameInstanceState, LastKnownId, LastKnownState, MagicState, ObjectLocation, ObjectReference,
    ObjectRole, ObjectState, PlayerState, RelationEndpoint, RelationKind, TargetRef,
    TextWordSubstitution, Timestamp, TurnId, ZoneKind, derive_before_power_toughness,
    derive_characteristics, derive_controller, derive_controller_since, derive_for_guard,
};

/// All legal last replacements of the produced type, and (only for a
/// replacement of the whole event) the resulting amounts in ascending order.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::game) struct LandTapReplacements {
    pub(in crate::game) kinds: Vec<crate::state::ManaKind>,
    pub(in crate::game) amounts: Option<std::sync::Arc<[i64]>>,
}

impl LandTapReplacements {
    pub(in crate::game) fn picks(&self) -> Vec<crate::state::ManaPick> {
        use crate::state::ManaPick;
        let amounts = self.amounts.as_deref().unwrap_or_default();
        if amounts.len() <= 1 {
            if self.kinds.len() == 1 {
                return Vec::new();
            }
            return self.kinds.iter().copied().map(ManaPick::Kind).collect();
        }
        self.kinds
            .iter()
            .flat_map(|&kind| {
                (0..amounts.len()).map(move |index| ManaPick::Replacement {
                    kind,
                    amount_index: u8::try_from(index).expect("bounded replacement outcomes"),
                })
            })
            .collect()
    }
}

/// A multiplier ordered before the last amount replacement has no effect.
/// Each remaining multiplier applies once. Keep only distinct products, never
/// the permutations of effects. The wire index permits at most 256 outcomes.
fn include_multiplier(amounts: &mut BTreeSet<i64>, factor: u8) -> Result<(), EngineFault> {
    let mut next = BTreeSet::new();
    for amount in amounts.iter() {
        let amount = amount
            .checked_mul(i64::from(factor))
            .ok_or(EngineFault::ManaAbilityEffect)?;
        if !amounts.contains(&amount) {
            next.insert(amount);
            if amounts.len() + next.len() > usize::from(u8::MAX) + 1 {
                return Err(EngineFault::ManaAbilityEffect);
            }
        }
    }
    amounts.append(&mut next);
    Ok(())
}

#[test]
fn whole_tap_multipliers_are_distinct_bounded_and_checked() {
    let mut amounts = BTreeSet::from([1]);
    for factor in [3, 2, 2] {
        include_multiplier(&mut amounts, factor).unwrap();
    }
    assert_eq!(amounts, BTreeSet::from([1, 2, 3, 4, 6, 12]));
    let mut amounts = BTreeSet::from([1]);
    for factor in [2, 3, 5, 7, 11, 13, 17, 19] {
        include_multiplier(&mut amounts, factor).unwrap();
    }
    assert_eq!(amounts.len(), 256);
    assert!(include_multiplier(&mut amounts, 23).is_err());
    assert_eq!(amounts.len(), 256);
    assert!(include_multiplier(&mut BTreeSet::from([i64::MAX]), 2).is_err());
}

/// Read-only rules queries expose one game/flow and immutable definitions.
/// Only this adapter can access match storage for scoped characteristic queries.
#[derive(Clone, Copy)]
pub(in crate::game) struct RulesQuery<'a> {
    state: &'a MagicState,
    context: FlowContext<'a>,
    pub(in crate::game) pack: &'a CardPack,
    pub(in crate::game) characteristic_rules: &'a CharacteristicRules,
    pub(in crate::game) cost_regions: Option<&'a crate::game::cost_query_regions::CostQueryRegions>,
    /// The orders that players stated for the rules of their mills, while the
    /// resolving instruction is read again with the answers.
    pub(in crate::game) mill_answers: &'a [crate::game::in_flight::RuleReplacementSelection],
    /// The player paying for craft in this zone-change boundary, if any.
    pub(in crate::game) craft_activator: Option<PlayerId>,
    /// Set while the guard of a static ability is read: the text changes of
    /// its source. Every characteristic then stops before layer 6, so the
    /// guard cannot depend on what it guards.
    guard: Option<&'a [TextWordSubstitution]>,
    /// Set for a guard that the engine asks only at a declaration, which
    /// reads characteristics after every layer.
    declared: bool,
    /// The guard reads the keywords for a value of layer 7.
    counting: bool,
    /// Set while the cost of this spell is counted. The spell has left the
    /// zone that it is cast from (rule 601.2a), but the engine moves it only
    /// as the casting completes, so no zone lists it for the count.
    announced_spell: Option<ObjectId>,
    /// Set while the number of counters that a permanent enters with is read.
    /// The spell that becomes it is still resolving, and its payment is the
    /// one that the number asks for (rules 601.2h and 614.12).
    entering_spell: Option<ObjectId>,
    /// The payment of the activated ability whose program is read before the
    /// flow names it as the resolving one (rule 602.2b).
    activation_payment: Option<&'a crate::state::PaymentRecord>,
    /// Set while the triggers of this spell's cast are collected. The
    /// records that awaited the spell are bound only when the collection
    /// commits, but their abilities are the spell's already (rule 601.2i).
    cast_spell: Option<ObjectId>,
}

#[path = "query_ability_instances.rs"]
mod ability_instances;

#[path = "entering_abilities.rs"]
mod entering_abilities;

#[path = "query_entry_characteristics.rs"]
mod entry_characteristics;

#[path = "query_entry_permanent_threshold.rs"]
mod entry_permanent_threshold;

#[path = "query_context_static_guard.rs"]
mod static_guard;

#[path = "query_context_echo.rs"]
pub(in crate::game) mod echo;

impl<'a> From<&'a MagicEngine> for RulesQuery<'a> {
    #[inline]
    fn from(engine: &'a MagicEngine) -> Self {
        Self::for_engine_flow(engine, engine.state.active_flow_address())
            .expect("active flow invariant")
    }
}

impl<'a> From<&RulesQuery<'a>> for RulesQuery<'a> {
    #[inline]
    fn from(query: &RulesQuery<'a>) -> Self {
        *query
    }
}

impl MagicEngine {
    #[inline]
    pub(in crate::game) fn characteristic_query(&self) -> ScopedCharacteristicQuery<'_> {
        self.rules_query()
            .characteristic_query(self.execution_mode == crate::ExecutionMode::Checked)
    }

    #[inline]
    pub(in crate::game) fn rules_query(&self) -> RulesQuery<'_> {
        self.into()
    }
}

impl<'a> RulesQuery<'a> {
    #[inline]
    pub(in crate::game) fn has_stable_battlefield(&self) -> bool {
        self.state.has_stable_battlefield(
            self.address().game,
            self.pack.catalog(),
            self.characteristic_rules,
        )
    }

    #[inline]
    pub(in crate::game) fn has_observer_free_battlefield(&self) -> bool {
        self.state.has_observer_free_battlefield(
            self.address().game,
            self.pack.catalog(),
            self.characteristic_rules,
        )
    }

    #[inline]
    pub(in crate::game) fn has_static_free_battlefield(&self) -> bool {
        self.state.has_static_free_battlefield(
            self.address().game,
            self.pack.catalog(),
            self.characteristic_rules,
        )
    }

    /// Returns the printed face and object state of a plain, face-up,
    /// single-face, non-copy object without counters or characteristic-bearing
    /// designations on a static-free battlefield. Guarantees that type line,
    /// colors, printed keywords, abilities, and controller are unmodified by
    /// continuous effects (at most Layer-7 P/T anthems or P/T effects apply).
    #[inline]
    pub(in crate::game) fn plain_static_free_face(
        &self,
        object: ObjectId,
    ) -> Option<(
        &'a vizier_content_magic::FaceDefinition,
        &'a crate::state::ObjectState,
    )> {
        if !self.has_static_free_battlefield() || !self.state.relations().is_empty() {
            return None;
        }
        let state = self.state.objects().get(object)?;
        if state.game != self.address().game
            || !state.counters.is_empty()
            || state
                .designations
                .iter()
                .any(|d| !self.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        if matches!(&state.role, crate::state::ObjectRole::Permanent(p) if p.phased_out) {
            return None;
        }
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() || card.face.cast_method.is_some() {
            return None;
        }
        let crate::state::CardSubstrate::Components {
            definition,
            arrangement: crate::state::ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        let catalog = self.pack.catalog();
        if catalog.card(*definition).is_none_or(|c| c.faces.len() != 1) {
            return None;
        }
        let face = catalog.face(card.face.face)?;
        self.pack
            .face_spell_info(face.id)?
            .has_printed_characteristics
            .then_some((face, state))
    }

    pub(in crate::game) fn has_vanilla_combat_battlefield(&self) -> bool {
        self.state.has_vanilla_combat_battlefield(
            self.address().game,
            self.pack.catalog(),
            self.characteristic_rules,
        )
    }

    #[inline]
    pub(in crate::game) fn has_no_activated_permanents(&self) -> bool {
        self.state.has_no_activated_permanents(
            self.address().game,
            self.pack.catalog(),
            self.characteristic_rules,
        )
    }

    #[inline]
    pub(in crate::game) fn battlefield_trigger_mask(&self) -> Option<u32> {
        self.state.battlefield_trigger_mask(
            self.address().game,
            self.pack.catalog(),
            self.characteristic_rules,
        )
    }

    /// Candidate permanents for triggered and continuous abilities. This
    /// filter never applies to activated abilities or other zones.
    pub(in crate::game) fn battlefield_ability_sources(
        &self,
        battlefield: ObjectLocation,
    ) -> &'a [ObjectId] {
        debug_assert_eq!(battlefield, self.location(ZoneKind::Battlefield, None));
        if !crate::state::verifying_memos() && self.has_observer_free_battlefield() {
            &[]
        } else {
            self.objects_in(battlefield)
        }
    }

    pub(in crate::game) fn has_face_down_rule(&self, rule: crate::state::RuleTag) -> bool {
        self.state.has_face_down_rule(rule)
    }

    pub(in crate::game) fn has_effects(&self) -> bool {
        !self.context.effects_is_empty()
    }

    /// Read characteristics after the same face changes the transaction will commit.
    pub(in crate::game) fn with_face_reveals<T>(
        &self,
        reveals: &[crate::state::MagicEventKind],
        read: impl FnOnce(RulesQuery<'_>) -> Result<T, EngineFault>,
    ) -> Result<T, EngineFault> {
        self.with_staged_changes(
            &crate::state::RulesSource::Rule(
                crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
            ),
            crate::state::CauseRef::Rule(
                crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
            ),
            reveals,
            read,
        )
    }

    /// Query this flow after applying part of the planned transaction.
    pub(in crate::game) fn with_staged_changes<T>(
        &self,
        source: &crate::state::RulesSource,
        cause: crate::state::CauseRef,
        changes: &[crate::state::MagicEventKind],
        read: impl FnOnce(RulesQuery<'_>) -> Result<T, EngineFault>,
    ) -> Result<T, EngineFault> {
        if changes.is_empty() {
            return read(*self);
        }
        let mut state = self.state.clone();
        for change in changes {
            let event = crate::game::command::boundary_event(
                &state,
                source.clone(),
                cause,
                None,
                change.clone(),
            );
            crate::state::apply_committed_batch_production(&mut state, &[event])
                .map_err(|_| EngineFault::EventApply)?;
        }
        let environment = crate::game::query_environment::RulesEnvironment::new(
            self.pack,
            self.characteristic_rules,
            self.cost_regions,
        )
        .answering(self.mill_answers);
        read(
            environment
                .for_flow(&state, self.address())
                .map_err(|_| EngineFault::EventApply)?,
        )
    }

    pub(in crate::game) fn characteristic_query(
        &self,
        checked: bool,
    ) -> ScopedCharacteristicQuery<'a> {
        ScopedCharacteristicQuery {
            context: self.context,
            query: CharacteristicQuery::cached(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
                checked,
            ),
        }
    }

    pub(in crate::game) fn reference_characteristic_query(&self) -> ScopedCharacteristicQuery<'a> {
        ScopedCharacteristicQuery {
            context: self.context,
            query: CharacteristicQuery::reference(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
            ),
        }
    }

    #[inline]
    pub(in crate::game) fn for_engine_flow(
        engine: &'a MagicEngine,
        address: FlowAddress,
    ) -> Result<Self, FlowAccessError> {
        engine.query_environment().for_flow(&engine.state, address)
    }

    #[inline]
    pub(in crate::game) fn new(
        state: &'a MagicState,
        pack: &'a CardPack,
        characteristic_rules: &'a CharacteristicRules,
    ) -> Self {
        Self::for_flow(
            state,
            state.active_flow_address(),
            pack,
            characteristic_rules,
        )
        .expect("active flow invariant")
    }

    #[inline]
    pub(in crate::game) fn for_flow(
        state: &'a MagicState,
        address: FlowAddress,
        pack: &'a CardPack,
        characteristic_rules: &'a CharacteristicRules,
    ) -> Result<Self, FlowAccessError> {
        Ok(Self {
            state,
            context: state.flow_context(address)?,
            pack,
            characteristic_rules,
            cost_regions: None,
            mill_answers: &[],
            craft_activator: None,
            guard: None,
            declared: false,
            counting: false,
            announced_spell: None,
            entering_spell: None,
            activation_payment: None,
            cast_spell: None,
        })
    }

    /// The same flow, as the guard of a static ability reads it.
    pub(in crate::game) fn for_guard(self, words: &'a [TextWordSubstitution]) -> Self {
        Self {
            guard: Some(words),
            ..self
        }
    }

    /// The same guard, asked for a value of layer 7: also the keywords that
    /// layer 6 set (rule 613.1).
    pub(in crate::game) fn with_keywords(self) -> Self {
        Self {
            counting: true,
            ..self
        }
    }

    /// The same guard, asked at a declaration.
    pub(in crate::game) fn after_every_layer(self) -> Self {
        Self {
            declared: true,
            ..self
        }
    }

    /// Whether the guard of a static ability asks.
    pub(in crate::game) fn reads_as_guard(&self) -> bool {
        self.guard.is_some()
    }

    /// The same flow, as the count for this spell's own cost reads it.
    pub(in crate::game) fn without_announced_spell(self, spell: ObjectId) -> Self {
        Self {
            announced_spell: Some(spell),
            ..self
        }
    }

    /// The same flow, as the triggers of this spell's cast read it.
    pub(in crate::game) fn of_casting(self, spell: ObjectId) -> Self {
        Self {
            cast_spell: Some(spell),
            ..self
        }
    }

    /// The spell whose cast triggers are being collected.
    pub(in crate::game) fn cast_spell(&self) -> Option<ObjectId> {
        self.cast_spell
    }

    /// The same flow, as the program of one stack ability reads the mana
    /// that paid for its activation.
    pub(in crate::game) fn of_activation_paid_by(
        self,
        payment: &'a crate::state::PaymentRecord,
    ) -> Self {
        Self {
            activation_payment: Some(payment),
            ..self
        }
    }

    pub(in crate::game) fn activation_payment(&self) -> Option<&'a crate::state::PaymentRecord> {
        self.activation_payment
    }

    /// The same flow, as an entry reads the payment of the object that
    /// enters. An object that no mana paid for has spent none.
    pub(in crate::game) fn of_entering(self, object: ObjectId) -> Self {
        Self {
            entering_spell: Some(object),
            ..self
        }
    }

    /// The payment that an entry reads. `None` outside an entry.
    pub(in crate::game) fn entering_spell(&self) -> Option<ObjectId> {
        self.entering_spell
    }

    /// Whether the zone lists the spell that this query leaves out of it.
    pub(in crate::game) fn lists_announced_spell(&self, location: ObjectLocation) -> bool {
        self.announced_spell
            .is_some_and(|spell| self.objects_in(location).contains(&spell))
    }

    pub(in crate::game) fn guard_words(&self) -> &'a [TextWordSubstitution] {
        self.guard.unwrap_or_default()
    }

    pub(in crate::game) fn qualified_land_mana_kinds(
        &self,
        controller: PlayerId,
        scope: vizier_rules::LandManaScope,
    ) -> Result<crate::game::payment::qualification::ManaKinds, EngineFault> {
        crate::game::payment_memo::qualified_land_mana_kinds(
            self.state,
            (self.address(), controller, scope),
            || crate::game::payment::qualification::solve(*self, controller, scope),
        )
    }

    pub(in crate::game) fn tapped_mana_multiplier(
        &self,
        source: vizier_core::ObjectId,
    ) -> Result<i64, EngineFault> {
        crate::state::mana_multiplier(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            source,
        )
        .map_err(|_| EngineFault::Characteristics)
    }

    pub(in crate::game) fn land_tap_mana_replacements(
        &self,
        source: vizier_core::ObjectId,
    ) -> Result<LandTapReplacements, EngineFault> {
        use crate::state::ManaKind;
        let current = self
            .current_characteristics_shared(source)
            .map_err(|_| EngineFault::Characteristics)?;
        let (static_kinds, whole) = crate::state::land_mana_changes(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            source,
        )
        .map_err(|_| EngineFault::Characteristics)?;
        let mut kinds = static_kinds
            .into_iter()
            .map(crate::cardpack::map_mana_kind)
            .collect::<Vec<_>>();
        for (_, color) in &current.mana_replacements {
            let kind = match color {
                vizier_content_magic::ManaColor::White => ManaKind::White,
                vizier_content_magic::ManaColor::Blue => ManaKind::Blue,
                vizier_content_magic::ManaColor::Black => ManaKind::Black,
                vizier_content_magic::ManaColor::Red => ManaKind::Red,
                vizier_content_magic::ManaColor::Green => ManaKind::Green,
                vizier_content_magic::ManaColor::Colorless => ManaKind::Colorless,
            };
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        let chooses_color = self.has_effects()
            && self.pack.land_type().is_some_and(|land| current.type_line.card_types.contains(&land))
            && current.controller.is_some_and(|player| {
                self.effects().any(|(_, effect)| {
                    effect.controller == Some(player)
                        && matches!(&effect.kind, crate::state::EffectKind::Query(rule)
                            if rule.kind == crate::state::RuleQueryKind::Permission
                                && rule.query == crate::game::mana_activation_triggers::CHOOSE_LAND_TAP_COLOR)
                        && self.duration_active(&effect.duration)
                })
            });
        if chooses_color {
            for kind in [
                ManaKind::White,
                ManaKind::Blue,
                ManaKind::Black,
                ManaKind::Red,
                ManaKind::Green,
            ] {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
        }
        if !whole && !chooses_color {
            return Ok(LandTapReplacements {
                kinds,
                amounts: None,
            });
        }
        if let Some(controller) = current.controller {
            for (_, effect) in self.effects() {
                if let Some((kind, -1)) =
                    crate::game::mana_activation_triggers::land_mana_production_modifier(
                        *self, &current, controller, effect,
                    )
                    && !kinds.contains(&kind)
                {
                    kinds.push(kind);
                }
            }
        }
        // The same choices must be offered even if an independent root
        // allocates its permanent and effect identities in another order.
        kinds.sort_unstable();
        let amounts = crate::game::payment_memo::whole_tap_amounts(
            self.state,
            (self.address(), source),
            || self.whole_tap_amounts(source),
        )?;
        Ok(LandTapReplacements {
            kinds,
            amounts: Some(amounts),
        })
    }

    fn whole_tap_amounts(&self, source: ObjectId) -> Result<std::sync::Arc<[i64]>, EngineFault> {
        let mut amounts = BTreeSet::from([1]);
        let mut result = Ok(());
        crate::state::mana_multiplier_factors(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            source,
            |factor| {
                if result.is_ok() {
                    result = include_multiplier(&mut amounts, factor);
                }
            },
        )
        .map_err(|_| EngineFault::Characteristics)?;
        result?;
        Ok(amounts.into_iter().collect())
    }

    pub(in crate::game) fn address(&self) -> FlowAddress {
        self.context.address()
    }

    /// Most recent actual turn this player completed in this flow.
    ///
    /// Turn transitions, rather than player-count arithmetic, preserve extra
    /// turns, skipped turns, departures, and multiplayer order.
    pub(in crate::game) fn previous_completed_turn(&self, player: PlayerId) -> Option<TurnId> {
        super::super::turn_history::last_completed_turn(*self, player)
    }

    pub(in crate::game) fn object(&self, object: ObjectId) -> Option<&'a ObjectState> {
        self.context.object(object)
    }

    pub(in crate::game) fn stack_spell(
        &self,
        object: ObjectId,
    ) -> Option<&'a crate::state::SpellState> {
        let object = self.object(object)?;
        if object.location != self.location(ZoneKind::Stack, None) {
            return None;
        }
        match &object.role {
            ObjectRole::Spell(spell) => Some(spell),
            _ => None,
        }
    }

    pub(in crate::game) fn card_definition(
        &self,
        object: ObjectId,
    ) -> Option<vizier_content_magic::CardDefId> {
        self.object(object)?
            .representation
            .card_like()?
            .card_definition()
    }

    pub(in crate::game) fn component_definition(
        &self,
        component: crate::state::CardComponentId,
    ) -> Option<vizier_content_magic::CardDefId> {
        self.state
            .components
            .get(component)
            .map(|card| card.definition)
    }

    pub(in crate::game) fn last_known(&self, id: LastKnownId) -> Option<&'a LastKnownState> {
        self.state
            .last_known
            .get(id)
            .filter(|known| known.game == self.address().game)
    }

    /// The retained record of an object that left the battlefield or another
    /// zone, for a reference that still names it live.
    pub(in crate::game) fn latest_last_known(
        &self,
        object: vizier_core::ObjectId,
    ) -> Option<LastKnownId> {
        self.state.last_known.latest_for(object)
    }

    pub(in crate::game) fn reference_object(
        &self,
        reference: &ObjectReference,
    ) -> Option<&'a ObjectState> {
        match reference {
            ObjectReference::Live(object) => self.object(*object),
            ObjectReference::LastKnown(id) => self.last_known(*id).map(|known| &known.object),
        }
    }

    pub(in crate::game) fn reference_owner(&self, reference: &ObjectReference) -> Option<PlayerId> {
        match reference {
            ObjectReference::Live(object) => self.owner(*object),
            ObjectReference::LastKnown(id) => {
                self.last_known(*id).map(|known| known.effective_owner)
            }
        }
    }

    pub(in crate::game) fn object_reference_matches(
        &self,
        reference: &ObjectReference,
        object: ObjectId,
    ) -> bool {
        let Some(object) = self.object(object) else {
            return false;
        };
        self.reference_object(reference)
            .is_some_and(|referenced| referenced.provenance.lineage == object.provenance.lineage)
    }

    pub(in crate::game) fn next_timestamp(&self) -> Timestamp {
        self.state.next_timestamp
    }

    pub(in crate::game) fn rng_snapshot(&self) -> vizier_core::RngSnapshot {
        self.state.rng
    }

    pub(in crate::game) fn next_event(&self) -> vizier_core::EventSeq {
        self.state.next_event
    }

    pub(in crate::game) fn next_trigger(&self) -> crate::state::TriggerId {
        self.state.next_trigger
    }

    pub(in crate::game) fn next_transaction(&self) -> crate::state::TransactionId {
        self.state.next_transaction
    }

    pub(in crate::game) fn free_designation(
        &self,
        records: &[crate::state::DesignationState],
    ) -> crate::state::DesignationOccurrenceId {
        self.state.free_designation(records)
    }

    pub(in crate::game) fn next_effect_ids(
        &self,
        count: usize,
    ) -> Result<Vec<crate::state::EffectId>, EngineFault> {
        self.state
            .effects()
            .next_ids_with_limit(count, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)
    }

    pub(in crate::game) fn effect(
        &self,
        effect: crate::state::EffectId,
    ) -> Option<&'a crate::state::EffectState> {
        self.context.effect(effect)
    }

    /// The query effects of this game with one tag, in the order of
    /// `effects`. The index is built once for all readers of a state. A
    /// permission that names one card is under `granted_effects` only.
    pub(in crate::game) fn rule_effects(
        &self,
        tag: crate::state::RuleTag,
    ) -> impl Iterator<Item = (crate::state::EffectId, &'a crate::state::EffectState)> + use<'a>
    {
        let query = *self;
        self.state
            .rule_effect_candidates(self.address().game, tag)
            .into_iter()
            .filter_map(move |id| Some((id, query.effect(id)?)))
    }

    /// The permissions of this game that name one card.
    pub(in crate::game) fn granted_effects(
        &self,
        card: ObjectId,
    ) -> impl Iterator<Item = (crate::state::EffectId, &'a crate::state::EffectState)> + use<'a>
    {
        let query = *self;
        self.state
            .granted_effect_candidates(self.address().game, card)
            .into_iter()
            .filter_map(move |id| Some((id, query.effect(id)?)))
    }

    pub(in crate::game) fn granted_ability_instances(
        &self,
        object: ObjectId,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Result<Vec<crate::state::EffectId>, crate::state::CharacteristicError> {
        crate::state::independent_grant_instances(
            self.state,
            self.characteristic_rules,
            object,
            ability,
        )
    }

    /// The created watchers of this game whose ability `observes` accepts.
    pub(in crate::game) fn created_watcher_candidates<E>(
        &self,
        observes: impl FnMut(vizier_content_magic::AbilityDefId) -> Result<bool, E>,
    ) -> Result<Vec<crate::state::EffectId>, E> {
        self.state
            .created_watcher_candidates(self.address().game, observes)
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    pub(in crate::game) fn effects(
        &self,
    ) -> impl Iterator<Item = (crate::state::EffectId, &'a crate::state::EffectState)> + use<'a>
    {
        self.context.effects()
    }

    pub(in crate::game) fn duration_active(&self, duration: &crate::state::Duration) -> bool {
        use crate::state::Duration;
        let in_game = match duration {
            Duration::UntilEndOfTurn(reference)
            | Duration::UntilEndOfCombat(reference)
            | Duration::UntilOccurrence {
                scope: reference, ..
            } => reference.game == self.address().game,
            Duration::UntilNextTurn { game, .. }
            | Duration::DuringNextTurn { game, .. }
            | Duration::UntilNextStep { game, .. } => *game == self.address().game,
            Duration::ForecastReveal { source, .. }
            | Duration::UntilControllerUntap(source)
            | Duration::WhileSource(source)
            | Duration::WhileSourceControlled(source)
            | Duration::WhileSourceRemainsTapped { source, .. }
            | Duration::MiracleReveal { source, .. } => self.reference_object(source).is_some(),
            Duration::Permanent | Duration::UntilEvent(_) | Duration::Uses(_) => true,
        };
        in_game && crate::state::duration_active(self.state, duration)
    }

    /// Each opponent of `source_controller`, and each planeswalker, that
    /// `source` has dealt damage to this game, as the rules history records
    /// it: a source that left and returned is a new object with none.
    pub(in crate::game) fn targets_damaged_by_source(
        &self,
        source: &ObjectReference,
        source_controller: PlayerId,
    ) -> Result<Vec<TargetRef>, EngineFault> {
        use crate::state::{HistoryFactKind, HistoryRecipient};
        let source = self
            .reference_object(source)
            .ok_or(EngineFault::ProgramEvaluation)?
            .id;
        let planeswalker = self.pack.planeswalker_type();
        let mut recipients = BTreeSet::new();
        for kind in super::super::turn_history::this_game(*self) {
            let HistoryFactKind::DamagedThisGame {
                source: dealt_by,
                recipient,
            } = kind
            else {
                continue;
            };
            if self
                .reference_object(dealt_by)
                .is_none_or(|object| object.id != source)
            {
                continue;
            }
            match recipient {
                HistoryRecipient::Player(player)
                    if self.player(*player).is_some()
                        && self.players_are_opponents(source_controller, *player) =>
                {
                    recipients.insert(TargetRef::Player(*player));
                }
                HistoryRecipient::Object(ObjectReference::Live(object))
                    if self.object(*object).is_some_and(|state| {
                        matches!(
                            &state.role,
                            ObjectRole::Permanent(permanent) if !permanent.phased_out
                        )
                    }) && planeswalker.is_some_and(|card_type| {
                        self.current_characteristics_shared(*object)
                            .is_ok_and(|current| current.type_line.card_types.contains(&card_type))
                    }) =>
                {
                    recipients.insert(TargetRef::Object(*object));
                }
                _ => {}
            }
        }
        Ok(recipients.into_iter().collect())
    }

    pub(in crate::game) fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> bool {
        crate::state::players_are_opponents(self.active_game(), left, right)
    }

    pub(in crate::game) fn paired_partner(&self, object: ObjectId) -> Option<ObjectId> {
        self.context.relations().find_map(|(_, relation)| {
            let (
                RelationKind::Paired,
                RelationEndpoint::Object(left),
                RelationEndpoint::Object(right),
            ) = (relation.kind, relation.from, relation.to)
            else {
                return None;
            };
            if left == object {
                Some(right)
            } else if right == object {
                Some(left)
            } else {
                None
            }
        })
    }

    /// The object `source` is attached to, by the attachment lookup: a
    /// selection asks this once for each candidate.
    pub(in crate::game) fn attached_object(&self, source: ObjectId) -> Option<ObjectId> {
        self.object(source)?;
        let host = self.state.attachment_host(self.address().game, source)?;
        self.object(host).map(|_| host)
    }

    /// The player that `source` attacks now.
    pub(in crate::game) fn defending_player(&self, source: ObjectId) -> Option<PlayerId> {
        self.object(source)?;
        crate::state::defending_player_for_attacker(self.state, source)
    }

    pub(in crate::game) fn attached_player(&self, source: ObjectId) -> Option<PlayerId> {
        self.object(source)?;
        self.context.relations().find_map(|(_, relation)| {
            (relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(source))
            .then_some(relation.to)
            .and_then(|target| match target {
                RelationEndpoint::Player(player) => self.player(player).map(|_| player),
                RelationEndpoint::Object(_)
                | RelationEndpoint::Component(_)
                | RelationEndpoint::Team(_)
                | RelationEndpoint::Region(_)
                | RelationEndpoint::Effect(_) => None,
            })
        })
    }

    #[inline]
    pub(in crate::game) fn active_game(&self) -> &'a GameInstanceState {
        self.context.instance()
    }

    pub(in crate::game) fn attachments(&self, permanent: ObjectId) -> Vec<ObjectId> {
        if self.magic_state().relations().is_empty() || self.object(permanent).is_none() {
            return Vec::new();
        }
        self.context
            .relations()
            .filter_map(|(_, relation)| {
                if relation.kind != RelationKind::Attachment
                    || relation.to != RelationEndpoint::Object(permanent)
                {
                    return None;
                }
                let RelationEndpoint::Object(object) = relation.from else {
                    return None;
                };
                self.object(object).map(|_| object)
            })
            .collect()
    }

    #[inline]
    pub(in crate::game) fn active_flow(&self) -> &'a GameFlowState {
        self.context.flow()
    }

    #[inline]
    pub(in crate::game) fn active_flow_id(&self) -> crate::state::FlowId {
        self.address().flow
    }

    #[inline]
    pub(in crate::game) fn player(&self, player: PlayerId) -> Option<&'a PlayerState> {
        self.active_game().players.get(&player)
    }

    pub(in crate::game) fn player_is_playing(&self, player: PlayerId) -> bool {
        self.player(player).is_some_and(|player| {
            matches!(
                player.participation,
                crate::state::PlayerParticipation::Playing
            )
        })
    }

    pub(in crate::game) fn participating_players(&self) -> Vec<PlayerId> {
        self.participating_players_iter().collect()
    }

    pub(in crate::game) fn participating_players_iter(
        self,
    ) -> impl Iterator<Item = PlayerId> + Clone + 'a {
        self.active_game()
            .player_ring
            .iter()
            .copied()
            .filter(move |player| self.player_is_playing(*player))
    }

    pub(in crate::game) fn has_opponents_at_least(self, player: PlayerId, minimum: u16) -> bool {
        let minimum = usize::from(minimum);
        self.participating_players_iter()
            .filter(|&candidate| self.players_are_opponents(player, candidate))
            .take(minimum)
            .count()
            == minimum
    }

    pub(in crate::game) fn priority_starter(&self) -> PlayerId {
        crate::game::player_departure::priority_recipient(
            self.state,
            self.address().game,
            self.active_flow().turn.player.id(),
        )
        .expect("a running game has a participating priority recipient")
    }

    pub(in crate::game) fn surviving_rule_chooser(&self, player: PlayerId) -> Option<PlayerId> {
        crate::game::player_departure::priority_recipient(self.state, self.address().game, player)
    }

    pub(in crate::game) fn players_in_apnap_order(&self) -> Vec<PlayerId> {
        self.players_in_apnap_order_iter().collect()
    }

    pub(in crate::game) fn players_in_apnap_order_iter(
        self,
    ) -> impl Iterator<Item = PlayerId> + Clone + 'a {
        let ring = &self.active_game().player_ring;
        // After the last players lose at the same time (rule 104.4a), a game
        // has no starter, and the order is empty.
        let start = crate::game::player_departure::priority_recipient(
            self.state,
            self.address().game,
            self.active_flow().turn.player.id(),
        )
        .and_then(|first| ring.iter().position(|player| *player == first))
        .unwrap_or(0);
        // The starter is a surviving seat. Rotate the borrowed ring before
        // filtering departures, preserving the same APNAP order without a list.
        let (before, after) = ring.split_at(start);
        after
            .iter()
            .chain(before)
            .copied()
            .filter(move |player| self.player_is_playing(*player))
    }

    #[inline]
    pub(in crate::game) fn location(
        &self,
        kind: ZoneKind,
        player: Option<PlayerId>,
    ) -> ObjectLocation {
        self.optional_location(kind, player)
            .expect("required region invariant")
    }

    #[inline]
    pub(in crate::game) fn optional_location(
        &self,
        kind: ZoneKind,
        player: Option<PlayerId>,
    ) -> Option<ObjectLocation> {
        self.context.location(kind, player)
    }

    #[inline]
    pub(in crate::game) fn objects_in(&self, location: ObjectLocation) -> &'a [ObjectId] {
        self.context
            .objects_in(location)
            .expect("region and container invariant")
    }

    pub(in crate::game) fn rules_objects_in(
        &self,
        location: ObjectLocation,
    ) -> impl Iterator<Item = ObjectId> + '_ {
        self.objects_in(location).iter().copied().filter(|object| {
            self.announced_spell != Some(*object)
                && self.object(*object).is_some_and(|object| {
                    !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
                })
        })
    }

    #[inline]
    pub(in crate::game) fn controller(&self, object: ObjectId) -> Option<PlayerId> {
        match &self.object(object)?.role {
            ObjectRole::Permanent(permanent)
                if !crate::state::verifying_memos() && self.has_static_free_battlefield() =>
            {
                Some(permanent.base_controller)
            }
            ObjectRole::Permanent(_) => self.current_controller(object).ok()?,
            ObjectRole::Spell(value) => Some(value.controller),
            ObjectRole::StackAbility(value) => Some(value.controller),
            ObjectRole::InherentAbility(ability) => Some(ability.controller),
            ObjectRole::Emblem { controller } => Some(*controller),
            // A card has a controller only as a face-up scheme or plane.
            ObjectRole::ZoneCard => crate::state::variant_deck::face_up_controller(
                self.state,
                self.pack.catalog(),
                object,
            ),
        }
    }

    pub(in crate::game) fn continuously_controlled_since_turn_start(
        &self,
        object: ObjectId,
        player: PlayerId,
    ) -> bool {
        self.continuously_controlled_since(object, player, Some(self.active_flow().turn.started_at))
    }

    /// Summoning sickness uses the controller's most recent turn, including
    /// while another player is active. Before that first turn it cannot clear.
    pub(in crate::game) fn continuously_controlled_since_controllers_turn(
        &self,
        object: ObjectId,
        player: PlayerId,
    ) -> bool {
        self.continuously_controlled_since(
            object,
            player,
            self.active_flow()
                .turn
                .player_turn_starts
                .get(&player)
                .copied(),
        )
    }

    pub(in crate::game) fn continuously_controlled_since(
        &self,
        object: ObjectId,
        player: PlayerId,
        started: Option<Timestamp>,
    ) -> bool {
        self.control_epoch(object, player).is_ok_and(|since| {
            since
                .zip(started)
                .is_some_and(|(since, start)| since <= start)
        })
    }

    pub(in crate::game) fn control_epoch(
        &self,
        object: ObjectId,
        player: PlayerId,
    ) -> Result<Option<Timestamp>, CharacteristicError> {
        let Some(record) = self.object(object) else {
            return Ok(None);
        };
        if let ObjectRole::Permanent(permanent) = &record.role
            && !crate::state::verifying_memos()
            && self.has_static_free_battlefield()
        {
            return Ok((permanent.base_controller == player).then_some(permanent.controlled_since));
        }
        derive_controller_since(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            object,
        )
        .map(|(controller, since)| since.filter(|_| controller == Some(player)))
    }

    pub(in crate::game) fn owner(&self, object: ObjectId) -> Option<PlayerId> {
        super::owner_of_object(self.state, self.object(object)?)
    }
    /// An emblem's abilities and controller, its only characteristics
    /// (rule 114.3).
    fn emblem(&self, object: ObjectId) -> Option<CurrentCharacteristics> {
        crate::state::emblem::retained_metadata(self.pack.catalog(), self.object(object)?)
    }
    /// The state that the query reads, for the readers of recorded choices.
    pub(in crate::game) const fn magic_state(&self) -> &'a MagicState {
        self.state
    }
    pub(in crate::game) fn current_characteristics(
        &self,
        object: ObjectId,
    ) -> Result<CurrentCharacteristics, CharacteristicError> {
        if let Some(emblem) = self.emblem(object) {
            return Ok(emblem);
        }
        if self.guard.is_some() && !self.declared {
            return self
                .current_characteristics_shared(object)
                .map(|current| (*current).clone());
        }
        self.object(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        derive_characteristics(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            object,
        )
    }

    /// As [`Self::current_characteristics`], shared with the memo rather
    /// than copied.
    pub(in crate::game) fn current_characteristics_shared(
        &self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        if let Some(emblem) = self.emblem(object) {
            return Ok(std::sync::Arc::new(emblem));
        }
        self.object(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        if self.guard.is_some() && !self.declared {
            let settled = derive_for_guard(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
                object,
            )?;
            if !self.counting {
                return Ok(settled);
            }
            let mut current = (*settled).clone();
            current.keywords = derive_before_power_toughness(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
                object,
            )?
            .keywords;
            return Ok(std::sync::Arc::new(current));
        }
        crate::state::derive_characteristics_shared(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            object,
        )
    }
    /// A static modifier compares base numbers before its own sublayer.
    /// Ordinary effects and declaration checks can reuse the final result.
    pub(in crate::game) fn base_numbers(
        &self,
        object: ObjectId,
    ) -> Result<(i64, i64), CharacteristicError> {
        if self.guard.is_some() && self.counting && !self.declared {
            self.object(object)
                .ok_or(CharacteristicError::UnknownObject)?;
            return crate::state::derive_base_power_toughness(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
                object,
            );
        }
        Ok(self
            .measured_characteristics(object)?
            .base_power_toughness())
    }

    /// The characteristics that answer a power or a toughness. A guard stops
    /// before the layers that set them, which run for a permanent. A card in
    /// exile or a graveyard takes no change from them that depends on the
    /// guard, so a guard reads it whole.
    pub(in crate::game) fn measured_characteristics(
        &self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        let card = self.object(object).is_some_and(|object| {
            self.state
                .instances
                .get(object.game)
                .and_then(|game| game.regions.get(object.location.region))
                .is_some_and(|region| {
                    matches!(
                        region.kind,
                        crate::state::ZoneKind::Exile | crate::state::ZoneKind::Graveyard
                    )
                })
        });
        if self.guard.is_some() && !self.declared && card {
            return crate::state::derive_characteristics_shared(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
                object,
            );
        }
        self.current_characteristics_shared(object)
    }

    pub(in crate::game) fn current_controller(
        &self,
        object: ObjectId,
    ) -> Result<Option<PlayerId>, CharacteristicError> {
        self.object(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        derive_controller(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            object,
        )
    }
    pub(in crate::game) fn stack_objects(&self) -> &'a [ObjectId] {
        self.objects_in(self.location(ZoneKind::Stack, None))
    }
    pub(in crate::game) fn active_player(&self) -> Option<PlayerId> {
        self.active_flow().turn.player.active()
    }
}
impl RulesQuery<'_> {
    pub(super) fn ante_card_matches(&self, object: ObjectId) -> bool {
        self.optional_location(ZoneKind::Ante, None)
            .zip(self.object(object))
            .is_some_and(|(ante, value)| {
                value.location == ante
                    && matches!(value.role, ObjectRole::ZoneCard)
                    && value.representation.card_like().is_some_and(|card| {
                        matches!(card.substrate, CardSubstrate::Components { .. })
                    })
            })
    }
}

#[path = "query_context_hexproof_from.rs"]
mod hexproof_from;
#[path = "query_context_player_hexproof.rs"]
mod player_hexproof;
#[path = "query_context_player_protection.rs"]
mod player_protection;
#[path = "query_context_restrictions.rs"]
mod restrictions;

#[path = "death_history.rs"]
mod death_history;

#[path = "query_context_commander.rs"]
mod commander;
#[path = "commander_draw_life.rs"]
mod commander_draw_life;
#[path = "query_object_state.rs"]
mod object_state;
#[path = "query_context_references.rs"]
mod references;
#[path = "query_context_runtime.rs"]
mod runtime;
#[cfg(test)]
pub(in crate::game) use runtime::aura_tests;
#[path = "turn_damage.rs"]
mod turn_damage;

/// Scratch characteristic results retain the same game authority as rules queries.
pub(in crate::game) struct ScopedCharacteristicQuery<'a> {
    context: FlowContext<'a>,
    query: CharacteristicQuery<'a>,
}

impl ScopedCharacteristicQuery<'_> {
    pub(in crate::game) fn matched_permanent_group(
        &self,
        source: ObjectId,
        predicate: &vizier_content_magic::PermanentSetPredicate,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        self.context
            .object(source)
            .ok_or(CharacteristicError::UnknownObject)?;
        self.query.matched_permanent_group(source, predicate)
    }

    pub(in crate::game) fn derive(
        &mut self,
        object: ObjectId,
    ) -> Result<CurrentCharacteristics, CharacteristicError> {
        self.context
            .object(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        self.query.derive(object)
    }

    /// As [`Self::derive`], shared with the memo rather than copied.
    pub(in crate::game) fn derive_shared(
        &mut self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        if let Some(emblem) = self
            .context
            .object(object)
            .and_then(|state| crate::state::emblem::retained_metadata(self.query.catalog(), state))
        {
            return Ok(std::sync::Arc::new(emblem));
        }
        self.context
            .object(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        self.query.derive_shared(object)
    }

    /// The characteristics `object` keeps past this turn: what it is once
    /// the effects that end with the turn are gone.
    pub(in crate::game) fn derive_settled_shared(
        &mut self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        self.context
            .object(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        self.query.derive_settled_shared(object)
    }

    pub(in crate::game) fn condition_holds(
        &mut self,
        source: ObjectId,
        condition: &vizier_content_magic::PermanentSetCondition,
    ) -> Result<bool, CharacteristicError> {
        self.context
            .object(source)
            .ok_or(CharacteristicError::UnknownObject)?;
        self.query.condition_holds(source, condition)
    }
}
