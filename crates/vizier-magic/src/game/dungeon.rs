//! Dungeon progress emits ordinary events and room abilities use the normal queue.
use super::{EngineFault, query_environment::RulesEnvironment};
use crate::state::dungeon::DungeonVisit;
use crate::state::{
    MagicEventKind, MagicState, ObjectReference, ObjectRole, PendingTriggerOrigin,
    ZoneChangeContext, ZoneChangeRequest, propose_zone_changes,
};

#[cfg(test)]
#[path = "dungeon_resource_selection_tests.rs"]
mod resource_selection_tests;

#[cfg(test)]
#[path = "dungeon_exile_play_tests.rs"]
mod exile_play_tests;

#[path = "dungeon_room_triggers.rs"]
mod room_triggers;
pub(super) use room_triggers::room_trigger_events;

fn matches_source(state: &MagicState, reference: &ObjectReference, visit: DungeonVisit) -> bool {
    match reference {
        ObjectReference::Live(object) => *object == visit.source(),
        ObjectReference::LastKnown(id) => state
            .last_known
            .get(*id)
            .is_some_and(|known| known.object.id == visit.source()),
    }
}

fn outstanding(state: &MagicState, visit: DungeonVisit) -> usize {
    let pending = state
        .active_instance()
        .flows
        .iter()
        .flat_map(|(_, flow)| &flow.pending_triggers)
        .filter(|trigger| match &trigger.origin {
            PendingTriggerOrigin::Card { source, .. } => matches_source(state, source, visit),
            PendingTriggerOrigin::Inherent(_) => false,
        })
        .count();
    let stacked = state
        .objects()
        .iter()
        .filter(|(_, object)| match &object.role {
            ObjectRole::StackAbility(ability) => matches_source(state, &ability.source, visit),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Spell(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        })
        .count();
    pending.saturating_add(stacked)
}

pub(super) fn state_based_mutations(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut completed = Vec::new();
    for (player, progress) in &state.active_instance().dungeons {
        let Some(visit) = progress.visit else {
            continue;
        };
        let definition = queries
            .pack
            .catalog()
            .dungeons
            .get(&visit.definition())
            .ok_or(EngineFault::AbilityDefinition)?;
        if visit
            .state_based_completion(definition, outstanding(state, visit))
            .map_err(|_| EngineFault::AbilityDefinition)?
        {
            completed.push((*player, progress));
        }
    }
    if completed.is_empty() {
        return Ok(Vec::new());
    }
    let mut events = Vec::new();
    let requests = completed
        .iter()
        .map(|(_, progress)| ZoneChangeRequest::retire(progress.visit.unwrap().source()))
        .collect::<Vec<_>>();
    for (player, _) in completed {
        events.push(
            crate::state::dungeon_actions::completion_progress(
                state,
                queries.pack.catalog(),
                player,
            )
            .map_err(|_| EngineFault::AbilityDefinition)?,
        );
    }
    let batch = propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: queries.pack.catalog(),
            characteristic_rules: queries.rules,
        },
        &requests,
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    events.push(MagicEventKind::ZoneChanged(batch));
    Ok(events)
}

impl super::MagicEngine {
    /// Return the exact outstanding venture choice for boundary adapters.
    #[doc(hidden)]
    #[must_use]
    pub fn pending_venture_decision(&self) -> Option<crate::PendingVentureDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::VentureChoice { options } = &in_flight.stage else {
            return None;
        };
        Some(crate::PendingVentureDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            expected_revision: in_flight.decision_revision,
            options: options.clone(),
        })
    }
}

pub(in crate::game) mod departure {
    //! A departing player loses the command-zone visit without completing it.
    use crate::state::{DungeonProgress, GameInstanceId, MagicEventKind, MagicState};
    use std::collections::BTreeSet;
    use vizier_core::PlayerId;
    pub(in crate::game) fn clear_visits(
        state: &MagicState,
        game: GameInstanceId,
        departed: &BTreeSet<PlayerId>,
    ) -> Vec<MagicEventKind> {
        let Some(instance) = state.instances.get(game) else {
            return Vec::new();
        };
        departed
            .iter()
            .filter_map(|player| {
                let before = instance.dungeons.get(player)?;
                before.visit?;
                Some(MagicEventKind::DungeonProgressChanged {
                    game,
                    player: *player,
                    before: before.clone(),
                    after: DungeonProgress {
                        visit: None,
                        completed: before.completed.clone(),
                    },
                })
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::game::dungeon::state_based_mutations;
    use crate::state::dungeon_actions::{self as action, DungeonChoices};
    use crate::state::{CommittedEvent, MagicEventKind, ObjectRole};
    use crate::state::{
        DungeonProgress, ObjectReference, PendingTriggerOrigin, RegionPlacement, ZoneKind,
    };
    use crate::{CardPack, MagicEngine};
    use vizier_content_magic::dungeon::DungeonRoomId;
    use vizier_core::{MatchId, PlayerId};

    fn stage(engine: &mut MagicEngine, mutations: Vec<MagicEventKind>) -> Vec<CommittedEvent> {
        crate::game::command::stage_dungeon_test_events(engine, mutations)
    }

    fn setup() -> (MagicEngine, vizier_content_magic::CardDefId) {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d003","name":"Generic Branching Dungeon","layout":"normal","type_line":"Dungeon","oracle_text":"Entry — Draw a card.\nLeft — Draw a card.\nRight — You gain 1 life.\nBottom — Draw a card.","dungeon_geometry":{"entrance":8,"bottom":1,"rooms":[{"id":8,"oracle_line":0,"exits":[9,2]},{"id":9,"oracle_line":1,"exits":[1]},{"id":2,"oracle_line":2,"exits":[1]},{"id":1,"oracle_line":3,"exits":[]}]}}"#;
        let cards = format!(
            "{}\n{source}",
            include_str!("../../../../fixtures/cards/vertical-slice.jsonl")
        );
        let pack = CardPack::from_json_lines(&cards).unwrap();
        let definition = *pack.catalog().dungeons.keys().next().unwrap();
        let engine = MagicEngine::new(
            MatchId([53; 16]),
            [4; 32],
            pack,
            [(PlayerId(1), Vec::new()), (PlayerId(2), Vec::new())],
        )
        .unwrap();
        (engine, definition)
    }

    #[test]
    fn concurrent_visits_complete_only_the_exact_players_incarnation() {
        let (mut engine, definition) = setup();
        for player in [PlayerId(1), PlayerId(2)] {
            let events =
                action::enter(&engine.state, engine.pack.catalog(), player, definition).unwrap();
            stage(&mut engine, events);
        }
        let first = engine.state.active_instance().dungeons[&PlayerId(1)]
            .visit
            .unwrap();
        let second = engine.state.active_instance().dungeons[&PlayerId(2)]
            .visit
            .unwrap();
        assert_ne!(first.source(), second.source());
        for room in [DungeonRoomId(2), DungeonRoomId(1)] {
            let event =
                action::advance(&engine.state, engine.pack.catalog(), PlayerId(1), room).unwrap();
            stage(&mut engine, vec![event]);
        }
        assert!(
            state_based_mutations(&engine.state, engine.query_environment())
                .unwrap()
                .is_empty()
        );
        let address = engine.state.active_flow_address();
        let before = engine
            .state
            .active_instance()
            .flows
            .get(address.flow)
            .unwrap()
            .pending_triggers
            .clone();
        let after = before
            .iter()
            .filter(|trigger| trigger.controller == PlayerId(2))
            .cloned()
            .collect();
        stage(
            &mut engine,
            vec![MagicEventKind::PendingTriggersChanged {
                game: address.game,
                flow: address.flow,
                before,
                after,
            }],
        );
        let events = state_based_mutations(&engine.state, engine.query_environment()).unwrap();
        stage(&mut engine, events);
        assert!(engine.state.active_object(first.source()).is_none());
        assert_eq!(
            engine.state.active_instance().dungeons[&PlayerId(1)].completed,
            vec![definition]
        );
        assert_eq!(
            engine.state.active_instance().dungeons[&PlayerId(2)].visit,
            Some(second)
        );
        assert!(engine.state.active_object(second.source()).is_some());
        let events = action::enter(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            definition,
        )
        .unwrap();
        stage(&mut engine, events);
        let restarted = engine.state.active_instance().dungeons[&PlayerId(1)]
            .visit
            .unwrap();
        assert_ne!(restarted.source(), first.source());
        assert_eq!(
            engine.state.active_instance().dungeons[&PlayerId(2)].visit,
            Some(second)
        );
        assert!(
            state_based_mutations(&engine.state, engine.query_environment())
                .unwrap()
                .is_empty()
        );
        assert_recipient_progress(&engine);
    }

    pub(crate) fn assert_room_lifecycle() {
        let (mut engine, definition) = setup();
        assert_eq!(
            action::choices(&engine.state, engine.pack.catalog(), PlayerId(1)).unwrap(),
            DungeonChoices::Dungeons(vec![definition])
        );
        let entry = action::enter(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            definition,
        )
        .unwrap();
        assert!(matches!(
            &entry[0],
            MagicEventKind::ObjectCreated {
                placement: RegionPlacement::Top,
                ..
            }
        ));
        stage(&mut engine, entry);
        assert_recipient_progress(&engine);
        let progress = engine.state.active_instance().dungeons[&PlayerId(1)].clone();
        let visit = progress.visit.unwrap();
        let object = engine.state.objects().get(visit.source()).unwrap();
        assert_eq!(object.role, ObjectRole::ZoneCard);
        assert_eq!(object.location, engine.location(ZoneKind::Command, None));
        assert_eq!(visit.room(), DungeonRoomId(8));
        let queue = &engine
            .state
            .active_instance()
            .flows
            .get(engine.state.active_flow_address().flow)
            .unwrap()
            .pending_triggers;
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].controller, PlayerId(1));
        assert!(
            matches!(&queue[0].origin, PendingTriggerOrigin::Card { source: ObjectReference::Live(source), .. } if *source == visit.source())
        );
        assert_eq!(
            action::choices(&engine.state, engine.pack.catalog(), PlayerId(1)).unwrap(),
            DungeonChoices::Rooms(vec![DungeonRoomId(9), DungeonRoomId(2)])
        );
        assert!(
            action::enter(
                &engine.state,
                engine.pack.catalog(),
                PlayerId(1),
                definition
            )
            .is_err()
        );
        assert!(
            action::advance(
                &engine.state,
                engine.pack.catalog(),
                PlayerId(1),
                DungeonRoomId(1)
            )
            .is_err()
        );
        assert!(
            action::advance(
                &engine.state,
                engine.pack.catalog(),
                PlayerId(2),
                DungeonRoomId(9)
            )
            .is_err()
        );
        assert!(
            action::complete(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                PlayerId(1)
            )
            .is_err()
        );
        let branch = action::advance(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            DungeonRoomId(2),
        )
        .unwrap();
        stage(&mut engine, vec![branch]);
        let bottom = action::advance(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            DungeonRoomId(1),
        )
        .unwrap();
        stage(&mut engine, vec![bottom]);
        assert!(
            state_based_mutations(&engine.state, engine.query_environment())
                .unwrap()
                .is_empty(),
            "even unplaced bottom-room triggers prevent SBA completion"
        );
        assert_eq!(
            action::choices(&engine.state, engine.pack.catalog(), PlayerId(1)).unwrap(),
            DungeonChoices::Dungeons(vec![definition])
        );
        let old = visit.source();
        let completed = action::complete(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            PlayerId(1),
        )
        .unwrap();
        stage(&mut engine, completed);
        assert!(engine.state.objects().get(old).is_none());
        assert_eq!(
            engine.state.active_instance().dungeons[&PlayerId(1)],
            DungeonProgress {
                visit: None,
                completed: vec![definition]
            }
        );
        let queue = &engine
            .state
            .active_instance()
            .flows
            .get(engine.state.active_flow_address().flow)
            .unwrap()
            .pending_triggers;
        assert_eq!(queue.len(), 3);
        assert!(
            queue.iter().all(|trigger| matches!(
                &trigger.origin,
                PendingTriggerOrigin::Card {
                    source: ObjectReference::LastKnown(_),
                    ..
                }
            )),
            "old room abilities retain last-known source after forced completion"
        );
        let restart = action::enter(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            definition,
        )
        .unwrap();
        stage(&mut engine, restart);
        let restarted = engine.state.active_instance().dungeons[&PlayerId(1)]
            .visit
            .unwrap();
        assert_ne!(
            restarted.source(),
            old,
            "restarting uses a fresh incarnation"
        );
        assert_eq!(restarted.room(), DungeonRoomId(8));
        assert!(
            state_based_mutations(&engine.state, engine.query_environment())
                .unwrap()
                .is_empty()
        );
        assert_sba_completion(&mut engine, definition);
    }

    fn assert_recipient_progress(engine: &MagicEngine) {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
            let view = engine
                .player_view(
                    &mut projection,
                    crate::recipient::ObservationCursor::new(
                        crate::recipient::StreamScope {
                            session: engine.match_id().0,
                            recipient: viewer,
                            rules: engine.card_pack().ruleset().hash(),
                            content: engine.card_pack().canonical_hash(),
                            schema: crate::recipient::CURSOR_SCHEMA,
                        },
                        crate::recipient::Position {
                            sequence: 0,
                            digest: vizier_core::Hash256::ZERO,
                        },
                    )
                    .unwrap(),
                    |player, kind| {
                        Some(crate::SemanticLocation {
                            region: crate::SemanticRegionHandle(
                                u64::from(player.0) * 10 + kind as u64 + 1,
                            ),
                            container: None,
                        })
                    },
                )
                .expect("public dungeon progress");
            let public = &view
                .view()
                .players
                .iter()
                .find(|row| row.id == PlayerId(1))
                .unwrap()
                .dungeon;
            let semantic = &view
                .recipient()
                .graph()
                .players
                .iter()
                .find(|row| row.id == PlayerId(1))
                .unwrap()
                .dungeon;
            assert_eq!(public.visit.unwrap().room, semantic.visit.unwrap().room);
            assert_eq!(public.completed, semantic.completed);
        }
    }

    fn assert_sba_completion(
        engine: &mut MagicEngine,
        definition: vizier_content_magic::CardDefId,
    ) {
        let branch = action::advance(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            DungeonRoomId(9),
        )
        .unwrap();
        stage(engine, vec![branch]);
        let bottom = action::advance(
            &engine.state,
            engine.pack.catalog(),
            PlayerId(1),
            DungeonRoomId(1),
        )
        .unwrap();
        stage(engine, vec![bottom]);
        let address = engine.state.active_flow_address();
        let pending = engine
            .state
            .active_instance()
            .flows
            .get(address.flow)
            .unwrap()
            .pending_triggers
            .clone();
        stage(
            engine,
            vec![MagicEventKind::PendingTriggersChanged {
                game: address.game,
                flow: address.flow,
                before: pending,
                after: std::collections::VecDeque::default(),
            }],
        );
        let completed = state_based_mutations(&engine.state, engine.query_environment()).unwrap();
        assert_eq!(
            completed.len(),
            2,
            "SBA completion becomes available after all room abilities leave"
        );
        stage(engine, completed);
        assert_eq!(
            engine.state.active_instance().dungeons[&PlayerId(1)],
            DungeonProgress {
                visit: None,
                completed: vec![definition, definition]
            }
        );
    }
}

pub(in crate::game) mod venture_types {
    // Public issued choices carry typed diagram identities, never card-name dispatch.
    use crate::MagicCommand;
    use vizier_content_magic::{CardDefId, dungeon::DungeonRoomId};
    use vizier_core::{CanonicalHasher, DecisionId, PlayerId, StateRevision};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum VentureOption {
        Dungeon(CardDefId),
        Room(DungeonRoomId),
    }
    impl VentureOption {
        pub(crate) fn hash(self, hash: &mut CanonicalHasher) {
            match self {
                Self::Dungeon(card) => {
                    hash.tag(1);
                    hash.u32(card.index());
                }
                Self::Room(room) => {
                    hash.tag(2);
                    hash.u32(u32::from(room.0));
                }
            }
        }
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PendingVentureDecision {
        pub id: DecisionId,
        pub player: PlayerId,
        pub authority: PlayerId,
        pub expected_revision: StateRevision,
        pub options: Vec<VentureOption>,
    }
    impl PendingVentureDecision {
        /// Binds one offered dungeon or room to this exact decision fence.
        #[must_use]
        pub fn choose(&self, option: VentureOption) -> Option<MagicCommand> {
            self.options
                .contains(&option)
                .then_some(MagicCommand::ChooseVenture {
                    decision_id: self.id,
                    decision_revision: self.expected_revision,
                    option,
                })
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct VisibleVentureDecision {
        pub id: DecisionId,
        pub revision: StateRevision,
        pub subject: PlayerId,
        pub authority: PlayerId,
        pub options: Vec<VentureOption>,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct VisibleDungeonVisit {
        pub source: u64,
        pub definition: CardDefId,
        pub room: DungeonRoomId,
    }
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct VisibleDungeonProgress {
        pub visit: Option<VisibleDungeonVisit>,
        pub completed: Vec<CardDefId>,
    }

    pub(in crate::game) mod mana_decision {
        // Public mana decision data, shared by the projection and reply boundaries.
        use crate::game::types::{
            BuybackAvailability, VisibleManaRequirement, VisibleManaSourceOffer,
            VisibleSacrificeOffer,
        };
        use vizier_core::{DecisionId, PlayerId, StateRevision};
        #[derive(Debug, Clone, PartialEq, Eq)]
        #[expect(
            clippy::struct_excessive_bools,
            reason = "Independent availability and decision flags are part of the public projection"
        )]
        pub struct VisibleManaPaymentDecision {
            pub assist_players: Vec<PlayerId>,
            pub assist_maximum: Option<i64>,
            pub phyrexian_life_available: crate::PhyrexianLifeAvailability,
            /// Pay this much life in place of the mana payment.
            pub alternative_life_cost: Option<u64>,
            /// Mana abilities may be activated separately during this resolving payment.
            pub allow_standalone_mana_activation: bool,
            pub teamwork_available: crate::TeamworkAvailability,
            pub kicker_available: bool,
            pub second_kicker_available: bool,
            pub replicate_available: Vec<vizier_content_magic::AbilityDefId>,
            pub bargain_available: crate::BargainAvailability,
            pub buyback_available: BuybackAvailability,
            pub id: DecisionId,
            pub revision: StateRevision,
            pub subject: PlayerId,
            pub authority: PlayerId,
            pub cancelable: bool,
            pub prompt: String,
            pub remaining: Vec<VisibleManaRequirement>,
            pub sources: Vec<VisibleManaSourceOffer>,
            pub sacrifices: Vec<VisibleSacrificeOffer>,
            pub auto_pay_available: bool,
            pub suggested_sources: Vec<u64>,
            pub floating: Vec<crate::VisibleFloatingManaOffer>,
        }

        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct VisibleManaAbilityDecision {
            pub id: DecisionId,
            pub revision: StateRevision,
            pub subject: PlayerId,
            pub authority: PlayerId,
            pub prompt: String,
            pub sources: Vec<VisibleManaSourceOffer>,
        }
    }

    pub(in crate::game) mod projection {
        // Public diagram choices are shown only to the issued decision authority.
        use crate::game::in_flight::InFlightStage;
        use crate::{
            MagicEngine, ViewerProjection, VisibleDungeonProgress, VisibleDungeonVisit,
            VisibleVentureDecision,
        };
        use vizier_core::PlayerId;
        pub(in crate::game) fn choice(
            engine: &MagicEngine,
            viewer: PlayerId,
        ) -> Option<VisibleVentureDecision> {
            let cursor = engine.in_flight.as_ref()?;
            let InFlightStage::VentureChoice { options } = &cursor.stage else {
                return None;
            };
            let authority = engine.decision_authority(cursor.decision_player)?;
            (authority == viewer).then(|| VisibleVentureDecision {
                id: cursor.decision,
                revision: cursor.decision_revision,
                subject: cursor.decision_player,
                authority,
                options: options.clone(),
            })
        }
        pub(in crate::game) fn progress(
            engine: &MagicEngine,
            player: PlayerId,
            projection: &mut ViewerProjection,
        ) -> VisibleDungeonProgress {
            let Some(progress) = engine.state.active_instance().dungeons.get(&player) else {
                return VisibleDungeonProgress::default();
            };
            VisibleDungeonProgress {
                visit: progress.visit.map(|visit| VisibleDungeonVisit {
                    source: projection.handle(visit.source()),
                    definition: visit.definition(),
                    room: visit.room(),
                }),
                completed: progress.completed.clone(),
            }
        }
    }
}

#[cfg(test)]
pub(in crate::game) mod venture_proofs {
    // Oracle-derived venture tests share the accepted semantic engine test entry point.
    use crate::game::test_support::{self, Driver};
    use crate::state::ZoneKind;
    use crate::{
        AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, VentureOption,
    };
    use vizier_content_magic::dungeon::DungeonRoomId;
    use vizier_core::{MatchId, PlayerId};

    const DEVICE: &str = "00000000-0000-4000-8000-00000000d004";
    const SOURCES: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d003","name":"Generic Branching Dungeon","layout":"normal","type_line":"Dungeon","oracle_text":"Entry — You gain 1 life.\nLeft — You gain 2 life.\nRight — You gain 3 life.\nBottom — You gain 4 life.","dungeon_geometry":{"entrance":8,"bottom":1,"rooms":[{"id":8,"oracle_line":0,"exits":[9,2]},{"id":9,"oracle_line":1,"exits":[1]},{"id":2,"oracle_line":2,"exits":[1]},{"id":1,"oracle_line":3,"exits":[]}]}}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d004","name":"Generic Venture Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Venture into the dungeon."}"#,
    );
    fn pack() -> CardPack {
        CardPack::from_json_lines(&format!("{}\n{SOURCES}", test_support::CARDS))
            .expect("branching dungeon pack")
    }
    fn issue(
        engine: &mut MagicEngine,
        driver: &mut Driver,
        source: vizier_core::ObjectId,
    ) -> crate::PendingVentureDecision {
        driver.commit(
            engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        driver.pass_holder(engine);
        let outcome = driver.pass_holder(engine);
        let MagicOutcome::SuspendedVenture(choice) = outcome else {
            panic!("venture choice: {outcome:?}");
        };
        // Recipient reconstruction can rebuild the typed request without committing its prefix again.
        let cursor = engine.in_flight.as_ref().unwrap();
        let rebuilt = crate::game::resolution_evaluation::rebuild_venture_prefix(
            engine,
            cursor.subject.object(),
            choice.player,
        )
        .unwrap();
        assert_eq!(Some(rebuilt), cursor.evaluation);
        driver.checkpoint(engine);
        let mut projection = crate::ViewerProjection::for_player_view(choice.player, 1);
        let command = choice.choose(choice.options[0]).unwrap();
        let action = engine
            .player_view_action_for_command(&mut projection, choice.player, &command)
            .expect("venture recipient action binding");
        assert_eq!(
            action.kind,
            crate::SimulationActionKind::ChooseVenture(choice.options[0])
        );
        let (_, rebound) = engine
            .player_view_dispatch(
                &mut projection,
                &action,
                vizier_core::ActorId(u64::from(choice.player.0)),
                vizier_core::ClientCommandId(driver.next_command),
            )
            .expect("venture recipient action dispatch");
        assert_eq!(rebound, command);
        assert_recipient_roots(engine);
        choice
    }
    pub(crate) fn assert_venture_choices() {
        crate::game::resolution_evaluation::draw_cast::assert_draw_cast();
        dungeon_room_effect_tests::assert_resource_rooms();
        let pack = pack();
        let dungeon = *pack.catalog().dungeons.keys().next().unwrap();
        let (mut engine, _, mut driver, objects, _) =
            test_support::setup_battlefield_with_pack(MatchId([54; 16]), pack, &[DEVICE], &[]);
        let device = objects[0];
        let choice = issue(&mut engine, &mut driver, device);
        assert_eq!(choice.options, vec![VentureOption::Dungeon(dungeon)]);
        assert_eq!(engine.pending_venture_decision(), Some(choice.clone()));
        assert!(
            !engine
                .state
                .active_instance()
                .dungeons
                .contains_key(&PlayerId(1))
        );
        assert!(
            choice
                .choose(VentureOption::Room(DungeonRoomId(8)))
                .is_none()
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            choice.choose(VentureOption::Dungeon(dungeon)).unwrap(),
        );
        let visit = engine.state.active_instance().dungeons[&PlayerId(1)]
            .visit
            .unwrap();
        assert_eq!(visit.room(), DungeonRoomId(8));
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .len(),
            1,
            "room ability has not resolved"
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
        let choice = issue(&mut engine, &mut driver, device);
        assert_eq!(
            choice.options,
            vec![
                VentureOption::Room(DungeonRoomId(9)),
                VentureOption::Room(DungeonRoomId(2))
            ]
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            choice
                .choose(VentureOption::Room(DungeonRoomId(2)))
                .unwrap(),
        );
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 24);
        let choice = issue(&mut engine, &mut driver, device);
        assert_eq!(choice.options, vec![VentureOption::Room(DungeonRoomId(1))]);
        driver.commit(
            &mut engine,
            PlayerId(1),
            choice
                .choose(VentureOption::Room(DungeonRoomId(1)))
                .unwrap(),
        );
        assert!(
            engine.state.active_instance().dungeons[&PlayerId(1)]
                .completed
                .is_empty()
        );
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 28);
        let progress = &engine.state.active_instance().dungeons[&PlayerId(1)];
        assert!(progress.visit.is_none());
        assert_eq!(progress.completed, vec![dungeon]);
        assert_recipient_roots(&engine);
        let choice = issue(&mut engine, &mut driver, device);
        driver.commit(
            &mut engine,
            PlayerId(1),
            choice.choose(VentureOption::Dungeon(dungeon)).unwrap(),
        );
        assert_ne!(
            engine.state.active_instance().dungeons[&PlayerId(1)]
                .visit
                .unwrap()
                .source(),
            visit.source()
        );
    }

    fn assert_recipient_roots(engine: &MagicEngine) {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
            let cursor = crate::recipient::ObservationCursor::new(
                crate::recipient::StreamScope {
                    session: engine.match_id().0,
                    recipient: viewer,
                    rules: engine.card_pack().ruleset().hash(),
                    content: engine.card_pack().canonical_hash(),
                    schema: crate::recipient::CURSOR_SCHEMA,
                },
                crate::recipient::Position {
                    sequence: 0,
                    digest: vizier_core::Hash256::ZERO,
                },
            )
            .unwrap();
            let view = engine
                .player_view(&mut projection, cursor, |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                })
                .expect("dungeon player view");
            let graph = view.recipient().graph();
            assert_eq!(
                view.view().venture.is_some(),
                engine.in_flight.is_some() && viewer == PlayerId(1)
            );
            if engine.in_flight.is_some() && viewer != PlayerId(1) {
                assert!(graph.pending_venture.is_some());
            }
            let truth = test_support::recipient_truth(engine, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([55; 16]),
                [56; 32],
                engine.pack.clone(),
                graph,
                &truth,
            )
            .unwrap_or_else(|error| {
                panic!(
                    "independent dungeon root viewer={viewer:?} pending={:?}: {error:?}",
                    graph.pending_venture
                )
            });
            for player in [PlayerId(1), PlayerId(2)] {
                let original = engine
                    .state
                    .active_instance()
                    .dungeons
                    .get(&player)
                    .cloned()
                    .unwrap_or_default();
                let rebuilt = root
                    .state
                    .active_instance()
                    .dungeons
                    .get(&player)
                    .cloned()
                    .unwrap_or_default();
                assert_eq!(original.completed, rebuilt.completed);
                assert_eq!(
                    original
                        .visit
                        .map(|visit| (visit.definition(), visit.room())),
                    rebuilt
                        .visit
                        .map(|visit| (visit.definition(), visit.room()))
                );
            }
            if let Some(pending) = &graph.pending_venture {
                let cursor = root.in_flight.as_ref().unwrap();
                let outcome = crate::game::resolution_evaluation::pending_outcome(&root, cursor);
                let MagicOutcome::SuspendedVenture(choice) = outcome else {
                    panic!("fresh root venture");
                };
                assert_eq!(pending.options, choice.options);
                let meta = crate::MagicCommandMeta {
                    player: choice.player,
                    actor: vizier_core::ActorId(u64::from(choice.player.0)),
                    ..cursor.meta
                };
                let result = root.submit(meta, choice.choose(choice.options[0]).unwrap());
                assert!(
                    matches!(result, MagicOutcome::Committed(_)),
                    "fresh root answered: {result:?}"
                );
                let before = root.player(PlayerId(1)).unwrap().life;
                let mut driver = Driver::new();
                driver.next_command = 100;
                driver.resolve(&mut root);
                assert_ne!(
                    before,
                    root.player(PlayerId(1)).unwrap().life,
                    "root executes its ordinary room ability"
                );
            }
        }
    }

    pub(in crate::game::dungeon) mod dungeon_room_effect_tests {
        // Room effects use the ordinary Oracle compiler and issued-choice machinery.
        use crate::game::test_support::{self, Driver};
        use crate::state::ZoneKind;
        use crate::{
            AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, VentureOption,
        };
        use vizier_core::{MatchId, PlayerId};
        pub(in crate::game::dungeon) const DEVICE: &str = "00000000-0000-4000-8000-00000000d022";
        fn pack(effect: &str) -> CardPack {
            let dungeon = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d021","name":"Generic Resource Dungeon","layout":"normal","type_line":"Dungeon","oracle_text":format!("Entry — {effect} (Leads to: Bottom)\nBottom — You gain 1 life.")});
            let device = serde_json::json!({"oracle_id":DEVICE,"name":"Generic Venture Artifact","layout":"normal","type_line":"Artifact","oracle_text":"{0}: Venture into the dungeon."});
            let sources = format!("{}\n{dungeon}\n{device}", test_support::CARDS);
            CardPack::from_json_lines(&sources).unwrap()
        }
        pub(in crate::game::dungeon) fn enter(
            engine: &mut MagicEngine,
            driver: &mut Driver,
            source: vizier_core::ObjectId,
        ) {
            driver.commit(
                engine,
                PlayerId(1),
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source,
                        ability_ordinal: 0,
                    },
                },
            );
            driver.pass_holder(engine);
            let MagicOutcome::SuspendedVenture(choice) = driver.pass_holder(engine) else {
                panic!("issued dungeon choice");
            };
            let dungeon = *engine.pack.catalog().dungeons.keys().next().unwrap();
            driver.commit(
                engine,
                choice.player,
                choice.choose(VentureOption::Dungeon(dungeon)).unwrap(),
            );
        }
        pub(in crate::game::dungeon) fn answer(
            engine: &mut MagicEngine,
            driver: &mut Driver,
            choice: &crate::PendingObjectGroupDecision,
            objects: Vec<vizier_core::ObjectId>,
        ) -> MagicOutcome {
            assert_resource_views(engine, choice);
            driver.checkpoint(engine);
            driver.submit(
                engine,
                choice.player,
                MagicCommand::ChooseObjectGroup {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    objects,
                },
                String::new(),
            )
        }
        fn assert_resource_views(engine: &MagicEngine, choice: &crate::PendingObjectGroupDecision) {
            let active = engine.in_flight.as_ref().unwrap();
            crate::game::resolution_evaluation::resource_payment_ordinal(
                engine,
                active.subject.object(),
                active.evaluation.as_ref().unwrap(),
            )
            .expect("phase independently derived from production IR");
            for viewer in [PlayerId(1), PlayerId(2)] {
                let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
                let cursor = crate::recipient::ObservationCursor::new(
                    crate::recipient::StreamScope {
                        session: engine.match_id().0,
                        recipient: viewer,
                        rules: engine.pack.ruleset().hash(),
                        content: engine.pack.canonical_hash(),
                        schema: crate::recipient::CURSOR_SCHEMA,
                    },
                    crate::recipient::Position {
                        sequence: 0,
                        digest: vizier_core::Hash256::ZERO,
                    },
                )
                .unwrap();
                let view = engine
                    .player_view(&mut projection, cursor, |player, kind| {
                        Some(crate::SemanticLocation {
                            region: crate::SemanticRegionHandle(
                                u64::from(player.0) * 10 + kind as u64 + 1,
                            ),
                            container: None,
                        })
                    })
                    .unwrap_or_else(|error| {
                        panic!(
                            "resource payment PlayerView viewer={viewer:?} chooser={:?}: {error:?}",
                            choice.player
                        )
                    });
                let graph = view.recipient().graph();
                if viewer == choice.authority {
                    let pending = graph
                        .pending_object_group
                        .as_ref()
                        .expect("exported typed resource phase");
                    assert!(pending.resource_payment.is_some());
                    assert_eq!(pending.decision_player, choice.player);
                } else {
                    assert!(
                        graph
                            .pending_object_group
                            .as_ref()
                            .unwrap()
                            .candidates
                            .is_empty()
                    );
                }
                let truth = test_support::recipient_truth(engine, graph);
                let mut root = MagicEngine::from_semantic_graph(
                    MatchId([77; 16]),
                    [78; 32],
                    engine.pack.clone(),
                    graph,
                    &truth,
                )
                .unwrap_or_else(|error| {
                    panic!(
                        "resource root viewer={viewer:?} chooser={:?}: {error:?}",
                        choice.player
                    )
                });
                if viewer == choice.authority {
                    let rebuilt = root
                        .pending_object_group_decision()
                        .expect("fresh resource decision");
                    assert_eq!(
                        (
                            rebuilt.player,
                            rebuilt.minimum,
                            rebuilt.maximum,
                            rebuilt.ordered
                        ),
                        (
                            choice.player,
                            choice.minimum,
                            choice.maximum,
                            choice.ordered
                        )
                    );
                    assert_eq!(rebuilt.candidates.len(), choice.candidates.len());
                    let before = root.player(choice.player).unwrap().life;
                    let objects = if rebuilt.minimum == 0 {
                        Vec::new()
                    } else {
                        vec![rebuilt.candidates[0]]
                    };
                    let meta = crate::MagicCommandMeta {
                        player: rebuilt.player,
                        ..root.in_flight.as_ref().unwrap().meta
                    };
                    let stale = root.submit(
                        meta,
                        MagicCommand::ChooseObjectGroup {
                            decision_id: vizier_core::DecisionId(u64::MAX),
                            decision_revision: rebuilt.expected_revision,
                            objects: objects.clone(),
                        },
                    );
                    assert!(matches!(stale, MagicOutcome::Rejected(_)));
                    let outcome = root.submit(
                        meta,
                        MagicCommand::ChooseObjectGroup {
                            decision_id: rebuilt.id,
                            decision_revision: rebuilt.expected_revision,
                            objects,
                        },
                    );
                    assert!(
                        matches!(
                            outcome,
                            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
                        ),
                        "resource root answer: {outcome:?}"
                    );
                    let expected_loss = if rebuilt.minimum == 0 { 2 } else { 0 };
                    assert_eq!(
                        root.player(choice.player).unwrap().life.get(),
                        before.get() - expected_loss
                    );

                    let mut wrong = graph.clone();
                    wrong
                        .pending_object_group
                        .as_mut()
                        .unwrap()
                        .resource_payment = Some(u16::MAX);
                    assert!(
                        MagicEngine::from_semantic_graph(
                            MatchId([77; 16]),
                            [78; 32],
                            engine.pack.clone(),
                            &wrong,
                            &truth
                        )
                        .is_err()
                    );
                }
            }
        }
        pub(crate) fn assert_resource_rooms() {
            let (mut engine, _, mut driver, objects, _) = test_support::setup_battlefield_with_pack(
                MatchId([66; 16]),
                pack("Each player loses 2 life unless they discard a card."),
                &[DEVICE],
                &[],
            );
            enter(&mut engine, &mut driver, objects[0]);
            driver.resolve(&mut engine);
            assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 18);
            assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 18);
            let (mut engine, _, mut driver, objects, others) =
                test_support::setup_battlefield_with_pack(
                    MatchId([67; 16]),
                    pack(
                        "Each player loses 2 life unless they sacrifice a creature, artifact, or land of their choice.",
                    ),
                    &[DEVICE],
                    &[test_support::BEARS],
                );
            enter(&mut engine, &mut driver, objects[0]);
            driver.pass_holder(&mut engine);
            let outcome = driver.pass_holder(&mut engine);
            let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
                panic!("first resource choice: {outcome:?}");
            };
            assert!(choice.candidates.contains(&objects[0]));
            assert_eq!(choice.minimum, 0);
            assert_eq!(choice.maximum, 1);
            let MagicOutcome::SuspendedObjectGroup(next) =
                answer(&mut engine, &mut driver, &choice, vec![])
            else {
                panic!("second player resource choice");
            };
            assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 18);
            assert_eq!(next.player, PlayerId(2));
            assert!(next.candidates.contains(&others[0]));
            assert!(matches!(
                answer(&mut engine, &mut driver, &next, vec![others[0]]),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
            assert!(engine.state.active_object(others[0]).is_none());
            let (mut engine, _, mut driver, objects, _) = test_support::setup_battlefield_with_pack(
                MatchId([68; 16]),
                pack("Discard a card and sacrifice a creature, an artifact, and a land."),
                &[DEVICE, test_support::BEARS],
                &[],
            );
            let battlefield = engine.location(ZoneKind::Battlefield, None);
            let mut controlled = engine
                .objects_in(battlefield)
                .iter()
                .copied()
                .filter(|object| engine.owner(*object) == Some(PlayerId(1)))
                .collect::<Vec<_>>();
            controlled.sort_unstable();
            let land = *controlled.iter().find(|id| !objects.contains(id)).unwrap();
            enter(&mut engine, &mut driver, objects[0]);
            driver.pass_holder(&mut engine);
            let outcome = driver.pass_holder(&mut engine);
            let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
                panic!("first mandatory sacrifice choice: {outcome:?}");
            };
            assert_eq!(choice.minimum, 1);
            assert_eq!(choice.candidates, controlled);
            let MagicOutcome::SuspendedObjectGroup(second) =
                answer(&mut engine, &mut driver, &choice, vec![land])
            else {
                panic!("second mandatory sacrifice choice");
            };
            let mut remaining = [objects[0], objects[1]];
            remaining.sort_unstable();
            assert_eq!(second.candidates, remaining);
            let MagicOutcome::SuspendedObjectGroup(artifact) =
                answer(&mut engine, &mut driver, &second, vec![objects[1]])
            else {
                panic!("mandatory artifact choice");
            };
            assert_eq!(artifact.candidates, [objects[0]]);
            assert!(matches!(
                answer(&mut engine, &mut driver, &artifact, vec![objects[0]]),
                MagicOutcome::Committed(_)
            ));
            for object in [objects[0], objects[1], land] {
                assert!(engine.state.active_object(object).is_none());
            }
            assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Stack, None))
                    .is_empty()
            );
        }
    }
}
