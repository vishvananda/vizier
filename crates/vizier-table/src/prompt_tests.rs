use std::collections::BTreeSet;

use magic_table_proto::{AnswerSpec, DecisionAnswer, ManaAnswer, RejectionReasonCode, ValuePick};
use vizier_content_magic::dungeon::DungeonRoomId;
use vizier_core::MatchId;
use vizier_magic::state::{CardComponentId, DecisionValue, ModeId, VariableId};
use vizier_magic::{
    CardPack, PendingVariable, ReplacementChoiceKind, TargetGroupRequest, VentureOption,
    VisibleBasicLandTypeDecision, VisibleComponentCandidate, VisibleComponentDecision,
    VisibleComponentId, VisibleDamageOrderDecision, VisibleDiscardPlacementDecision,
    VisibleManaAbilityDecision, VisibleManaSourceOffer, VisibleObjectChoiceDecision,
    VisibleObjectGroupDecision, VisibleProliferateDecision, VisibleReplacementDecision,
    VisibleReplacementOption, VisibleTapStateDecision, VisibleTargetDecision,
    VisibleTriggerOrderCandidate, VisibleTriggerOrderDecision, VisibleValueDecision,
    VisibleVentureDecision,
};

use super::*;
use crate::answer::command_for;

const ID: DecisionId = DecisionId(41);
const REVISION: StateRevision = StateRevision(7);
const ASKED: PlayerId = PlayerId(1);

fn engine() -> MagicEngine {
    let pack = CardPack::supported_playtest().expect("playtest pack");
    let island = pack.id_for_name("Island").expect("Island");
    MagicEngine::new_with_opening_hands(
        MatchId([3; 16]),
        [5; 32],
        pack,
        [
            (PlayerId(1), vec![island; 9]),
            (PlayerId(2), vec![island; 9]),
        ],
        7,
    )
    .expect("engine")
}

/// Opens a decision of a kind in the view, with the cards in hand to choose
/// among. Needs a case for every kind.
#[expect(clippy::too_many_lines, reason = "one case for each kind")]
fn open(view: &mut MagicView, kind: DecisionKind) {
    let definition = view.players[0].hand[0].definition;
    let hand: Vec<u64> = view.players[0]
        .hand
        .iter()
        .map(|card| card.handle)
        .collect();
    let (id, revision, subject, authority) = (ID, REVISION, ASKED, ASKED);
    let (cancelable, prompt) = (false, "Choose.".to_owned());
    match kind {
        DecisionKind::Targets => {
            view.decision = Some(VisibleTargetDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt: prompt.clone(),
                options: Vec::new(),
                groups: vec![TargetGroupRequest {
                    id: 0,
                    occurrence_id: 0,
                    minimum: 1,
                    maximum: 1,
                    ordered: false,
                    allow_repeated: false,
                    candidates: vec![VisibleTarget::Player(ASKED)],
                    candidate_partitions: Vec::new(),
                    relations: Vec::new(),
                    prompt,
                    division_total: None,
                    division_at_most: false,
                }],
            });
        }
        DecisionKind::Modes => view.mode = Some(modes()),
        DecisionKind::Variables => {
            view.variable = Some(variables(PendingVariable::interval(
                VariableId(0),
                CheckedI64::new(1),
                CheckedI64::new(4),
            )));
        }
        DecisionKind::Value => {
            view.value_choice = Some(VisibleValueDecision {
                id,
                revision,
                subject,
                authority,
                candidates: vec![DecisionValue::Bool(false), DecisionValue::Bool(true)],
                labels: vec!["no".to_owned(), "yes".to_owned()],
            });
        }
        DecisionKind::ObjectChoice => {
            view.object_choice = Some(VisibleObjectChoiceDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                candidates: hand,
                chosen: Vec::new(),
            });
        }
        DecisionKind::ObjectGroup => {
            view.object_group = Some(VisibleObjectGroupDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                kind: ObjectGroupChoiceKind::CleanupDiscard,
                minimum: 1,
                maximum: 1,
                ordered: false,
                candidates: hand,
                prior_selections: Vec::new(),
                mulligan_again_available: None,
            });
        }
        DecisionKind::Payment => {
            view.payment = Some(VisibleManaPaymentDecision {
                assist_players: Vec::new(),
                assist_maximum: None,
                phyrexian_life_available: false.into(),
                alternative_life_cost: None,
                allow_standalone_mana_activation: false,
                teamwork_available: vizier_magic::TeamworkAvailability::Unavailable,
                kicker_available: false,
                second_kicker_available: false,
                replicate_available: Vec::new(),
                bargain_available: false.into(),
                buyback_available: false.into(),
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                remaining: Vec::new(),
                sources: Vec::new(),
                sacrifices: Vec::new(),
                auto_pay_available: true,
                suggested_sources: Vec::new(),
                floating: Vec::new(),
            });
        }
        DecisionKind::TapState => {
            view.tap_state = Some(VisibleTapStateDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                target: hand[0],
            });
        }
        DecisionKind::BasicLandType => {
            view.basic_land_type = Some(VisibleBasicLandTypeDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                options: BasicLandType::ALL.to_vec(),
            });
        }
        DecisionKind::TextWord => view.text_word = Some(text_word(TextWordDomain::Color)),
        DecisionKind::ManaAbility => {
            view.mana_ability = Some(VisibleManaAbilityDecision {
                id,
                revision,
                subject,
                authority,
                prompt,
                sources: vec![VisibleManaSourceOffer {
                    id: 0,
                    source: Some(hand[0]),
                    effect_handle: None,
                    special_source: None,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counter_payment_limit: None,
                    counter_payment_base: 0,
                    sacrifice: None,
                    triggered_mana_options: Vec::new(),
                    ability: "Tap: Add blue.".to_owned(),
                    output: String::new(),
                    restriction: String::new(),
                    cost: String::new(),
                }],
            });
        }
        DecisionKind::DamageOrder => {
            view.damage_order = Some(VisibleDamageOrderDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                options: vec![vizier_magic::VisibleDamageInterceptionOption {
                    id: 1,
                    kind: vizier_magic::DamageInterceptionKind::Prevention,
                    source: None,
                    basis: None,
                    source_definition: None,
                    prevention_capacity: None,
                    share: None,
                }],
                given: Vec::new(),
            });
        }
        DecisionKind::Replacement => {
            view.replacement = Some(VisibleReplacementDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                options: vec![VisibleReplacementOption {
                    id: 1,
                    kind: ReplacementChoiceKind::SkipDraw,
                    source: None,
                    source_definition: None,
                }],
            });
        }
        DecisionKind::Proliferate => {
            view.proliferate = Some(VisibleProliferateDecision {
                id,
                revision,
                subject,
                authority,
                objects: Vec::new(),
                players: vec![ASKED],
            });
        }
        DecisionKind::Venture => {
            view.venture = Some(VisibleVentureDecision {
                id,
                revision,
                subject,
                authority,
                options: vec![VentureOption::Room(DungeonRoomId(1))],
            });
        }
        DecisionKind::Component => {
            view.component = Some(VisibleComponentDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                candidates: vec![VisibleComponentCandidate {
                    component: VisibleComponentId::Host(CardComponentId::from_index(1)),
                    definition,
                }],
            });
        }
        DecisionKind::DiscardPlacement => {
            view.discard_placement = Some(VisibleDiscardPlacementDecision {
                id,
                revision,
                subject,
                authority,
                cancelable,
                prompt,
                cards: hand,
            });
        }
        DecisionKind::TriggerOrder => {
            let candidate = |id| VisibleTriggerOrderCandidate {
                id,
                source: None,
                ability: None,
                rules_text: Vec::new(),
                rules_text_complete: false,
            };
            view.trigger_order = Some(VisibleTriggerOrderDecision {
                id,
                revision,
                subject,
                authority,
                candidates: vec![candidate(1), candidate(2)],
            });
        }
    }
}

/// Up to three picks of modes that weigh one, two and three, and may weigh
/// four together.
fn modes() -> VisibleModeDecision {
    VisibleModeDecision {
        allow_repetition: true,
        budget: Some(vizier_engine::mode_selection::WeightBudget {
            total: 4,
            weights: vec![1, 2, 3],
        }),
        id: ID,
        revision: REVISION,
        subject: ASKED,
        authority: ASKED,
        cancelable: false,
        prompt: "Choose modes.".to_owned(),
        minimum: 1,
        maximum: 3,
        modes: vec![ModeId(10), ModeId(20), ModeId(30)],
        labels: BTreeMap::from([(20, "Draw a card.".to_owned())]),
    }
}

fn variables(variable: PendingVariable) -> VisibleVariableDecision {
    VisibleVariableDecision {
        id: ID,
        revision: REVISION,
        subject: ASKED,
        authority: ASKED,
        cancelable: false,
        prompt: "Choose a value for X.".to_owned(),
        variables: vec![variable],
    }
}

fn text_word(domain: TextWordDomain) -> VisibleTextWordDecision {
    VisibleTextWordDecision {
        id: ID,
        revision: REVISION,
        subject: ASKED,
        authority: ASKED,
        cancelable: false,
        prompt: "Choose two words.".to_owned(),
        target: 1,
        domain,
    }
}

fn refusal(kind: &MappingKind, answer: &AnswerSpec) -> RejectionReasonCode {
    command_for(kind, answer).expect_err("a refusal").code
}

#[test]
fn every_kind_of_decision_has_a_prompt_with_an_answer() {
    let engine = engine();
    for &kind in DecisionKind::ALL {
        let mut proj = ViewerProjection::new(ASKED, 1);
        let mut view = engine.project_with(&mut proj);
        open(&mut view, kind);
        let mut stream = ViewerStreamState::new(Some(SeatId(0)));
        let mapping = build_decision_prompt(&engine, kind, &view, &proj, &mut stream, 5)
            .unwrap_or_else(|| panic!("a decision about {} has no prompt", kind.words()));
        let prompt = &mapping.prompt;
        assert_eq!(prompt.controller_seat, SeatId(0), "{kind:?}");
        let mut bot = crate::heuristic::HeuristicBot::new(9);
        let answer = bot.choose(SeatId(0), None, &[], prompt);
        let DecisionAnswer::Submit { payload, .. } = answer else {
            panic!("{kind:?} is not answered: {answer:?}");
        };
        command_for(&mapping.kind, &payload)
            .unwrap_or_else(|refusal| panic!("{kind:?} refuses {payload:?}: {refusal:?}"));
    }
}

#[test]
fn modes_are_told_with_their_limits_and_answered_within_them() {
    let mapping = build_mode_prompt(&modes(), 5);
    let PromptSpec::SelectModes {
        modes,
        min_total: 1,
        max_total: 3,
        budget: Some(4),
    } = &mapping.prompt.spec
    else {
        panic!("{:?}", mapping.prompt.spec);
    };
    let told: Vec<_> = modes
        .iter()
        .map(|mode| (mode.choice_id.0.as_str(), mode.max_picks, mode.weight))
        .collect();
    assert_eq!(
        told,
        [("m0", 3, Some(1)), ("m1", 3, Some(2)), ("m2", 3, Some(3))]
    );
    assert_eq!(modes[1].debug_label.as_deref(), Some("Draw a card."));
    assert_eq!(
        mapping.prompt.extensions["x_vizier_ui_v1"]["prompt"],
        "Choose modes."
    );

    let picks = |names: &[&str]| AnswerSpec::Modes {
        picks: names.iter().map(|&name| ChoiceId(name.into())).collect(),
    };
    let command = command_for(&mapping.kind, &picks(&["m1", "m0", "m0"])).expect("legal");
    assert_eq!(
        command,
        MagicCommand::ChooseModes {
            decision_id: ID,
            decision_revision: REVISION,
            modes: vec![ModeId(20), ModeId(10), ModeId(10)],
        }
    );
    let refused = |names: &[&str]| refusal(&mapping.kind, &picks(names));
    let unmet = RejectionReasonCode::ConstraintUnsatisfied;
    assert_eq!(refused(&[]), unmet, "too few");
    assert_eq!(refused(&["m0", "m0", "m0", "m0"]), unmet, "too many");
    assert_eq!(refused(&["m1", "m2"]), unmet, "over the budget");
    assert_eq!(refused(&["m3"]), RejectionReasonCode::UnknownChoiceOrHandle);

    let once = VisibleModeDecision {
        allow_repetition: false,
        budget: None,
        ..self::modes()
    };
    let mapping = build_mode_prompt(&once, 5);
    assert_eq!(refusal(&mapping.kind, &picks(&["m0", "m0"])), unmet);
    assert!(command_for(&mapping.kind, &picks(&["m2", "m1"])).is_ok());
}

#[test]
fn a_number_is_any_legal_one_and_a_refusal_names_them() {
    let gaps = PendingVariable {
        id: VariableId(3),
        minimum: CheckedI64::new(2),
        maximum: CheckedI64::new(8),
        allowed_values: [2, 5, 8].map(CheckedI64::new).to_vec(),
    };
    let mapping = build_variable_prompt(&variables(gaps), 5);
    let PromptSpec::ChooseNumber { variables: told } = &mapping.prompt.spec else {
        panic!("{:?}", mapping.prompt.spec);
    };
    assert_eq!((told[0].min, told[0].max), (2, 8));
    assert_eq!(told[0].suggested, Some(2), "a legal value");
    assert_eq!(told[0].role, "x_value");

    let numbers = |values: &[i32]| AnswerSpec::Numbers {
        values: values.to_vec(),
    };
    assert!(command_for(&mapping.kind, &numbers(&[5])).is_ok());
    let refused = command_for(&mapping.kind, &numbers(&[6])).expect_err("a gap");
    assert_eq!(refused.code, RejectionReasonCode::ConstraintUnsatisfied);
    assert_eq!(refused.detail, "number 0 takes one of 2, 5, 8, got 6");
    for wrong in [&[9][..], &[1], &[], &[2, 2]] {
        assert_eq!(
            refusal(&mapping.kind, &numbers(wrong)),
            RejectionReasonCode::ConstraintUnsatisfied,
            "{wrong:?}"
        );
    }
}

#[test]
fn a_change_of_text_offers_every_exchange_of_its_words() {
    let options = |domain| {
        let mapping = build_text_word_prompt(&text_word(domain), 5);
        let PromptSpec::ChooseValue { options, .. } = mapping.prompt.spec else {
            panic!("{:?}", mapping.prompt.spec);
        };
        let substitutions: BTreeSet<_> = options
            .iter()
            .map(|option| {
                let choice = ValuePick::ChoiceId {
                    choice_id: option.choice_id.clone(),
                };
                let command = command_for(&mapping.kind, &AnswerSpec::Value { choice });
                let MagicCommand::ChooseTextWordSubstitution { substitution, .. } =
                    command.expect("legal")
                else {
                    panic!("another command");
                };
                assert!(domain.admits(substitution.domain()));
                assert!(substitution.has_distinct_words());
                format!("{substitution:?}")
            })
            .collect();
        assert_eq!(substitutions.len(), options.len(), "an exchange twice");
        options
            .into_iter()
            .map(|option| option.value)
            .collect::<Vec<_>>()
    };
    let colors = options(TextWordDomain::Color);
    let lands = options(TextWordDomain::BasicLandType);
    assert_eq!((colors.len(), lands.len()), (20, 20));
    assert!(colors.contains(&"Red to Blue".to_owned()));
    assert!(lands.contains(&"Forest to Island".to_owned()));
    let both = options(TextWordDomain::ColorOrBasicLandType);
    assert_eq!(both, [colors, lands].concat());
}

#[test]
fn a_payment_takes_only_the_automatic_one() {
    let pay = |auto_pay_available| MappingKind::PayMana {
        decision: DecisionRef {
            id: ID,
            revision: REVISION,
        },
        auto_pay_available,
    };
    let auto = AnswerSpec::Mana(ManaAnswer::ConfirmAuto);
    assert!(command_for(&pay(true), &auto).is_ok());
    assert_eq!(
        refusal(&pay(false), &auto),
        RejectionReasonCode::ConstraintUnsatisfied
    );
}
