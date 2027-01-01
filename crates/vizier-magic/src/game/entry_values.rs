use vizier_content_magic::{BasicLandType, EntryValueKind, ListedTypes, StoredIntegerChoice};
use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingBasicLandTypeDecision, PendingModeDecision, PendingTargetDecision, PendingTargetGroup,
    Target,
};
use crate::cardpack::{EntryPayment, EntryValueChoice};
use crate::state::{
    CHOSEN_BASIC_LAND_TYPE_DESIGNATION, CHOSEN_CARD_NAME_DESIGNATION, CHOSEN_CARD_TYPE_DESIGNATION,
    CHOSEN_COLOR_DESIGNATION, CHOSEN_PLAYER_DESIGNATION, Color, CopyState, DecisionValue,
    DesignationOccurrenceId, DesignationState, Duration, MagicState, ModeId, ObjectReference,
    ObjectRole, RuleTag, RulesSource, TargetRef, TypedValue,
};

#[path = "entry_creature_type.rs"]
pub(super) mod creature_type;

#[path = "entry_card_type.rs"]
pub(super) mod card_type;

#[path = "entry_listed_type.rs"]
pub(super) mod listed_type;

#[path = "entry_name_choice.rs"]
pub(super) mod name_choice;

#[path = "entry_hand_look.rs"]
mod hand_look;

#[path = "entry_values_validation.rs"]
mod validation;
pub(super) use validation::{validate, validate_answers};

pub(super) fn chosen_player(state: &MagicState, source: ObjectId) -> Option<PlayerId> {
    crate::state::chosen_player(state, source, 0)
}

pub(super) fn declarations(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Option<(PlayerId, Vec<EntryValueChoice>)> {
    if let Some(declarations) =
        super::resolution_evaluation::entry_value_declarations(engine, object)
    {
        return copy.is_none().then_some(declarations);
    }
    let ObjectRole::Spell(spell) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    if super::face_down_cast::is_face_down(engine, object) {
        return Some((spell.controller, Vec::new()));
    }
    // The face on the stack is the one that enters, so its abilities ask
    // (rules 614.12a and 712.8).
    let abilities = copy.map_or_else(
        || {
            engine.card_definition(object).map(|definition| {
                super::modal_dfc_entry::abilities_for_entry(engine, object, definition)
            })
        },
        |copy| Some(copy.copiable.abilities.to_vec()),
    )?;
    let escaped = super::entry_stored_integer::escaped(engine, object);
    let mut choices = engine.pack.entry_value_choices(&abilities);
    super::battle::add_protector_choice(engine, spell.controller, &abilities, &mut choices);
    if let Some(copy) = copy
        && super::copy_entry::player_hosts(engine, object, spell.controller, copy)
            .ok()?
            .is_some_and(|hosts| !hosts.is_empty())
    {
        choices.insert(0, EntryValueChoice::CopyHost);
    }
    // A permanent with a printed profile choice asks as its spell resolves.
    // A copy of it has gained that ability, and asks here.
    if let Some(copy) = copy
        && copy.copied_from != ObjectReference::Live(object)
        && let Some(profile) = engine.pack.profile_choice(&abilities)
    {
        choices.push(EntryValueChoice::Profile(
            u32::try_from(profile.options.len()).ok()?,
        ));
    }
    // A spell of its own asks for its number as it resolves; a copy asks
    // here. Tribute asks an opponent and is not among these.
    if copy.is_some()
        && (engine.pack.riot_instances(&abilities) > 0
            || super::entry_counter_choice::declaration_for_entry(
                &engine.pack,
                &abilities,
                escaped,
            )
            .is_some())
        && super::tribute::amount(&engine.pack, &abilities).is_none()
        && let Some(stored) = engine.pack.entry_integer_for_cast(&abilities, escaped)
    {
        choices.push(EntryValueChoice::Stored(stored));
    }
    (choices.len() <= 16).then_some((spell.controller, choices))
}

pub(super) fn opponents(engine: &MagicEngine, player: PlayerId) -> Vec<PlayerId> {
    engine
        .participating_players()
        .into_iter()
        .filter(|candidate| super::query::players_are_opponents(&engine.state, player, *candidate))
        .collect()
}

/// The values that a copy of a permanent spell was created with. It resolves
/// with them and asks for what they grant (rules 707.10f and 614.12a).
pub(in crate::game) fn carried_copy(engine: &MagicEngine, object: ObjectId) -> Option<&CopyState> {
    let spell = engine.state.objects().get(object)?;
    spell.representation.card_like()?.copy.as_deref()
}

pub(super) fn pending_declarations(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    progress: &super::in_flight::EntryValueProgress,
) -> Option<(PlayerId, Vec<EntryValueChoice>)> {
    if let InFlightSubject::PlayLand(object) = cursor.subject {
        return Some((
            cursor.decision_player,
            super::land_entry_values::choices(
                engine,
                object,
                cursor.cast_face,
                cursor.decision_player,
                &progress.chosen,
            )?,
        ));
    }
    declarations(engine, cursor.subject.object(), progress.copy.as_ref())
}

pub(super) fn current_kind(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<EntryValueKind> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    answer_kind(
        &current_choice(engine, in_flight)?,
        progress.chosen.last().and_then(Option::as_ref),
    )
}

/// All consumers of the second question see the same four mode IDs,
/// including the recipient prompt and replay of an in-flight decision.
pub(super) fn answer_kind(
    choice: &EntryValueChoice,
    previous: Option<&TypedValue>,
) -> Option<EntryValueKind> {
    if let EntryValueChoice::ColorPair { second: true } = choice {
        let TypedValue::Color(color) = previous? else {
            return None;
        };
        return Some(match color {
            Color::White => EntryValueKind::ColorExceptWhite,
            Color::Blue => EntryValueKind::ColorExceptBlue,
            Color::Black => EntryValueKind::ColorExceptBlack,
            Color::Red => EntryValueKind::ColorExceptRed,
            Color::Green => EntryValueKind::ColorExceptGreen,
        });
    }
    choice.kind()
}

fn current_choice(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<EntryValueChoice> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    let (_, choices) = pending_declarations(engine, in_flight, progress)?;
    choices.get(progress.chosen.len()).cloned()
}

/// The number of modes of a question that is answered with one: the profiles
/// of a copy, or the numbers it may choose.
pub(super) fn current_profile(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<u32> {
    mode_count(&current_choice(engine, in_flight)?)
}

fn mode_count(choice: &EntryValueChoice) -> Option<u32> {
    match choice {
        EntryValueChoice::Profile(count) => Some(*count),
        EntryValueChoice::Stored(stored) => u32::try_from(stored.maximum - stored.minimum + 1).ok(),
        EntryValueChoice::Value(_)
        | EntryValueChoice::ColorPair { .. }
        | EntryValueChoice::DifferentBasicLandType
        | EntryValueChoice::Payment(_)
        | EntryValueChoice::CopySource
        | EntryValueChoice::CopyHost => None,
    }
}

/// What each mode of a number question of a copy gives. A profile has no
/// label, as the spell of a permanent with a profile choice gives none.
pub(super) fn current_mode_labels(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> std::collections::BTreeMap<u32, String> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return std::collections::BTreeMap::new();
    };
    let (Some(EntryValueChoice::Stored(stored)), Some(copy)) =
        (current_choice(engine, in_flight), progress.copy.as_ref())
    else {
        return std::collections::BTreeMap::new();
    };
    let abilities = copy.copiable.abilities.to_vec();
    let riot = i64::from(engine.pack.riot_instances(&abilities));
    let escaped = if let InFlightSubject::ResolutionSpell(object) = in_flight.subject {
        super::entry_stored_integer::escaped(engine, object)
    } else {
        false
    };
    let counters =
        super::entry_counter_choice::declaration_for_entry(&engine.pack, &abilities, escaped);
    (stored.minimum..=stored.maximum)
        .zip(1_u32..)
        .map(|(number, mode)| {
            // The answer of each instance of riot is in the low part.
            let by_riot = number % (riot + 1);
            let mut words = Vec::new();
            if let Some(choice) = counters {
                let selection = u32::try_from(number / (riot + 1)).unwrap_or(u32::MAX);
                words.extend(choice.chosen(selection).map(|kind| {
                    let id = super::source_counter::kind_id(kind);
                    format!("{} counter", super::value_choice::counter_name(id))
                }));
            }
            if riot == 1 {
                words.push(
                    if by_riot == 1 {
                        "+1/+1 counter"
                    } else {
                        "haste"
                    }
                    .to_owned(),
                );
            } else if riot > 1 {
                words.push(format!(
                    "{by_riot} +1/+1 counters and {} times haste",
                    riot - by_riot
                ));
            }
            (mode, words.join(" and "))
        })
        .collect()
}

/// What the continuation's player offered for earlier entrants.
fn reserved(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Result<super::entry_payment::Reserved, EngineFault> {
    super::resolution_evaluation::entry_reserved(engine, in_flight, in_flight.decision_player)
}

pub(super) fn current_reservation(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<super::entry_payment::Reserved> {
    reserved(engine, in_flight).ok()
}

/// The pending offer and the number of ways to take it.
pub(super) fn current_payment(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<(EntryPayment, u32)> {
    let EntryValueChoice::Payment(payment) = current_choice(engine, in_flight)? else {
        return None;
    };
    let options = super::entry_payment::options(
        engine,
        in_flight.decision_player,
        in_flight.subject.object(),
        payment.clone(),
        &reserved(engine, in_flight).ok()?,
    );
    Some((payment, options))
}

fn basic_land_type_exclusion(
    choice: &EntryValueChoice,
    previous: Option<&TypedValue>,
) -> Result<Option<BasicLandType>, ()> {
    match choice {
        EntryValueChoice::Value(EntryValueKind::BasicLandType) => Ok(None),
        EntryValueChoice::Value(_)
        | EntryValueChoice::ColorPair { .. }
        | EntryValueChoice::Payment(_)
        | EntryValueChoice::CopySource
        | EntryValueChoice::CopyHost
        | EntryValueChoice::Profile(_)
        | EntryValueChoice::Stored(_) => Err(()),
        EntryValueChoice::DifferentBasicLandType => {
            let Some(TypedValue::BasicLandType(land_type)) = previous else {
                return Err(());
            };
            Ok(Some(*land_type))
        }
    }
}

pub(super) fn is_pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|value| matches!(value.stage, InFlightStage::EntryValues(_)))
}

pub(super) fn handles(engine: &MagicEngine, command: &MagicCommand) -> bool {
    is_pending(engine)
        && matches!(
            command,
            MagicCommand::ChooseModes { .. }
                | MagicCommand::ChooseTargets { .. }
                | MagicCommand::ChooseBasicLandType { .. }
                | MagicCommand::ChooseValue { .. }
                | MagicCommand::DecisionCancellation { .. }
        )
}

pub(super) fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    copy: Option<CopyState>,
    designations: Vec<DesignationState>,
    copy_sources: Vec<ObjectId>,
) -> MagicOutcome {
    let Some((player, choices)) = declarations(engine, object, copy.as_ref()) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    // The resolution runs again after an answer to a counter order question.
    let other_cursor =
        engine.in_flight.is_some() && super::life_replacement::pending(engine).is_none();
    if player != controller || other_cursor {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    if choices.is_empty() {
        return match super::copy_entry::chosen_host(engine, object, &copy_sources) {
            Some(host) => engine.commit_permanent_entry_hosted(
                meta,
                object,
                controller,
                designations,
                copy,
                TargetRef::Object(host),
            ),
            None => engine.commit_permanent_entry(meta, object, controller, designations, copy),
        };
    }
    let in_flight = match InFlightAction::for_entry_values(
        &engine.state,
        meta,
        object,
        controller,
        super::in_flight::EntryValueProgress {
            chosen: Vec::new(),
            copy,
            designations,
            copy_sources,
        },
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    advance(engine, meta, in_flight, Vec::new(), &choices)
}

type Answered = Option<(DecisionId, StateRevision, Option<TypedValue>)>;

/// An offer is a choice of one mode: decline it or take it in one way.
fn payment_answer(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    payment: EntryPayment,
    command: &MagicCommand,
) -> Answered {
    let MagicCommand::ChooseModes {
        decision_id,
        decision_revision,
        modes,
    } = command
    else {
        return None;
    };
    super::entry_payment::answer(
        engine,
        in_flight.decision_player,
        in_flight.subject.object(),
        payment,
        &reserved(engine, in_flight).ok()?,
        modes,
    )
    .map(|answer| (*decision_id, *decision_revision, answer))
}

/// Type the command by the domain of the pending value choice.
fn value_answer(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    progress: &super::in_flight::EntryValueProgress,
    choice: &EntryValueChoice,
    command: &MagicCommand,
) -> Answered {
    let kind = answer_kind(choice, progress.chosen.last().and_then(Option::as_ref))?;
    let answer = match (command, kind) {
        (
            MagicCommand::ChooseTargets {
                decision_id,
                decision_revision,
                groups,
            },
            EntryValueKind::OtherCreature,
        ) => {
            let group = creature_group(engine, in_flight);
            match groups.as_slice() {
                [selection]
                    if selection.group_id == group.id
                        && selection.divisions.is_empty()
                        && matches!(selection.targets.as_slice(), [target]
                            if group.legal_targets.contains(target)) =>
                {
                    if let [Target::Object(object)] = selection.targets.as_slice() {
                        Some((
                            *decision_id,
                            *decision_revision,
                            TypedValue::Object(ObjectReference::Live(*object)),
                        ))
                    } else {
                        None
                    }
                }
                [] | [_, ..] => None,
            }
        }
        (
            MagicCommand::ChooseTargets {
                decision_id,
                decision_revision,
                groups,
            },
            EntryValueKind::Opponent
            | EntryValueKind::ControllingOpponent
            | EntryValueKind::LookedAtOpponent,
        ) => super::player_choice::selected_player(groups)
            .filter(|player| opponents(engine, in_flight.decision_player).contains(player))
            .map(|player| (*decision_id, *decision_revision, TypedValue::Player(player))),
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::Color
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen,
        ) => {
            if let [mode] = modes.as_slice() {
                mode.0
                    .checked_sub(1)
                    .filter(|index| kind.excluded_color_index() != Some(*index as usize))
                    .and_then(|index| Color::ALL.get(index as usize))
                    .copied()
                    .map(|color| (*decision_id, *decision_revision, TypedValue::Color(color)))
            } else {
                None
            }
        }
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::CreatureType,
        ) => creature_type::answer(engine, modes)
            .map(|value| (*decision_id, *decision_revision, value)),
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::CardType,
        ) => {
            card_type::answer(engine, modes).map(|value| (*decision_id, *decision_revision, value))
        }
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::Listed(list),
        ) => listed_type::answer(engine, list, modes)
            .map(|value| (*decision_id, *decision_revision, value)),
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::AnchorWords { first, second },
        ) => anchor_answer(first, second, modes)
            .map(|value| (*decision_id, *decision_revision, value)),
        (
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            },
            EntryValueKind::Parity,
        ) => parity_answer(modes).map(|value| (*decision_id, *decision_revision, value)),
        (
            MagicCommand::ChooseTargets {
                decision_id,
                decision_revision,
                groups,
            },
            EntryValueKind::Player,
        ) => super::player_choice::selected_player(groups)
            .filter(|player| engine.participating_players().contains(player))
            .map(|player| (*decision_id, *decision_revision, TypedValue::Player(player))),
        (
            MagicCommand::ChooseValue {
                decision_id,
                decision_revision,
                value: DecisionValue::CardName(name),
            },
            EntryValueKind::CardName(restriction),
        ) => name_choice::admits(engine, *name, restriction).then_some((
            *decision_id,
            *decision_revision,
            TypedValue::CardName(*name),
        )),
        (
            MagicCommand::ChooseBasicLandType {
                decision_id,
                decision_revision,
                land_type,
            },
            EntryValueKind::BasicLandType,
        ) => basic_land_type_exclusion(choice, progress.chosen.last().and_then(Option::as_ref))
            .ok()
            .filter(|excluded| *excluded != Some(*land_type))
            .map(|_| {
                (
                    *decision_id,
                    *decision_revision,
                    TypedValue::BasicLandType(*land_type),
                )
            }),
        _ => None,
    };
    answer.map(|(decision, revision, value)| (decision, revision, Some(value)))
}

/// The mode names the profile, counted from one.
fn profile_answer(count: u32, command: &MagicCommand) -> Answered {
    let MagicCommand::ChooseModes {
        decision_id,
        decision_revision,
        modes,
    } = command
    else {
        return None;
    };
    let [mode] = modes.as_slice() else {
        return None;
    };
    (1..=count).contains(&mode.0).then(|| {
        let ordinal = crate::state::GameInt::new(i64::from(mode.0));
        (
            *decision_id,
            *decision_revision,
            Some(TypedValue::Integer(ordinal)),
        )
    })
}

/// The number that the mode names: the first mode is the smallest one.
fn stored_answer(stored: StoredIntegerChoice, count: u32, command: &MagicCommand) -> Answered {
    let (decision, revision, Some(TypedValue::Integer(mode))) = profile_answer(count, command)?
    else {
        return None;
    };
    let number = crate::state::GameInt::new(stored.minimum + mode.get() - 1);
    Some((decision, revision, Some(TypedValue::Integer(number))))
}

const COPY_SOURCE_GROUP: u32 = 0;

fn copy_candidates(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<Vec<ObjectId>> {
    let InFlightSubject::PlayLand(object) = in_flight.subject else {
        return None;
    };
    let query = engine.rules_query();
    let abilities = query
        .land_entry_abilities(object, in_flight.decision_player, in_flight.cast_face)
        .ok()?;
    super::copy_entry::land_candidates(engine, object, in_flight.decision_player, &abilities)
        .ok()?
}

/// The group of an entry that asks what a land copies or what an Aura copy
/// enchants, for the views.
pub(super) fn copy_source_group(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<PendingTargetGroup> {
    match current_choice(engine, in_flight)? {
        EntryValueChoice::CopySource => {
            copy_candidates(engine, in_flight).map(|candidates| copy_group(&candidates))
        }
        EntryValueChoice::CopyHost => host_group(engine, in_flight),
        EntryValueChoice::Value(EntryValueKind::OtherCreature) => {
            Some(creature_group(engine, in_flight))
        }
        EntryValueChoice::Value(_)
        | EntryValueChoice::ColorPair { .. }
        | EntryValueChoice::DifferentBasicLandType
        | EntryValueChoice::Payment(_)
        | EntryValueChoice::Profile(_)
        | EntryValueChoice::Stored(_) => None,
    }
}

/// One player or permanent, which the Aura does not target (CR 303.4f).
fn host_group(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<PendingTargetGroup> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    let hosts = super::copy_entry::player_hosts(
        engine,
        in_flight.subject.object(),
        in_flight.decision_player,
        progress.copy.as_ref()?,
    )
    .ok()??;
    Some(PendingTargetGroup {
        id: COPY_SOURCE_GROUP,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
        legal_targets: hosts,
    })
}

fn host_answer(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    command: &MagicCommand,
) -> Answered {
    let MagicCommand::ChooseTargets {
        decision_id,
        decision_revision,
        groups,
    } = command
    else {
        return None;
    };
    let [selection] = groups.as_slice() else {
        return None;
    };
    let [host] = selection.targets.as_slice() else {
        return None;
    };
    if selection.group_id != COPY_SOURCE_GROUP
        || !selection.divisions.is_empty()
        || !host_group(engine, in_flight)?.legal_targets.contains(host)
    {
        return None;
    }
    let answer = match *host {
        Target::Object(object) => TypedValue::Object(ObjectReference::Live(object)),
        Target::Player(player) => TypedValue::Player(player),
    };
    Some((*decision_id, *decision_revision, Some(answer)))
}

/// Put the answered profile into the copy that enters.
fn take_profile(
    engine: &MagicEngine,
    choices: &[EntryValueChoice],
    chosen: &[Option<TypedValue>],
    copy: Option<&mut CopyState>,
) -> Result<(), EngineFault> {
    let Some((_, answer)) = choices
        .iter()
        .zip(chosen)
        .find(|(choice, _)| matches!(choice, EntryValueChoice::Profile(_)))
    else {
        return Ok(());
    };
    let (Some(TypedValue::Integer(ordinal)), Some(copy)) = (answer, copy) else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    super::entry_characteristics::take_profile(engine, copy, ordinal.get())
        .ok_or(EngineFault::Characteristics)
}

/// The host that these answers chose for an Aura copy that can enchant a
/// player.
fn answered_host(choices: &[EntryValueChoice], chosen: &[Option<TypedValue>]) -> Option<TargetRef> {
    let (_, answer) = choices
        .iter()
        .zip(chosen)
        .find(|(choice, _)| matches!(choice, EntryValueChoice::CopyHost))?;
    if let Some(TypedValue::Object(ObjectReference::Live(object))) = answer {
        Some(TargetRef::Object(*object))
    } else if let Some(TypedValue::Player(player)) = answer {
        Some(TargetRef::Player(*player))
    } else {
        None
    }
}

/// The player that the answers give control of the entering permanent.
pub(super) fn answered_controller(
    choices: &[EntryValueChoice],
    chosen: &[Option<TypedValue>],
) -> Option<PlayerId> {
    let (_, answer) = choices
        .iter()
        .zip(chosen)
        .find(|(choice, _)| choice.kind() == Some(EntryValueKind::ControllingOpponent))?;
    if let Some(TypedValue::Player(player)) = answer {
        Some(*player)
    } else {
        None
    }
}

/// The other creatures the player controls, one of which the entering
/// permanent chooses (rule 614.12a).
pub(super) fn other_creatures(
    engine: &MagicEngine,
    entrant: ObjectId,
    player: PlayerId,
) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            *object != entrant
                && engine.controller(*object) == Some(player)
                && engine.is_current_creature(*object)
        })
        .collect()
}

fn creature_group(engine: &MagicEngine, in_flight: &InFlightAction) -> PendingTargetGroup {
    let candidates = other_creatures(
        engine,
        in_flight.subject.object(),
        in_flight.decision_player,
    );
    PendingTargetGroup {
        minimum: 1,
        ..copy_group(&candidates)
    }
}

/// No object declines the copy.
fn copy_group(candidates: &[ObjectId]) -> PendingTargetGroup {
    PendingTargetGroup {
        id: COPY_SOURCE_GROUP,
        minimum: 0,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
        legal_targets: candidates.iter().copied().map(Target::Object).collect(),
    }
}

fn copy_answer(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    command: &MagicCommand,
) -> Answered {
    let MagicCommand::ChooseTargets {
        decision_id,
        decision_revision,
        groups,
    } = command
    else {
        return None;
    };
    let [selection] = groups.as_slice() else {
        return None;
    };
    if selection.group_id != COPY_SOURCE_GROUP || !selection.divisions.is_empty() {
        return None;
    }
    let answer = match selection.targets.as_slice() {
        [] => None,
        [Target::Object(source)] => {
            if !copy_candidates(engine, in_flight)?.contains(source) {
                return None;
            }
            Some(TypedValue::Object(ObjectReference::Live(*source)))
        }
        [Target::Player(_)] | [_, _, ..] => return None,
    };
    Some((*decision_id, *decision_revision, answer))
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    let Some((_, choices)) = pending_declarations(engine, in_flight, progress) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(choice) = choices.get(progress.chosen.len()).cloned() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let answer = match &choice {
        EntryValueChoice::Payment(payment) => {
            payment_answer(engine, in_flight, payment.clone(), &command)
        }
        EntryValueChoice::CopySource => copy_answer(engine, in_flight, &command),
        EntryValueChoice::CopyHost => host_answer(engine, in_flight, &command),
        EntryValueChoice::Profile(count) => profile_answer(*count, &command),
        EntryValueChoice::Stored(stored) => {
            stored_answer(*stored, mode_count(&choice).unwrap_or(0), &command)
        }
        EntryValueChoice::Value(_)
        | EntryValueChoice::ColorPair { .. }
        | EntryValueChoice::DifferentBasicLandType => {
            value_answer(engine, in_flight, progress, &choice, &command)
        }
    };
    let Some((decision, revision, answer)) = answer else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    if !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || decision != in_flight.decision
        || revision != in_flight.decision_revision
        || in_flight.validate_fence_in(engine).is_err()
        || validate(engine, in_flight).is_err()
    {
        return rejected(CommandRejection::IllegalTargetDecision);
    }
    let mut chosen = progress.chosen.clone();
    chosen.push(answer);
    let suspended = engine
        .in_flight
        .take()
        .expect("validated entry continuation");
    // An answer can change the questions of a land play that follow: the copy
    // that was chosen, or a payment that leaves no order to ask.
    let choices = if let InFlightSubject::PlayLand(object) = suspended.subject {
        match super::land_entry_values::choices(
            engine,
            object,
            suspended.cast_face,
            suspended.decision_player,
            &chosen,
        ) {
            Some(choices) => choices,
            None => return faulted(EngineFault::UnsupportedSpellProgram),
        }
    } else if matches!(choice, EntryValueChoice::CopySource) {
        return faulted(EngineFault::InvalidInFlightCursor);
    } else {
        choices
    };
    let outcome = advance(engine, meta, suspended.clone(), chosen, &choices);
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) && !is_pending(engine)
    {
        engine.in_flight = Some(suspended);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    mut in_flight: InFlightAction,
    mut chosen: Vec<Option<TypedValue>>,
    choices: &[EntryValueChoice],
) -> MagicOutcome {
    let reserved = match reserved(engine, &in_flight) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    while choices.get(chosen.len()).is_some_and(|choice| {
        super::entry_payment::skips(
            engine,
            in_flight.decision_player,
            in_flight.subject.object(),
            choice,
            &reserved,
        )
    }) {
        chosen.push(None);
    }
    if chosen.len() == choices.len() {
        if in_flight.evaluation.as_ref().is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(crate::state::EvaluationRequest::EntryInteger(_))
            )
        }) {
            return super::resolution_evaluation::finish_entry_values(engine, &in_flight, &chosen);
        }
        let land_copy = if let InFlightSubject::PlayLand(object) = in_flight.subject {
            match super::land_entry_values::chosen_copy(
                engine,
                object,
                in_flight.cast_face,
                in_flight.decision_player,
                &chosen,
            ) {
                Ok(copy) => copy,
                Err(error) => return faulted(error),
            }
        } else {
            None
        };
        let InFlightStage::EntryValues(progress) = &mut in_flight.stage else {
            unreachable!("entry continuation");
        };
        let answered = answered_host(choices, &chosen);
        if let Err(error) = take_profile(engine, choices, &chosen, progress.copy.as_mut()) {
            return faulted(error);
        }
        // The permanent enters under the control of the chosen player (rule
        // 614.12a).
        let controller = answered_controller(choices, &chosen).unwrap_or(in_flight.decision_player);
        let designations = match stored_values(
            engine,
            choices,
            chosen,
            std::mem::take(&mut progress.designations),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        if let InFlightSubject::PlayLand(object) = in_flight.subject {
            if let Some(parent) = super::resolution_evaluation::exile_play::land_entry_parent(
                engine, &in_flight, object,
            ) {
                let origin = in_flight.meta;
                let face = in_flight.cast_face;
                engine.in_flight = Some(in_flight);
                return super::resolution_evaluation::exile_play::finish_land(
                    engine,
                    origin,
                    parent,
                    object,
                    face,
                    designations,
                    land_copy.as_ref(),
                );
            }
            if let Some(context) = super::controlled_play::land::entry_context(engine, &in_flight) {
                // Every declaration can be passed without a question, so the
                // cursor the instruction stored is still here.
                engine.in_flight = None;
                return super::controlled_play::land::finish(
                    engine,
                    in_flight.meta,
                    context,
                    object,
                    in_flight.cast_face,
                    designations,
                    land_copy.as_ref(),
                );
            }
            return super::land_entry_values::commit(
                engine,
                meta,
                object,
                in_flight.cast_face,
                designations,
                land_copy.as_ref(),
            );
        }
        let object = in_flight.subject.object();
        let host = answered.or_else(|| {
            super::copy_entry::chosen_host(engine, object, &progress.copy_sources)
                .map(TargetRef::Object)
        });
        if let Some(host) = host {
            return engine.commit_permanent_entry_hosted(
                meta,
                object,
                controller,
                designations,
                progress.copy.take(),
                host,
            );
        }
        return engine.commit_permanent_entry(
            meta,
            object,
            controller,
            designations,
            progress.copy.take(),
        );
    }
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        unreachable!("entry continuation");
    };
    let answered = progress.chosen.len();
    if let (Some(choice), Some(answer)) = (choices.get(answered), chosen.get(answered))
        && let Err(outcome) =
            hand_look::apply(engine, meta, &mut in_flight, choice, answer.as_ref())
    {
        return *outcome;
    }
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        unreachable!("entry continuation");
    };
    if chosen != progress.chosen
        && let Err(error) = in_flight.advance_entry_values(chosen)
    {
        return faulted(error);
    }
    // The questions of an entry inside a resolution are read from the
    // evaluation of the stored cursor, and so is the check of the answers: a
    // rebuild starts where that evaluation waits (rule 614.12a).
    engine.in_flight = Some(in_flight);
    if let Some(Err(error)) = engine
        .in_flight
        .as_ref()
        .map(|cursor| validate(engine, cursor))
    {
        engine.in_flight = None;
        return faulted(error);
    }
    let Some(outcome) = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| pending(engine, cursor))
    else {
        engine.in_flight = None;
        return faulted(EngineFault::DecisionRouting);
    };
    outcome
}

fn pending(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<MagicOutcome> {
    let authority = engine.decision_authority(in_flight.decision_player)?;
    let choice = current_choice(engine, in_flight)?;
    if matches!(choice, EntryValueChoice::Payment(_)) {
        let (payment, options) = current_payment(engine, in_flight)?;
        let (minimum, maximum, modes) = super::entry_payment::modes(&payment, options);
        return Some(MagicOutcome::SuspendedModes(PendingModeDecision {
            allow_repetition: false,
            budget: None,
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            minimum,
            maximum,
            modes,
        }));
    }
    if matches!(choice, EntryValueChoice::CopyHost) {
        return Some(MagicOutcome::Suspended(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![host_group(engine, in_flight)?],
        }));
    }
    if matches!(choice, EntryValueChoice::CopySource) {
        return Some(MagicOutcome::Suspended(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![copy_group(&copy_candidates(engine, in_flight)?)],
        }));
    }
    if let Some(count) = mode_count(&choice) {
        return Some(MagicOutcome::SuspendedModes(PendingModeDecision {
            allow_repetition: false,
            budget: None,
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            minimum: 1,
            maximum: 1,
            modes: (1..=count).map(ModeId).collect(),
        }));
    }
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    let kind = answer_kind(&choice, progress.chosen.last().and_then(Option::as_ref))?;
    Some(match kind {
        EntryValueKind::OtherCreature => MagicOutcome::Suspended(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![creature_group(engine, in_flight)],
        }),
        EntryValueKind::Opponent
        | EntryValueKind::ControllingOpponent
        | EntryValueKind::LookedAtOpponent => MagicOutcome::Suspended(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![super::player_choice::pending_group(&opponents(
                engine,
                in_flight.decision_player,
            ))],
        }),
        EntryValueKind::Color
        | EntryValueKind::ColorExceptWhite
        | EntryValueKind::ColorExceptBlue
        | EntryValueKind::ColorExceptBlack
        | EntryValueKind::ColorExceptRed
        | EntryValueKind::ColorExceptGreen => MagicOutcome::SuspendedModes(PendingModeDecision {
            allow_repetition: false,
            budget: None,
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            minimum: 1,
            maximum: 1,
            modes: color_modes_for(kind),
        }),
        EntryValueKind::Player => MagicOutcome::Suspended(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![super::player_choice::pending_group(
                &engine.participating_players(),
            )],
        }),
        EntryValueKind::AnchorWords { .. } | EntryValueKind::Parity => {
            MagicOutcome::SuspendedModes(PendingModeDecision {
                allow_repetition: false,
                budget: None,
                id: in_flight.decision,
                player: in_flight.decision_player,
                authority,
                spell: in_flight.subject.object(),
                expected_revision: in_flight.decision_revision,
                minimum: 1,
                maximum: 1,
                modes: vec![ModeId(1), ModeId(2)],
            })
        }
        EntryValueKind::CreatureType => creature_type::pending(engine, in_flight, authority),
        EntryValueKind::CardType => card_type::pending(engine, in_flight, authority),
        EntryValueKind::Listed(list) => listed_type::pending(engine, in_flight, authority, list),
        EntryValueKind::CardName(_) => name_choice::pending(in_flight, authority),
        EntryValueKind::BasicLandType => MagicOutcome::SuspendedBasicLandType(
            pending_basic_land_type(in_flight, authority, &choice)?,
        ),
    })
}

pub(super) fn basic_land_type_decision(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<PendingBasicLandTypeDecision> {
    let authority = engine.decision_authority(in_flight.decision_player)?;
    pending_basic_land_type(in_flight, authority, &current_choice(engine, in_flight)?)
}

fn pending_basic_land_type(
    in_flight: &InFlightAction,
    authority: PlayerId,
    choice: &EntryValueChoice,
) -> Option<PendingBasicLandTypeDecision> {
    let InFlightStage::EntryValues(progress) = &in_flight.stage else {
        return None;
    };
    Some(PendingBasicLandTypeDecision {
        id: in_flight.decision,
        player: in_flight.decision_player,
        authority,
        source: in_flight.subject.object(),
        expected_revision: in_flight.decision_revision,
        excluded: basic_land_type_exclusion(
            choice,
            progress.chosen.last().and_then(Option::as_ref),
        )
        .ok()?,
    })
}

impl MagicEngine {
    /// Reconstructs the pending typed entry request for checkpoint consistency checks.
    #[must_use]
    pub fn pending_entry_value_decision(&self) -> Option<MagicOutcome> {
        pending(self, self.in_flight.as_ref()?)
    }

    /// Resolve the human-readable vocabulary of a currently offered card-type
    /// or listed entry choice without exposing catalog ordinals as
    /// source-language terms.
    #[must_use]
    pub fn pending_named_modes(&self, decision: DecisionId) -> Option<Vec<(ModeId, String)>> {
        let cursor = self.in_flight.as_ref()?;
        let kind = current_kind(self, cursor).filter(|_| cursor.decision == decision)?;
        match kind {
            EntryValueKind::CardType => Some(card_type::options(self)),
            EntryValueKind::Listed(
                list @ (ListedTypes::SpellCardTypes
                | ListedTypes::NoncreatureSpellCardTypes
                | ListedTypes::NoncreatureCardTypes
                | ListedTypes::IslandOrSwamp
                | ListedTypes::BlackOrRed),
            ) => Some(listed_type::options(self, list)),
            EntryValueKind::Opponent
            | EntryValueKind::LookedAtOpponent
            | EntryValueKind::Player
            | EntryValueKind::Color
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen
            | EntryValueKind::BasicLandType
            | EntryValueKind::CreatureType
            | EntryValueKind::Listed(ListedTypes::Tribes)
            | EntryValueKind::AnchorWords { .. }
            | EntryValueKind::CardName(_)
            | EntryValueKind::ControllingOpponent
            | EntryValueKind::Parity
            | EntryValueKind::OtherCreature => None,
        }
    }
}

/// Mode 1 is "odd" and mode 2 is "even", the printed order.
fn parity_answer(modes: &[ModeId]) -> Option<TypedValue> {
    let remainder = if modes == [ModeId(1)] {
        1
    } else if modes == [ModeId(2)] {
        0
    } else {
        return None;
    };
    Some(TypedValue::Integer(crate::state::GameInt::new(
        crate::state::CHOSEN_EVEN_WORD + remainder,
    )))
}

/// Mode 1 is the first printed word and mode 2 the second.
fn anchor_answer(
    first: vizier_rules::AnchorWord,
    second: vizier_rules::AnchorWord,
    modes: &[ModeId],
) -> Option<TypedValue> {
    let word = match modes {
        [ModeId(1)] => first,
        [ModeId(2)] => second,
        _ => return None,
    };
    Some(TypedValue::Integer(crate::state::GameInt::new(i64::from(
        word.tag(),
    ))))
}

pub(super) fn color_modes_for(kind: EntryValueKind) -> Vec<ModeId> {
    color_modes()
        .into_iter()
        .filter(|mode| kind.excluded_color_index() != Some((mode.0 - 1) as usize))
        .collect()
}

pub(super) fn color_modes() -> Vec<ModeId> {
    (1..=5).map(ModeId).collect()
}

pub(super) fn stored_values(
    engine: &MagicEngine,
    choices: &[EntryValueChoice],
    chosen: Vec<Option<TypedValue>>,
    mut designations: Vec<DesignationState>,
) -> Result<Vec<DesignationState>, EngineFault> {
    let mut next_id = designations
        .iter()
        .map(|value| value.id.0.checked_add(1))
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineFault::ProgramEvaluation)?
        .into_iter()
        .max()
        .unwrap_or(engine.state.next_transaction.0);
    let (
        mut opponent_slot,
        mut color_slot,
        mut land_type_slot,
        mut creature_type_slot,
        mut card_type_slot,
        mut word_slot,
        mut name_slot,
        mut object_slot,
    ) = (0, 0, 0, 0, 0, 0, 0, 0);
    let mut payment_slot = 0;
    for (choice, value) in choices.iter().zip(chosen) {
        // The commit reads the copy, its host and its profile from the answer
        // itself.
        if matches!(
            choice,
            EntryValueChoice::CopySource
                | EntryValueChoice::CopyHost
                | EntryValueChoice::Profile(_)
        ) {
            continue;
        }
        if let EntryValueChoice::Stored(stored) = choice {
            if let Some(value) = value {
                designations.push(DesignationState {
                    id: DesignationOccurrenceId(next_id),
                    kind: crate::state::CHOSEN_INTEGER_DESIGNATION,
                    slot: stored.slot,
                    value: value.clone(),
                    source: RulesSource::Rule(RuleTag(48)),
                    created_at: engine.state.next_timestamp,
                    duration: Duration::Permanent,
                });
                next_id = next_id
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?;
            }
            continue;
        }
        if let EntryValueChoice::Payment(payment) = choice {
            if let Some(value) = value {
                let mut record =
                    super::entry_payment::accepted(engine, payment, payment_slot, value);
                record.id = DesignationOccurrenceId(next_id);
                designations.push(record);
                next_id = next_id
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?;
            }
            payment_slot += 1;
            continue;
        }
        let domain = choice.kind().ok_or(EngineFault::ProgramEvaluation)?;
        // The commit reads the new controller from the answer itself. A hand
        // was looked at as the answer came, and nothing reads that player.
        if matches!(
            domain,
            EntryValueKind::ControllingOpponent | EntryValueKind::LookedAtOpponent
        ) {
            continue;
        }
        let rule = if matches!(choice, EntryValueChoice::ColorPair { .. }) {
            super::chosen_color_mana::PAIR_RULE
        } else if domain == EntryValueKind::BasicLandType {
            RuleTag(47)
        } else {
            RuleTag(48)
        };
        let (kind, slot) = match domain {
            EntryValueKind::Opponent
            | EntryValueKind::Player
            | EntryValueKind::ControllingOpponent
            | EntryValueKind::LookedAtOpponent => (CHOSEN_PLAYER_DESIGNATION, &mut opponent_slot),
            EntryValueKind::AnchorWords { .. } | EntryValueKind::Parity => {
                (crate::state::CHOSEN_ANCHOR_WORD_DESIGNATION, &mut word_slot)
            }
            EntryValueKind::Color
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen
            | EntryValueKind::Listed(ListedTypes::BlackOrRed) => {
                (CHOSEN_COLOR_DESIGNATION, &mut color_slot)
            }
            EntryValueKind::CreatureType | EntryValueKind::Listed(ListedTypes::Tribes) => (
                crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION,
                &mut creature_type_slot,
            ),
            EntryValueKind::CardType
            | EntryValueKind::Listed(
                ListedTypes::SpellCardTypes
                | ListedTypes::NoncreatureSpellCardTypes
                | ListedTypes::NoncreatureCardTypes,
            ) => (CHOSEN_CARD_TYPE_DESIGNATION, &mut card_type_slot),
            EntryValueKind::CardName(_) => (CHOSEN_CARD_NAME_DESIGNATION, &mut name_slot),
            EntryValueKind::OtherCreature => {
                (crate::state::CHOSEN_OBJECT_DESIGNATION, &mut object_slot)
            }
            EntryValueKind::BasicLandType | EntryValueKind::Listed(ListedTypes::IslandOrSwamp) => {
                (CHOSEN_BASIC_LAND_TYPE_DESIGNATION, &mut land_type_slot)
            }
        };
        if let Some(value) = value {
            designations.push(DesignationState {
                id: DesignationOccurrenceId(next_id),
                kind,
                slot: *slot,
                value,
                source: RulesSource::Rule(rule),
                created_at: engine.state.next_timestamp,
                duration: Duration::Permanent,
            });
            next_id = next_id
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        *slot += 1;
    }
    Ok(designations)
}

/// A second entry decision remains part of the command that started resolution.
pub(super) fn retain_origin(engine: &mut MagicEngine, previous: Option<&InFlightAction>) -> bool {
    if let Some(next) = engine.in_flight.as_mut()
        && matches!(next.stage, InFlightStage::EntryValues(_))
        && let Some(previous) = previous
    {
        next.meta = MagicCommandMeta {
            base_revision: next.meta.base_revision,
            ..previous.meta
        };
        next.refresh_hash();
        true
    } else {
        false
    }
}
