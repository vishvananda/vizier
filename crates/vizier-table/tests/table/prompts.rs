//! Prompts of every kind, made up within their own limits, and a check that
//! the bot's answers stay within them.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::decision::{
    AmountReceiverSpec, ArrangeBucketSpec, AttackTargetOption, CombatDamageReceiverSpec,
    CombatDamageSourceSpec, TargetRelationRule,
};
use magic_table_proto::{
    ActionCode, ActionOption, AmountPurpose, AnswerSpec, AttackTargetRef, AttackerConstraint,
    AttackerSpec, BlockerSpec, CandidateSemantic, CardRef, ChoiceId, DecisionAnswer,
    DecisionPrompt, DecisionPurpose, InteractionId, LookedCard, ManaAnswer, ManaSourceOption,
    ModeOption, NumberVarSpec, ObjHandle, ObjectOption, OrderConvention, OrderItem, PromptSlotKind,
    PromptSpec, SeatId, SelectionConstraint, TargetOption, TargetRef, TargetSlotSpec, ValueDomain,
    ValueOption, ValuePick, ZoneDestination, ZoneKind,
};
use vizier_table::heuristic::HeuristicBot;

const KINDS: u32 = 14;

struct Draw(u64);

impl Draw {
    /// A number from `low` to `high`.
    fn number(&mut self, low: u32, high: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + u32::try_from((self.0 >> 33) % u64::from(high - low + 1)).expect("in range")
    }

    fn coin(&mut self) -> bool {
        self.number(0, 1) == 1
    }
}

fn id(number: u32) -> ChoiceId {
    ChoiceId(format!("c{number}"))
}

fn object(number: u32) -> ObjHandle {
    ObjHandle::from_raw(0x1000 + u64::from(number))
}

fn target(number: u32) -> TargetRef {
    if number < 2 {
        TargetRef::Player {
            seat: SeatId(u8::try_from(number).expect("seat")),
        }
    } else {
        TargetRef::Object {
            handle: object(number),
        }
    }
}

fn option(number: u32, action: Option<ActionCode>) -> ActionOption {
    ActionOption {
        choice_id: id(number),
        semantic: CandidateSemantic {
            action,
            source_handle: Some(object(number)),
            ..CandidateSemantic::default()
        },
    }
}

fn targets(draw: &mut Draw) -> PromptSpec {
    let slots: Vec<_> = (0..draw.number(1, 3))
        .map(|slot| {
            let count = draw.number(6, 8);
            let max = draw.number(1, 2);
            TargetSlotSpec {
                slot_id: u16::try_from(slot).expect("slot"),
                intent: None,
                min: draw.number(0, max),
                max,
                candidates: (0..count)
                    .map(|at| TargetOption {
                        choice_id: id(slot * 100 + at),
                        target: target(at),
                    })
                    .collect(),
            }
        })
        .collect();
    let relations = if draw.coin() {
        vec![TargetRelationRule::DistinctAcrossSlots {
            slots: slots.iter().map(|slot| slot.slot_id).collect(),
        }]
    } else {
        Vec::new()
    };
    PromptSpec::SelectTargets { slots, relations }
}

fn combat_damage(draw: &mut Draw) -> PromptSpec {
    let source = |draw: &mut Draw, number| {
        let total_damage = draw.number(1, 9);
        let count = draw.number(1, 4);
        CombatDamageSourceSpec {
            source: object(number),
            total_damage,
            deathtouch: false,
            trample: count > 1,
            can_assign_unblocked: false,
            receivers: (0..count)
                .map(|at| CombatDamageReceiverSpec {
                    target: target(at),
                    min: 0,
                    max: total_damage,
                    lethal_hint: draw.coin().then(|| draw.number(1, 5)),
                    requires_previous_lethal: at > 0,
                })
                .collect(),
        }
    };
    PromptSpec::AssignCombatDamage {
        sources: (0..draw.number(1, 3))
            .map(|number| source(draw, number))
            .collect(),
    }
}

fn spec(kind: u32, draw: &mut Draw) -> PromptSpec {
    let many = draw.number(1, 6);
    match kind {
        0 => PromptSpec::SelectAction {
            options: (0..many)
                .map(|at| {
                    let actions = [
                        Some(ActionCode::PlayLand),
                        Some(ActionCode::CastSpell),
                        Some(ActionCode::ActivateAbility),
                        Some(ActionCode::ActivateManaAbility),
                        Some(ActionCode::Accept),
                        None,
                    ];
                    option(at, actions[draw.number(0, 5) as usize])
                })
                .chain([option(many, Some(ActionCode::PassPriority))])
                .collect(),
        },
        1 => {
            let budget = draw.coin().then(|| draw.number(2, 5));
            let min_total = draw.number(1, 2).min(many);
            PromptSpec::SelectModes {
                modes: (0..many)
                    .map(|at| ModeOption {
                        choice_id: id(at),
                        ordinal: at,
                        max_picks: 1,
                        weight: budget.map(|_| draw.number(0, 1)),
                        cost_delta: None,
                        intents: Vec::new(),
                        debug_label: None,
                    })
                    .collect(),
                min_total,
                max_total: min_total + draw.number(0, 2),
                budget,
            }
        }
        2 => PromptSpec::ChooseNumber {
            variables: (0..many)
                .map(|at| {
                    let min = i32::try_from(draw.number(0, 3)).expect("small") - 1;
                    NumberVarSpec {
                        var_id: u16::try_from(at).expect("small"),
                        role: "x".to_owned(),
                        min,
                        max: min + i32::try_from(draw.number(0, 9)).expect("small"),
                        suggested: draw.coin().then_some(min),
                    }
                })
                .collect(),
        },
        3 => targets(draw),
        4 => {
            let receivers: Vec<_> = (0..many)
                .map(|at| {
                    let min = draw.number(0, 2);
                    AmountReceiverSpec {
                        choice_id: id(at),
                        target: target(at),
                        min,
                        max: min + draw.number(0, 4),
                    }
                })
                .collect();
            let least = receivers.iter().map(|to| to.min).sum();
            let most = receivers.iter().map(|to| to.max).sum();
            let min_total = draw.number(least, most);
            PromptSpec::AssignAmounts {
                purpose: AmountPurpose::DivideDamage,
                receivers,
                min_total,
                max_total: min_total,
            }
        }
        5 => PromptSpec::PayMana {
            cost_remaining: "{2}".to_owned(),
            suggested_plan: None,
            sources: (0..draw.number(0, 3))
                .map(|at| ManaSourceOption {
                    choice_id: id(at),
                    source_handle: object(at),
                    ability_ordinal: 0,
                    produces: vec!["G".to_owned()],
                    sacrifices_source: false,
                    life_cost: 0,
                })
                .collect(),
            pool_units: Vec::new(),
            pip_options: (0..draw.number(0, 2))
                .map(|at| option(50 + at, None))
                .collect(),
            can_confirm_auto: draw.coin(),
        },
        6 => {
            let min = draw.number(0, many);
            PromptSpec::SelectObjects {
                candidates: (0..many)
                    .map(|at| ObjectOption {
                        choice_id: id(at),
                        handle: Some(object(at)),
                        zone: ZoneKind::Hand,
                        card: None,
                        role: None,
                    })
                    .collect(),
                constraint: SelectionConstraint::Count {
                    min,
                    max: draw.number(min, many),
                },
                fail_to_find_allowed: min == 0,
            }
        }
        7 => {
            let partition_all = draw.coin();
            let min = draw.number(0, many);
            let bucket = |name: &str, destination, min, max| ArrangeBucketSpec {
                bucket_id: name.to_owned(),
                destination,
                ordered: true,
                min,
                max,
            };
            PromptSpec::ArrangeCards {
                cards: (0..many)
                    .map(|at| LookedCard {
                        handle: object(at),
                        card: CardRef::normal("Forest", None),
                    })
                    .collect(),
                buckets: vec![
                    bucket("top", ZoneDestination::LibraryTop, 0, many - min),
                    bucket("bottom", ZoneDestination::LibraryBottom, min, many),
                ],
                partition_all,
            }
        }
        8 => PromptSpec::OrderObjects {
            items: (0..many)
                .map(|at| OrderItem {
                    choice_id: id(at),
                    handle: Some(object(at)),
                    source_handle: None,
                    intents: Vec::new(),
                    debug_label: None,
                })
                .collect(),
            convention: OrderConvention::FirstResolvesFirst,
        },
        9 => PromptSpec::DeclareAttackers {
            attackers: (0..many)
                .map(|at| AttackerSpec {
                    attacker: object(at),
                    targets: (1..=draw.number(1, 3))
                        .map(|seat| AttackTargetOption {
                            target: AttackTargetRef::Player {
                                seat: SeatId(u8::try_from(seat).expect("seat")),
                            },
                            must_attack_target: seat == 2,
                        })
                        .collect(),
                    must_attack: draw.coin(),
                    has_banding: false,
                })
                .collect(),
            allow_bands: false,
        },
        10 => {
            let attackers = draw.number(1, 3);
            PromptSpec::DeclareBlockers {
                blockers: (0..many)
                    .map(|at| BlockerSpec {
                        blocker: object(50 + at),
                        valid_attackers: (0..draw.number(1, attackers)).map(object).collect(),
                        max_attackers: 1,
                        must_block: draw.coin(),
                    })
                    .collect(),
                attacker_constraints: (0..attackers)
                    .map(|at| AttackerConstraint {
                        attacker: object(at),
                        min_blockers_if_blocked: draw.number(1, 2),
                        max_blockers: draw.coin().then_some(2),
                    })
                    .collect(),
            }
        }
        11 => combat_damage(draw),
        12 => {
            let free = draw.coin();
            PromptSpec::ChooseValue {
                domain: ValueDomain::CreatureType,
                options: (0..if free { 0 } else { many })
                    .map(|at| ValueOption {
                        choice_id: id(at),
                        value: format!("value {at}"),
                        card: None,
                    })
                    .collect(),
                allow_arbitrary_in_domain: free,
            }
        }
        13 => PromptSpec::MatchControl {
            control_kind: "deck_partition".to_owned(),
            details: serde_json::json!({ "current_main": ["Forest"] }),
        },
        KINDS.. => unreachable!("{KINDS} kinds"),
    }
}

fn prompt(kind: u32, draw: &mut Draw) -> DecisionPrompt {
    DecisionPrompt {
        decision_seq: 1,
        interaction_id: InteractionId(format!("i{}", draw.0)),
        affected_seat: SeatId(0),
        controller_seat: SeatId(0),
        slot_kind: PromptSlotKind::Normal,
        purpose: DecisionPurpose::Other {
            tag: "test".to_owned(),
        },
        source_handle: None,
        source_card: None,
        can_cancel: false,
        cancel_only: false,
        spec: spec(kind, draw),
        extensions: BTreeMap::new(),
    }
}

fn distinct<T: Ord>(items: impl IntoIterator<Item = T>) -> usize {
    let mut seen = BTreeSet::new();
    for item in items {
        assert!(seen.insert(item), "the same pick twice");
    }
    seen.len()
}

/// Panics when the answer is outside the limits that the prompt tells.
fn check(prompt: &DecisionPrompt, answer: &AnswerSpec) {
    match (&prompt.spec, answer) {
        (PromptSpec::SelectAction { options }, AnswerSpec::Choose { choice_id }) => {
            assert!(options.iter().any(|option| option.choice_id == *choice_id));
        }
        (
            PromptSpec::SelectModes {
                modes,
                min_total,
                max_total,
                budget,
            },
            AnswerSpec::Modes { picks },
        ) => {
            let weight: u32 = picks
                .iter()
                .map(|pick| {
                    modes
                        .iter()
                        .find(|mode| mode.choice_id == *pick)
                        .expect("mode")
                })
                .map(|mode| mode.weight.unwrap_or(0))
                .sum();
            let count = u32::try_from(distinct(picks)).expect("small");
            assert!((*min_total..=*max_total).contains(&count));
            assert!(budget.is_none_or(|budget| weight <= budget));
        }
        (PromptSpec::ChooseNumber { variables }, AnswerSpec::Numbers { values }) => {
            assert_eq!(variables.len(), values.len());
            for (variable, value) in variables.iter().zip(values) {
                assert!((variable.min..=variable.max).contains(value));
            }
        }
        (PromptSpec::SelectTargets { slots, relations }, AnswerSpec::Targets { slots: picks }) => {
            assert_eq!(slots.len(), picks.len());
            let mut chosen = Vec::new();
            for (slot, pick) in slots.iter().zip(picks) {
                assert_eq!(slot.slot_id, pick.slot_id);
                let count = u32::try_from(distinct(&pick.picks)).expect("small");
                assert!(
                    (slot.min..=slot.max).contains(&count),
                    "{count} of {slot:?}"
                );
                chosen.extend(pick.picks.iter().map(|pick| {
                    let is_it = |option: &&TargetOption| option.choice_id == *pick;
                    slot.candidates
                        .iter()
                        .find(is_it)
                        .expect("candidate")
                        .target
                }));
            }
            if !relations.is_empty() {
                let apart = |at: usize| !chosen[..at].contains(&chosen[at]);
                assert!((0..chosen.len()).all(apart), "the same target twice");
            }
        }
        (
            PromptSpec::AssignAmounts {
                receivers,
                min_total,
                max_total,
                ..
            },
            AnswerSpec::Amounts { assignments },
        ) => {
            distinct(assignments.iter().map(|to| &to.choice_id));
            for receiver in receivers {
                let is_it = |to: &&magic_table_proto::decision::AmountAssignment| {
                    to.choice_id == receiver.choice_id
                };
                let amount = assignments.iter().find(is_it).map_or(0, |to| to.amount);
                assert!((receiver.min..=receiver.max).contains(&amount));
            }
            let total: u32 = assignments.iter().map(|to| to.amount).sum();
            assert!((*min_total..=*max_total).contains(&total));
        }
        (
            PromptSpec::PayMana {
                can_confirm_auto,
                sources,
                pip_options,
                ..
            },
            AnswerSpec::Mana(mana),
        ) => match mana {
            ManaAnswer::ConfirmAuto => {
                assert!(*can_confirm_auto || (sources.is_empty() && pip_options.is_empty()));
            }
            ManaAnswer::ActivateSources { steps } => {
                for step in steps {
                    assert!(
                        sources
                            .iter()
                            .any(|source| source.source_handle == step.source_handle)
                    );
                }
            }
            ManaAnswer::ChoosePip { choice_id } => {
                assert!(pip_options.iter().any(|pip| pip.choice_id == *choice_id));
            }
        },
        (
            PromptSpec::SelectObjects {
                candidates,
                constraint: SelectionConstraint::Count { min, max },
                ..
            },
            AnswerSpec::Objects { choice_ids },
        ) => {
            let count = u32::try_from(distinct(choice_ids)).expect("small");
            assert!((*min..=*max).contains(&count));
            for pick in choice_ids {
                assert!(
                    candidates
                        .iter()
                        .any(|candidate| candidate.choice_id == *pick)
                );
            }
        }
        (
            PromptSpec::ArrangeCards {
                cards,
                buckets,
                partition_all,
            },
            AnswerSpec::Arrange { buckets: picks },
        ) => {
            assert_eq!(buckets.len(), picks.len());
            for (bucket, pick) in buckets.iter().zip(picks) {
                assert_eq!(bucket.bucket_id, pick.bucket_id);
                let count = u32::try_from(pick.cards.len()).expect("small");
                assert!((bucket.min..=bucket.max).contains(&count));
            }
            let placed = distinct(picks.iter().flat_map(|pick| &pick.cards));
            assert!(!partition_all || placed == cards.len());
        }
        (PromptSpec::OrderObjects { items, .. }, AnswerSpec::Order { choice_ids }) => {
            assert_eq!(distinct(choice_ids), items.len());
        }
        (PromptSpec::DeclareAttackers { attackers, .. }, AnswerSpec::Attackers { attacks, .. }) => {
            distinct(attacks.iter().map(|attack| attack.attacker));
            for attack in attacks {
                let is_it = |spec: &&AttackerSpec| spec.attacker == attack.attacker;
                let spec = attackers.iter().find(is_it).expect("attacker");
                let forced = spec.targets.iter().any(|to| to.must_attack_target);
                let to = spec.targets.iter().find(|to| to.target == attack.target);
                assert_eq!(to.expect("target").must_attack_target, forced);
            }
        }
        (
            PromptSpec::DeclareBlockers {
                blockers,
                attacker_constraints,
            },
            AnswerSpec::Blockers { blocks },
        ) => {
            distinct(blocks.iter().map(|block| block.blocker));
            let mut count: BTreeMap<ObjHandle, u32> = BTreeMap::new();
            for block in blocks {
                let is_it = |spec: &&BlockerSpec| spec.blocker == block.blocker;
                let spec = blockers.iter().find(is_it).expect("blocker");
                assert_eq!(block.attackers.len(), 1);
                assert!(spec.valid_attackers.contains(&block.attackers[0]));
                *count.entry(block.attackers[0]).or_default() += 1;
            }
            for constraint in attacker_constraints {
                if let Some(&count) = count.get(&constraint.attacker) {
                    assert!(count >= constraint.min_blockers_if_blocked);
                    assert!(count <= constraint.max_blockers.unwrap_or(count));
                }
            }
        }
        (
            PromptSpec::AssignCombatDamage { sources },
            AnswerSpec::CombatDamage { sources: splits },
        ) => {
            assert_eq!(sources.len(), splits.len());
            for (source, split) in sources.iter().zip(splits) {
                assert_eq!(source.source, split.source);
                let total: u32 = split.assignments.iter().map(|(_, amount)| amount).sum();
                assert_eq!(total, source.total_damage);
                let mut lethal = true;
                for (receiver, (to, amount)) in source.receivers.iter().zip(&split.assignments) {
                    assert_eq!(receiver.target, *to);
                    assert!((receiver.min..=receiver.max).contains(amount));
                    assert!(*amount == 0 || lethal || !receiver.requires_previous_lethal);
                    lethal = *amount >= receiver.lethal_hint.unwrap_or(0);
                }
            }
        }
        (
            PromptSpec::ChooseValue {
                options,
                allow_arbitrary_in_domain,
                ..
            },
            AnswerSpec::Value { choice },
        ) => match choice {
            ValuePick::ChoiceId { choice_id } => {
                assert!(options.iter().any(|option| option.choice_id == *choice_id));
            }
            ValuePick::Text { value } => assert!(*allow_arbitrary_in_domain && !value.is_empty()),
        },
        (PromptSpec::MatchControl { .. }, AnswerSpec::MatchControl { details }) => {
            assert_eq!(details["main"], serde_json::json!(["Forest"]));
        }
        (_, other) => panic!("{other:?} does not answer {:?}", prompt.spec),
    }
}

#[test]
fn every_kind_of_prompt_gets_an_answer_within_its_limits() {
    for kind in 0..KINDS {
        for seed in 0..300 {
            let mut draw = Draw(seed * u64::from(KINDS) + u64::from(kind));
            for _ in 0..3 {
                draw.number(0, 1);
            }
            let prompt = prompt(kind, &mut draw);
            let mut bot = HeuristicBot::new(seed);
            for _ in 0..3 {
                let answer = bot.choose(SeatId(0), None, &[], &prompt);
                let DecisionAnswer::Submit {
                    interaction_id,
                    payload,
                } = &answer
                else {
                    panic!("{answer:?}");
                };
                assert_eq!(*interaction_id, prompt.interaction_id);
                check(&prompt, payload);
                bot.rejected(&prompt, &answer);
            }
        }
    }
}

#[test]
fn a_prompt_that_can_only_be_canceled_is_canceled() {
    let mut draw = Draw(7);
    let mut asked = prompt(3, &mut draw);
    asked.can_cancel = true;
    asked.cancel_only = true;
    let answer = HeuristicBot::new(1).choose(SeatId(0), None, &[], &asked);
    assert!(matches!(answer, DecisionAnswer::Cancel { .. }));

    let mut payment = prompt(5, &mut draw);
    payment.can_cancel = true;
    let PromptSpec::PayMana {
        can_confirm_auto, ..
    } = &mut payment.spec
    else {
        panic!("not a payment");
    };
    *can_confirm_auto = false;
    let answer = HeuristicBot::new(1).choose(SeatId(0), None, &[], &payment);
    assert!(matches!(answer, DecisionAnswer::Cancel { .. }));
}

#[test]
fn a_bot_takes_what_it_gains_and_gives_no_more_than_it_must() {
    let picks = |purpose: DecisionPurpose| {
        let mut asked = prompt(6, &mut Draw(3));
        let PromptSpec::SelectObjects { constraint, .. } = &mut asked.spec else {
            panic!("not a selection");
        };
        *constraint = SelectionConstraint::Count { min: 0, max: 1 };
        asked.purpose = purpose;
        match HeuristicBot::new(1).choose(SeatId(0), None, &[], &asked) {
            DecisionAnswer::Submit {
                payload: AnswerSpec::Objects { choice_ids },
                ..
            } => choice_ids.len(),
            other => panic!("{other:?}"),
        }
    };
    let other = |tag: &str| DecisionPurpose::Other {
        tag: tag.to_owned(),
    };
    assert_eq!(picks(DecisionPurpose::SearchLibrary), 1);
    assert_eq!(picks(other("put_permanent_from_hand")), 1);
    // No planeswalker: the damage is for its controller.
    assert_eq!(picks(other("player_or_planeswalker")), 0);
    assert_eq!(picks(DecisionPurpose::Sacrifice), 0);
    assert_eq!(picks(other("cost_payment")), 0);
}

/// An offer that leads to nothing, and one that is free and always there.
/// Two permanents can set each other off for as long as their players say no.
#[test]
fn a_bot_that_is_asked_the_same_all_turn_changes_its_answer() {
    let mut bot = HeuristicBot::new(3);
    let answers: Vec<_> = (1..100)
        .map(|decision_seq| {
            let question = DecisionPrompt {
                decision_seq,
                interaction_id: InteractionId(format!("question-{decision_seq}")),
                purpose: DecisionPurpose::ChooseValue,
                spec: PromptSpec::SelectAction {
                    options: (0..2)
                        .map(|at| option(at, Some(ActionCode::Accept)))
                        .collect(),
                },
                ..prompt(0, &mut Draw(1))
            };
            bot.choose(SeatId(0), None, &[], &question)
        })
        .map(|answer| match answer {
            DecisionAnswer::Submit {
                payload: AnswerSpec::Choose { choice_id },
                ..
            } => choice_id,
            other => panic!("{other:?}"),
        })
        .collect();
    let first = &answers[0];
    assert!(answers[..20].iter().all(|answer| answer == first));
    let changed = answers.iter().position(|answer| answer != first);
    assert!(changed.is_some_and(|at| at < 60), "{changed:?}");
}

#[test]
fn a_bot_passes_when_its_offers_lead_nowhere() {
    let mut draw = Draw(9);
    let mut bot = HeuristicBot::new(1);
    let offers = vec![
        option(0, Some(ActionCode::CastSpell)),
        option(1, Some(ActionCode::ActivateAbility)),
        option(2, Some(ActionCode::PassPriority)),
    ];
    let mut taken = [0; 3];
    for round in 0..50 {
        let mut offer = prompt(0, &mut draw);
        offer.interaction_id = InteractionId(format!("offer {round}"));
        offer.purpose = DecisionPurpose::Priority;
        offer.spec = PromptSpec::SelectAction {
            options: offers.clone(),
        };
        let answer = bot.choose(SeatId(0), None, &[], &offer);
        let DecisionAnswer::Submit {
            payload: AnswerSpec::Choose { choice_id },
            ..
        } = &answer
        else {
            panic!("{answer:?}");
        };
        let at = offers
            .iter()
            .position(|offer| offer.choice_id == *choice_id)
            .expect("offer");
        taken[at] += 1;
        if at == 0 {
            // The spell cannot be paid for.
            let mut payment = prompt(5, &mut draw);
            payment.can_cancel = true;
            payment.cancel_only = true;
            let answer = bot.choose(SeatId(0), None, &[], &payment);
            assert!(matches!(answer, DecisionAnswer::Cancel { .. }));
        }
    }
    assert_eq!(taken, [1, 2, 47]);
}
