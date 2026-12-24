//! A priority write changes the window and advances the event cursor.
//! Use the ordinary event journal directly when neither can cause other work.
use super::super::{MAXIMUM_EVENT_TRANSACTION_ENTRIES, boundary_event, faulted};
use super::{event_apply, has_pending_return, transaction};
use crate::CardPack;
use crate::game::{
    ExecutionMode, MagicCommandMeta, MagicEngine, MagicOutcome, search_history, trigger_placement,
};
use crate::state::{CauseRef, MagicEventKind, MagicState, RuleTag, RulesSource};

/// A cursor can expire a rules input even on an empty stack. Retained
/// effects can also cause disclosure, and these keywords have observers
/// that run at every event. Preserve the full path in all those cases.
pub(super) fn isolated(
    state: &MagicState,
    pack: &CardPack,
    rules: &crate::state::CharacteristicRules,
    kind: &MagicEventKind,
) -> bool {
    matches!(kind, MagicEventKind::PriorityChanged { .. })
        && state.effects().is_empty()
        && ((pack.bound_keywords == [None; 2]
            && pack.ascend_keyword.is_none()
            && pack.storied_keyword.is_none())
            || state.has_stable_battlefield(state.active_game_id(), pack.catalog(), rules))
        && !state.control_dependent_boundary(kind)
}

impl MagicEngine {
    /// The pass procedure has already validated the window and selected
    /// the next participant. A settled handoff has one event, no state-based
    /// inputs to recheck and no waiting work to place before priority.
    pub(in crate::game) fn commit_priority_handoff(
        &mut self,
        meta: MagicCommandMeta,
        kind: MagicEventKind,
    ) -> MagicOutcome {
        let source = RulesSource::Rule(RuleTag(2));
        if self.execution_mode == ExecutionMode::Checked
            || self.work_budget == 0
            || (self.pack.has_state_triggers() && !self.rules_query().has_stable_battlefield())
            || !isolated(&self.state, &self.pack, &self.characteristic_rules, &kind)
            || trigger_placement::has_pending(&self.state, &self.pack)
            || has_pending_return(&self.state, &self.pack)
        {
            return self.commit(meta, source, vec![kind]);
        }
        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let event = boundary_event(
            &self.state,
            source,
            CauseRef::Command(meta.command_id),
            None,
            kind,
        );
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        if let Err(error) = journal.stage(&event) {
            return faulted(event_apply(error));
        }
        debug_assert!(journal.preserves_state_based_inputs());
        if let Err(error) = journal.commit() {
            return faulted(event_apply(error));
        }
        let mut events = search_history::take_event_buffer(self.execution_mode);
        events.push(event);
        self.accept_events(meta, revision, events)
    }

    /// Direct fast path for tapping a plain, untapped land on a settled
    /// single-game battlefield to activate an unconditional tap mana ability
    /// with no mana cost, life cost, counter cost, triggers, or restrictions.
    /// `ExecutionMode::Checked` always takes the full path to verify parity.
    pub(in crate::game) fn try_commit_settled_mana_tap(
        &mut self,
        meta: MagicCommandMeta,
        selected: crate::game::ManaAbilityActivation,
    ) -> Option<MagicOutcome> {
        use crate::state::{
            CardSubstrate, ComponentArrangement, ObjectReference, ObjectRole, ZoneKind,
        };
        use vizier_content_magic::{
            ActivationAuthority, ActivationSourceDisposition, ActivationTiming, ActivationTracking,
        };

        if self.execution_mode == ExecutionMode::Checked
            || self.work_budget == 0
            || self.in_flight.is_some()
            || self.boundary_work.is_some()
            || selected.sacrifice.is_some()
            || selected.counters_removed.is_some()
            || self.priority_holder() != Some(meta.player)
            || self.state.instances.len() != 1
            || self.state.expires_rules_input()
            || !self.rules_query().has_stable_battlefield()
            || !self
                .state
                .active_instance()
                .players
                .values()
                .all(|player| player.designations.is_empty())
            || trigger_placement::has_pending(&self.state, &self.pack)
            || has_pending_return(&self.state, &self.pack)
        {
            return None;
        }
        let object = selected.source;
        let object_state = self.state.active_object(object)?;
        if object_state.location != self.location(ZoneKind::Battlefield, None)
            || !object_state.counters.is_empty()
            || !object_state.designations.is_empty()
        {
            return None;
        }
        let ObjectRole::Permanent(before_perm) = &object_state.role else {
            return None;
        };
        if before_perm.phased_out
            || before_perm.tapped
            || before_perm.base_controller != meta.player
        {
            return None;
        }
        let card = object_state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        if !self.pack.is_land(*definition) || self.pack.is_creature(*definition) {
            return None;
        }
        let ability = self.effective_mana_ability_definition(object, selected.ability_ordinal)?;
        if crate::game::activation::mana_ability_needs_activation(ability)
            || !ability.additional_costs.is_empty()
            || ability.programs.condition.is_some()
            || !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            || ability.activation_time_source_counter_payment().is_some()
            || crate::game::forecast::is_ability(ability)
        {
            return None;
        }
        let program_id = ability.programs.resolution?;
        let (program, _) = self.pack.verified_program(program_id)?;
        if !program.required_capabilities.iter().all(|capability| {
            matches!(
                capability,
                vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::AddResource)
            )
        }) || vizier_content_magic::chosen_color_mana_choice::decode(program).is_some()
        {
            return None;
        }
        let activation = ability.activation.as_ref()?;
        if !activation.is_mana_ability
            || activation.loyalty_cost.is_some()
            || activation.mana_cost.is_some()
            || activation.dynamic_mana_cost.is_some()
            || activation.variable_mana_cost_counter.is_some()
            || !activation.taps_source
            || activation.untaps_source
            || activation.source_disposition != ActivationSourceDisposition::None
            || activation.source_counter_cost.is_some()
            || activation.notes_mana_kind_slot.is_some()
            || !activation.mana_spend_restrictions.is_empty()
            || !activation.conditions.is_empty()
            || activation.timing != ActivationTiming::Any
            || activation.tracking != ActivationTracking::None
            || activation.authority != ActivationAuthority::Controller
            || activation.cost_adjustment.is_some()
            || activation.mana_kind_choices.is_empty() != selected.mana_kind.is_none()
            || selected.mana_kind.is_some_and(|pick| {
                let crate::state::ManaPick::Kind(kind) = pick else {
                    return true;
                };
                !activation
                    .mana_kind_choices
                    .iter()
                    .copied()
                    .map(crate::cardpack::map_mana_kind)
                    .any(|choice| choice == kind)
            })
            || self.mana_source_life_cost(selected) != 0
        {
            return None;
        }
        let production = self.mana_production(selected).ok()?;
        let produced_mana = production.units();
        if produced_mana.is_empty() {
            return None;
        }
        let priority_kind = self.reset_priority_mutation(meta.player);
        if self.state.control_dependent_boundary(&priority_kind) {
            return None;
        }
        let before_perm = before_perm.clone();
        let mut after_perm = before_perm.clone();
        after_perm.set_tapped(true, self.state.next_timestamp);
        let before_mana = self.player(meta.player)?.mana.clone();
        let mut after_mana = before_mana.clone();
        after_mana.extend(produced_mana.iter().cloned());
        let source = RulesSource::Object(ObjectReference::Live(object));
        let game = self.state.active_game_id();

        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let tap_event = boundary_event(
            journal.state(),
            source.clone(),
            CauseRef::Command(meta.command_id),
            None,
            MagicEventKind::PermanentChanged {
                object,
                before: before_perm,
                after: after_perm,
                tapped_by: Some(meta.player),
            },
        );
        if let Err(error) = journal.stage(&tap_event) {
            return Some(faulted(event_apply(error)));
        }
        let mana_event = boundary_event(
            journal.state(),
            source.clone(),
            CauseRef::Event(tap_event.sequence),
            Some(tap_event.sequence),
            MagicEventKind::ManaChanged {
                game,
                player: meta.player,
                before: before_mana,
                after: after_mana,
            },
        );
        if let Err(error) = journal.stage(&mana_event) {
            return Some(faulted(event_apply(error)));
        }
        let priority_event = boundary_event(
            journal.state(),
            source,
            CauseRef::Event(mana_event.sequence),
            Some(mana_event.sequence),
            priority_kind,
        );
        if let Err(error) = journal.stage(&priority_event) {
            return Some(faulted(event_apply(error)));
        }
        // A tap-only PermanentChanged + ManaChanged + PriorityChanged on a
        // stable battlefield with no expiring rules inputs cannot change any
        // state-based action inputs (CR 704.5).
        if let Err(error) = journal.commit() {
            return Some(faulted(event_apply(error)));
        }
        let mut events = search_history::take_event_buffer(self.execution_mode);
        events.push(tap_event);
        events.push(mana_event);
        events.push(priority_event);
        Some(self.accept_events(meta, revision, events))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::MagicCommand;
    use crate::state::{
        DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, TypedValue,
    };
    use vizier_core::{ActorId, ClientCommandId, PlayerId};

    #[test]
    fn handoff_matches_checked_and_obeys_non_effect_deadlines() {
        let mut engine = super::super::super::tests::buffer_engine();
        engine.set_work_budget(1).unwrap();
        engine.set_execution_mode(ExecutionMode::Production);
        let mut checked = engine.clone();
        checked.set_execution_mode(ExecutionMode::Checked);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            player: PlayerId(1),
            actor: ActorId(101),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, MagicCommand::PassPriority);
        assert_eq!(outcome, checked.submit(meta, MagicCommand::PassPriority));
        assert_eq!(engine.state, checked.state);
        assert_eq!(engine.batches(), checked.batches());
        assert_eq!(engine.submit(meta, MagicCommand::PassPriority), outcome);
        assert_eq!(engine.batches(), checked.batches());
        let MagicOutcome::Committed(batch) = outcome else {
            panic!("expected priority handoff")
        };
        assert_eq!(batch.events.len(), 1);
        let kind = &batch.events[0].kind;
        assert!(!engine.pack.has_state_triggers());
        assert!(isolated(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            kind
        ));
        let mark = DesignationState {
            id: DesignationOccurrenceId(1),
            kind: DesignationKindId(991),
            slot: 1,
            value: TypedValue::Integer(1_i64.into()),
            source: RulesSource::Rule(RuleTag(991)),
            created_at: engine.state.next_timestamp,
            duration: Duration::UntilEvent(engine.state.next_event),
        };
        let game = engine.state.active_game_id();
        engine
            .state
            .instances
            .get_mut(game)
            .unwrap()
            .designations
            .push(mark);
        assert!(!isolated(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            kind
        ));
    }

    #[test]
    fn settled_mana_tap_matches_checked_and_falls_back() {
        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )))
        .expect("pack");
        let mountain = pack.id_for_name("Mountain").expect("Mountain");
        let mut engine = MagicEngine::new_puzzle(
            vizier_core::MatchId(*b"mana-tap-fast-01"),
            [7; 32],
            pack,
            &crate::PuzzleSetup {
                life: [20, 20],
                cards: vec![crate::PuzzleCard {
                    definition: mountain,
                    owner: PlayerId(1),
                    zone: crate::state::ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                }],
            },
        )
        .expect("engine");
        engine.set_execution_mode(ExecutionMode::Production);
        let tap = *engine
            .available_priority_mana_abilities(PlayerId(1))
            .first()
            .expect("Mountain mana ability");
        let mut checked = engine.clone();
        checked.set_execution_mode(ExecutionMode::Checked);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            player: PlayerId(1),
            actor: ActorId(101),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        // Verify the fast path actually accepts this settled land tap.
        let mut probe = engine.clone();
        assert!(probe.try_commit_settled_mana_tap(meta, tap).is_some());

        let fast_outcome =
            engine.submit(meta, MagicCommand::ActivateManaAbility { activation: tap });
        let checked_outcome =
            checked.submit(meta, MagicCommand::ActivateManaAbility { activation: tap });
        assert_eq!(fast_outcome, checked_outcome);
        assert_eq!(engine.state, checked.state);
        assert_eq!(engine.batches(), checked.batches());
        assert_eq!(
            engine.state.canonical_hash(),
            checked.state.canonical_hash()
        );
        let MagicOutcome::Committed(batch) = fast_outcome else {
            panic!("expected committed mana tap");
        };
        assert_eq!(batch.events.len(), 3);

        // Already tapped Mountain falls back and rejects identically.
        let retry_meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(2),
            player: PlayerId(1),
            actor: ActorId(101),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        assert!(probe.try_commit_settled_mana_tap(retry_meta, tap).is_none());
        assert_eq!(
            engine.submit(
                retry_meta,
                MagicCommand::ActivateManaAbility { activation: tap }
            ),
            checked.submit(
                retry_meta,
                MagicCommand::ActivateManaAbility { activation: tap }
            )
        );
    }
}
