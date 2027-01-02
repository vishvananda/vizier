//! Legal land and spell faces of an exact card offered during resolution.
use super::{can_play_land, draw_cast, draw_cast::CastFace, play_land};
use crate::game::command::{faulted, rejected};
use crate::game::evaluator::{PredicateInput, QualityValue, RuntimeQueries};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{EvaluationRequest, ModeId, ObjectReference, OfferCast, StackChoices};
use vizier_content_magic::{CardDefId, ExpansionCode, FaceDefId};
use vizier_core::{ObjectId, PlayerId, StateRevision};
use vizier_rules::{FaceTypes, ObjectPredicate, ObjectQuality, SharedQuality};

const FRONT: ModeId = ModeId(264_001);
const BACK: ModeId = ModeId(264_002);

pub(in crate::game) const LAND_FACE_MODES: [ModeId; 2] = [FRONT, BACK];

pub(in crate::game) fn public_mode_ids(modes: &[ModeId]) -> bool {
    modes == LAND_FACE_MODES
}

pub(in crate::game) fn public_land_forms(pack: &crate::CardPack, card: CardDefId) -> bool {
    pack.is_land(card)
        && pack
            .modal_back_face(card)
            .is_some_and(|face| pack.is_land_face(face))
}

pub(in crate::game) fn only_land_forms(pack: &crate::CardPack, card: CardDefId) -> bool {
    pack.is_land(card)
        && pack
            .modal_back_face(card)
            .is_none_or(|face| pack.is_land_face(face))
        && crate::game::adventure_layout::spell_face(pack, card).is_none()
        && pack.split_halves(card).is_none()
}

#[derive(Clone, Copy)]
enum Play {
    Land(Option<FaceDefId>),
    Spell(CastFace),
}

fn select(cursor: &mut InFlightAction, card: ObjectId) -> Option<()> {
    let EvaluationRequest::DrawCast(request) = cursor.evaluation.as_mut()?.requests.front_mut()?
    else {
        return None;
    };
    request.selected = Some(card);
    Some(())
}

fn spell_view(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> Option<MagicEngine> {
    if !crate::game::spell_casting_prohibition::allowed(engine.rules_query())
        || !crate::game::spell_casting_prohibition::within_spell_limit(engine, player)
    {
        return None;
    }
    let mut view = engine.clone();
    select(view.in_flight.as_mut()?, card)?;
    Some(view)
}

fn forms(engine: &MagicEngine, definition: CardDefId, transformed: bool) -> [Option<Play>; 2] {
    // A card that is cast transformed has only its back face, which a card
    // without one does not have (rule 310.12b).
    if transformed {
        let back = engine
            .pack
            .is_battle_card(definition)
            .then(|| engine.pack.cast_back_face(definition))
            .flatten();
        return [None, back.map(|_| Play::Spell(CastFace::ModalBack))];
    }
    if let Some(halves) = engine.pack.split_halves(definition) {
        // Fuse grants the combined cast only from hand. The face offer still
        // checks restrictions such as Aftermath separately for each half.
        return halves.map(|face| Some(Play::Spell(CastFace::Split(face))));
    }
    let front = if engine.pack.is_land(definition) {
        Play::Land(None)
    } else {
        Play::Spell(CastFace::Front)
    };
    let back = engine
        .pack
        .modal_back_face(definition)
        .map(|face| {
            if engine.pack.is_land_face(face) {
                Play::Land(Some(face))
            } else {
                Play::Spell(CastFace::ModalBack)
            }
        })
        .or_else(|| {
            crate::game::adventure_layout::spell_face(&engine.pack, definition)
                .map(|_| Play::Spell(CastFace::Adventure))
        });
    [Some(front), back]
}

fn can_cast(
    view: &mut MagicEngine,
    player: PlayerId,
    card: ObjectId,
    prohibited: &[ExpansionCode],
    face: CastFace,
) -> bool {
    let mut preview = view.in_flight.clone().expect("selected exile receipt");
    preview.subject = face.subject(card);
    preview.meta.player = player;
    if matches!(face, CastFace::Adventure | CastFace::Split(_))
        && face.prepare(&mut preview, card).is_err()
    {
        return false;
    }
    let previous = view.in_flight.replace(preview);
    let can_cast = view.can_offer_cast_subject_with(player, card, prohibited, face.back());
    view.in_flight = previous;
    can_cast
}

fn name_was_cast(engine: &MagicEngine, face: FaceDefId) -> bool {
    engine.pack.catalog().face(face).is_some_and(|face| {
        crate::game::filtered_history::name_cast_this_turn(engine.rules_query(), face.name)
    })
}

/// A resumed announcement must still have a legal name. While the player
/// is choosing a face, `expected` validates the complete list of options.
pub(in crate::game::resolution_evaluation) fn selected_name_was_cast(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> bool {
    if let InFlightStage::Modes { modes, .. } = &cursor.stage
        && context(engine, cursor.subject, cursor.decision_player, modes).is_some()
    {
        return true;
    }
    let card = cursor.subject.object();
    let face = if matches!(cursor.subject, InFlightSubject::CastBack(_)) {
        engine
            .card_definition(card)
            .and_then(|definition| engine.pack.cast_back_face(definition))
    } else if engine.chose_adventure_face(card) {
        engine
            .card_definition(card)
            .and_then(|id| crate::game::adventure_layout::spell_face(&engine.pack, id))
    } else {
        engine.selected_spell_face(card)
    };
    face.is_some_and(|face| name_was_cast(engine, face))
}

/// Whether the spell that this face would be satisfies the conditions of the
/// offer (rule 601.3e). X is zero in a mana value here (rule 107.3b).
fn accepts(
    engine: &MagicEngine,
    definition: CardDefId,
    face: CastFace,
    offer: Option<&OfferCast>,
) -> bool {
    let Some(offer) = offer else {
        return true;
    };
    let pack = &engine.pack;
    let face = match face {
        CastFace::Front => pack.default_face(definition).map(|face| face.id),
        CastFace::ModalBack => pack.cast_back_face(definition),
        CastFace::Adventure => crate::game::adventure_layout::spell_face(pack, definition),
        CastFace::Split(face) => Some(face),
    };
    let terms = offer.face;
    // Only a card with a printed suspend cost can pay one. "Suspend X" is
    // refused: the cast would have to announce the X.
    let suspend = offer
        .terms
        .parts
        .has(vizier_rules::OfferedPart::SuspendCost);
    face.is_some_and(|face| {
        if terms.name_cast_this_turn && !name_was_cast(engine, face) {
            return false;
        }
        if suspend
            && pack
                .catalog()
                .face(face)
                .and_then(|face| face.suspend)
                .is_none_or(|suspend| suspend.time_counters == 0)
        {
            return false;
        }
        let holds = |predicate: ObjectPredicate, inputs: &[PredicateInput<'_>]| {
            crate::game::cost_spell_filter::offered_face_holds(pack, face, &predicate, inputs)
        };
        let subtype = || {
            offer.subtype.as_deref().map(|subtype| {
                holds(
                    ObjectPredicate::Subtype(0),
                    &[PredicateInput::SubtypeName(subtype)],
                )
            })
        };
        offered_types_hold(pack, face, terms, subtype)
            && offer
                .shares_card_type
                .as_ref()
                .is_none_or(|object| shares_a_card_type(engine, face, object))
            && (!terms.nonlegendary
                || !holds(
                    ObjectPredicate::Supertype(
                        vizier_content_magic::Supertype::Legendary.runtime_tag(),
                    ),
                    &[],
                ))
            && (terms.colors == 0
                || crate::game::cost_spell_filter::offered_face_holds(
                    pack,
                    face,
                    &ObjectPredicate::Colors(terms.colors),
                    &[],
                ))
            && (terms.minimum_value == 0
                || pack
                    .mana_value(face, &std::collections::BTreeMap::new())
                    .is_some_and(|value| value.get() >= i64::from(terms.minimum_value)))
            && offer.maximum_mana_value.is_none_or(|maximum| {
                pack.mana_value(face, &std::collections::BTreeMap::new())
                    .is_some_and(|value| {
                        value.get() == maximum || !terms.exact_value && value.get() < maximum
                    })
            })
    })
}

/// Whether the face has a card type of the object, which can be Kindred
/// (rules 205.2a, 308.1 and 608.2h). Work: the card types of both.
fn shares_a_card_type(engine: &MagicEngine, face: FaceDefId, object: &ObjectReference) -> bool {
    let Some(face) = engine.pack.catalog().face(face) else {
        return false;
    };
    engine
        .rules_query()
        .object_shared_values(object, SharedQuality::Of(ObjectQuality::CardType))
        .unwrap_or_default()
        .iter()
        .any(|value| {
            matches!(value, QualityValue::CardType(kind)
                if face.type_line.card_types.contains(kind))
        })
}

/// The card types and the subtype of the offered face, joined as the offer
/// states. `subtype` is absent when the offer states none.
fn offered_types_hold(
    pack: &crate::CardPack,
    face: vizier_content_magic::FaceDefId,
    terms: vizier_rules::OfferFace,
    subtype: impl Fn() -> Option<bool>,
) -> bool {
    let has = |types| crate::game::cost_spell_filter::face_has_card_type(pack, face, types);
    let excluded = terms.excluded_types != 0 && has(terms.excluded_types);
    match terms.types {
        FaceTypes::OneOf => {
            !excluded
                && (terms.card_types == 0 || has(terms.card_types))
                && subtype().unwrap_or(true)
        }
        FaceTypes::SubtypeOrEvery => {
            let every = !excluded
                && (0..u8::BITS)
                    .map(|bit| 1_u8 << bit)
                    .filter(|bit| terms.card_types & bit != 0)
                    .all(has);
            every || subtype().unwrap_or(false)
        }
    }
}

fn options(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> Vec<(ModeId, Play)> {
    let Some(definition) = engine.card_definition(card) else {
        return Vec::new();
    };
    let request = draw_cast::instruction(engine);
    let offer = request.and_then(|request| request.offer.as_ref());
    let lands = request.is_some_and(draw_cast::plays_lands);
    let mut casting = None;
    [FRONT, BACK]
        .into_iter()
        .zip(forms(
            engine,
            definition,
            offer.is_some_and(|offer| offer.face.transformed),
        ))
        .filter_map(|(mode, play)| {
            let play = play?;
            let permitted = match play {
                // Only an offer to play can put a land onto the battlefield.
                Play::Land(face) => lands && can_play_land(engine, player, card, face),
                Play::Spell(face) if !accepts(engine, definition, face, offer) => false,
                Play::Spell(face) => casting
                    .get_or_insert_with(|| {
                        let view = spell_view(engine, player, card)?;
                        let restrictions = view.prohibited_original_expansions().ok()?;
                        Some((view, restrictions))
                    })
                    .as_mut()
                    .is_some_and(|(view, prohibited)| {
                        can_cast(view, player, card, prohibited, face)
                    }),
            };
            permitted.then_some((mode, play))
        })
        .collect()
}

pub(in crate::game::resolution_evaluation) fn can_play(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
) -> bool {
    !options(engine, player, card).is_empty()
}

/// Whether the player can cast the card with no mana ability: each cost of one
/// form is paid without mana or from the pool.
pub(in crate::game::resolution_evaluation) fn can_cast_from_pool(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
) -> bool {
    options(engine, player, card).into_iter().any(|(_, play)| {
        let Play::Spell(face) = play else {
            return false;
        };
        let Some(mut view) = spell_view(engine, player, card) else {
            return false;
        };
        let Some(mut preview) = view.in_flight.clone() else {
            return false;
        };
        preview.subject = face.subject(card);
        preview.meta.player = player;
        if matches!(face, CastFace::Adventure | CastFace::Split(_))
            && face.prepare(&mut preview, card).is_err()
        {
            return false;
        }
        view.in_flight = Some(preview);
        let subject = face.subject(card);
        view.requirements_options_with_static_modifiers(subject, &StackChoices::default())
            .is_some_and(|options| {
                options.iter().any(|(requirements, _)| {
                    view.subject_pool_can_pay_requirements(player, subject, requirements)
                })
            })
    })
}

pub(in crate::game::resolution_evaluation) fn choose_card(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    parent: ObjectId,
    card: ObjectId,
) -> MagicOutcome {
    let Some(player) = draw_cast::request_player(engine) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let modes = options(engine, player, card);
    match modes.as_slice() {
        [] => rejected(CommandRejection::IllegalObjectDecision),
        [(_, play)] => announce(engine, meta, parent, card, *play),
        _ => {
            let Some(previous) = engine.in_flight.as_ref() else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            let Some(revision) = previous.decision_revision.0.checked_add(1) else {
                return faulted(EngineFault::DecisionRevisionOverflow);
            };
            let mut cursor = match InFlightAction::for_subject_modes_with_player(
                &engine.state,
                previous.meta,
                InFlightSubject::Cast(card),
                player,
                1,
                1,
                modes.iter().map(|(mode, _)| *mode).collect(),
            ) {
                Ok(cursor) => cursor,
                Err(error) => return faulted(error),
            };
            cursor.evaluation.clone_from(&previous.evaluation);
            if select(&mut cursor, card).is_none() {
                return faulted(EngineFault::InvalidInFlightCursor);
            }
            cursor.decision_revision = StateRevision(revision);
            cursor.refresh_hash();
            engine.in_flight = Some(cursor);
            engine.pending_mode_decision().map_or_else(
                || faulted(EngineFault::DecisionRouting),
                MagicOutcome::SuspendedModes,
            )
        }
    }
}

fn announce(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    parent: ObjectId,
    card: ObjectId,
    play: Play,
) -> MagicOutcome {
    match play {
        Play::Land(face) => play_land(engine, meta, parent, card, face),
        Play::Spell(face) => draw_cast::begin_selected_cast(engine, meta, card, face),
    }
}

pub(in crate::game) fn context(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
    modes: &[ModeId],
) -> Option<ObjectId> {
    let InFlightSubject::Cast(card) = subject else {
        return None;
    };
    if !modes.iter().any(|mode| [FRONT, BACK].contains(mode)) || !draw_cast::chooses_face(engine) {
        return None;
    }
    draw_cast::cast_context(engine, card, player)
}

pub(in crate::game) fn expected(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<Vec<ModeId>> {
    let InFlightStage::Modes { modes, gift, .. } = &cursor.stage else {
        return None;
    };
    context(engine, cursor.subject, cursor.decision_player, modes)?;
    let legal = options(engine, cursor.decision_player, cursor.subject.object());
    Some(
        if legal.len() == 2
            && *gift == crate::state::GiftPromise::Unannounced
            && cursor.cast_face.is_none()
            && cursor.cast_choices == StackChoices::default()
        {
            legal.into_iter().map(|(mode, _)| mode).collect()
        } else {
            Vec::new()
        },
    )
}

pub(in crate::game) fn labels(
    engine: &MagicEngine,
    card: ObjectId,
    modes: &[ModeId],
) -> std::collections::BTreeMap<u32, String> {
    engine
        .card_definition(card)
        .and_then(|id| engine.pack.catalog().card(id))
        .into_iter()
        .flat_map(|card| {
            modes.iter().filter_map(|mode| {
                let face = engine
                    .pack
                    .catalog()
                    .face(*card.faces.get(usize::from(*mode == BACK))?)?;
                let name = engine.pack.catalog().registries.card_names.get(face.name)?;
                Some((mode.0, name.external_id.clone()))
            })
        })
        .collect()
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    selections: &[ModeId],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    let parent = context(engine, cursor.subject, cursor.decision_player, modes)?;
    let card = cursor.subject.object();
    let legal = options(engine, cursor.decision_player, card);
    let [choice] = selections else {
        return Some(rejected(CommandRejection::IllegalModeDecision));
    };
    if legal.len() != 2 || !legal.iter().map(|(mode, _)| mode).eq(modes) {
        return Some(rejected(CommandRejection::IllegalModeDecision));
    }
    let Some((_, play)) = legal.into_iter().find(|(mode, _)| mode == choice) else {
        return Some(rejected(CommandRejection::IllegalModeDecision));
    };
    let before = cursor.clone();
    let outcome = announce(engine, before.meta, parent, card, play);
    if outcome.refused() {
        engine.in_flight = Some(before);
    }
    Some(outcome)
}
