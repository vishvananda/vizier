use std::collections::{BTreeSet, VecDeque};

use vizier_content_magic::{AbilityDefId, PermanentType, ProgramId};
use vizier_core::{Hash256, ObjectId, PlayerId, StateRevision};
use vizier_rules::DurationKind;

use super::{decode_bound, decode_work, encode_bound, encode_work};
use crate::DamageInterception;
use crate::state::{
    ChosenSourceFilter, CoordinatedLandSelectionInstruction, CoordinatedLandSelectionPhase,
    CoordinatedLandSelectionTappedCreature, CounterHolder, CounterKindId, DamageEffectRemainder,
    DamageEvent, DamageInstruction, DamagePreventionProgress, DamageRecipient,
    DamageSourceAssignment, DiscardInstruction, DrawInstruction, DrawObservation, EffectId,
    EvaluatedProposal, EvaluatedTokenCopy, EvaluatedTokenCreation, EvaluatedZoneMove,
    EvaluationBlockStep, EvaluationBranch, EvaluationContinuation, EvaluationFrame,
    EvaluationGroup, EvaluationIteration, EvaluationRequest, EvaluationValue, EvaluationWork,
    GameInstanceId, ObjectLocation, ObjectReference, ProgramEvaluation, RegionId,
    SourceChoiceInstruction, TargetRef,
};
use crate::wire::variant_coverage::{assert_covered, variant_names};

variant_names!(value_name, VALUES, EvaluationValue, {
    EvaluationValue::VoteDomain(_) => vote_domain,
    EvaluationValue::CardName(_) => card_name,
    EvaluationValue::Color(_) => color,
    EvaluationValue::BasicLandType(_) => basic_land_type,
    EvaluationValue::DecisionOptions(_) => decision_options,
    EvaluationValue::CounterKindOptions(_) => counter_kind_options,
    EvaluationValue::CounterKind(_) => counter_kind,
    EvaluationValue::PendingChoice(_) => pending_choice,
    EvaluationValue::Bool(_) => bool,
    EvaluationValue::Int(_) => int,
    EvaluationValue::Player(_) => player,
    EvaluationValue::Ability(_) => ability,
    EvaluationValue::Object(_) => object,
    EvaluationValue::Region(_) => region,
    EvaluationValue::TokenDefinition(_) => token_definition,
    EvaluationValue::Duration(_) => duration,
    EvaluationValue::ScheduleBoundary(_) => schedule_boundary,
    EvaluationValue::EntryValueDomain(_) => entry_value_domain,
    EvaluationValue::CapturedRule(_) => captured_rule,
    EvaluationValue::CombatMembership(_) => combat_membership,
    EvaluationValue::Target(_) => target,
    EvaluationValue::TargetSet(_) => target_set,
    EvaluationValue::ObjectSet(_) => object_set,
    EvaluationValue::PlayerSet(_) => player_set,
    EvaluationValue::Subtype(_) => subtype,
    EvaluationValue::CreatureType(_) => creature_type,
    EvaluationValue::CreatureTypes(_) => creature_types,
    EvaluationValue::PlayerColors(_) => player_colors,
    EvaluationValue::DamageResult(_) => damage_result,
    EvaluationValue::ResolvedDamage(_) => resolved_damage,
});

variant_names!(duration_name, DURATIONS, DurationKind, {
    DurationKind::UntilEndOfTurn => until_end_of_turn,
    DurationKind::UntilEndOfCombat => until_end_of_combat,
    DurationKind::WhileSource => while_source,
    DurationKind::WhileSourceRemainsTapped => while_source_remains_tapped,
    DurationKind::WhileConditions(_) => while_conditions,
    DurationKind::UntilNextStep { .. } => until_next_step,
    DurationKind::UntilNextTurn { .. } => until_next_turn,
    DurationKind::Permanent => permanent,
    DurationKind::DuringNextTurn { .. } => during_next_turn,
    DurationKind::UntilOccurrence(_) => until_occurrence,
});

variant_names!(branch_name, BRANCHES, EvaluationBranch, {
    EvaluationBranch::Then => then,
    EvaluationBranch::Else => otherwise,
    EvaluationBranch::Iteration => iteration,
    EvaluationBranch::Simultaneous => simultaneous,
    EvaluationBranch::ZoneMoveThen => zone_move_then,
});

variant_names!(group_name, GROUPS, EvaluationGroup, {
    EvaluationGroup::Simultaneous { .. } => simultaneous,
    EvaluationGroup::ZoneMoveThen { .. } => zone_move_then,
});

variant_names!(proposal_name, PROPOSALS, EvaluatedProposal, {
    EvaluatedProposal::CounterChange { .. } => counter_change,
    EvaluatedProposal::CounterChangeBatch { .. } => counter_change_batch,
    EvaluatedProposal::Damage { .. } => damage,
    EvaluatedProposal::DamageBatch { .. } => damage_batch,
    EvaluatedProposal::Draw { .. } => draw,
    EvaluatedProposal::ZoneMove(_) => zone_move,
    EvaluatedProposal::ZoneMoveBatch { .. } => zone_move_batch,
    EvaluatedProposal::LifeChange { .. } => life_change,
    EvaluatedProposal::CreateToken(_) => create_token,
    EvaluatedProposal::CopyTokens(_) => copy_tokens,
    EvaluatedProposal::LoseGame(_) => lose_game,
});

variant_names!(request_name, REQUESTS, EvaluationRequest, {
    EvaluationRequest::AttackingCopies(_) => attacking_copies,
    EvaluationRequest::OutsideCard(_) => outside_card,
    EvaluationRequest::Clash(_) => clash,
    EvaluationRequest::PublicLibraryPiles(_) => public_library_piles,
    EvaluationRequest::CounterDistribution(_) => counter_distribution,
    EvaluationRequest::StackCopy(_) => stack_copy,
    EvaluationRequest::Retarget(_) => retarget,
    EvaluationRequest::BoundedPlayerDraws(_) => bounded_player_draws,
    EvaluationRequest::SimultaneousSacrifice(_) => simultaneous_sacrifice,
    EvaluationRequest::PlayersObjectSelection(_) => players_object_selection,
    EvaluationRequest::ObjectSelection(_) => object_selection,
    EvaluationRequest::Bidding(_) => bidding,
    EvaluationRequest::Vote(_) => vote,
    EvaluationRequest::Discover(_) => discover,
    EvaluationRequest::EntryDevour(_) => entry_devour,
    EvaluationRequest::EntryInteger(_) => entry_integer,
    EvaluationRequest::DrawCast(_) => draw_cast,
    EvaluationRequest::ResourcePayment(_) => resource_payment,
    EvaluationRequest::Venture(_) => venture,
    EvaluationRequest::BasicLandSearch(_) => basic_land_search,
    EvaluationRequest::RegionCardMove(_) => region_card_move,
    EvaluationRequest::ManaPayment(_) => mana_payment,
    EvaluationRequest::CounterPayment(_) => counter_payment,
    EvaluationRequest::AdjustExistingCounters(_) => adjust_existing_counters,
    EvaluationRequest::PerformBlight(_) => blight,
    EvaluationRequest::ValueChoice(_) => value_choice,
    EvaluationRequest::Draw(_) => draw,
    EvaluationRequest::MiracleReveal { .. } => miracle_reveal,
    EvaluationRequest::Discard(_) => discard,
    EvaluationRequest::ConniveDiscard(_) => connive_discard,
    EvaluationRequest::ConniveCounter(_) => connive_counter,
    EvaluationRequest::PhaseOutSubset(_) => phase_out_subset,
    EvaluationRequest::LibraryTopChoice(_) => library_top_choice,
    EvaluationRequest::Scry(_) => scry,
    EvaluationRequest::RandomHandLife(_) => random_hand_life,
    EvaluationRequest::ObjectCoinFlips(_) => object_coin_flips,
    EvaluationRequest::CalledCoinSeries(_) => called_coin_series,
    EvaluationRequest::LibraryMillWalk(_) => library_mill_walk,
    EvaluationRequest::SourceChoice(_) => source_choice,
    EvaluationRequest::Damage(_) => damage,
    EvaluationRequest::CoordinatedLandSelection(_) => coordinated_land_selection,
    EvaluationRequest::Populate(_) => populate,
    EvaluationRequest::CloakSubset(_) => cloak_subset,
    EvaluationRequest::Proliferate(_) => proliferate,
    EvaluationRequest::CounterChoice(_) => counter_choice,
});

variant_names!(source_choice_name, SOURCE_CHOICES, SourceChoiceInstruction, {
    SourceChoiceInstruction::Prevention(_) => prevention,
    SourceChoiceInstruction::Redirection(_) => redirection,
    SourceChoiceInstruction::GainLife => gain_life,
    SourceChoiceInstruction::Reflection => reflection,
    SourceChoiceInstruction::HalfPrevention => half_prevention,
    SourceChoiceInstruction::UnblockedCombat { .. } => unblocked_combat,
    SourceChoiceInstruction::Bind(_) => bind,
});

variant_names!(filter_name, FILTERS, ChosenSourceFilter, {
    ChosenSourceFilter::Any => any,
    ChosenSourceFilter::Color(_) => color,
    ChosenSourceFilter::PermanentTypes(_) => permanent_types,
});

variant_names!(observation_name, OBSERVATIONS, DrawObservation, {
    DrawObservation::RetainCard => retain_card,
    DrawObservation::RevealOnly => reveal_only,
    DrawObservation::RevealAndDiscardUnlessCardTypes { .. } => reveal_and_discard,
});

variant_names!(remainder_name, REMAINDERS, DamageEffectRemainder, {
    DamageEffectRemainder::Removed => removed,
    DamageEffectRemainder::PreventionShield(_) => prevention_shield,
    DamageEffectRemainder::ReplacementAmount(_) => replacement_amount,
});

variant_names!(interception_name, INTERCEPTIONS, DamageInterception, {
    DamageInterception::Effect(_) => effect,
    DamageInterception::EffectForObject { .. } => effect_for_object,
    DamageInterception::DeclineForObject { .. } => decline_for_object,
    DamageInterception::StaticAbility { .. } => static_ability,
    DamageInterception::StaticAbilityForOccurrence { .. } => static_ability_for_occurrence,
    DamageInterception::StaticAbilityForAffected { .. } => static_ability_for_affected,
    DamageInterception::CounterBacked { .. } => counter_backed,
    DamageInterception::ShieldCounter { .. } => shield_counter,
    DamageInterception::EffectPart { .. } => effect_part,
});

fn id(index: u32) -> ObjectId {
    ObjectId::from_parts(index, 1)
}

fn target(index: u32) -> TargetRef {
    TargetRef::Object(id(index))
}

fn location() -> ObjectLocation {
    ObjectLocation {
        region: RegionId::from_index(8),
        container: None,
    }
}

fn frame(branch: EvaluationBranch, group: Option<EvaluationGroup>) -> EvaluationFrame {
    EvaluationFrame {
        path: vec![EvaluationBlockStep {
            instruction: 3,
            branch,
        }],
        next: 4,
        iteration: (branch == EvaluationBranch::Iteration).then(|| EvaluationIteration {
            item: 2,
            values: vec![EvaluationValue::Target(target(40))],
            next: 5,
        }),
        group,
    }
}

/// Every value, branch, group and persisted proposal, without program checks.
fn continuation() -> EvaluationContinuation {
    let (_, mut value) = super::tests::scalar_fixture();
    value
        .registers
        .values
        .push(Some(EvaluationValue::BasicLandType(
            vizier_content_magic::BasicLandType::Island,
        )));
    value
        .registers
        .values
        .push(Some(EvaluationValue::VoteDomain(
            vizier_rules::VoteDomain::Named(vec!["time".into(), "knowledge".into()]),
        )));
    value.registers.values.extend([
        Some(EvaluationValue::CounterKind(CounterKindId(14))),
        Some(EvaluationValue::CounterKindOptions(Some(
            CounterHolder::Object(id(60)),
        ))),
    ]);
    value.state.validated_targets = BTreeSet::from([1, 2]);
    value.state.invalid_registers = BTreeSet::from([3]);
    value.state.captures.insert(0, EvaluationValue::Bool(true));
    value.state.invalid_captures = BTreeSet::from([4]);
    value.cursor.complete = true;
    value.failed = true;
    let simultaneous = EvaluationGroup::Simultaneous {
        maximum: 2,
        effects: vec![
            EvaluatedProposal::Damage {
                target: target(41),
                amount: 2,
            },
            EvaluatedProposal::Damage {
                target: TargetRef::Player(PlayerId(2)),
                amount: 1,
            },
        ],
    };
    let zone_move_then = EvaluationGroup::ZoneMoveThen {
        movement: EvaluatedZoneMove::ordinary(target(42), location(), PlayerId(1)),
        effects: vec![
            EvaluatedProposal::Draw {
                player: PlayerId(1),
                count: 2,
            },
            EvaluatedProposal::ZoneMove(EvaluatedZoneMove::ordinary(
                target(43),
                location(),
                PlayerId(2),
            )),
            EvaluatedProposal::ZoneMoveBatch {
                moves: vec![EvaluatedZoneMove::ordinary(
                    target(44),
                    location(),
                    PlayerId(1),
                )],
            },
        ],
    };
    let life_changes = EvaluationGroup::Simultaneous {
        maximum: 2,
        effects: vec![
            EvaluatedProposal::LifeChange {
                player: PlayerId(1),
                amount: -2,
            },
            EvaluatedProposal::LifeChange {
                player: PlayerId(2),
                amount: 0,
            },
        ],
    };
    let creations = EvaluationGroup::Simultaneous {
        maximum: 1,
        effects: vec![EvaluatedProposal::CreateToken(EvaluatedTokenCreation {
            definition: vizier_content_magic::TokenDefId::from_index(1),
            creation_x: Some(-1),
            creation_toughness: Some(4),
            controller: PlayerId(2),
            count: 3,
            tapped: true,
        })],
    };
    value.cursor.frames = vec![
        frame(EvaluationBranch::Simultaneous, Some(life_changes)),
        frame(EvaluationBranch::Simultaneous, Some(creations)),
        frame(
            EvaluationBranch::Simultaneous,
            Some(EvaluationGroup::Simultaneous {
                maximum: 1,
                effects: vec![EvaluatedProposal::CopyTokens(EvaluatedTokenCopy {
                    copied: ObjectReference::Live(id(7)),
                    definition: vizier_content_magic::TokenDefId::from_index(1),
                    controller: PlayerId(2),
                    count: 2,
                    tapped: true,
                })],
            }),
        ),
        frame(
            EvaluationBranch::Simultaneous,
            Some(EvaluationGroup::Simultaneous {
                maximum: 1,
                effects: vec![EvaluatedProposal::LoseGame(PlayerId(2))],
            }),
        ),
        frame(
            EvaluationBranch::Simultaneous,
            Some(EvaluationGroup::Simultaneous {
                maximum: 1,
                effects: vec![EvaluatedProposal::CounterChange {
                    target: target(45),
                    counter_kind: vizier_content_magic::CounterKind::Time.runtime_tag(),
                    amount: 1,
                }],
            }),
        ),
        frame(EvaluationBranch::Then, None),
        frame(EvaluationBranch::Else, None),
        frame(EvaluationBranch::Iteration, None),
        frame(EvaluationBranch::Simultaneous, Some(simultaneous)),
        frame(EvaluationBranch::ZoneMoveThen, Some(zone_move_then)),
    ];
    value
}

fn damage_progress() -> DamagePreventionProgress {
    let source = id(50);
    let mut progress = DamagePreventionProgress::new(DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: GameInstanceId::from_index(0),
                player: PlayerId(1),
                amount: 2_i64.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    });
    let effects = [0, 1, 2].map(|slot| EffectId::from_parts(slot, 1));
    progress.effects = vec![
        (effects[0], DamageEffectRemainder::Removed),
        (
            effects[1],
            DamageEffectRemainder::PreventionShield(3_i64.into()),
        ),
        (
            effects[2],
            DamageEffectRemainder::ReplacementAmount(4_i64.into()),
        ),
    ];
    progress
        .consumed
        .extend(effects.map(DamageInterception::Effect));
    progress.consumed.extend([
        DamageInterception::EffectForObject {
            effect: effects[0],
            object: id(53),
        },
        DamageInterception::DeclineForObject {
            effect: effects[1],
            object: id(54),
        },
        DamageInterception::StaticAbility {
            source,
            program: ProgramId::from_index(0),
        },
        DamageInterception::StaticAbilityForOccurrence {
            source,
            program: ProgramId::from_index(0),
            occurrence: 1,
        },
        DamageInterception::StaticAbilityForAffected {
            source,
            program: ProgramId::from_index(0),
            affected: crate::DamageAffected::Player(PlayerId(1)),
        },
        DamageInterception::CounterBacked {
            object: source,
            ability: AbilityDefId::from_index(0),
            counter: CounterKindId(1),
        },
        DamageInterception::ShieldCounter { object: source },
        DamageInterception::EffectPart {
            effect: effects[0],
            dealer: crate::state::DamageDealer::Live(source),
            affected: crate::DamageAffected::Player(PlayerId(1)),
            amount: 0_i64.into(),
        },
        DamageInterception::EffectPart {
            effect: effects[1],
            dealer: crate::state::DamageDealer::LastKnown(crate::state::LastKnownId::from_index(3)),
            affected: crate::DamageAffected::Object(id(54)),
            amount: 2_i64.into(),
        },
    ]);
    let shield = CounterKindId(u32::from(vizier_rules::CounterKind::Shield.tag()));
    progress
        .counter_changes
        .insert((source, CounterKindId(1)), (3_i64.into(), 1_i64.into()));
    progress
        .counter_changes
        .insert((source, shield), (1_i64.into(), 0_i64.into()));
    progress.life_gains.insert(PlayerId(1), 2_i64.into());
    progress.choices_applied = 3;
    progress
}

fn object_selection() -> EvaluationRequest {
    EvaluationRequest::ObjectSelection(crate::state::ObjectSelectionInstruction {
        player: PlayerId(1),
        candidates: vec![],
        count: 1,
        library_owner: Some(PlayerId(2)),
        search: true,
        by_chance: false,
        test: None,
        policy: vizier_rules::LibrarySelectionPolicy {
            require_count: true,
            ordered: true,
        },
    })
}

fn vote() -> EvaluationRequest {
    use crate::state::{VoteChoice, VotingBallots};
    let candidate = ObjectReference::Live(id(1));
    let retired = ObjectReference::LastKnown(crate::state::LastKnownId::from_index(1));
    let ballots = VotingBallots::from_parts(
        vec![PlayerId(1), PlayerId(2)],
        vec![
            VoteChoice::Object(candidate.clone()),
            VoteChoice::Object(retired.clone()),
        ],
        vec![Some(VoteChoice::Object(retired.clone())), None],
    )
    .expect("retained historical ballot");
    EvaluationRequest::Vote(Box::new(crate::state::VotingInstruction {
        controller: PlayerId(1),
        objects: vec![candidate],
        historical_objects: vec![retired],
        domain: vizier_rules::VoteDomain::Objects,
        optional_ballots: Vec::new(),
        partner: None,
        ballots: Some(ballots),
    }))
}

fn bidding_request() -> EvaluationRequest {
    use crate::state::{BidAction, BidTurn};
    let turn = |player, action| BidTurn {
        player: PlayerId(player),
        action,
    };
    EvaluationRequest::Bidding(Box::new(crate::state::BiddingInstruction {
        controller: PlayerId(1),
        fixed_zero: true,
        turns: vec![
            turn(2, BidAction::Offer(3)),
            turn(3, BidAction::Leave),
            turn(1, BidAction::Pass),
        ],
    }))
}

fn bounded_draw_request() -> EvaluationRequest {
    EvaluationRequest::BoundedPlayerDraws(crate::state::BoundedDrawBatch {
        controller: PlayerId(1),
        terms: vizier_content_magic::bounded_player_draws::Terms {
            maximum: 2,
            other_players_only: false,
            life_per_undrawn_card: 2,
        },
        progress: crate::state::BoundedDrawProgress {
            participants: vec![crate::state::BoundedDrawParticipant {
                player: PlayerId(1),
                chosen: Some(2),
                processed: 2,
                drawn: 1,
                draws_before: 4,
                payoff: Some(crate::state::BoundedDrawPayoff {
                    count: 2,
                    processed: 1,
                    drawn: 0,
                }),
            }],
            next_choice: 1,
            next_draw: 1,
            payoff_index: Some(0),
        },
    })
}

fn stack_copy_request() -> EvaluationRequest {
    EvaluationRequest::StackCopy(crate::state::StackCopyInstruction {
        source: crate::state::ObjectReference::Live(id(31)),
        controller: PlayerId(2),
        count: 2,
        loyalty_x: true,
        may_choose_new_targets: true,
        exceptions: Some(vizier_content_magic::TokenDefId::from_index(4)),
        permanent_exceptions: true,
    })
}

fn retarget_request() -> EvaluationRequest {
    EvaluationRequest::Retarget(Box::new(crate::state::RetargetInstruction {
        controller: PlayerId(2),
        target: crate::state::ObjectReference::Live(id(33)),
        chooser: Some(PlayerId(1)),
        rule: vizier_content_magic::RetargetRule::from_operand(0).expect("retarget rule"),
        named: Some(crate::state::ObjectReference::Live(id(34))),
    }))
}

fn counter_distribution_request() -> EvaluationRequest {
    EvaluationRequest::CounterDistribution(crate::state::CounterDistributionInstruction {
        chooser: PlayerId(1),
        counter: crate::state::CounterKindId(2),
        total: 3,
        candidates: vec![id(11), id(12)],
    })
}

fn players_object_selection_request() -> EvaluationRequest {
    EvaluationRequest::PlayersObjectSelection(crate::state::PlayersObjectSelectionInstruction {
        player: PlayerId(1),
        choosers: vizier_rules::ChoosingPlayers::Opponents,
        candidates: vec![id(21), id(22)],
        minimum: 0,
        maximum: 1,
        hands: true,
        answers: vec![crate::state::PlayerObjectAnswer {
            player: PlayerId(2),
            objects: vec![id(21)],
        }],
        descriptions: vec![vec![id(21)], vec![id(21), id(22)]],
        test: None,
    })
}

fn simultaneous_sacrifice_request() -> EvaluationRequest {
    EvaluationRequest::SimultaneousSacrifice(crate::state::SimultaneousSacrificeInstruction {
        player: PlayerId(1),
        pair: vizier_content_magic::simultaneous_sacrifice::SacrificePair {
            scope: vizier_content_magic::simultaneous_sacrifice::SacrificeScope::Opponents,
            domains: [
                vizier_content_magic::simultaneous_sacrifice::SacrificeDomain::ArtifactCreature,
                vizier_content_magic::simultaneous_sacrifice::SacrificeDomain::NonartifactCreature,
            ],
            count: 1,
        },
        maximum: 16,
        preparation: Some(crate::state::SacrificePreparation {
            players: vec![crate::state::SacrificeDomains {
                player: PlayerId(2),
                candidates: [vec![id(21)], vec![id(22), id(23)]],
            }],
            completed: vec![
                crate::state::SacrificeAnswer {
                    selected: Some(ObjectReference::Live(id(21))),
                    newly_eligible: vec![],
                },
                crate::state::SacrificeAnswer {
                    selected: None,
                    newly_eligible: vec![crate::state::LastKnownId::from_index(2)],
                },
            ],
        }),
    })
}

fn counter_choice() -> EvaluationRequest {
    EvaluationRequest::CounterChoice(crate::state::CounterChoiceInstruction {
        player: PlayerId(1),
        holders: vec![ObjectId::from_parts(53, 1)],
        destination: Some(ObjectId::from_parts(54, 1)),
        minimum: 0,
        donor: None,
        maximum: 70,
        kind: Some(CounterKindId(14)),
        picks: vec![crate::state::CounterNumberPick {
            holder: 0,
            kind: CounterKindId(14),
            number: 62,
            more: true,
        }],
    })
}

fn object_coin_flips() -> EvaluationRequest {
    EvaluationRequest::ObjectCoinFlips(crate::state::ObjectCoinFlipInstruction {
        player: PlayerId(1),
        objects: vec![id(55), id(56)],
        regeneration_allowed: true,
        next: 1,
        tails: vec![id(55)],
    })
}

fn entry_integer() -> EvaluationRequest {
    EvaluationRequest::EntryInteger(crate::state::EntryIntegerInstruction {
        complete: true,
        match_id: vizier_core::MatchId([4; 16]),
        mutations: vec![crate::state::ResolutionMutation::ZoneChanges(vec![
            crate::state::ZoneChangeRequest::retire(id(9)),
        ])],
        values: Vec::new(),
        answered: vec![id(9)],
        defenders: Vec::new(),
        recorded: Some(vec![id(9)]),
        copies_settled: false,
    })
}

fn clash() -> EvaluationRequest {
    EvaluationRequest::Clash(crate::state::ClashInstruction {
        controller: PlayerId(1),
        repeat_process: true,
        opponent: Some(PlayerId(2)),
        revealed: true,
        cards: vec![crate::state::ClashCard {
            player: PlayerId(1),
            object: ObjectId::from_parts(61, 1),
            mana_value: 7,
            bottom: Some(true),
        }],
    })
}

fn mana_payment_answer() -> EvaluationRequest {
    EvaluationRequest::ManaPayment(crate::state::ManaPaymentInstruction {
        player: PlayerId(1),
        cost: vec![
            crate::state::ManaRequirement::Colored(crate::state::Color::Blue, 1.into()),
            crate::state::ManaRequirement::Generic(2.into()),
        ],
        settlement: crate::state::ManaPaymentSettlement::Answer(4),
    })
}

/// A coordinated land selection with one creature of each player tapped.
fn coordinated_land_selection() -> EvaluationRequest {
    EvaluationRequest::CoordinatedLandSelection(CoordinatedLandSelectionInstruction {
        controller: PlayerId(1),
        players: vec![PlayerId(1), PlayerId(2)],
        phase: CoordinatedLandSelectionPhase::ChoosePlains {
            player: 1,
            creature: 1,
        },
        tapped: vec![
            CoordinatedLandSelectionTappedCreature {
                player: PlayerId(1),
                creature: id(56),
            },
            CoordinatedLandSelectionTappedCreature {
                player: PlayerId(2),
                creature: id(57),
            },
        ],
        chosen_plains: vec![id(58)],
    })
}

fn public_library_piles() -> EvaluationRequest {
    EvaluationRequest::PublicLibraryPiles(crate::state::PublicLibraryPileRequest {
        controller: PlayerId(1),
        count: 5,
        opponent_separates: false,
        window: vec![id(11), id(12), id(13)],
        phase: crate::state::PublicLibraryPilePhase::OrderGraveyard {
            opponent: PlayerId(2),
            first: 0b100,
            choose_second: false,
        },
    })
}

fn offer_face() -> vizier_rules::OfferFace {
    vizier_rules::OfferFace {
        card_types: 3,
        excluded_types: 4,
        colors: 8,
        exact_value: true,
        transformed: false,
        minimum_value: 1,
        types: vizier_rules::FaceTypes::SubtypeOrEvery,
        nonlegendary: true,
        name_cast_this_turn: true,
    }
}

fn requests() -> VecDeque<EvaluationRequest> {
    let creature = PermanentType::Creature.runtime_bit();
    let mut requests = VecDeque::from([
        EvaluationRequest::CloakSubset(PlayerId(1)),
        object_selection(),
        public_library_piles(),
        bounded_draw_request(),
        bidding_request(),
        vote(),
        counter_distribution_request(),
        simultaneous_sacrifice_request(),
        players_object_selection_request(),
        EvaluationRequest::AttackingCopies(crate::state::AttackingCopyInstruction {
            source: ObjectReference::Live(id(1)),
            definition: vizier_content_magic::TokenDefId::from_index(1),
            ability: vizier_content_magic::AbilityDefId::from_index(1),
            controller: PlayerId(1),
            defending_player: PlayerId(2),
        }),
        clash(),
        EvaluationRequest::OutsideCard(crate::state::OutsideCardInstruction {
            player: PlayerId(1),
            candidates: vec![crate::state::CardComponentId::from_index(3)],
            reveal: true,
            top_of_library: false,
        }),
        EvaluationRequest::Discover(crate::state::DiscoverInstruction {
            player: PlayerId(1),
            limit: 3,
        }),
        EvaluationRequest::EntryDevour(crate::state::EntryDevourInstruction {
            entry: crate::state::DevourEntry::Spell {
                object: id(9),
                controller: PlayerId(1),
                copy: None,
                designations: Vec::new(),
            },
            answers: vec![vec![id(10)]],
        }),
        entry_integer(),
        EvaluationRequest::MiracleReveal {
            card: id(1),
            remainder: None,
        },
        EvaluationRequest::Draw(crate::state::DrawInstruction {
            player: PlayerId(1),
            count: 3,
            observation: Some(DrawObservation::RetainCard),
        }),
        EvaluationRequest::Draw(crate::state::DrawInstruction {
            player: PlayerId(1),
            count: 3,
            observation: Some(DrawObservation::RevealOnly),
        }),
        EvaluationRequest::DrawCast(crate::state::DrawCastInstruction {
            copy: None,
            exile_play: None,
            offer: None,
            player: PlayerId(1),
            count: 3,
            drawn: Vec::new(),
            selected: None,
        }),
        EvaluationRequest::DrawCast(crate::state::DrawCastInstruction {
            copy: None,
            exile_play: None,
            offer: Some(crate::state::OfferCast {
                shares_card_type: None,
                terms: vizier_rules::OfferTerms {
                    lands: true,
                    terms: vizier_rules::PlayTerms {
                        free: true,
                        graveyard: vizier_rules::SpellGraveyard::Exile,
                        ..vizier_rules::PlayTerms::NORMAL
                    },
                    ..vizier_rules::OfferTerms::default()
                },
                face: offer_face(),
                subtype: Some("Aura".to_owned()),
                maximum_mana_value: Some(2),
            }),
            player: PlayerId(1),
            count: 2,
            drawn: vec![id(64), id(65)],
            selected: None,
        }),
        EvaluationRequest::DrawCast(crate::state::DrawCastInstruction {
            copy: None,
            exile_play: Some(crate::state::ExilePlayStage::PlayArrivals),
            offer: None,
            player: PlayerId(2),
            count: 2,
            drawn: vec![id(62)],
            selected: Some(id(62)),
        }),
        EvaluationRequest::ResourcePayment(crate::state::ResourcePaymentInstruction {
            player: PlayerId(1),
            resource: vizier_rules::ResourcePaymentKind::DiscardCard,
            life_loss: 2,
            optional: true,
        }),
        EvaluationRequest::ResourcePayment(crate::state::ResourcePaymentInstruction {
            player: PlayerId(1),
            resource: vizier_rules::ResourcePaymentKind::SacrificeArtifactCreatureAndLand,
            life_loss: 0,
            optional: false,
        }),
        EvaluationRequest::RegionCardMove(crate::state::RegionCardMoveInstruction {
            revealed_top: None,
            entering_aura: Some(id(63)),
            player: PlayerId(0),
            source: location(),
            destination: ObjectLocation {
                region: RegionId::from_index(2),
                container: None,
            },
            card_types: 8,
        }),
        EvaluationRequest::BasicLandSearch(crate::state::BasicLandSearchInstruction {
            player: PlayerId(0),
            tapped: true,
        }),
        EvaluationRequest::PerformBlight(crate::state::BlightInstruction {
            controller: PlayerId(1),
            amount: 2,
        }),
        EvaluationRequest::Populate(crate::state::PopulateInstruction {
            controller: PlayerId(1),
            remaining: 2,
        }),
        EvaluationRequest::Venture(crate::state::VentureInstruction {
            entrance: crate::state::dungeon::DungeonEntrance::Ordinary,
            player: PlayerId(1),
        }),
        EvaluationRequest::Proliferate(crate::state::ProliferateInstruction {
            completed: 1,
            controller: PlayerId(1),
            remaining: 2,
        }),
        counter_choice(),
        object_coin_flips(),
        EvaluationRequest::RandomHandLife(crate::state::RandomHandLifeInstruction {
            player: PlayerId(1),
        }),
        EvaluationRequest::LibraryTopChoice(crate::state::LibraryTopChoiceInstruction {
            player: PlayerId(1),
            count: 2,
        }),
        EvaluationRequest::Scry(crate::state::ScryInstruction {
            player: PlayerId(1),
            count: 2,
            bottom: Some(vec![ObjectId::from_parts(53, 1)]),
        }),
        EvaluationRequest::AdjustExistingCounters(crate::state::CounterAdjustmentInstruction {
            target: id(12),
            player: PlayerId(2),
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            current_kind: Some(CounterKindId(14)),
            add: vec![true],
        }),
        EvaluationRequest::CounterPayment(crate::state::CounterPaymentInstruction {
            target: ObjectId::from_parts(54, 1),
            player: PlayerId(1),
            amount: 3.into(),
        }),
        EvaluationRequest::ManaPayment(crate::state::ManaPaymentInstruction {
            player: PlayerId(0),
            cost: vec![crate::state::ManaRequirement::Generic(3.into())],
            settlement: crate::state::ManaPaymentSettlement::WaterbendOrDiscard(1),
        }),
        mana_payment_answer(),
        EvaluationRequest::ValueChoice(crate::state::ValueChoiceInstruction {
            player: PlayerId(2),
            domain: vizier_rules::ScalarChoiceKind::CardName,
            result: 2,
            counter_source: None,
        }),
        EvaluationRequest::ValueChoice(crate::state::ValueChoiceInstruction {
            player: PlayerId(1),
            domain: vizier_rules::ScalarChoiceKind::Color,
            result: 3,
            counter_source: None,
        }),
        EvaluationRequest::ValueChoice(crate::state::ValueChoiceInstruction {
            player: PlayerId(1),
            domain: vizier_rules::ScalarChoiceKind::CounterKind,
            result: 4,
            counter_source: Some(CounterHolder::Object(ObjectId::from_parts(53, 1))),
        }),
        EvaluationRequest::Draw(DrawInstruction {
            player: PlayerId(2),
            count: 2,
            observation: Some(DrawObservation::RevealAndDiscardUnlessCardTypes {
                allowed_type_mask: 16,
                discard_nonmatching: true,
            }),
        }),
        EvaluationRequest::Draw(DrawInstruction {
            player: PlayerId(1),
            count: 1,
            observation: None,
        }),
        EvaluationRequest::Discard(DiscardInstruction {
            player: PlayerId(2),
            chooser: PlayerId(1),
            count: 1,
            only_if_drawn: false,
            revealed_spell_types: None,
        }),
        EvaluationRequest::ConniveDiscard(crate::state::ConniveDiscardInstruction {
            player: PlayerId(1),
            creature: id(61),
            count: 2,
        }),
        EvaluationRequest::ConniveCounter(crate::state::ConniveCounterInstruction {
            creature: id(61),
            count: 1,
        }),
        EvaluationRequest::PhaseOutSubset(crate::state::PhaseOutSubsetInstruction {
            player: PlayerId(1),
            candidates: vec![id(62), id(63)],
        }),
        EvaluationRequest::Damage(DamageInstruction {
            targets: vec![(TargetRef::Player(PlayerId(2)), 3), (target(51), 1)],
            result: Some(4),
            progress: Some(Box::new(damage_progress())),
        }),
        coordinated_land_selection(),
    ]);
    requests.extend(source_requests(creature));
    requests
}

fn program_evaluation() -> ProgramEvaluation {
    let mut requests = requests();
    requests.push_back(stack_copy_request());
    requests.push_back(retarget_request());
    requests.push_back(EvaluationRequest::CalledCoinSeries(
        crate::state::CalledCoinSeriesInstruction {
            player: PlayerId(1),
            wins: 2,
            last_win: Some(vizier_core::EventSeq(3)),
        },
    ));
    requests.extend([
        EvaluationRequest::LibraryMillWalk(crate::state::LibraryMillWalk {
            player: PlayerId(2),
            maximum_arrivals: 3,
            visits: 7,
            arrivals: 2,
            creature: Some(id(59)),
        }),
        EvaluationRequest::Venture(crate::state::VentureInstruction {
            entrance: crate::state::dungeon::DungeonEntrance::Undercity,
            player: PlayerId(1),
        }),
        EvaluationRequest::RegionCardMove(crate::state::RegionCardMoveInstruction {
            revealed_top: Some((10, 3)),
            entering_aura: None,
            player: PlayerId(1),
            source: location(),
            destination: ObjectLocation {
                region: RegionId::from_index(2),
                container: None,
            },
            card_types: vizier_content_magic::PermanentType::Creature.runtime_bit(),
        }),
    ]);
    ProgramEvaluation {
        caller: None,
        splice_ordinal: None,
        mode_ordinal: Some(2),
        completed_mode_credit: 7,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: vec![Some(id(57)), None],
        awaits_discard_placement: true,
        program: ProgramId::from_index(5),
        continuation: continuation(),
        requests,
    }
}

#[derive(Default)]
struct Seen {
    values: BTreeSet<&'static str>,
    durations: BTreeSet<&'static str>,
    branches: BTreeSet<&'static str>,
    groups: BTreeSet<&'static str>,
    proposals: BTreeSet<&'static str>,
}

impl Seen {
    fn continuation(&mut self, value: &EvaluationContinuation) {
        for entry in value.registers.values.iter().flatten() {
            self.values.insert(value_name(entry));
            if let EvaluationValue::Duration(duration) = entry {
                self.durations.insert(duration_name(duration));
            }
        }
        for frame in &value.cursor.frames {
            for step in &frame.path {
                self.branches.insert(branch_name(&step.branch));
            }
            if let Some(group) = &frame.group {
                self.groups.insert(group_name(group));
                let (EvaluationGroup::Simultaneous { effects, .. }
                | EvaluationGroup::ZoneMoveThen { effects, .. }) = group;
                self.proposals.extend(effects.iter().map(proposal_name));
            }
        }
    }
}

#[test]
fn every_bound_evaluation_variant_round_trips() {
    super::entry_integer_zone::exploit_tests::frozen_exploit_reason_round_trips_and_commits_source_incarnation();
    super::attacking_copy_tests::attacking_copy_request_round_trips_and_requires_its_source();
    super::entry_devour::tests::devour_entries_round_trip_and_refuse_malformed_histories();
    super::request::clash::tests::clash_reveals_and_placement_answers_round_trip();
    super::request::clash::tests::clash_decode_refuses_unrevealed_cards_and_negative_mana_value();
    super::entry_integer::tests::frozen_mutations_round_trip_and_refuse_unknown_tags();
    super::request::assert_blight_codec();
    let evaluation = program_evaluation();
    assert_eq!(
        decode_bound(encode_bound(&evaluation)).expect("bound evaluation"),
        evaluation
    );
    let work = EvaluationWork {
        object: id(60),
        evaluation: evaluation.clone(),
        initial_remaining_work: 40,
        initial_clash_replenished_work: 0,
        credit: 3,
        last_decision_revision: Some(StateRevision(6)),
        resume_hash: Hash256([7; 32]),
    };
    assert_eq!(
        decode_work(encode_work(&work)).expect("evaluation work"),
        work
    );

    let mut seen = Seen::default();
    seen.continuation(&evaluation.continuation);
    let mut requests = BTreeSet::new();
    let mut source_choices = BTreeSet::new();
    let mut filters = BTreeSet::new();
    let mut observations = BTreeSet::new();
    let mut remainders = BTreeSet::new();
    let mut interceptions = BTreeSet::new();
    for request in &evaluation.requests {
        requests.insert(request_name(request));
        match request {
            EvaluationRequest::SourceChoice(choice) => {
                source_choices.insert(source_choice_name(choice));
                if let SourceChoiceInstruction::Prevention(filter) = choice {
                    filters.insert(filter_name(filter));
                }
            }
            EvaluationRequest::Draw(draw) => {
                observations.extend(draw.observation.as_ref().map(observation_name));
            }
            EvaluationRequest::Damage(damage) => {
                let progress = damage.progress.as_deref().expect("damage progress");
                remainders.extend(
                    progress
                        .effects
                        .iter()
                        .map(|(_, rest)| remainder_name(rest)),
                );
                interceptions.extend(progress.consumed.iter().map(interception_name));
            }
            EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::EntryDevour(_)
            | EvaluationRequest::EntryInteger(_)
            | EvaluationRequest::Discover(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::PublicLibraryPiles(_)
            | EvaluationRequest::CounterDistribution(_)
            | EvaluationRequest::StackCopy(_)
            | EvaluationRequest::Retarget(_)
            | EvaluationRequest::BoundedPlayerDraws(_)
            | EvaluationRequest::SimultaneousSacrifice(_)
            | EvaluationRequest::PlayersObjectSelection(_)
            | EvaluationRequest::Bidding(_)
            | EvaluationRequest::Vote(_)
            | EvaluationRequest::BasicLandSearch(_)
            | EvaluationRequest::RegionCardMove(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::ValueChoice(_)
            | EvaluationRequest::LibraryTopChoice(_)
            | EvaluationRequest::Scry(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::RandomHandLife(_)
            | EvaluationRequest::Discard(_)
            | EvaluationRequest::ConniveDiscard(_)
            | EvaluationRequest::ConniveCounter(_)
            | EvaluationRequest::ObjectSelection(_)
            | EvaluationRequest::PhaseOutSubset(_)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::CoordinatedLandSelection(_)
            | EvaluationRequest::PerformBlight(_)
            | EvaluationRequest::CloakSubset(_)
            | EvaluationRequest::Populate(_)
            | EvaluationRequest::Proliferate(_)
            | EvaluationRequest::CounterChoice(_)
            | EvaluationRequest::DrawCast(_)
            | EvaluationRequest::ResourcePayment(_)
            | EvaluationRequest::Venture(_) => {}
        }
    }
    // Batched damage is only formed when a simultaneous group completes.
    seen.proposals
        .insert(proposal_name(&EvaluatedProposal::DamageBatch {
            recipients: Vec::new(),
        }));

    seen.proposals
        .insert(proposal_name(&EvaluatedProposal::CounterChangeBatch {
            changes: Vec::new(),
        }));

    assert_covered("evaluation value", VALUES, &seen.values);
    assert_covered("duration", DURATIONS, &seen.durations);
    assert_covered("evaluation branch", BRANCHES, &seen.branches);
    assert_covered("evaluation group", GROUPS, &seen.groups);
    assert_covered("evaluated proposal", PROPOSALS, &seen.proposals);
    assert_covered("evaluation request", REQUESTS, &requests);
    assert_covered("source choice", SOURCE_CHOICES, &source_choices);
    assert_covered("source filter", FILTERS, &filters);
    assert_covered("draw observation", OBSERVATIONS, &observations);
    assert_covered("damage remainder", REMAINDERS, &remainders);
    assert_covered("damage interception", INTERCEPTIONS, &interceptions);
}

#[test]
fn counter_choice_filter_survives_bound_and_work_round_trips() {
    for kind in [None, Some(CounterKindId(14))] {
        let mut evaluation = program_evaluation();
        let request = evaluation
            .requests
            .iter_mut()
            .find_map(|request| {
                if let EvaluationRequest::CounterChoice(choice) = request {
                    Some(choice)
                } else {
                    None
                }
            })
            .expect("counter choice");
        request.kind = kind;
        assert_eq!(decode_bound(encode_bound(&evaluation)).unwrap(), evaluation);
        let work = EvaluationWork {
            object: id(60),
            evaluation: evaluation.clone(),
            initial_remaining_work: 40,
            initial_clash_replenished_work: 0,
            credit: 3,
            last_decision_revision: Some(StateRevision(6)),
            resume_hash: Hash256([7; 32]),
        };
        assert_eq!(decode_work(encode_work(&work)).unwrap(), work);
    }
}

/// Completed simultaneous damage becomes one batch effect; neither group kind
/// may persist it as pending work.
#[test]
fn batched_damage_never_persists_inside_a_group() {
    let batch = EvaluatedProposal::DamageBatch {
        recipients: vec![(target(70), 2)],
    };
    for group in [
        EvaluationGroup::Simultaneous {
            maximum: 2,
            effects: vec![batch.clone()],
        },
        EvaluationGroup::ZoneMoveThen {
            movement: EvaluatedZoneMove::ordinary(target(71), location(), PlayerId(1)),
            effects: vec![batch.clone()],
        },
    ] {
        let mut evaluation = program_evaluation();
        evaluation.continuation.cursor.frames =
            vec![frame(EvaluationBranch::Simultaneous, Some(group))];
        assert!(decode_bound(encode_bound(&evaluation)).is_err());
    }
}

fn source_requests(creature: u8) -> impl Iterator<Item = EvaluationRequest> {
    [
        SourceChoiceInstruction::Prevention(ChosenSourceFilter::Any),
        SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(2)),
        SourceChoiceInstruction::Prevention(ChosenSourceFilter::PermanentTypes(creature)),
        SourceChoiceInstruction::Redirection(id(52)),
        SourceChoiceInstruction::GainLife,
        SourceChoiceInstruction::Reflection,
        SourceChoiceInstruction::HalfPrevention,
        SourceChoiceInstruction::UnblockedCombat { unprevented: 3 },
        SourceChoiceInstruction::Bind(ChosenSourceFilter::Color(1)),
    ]
    .into_iter()
    .map(EvaluationRequest::SourceChoice)
}
