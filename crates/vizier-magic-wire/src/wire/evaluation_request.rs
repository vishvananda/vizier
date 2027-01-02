#![forbid(clippy::wildcard_enum_match_arm)]

#[path = "evaluation_simultaneous_sacrifice.rs"]
mod simultaneous_sacrifice;

#[path = "evaluation_players_selection.rs"]
mod players_selection;

#[path = "evaluation_blight.rs"]
mod blight;

#[path = "evaluation_counter_choice.rs"]
mod counter_choice;

#[path = "evaluation_mana_payment.rs"]
mod mana_payment;

#[path = "evaluation_retarget.rs"]
mod retarget;

#[path = "evaluation_stack_copy.rs"]
mod stack_copy;

use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::{
    WireError, decode_component_id, decode_counter_kind_id, decode_object_id, decode_player,
    decode_reference, decode_target, encode_component_id, encode_counter_kind_id, encode_object_id,
    encode_player, encode_reference, encode_target, required,
};
use crate::state::{
    ConniveCounterInstruction, ConniveDiscardInstruction, CoordinatedLandSelectionInstruction,
    CoordinatedLandSelectionPhase, CoordinatedLandSelectionTappedCreature,
    CounterDistributionInstruction, DiscardInstruction, EvaluationRequest,
    PhaseOutSubsetInstruction,
};

#[path = "evaluation_clash.rs"]
pub(super) mod clash;
use super::damage;
use super::value::{counter_object, counter_player, decode_counter_source};

#[path = "evaluation_object_selection.rs"]
mod object_selection;

pub(super) fn encode(request: &EvaluationRequest) -> private::EvaluationRequest {
    private::EvaluationRequest {
        kind: Some(match request {
            EvaluationRequest::AttackingCopies(request) => {
                private::evaluation_request::Kind::AttackingCopies(encode_attacking_copies(request))
            }
            EvaluationRequest::OutsideCard(request) => {
                private::evaluation_request::Kind::OutsideCard(private::EvaluationOutsideCard {
                    player: Some(encode_player(request.player)),
                    candidates: request
                        .candidates
                        .iter()
                        .copied()
                        .map(encode_component_id)
                        .collect(),
                    reveal: request.reveal,
                    top_of_library: request.top_of_library,
                })
            }
            EvaluationRequest::ObjectSelection(request) => object_selection::encode(request),
            EvaluationRequest::Bidding(request) => {
                private::evaluation_request::Kind::Bidding(crate::wire::bidding::encode(request))
            }
            EvaluationRequest::BoundedPlayerDraws(request) => {
                private::evaluation_request::Kind::BoundedPlayerDraws(
                    private::EvaluationBoundedPlayerDraws {
                        controller: Some(encode_player(request.controller)),
                        maximum: u32::from(request.terms.maximum),
                        other_players_only: request.terms.other_players_only,
                        life_per_undrawn_card: u32::from(request.terms.life_per_undrawn_card),
                        progress: Some(crate::wire::bounded_draws::encode(&request.progress)),
                    },
                )
            }
            EvaluationRequest::SimultaneousSacrifice(request) => {
                private::evaluation_request::Kind::SimultaneousSacrifice(
                    simultaneous_sacrifice::encode(request),
                )
            }
            EvaluationRequest::PlayersObjectSelection(request) => {
                private::evaluation_request::Kind::PlayersObjectSelection(
                    players_selection::encode(request),
                )
            }
            EvaluationRequest::PublicLibraryPiles(request) => {
                private::evaluation_request::Kind::PublicLibraryPiles(
                    crate::wire::library_piles::encode_request(request),
                )
            }
            EvaluationRequest::CounterDistribution(request) => {
                private::evaluation_request::Kind::CounterDistribution(
                    private::EvaluationCounterDistribution {
                        chooser: Some(encode_player(request.chooser)),
                        counter: Some(encode_counter_kind_id(request.counter)),
                        total: request.total,
                        candidates: request
                            .candidates
                            .iter()
                            .copied()
                            .map(encode_object_id)
                            .collect(),
                    },
                )
            }
            EvaluationRequest::StackCopy(request) => {
                private::evaluation_request::Kind::StackCopy(stack_copy::encode(request))
            }
            EvaluationRequest::Retarget(request) => {
                private::evaluation_request::Kind::Retarget(retarget::encode(request))
            }
            EvaluationRequest::Vote(request) => {
                private::evaluation_request::Kind::Vote(crate::wire::voting::encode(request))
            }
            EvaluationRequest::Clash(request) => {
                private::evaluation_request::Kind::Clash(clash::encode(request))
            }
            EvaluationRequest::Discover(request) => {
                private::evaluation_request::Kind::Discover(private::EvaluationDiscover {
                    player: Some(encode_player(request.player)),
                    limit: request.limit,
                })
            }
            EvaluationRequest::CounterPayment(request) => {
                private::evaluation_request::Kind::CounterPayment(
                    private::EvaluationCounterPayment {
                        target: Some(encode_object_id(request.target)),
                        player: Some(encode_player(request.player)),
                        amount: request.amount.get(),
                    },
                )
            }
            EvaluationRequest::AdjustExistingCounters(request) => {
                private::evaluation_request::Kind::AdjustExistingCounters(
                    private::EvaluationCounterAdjustment {
                        target: Some(encode_object_id(request.target)),
                        player: Some(encode_player(request.player)),
                        maximum: u32::from(request.maximum),
                        current_kind: request.current_kind.map(|kind| {
                            vizier_protocol::vizier::mtg::v2::CounterKindId { value: kind.0 }
                        }),
                        add: request.add.clone(),
                    },
                )
            }
            EvaluationRequest::CounterChoice(request) => {
                private::evaluation_request::Kind::CounterChoice(counter_choice::encode(request))
            }
            EvaluationRequest::ManaPayment(request) => {
                private::evaluation_request::Kind::ManaPayment(mana_payment::encode(request))
            }
            EvaluationRequest::EntryDevour(request) => {
                private::evaluation_request::Kind::EntryDevour(super::entry_devour::encode(request))
            }
            EvaluationRequest::EntryInteger(request) => {
                private::evaluation_request::Kind::EntryInteger(super::entry_integer::encode(
                    request,
                ))
            }
            EvaluationRequest::RegionCardMove(request) => {
                private::evaluation_request::Kind::RegionCardMove(encode_region_card_move(request))
            }
            EvaluationRequest::BasicLandSearch(request) => {
                private::evaluation_request::Kind::BasicLandSearch(
                    private::EvaluationBasicLandSearch {
                        player: Some(encode_player(request.player)),
                        tapped: request.tapped,
                    },
                )
            }
            EvaluationRequest::PerformBlight(request) => {
                private::evaluation_request::Kind::Blight(blight::encode(*request))
            }
            EvaluationRequest::DrawCast(request) => {
                private::evaluation_request::Kind::DrawCast(private::EvaluationDrawCast {
                    copy_target: request
                        .copy
                        .as_ref()
                        .map(|copy| encode_target(&copy.target)),
                    convert_source: request
                        .copy
                        .as_ref()
                        .map(|copy| encode_reference(&copy.convert_source)),
                    player: Some(encode_player(request.player)),
                    count: u32::from(request.count),
                    drawn: request
                        .drawn
                        .iter()
                        .copied()
                        .map(encode_object_id)
                        .collect(),
                    selected: request.selected.map(encode_object_id),
                    exile_play_stage: match request.exile_play {
                        None => 0,
                        Some(crate::state::ExilePlayStage::ExileTop) => 1,
                        Some(crate::state::ExilePlayStage::PlayArrivals) => 2,
                    },
                    offer: request
                        .offer
                        .as_ref()
                        .map(|offer| private::EvaluationOfferCast {
                            card_types: offer.face.code(),
                            subtype: offer.subtype.clone(),
                            shares_card_type: offer.shares_card_type.as_ref().map(encode_reference),
                            maximum_mana_value: offer.maximum_mana_value,
                            terms: u32::try_from(offer.terms.code()).unwrap_or_default(),
                        }),
                })
            }
            EvaluationRequest::ResourcePayment(request) => {
                private::evaluation_request::Kind::ResourcePayment(
                    private::EvaluationResourcePayment {
                        player: Some(encode_player(request.player)),
                        resource: u32::from(request.resource.tag()),
                        life_loss: request.life_loss,
                        optional: request.optional,
                    },
                )
            }
            EvaluationRequest::Venture(request) => {
                private::evaluation_request::Kind::Venture(private::EvaluationVenture {
                    entrance: match request.entrance {
                        crate::state::dungeon::DungeonEntrance::Ordinary => 0,
                        crate::state::dungeon::DungeonEntrance::Undercity => 1,
                    },
                    player: Some(encode_player(request.player)),
                })
            }
            EvaluationRequest::CloakSubset(player) => {
                private::evaluation_request::Kind::CloakSubset(encode_player(*player))
            }
            EvaluationRequest::Populate(request) => {
                private::evaluation_request::Kind::Populate(private::EvaluationPopulate {
                    controller: Some(encode_player(request.controller)),
                    remaining: request.remaining,
                })
            }
            EvaluationRequest::Proliferate(request) => {
                private::evaluation_request::Kind::Proliferate(private::EvaluationProliferate {
                    completed: request.completed,
                    controller: Some(encode_player(request.controller)),
                    remaining: request.remaining,
                })
            }
            EvaluationRequest::CalledCoinSeries(request) => {
                private::evaluation_request::Kind::CalledCoinSeries(
                    private::EvaluationCalledCoinSeries {
                        player: Some(encode_player(request.player)),
                        wins: request.wins,
                        last_win: request.last_win.map(|event| event.0),
                    },
                )
            }
            EvaluationRequest::LibraryMillWalk(request) => {
                private::evaluation_request::Kind::LibraryMillWalk(
                    private::EvaluationLibraryMillWalk {
                        player: Some(encode_player(request.player)),
                        maximum_arrivals: request.maximum_arrivals,
                        visits: request.visits,
                        arrivals: request.arrivals,
                        creature: request.creature.map(encode_object_id),
                    },
                )
            }
            EvaluationRequest::ObjectCoinFlips(request) => {
                private::evaluation_request::Kind::ObjectCoinFlips(
                    private::EvaluationObjectCoinFlips {
                        player: Some(encode_player(request.player)),
                        objects: request
                            .objects
                            .iter()
                            .copied()
                            .map(encode_object_id)
                            .collect(),
                        regeneration_allowed: request.regeneration_allowed,
                        next: u32::from(request.next),
                        tails: request
                            .tails
                            .iter()
                            .copied()
                            .map(encode_object_id)
                            .collect(),
                    },
                )
            }
            EvaluationRequest::RandomHandLife(request) => {
                private::evaluation_request::Kind::RandomHandLife(
                    private::EvaluationRandomHandLife {
                        player: Some(encode_player(request.player)),
                    },
                )
            }
            EvaluationRequest::LibraryTopChoice(request) => {
                private::evaluation_request::Kind::LibraryTopChoice(
                    private::EvaluationLibraryTopChoice {
                        player: Some(encode_player(request.player)),
                        count: request.count,
                    },
                )
            }
            EvaluationRequest::Scry(request) => {
                private::evaluation_request::Kind::CoordinatedLandSelection(encode_scry(request))
            }
            EvaluationRequest::ValueChoice(request) => {
                private::evaluation_request::Kind::ValueChoice(private::EvaluationValueChoice {
                    player: Some(encode_player(request.player)),
                    domain: request.domain.wire_tag(),
                    result: u32::from(request.result),
                    counter_source: request
                        .counter_source
                        .and_then(|source| counter_object(source).map(encode_object_id)),
                    counter_player: request
                        .counter_source
                        .and_then(|source| counter_player(source).map(encode_player)),
                })
            }
            EvaluationRequest::Damage(request) => {
                private::evaluation_request::Kind::Damage(damage::encode(request))
            }
            EvaluationRequest::SourceChoice(request) => {
                private::evaluation_request::Kind::SourceChoice(super::source_choice::encode(
                    *request,
                ))
            }
            EvaluationRequest::MiracleReveal { card, remainder } => {
                private::evaluation_request::Kind::MiracleReveal(private::EvaluationMiracleReveal {
                    card: Some(encode_object_id(*card)),
                    remainder: remainder.map(super::draw::encode),
                })
            }
            EvaluationRequest::Draw(draw) => {
                private::evaluation_request::Kind::Draw(super::draw::encode(*draw))
            }
            EvaluationRequest::Discard(crate::state::DiscardInstruction {
                player,
                chooser,
                count,
                only_if_drawn,
                revealed_spell_types,
            }) => private::evaluation_request::Kind::Discard(private::EvaluationDiscard {
                player: Some(encode_player(*player)),
                count: *count,
                chooser: Some(encode_player(*chooser)),
                only_if_drawn: *only_if_drawn,
                revealed_spell_types: match revealed_spell_types {
                    None => None,
                    Some(vizier_rules::RevealedHandSpellTypes::Instant) => Some(1),
                    Some(vizier_rules::RevealedHandSpellTypes::Sorcery) => Some(2),
                    Some(vizier_rules::RevealedHandSpellTypes::InstantOrSorcery) => Some(3),
                },
            }),
            EvaluationRequest::ConniveDiscard(request) => {
                private::evaluation_request::Kind::ConniveDiscard(
                    private::EvaluationConniveDiscard {
                        player: Some(encode_player(request.player)),
                        creature: Some(encode_object_id(request.creature)),
                        count: request.count,
                    },
                )
            }
            EvaluationRequest::ConniveCounter(request) => {
                private::evaluation_request::Kind::ConniveCounter(
                    private::EvaluationConniveCounter {
                        creature: Some(encode_object_id(request.creature)),
                        count: request.count,
                    },
                )
            }
            EvaluationRequest::PhaseOutSubset(request) => {
                private::evaluation_request::Kind::PhaseOutSubset(
                    private::EvaluationPhaseOutSubset {
                        player: Some(encode_player(request.player)),
                        candidates: request
                            .candidates
                            .iter()
                            .copied()
                            .map(encode_object_id)
                            .collect(),
                    },
                )
            }
            EvaluationRequest::CoordinatedLandSelection(request) => {
                private::evaluation_request::Kind::CoordinatedLandSelection(
                    encode_coordinated_land_selection(request),
                )
            }
        }),
    }
}

pub(super) fn decode(request: private::EvaluationRequest) -> Result<EvaluationRequest, WireError> {
    Ok(match required(request.kind, "evaluation.request")? {
        private::evaluation_request::Kind::CloakSubset(player) => {
            EvaluationRequest::CloakSubset(decode_player(player))
        }
        private::evaluation_request::Kind::AttackingCopies(request) => {
            EvaluationRequest::AttackingCopies(decode_attacking_copies(request)?)
        }
        private::evaluation_request::Kind::ObjectSelection(request) => {
            object_selection::decode(request)?
        }
        private::evaluation_request::Kind::Bidding(request) => {
            EvaluationRequest::Bidding(crate::wire::bidding::decode(request)?)
        }
        private::evaluation_request::Kind::BoundedPlayerDraws(request) => {
            decode_bounded_player_draws(request)?
        }
        private::evaluation_request::Kind::SimultaneousSacrifice(request) => {
            EvaluationRequest::SimultaneousSacrifice(simultaneous_sacrifice::decode(request)?)
        }
        private::evaluation_request::Kind::PlayersObjectSelection(request) => {
            EvaluationRequest::PlayersObjectSelection(players_selection::decode(request)?)
        }
        private::evaluation_request::Kind::PublicLibraryPiles(request) => {
            EvaluationRequest::PublicLibraryPiles(crate::wire::library_piles::decode_request(
                request,
            )?)
        }
        private::evaluation_request::Kind::CounterDistribution(request) => {
            decode_counter_distribution(request)?
        }
        private::evaluation_request::Kind::StackCopy(request) => {
            EvaluationRequest::StackCopy(stack_copy::decode(request)?)
        }
        private::evaluation_request::Kind::Retarget(request) => {
            EvaluationRequest::Retarget(Box::new(retarget::decode(request)?))
        }
        private::evaluation_request::Kind::Vote(request) => {
            EvaluationRequest::Vote(Box::new(crate::wire::voting::decode(request)?))
        }
        private::evaluation_request::Kind::Clash(request) => {
            EvaluationRequest::Clash(clash::decode(request)?)
        }
        private::evaluation_request::Kind::Discover(request) => {
            if request.limit < 0 {
                return Err(super::invalid());
            }
            EvaluationRequest::Discover(crate::state::DiscoverInstruction {
                player: decode_player(required(request.player, "evaluation.discover.player")?),
                limit: request.limit,
            })
        }
        private::evaluation_request::Kind::OutsideCard(request) => {
            EvaluationRequest::OutsideCard(crate::state::OutsideCardInstruction {
                player: decode_player(required(request.player, "evaluation.outside_card.player")?),
                candidates: request
                    .candidates
                    .into_iter()
                    .map(|candidate| {
                        decode_component_id(Some(candidate), "evaluation.outside_card.candidate")
                    })
                    .collect::<Result<_, _>>()?,
                reveal: request.reveal,
                top_of_library: request.top_of_library,
            })
        }
        private::evaluation_request::Kind::CounterPayment(request) => {
            if request.amount < 0 {
                return Err(WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "evaluation.counter_payment.amount",
                ));
            }
            EvaluationRequest::CounterPayment(crate::state::CounterPaymentInstruction {
                target: decode_object_id(required(
                    request.target,
                    "evaluation.counter_payment.target",
                )?)?,
                player: decode_player(required(
                    request.player,
                    "evaluation.counter_payment.player",
                )?),
                amount: request.amount.into(),
            })
        }
        private::evaluation_request::Kind::AdjustExistingCounters(request) => {
            let maximum = u16::try_from(request.maximum).map_err(|_| super::invalid())?;
            if maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
                || request.add.len() >= usize::from(maximum)
                || request.current_kind.is_none() && !request.add.is_empty()
            {
                return Err(super::invalid());
            }
            EvaluationRequest::AdjustExistingCounters(crate::state::CounterAdjustmentInstruction {
                target: decode_object_id(required(
                    request.target,
                    "evaluation.counter_adjustment.target",
                )?)?,
                player: decode_player(required(
                    request.player,
                    "evaluation.counter_adjustment.player",
                )?),
                maximum,
                current_kind: request
                    .current_kind
                    .map(|kind| crate::state::CounterKindId(kind.value)),
                add: request.add,
            })
        }
        private::evaluation_request::Kind::CounterChoice(request) => {
            EvaluationRequest::CounterChoice(counter_choice::decode(request)?)
        }
        private::evaluation_request::Kind::ManaPayment(request) => {
            EvaluationRequest::ManaPayment(mana_payment::decode(request)?)
        }
        private::evaluation_request::Kind::EntryDevour(request) => {
            EvaluationRequest::EntryDevour(super::entry_devour::decode(request)?)
        }
        private::evaluation_request::Kind::EntryInteger(request) => {
            EvaluationRequest::EntryInteger(super::entry_integer::decode(request)?)
        }
        private::evaluation_request::Kind::RegionCardMove(request) => {
            EvaluationRequest::RegionCardMove(decode_region_card_move(request)?)
        }
        private::evaluation_request::Kind::BasicLandSearch(request) => {
            EvaluationRequest::BasicLandSearch(crate::state::BasicLandSearchInstruction {
                player: decode_player(required(
                    request.player,
                    "evaluation.basic_land_search.player",
                )?),
                tapped: request.tapped,
            })
        }
        private::evaluation_request::Kind::Blight(request) => {
            EvaluationRequest::PerformBlight(blight::decode(request)?)
        }
        private::evaluation_request::Kind::DrawCast(request) => {
            EvaluationRequest::DrawCast(decode_draw_cast(request)?)
        }
        private::evaluation_request::Kind::ResourcePayment(request) => {
            EvaluationRequest::ResourcePayment(decode_resource_payment(request)?)
        }
        private::evaluation_request::Kind::Venture(request) => {
            EvaluationRequest::Venture(crate::state::VentureInstruction {
                entrance: match request.entrance {
                    0 => crate::state::dungeon::DungeonEntrance::Ordinary,
                    1 => crate::state::dungeon::DungeonEntrance::Undercity,
                    _ => return Err(super::invalid()),
                },
                player: decode_player(required(request.player, "evaluation.venture.player")?),
            })
        }
        private::evaluation_request::Kind::Populate(request) => {
            if request.remaining <= 0 {
                return Err(super::invalid());
            }
            EvaluationRequest::Populate(crate::state::PopulateInstruction {
                controller: decode_player(required(
                    request.controller,
                    "evaluation.populate.controller",
                )?),
                remaining: request.remaining,
            })
        }
        private::evaluation_request::Kind::Proliferate(request) => {
            let instruction = crate::state::ProliferateInstruction {
                completed: request.completed,
                controller: decode_player(required(
                    request.controller,
                    "evaluation.proliferate.controller",
                )?),
                remaining: request.remaining,
            };
            if instruction.total().is_none() {
                return Err(super::invalid());
            }
            EvaluationRequest::Proliferate(instruction)
        }
        private::evaluation_request::Kind::CalledCoinSeries(request) => {
            if request.last_win.is_some() != (request.wins != 0) || request.last_win == Some(0) {
                return Err(super::invalid());
            }
            EvaluationRequest::CalledCoinSeries(crate::state::CalledCoinSeriesInstruction {
                player: decode_player(required(request.player, "called_coin_series.player")?),
                wins: request.wins,
                last_win: request.last_win.map(vizier_core::EventSeq),
            })
        }
        private::evaluation_request::Kind::LibraryMillWalk(request) => {
            let request = crate::state::LibraryMillWalk {
                player: decode_player(required(request.player, "library_mill_walk.player")?),
                maximum_arrivals: request.maximum_arrivals,
                visits: request.visits,
                arrivals: request.arrivals,
                creature: request.creature.map(decode_object_id).transpose()?,
            };
            if !request.valid_progress() {
                return Err(super::invalid());
            }
            EvaluationRequest::LibraryMillWalk(request)
        }
        private::evaluation_request::Kind::ObjectCoinFlips(request) => {
            let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
            if request.objects.len() > bound || request.tails.len() > bound {
                return Err(super::invalid());
            }
            let request = crate::state::ObjectCoinFlipInstruction {
                player: decode_player(required(request.player, "object_coin_flips.player")?),
                objects: request
                    .objects
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
                regeneration_allowed: request.regeneration_allowed,
                next: super::index16(request.next)?,
                tails: request
                    .tails
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
            };
            if !request.valid_progress() {
                return Err(super::invalid());
            }
            EvaluationRequest::ObjectCoinFlips(request)
        }
        private::evaluation_request::Kind::RandomHandLife(request) => {
            EvaluationRequest::RandomHandLife(crate::state::RandomHandLifeInstruction {
                player: decode_player(required(
                    request.player,
                    "evaluation.random_hand_life.player",
                )?),
            })
        }
        private::evaluation_request::Kind::LibraryTopChoice(request) => {
            if request.count <= 0 {
                return Err(super::invalid());
            }
            EvaluationRequest::LibraryTopChoice(crate::state::LibraryTopChoiceInstruction {
                player: decode_player(required(
                    request.player,
                    "evaluation.library_top_choice.player",
                )?),
                count: request.count,
            })
        }
        private::evaluation_request::Kind::ValueChoice(request) => {
            EvaluationRequest::ValueChoice(crate::state::ValueChoiceInstruction {
                player: decode_player(required(request.player, "choice.player")?),
                domain: super::super::decision_value::domain(request.domain)?,
                result: super::index16(request.result)?,
                counter_source: decode_counter_source(
                    request.counter_source,
                    request.counter_player,
                )?,
            })
        }
        private::evaluation_request::Kind::Damage(request) => {
            EvaluationRequest::Damage(damage::decode(request)?)
        }
        private::evaluation_request::Kind::SourceChoice(request) => {
            EvaluationRequest::SourceChoice(super::source_choice::decode(request)?)
        }
        private::evaluation_request::Kind::MiracleReveal(value) => {
            EvaluationRequest::MiracleReveal {
                card: decode_object_id(required(value.card, "miracle.card")?)?,
                remainder: value.remainder.map(super::draw::decode).transpose()?,
            }
        }
        private::evaluation_request::Kind::Draw(draw) => {
            EvaluationRequest::Draw(super::draw::decode(draw)?)
        }
        private::evaluation_request::Kind::Discard(discard) => {
            if discard.count <= 0 {
                return Err(super::invalid());
            }
            let player = decode_player(required(discard.player, "evaluation.discard.player")?);
            let chooser = decode_player(required(discard.chooser, "evaluation.discard.chooser")?);
            let revealed_spell_types = match discard.revealed_spell_types {
                None => None,
                Some(1) => Some(vizier_rules::RevealedHandSpellTypes::Instant),
                Some(2) => Some(vizier_rules::RevealedHandSpellTypes::Sorcery),
                Some(3) => Some(vizier_rules::RevealedHandSpellTypes::InstantOrSorcery),
                Some(_) => return Err(super::invalid()),
            };
            if revealed_spell_types.is_some()
                && (discard.count != 1 || discard.only_if_drawn || player == chooser)
            {
                return Err(super::invalid());
            }
            EvaluationRequest::Discard(DiscardInstruction {
                player,
                chooser,
                count: discard.count,
                only_if_drawn: discard.only_if_drawn,
                revealed_spell_types,
            })
        }
        private::evaluation_request::Kind::ConniveDiscard(request) => {
            if request.count <= 0 {
                return Err(super::invalid());
            }
            EvaluationRequest::ConniveDiscard(ConniveDiscardInstruction {
                player: decode_player(required(
                    request.player,
                    "evaluation.connive_discard.player",
                )?),
                creature: decode_object_id(required(
                    request.creature,
                    "evaluation.connive_discard.creature",
                )?)?,
                count: request.count,
            })
        }
        private::evaluation_request::Kind::ConniveCounter(request) => {
            if request.count < 0 {
                return Err(super::invalid());
            }
            EvaluationRequest::ConniveCounter(ConniveCounterInstruction {
                creature: decode_object_id(required(
                    request.creature,
                    "evaluation.connive_counter.creature",
                )?)?,
                count: request.count,
            })
        }
        private::evaluation_request::Kind::PhaseOutSubset(request) => {
            EvaluationRequest::PhaseOutSubset(PhaseOutSubsetInstruction {
                player: decode_player(required(
                    request.player,
                    "evaluation.phase_out_subset.player",
                )?),
                candidates: request
                    .candidates
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
            })
        }
        private::evaluation_request::Kind::CoordinatedLandSelection(request) => {
            if is_scry(&request) {
                EvaluationRequest::Scry(decode_scry(request)?)
            } else {
                EvaluationRequest::CoordinatedLandSelection(decode_coordinated_land_selection(
                    request,
                )?)
            }
        }
    })
}

fn decode_counter_distribution(
    request: private::EvaluationCounterDistribution,
) -> Result<EvaluationRequest, WireError> {
    if request.total < 0
        || request.candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(super::invalid());
    }
    let candidates = request
        .candidates
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    if candidates
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != candidates.len()
    {
        return Err(super::invalid());
    }
    Ok(EvaluationRequest::CounterDistribution(
        CounterDistributionInstruction {
            chooser: decode_player(required(
                request.chooser,
                "evaluation.distribution.chooser",
            )?),
            counter: decode_counter_kind_id(request.counter, "evaluation.distribution.counter")?,
            total: request.total,
            candidates,
        },
    ))
}

fn decode_bounded_player_draws(
    request: private::EvaluationBoundedPlayerDraws,
) -> Result<EvaluationRequest, WireError> {
    let terms = vizier_content_magic::bounded_player_draws::Terms {
        maximum: crate::wire::bounded_draws::count(request.maximum)?,
        other_players_only: request.other_players_only,
        life_per_undrawn_card: crate::wire::bounded_draws::count(request.life_per_undrawn_card)?,
    };
    if !terms.valid() {
        return Err(crate::wire::bounded_draws::invalid());
    }
    Ok(EvaluationRequest::BoundedPlayerDraws(
        crate::state::BoundedDrawBatch {
            controller: decode_player(required(
                request.controller,
                "evaluation.bounded_draw.controller",
            )?),
            terms,
            progress: crate::wire::bounded_draws::decode(required(
                request.progress,
                "evaluation.bounded_draw.progress",
            )?)?,
        },
    ))
}

fn decode_attacking_copies(
    request: private::EvaluationAttackingCopies,
) -> Result<crate::state::AttackingCopyInstruction, WireError> {
    Ok(crate::state::AttackingCopyInstruction {
        source: super::super::decode_reference(required(
            request.source,
            "evaluation.attacking_copies.source",
        )?)?,
        definition: vizier_content_magic::TokenDefId::from_index(request.definition),
        ability: vizier_content_magic::AbilityDefId::from_index(request.ability),
        controller: decode_player(required(
            request.controller,
            "evaluation.attacking_copies.controller",
        )?),
        defending_player: decode_player(required(
            request.defending_player,
            "evaluation.attacking_copies.defending_player",
        )?),
    })
}

// The private v2 envelope already carries a player, a bounded count, and an
// ordered object list. An impossible coordinated-land phase reserves that
// envelope for scry checkpoints without changing the granted wire schema.
const SCRY_BOTTOM_PHASE: u32 = u32::MAX;
const SCRY_TOP_PHASE: u32 = u32::MAX - 1;

fn encode_scry(
    request: &crate::state::ScryInstruction,
) -> private::EvaluationCoordinatedLandSelection {
    private::EvaluationCoordinatedLandSelection {
        controller: Some(encode_player(request.player)),
        players: Vec::new(),
        phase: Some(
            private::evaluation_coordinated_land_selection::Phase::ChoosePlains(
                private::EvaluationCoordinatedLandSelectionPlainsChoice {
                    player: if request.bottom.is_some() {
                        SCRY_TOP_PHASE
                    } else {
                        SCRY_BOTTOM_PHASE
                    },
                    creature: u32::try_from(request.count).unwrap_or(0),
                },
            ),
        ),
        tapped: Vec::new(),
        chosen_plains: request
            .bottom
            .as_deref()
            .unwrap_or_default()
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
    }
}

fn is_scry(request: &private::EvaluationCoordinatedLandSelection) -> bool {
    request.players.is_empty()
        && request.tapped.is_empty()
        && matches!(request.phase, Some(private::evaluation_coordinated_land_selection::Phase::ChoosePlains(ref phase))
            if phase.player == SCRY_BOTTOM_PHASE || phase.player == SCRY_TOP_PHASE)
}

fn decode_scry(
    request: private::EvaluationCoordinatedLandSelection,
) -> Result<crate::state::ScryInstruction, WireError> {
    let Some(private::evaluation_coordinated_land_selection::Phase::ChoosePlains(phase)) =
        request.phase
    else {
        return Err(super::invalid());
    };
    if phase.creature == 0
        || phase.creature > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || (phase.player == SCRY_BOTTOM_PHASE && !request.chosen_plains.is_empty())
    {
        return Err(super::invalid());
    }
    Ok(crate::state::ScryInstruction {
        player: decode_player(required(request.controller, "evaluation.scry.player")?),
        count: i64::from(phase.creature),
        bottom: (phase.player == SCRY_TOP_PHASE)
            .then(|| {
                request
                    .chosen_plains
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?,
    })
}

fn encode_coordinated_land_selection(
    request: &CoordinatedLandSelectionInstruction,
) -> private::EvaluationCoordinatedLandSelection {
    private::EvaluationCoordinatedLandSelection {
        controller: Some(encode_player(request.controller)),
        players: request.players.iter().copied().map(encode_player).collect(),
        phase: Some(match request.phase {
            CoordinatedLandSelectionPhase::Tap { player } => {
                private::evaluation_coordinated_land_selection::Phase::TapPlayer(player)
            }
            CoordinatedLandSelectionPhase::ChoosePlains { player, creature } => {
                private::evaluation_coordinated_land_selection::Phase::ChoosePlains(
                    private::EvaluationCoordinatedLandSelectionPlainsChoice { player, creature },
                )
            }
        }),
        tapped: request
            .tapped
            .iter()
            .map(
                |tapped| private::EvaluationCoordinatedLandSelectionTappedCreature {
                    player: Some(encode_player(tapped.player)),
                    creature: Some(encode_object_id(tapped.creature)),
                },
            )
            .collect(),
        chosen_plains: request
            .chosen_plains
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
    }
}

fn decode_coordinated_land_selection(
    request: private::EvaluationCoordinatedLandSelection,
) -> Result<CoordinatedLandSelectionInstruction, WireError> {
    super::bounded_items(request.players.len())?;
    super::bounded_items(request.tapped.len())?;
    super::bounded_items(request.chosen_plains.len())?;
    let phase = match required(request.phase, "evaluation.coordinated_land_selection.phase")? {
        private::evaluation_coordinated_land_selection::Phase::TapPlayer(player) => {
            CoordinatedLandSelectionPhase::Tap { player }
        }
        private::evaluation_coordinated_land_selection::Phase::ChoosePlains(value) => {
            CoordinatedLandSelectionPhase::ChoosePlains {
                player: value.player,
                creature: value.creature,
            }
        }
    };
    Ok(CoordinatedLandSelectionInstruction {
        controller: decode_player(required(
            request.controller,
            "evaluation.coordinated_land_selection.controller",
        )?),
        players: request.players.into_iter().map(decode_player).collect(),
        phase,
        tapped: request
            .tapped
            .into_iter()
            .map(|tapped| {
                Ok(CoordinatedLandSelectionTappedCreature {
                    player: decode_player(required(
                        tapped.player,
                        "evaluation.coordinated_land_selection.tapped.player",
                    )?),
                    creature: decode_object_id(required(
                        tapped.creature,
                        "evaluation.coordinated_land_selection.tapped.creature",
                    )?)?,
                })
            })
            .collect::<Result<_, WireError>>()?,
        chosen_plains: request
            .chosen_plains
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revealed_spell_discard_wire_preserves_legacy_absence_and_rejects_invalid_tags() {
        use prost::Message;
        use vizier_rules::RevealedHandSpellTypes;

        let legacy = EvaluationRequest::Discard(DiscardInstruction {
            player: vizier_core::PlayerId(2),
            chooser: vizier_core::PlayerId(1),
            count: 3,
            only_if_drawn: false,
            revealed_spell_types: None,
        });
        let encoded = encode(&legacy);
        let Some(private::evaluation_request::Kind::Discard(payload)) = encoded.kind else {
            panic!("discard payload");
        };
        let old_bytes = [0x0a, 2, 8, 2, 0x10, 6, 0x1a, 2, 8, 1];
        assert_eq!(payload.encode_to_vec(), old_bytes);
        let old = private::EvaluationDiscard::decode(old_bytes.as_slice()).unwrap();
        assert!(old.revealed_spell_types.is_none());
        assert_eq!(
            decode(private::EvaluationRequest {
                kind: Some(private::evaluation_request::Kind::Discard(old)),
            })
            .unwrap(),
            legacy
        );

        for (filter, tag) in [
            (RevealedHandSpellTypes::Instant, 1),
            (RevealedHandSpellTypes::Sorcery, 2),
            (RevealedHandSpellTypes::InstantOrSorcery, 3),
        ] {
            let request = EvaluationRequest::Discard(DiscardInstruction {
                player: vizier_core::PlayerId(2),
                chooser: vizier_core::PlayerId(1),
                count: 1,
                only_if_drawn: false,
                revealed_spell_types: Some(filter),
            });
            let encoded = encode(&request);
            let Some(private::evaluation_request::Kind::Discard(payload)) = &encoded.kind else {
                panic!("discard payload");
            };
            assert_eq!(payload.revealed_spell_types, Some(tag));
            assert_eq!(decode(encoded).unwrap(), request);
        }
        for tag in [0, 4, u32::MAX] {
            let mut payload = payload;
            payload.count = 1;
            payload.revealed_spell_types = Some(tag);
            assert!(
                decode(private::EvaluationRequest {
                    kind: Some(private::evaluation_request::Kind::Discard(payload)),
                })
                .is_err()
            );
        }
        for invalid in 0..3 {
            let mut payload = payload;
            payload.count = if invalid == 0 { 2 } else { 1 };
            payload.only_if_drawn = invalid == 1;
            if invalid == 2 {
                payload.chooser = payload.player;
            }
            payload.revealed_spell_types = Some(3);
            assert!(
                decode(private::EvaluationRequest {
                    kind: Some(private::evaluation_request::Kind::Discard(payload)),
                })
                .is_err()
            );
        }
    }

    #[test]
    fn random_hand_life_request_has_an_independent_tag_and_required_recipient() {
        use prost::Message;
        let request = EvaluationRequest::RandomHandLife(crate::state::RandomHandLifeInstruction {
            player: vizier_core::PlayerId(2),
        });
        let encoded = encode(&request);
        assert_eq!(encoded.encode_to_vec(), [0x42, 4, 0x0a, 2, 8, 2]);
        assert_eq!(decode(encoded).unwrap(), request);
        let mut actual = vizier_core::CanonicalHasher::new(b"evaluated-request-contract");
        actual.value(&request);
        let mut expected = vizier_core::CanonicalHasher::new(b"evaluated-request-contract");
        expected.tag(8);
        expected.u32(2);
        assert_eq!(actual.finish(), expected.finish());
        assert!(
            decode(private::EvaluationRequest {
                kind: Some(private::evaluation_request::Kind::RandomHandLife(
                    private::EvaluationRandomHandLife { player: None },
                )),
            })
            .is_err()
        );
    }

    #[test]
    fn evaluated_requests_require_typed_kinds_recipients_and_positive_counts() {
        super::populate_tests::populate_request_round_trips_and_rejects_invalid_count_or_controller(
        );
        let library =
            EvaluationRequest::LibraryTopChoice(crate::state::LibraryTopChoiceInstruction {
                player: vizier_core::PlayerId(2),
                count: 2,
            });
        assert_eq!(decode(encode(&library)).unwrap(), library);
        for field in 0..3 {
            let mut encoded = encode(&library);
            let Some(private::evaluation_request::Kind::LibraryTopChoice(value)) =
                &mut encoded.kind
            else {
                unreachable!();
            };
            match field {
                0 => value.player = None,
                1 => value.count = 0,
                _ => value.count = -1,
            }
            assert!(decode(encoded).is_err());
        }
        let discard = EvaluationRequest::Discard(DiscardInstruction {
            player: vizier_core::PlayerId(2),
            chooser: vizier_core::PlayerId(1),
            count: 3,
            only_if_drawn: false,
            revealed_spell_types: None,
        });
        assert_eq!(decode(encode(&discard)).unwrap(), discard);
        for field in 0..4 {
            let mut encoded = encode(&discard);
            if field == 0 {
                encoded.kind = None;
            } else if let Some(private::evaluation_request::Kind::Discard(value)) =
                &mut encoded.kind
            {
                match field {
                    1 => value.player = None,
                    2 => value.count = 0,
                    3 => value.count = -1,
                    _ => unreachable!(),
                }
            }
            assert!(decode(encoded).is_err(), "malformed request {field}");
        }
        let draw = EvaluationRequest::Draw(crate::state::DrawInstruction {
            player: vizier_core::PlayerId(1),
            count: 2,
            observation: None,
        });
        assert_eq!(decode(encode(&draw)).unwrap(), draw);
        let coordinated_land_selection =
            EvaluationRequest::CoordinatedLandSelection(CoordinatedLandSelectionInstruction {
                controller: vizier_core::PlayerId(1),
                players: vec![vizier_core::PlayerId(1), vizier_core::PlayerId(2)],
                phase: CoordinatedLandSelectionPhase::ChoosePlains {
                    player: 1,
                    creature: 2,
                },
                tapped: vec![
                    CoordinatedLandSelectionTappedCreature {
                        player: vizier_core::PlayerId(1),
                        creature: vizier_core::ObjectId::from_parts(101, 1),
                    },
                    CoordinatedLandSelectionTappedCreature {
                        player: vizier_core::PlayerId(2),
                        creature: vizier_core::ObjectId::from_parts(102, 1),
                    },
                ],
                chosen_plains: vec![vizier_core::ObjectId::from_parts(103, 1)],
            });
        assert_eq!(
            decode(encode(&coordinated_land_selection)).unwrap(),
            coordinated_land_selection
        );
    }
}

#[cfg(test)]
#[path = "evaluation_populate_tests.rs"]
mod populate_tests;

#[cfg(test)]
pub(super) fn assert_blight_codec() {
    blight::tests::blight_request_round_trips_and_refuses_invalid_counts();
}

fn decode_draw_cast(
    request: private::EvaluationDrawCast,
) -> Result<crate::state::DrawCastInstruction, WireError> {
    let count = u16::try_from(request.count).map_err(|_| super::invalid())?;
    let drawn = request
        .drawn
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    let selected = request.selected.map(decode_object_id).transpose()?;
    let exile_play = match request.exile_play_stage {
        0 => None,
        1 if drawn.is_empty() => Some(crate::state::ExilePlayStage::ExileTop),
        2 => Some(crate::state::ExilePlayStage::PlayArrivals),
        _ => return Err(super::invalid()),
    };
    if count == 0
        || count > vizier_rules::MAXIMUM_OFFERED_PLAYS
        || drawn.len()
            > usize::from(if request.offer.is_some() {
                vizier_rules::MAXIMUM_OFFERED_PLAYS
            } else {
                count
            })
        || drawn
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != drawn.len()
        || selected.is_some_and(|id| !drawn.contains(&id))
        || (exile_play.is_some()
            && (request.copy_target.is_some() || request.convert_source.is_some()))
        || (request.offer.is_some()
            && (exile_play.is_some()
                || request.copy_target.is_some()
                || request.convert_source.is_some()))
    {
        return Err(super::invalid());
    }
    let offer = request
        .offer
        .map(|offer| {
            Ok::<_, WireError>(crate::state::OfferCast {
                terms: vizier_rules::OfferTerms::from_code(i64::from(offer.terms))
                    .ok_or_else(super::invalid)?,
                face: vizier_rules::OfferFace::from_code(offer.card_types)
                    .ok_or_else(super::invalid)?,
                subtype: offer.subtype,
                shares_card_type: offer.shares_card_type.map(decode_reference).transpose()?,
                maximum_mana_value: offer.maximum_mana_value,
            })
        })
        .transpose()?;
    Ok(crate::state::DrawCastInstruction {
        exile_play,
        offer,
        copy: match (request.copy_target, request.convert_source) {
            (None, None) => None,
            (Some(target), Some(source)) => Some(crate::state::CopyCastInstruction {
                target: decode_target(target)?,
                convert_source: decode_reference(source)?,
            }),
            _ => return Err(super::invalid()),
        },
        player: decode_player(required(request.player, "draw_cast.player")?),
        count,
        drawn,
        selected,
    })
}

fn decode_region_card_move(
    request: private::EvaluationRegionCardMove,
) -> Result<crate::state::RegionCardMoveInstruction, WireError> {
    let card_types = u8::try_from(request.card_types).map_err(|_| super::invalid())?;
    if card_types == 0 || card_types & !0x1f != 0 {
        return Err(super::invalid());
    }
    Ok(crate::state::RegionCardMoveInstruction {
        entering_aura: request.entering_aura.map(decode_object_id).transpose()?,
        revealed_top: match (request.revealed_top, request.entry_counters) {
            (None, None) => None,
            (Some(look), Some(counters)) => Some((
                u16::try_from(look).map_err(|_| super::invalid())?,
                u16::try_from(counters).map_err(|_| super::invalid())?,
            )),
            _ => return Err(super::invalid()),
        },
        player: decode_player(required(request.player, "evaluation.region_move.player")?),
        source: super::super::decode_location(required(
            request.source,
            "evaluation.region_move.source",
        )?)?,
        destination: super::super::decode_location(required(
            request.destination,
            "evaluation.region_move.destination",
        )?)?,
        card_types,
    })
}

fn decode_resource_payment(
    request: private::EvaluationResourcePayment,
) -> Result<crate::state::ResourcePaymentInstruction, WireError> {
    let resource = u8::try_from(request.resource)
        .ok()
        .and_then(vizier_rules::ResourcePaymentKind::from_tag)
        .ok_or_else(super::invalid)?;
    if !resource.allows_terms(request.life_loss, request.optional) {
        return Err(super::invalid());
    }
    Ok(crate::state::ResourcePaymentInstruction {
        player: decode_player(required(
            request.player,
            "evaluation.resource_payment.player",
        )?),
        resource,
        life_loss: request.life_loss,
        optional: request.optional,
    })
}

fn encode_region_card_move(
    request: &crate::state::RegionCardMoveInstruction,
) -> private::EvaluationRegionCardMove {
    private::EvaluationRegionCardMove {
        entering_aura: request.entering_aura.map(encode_object_id),
        revealed_top: request.revealed_top.map(|v| u32::from(v.0)),
        entry_counters: request.revealed_top.map(|v| u32::from(v.1)),
        player: Some(encode_player(request.player)),
        source: Some(super::super::encode_location(request.source)),
        destination: Some(super::super::encode_location(request.destination)),
        card_types: u32::from(request.card_types),
    }
}

fn encode_attacking_copies(
    request: &crate::state::AttackingCopyInstruction,
) -> private::EvaluationAttackingCopies {
    private::EvaluationAttackingCopies {
        source: Some(encode_reference(&request.source)),
        definition: request.definition.index(),
        ability: request.ability.index(),
        controller: Some(encode_player(request.controller)),
        defending_player: Some(encode_player(request.defending_player)),
    }
}
