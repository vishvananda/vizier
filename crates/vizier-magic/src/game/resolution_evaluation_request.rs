//! Expand evaluated compound actions into ordered, owned semantic requests.

use std::collections::VecDeque;

use vizier_core::ObjectId;

use super::{Step, discard, draw};
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, ConniveDiscardInstruction, DiscardInstruction, DrawInstruction, EvaluationRequest,
    ProgramEvaluation, TargetRef,
};

#[path = "resolution_evaluation_damage_scry.rs"]
pub(in crate::game::resolution_evaluation) mod damage_scry;

pub(super) fn evaluated_requests(
    effects: &[ProgramEffect],
    controller: vizier_core::PlayerId,
) -> Option<VecDeque<EvaluationRequest>> {
    if let Some(requests) = super::stack_copy::evaluated_request(effects, controller) {
        return Some(requests);
    }
    if let Some(requests) = super::retarget::evaluated_request(effects, controller) {
        return Some(requests);
    }
    if let Some(requests) = super::draw_cast::evaluated_requests(effects) {
        return Some(requests);
    }
    if let [ProgramEffect::ResourcePayment(request)] = effects {
        return Some([EvaluationRequest::ResourcePayment(*request)].into());
    }
    if let Some(request) = super::venture::evaluated_request(effects) {
        return Some([request].into());
    }
    if let [
        ProgramEffect::AttackingCopies {
            source,
            definition,
            ability,
            defending_player,
        },
    ] = effects
    {
        return Some(
            [EvaluationRequest::AttackingCopies(
                crate::state::AttackingCopyInstruction {
                    source: source.clone(),
                    definition: *definition,
                    ability: *ability,
                    defending_player: *defending_player,
                    controller,
                },
            )]
            .into(),
        );
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::ChooseOutsideCard(request))] = effects {
        return Some([EvaluationRequest::OutsideCard(request.clone())].into());
    }
    if let Some(request) = super::object_selection::evaluated_request(effects) {
        return Some([request].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::Bidding(request))] = effects {
        return Some([EvaluationRequest::Bidding(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::BoundedPlayerDraws(request))] = effects {
        return Some([EvaluationRequest::BoundedPlayerDraws(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::PublicLibraryPiles(request))] = effects {
        return Some([EvaluationRequest::PublicLibraryPiles(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::AdjustExistingCounters(request))] = effects
    {
        return Some([EvaluationRequest::AdjustExistingCounters(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(request))] = effects {
        return Some([EvaluationRequest::CounterChoice(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::CounterDistribution(request))] = effects {
        return Some([EvaluationRequest::CounterDistribution(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::SimultaneousSacrifice(request))] = effects {
        return Some([EvaluationRequest::SimultaneousSacrifice(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::PlayersObjectSelection(request))] = effects
    {
        return Some([EvaluationRequest::PlayersObjectSelection(request.clone())].into());
    }
    if let Some(request) = super::voting::evaluated_request(effects) {
        return Some([request].into());
    }
    if let Some(request) = super::clash::evaluated_request(effects) {
        return Some([request].into());
    }
    if let [ProgramEffect::ResolveDiscover { player, limit }] = effects {
        return Some(
            [EvaluationRequest::Discover(
                crate::state::DiscoverInstruction {
                    player: *player,
                    limit: *limit,
                },
            )]
            .into(),
        );
    }
    if let [
        ProgramEffect::ManaPayment(request)
        | ProgramEffect::CoreAction(CoreActionEffect::DiscardUnlessWaterbend(request)),
    ] = effects
    {
        return Some([EvaluationRequest::ManaPayment(request.clone())].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::RegionCardSelection(request))] = effects {
        return Some([EvaluationRequest::RegionCardMove(*request)].into());
    }
    if let Some(request) = super::basic_land_search::evaluated_request(effects)
        .or_else(|| super::blight::evaluated_request(effects))
    {
        return Some([request].into());
    }
    if let Some(requests) = damage_scry::evaluated_requests(effects) {
        return Some(requests);
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::CloakDisguiseSubset { player })] = effects {
        return Some([EvaluationRequest::CloakSubset(*player)].into());
    }
    if let Some(request) = super::populate::evaluated_request(effects) {
        return Some([request].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::Proliferate { controller, times })] =
        effects
    {
        return Some(
            [EvaluationRequest::Proliferate(
                crate::state::ProliferateInstruction {
                    controller: *controller,
                    remaining: *times,
                    completed: 0,
                },
            )]
            .into(),
        );
    }
    if let [
        ProgramEffect::ValueChoice {
            player,
            domain,
            result,
            counter_source,
        },
    ] = effects
    {
        return Some(
            [EvaluationRequest::ValueChoice(
                crate::state::ValueChoiceInstruction {
                    player: *player,
                    domain: *domain,
                    result: *result,
                    counter_source: *counter_source,
                },
            )]
            .into(),
        );
    }
    if let Some(request) = super::damage::evaluated_request(effects) {
        return Some([EvaluationRequest::Damage(request)].into());
    }
    if let Some(request) = super::source_choice::evaluated_request(effects) {
        return Some([EvaluationRequest::SourceChoice(request)].into());
    }
    if let Some(draw) = draw::evaluated_request(effects) {
        return Some([EvaluationRequest::Draw(draw)].into());
    }
    if let [ProgramEffect::CoreAction(CoreActionEffect::SubsetPhaseOut { targets })] = effects {
        return Some(
            [EvaluationRequest::PhaseOutSubset(
                crate::state::PhaseOutSubsetInstruction {
                    player: controller,
                    candidates: targets
                        .iter()
                        .filter_map(|target| match target {
                            TargetRef::Object(object) => Some(*object),
                            _ => None,
                        })
                        .collect(),
                },
            )]
            .into(),
        );
    }
    if let [
        ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
            player,
            region: _,
            count,
            destination: Some(_),
        }),
    ] = effects
    {
        return Some(
            [EvaluationRequest::Scry(crate::state::ScryInstruction {
                player: *player,
                count: i64::from(*count),
                bottom: None,
            })]
            .into(),
        );
    }
    if let [
        ProgramEffect::CoreAction(CoreActionEffect::CoordinatedLandSelection {
            players,
            controller,
        }),
    ] = effects
    {
        return Some(
            [EvaluationRequest::CoordinatedLandSelection(
                crate::state::CoordinatedLandSelectionInstruction {
                    controller: *controller,
                    players: players.clone(),
                    phase: crate::state::CoordinatedLandSelectionPhase::Tap { player: 0 },
                    tapped: Vec::new(),
                    chosen_plains: Vec::new(),
                },
            )]
            .into(),
        );
    }
    compound_requests(effects)
}

fn compound_requests(effects: &[ProgramEffect]) -> Option<VecDeque<EvaluationRequest>> {
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::Connive {
                creature: TargetRef::Object(creature),
                player,
                count,
            }),
        ] if *count > 0 => Some(VecDeque::from([
            EvaluationRequest::Draw(DrawInstruction {
                player: *player,
                count: *count,
                observation: None,
            }),
            EvaluationRequest::ConniveDiscard(ConniveDiscardInstruction {
                player: *player,
                creature: *creature,
                count: *count,
            }),
        ])),
        [
            ProgramEffect::CoreAction(CoreActionEffect::LibraryTopChoiceAfterDraw {
                player,
                draw_count,
                put_count,
            }),
        ] => {
            let mut requests = VecDeque::from([EvaluationRequest::Draw(DrawInstruction {
                player: *player,
                count: *draw_count,
                observation: None,
            })]);
            if *put_count != 0 {
                requests.push_back(EvaluationRequest::LibraryTopChoice(
                    crate::state::LibraryTopChoiceInstruction {
                        player: *player,
                        count: *put_count,
                    },
                ));
            }
            Some(requests)
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::TargetHandDiscardByChooser {
                player,
                chooser,
                count,
                reveal: false,
                filter: super::super::evaluator::HandDiscardFilter::ExcludedTypes(0),
                optional: false,
                ..
            }),
        ] => Some(
            [EvaluationRequest::Discard(DiscardInstruction {
                player: *player,
                chooser: *chooser,
                count: *count,
                only_if_drawn: false,
                revealed_spell_types: None,
            })]
            .into(),
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::TargetHandDiscardByChooser {
                player,
                chooser,
                count: 1,
                look: false,
                reveal: true,
                filter: super::super::evaluator::HandDiscardFilter::SpellTypes(filter),
                optional: false,
                ..
            }),
        ] if player != chooser => Some(
            [EvaluationRequest::Discard(DiscardInstruction {
                player: *player,
                chooser: *chooser,
                count: 1,
                only_if_drawn: false,
                revealed_spell_types: Some(*filter),
            })]
            .into(),
        ),
        [ProgramEffect::CoreAction(CoreActionEffect::DiscardChosen { player, chooser })] => Some(
            [EvaluationRequest::Discard(DiscardInstruction {
                player: *player,
                chooser: *chooser,
                count: 1,
                only_if_drawn: false,
                revealed_spell_types: None,
            })]
            .into(),
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::RevealRandomHandCardForConditionalLife {
                player,
            }),
        ] => Some(
            [EvaluationRequest::RandomHandLife(
                crate::state::RandomHandLifeInstruction { player: *player },
            )]
            .into(),
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::DrawThenDiscardChosen {
                player,
                draw_count,
                discard_count,
                only_if_drawn,
            }),
        ] => {
            let mut requests = VecDeque::new();
            if *draw_count > 0 {
                requests.push_back(EvaluationRequest::Draw(DrawInstruction {
                    player: *player,
                    count: *draw_count,
                    observation: (*only_if_drawn && *discard_count > 0)
                        .then_some(crate::state::DrawObservation::RetainCard),
                }));
            }
            if *discard_count > 0 {
                requests.push_back(EvaluationRequest::Discard(DiscardInstruction {
                    player: *player,
                    chooser: *player,
                    count: *discard_count,
                    only_if_drawn: *only_if_drawn,
                    revealed_spell_types: None,
                }));
            }
            Some(requests)
        }
        _ => None,
    }
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    context: &super::context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    match evaluation
        .requests
        .front()
        .cloned()
        .ok_or(EngineFault::InvalidInFlightCursor)?
    {
        EvaluationRequest::OutsideCard(request) => {
            super::outside_card::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::PerformBlight(request) => {
            super::blight::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::CloakSubset(player) => {
            super::cloak_subset::step(view, object, evaluation, cause, player)
        }
        EvaluationRequest::Populate(request) => {
            super::populate::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::ObjectSelection(request) => {
            super::object_selection::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::Bidding(_) => super::bidding::step(view, object, evaluation, cause),
        EvaluationRequest::BoundedPlayerDraws(_) => {
            super::bounded_draws::step(view, object, evaluation, cause)
        }
        EvaluationRequest::PublicLibraryPiles(_) => {
            super::public_library_piles::step(view, object, evaluation, cause)
        }
        EvaluationRequest::CounterDistribution(request) => {
            super::counter_distribution::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::StackCopy(request) => {
            super::stack_copy::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::Retarget(request) => {
            super::retarget::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::SimultaneousSacrifice(request) => {
            super::simultaneous_sacrifice::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::PlayersObjectSelection(request) => {
            super::players_selection::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::Vote(_) => super::voting::step(view, object, evaluation, cause),
        EvaluationRequest::Clash(_) => super::clash::step(view, object, evaluation, cause),
        EvaluationRequest::DrawCast(request) => {
            super::draw_cast::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::ResourcePayment(request) => {
            super::resource_payment::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::Venture(request) => {
            super::venture::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::Proliferate(request) => {
            super::proliferate::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::Discover(request) => {
            super::discover::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::EntryDevour(request) => {
            super::devour::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::EntryInteger(request) => {
            super::entry_integer::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::RegionCardMove(request) => {
            super::region_card_move::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::BasicLandSearch(request) => {
            super::basic_land_search::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::LibraryTopChoice(request) => {
            super::library_top::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::Scry(request) => {
            if super::explore::is_explore(view, evaluation) {
                super::explore::choice_step(view, object, evaluation, cause, &request)
            } else {
                super::scry::step(view, object, evaluation, cause, &request)
            }
        }
        EvaluationRequest::CounterPayment(request) => {
            super::modal_counter_payment::step(view, object, cause, request)
        }
        EvaluationRequest::ManaPayment(request) => {
            super::mana_payment::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::AdjustExistingCounters(_) => {
            super::counter_adjustment::step(view, object, evaluation, cause)
        }
        EvaluationRequest::CounterChoice(_) => {
            super::counter_choice::step(view, object, evaluation, cause)
        }
        EvaluationRequest::ValueChoice(request) => {
            super::value_choice::step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::AttackingCopies(request) => {
            super::attacking_copy::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::Damage(request) => {
            super::damage::step(view, object, context, evaluation, cause, &request)
        }
        EvaluationRequest::CalledCoinSeries(request) => {
            super::called_coins::step(view, object, cause, request)
        }
        EvaluationRequest::MiracleReveal { .. }
        | EvaluationRequest::ObjectCoinFlips(_)
        | EvaluationRequest::LibraryMillWalk(_) => Err(EngineFault::InvalidInFlightCursor),
        EvaluationRequest::Draw(request) => {
            draw::step(view, object, context, evaluation, cause, request)
        }
        EvaluationRequest::Discard(request) => {
            discard::step(view, object, context, evaluation, cause, request)
        }
        EvaluationRequest::ConniveDiscard(request) => discard::step(
            view,
            object,
            context,
            evaluation,
            cause,
            DiscardInstruction {
                player: request.player,
                chooser: request.player,
                count: request.count,
                only_if_drawn: false,
                revealed_spell_types: None,
            },
        ),
        EvaluationRequest::ConniveCounter(request) => {
            super::connive::counter_step(view, object, evaluation, cause, request)
        }
        EvaluationRequest::PhaseOutSubset(request) => {
            super::phase_out::step(view, object, evaluation, cause, &request)
        }
        EvaluationRequest::RandomHandLife(request) => {
            super::random_hand_life::step(view, object, context, evaluation, cause, request)
        }
        EvaluationRequest::SourceChoice(request) => {
            super::source_choice::step(view, object, context, evaluation, cause, request)
        }
        EvaluationRequest::CoordinatedLandSelection(request) => {
            super::coordinated_land_selection::step(
                view, object, context, evaluation, cause, request,
            )
        }
    }
}

pub(super) fn validate(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    if evaluation.requests.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    for request in &evaluation.requests {
        let (player, count) = match request {
            EvaluationRequest::EntryDevour(request) => {
                super::devour::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::EntryInteger(request) => {
                super::entry_integer::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::PerformBlight(request) => {
                super::blight::validate_instruction(engine, *request)?;
                continue;
            }
            EvaluationRequest::CloakSubset(player) => {
                if engine.player(*player).is_none() {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                continue;
            }
            EvaluationRequest::Populate(request) => {
                super::populate::validate_instruction(engine, *request)?;
                continue;
            }
            EvaluationRequest::ObjectSelection(request) => {
                super::object_selection::validate_instruction(engine, request)?;
                super::object_selection::validate_sight(engine, evaluation, request)?;
                continue;
            }
            EvaluationRequest::Bidding(_) if evaluation.requests.len() == 1 => continue,
            EvaluationRequest::Bidding(_) => return Err(EngineFault::InvalidInFlightCursor),
            EvaluationRequest::BoundedPlayerDraws(_) => continue,
            EvaluationRequest::PublicLibraryPiles(request) => {
                super::public_library_piles::validate_evaluation(engine, evaluation, request)?;
                continue;
            }
            EvaluationRequest::SimultaneousSacrifice(request) => {
                super::simultaneous_sacrifice::validate_instruction(request)?;
                continue;
            }
            EvaluationRequest::PlayersObjectSelection(request) => {
                super::players_selection::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::Vote(request) => {
                super::voting::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::Clash(_) => {
                super::clash::validate_evaluation(engine, evaluation)?;
                continue;
            }
            EvaluationRequest::MiracleReveal { card, remainder } => {
                if engine.owner(*card).is_none() || remainder.is_some_and(|draw| draw.count <= 0) {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                continue;
            }
            EvaluationRequest::DrawCast(request) => {
                super::draw_cast::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::ResourcePayment(request) => {
                super::resource_payment::validate_instruction(engine, *request)?;
                continue;
            }
            EvaluationRequest::Venture(request) => {
                super::venture::validate_instruction(engine, *request)?;
                continue;
            }
            EvaluationRequest::Proliferate(request) => {
                super::proliferate::validate_instruction(engine, *request)?;
                continue;
            }
            EvaluationRequest::Discover(request) => {
                if request.limit < 0 || !engine.active_game().players.contains_key(&request.player)
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                continue;
            }
            EvaluationRequest::RegionCardMove(request) => {
                super::region_card_move::validate_instruction(engine, *request)?;
                (request.player, 1)
            }
            EvaluationRequest::OutsideCard(request) => (request.player, 1),
            EvaluationRequest::BasicLandSearch(request) => (request.player, 1),
            EvaluationRequest::CalledCoinSeries(request) => (request.player, 1),
            EvaluationRequest::LibraryMillWalk(_) => {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            EvaluationRequest::ObjectCoinFlips(request) => {
                if !request.valid_progress() {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                (request.player, 1)
            }
            EvaluationRequest::RandomHandLife(request) => (request.player, 1),
            EvaluationRequest::LibraryTopChoice(request) => (request.player, request.count),
            EvaluationRequest::Scry(request) => (request.player, request.count),
            EvaluationRequest::ManaPayment(request) => {
                super::mana_payment::validate_instruction(engine, evaluation, request)?;
                continue;
            }
            EvaluationRequest::CounterPayment(request) => (request.player, 1),
            EvaluationRequest::AdjustExistingCounters(request) => {
                super::counter_adjustment::validate_instruction(engine, evaluation, request)?;
                continue;
            }
            EvaluationRequest::CounterChoice(request) => {
                super::counter_choice::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::ValueChoice(request) => {
                super::value_choice::validate_instruction(engine, evaluation, *request)?;
                continue;
            }
            EvaluationRequest::AttackingCopies(request) => {
                super::attacking_copy::groups(engine, request)?;
                continue;
            }
            EvaluationRequest::Retarget(request) => {
                super::retarget::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::StackCopy(request) => {
                super::stack_copy::validate_instruction(engine, request)?;
                continue;
            }
            EvaluationRequest::CounterDistribution(request) => {
                super::counter_distribution::group(engine, request)?;
                continue;
            }
            EvaluationRequest::Damage(request) => {
                super::damage::validate_instruction(evaluation, request)?;
                continue;
            }
            EvaluationRequest::Draw(draw) => {
                super::draw::validate_instruction(engine, *draw)?;
                (draw.player, draw.count)
            }
            EvaluationRequest::Discard(discard) => (discard.player, discard.count),
            EvaluationRequest::ConniveDiscard(request) => (request.player, request.count),
            EvaluationRequest::ConniveCounter(request) => {
                super::connive::validate_counter(*request)?;
                continue;
            }
            EvaluationRequest::PhaseOutSubset(request) => {
                if !engine.active_game().players.contains_key(&request.player)
                    || request.candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                continue;
            }
            EvaluationRequest::SourceChoice(request) => {
                super::source_choice::validate_instruction(*request)?;
                continue;
            }
            EvaluationRequest::CoordinatedLandSelection(request) => {
                super::coordinated_land_selection::validate_instruction(engine, request)?;
                continue;
            }
        };
        if count <= 0 || !engine.active_game().players.contains_key(&player) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Ok(())
}

#[cfg(test)]
mod revealed_hand_request_tests {
    use super::{CoreActionEffect, EvaluationRequest, ProgramEffect, evaluated_requests};
    use crate::game::evaluator::HandDiscardFilter;
    use vizier_core::PlayerId;
    use vizier_rules::RevealedHandSpellTypes;

    fn action(
        player: PlayerId,
        chooser: PlayerId,
        count: i64,
        reveal: bool,
        optional: bool,
    ) -> ProgramEffect {
        ProgramEffect::CoreAction(CoreActionEffect::TargetHandDiscardByChooser {
            player,
            chooser,
            count,
            look: false,
            reveal,
            filter: HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::InstantOrSorcery),
            optional,
        })
    }
    #[test]
    fn draw_receipt_is_requested_only_for_a_restricted_followup() {
        let player = PlayerId(1);
        for (only_if_drawn, discard_count) in [(true, 1), (false, 1), (true, 0)] {
            let action = ProgramEffect::CoreAction(CoreActionEffect::DrawThenDiscardChosen {
                player,
                draw_count: 3,
                discard_count,
                only_if_drawn,
            });
            let requests = evaluated_requests(&[action], player).unwrap();
            let Some(EvaluationRequest::Draw(draw)) = requests.front() else {
                panic!("draw first")
            };
            assert_eq!(
                draw.observation,
                (only_if_drawn && discard_count > 0)
                    .then_some(crate::state::DrawObservation::RetainCard)
            );
        }
    }

    #[test]
    fn revealed_spell_discard_request_preserves_chooser_owner_and_filter() {
        let a = PlayerId(1);
        let b = PlayerId(2);
        let effects = [action(b, a, 1, true, false)];
        let requests = evaluated_requests(&effects, a).expect("typed request");
        let requests = requests.into_iter().collect::<Vec<_>>();
        let [EvaluationRequest::Discard(request)] = requests.as_slice() else {
            panic!("one discard request")
        };
        assert_eq!((request.player, request.chooser, request.count), (b, a, 1));
        assert!(!request.only_if_drawn);
        assert_eq!(
            request.revealed_spell_types,
            Some(RevealedHandSpellTypes::InstantOrSorcery)
        );
        for near_miss in [
            action(a, a, 1, true, false),
            action(b, a, 2, true, false),
            action(b, a, 1, false, false),
            action(b, a, 1, true, true),
        ] {
            assert!(evaluated_requests(&[near_miss], a).is_none());
        }
    }
}
