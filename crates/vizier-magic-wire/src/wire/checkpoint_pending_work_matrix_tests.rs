use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::state::{
    BoundaryStage, CardComponentId, DamageEvent, DamageRecipient, DamageSourceAssignment, EffectId,
    FlowAddress, FlowId, GameInstanceId, ManaKind, ModeId, ObjectReference, StackChoices,
    TriggerId, TypedValue, VariableId,
};
use crate::{
    AbilityActivation, BoundaryGameFrame, BoundaryObservedTrigger, BoundaryTurnStart, BoundaryWork,
    DamageAffected, DamageInterception, DamageInterceptionKind, DamageInterceptionOption,
    DiscardPlacementSelection, ManaAbilityActivation, ObjectGroupChoiceKind, ObjectGroupChoiceSpec,
    ObjectGroupSelection, PendingTargetGroup, PlayerChoicePurpose, ReplacementChoiceKind,
    RuleReplacementProposal, RuleReplacementSelection, Target,
};
use vizier_content_magic::{AbilityDefId, ProgramId, TextWordDomain};
use vizier_core::{CheckedI64, EventSeq};

use crate::wire::variant_coverage::{assert_covered, variant_names};

variant_names!(stage_name, STAGES, InFlightStage, {
    InFlightStage::VentureChoice { .. } => venture_choice,
    InFlightStage::ValueChoice { .. } => value_choice,
    InFlightStage::CoinFlipDecision { .. } => coin_flip_decision,
    InFlightStage::EntryValues(_) => entry_values,
    InFlightStage::TriggerOrder { .. } => trigger_order,
    InFlightStage::Modes { .. } => modes,
    InFlightStage::Variables { .. } => variables,
    InFlightStage::Targets { .. } => targets,
    InFlightStage::ObjectChoice { .. } => object_choice,
    InFlightStage::PlayerChoice { .. } => player_choice,
    InFlightStage::TapStateChoice { .. } => tap_state,
    InFlightStage::TextWordChoice { .. } => text_word,
    InFlightStage::ManaAbilityChoice { .. } => mana_ability,
    InFlightStage::DamageOrder { .. } => damage_order,
    InFlightStage::ReplacementChoice { .. } => replacement,
    InFlightStage::ObjectGroupChoice { .. } => object_group,
    InFlightStage::ComponentChoice { .. } => component,
    InFlightStage::DiscardPlacementChoice { .. } => discard_placement,
    InFlightStage::Payment(_) => payment,
    InFlightStage::ProliferateChoice { .. } => proliferate_choice,
});

variant_names!(subject_name, SUBJECTS, InFlightSubject, {
    InFlightSubject::Cast(_) => cast,
    InFlightSubject::CastBack(_) => cast_back,
    InFlightSubject::PlayLand(_) => play_land,
    InFlightSubject::ActivatedAbility(_) => activated_ability,
    InFlightSubject::ResolutionAbility(_) => resolution_ability,
    InFlightSubject::ResolutionSpell(_) => resolution_spell,
    InFlightSubject::ReturnEntry(_) => return_entry,
    InFlightSubject::SpecialAction(_) => special_action,
    InFlightSubject::TurnUntap(_) => turn_untap,
    InFlightSubject::CombatDamage => combat_damage,
    InFlightSubject::CombatDamageAssignment => combat_damage_assignment,
    InFlightSubject::CombatDeclaration => combat_declaration,
    InFlightSubject::TurnBoundary => turn_boundary,
    InFlightSubject::TriggerPlacement(_) => trigger_placement,
    InFlightSubject::OpeningHand => opening_hand,
});

variant_names!(purpose_name, PURPOSES, PlayerChoicePurpose, {
    PlayerChoicePurpose::Clash => clash,
    PlayerChoicePurpose::Gift(_) => gift,
    PlayerChoicePurpose::ResolutionOpponent => resolution_sacrifice,
    PlayerChoicePurpose::TargetChooser(_) => target_chooser,
    PlayerChoicePurpose::ResolutionNumber(_) => resolution_number,
    PlayerChoicePurpose::ModeChooser(_) => mode_chooser,
    PlayerChoicePurpose::CostRecipient(_) => cost_recipient,
});

variant_names!(proposal_name, PROPOSALS, RuleReplacementProposal, {
    RuleReplacementProposal::Draw { .. } => draw,
    RuleReplacementProposal::Turn { .. } => turn,
    RuleReplacementProposal::LifeGain { .. } => life_gain,
    RuleReplacementProposal::CountedEvent { .. } => counted_event,
    RuleReplacementProposal::TokenCreation { .. } => token_creation,
    RuleReplacementProposal::DeathZoneMove { .. } => death_zone_move,
    RuleReplacementProposal::Destruction { .. } => destruction,
});

variant_names!(boundary_stage_name, BOUNDARY_STAGES, BoundaryStage, {
    BoundaryStage::StateBasedActions => state_based_actions,
    BoundaryStage::TriggerCollection => trigger_collection,
    BoundaryStage::TriggerPlacement => trigger_placement,
    BoundaryStage::PriorityGrant => priority_grant,
    BoundaryStage::SubgameReturn => subgame_return,
    BoundaryStage::Evaluation => evaluation,
});

fn id(index: u32) -> ObjectId {
    ObjectId::from_parts(index, 1)
}

fn flow_address() -> FlowAddress {
    FlowAddress {
        game: GameInstanceId::from_index(1),
        flow: FlowId::from_parts(2, 1),
    }
}

fn choices() -> StackChoices {
    StackChoices {
        modes: vec![ModeId(1)],
        variables: BTreeMap::from([(VariableId(0), CheckedI64::new(3))]),
        ordered_objects: vec![ObjectReference::Live(id(9))],
        ..StackChoices::default()
    }
}

fn draw_proposal() -> RuleReplacementProposal {
    RuleReplacementProposal::Draw {
        player: PlayerId(2),
        occurrence: 1,
    }
}

fn turn_proposal() -> RuleReplacementProposal {
    RuleReplacementProposal::Turn {
        player: PlayerId(1),
        extra_turn: true,
        occurrence: 2,
        source: Some(ObjectReference::Live(id(24))),
    }
}

fn replacement_option(kind: ReplacementChoiceKind) -> PendingReplacementOption {
    PendingReplacementOption {
        id: 1,
        kind,
        source: Some(id(24)),
        effect: None,
    }
}

fn group_choice() -> ObjectGroupChoiceSpec {
    ObjectGroupChoiceSpec {
        source: Some(id(25)),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum: 1,
        maximum: 2,
        ordered: true,
        candidates: vec![id(26), id(27)],
    }
}

fn prevention(effect: EffectId) -> DamageInterceptionOption {
    DamageInterceptionOption {
        id: 1,
        interception: DamageInterception::Effect(effect),
        kind: DamageInterceptionKind::Prevention,
        source: Some(id(23)),
    }
}

fn stages() -> Vec<InFlightStage> {
    let effect = EffectId::from_parts(3, 1);
    vec![
        InFlightStage::EntryValues(Box::new(vizier_magic::EntryValueProgress {
            chosen: vec![Some(TypedValue::Player(PlayerId(2))), None],
            copy: None,
            designations: Vec::new(),
            copy_sources: Vec::new(),
        })),
        InFlightStage::TriggerOrder {
            candidates: vec![TriggerId(4), TriggerId(9)],
        },
        InFlightStage::Modes {
            minimum: 1,
            maximum: 2,
            modes: vec![ModeId(0), ModeId(2)],
            gift: vizier_magic::state::GiftPromise::Promised(PlayerId(2)),
        },
        InFlightStage::Variables {
            variables: vec![PendingVariable {
                allowed_values: Vec::new(),
                id: VariableId(1),
                minimum: CheckedI64::new(1),
                maximum: CheckedI64::new(5),
            }],
            choices: choices(),
        },
        InFlightStage::Targets {
            groups: vec![PendingTargetGroup {
                id: 1,
                minimum: 1,
                maximum: 2,
                ordered: true,
                allow_repeated: false,
                candidate_partitions: Vec::new(),
                relations: Vec::new(),
                legal_targets: vec![Target::Player(PlayerId(2)), Target::Object(id(11))],
            }],
            choices: choices(),
        },
        InFlightStage::ValueChoice {
            candidates: vec![
                crate::state::DecisionValue::Color(crate::state::Color::Green),
                crate::state::DecisionValue::Bool(false),
            ],
        },
        InFlightStage::CoinFlipDecision {
            target: PlayerId(2),
            controller: PlayerId(1),
            stake: 8,
        },
        InFlightStage::ObjectChoice {
            candidates: vec![id(12), id(13)],
            chosen: vec![id(12)],
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(1), PlayerId(2)],
            purpose: PlayerChoicePurpose::ResolutionOpponent,
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(2)],
            purpose: PlayerChoicePurpose::Gift(choices()),
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(2)],
            purpose: PlayerChoicePurpose::TargetChooser(choices()),
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(1)],
            purpose: PlayerChoicePurpose::ResolutionNumber(choices()),
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(2)],
            purpose: PlayerChoicePurpose::Clash,
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(2)],
            purpose: PlayerChoicePurpose::ModeChooser(choices()),
        },
        InFlightStage::PlayerChoice {
            candidates: vec![PlayerId(2)],
            purpose: PlayerChoicePurpose::CostRecipient(choices()),
        },
        InFlightStage::TapStateChoice {
            target: id(14),
            optional_untap: Some(OptionalUntapProgress {
                constrained_choices: vec![id(15)],
                remaining: vec![id(16)],
                kept_tapped: vec![id(17)],
            }),
        },
        InFlightStage::TapStateChoice {
            target: id(14),
            optional_untap: None,
        },
        InFlightStage::TextWordChoice {
            target: id(18),
            domain: TextWordDomain::Color,
        },
        InFlightStage::ManaAbilityChoice {
            lands: vec![id(19), id(20)],
        },
        InFlightStage::DamageOrder {
            proposal: DamageEvent {
                results: Vec::new(),
                assignments: vec![DamageSourceAssignment {
                    source: ObjectReference::Live(id(21)),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![DamageRecipient::Object {
                        object: id(22),
                        amount: CheckedI64::new(2),
                    }],
                    exceptions: crate::state::DamageExceptions::default(),
                }],
                prevention: Vec::new(),
            },
            choices: vec![DamageInterception::Effect(effect)],
            affected: DamageAffected::Object(id(22)),
            options: vec![prevention(effect)],
        },
        InFlightStage::ReplacementChoice {
            proposal: draw_proposal(),
            options: vec![replacement_option(ReplacementChoiceKind::SkipDraw)],
        },
        InFlightStage::ReplacementChoice {
            proposal: turn_proposal(),
            options: vec![replacement_option(ReplacementChoiceKind::SkipTurn)],
        },
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::LifeGain {
                player: PlayerId(2),
                amount: 3,
                occurrence: 1,
            },
            options: vec![replacement_option(ReplacementChoiceKind::LifeGainWithDraw)],
        },
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::TokenCreation {
                player: PlayerId(2),
                occurrence: 0,
                input: None,
                groups: vec![(1, None)],
            },
            options: vec![replacement_option(
                ReplacementChoiceKind::CopyAttachedTokens,
            )],
        },
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::CountedEvent {
                player: PlayerId(2),
                occurrence: 1,
            },
            options: vec![replacement_option(ReplacementChoiceKind::CountMultiplied)],
        },
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::DeathZoneMove {
                target: id(32),
                player: PlayerId(2),
                prior_objects: vec![id(33)],
            },
            options: vec![replacement_option(ReplacementChoiceKind::DeathExile)],
        },
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::Destruction {
                target: id(32),
                player: PlayerId(2),
                prior_objects: vec![id(33)],
            },
            options: vec![PendingReplacementOption {
                id: 1,
                kind: ReplacementChoiceKind::Regeneration,
                source: None,
                effect: Some(effect),
            }],
        },
        InFlightStage::ObjectGroupChoice {
            source: Some(id(25)),
            kind: ObjectGroupChoiceKind::CostPayment,
            minimum: 1,
            maximum: 2,
            ordered: false,
            candidates: vec![id(26), id(27)],
        },
        InFlightStage::VentureChoice {
            options: vec![crate::VentureOption::Dungeon(
                vizier_content_magic::CardDefId::from_index(1),
            )],
        },
        InFlightStage::ProliferateChoice {
            objects: vec![id(26), id(27)],
            players: vec![PlayerId(1), PlayerId(2)],
        },
        InFlightStage::ComponentChoice {
            source: Some(id(28)),
            candidates: vec![
                CardComponentId::from_index(3),
                CardComponentId::from_index(4),
            ],
            chosen: Some(CardComponentId::from_index(4)),
        },
        InFlightStage::DiscardPlacementChoice {
            source: Some(id(29)),
            cards: vec![id(30), id(31)],
        },
        InFlightStage::Payment(choices()),
    ]
}

fn subjects() -> Vec<InFlightSubject> {
    vec![
        InFlightSubject::Cast(id(40)),
        InFlightSubject::CastBack(id(40)),
        InFlightSubject::PlayLand(id(41)),
        InFlightSubject::ActivatedAbility(AbilityActivation {
            source: id(41),
            ability_ordinal: 2,
        }),
        InFlightSubject::ResolutionAbility(id(42)),
        InFlightSubject::ResolutionSpell(id(43)),
        InFlightSubject::SpecialAction(EffectId::from_parts(5, 2)),
        InFlightSubject::TurnUntap(id(44)),
        InFlightSubject::ReturnEntry(id(45)),
        InFlightSubject::CombatDamage,
        InFlightSubject::CombatDamageAssignment,
        InFlightSubject::CombatDeclaration,
        InFlightSubject::TurnBoundary,
        InFlightSubject::TriggerPlacement(flow_address()),
        InFlightSubject::OpeningHand,
    ]
}

fn suspended_cast() -> MagicEngine {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    engine
}

/// Populates every stored selection so an omitted field cannot round-trip as empty.
fn populated_in_flight(engine: &MagicEngine) -> InFlightAction {
    let mut value = engine
        .serialization_record()
        .in_flight
        .expect("suspended cast");
    value.decision_player = PlayerId(2);
    value.activated_mana_abilities = vec![ManaAbilityActivation {
        source: id(50),
        ability_ordinal: 1,
        mana_kind: Some(ManaKind::Red.into()),
        sacrifice: Some(id(51)),
        counters_removed: None,
    }];
    value.activated_special_mana = vec![EffectId::from_parts(6, 1)];
    value.object_group_selections = vec![ObjectGroupSelection {
        choice: group_choice(),
        objects: vec![id(27), id(26)],
    }];
    value.discard_placement_selections = vec![DiscardPlacementSelection {
        source: Some(id(29)),
        cards: vec![id(30), id(31)],
        library_top: vec![id(31)],
    }];
    value.rule_replacement_selections = vec![
        RuleReplacementSelection {
            proposal: draw_proposal(),
            selected: Some(replacement_option(ReplacementChoiceKind::SkipDraw)),
            applied_program: Some(ProgramId::from_index(3)),
        },
        RuleReplacementSelection {
            proposal: turn_proposal(),
            selected: Some(replacement_option(ReplacementChoiceKind::SkipTurn)),
            applied_program: None,
        },
    ];
    value
}

fn assert_in_flight_round_trips(value: &InFlightAction) {
    let decoded = decode_in_flight(encode_in_flight(value), MatchId([6; 16]))
        .unwrap_or_else(|error| panic!("{} in-flight: {error:?}", stage_name(&value.stage)));
    assert_eq!(&decoded, value);
}

#[test]
fn every_in_flight_stage_subject_and_selection_round_trips() {
    let engine = suspended_cast();
    let base = populated_in_flight(&engine);
    let mut seen_stages = BTreeSet::new();
    let mut seen_purposes = BTreeSet::new();
    let mut seen_proposals = BTreeSet::new();
    for selection in &base.rule_replacement_selections {
        seen_proposals.insert(proposal_name(&selection.proposal));
    }
    for stage in stages() {
        seen_stages.insert(stage_name(&stage));
        match &stage {
            InFlightStage::PlayerChoice { purpose, .. } => {
                seen_purposes.insert(purpose_name(purpose));
            }
            InFlightStage::ReplacementChoice { proposal, .. } => {
                seen_proposals.insert(proposal_name(proposal));
            }
            _ => {}
        }
        let mut value = base.clone();
        value.stage = stage;
        assert_in_flight_round_trips(&value);
    }
    let mut seen_subjects = BTreeSet::new();
    for subject in subjects() {
        seen_subjects.insert(subject_name(&subject));
        let mut value = base.clone();
        value.subject = subject;
        assert_in_flight_round_trips(&value);
    }

    assert_covered("in-flight stage", STAGES, &seen_stages);
    assert_covered("in-flight subject", SUBJECTS, &seen_subjects);
    assert_covered("player-choice purpose", PURPOSES, &seen_purposes);
    assert_covered("rule replacement proposal", PROPOSALS, &seen_proposals);
}

fn populated_boundary_work(engine: &MagicEngine, stage: BoundaryStage) -> BoundaryWork {
    BoundaryWork {
        meta: meta(engine, 3),
        working_state: engine.state().clone(),
        events: engine
            .batches()
            .last()
            .expect("committed batch")
            .events
            .clone(),
        observed_triggers: vec![BoundaryObservedTrigger {
            address: flow_address(),
            ability: AbilityDefId::from_index(3),
            program: ProgramId::from_index(17),
            source: ObjectReference::Live(id(60)),
            controller: PlayerId(2),
            caused_by: EventSeq(4),
            captured: vec![TypedValue::Bool(true), TypedValue::Player(PlayerId(1))],
        }],
        frame: BoundaryGameFrame {
            address: flow_address(),
            turn_start: Some(BoundaryTurnStart {
                player: PlayerId(1),
                untapped_lands: CheckedI64::new(2),
            }),
            priority_holder: Some(PlayerId(2)),
        },
        parent: Some(EventSeq(5)),
        observed_through: Some(EventSeq(4)),
        stage,
        completed_iterations: 3,
        completed_slices: 2,
        work_budget: 64,
        evaluation: None,
    }
}

#[test]
fn every_boundary_work_stage_and_frame_round_trips() {
    let engine = suspended_cast();
    let pack = fixture_pack();
    let mut seen = BTreeSet::new();
    for stage in [
        BoundaryStage::StateBasedActions,
        BoundaryStage::TriggerCollection,
        BoundaryStage::TriggerPlacement,
        BoundaryStage::PriorityGrant,
        BoundaryStage::SubgameReturn,
        BoundaryStage::Evaluation,
    ] {
        let name = boundary_stage_name(&stage);
        seen.insert(name);
        let expected = populated_boundary_work(&engine, stage);
        let decoded = boundary::decode_boundary_work(
            boundary::encode_boundary_work(&expected),
            MatchId([6; 16]),
            &pack,
        )
        .unwrap_or_else(|error| panic!("{name} boundary work: {error:?}"));
        assert_eq!(decoded, expected);
    }
    assert_covered("boundary stage", BOUNDARY_STAGES, &seen);
}

/// Trigger collection, placement and priority grants finish inside one slice;
/// only state-based, subgame-return and evaluation work may be persisted.
#[test]
fn restore_rejects_boundary_stages_that_never_pause() {
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mut engine = MagicEngine::new_configured(
        MatchId([6; 16]),
        [21; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
        3,
    )
    .expect("engine");
    cast_bolt_at_second_player(&mut engine, mountain, bolt);
    let mut command_id = 3;
    commit_test_command(
        &mut engine,
        &mut command_id,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    engine.set_work_budget(1).expect("one iteration per slice");
    let yielded = engine.submit_tracked(
        player_meta(&engine, PlayerId(2), 4),
        MagicCommand::PassPriority,
    );
    assert!(matches!(yielded.outcome, MagicOutcome::WorkYield(_)));
    let checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice())
            .expect("state-based work checkpoint");
    decode_checkpoint_bytes(&checkpoint.encode_to_vec(), pack.clone())
        .expect("persistable state-based work restores");

    for stage in [
        wire::BoundaryStage::TriggerCollection,
        wire::BoundaryStage::TriggerPlacement,
        wire::BoundaryStage::PriorityGrant,
    ] {
        let mut transient = checkpoint.clone();
        transient
            .boundary_work
            .as_mut()
            .expect("boundary work")
            .stage = stage as i32;
        let Err(error) = decode_checkpoint_bytes(&transient.encode_to_vec(), pack.clone()) else {
            panic!("{stage:?} boundary work was accepted");
        };
        assert_eq!(error.kind, crate::WireErrorKind::InvalidBoundaryWork);
    }
}
