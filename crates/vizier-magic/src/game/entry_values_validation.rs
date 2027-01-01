use super::{
    EngineFault, EntryValueChoice, EntryValueKind, InFlightAction, InFlightStage, InFlightSubject,
    MagicEngine,
};
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, CopyState, DesignationOccurrenceId, DesignationState, Duration,
    ModeId, ObjectReference, RuleTag, RulesSource, TypedValue,
};

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Result<(), EngineFault> {
    if in_flight.evaluation.as_ref().is_some_and(|evaluation| {
        matches!(
            evaluation.requests.front(),
            Some(crate::state::EvaluationRequest::EntryInteger(_))
        )
    }) {
        return super::super::resolution_evaluation::validate(engine, in_flight);
    }
    let (
        InFlightSubject::ResolutionSpell(object) | InFlightSubject::PlayLand(object),
        InFlightStage::EntryValues(progress),
    ) = (in_flight.subject, &in_flight.stage)
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let Some((player, choices)) = super::pending_declarations(engine, in_flight, progress) else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if player != in_flight.decision_player
        || (matches!(in_flight.subject, InFlightSubject::ResolutionSpell(_))
            && engine.stack_objects().last() != Some(&object))
        || (matches!(in_flight.subject, InFlightSubject::PlayLand(_))
            && !super::super::land_entry_values::valid(engine, in_flight))
        || progress.chosen.len() >= choices.len()
        || !valid_copy(
            engine,
            object,
            player,
            progress.copy.as_ref(),
            &progress.copy_sources,
        )
        || !valid_designations(engine, object, &progress.designations)
        || (matches!(in_flight.subject, InFlightSubject::ResolutionSpell(_))
            && super::super::aura_resolution::attachment_target(engine, object).is_err())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let current = &choices[progress.chosen.len()];
    if let EntryValueChoice::Payment(payment) = current
        && crate::game::entry_payment::mandatory_placement(payment)
        && crate::game::entry_payment::skips(
            engine,
            player,
            object,
            current,
            &crate::game::entry_payment::Reserved::default(),
        )
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    validate_answers(
        engine,
        player,
        object,
        &crate::game::entry_payment::Reserved::default(),
        &choices,
        &progress.chosen,
    )?;
    if matches!(
        choices[progress.chosen.len()].kind(),
        Some(
            EntryValueKind::Opponent
                | EntryValueKind::ControllingOpponent
                | EntryValueKind::LookedAtOpponent
        )
    ) && super::opponents(engine, player).is_empty()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn valid_copy(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    copy: Option<&CopyState>,
    copy_sources: &[vizier_core::ObjectId],
) -> bool {
    let Some(copy) = copy else {
        return copy_sources.is_empty()
            && super::super::entry_characteristics::choice(engine, object).is_none();
    };
    let ObjectReference::Live(source) = copy.copied_from else {
        return false;
    };
    if super::carried_copy(engine, object) == Some(copy) {
        return copy_sources.is_empty();
    }
    // The last answer is a copied object, or the host of an Aura copy. The
    // replay derives the copy from them.
    if !copy_sources.is_empty() {
        return copy_sources.len() >= 2
            && super::super::copy_entry::prepared_copy(engine, object, player, copy_sources)
                .as_ref()
                == Some(copy);
    }
    if source == object {
        let Some((_, choice)) = super::super::entry_characteristics::choice(engine, object) else {
            return false;
        };
        return (1..=choice.options.len()).any(|ordinal| {
            super::super::entry_characteristics::prepared_copy(
                engine,
                object,
                ModeId(u32::try_from(ordinal).expect("bounded entry profile")),
            )
            .is_some_and(|(controller, expected)| controller == player && expected == *copy)
        });
    }
    super::super::copy_entry::prepared_copy(engine, object, player, &[source]).as_ref()
        == Some(copy)
}

fn valid_designations(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    designations: &[DesignationState],
) -> bool {
    let choice = match super::super::entry_stored_integer::choice(engine, object) {
        Ok(Some((_, choice))) => choice,
        Ok(None) => return designations.is_empty(),
        Err(_) => return false,
    };
    let [designation] = designations else {
        return false;
    };
    let TypedValue::Integer(value) = designation.value else {
        return false;
    };
    designation.id == DesignationOccurrenceId(engine.state.next_transaction.0)
        && designation.kind == CHOSEN_INTEGER_DESIGNATION
        && designation.slot == choice.slot
        && designation.source == RulesSource::Rule(RuleTag(53))
        && designation.created_at == engine.state.next_timestamp
        && designation.duration == Duration::Permanent
        && value.get() >= choice.minimum
        && value.get() <= choice.maximum
}

pub(in crate::game) fn validate_answers(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    object: vizier_core::ObjectId,
    reserved: &crate::game::entry_payment::Reserved,
    choices: &[EntryValueChoice],
    chosen: &[Option<TypedValue>],
) -> Result<(), EngineFault> {
    if chosen.len() > choices.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let opponents = super::opponents(engine, player);
    let mut previous = None;
    for (choice, chosen) in choices.iter().zip(chosen) {
        if let EntryValueChoice::Payment(payment) = choice {
            // Declined and untaken offers both hold no value.
            let taken = match chosen {
                None => {
                    !crate::game::entry_payment::mandatory_placement(payment)
                        || crate::game::entry_payment::skips(
                            engine, player, object, choice, reserved,
                        )
                }
                Some(TypedValue::Integer(ordinal)) => crate::game::entry_payment::admits(
                    engine,
                    player,
                    object,
                    payment,
                    reserved,
                    ordinal.get(),
                ),
                Some(_) => false,
            };
            if !taken {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            previous = chosen.as_ref();
            continue;
        }
        if matches!(choice, EntryValueChoice::CopySource) {
            if !matches!(
                chosen,
                None | Some(TypedValue::Object(ObjectReference::Live(_)))
            ) {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            previous = chosen.as_ref();
            continue;
        }
        if let EntryValueChoice::Profile(count) = choice {
            let valid = matches!(chosen, Some(TypedValue::Integer(ordinal))
                if (1..=i64::from(*count)).contains(&ordinal.get()));
            if !valid {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            previous = chosen.as_ref();
            continue;
        }
        if let EntryValueChoice::Stored(stored) = choice {
            let valid = matches!(chosen, Some(TypedValue::Integer(number))
                if (stored.minimum..=stored.maximum).contains(&number.get()));
            if !valid {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            previous = chosen.as_ref();
            continue;
        }
        if matches!(choice, EntryValueChoice::CopyHost) {
            let valid = if let Some(TypedValue::Object(ObjectReference::Live(host))) = chosen {
                engine.state.objects().get(*host).is_some()
            } else {
                matches!(chosen, Some(TypedValue::Player(host))
                    if engine.participating_players().contains(host))
            };
            if !valid {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            previous = chosen.as_ref();
            continue;
        }
        let kind =
            super::answer_kind(choice, previous).ok_or(EngineFault::InvalidInFlightCursor)?;
        let valid = match (kind, chosen) {
            (EntryValueKind::OtherCreature, None)
            | (EntryValueKind::Color, Some(TypedValue::Color(_))) => true,
            (
                EntryValueKind::OtherCreature,
                Some(TypedValue::Object(ObjectReference::Live(object))),
            ) => engine.state.objects().get(*object).is_some(),
            (
                EntryValueKind::ColorExceptWhite
                | EntryValueKind::ColorExceptBlue
                | EntryValueKind::ColorExceptBlack
                | EntryValueKind::ColorExceptRed
                | EntryValueKind::ColorExceptGreen,
                Some(TypedValue::Color(color)),
            ) => {
                kind.excluded_color_index()
                    != crate::state::Color::ALL
                        .iter()
                        .position(|candidate| candidate == color)
            }
            (EntryValueKind::BasicLandType, Some(TypedValue::BasicLandType(land_type))) => {
                super::basic_land_type_exclusion(choice, previous)
                    .is_ok_and(|excluded| excluded != Some(*land_type))
            }
            (EntryValueKind::CreatureType, Some(TypedValue::CreatureType(value))) => {
                engine.pack.creature_types.contains(value)
            }
            (EntryValueKind::CardType, Some(TypedValue::CardType(value))) => engine
                .pack
                .catalog()
                .registries
                .card_types
                .get(*value)
                .is_some(),
            (EntryValueKind::Listed(list), Some(value)) => {
                super::listed_type::admits(engine, list, value)
            }
            (
                EntryValueKind::Opponent
                | EntryValueKind::ControllingOpponent
                | EntryValueKind::LookedAtOpponent,
                Some(TypedValue::Player(player)),
            ) => opponents.contains(player),
            (
                EntryValueKind::Opponent
                | EntryValueKind::ControllingOpponent
                | EntryValueKind::LookedAtOpponent,
                None,
            ) => opponents.is_empty(),
            (EntryValueKind::CardName(restriction), Some(TypedValue::CardName(name))) => {
                super::name_choice::admits(engine, *name, restriction)
            }
            (EntryValueKind::Player, Some(TypedValue::Player(player))) => {
                engine.participating_players().contains(player)
            }
            (EntryValueKind::AnchorWords { first, second }, Some(TypedValue::Integer(word))) => {
                word.get() == i64::from(first.tag()) || word.get() == i64::from(second.tag())
            }
            (EntryValueKind::Parity, Some(TypedValue::Integer(word))) => {
                (0..=1).contains(&(word.get() - crate::state::CHOSEN_EVEN_WORD))
            }
            _ => false,
        };
        if !valid {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        previous = chosen.as_ref();
    }
    Ok(())
}
