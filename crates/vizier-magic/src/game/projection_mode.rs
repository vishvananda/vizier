//! Public mode decisions, including typed creature-type declarations.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicEngine, VisibleModeDecision};
use crate::game::resolution_evaluation::exile_play::faces;
use crate::game::{
    cascade, casualty, dash, entry_values, evoke, freerunning,
    in_flight::{InFlightAction, InFlightStage, InFlightSubject},
    mode_offers, mutate, offspring, sneak, split_cast, warp,
};
use vizier_core::PlayerId;

impl MagicEngine {
    #[cold]
    #[inline(never)]
    pub(super) fn project_mode(&self, viewer: PlayerId) -> Option<VisibleModeDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let cast_cost = if let InFlightStage::Modes { modes, .. } = &in_flight.stage {
            cast_cost_label(self, in_flight, modes)
        } else {
            None
        };
        let mana_trigger = self.active_mana_trigger_question(in_flight).ok().flatten();
        let (minimum, maximum, modes, labels, prompt, cancelable) = match &in_flight.stage {
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if let Some(question) = mana_trigger => {
                let prompt = if question.choose_produced_kind {
                    "Choose which type of mana to add"
                } else {
                    "Choose whether to add mana"
                };
                let labels = modes
                    .iter()
                    .zip(question.options)
                    .map(|(id, (_, label))| (id.0, label))
                    .collect();
                (*minimum, *maximum, modes.clone(), labels, prompt, false)
            }
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if faces::context(self, in_flight.subject, in_flight.decision_player, modes)
                .is_some()
                || crate::game::controlled_play::land::face_context(
                    self,
                    in_flight.subject,
                    in_flight.decision_player,
                    modes,
                )
                .is_some() =>
            {
                (
                    *minimum,
                    *maximum,
                    modes.clone(),
                    faces::labels(self, in_flight.subject.object(), modes),
                    "Choose a face to play",
                    self.mode_decision_cancelable(in_flight.subject),
                )
            }
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if cascade::expected_face_modes(self, in_flight).is_some() => (
                *minimum,
                *maximum,
                modes.clone(),
                cascade::face_labels(self, in_flight),
                "Choose a spell face",
                false,
            ),
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if crate::game::web_slinging::mode_contract(self, in_flight).is_some() => (
                *minimum,
                *maximum,
                modes.clone(),
                std::collections::BTreeMap::from([
                    (
                        crate::game::web_slinging::CAST_OPTIONS[0].0,
                        "Pay mana cost".to_owned(),
                    ),
                    (
                        crate::game::web_slinging::CAST_OPTIONS[1].0,
                        "Pay web-slinging cost".to_owned(),
                    ),
                ]),
                "Choose casting cost",
                self.mode_decision_cancelable(in_flight.subject),
            ),
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if crate::game::offered_cost::is_election(modes) => (
                *minimum,
                *maximum,
                modes.clone(),
                modes
                    .iter()
                    .map(|mode| {
                        (
                            mode.0,
                            crate::game::offered_cost::label(self, in_flight, *mode),
                        )
                    })
                    .collect(),
                "Choose casting cost",
                self.mode_decision_cancelable(in_flight.subject),
            ),
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if crate::game::surge::mode_contract(self, in_flight).is_some() => (
                *minimum,
                *maximum,
                modes.clone(),
                std::collections::BTreeMap::from([
                    (1, "Pay mana cost".to_owned()),
                    (
                        2,
                        crate::game::surge::label(self, in_flight.subject.object()).to_owned(),
                    ),
                ]),
                "Choose casting cost",
                self.mode_decision_cancelable(in_flight.subject),
            ),
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if let InFlightSubject::Cast(object) = in_flight.subject
                && let Some(label) = casualty::election_label(self, in_flight.subject)
                && *modes == casualty::cast_modes(self, object, in_flight.decision_player) =>
            {
                (
                    *minimum,
                    *maximum,
                    modes.clone(),
                    modes
                        .iter()
                        .map(|mode| {
                            (
                                mode.0,
                                if mode.0 == casualty::CAST_OPTIONS[0].0 {
                                    "Cast without casualty".to_owned()
                                } else {
                                    label.clone()
                                },
                            )
                        })
                        .collect(),
                    "Choose casualty",
                    self.mode_decision_cancelable(in_flight.subject),
                )
            }
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if let InFlightSubject::Cast(object) = in_flight.subject
                && offspring::cost(self, object).is_some()
                && *modes == offspring::CAST_OPTIONS =>
            {
                (
                    *minimum,
                    *maximum,
                    modes.clone(),
                    std::collections::BTreeMap::from([
                        (1, "Cast without offspring".to_owned()),
                        (2, "Pay offspring cost".to_owned()),
                    ]),
                    "Choose offspring",
                    self.mode_decision_cancelable(in_flight.subject),
                )
            }
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if let Some(labels) = split_cast::mode_labels(self, in_flight, modes) => (
                *minimum,
                *maximum,
                modes.clone(),
                labels,
                "Choose a split spell face",
                self.mode_decision_cancelable(in_flight.subject),
            ),
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if matches!(in_flight.subject, InFlightSubject::ResolutionSpell(_))
                && mutate::mode_contract(self, in_flight)
                    .is_some_and(|(_, _, expected)| expected == *modes) =>
            {
                (
                    *minimum,
                    *maximum,
                    modes.clone(),
                    std::collections::BTreeMap::from([
                        (1, "Put it on top".to_owned()),
                        (2, "Put it under".to_owned()),
                    ]),
                    "Choose where to merge the mutating spell",
                    false,
                )
            }
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } if let Some(alternative) = cast_cost => (
                *minimum,
                *maximum,
                modes.clone(),
                modes
                    .iter()
                    .map(|mode| {
                        (
                            mode.0,
                            if mode.0 == 1 {
                                "Pay mana cost"
                            } else {
                                alternative
                            }
                            .to_owned(),
                        )
                    })
                    .collect(),
                "Choose casting cost",
                self.mode_decision_cancelable(in_flight.subject),
            ),
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } => (
                *minimum,
                *maximum,
                modes.clone(),
                activation_mana_labels(self, in_flight, modes)
                    .or_else(|| resolution_keyword_labels(self, in_flight, modes))
                    .unwrap_or_default(),
                "Choose modes",
                self.mode_decision_cancelable(in_flight.subject),
            ),
            InFlightStage::EntryValues(_)
                if entry_values::current_payment(self, in_flight).is_some() =>
            {
                let (payment, options) = entry_values::current_payment(self, in_flight)?;
                let (minimum, maximum, modes) =
                    crate::game::entry_payment::modes(&payment, options);
                let prompt = if crate::game::entry_payment::mandatory_placement(&payment) {
                    "Choose a permanent to receive a counter"
                } else {
                    "Pay as this permanent enters?"
                };
                (
                    minimum,
                    maximum,
                    modes,
                    crate::game::entry_payment::labels(
                        self,
                        in_flight.decision_player,
                        in_flight.subject.object(),
                        payment,
                        &entry_values::current_reservation(self, in_flight)?,
                    ),
                    prompt,
                    false,
                )
            }
            // The modes of a profile carry no label, as when the spell of the
            // permanent asks. The modes of a number carry one.
            InFlightStage::EntryValues(_)
                if let Some(count) = entry_values::current_profile(self, in_flight) =>
            {
                (
                    1,
                    1,
                    (1..=count).map(crate::state::ModeId).collect(),
                    entry_values::current_mode_labels(self, in_flight),
                    "Choose modes",
                    false,
                )
            }
            InFlightStage::EntryValues(_) => entry_value_prompt(self, in_flight)?,
            InFlightStage::Payment(_)
            | InFlightStage::CoinFlipDecision { .. }
            | InFlightStage::ComponentChoice { .. }
            | InFlightStage::DamageOrder { .. }
            | InFlightStage::DiscardPlacementChoice { .. }
            | InFlightStage::ManaAbilityChoice { .. }
            | InFlightStage::ObjectChoice { .. }
            | InFlightStage::ObjectGroupChoice { .. }
            | InFlightStage::PlayerChoice { .. }
            | InFlightStage::ProliferateChoice { .. }
            | InFlightStage::ReplacementChoice { .. }
            | InFlightStage::TapStateChoice { .. }
            | InFlightStage::Targets { .. }
            | InFlightStage::TextWordChoice { .. }
            | InFlightStage::TriggerOrder { .. }
            | InFlightStage::VentureChoice { .. }
            | InFlightStage::ValueChoice { .. }
            | InFlightStage::Variables { .. } => return None,
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        let mut decision = (authority == viewer).then(|| VisibleModeDecision {
            allow_repetition: self.mode_subject_allows_repetition(in_flight.subject),
            budget: self.mode_subject_budget(in_flight.subject, &modes),
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable,
            prompt: prompt.to_owned(),
            minimum,
            maximum,
            modes,
            labels,
        })?;
        if matches!(in_flight.stage, InFlightStage::Modes { .. }) {
            mode_offers::narrow(self, in_flight, &mut decision);
        }
        Some(decision)
    }
}

/// The bounds, the choices, the labels, the question and whether the decision
/// can be canceled.
type Prompt = (
    u32,
    u32,
    Vec<crate::state::ModeId>,
    std::collections::BTreeMap<u32, String>,
    &'static str,
    bool,
);

/// The question about a value that a permanent chooses as it enters.
fn entry_value_prompt(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<Prompt> {
    Some(match entry_values::current_kind(engine, in_flight)? {
        vizier_content_magic::EntryValueKind::CreatureType => (
            1,
            1,
            engine
                .pack
                .creature_types
                .iter()
                .map(|id| crate::state::ModeId(id.index() + 1))
                .collect(),
            engine
                .pack
                .creature_types
                .iter()
                .filter_map(|id| {
                    engine
                        .pack
                        .catalog()
                        .registries
                        .subtypes
                        .get(*id)
                        .map(|entry| (id.index() + 1, entry.external_id.clone()))
                })
                .collect(),
            "Choose a creature type",
            false,
        ),
        vizier_content_magic::EntryValueKind::Listed(list) => {
            let options = entry_values::listed_type::options(engine, list);
            (
                1,
                1,
                options.iter().map(|(mode, _)| *mode).collect(),
                options
                    .into_iter()
                    .map(|(mode, label)| (mode.0, label))
                    .collect(),
                match list.quality() {
                    vizier_content_magic::EntryValueKind::Color => "Choose a color",
                    vizier_content_magic::EntryValueKind::BasicLandType => {
                        "Choose a basic land type"
                    }
                    vizier_content_magic::EntryValueKind::Opponent
                    | vizier_content_magic::EntryValueKind::LookedAtOpponent
                    | vizier_content_magic::EntryValueKind::CreatureType
                    | vizier_content_magic::EntryValueKind::CardType
                    | vizier_content_magic::EntryValueKind::ColorExceptWhite
                    | vizier_content_magic::EntryValueKind::ColorExceptBlue
                    | vizier_content_magic::EntryValueKind::ColorExceptBlack
                    | vizier_content_magic::EntryValueKind::ColorExceptRed
                    | vizier_content_magic::EntryValueKind::ColorExceptGreen
                    | vizier_content_magic::EntryValueKind::AnchorWords { .. }
                    | vizier_content_magic::EntryValueKind::Listed(_)
                    | vizier_content_magic::EntryValueKind::Player
                    | vizier_content_magic::EntryValueKind::ControllingOpponent
                    | vizier_content_magic::EntryValueKind::Parity
                    | vizier_content_magic::EntryValueKind::OtherCreature
                    | vizier_content_magic::EntryValueKind::CardName(_) => "Choose a type",
                },
                false,
            )
        }
        vizier_content_magic::EntryValueKind::CardType => {
            let options = entry_values::card_type::options(engine);
            (
                1,
                1,
                options.iter().map(|(mode, _)| *mode).collect(),
                options
                    .into_iter()
                    .map(|(mode, label)| (mode.0, label))
                    .collect(),
                "Choose a card type",
                false,
            )
        }
        kind @ (vizier_content_magic::EntryValueKind::Color
        | vizier_content_magic::EntryValueKind::ColorExceptWhite
        | vizier_content_magic::EntryValueKind::ColorExceptBlue
        | vizier_content_magic::EntryValueKind::ColorExceptBlack
        | vizier_content_magic::EntryValueKind::ColorExceptRed
        | vizier_content_magic::EntryValueKind::ColorExceptGreen) => (
            1,
            1,
            entry_values::color_modes_for(kind),
            (1..=5)
                .zip(["White", "Blue", "Black", "Red", "Green"])
                .filter(|(id, _)| kind.excluded_color_index() != Some((id - 1) as usize))
                .map(|(id, name)| (id, name.to_owned()))
                .collect(),
            "Choose a color",
            false,
        ),
        vizier_content_magic::EntryValueKind::AnchorWords { first, second } => (
            1,
            1,
            vec![crate::state::ModeId(1), crate::state::ModeId(2)],
            [(1, first), (2, second)]
                .into_iter()
                .map(|(id, word)| (id, word.printed().to_owned()))
                .collect(),
            "Choose an anchor word",
            false,
        ),
        vizier_content_magic::EntryValueKind::Parity => (
            1,
            1,
            vec![crate::state::ModeId(1), crate::state::ModeId(2)],
            [(1, "Odd"), (2, "Even")]
                .into_iter()
                .map(|(id, word)| (id, word.to_owned()))
                .collect(),
            "Choose odd or even",
            false,
        ),
        vizier_content_magic::EntryValueKind::BasicLandType
        | vizier_content_magic::EntryValueKind::Player
        | vizier_content_magic::EntryValueKind::Opponent
        | vizier_content_magic::EntryValueKind::ControllingOpponent
        | vizier_content_magic::EntryValueKind::OtherCreature
        | vizier_content_magic::EntryValueKind::LookedAtOpponent
        | vizier_content_magic::EntryValueKind::CardName(_) => return None,
    })
}

// Each label names the intrinsic color election exposed to the player.
// Mana modifiers and triggered mana are applied to the eventual production.
fn activation_mana_labels(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    modes: &[crate::state::ModeId],
) -> Option<std::collections::BTreeMap<u32, String>> {
    use crate::game::evaluator::{CoreActionEffect, ProgramEffect};

    let InFlightSubject::ActivatedAbility(activation) = cursor.subject else {
        return None;
    };
    let definition =
        engine.effective_mana_ability_definition(activation.source, activation.ability_ordinal)?;
    let choice = definition.mode_choice.as_ref()?;
    if choice.minimum != 1 || choice.maximum != 1 {
        return None;
    }
    let activation = crate::ManaAbilityActivation {
        source: activation.source,
        ability_ordinal: activation.ability_ordinal,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    modes
        .iter()
        .map(|mode| {
            let choices = crate::state::StackChoices {
                modes: vec![*mode],
                ..Default::default()
            };
            let effects = engine
                .mana_effects_for(cursor.decision_player, activation, Some(&choices))
                .ok()??;
            if effects.is_empty() {
                return None;
            }
            let outputs = effects
                .iter()
                .map(|effect| {
                    let ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                        kind,
                        amount,
                        ..
                    }) = effect
                    else {
                        return None;
                    };
                    Some(super::mana_output_label(*kind, i64::from(*amount)))
                })
                .collect::<Option<Vec<_>>>()?;
            Some((mode.0, format!("Add {}", outputs.join(" + "))))
        })
        .collect()
}

fn resolution_keyword_labels(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    modes: &[crate::state::ModeId],
) -> Option<std::collections::BTreeMap<u32, String>> {
    use vizier_content_magic::{AbilityOwner, ReminderPolicy, RulesTextRenderer, RulesTextToken};

    let InFlightSubject::ResolutionAbility(_) = cursor.subject else {
        return None;
    };
    let ability = engine.ability_for_subject(cursor.subject)?;
    if !ability.chooses_modes_on_resolution() {
        return None;
    }
    let choice = ability.mode_choice.as_deref()?;
    if !choice
        .modes
        .iter()
        .map(|mode| mode.ordinal)
        .eq(modes.iter().map(|id| id.0))
    {
        return None;
    }
    let catalog = engine.pack.catalog();
    let name = match ability.owner {
        AbilityOwner::Face(face) => catalog.face(face)?.name,
        AbilityOwner::Token(token) => catalog.token(token)?.name,
    };
    let report = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_current(
        name,
        &[ability.id],
        &[],
        &[],
    );
    if !report.is_complete() {
        return None;
    }
    let keywords = report
        .blocks
        .iter()
        .flat_map(|block| &block.tokens)
        .filter_map(|token| {
            if let RulesTextToken::Keyword(keyword, _) = token {
                catalog
                    .registries
                    .keywords
                    .get(*keyword)
                    .map(|term| &term.external_id)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if keywords.len() != modes.len() {
        return None;
    }
    Some(
        modes
            .iter()
            .zip(keywords)
            .map(|(id, label)| (id.0, label.clone()))
            .collect(),
    )
}

fn cast_cost_label(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    modes: &[crate::state::ModeId],
) -> Option<&'static str> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    let matches_contract = |contract: Option<(u32, u32, Vec<crate::state::ModeId>)>| {
        contract.is_some_and(|(_, _, expected)| expected == modes)
    };
    if matches_contract(dash::mode_contract(engine, cursor)) {
        Some("Pay dash cost")
    } else if matches_contract(warp::mode_contract(engine, cursor)) {
        Some("Pay warp cost")
    } else if matches_contract(sneak::mode_contract(engine, cursor)) {
        Some("Pay sneak cost")
    } else if matches_contract(freerunning::mode_contract(engine, cursor)) {
        Some("Pay freerunning cost")
    } else if matches_contract(mutate::mode_contract(engine, cursor)) {
        Some("Pay mutate cost")
    } else if modes == evoke::CAST_OPTIONS
        && evoke::can_elect(engine, object, cursor.decision_player)
        && engine
            .ability_for_subject(cursor.subject)
            .is_none_or(|ability| ability.mode_choice.is_none())
    {
        Some("Pay evoke cost")
    } else {
        None
    }
}
