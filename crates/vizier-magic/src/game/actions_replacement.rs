#[path = "actions_special_group_validation.rs"]
mod special_groups;
use std::collections::BTreeSet;

use super::{EngineFault, MagicEngine};
use crate::game::{
    ObjectGroupChoiceKind, ReplacementChoiceKind, discard_replacement, forced_sacrifice, in_flight,
    skip_replacement,
};

impl MagicEngine {
    pub(super) fn validate_in_flight_replacement(
        &self,
        in_flight: &in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        let in_flight::InFlightStage::ReplacementChoice { proposal, options } = &in_flight.stage
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if let in_flight::RuleReplacementProposal::DeathZoneMove { .. } = proposal {
            if in_flight.subject == in_flight::InFlightSubject::TurnBoundary {
                return crate::game::state_based_death_choice::validate(
                    self, in_flight, proposal, options,
                );
            }
            return crate::game::resolution_evaluation::destruction::validate_bound(
                self, in_flight,
            );
        }
        if let in_flight::RuleReplacementProposal::LifeGain { .. }
        | in_flight::RuleReplacementProposal::TokenCreation { .. }
        | in_flight::RuleReplacementProposal::CountedEvent { .. } = proposal
        {
            return crate::game::life_replacement::validate(self, in_flight, proposal, options);
        }
        if let in_flight::RuleReplacementProposal::Destruction { .. } = proposal {
            if in_flight.subject == in_flight::InFlightSubject::TurnBoundary {
                return crate::game::state_based_protection::validate(self, in_flight);
            }
            return crate::game::resolution_evaluation::destruction::validate_bound(
                self, in_flight,
            );
        }
        let selections = &in_flight.rule_replacement_selections;
        let proposal_matches = match proposal {
            in_flight::RuleReplacementProposal::Draw { .. } => {
                skip_replacement::draw_choice_player(self, proposal, options, selections)
                    == in_flight.decision_player
            }
            in_flight::RuleReplacementProposal::Turn { player, .. } => {
                *player == in_flight.decision_player
            }
            in_flight::RuleReplacementProposal::LifeGain { .. }
            | in_flight::RuleReplacementProposal::TokenCreation { .. }
            | in_flight::RuleReplacementProposal::CountedEvent { .. }
            | in_flight::RuleReplacementProposal::DeathZoneMove { .. }
            | in_flight::RuleReplacementProposal::Destruction { .. } => {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        };
        let sources = options
            .iter()
            .map(|option| option.source)
            .collect::<BTreeSet<_>>();
        let expected = match proposal {
            in_flight::RuleReplacementProposal::Draw { .. } => {
                skip_replacement::current_draw_choice(self, proposal, selections)
            }
            in_flight::RuleReplacementProposal::Turn { .. } => {
                skip_replacement::current_turn_choice(
                    self,
                    skip_replacement::TurnAnswers::of(Some(in_flight)),
                )
            }
            in_flight::RuleReplacementProposal::LifeGain { .. }
            | in_flight::RuleReplacementProposal::TokenCreation { .. }
            | in_flight::RuleReplacementProposal::CountedEvent { .. }
            | in_flight::RuleReplacementProposal::DeathZoneMove { .. }
            | in_flight::RuleReplacementProposal::Destruction { .. } => {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        };
        if !proposal_matches
            || !expected
                .as_ref()
                .is_some_and(|(expected_proposal, expected_options)| {
                    expected_proposal == proposal
                        && expected_options.len() == options.len()
                        && expected_options.iter().all(|expected| {
                            options.iter().any(|option| {
                                option.source == expected.source && option.kind == expected.kind
                            })
                        })
                })
            || options.is_empty()
            || sources.len() != options.len()
            || options.iter().enumerate().any(|(index, option)| {
                usize::try_from(option.id).ok() != index.checked_add(1)
                    || option
                        .source
                        .is_some_and(|source| !self.state.objects().contains(source))
                    || !matches!(
                        (proposal, option.kind),
                        (
                            in_flight::RuleReplacementProposal::Draw { .. },
                            ReplacementChoiceKind::SkipDraw
                        ) | (
                            in_flight::RuleReplacementProposal::Turn { .. },
                            ReplacementChoiceKind::SkipTurn
                        )
                    )
            })
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }

    fn pending_evaluated_object_group(&self) -> bool {
        crate::game::resolution_evaluation::object_selection::pending(self)
            || crate::game::resolution_evaluation::simultaneous_sacrifice::pending(self)
            || crate::game::resolution_evaluation::players_selection::pending(self)
            || crate::game::resolution_evaluation::voting::pending(self)
            || crate::game::resolution_evaluation::clash::pending(self)
            || crate::game::resolution_evaluation::public_library_piles::current(self).is_some()
            || crate::game::resolution_evaluation::pending_resource_payment(self)
            || crate::game::resolution_evaluation::pending_basic_land_search(self)
            || crate::game::resolution_evaluation::pending_region_card_move(self)
            || crate::game::resolution_evaluation::pending_scry(self)
    }

    pub(in crate::game) fn validate_in_flight_object_group(
        &self,
        in_flight: &in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        let in_flight::InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } = &in_flight.stage
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if crate::game::resolution_evaluation::devour::pending(self) {
            return crate::game::resolution_evaluation::devour::validate(self, in_flight);
        }
        if crate::game::entry_exile::is_pending(self) {
            return crate::game::entry_exile::validate(self, in_flight);
        }
        let offered = in_flight::ObjectGroupChoiceSpec {
            source: *source,
            kind: *kind,
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.clone(),
        };
        if let Some(result) =
            crate::game::resolution_object_set_choice::validate(self, in_flight, &offered)
        {
            return result;
        }
        if self.pending_evaluated_object_group() {
            return crate::game::resolution_evaluation::validate(self, in_flight);
        }
        if let Some(result) = special_groups::validate(self, in_flight, &offered) {
            return result;
        }
        if let Some((player, choice)) = crate::game::commander_redirect::pending_choice(self) {
            return (player == in_flight.decision_player && choice.same_selection_domain(&offered))
                .then_some(())
                .ok_or(EngineFault::InvalidInFlightChoices);
        }
        let purpose_matches = match (kind, in_flight.subject) {
            (
                ObjectGroupChoiceKind::OpeningHandBottom
                | ObjectGroupChoiceKind::PutPermanentFromHand,
                in_flight::InFlightSubject::OpeningHand,
            ) => crate::game::mulligan_choice::current_choice(self).is_some_and(
                |(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                },
            ),
            (
                ObjectGroupChoiceKind::CleanupDiscard,
                in_flight::InFlightSubject::ResolutionSpell(object),
            ) => {
                // The cleanup step owns no spell, so every spell-owned choice
                // has to match the specification its own module recomputes.
                let choice = crate::game::chosen_hand_discard::current_choice(self, object)
                    .or_else(|| {
                        crate::game::fractional_resource_sequence::current_choice(self, object)
                    })
                    .or_else(|| {
                        crate::game::each_player_discard_up_to_damage::current_choice(self, object)
                    })
                    .or_else(|| crate::game::resource_equalization::current_choice(self, object));
                choice.is_some_and(|(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                })
            }
            (
                ObjectGroupChoiceKind::CleanupDiscard,
                in_flight::InFlightSubject::ResolutionAbility(object),
            ) => crate::game::resolution_evaluation::library_top_choice(self, object)
                .or_else(|| crate::game::resolution_evaluation::explore_choice(self, object))
                .or_else(|| crate::game::chosen_hand_discard::current_choice(self, object))
                .or_else(|| crate::game::draw_choose_cards_pay_life::current_choice(self, object))
                .is_some_and(|(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                }),
            (ObjectGroupChoiceKind::CleanupDiscard, _) => true,
            (
                ObjectGroupChoiceKind::CostPayment,
                in_flight::InFlightSubject::Cast(object)
                | in_flight::InFlightSubject::CastBack(object),
            ) => {
                crate::game::collect_evidence_cast::valid_domain(self, in_flight, object, &offered)
            }
            (
                ObjectGroupChoiceKind::CostPayment,
                in_flight::InFlightSubject::ResolutionAbility(object),
            ) => crate::game::resolution_object_payment::current_choice(self, object).is_some_and(
                |(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                },
            ),
            (ObjectGroupChoiceKind::CommanderReturn, in_flight::InFlightSubject::TurnBoundary) => {
                crate::game::commander_return::validate(self, in_flight, &offered)
            }
            (ObjectGroupChoiceKind::FaceUpHost, in_flight::InFlightSubject::TurnBoundary) => {
                crate::game::face_up_choice::validate(self, in_flight, &offered)
            }
            (
                ObjectGroupChoiceKind::SacrificePermanents,
                in_flight::InFlightSubject::TurnBoundary,
            ) => crate::game::combat_attack_payment::current_choice(self, in_flight).is_some_and(
                |(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                },
            ),
            (
                ObjectGroupChoiceKind::SacrificePermanents,
                in_flight::InFlightSubject::ResolutionAbility(object),
            ) => crate::game::any_player_sacrifice_damage::current_choice(self, object)
                .or_else(|| forced_sacrifice::current_choice(self, object))
                .is_some_and(|choice| choice.same_selection_domain(&offered)),
            (
                ObjectGroupChoiceKind::SacrificePermanents,
                in_flight::InFlightSubject::ResolutionSpell(object),
            ) => {
                let choice =
                    crate::game::fractional_resource_sequence::current_choice(self, object)
                        .or_else(|| {
                            crate::game::resource_equalization::current_choice(self, object)
                        });
                choice.is_some_and(|(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                })
            }
            (
                ObjectGroupChoiceKind::LibrarySelection,
                in_flight::InFlightSubject::ResolutionAbility(object),
            ) if crate::game::resolution_evaluation::scry_choice(self, object).is_some_and(
                |(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                },
            ) =>
            {
                true
            }
            (
                ObjectGroupChoiceKind::LibrarySelection,
                in_flight::InFlightSubject::ResolutionAbility(object),
            ) if crate::game::target_hand_search::group_choice_matches(
                self,
                object,
                &crate::game::target_hand_search::GroupStage {
                    decision_player: in_flight.decision_player,
                    source: *source,
                    minimum: *minimum,
                    maximum: *maximum,
                    ordered: *ordered,
                    candidates,
                },
            ) =>
            {
                true
            }
            (
                ObjectGroupChoiceKind::LibrarySelection,
                in_flight::InFlightSubject::ResolutionAbility(_),
            ) if crate::game::resolution_evaluation::valid_library_subset_cursor(
                self, in_flight,
            ) =>
            {
                true
            }
            (ObjectGroupChoiceKind::LibrarySelection, _) => {
                crate::game::resolution_evaluation::replacement_effect(self, in_flight)
                    .and_then(|effect| {
                        crate::game::draw_selection_replacement::current_choice(self, effect)
                    })
                    .is_some_and(|(player, choice)| {
                        player == in_flight.decision_player
                            && choice.same_selection_domain(&offered)
                    })
            }
            (
                ObjectGroupChoiceKind::CoordinatedLandSelection,
                in_flight::InFlightSubject::ResolutionAbility(_),
            ) => crate::game::resolution_evaluation::validate_coordinated_land_selection(
                self, in_flight,
            )
            .is_ok(),
            (
                ObjectGroupChoiceKind::CoordinatedLandSelection,
                in_flight::InFlightSubject::ResolutionSpell(object),
            ) => crate::game::destruction_life_payment::allocation::current_choice(self, object)
                .is_some_and(|(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                }),
            (
                ObjectGroupChoiceKind::PhaseOutSubset,
                in_flight::InFlightSubject::ResolutionAbility(_),
            ) => crate::game::resolution_evaluation::phase_out_stage_matches(self, in_flight),
            (
                ObjectGroupChoiceKind::PutPermanentFromHand,
                in_flight::InFlightSubject::ResolutionSpell(object),
            ) => crate::game::each_player_put_permanent::current_choice(self, object).is_some_and(
                |(player, choice)| {
                    player == in_flight.decision_player && choice.same_selection_domain(&offered)
                },
            ),
            (
                ObjectGroupChoiceKind::PutPermanentFromHand
                | ObjectGroupChoiceKind::SacrificePermanents
                | ObjectGroupChoiceKind::CostPayment
                | ObjectGroupChoiceKind::OpeningHandBottom
                | ObjectGroupChoiceKind::CoordinatedLandSelection
                | ObjectGroupChoiceKind::RevealHandCards
                | ObjectGroupChoiceKind::CommanderReturn
                | ObjectGroupChoiceKind::FaceUpHost
                | ObjectGroupChoiceKind::PlayerOrPlaneswalker
                | ObjectGroupChoiceKind::PhaseOutSubset
                | ObjectGroupChoiceKind::MiracleReveal,
                _,
            ) => false,
        };
        if !purpose_matches || !valid_group_objects(self, &offered) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }

    pub(super) fn validate_in_flight_discard_placement(
        &self,
        in_flight: &in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        let in_flight::InFlightStage::DiscardPlacementChoice { source, cards } = &in_flight.stage
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let unique = cards.iter().copied().collect::<BTreeSet<_>>();
        if cards.is_empty()
            || unique.len() != cards.len()
            || source.is_some_and(|source| !self.state.objects().contains(source))
            || cards
                .iter()
                .any(|object| !self.state.objects().contains(*object))
            || discard_replacement::discard_source(self, in_flight.decision_player)? != *source
            || cards.iter().any(|card| {
                !discard_replacement::card_in_hand(self, in_flight.decision_player, *card)
            })
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }
}

fn valid_group_objects(engine: &MagicEngine, offered: &in_flight::ObjectGroupChoiceSpec) -> bool {
    let unique = offered.candidates.iter().copied().collect::<BTreeSet<_>>();
    offered.minimum <= offered.maximum
        && usize::try_from(offered.maximum).is_ok_and(|value| value <= offered.candidates.len())
        && unique.len() == offered.candidates.len()
        && offered
            .source
            .is_none_or(|source| engine.state.objects().contains(source))
        && offered
            .candidates
            .iter()
            .all(|object| engine.state.objects().contains(*object))
}
