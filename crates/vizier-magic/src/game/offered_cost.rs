//! A player may choose one alternative cost for a spell (rules 118.9,
//! 118.9a and 601.2b). The election includes collect evidence, escape and
//! flashback granted to a graveyard card (rules 702.138 and 702.34), and
//! prices offered by static or resolving abilities. Printed and keyword
//! alternatives follow the choice of the mana cost.
//! An activation with an offer of {0} for its keyword cost asks the same
//! decision, with the one offer that `keyword_offer` names.
//!
//! Each election checks the player's static offers and scans only records
//! waiting for a spell. A cast with no effects bypasses the latter lookup.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, FaceDefId, OfferedByValue, OfferedFrom, SpellCostOffer,
    SpellCostPayer, decode_contributed_spell_cost_offer, decode_spell_cost_offer, offer_bound,
};
use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::graveyard_spell_permission::{GrantKey, spent};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::play_permission::timed::{self, Waiver};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    collect_evidence_cast,
};
use crate::state::{
    Color, GameInt, ManaRequirement, ModeId, ObjectReference, ObjectRole, RuleTag, RulesSource,
    StackChoices, VariableId, ZoneKind,
};

/// How a spell that was cast for an offered cost records its cast.
pub(super) const CAST_TAG: RuleTag = RuleTag(70_160);
/// The election of the mana cost, and of the collect-evidence cost.
const PRINTED: ModeId = collect_evidence_cast::MODES[0];
const EVIDENCE: ModeId = collect_evidence_cast::MODES[1];
/// The election of a rule of a resolution that waives the mana cost.
const FREE_RULE: ModeId = ModeId(701_593);
/// An alternative cost that a resolution offered to the next spell.
const LIFE_BY_VALUE: ModeId = ModeId(701_594);
/// The first offered cost. The others follow in the order of the list.
const FIRST_OFFER: u32 = 701_600;
/// The first permission that the caster can name. The others follow.
const FIRST_PERMISSION: u32 = 701_700;

impl MagicEngine {
    /// The elected cost fixes X before targets. A cast with no mana to pay
    /// can commit as soon as those targets are chosen.
    #[must_use]
    pub fn pending_offered_cast_x(&self, player: PlayerId) -> Option<i64> {
        let cursor = self.in_flight.as_ref()?;
        if cursor.decision_player != player
            || !matches!(
                cursor.subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            )
        {
            return None;
        }
        let (InFlightStage::Targets { choices, .. } | InFlightStage::Payment(choices)) =
            &cursor.stage
        else {
            return None;
        };
        choices.offered?;
        choices
            .variables
            .get(&VariableId(0))
            .map(|value| value.get())
    }
}

/// The permanent or graveyard card offering the cost, and its ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Offer {
    pub source: ObjectId,
    pub ability: AbilityDefId,
}

fn offer_of<'a>(
    engine: &'a MagicEngine,
    ability: &AbilityDefinition,
) -> Option<SpellCostOffer<'a>> {
    let catalog = engine.pack.catalog();
    ability
        .programs
        .continuous
        .iter()
        .filter_map(|id| catalog.program(*id))
        .find_map(decode_spell_cost_offer)
}

/// `offer_of`, and the offer of a rule that a resolution of `ability` gave.
/// The permanent that has the resolving ability offers nothing itself.
fn stated_offer<'a>(
    engine: &'a MagicEngine,
    ability: &AbilityDefinition,
) -> Option<SpellCostOffer<'a>> {
    offer_of(engine, ability).or_else(|| {
        let catalog = engine.pack.catalog();
        ability
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .find_map(decode_contributed_spell_cost_offer)
    })
}

/// The offers of the emblems of `player` (rule 114.4) and of the rules that
/// resolutions gave them.
fn offered_without_permanent(engine: &MagicEngine, player: PlayerId) -> Vec<Offer> {
    let query = engine.rules_query();
    let pack: &crate::CardPack = &engine.pack;
    let mut offers = Vec::new();
    for emblem in super::triggers::step_sources::command_zone(query) {
        let Some((controller, definition)) = super::variant_deck::command_source(query, emblem)
        else {
            continue;
        };
        if controller != player {
            continue;
        }
        offers.extend(
            pack.default_face(definition)
                .into_iter()
                .flat_map(|face| face.abilities.iter())
                .filter_map(|id| pack.catalog().ability(*id))
                .filter(|ability| offer_of(engine, ability).is_some())
                .map(|ability| Offer {
                    source: emblem,
                    ability: ability.id,
                }),
        );
    }
    // The source names the cost in the history of its uses. It need not be
    // there, or have the ability (rule 611.2a).
    for (source, program) in super::player_rule_effect::cost_offers(query, player) {
        let source = match source {
            RulesSource::Object(source) => Some(source),
            // A resolution states its rule with an object as the source.
            RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => None,
        };
        // The effect of an ability names the ability; the cost is of the
        // source of that ability.
        let source = source.and_then(|source| {
            let stated = match query.reference_object(source).map(|row| &row.role) {
                Some(ObjectRole::StackAbility(ability)) => ability.source.clone(),
                Some(
                    ObjectRole::ZoneCard
                    | ObjectRole::Permanent(_)
                    | ObjectRole::Spell(_)
                    | ObjectRole::InherentAbility(_)
                    | ObjectRole::Emblem { .. },
                )
                | None => source.clone(),
            };
            match stated {
                ObjectReference::Live(object) => Some(object),
                ObjectReference::LastKnown(known) => {
                    query.last_known(known).map(|snapshot| snapshot.object.id)
                }
            }
        });
        // The creation of the effect faults where the pack names no ability.
        let ability = pack.runtime_index.offering(program);
        offers.extend(
            source
                .zip(ability)
                .map(|(source, ability)| Offer { source, ability }),
        );
    }
    offers
}

/// Whether `ability` offers a cost once each turn, with the program that
/// records the use.
pub(super) fn limited_program(
    pack: &crate::CardPack,
    ability: AbilityDefId,
) -> Option<vizier_content_magic::ProgramId> {
    let catalog = pack.catalog();
    catalog
        .ability(ability)?
        .programs
        .continuous
        .iter()
        .copied()
        .find(|id| {
            catalog
                .program(*id)
                .and_then(decode_spell_cost_offer)
                .is_some_and(|offer| offer.once_each_turn)
        })
}

/// The offers of the permanents that `player` controls.
fn offered_by(engine: &MagicEngine, player: PlayerId) -> Vec<Offer> {
    let catalog = engine.pack.catalog();
    let candidates =
        engine.static_ability_source_candidates(|ability| offer_of(engine, ability).is_some());
    let mut offers = Vec::new();
    for source in candidates.sources {
        let Ok(current) = engine.current_characteristics(source) else {
            continue;
        };
        if current.controller != Some(player) {
            continue;
        }
        offers.extend(
            current
                .abilities
                .into_iter()
                .filter(|id| {
                    catalog
                        .ability(*id)
                        .is_some_and(|ability| offer_of(engine, ability).is_some())
                })
                .map(|ability| Offer { source, ability }),
        );
    }
    offers.extend(offered_without_permanent(engine, player));
    offers.sort_unstable();
    offers.dedup();
    offers
}

/// Whether the offered cost that `choices` name is for a spell of `face`.
/// True where they name no offered cost.
pub(super) fn takes_face(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    choices: &StackChoices,
    face: FaceDefId,
) -> bool {
    let Some(ability) = cost_of(&engine.pack, choices) else {
        return true;
    };
    if super::combat_cost_grant::stated(&engine.pack, ability).is_some() {
        return super::combat_cost_grant::payment(
            engine,
            player,
            InFlightSubject::Cast(object),
            choices,
            Some(face),
        )
        .is_some();
    }
    let Some(source) = source_of(engine, player, ability) else {
        return true;
    };
    applies_to(
        engine,
        player,
        InFlightSubject::Cast(object),
        choices,
        Offer { source, ability },
        Some(face),
    )
}

/// Whether the spell, as it is announced with `choices`, can take this offer.
/// A card with an Adventure whose face is not chosen yet can take it when the
/// spell of either face can (rules 601.3e and 715.3b).
fn applies(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    offer: Offer,
) -> bool {
    let object = subject.object();
    let adventure = (matches!(subject, InFlightSubject::Cast(_))
        && !engine.chose_adventure_face(object)
        && (super::adventure_layout::is_hand_cast_choice(engine, object, player)
            || super::adventure_layout::is_granted_adventure(engine, object, player)))
    .then(|| engine.card_definition(object))
    .flatten();
    let Some(definition) = adventure else {
        return applies_to(engine, player, subject, choices, offer, None);
    };
    // The main face of a land with a spell face is never cast.
    (!engine.pack.is_land(definition) && applies_to(engine, player, subject, choices, offer, None))
        || super::adventure_layout::spell_face(&engine.pack, definition)
            .is_some_and(|face| applies_to(engine, player, subject, choices, offer, Some(face)))
}

/// `applies` for the spell of `face`, or of the face that the announcement
/// shows.
fn applies_to(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    offer: Offer,
    face: Option<FaceDefId>,
) -> bool {
    let catalog = engine.pack.catalog();
    let Some(stated) = catalog
        .ability(offer.ability)
        .and_then(|ability| stated_offer(engine, ability))
    else {
        return false;
    };
    let query = engine.rules_query();
    let object = subject.object();
    let Some(card) = query.object(object) else {
        return false;
    };
    let from_hand = query
        .owner(object)
        .is_some_and(|owner| card.location == query.location(ZoneKind::Hand, Some(owner)));
    let in_zone = match stated.from {
        OfferedFrom::Any => true,
        OfferedFrom::Hand => from_hand,
        OfferedFrom::Exile => card.location == query.location(ZoneKind::Exile, None),
    };
    if !in_zone
        || stated.own_turn && engine.active_player() != Some(player)
        || stated.once_each_turn
            && spent(
                query,
                GrantKey {
                    source: offer.source,
                    ability: offer.ability,
                    player,
                },
            )
    {
        return false;
    }
    // The number is computed now, not when the permanent entered.
    let number = if stated.computed {
        let Some(number) = computed_bound(engine, player, offer) else {
            return false;
        };
        Some(number)
    } else {
        None
    };
    let Ok(characteristics) = engine.current_characteristics(object) else {
        return false;
    };
    super::cost_spell_filter::matches_face(
        engine,
        subject,
        (&characteristics, face),
        &super::cost_spell_filter::Filter {
            source: offer.source,
            // The rule of a resolution is listed only for its fixed player,
            // and its source need not be there (rule 611.2a).
            payer: if catalog
                .ability(offer.ability)
                .is_some_and(|ability| offer_of(engine, ability).is_some())
            {
                SpellCostPayer::SourceController
            } else {
                SpellCostPayer::Any
            },
            predicate: stated.predicate,
            words: stated.words,
            bound: &[],
            number,
        },
        Some(player),
        choices,
    )
}

/// The number that the offer compares with, read from its source.
fn computed_bound(engine: &MagicEngine, player: PlayerId, offer: Offer) -> Option<i64> {
    let catalog = engine.pack.catalog();
    let (program, register) = catalog
        .ability(offer.ability)?
        .programs
        .continuous
        .iter()
        .filter_map(|id| catalog.program(*id))
        .find_map(offer_bound)?;
    super::condition_program::count_inline(
        &engine.pack,
        &engine.state,
        &engine.characteristic_rules,
        &program,
        register,
        offer.source,
        player,
    )
    .ok()
}

/// The choices of a spell that takes an offered cost. Its X is zero (rule
/// 107.3b): no offered cost has an X.
fn choices_of(
    engine: &MagicEngine,
    subject: InFlightSubject,
    ability: AbilityDefId,
) -> StackChoices {
    let mut choices = StackChoices {
        offered: Some(ability),
        ..StackChoices::default()
    };
    if engine.subject_has_variable_cost(subject) {
        choices.variables.insert(VariableId(0), GameInt::ZERO);
    }
    choices
}

/// A waiting effect prices a spell the player may already cast. It does
/// not permit a new origin, replace a mandatory price or change timing.
fn waiting_choices(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<StackChoices> {
    if engine.state.effects().is_empty() {
        return None;
    }
    let ability = super::spell_change::life_offer(engine.rules_query(), player)?;
    let object = subject.object();
    let back = matches!(subject, InFlightSubject::CastBack(_));
    let face = super::play_permission::announced_face(engine, object, back)?;
    if engine.pack.is_land_face(face)
        || !engine.may_cast_at_an_alternative_cost(player, object)
        || super::delayed_free_cast::cast_context(engine, object, player).is_some()
        || super::cascade::is_free_cast(engine, object)
        || super::madness::cast_source(engine, object, player).is_some()
        || super::miracle::cast_source(engine, object, player).is_some()
        || super::play_grant::life_price(engine, subject).is_some()
    {
        return None;
    }
    let waiver = timed::waiver(engine, player, object, back);
    if matches!(waiver, Some(Waiver::Only))
        || waiver.is_none() && super::play_grant::free_subject(engine, subject)
    {
        return None;
    }
    let mut choices = choices_of(engine, subject, ability);
    choices.waiver_declined = waiver.is_some() || declined(engine, object);
    if super::play_permission::price(engine, object, back, &choices).is_some()
        || !engine.additional_costs_have_completion(player, subject, &choices)
    {
        return None;
    }
    let life = super::cost_spell_filter::announced_mana_value(engine, subject, &choices)?;
    engine
        .can_pay_subject_life(player, u64::try_from(life.get()).ok()?, subject)
        .then_some(choices)
}

/// The offers that the announcement of this spell lists.
fn offers(engine: &MagicEngine, player: PlayerId, subject: InFlightSubject) -> Vec<Offer> {
    let back = matches!(subject, InFlightSubject::CastBack(_));
    let mut result = graveyard_offers(engine, player, subject);
    if !collect_evidence_cast::alternative_allowed(engine, subject.object(), player, back) {
        return result;
    }
    if engine.pack.runtime_index.grants_prowl || engine.pack.runtime_index.grants_freerunning {
        result.extend(
            super::combat_cost_grant::offers(engine, player, subject)
                .into_iter()
                .filter(|offer| {
                    let choices = choices_of(engine, subject, offer.ability);
                    engine.additional_costs_have_completion(player, subject, &choices)
                }),
        );
    }
    result.extend(offered_by(engine, player).into_iter().filter(|offer| {
        let choices = StackChoices {
            offered: Some(offer.ability),
            ..StackChoices::default()
        };
        applies(engine, player, subject, &choices, *offer)
            && engine.additional_costs_have_completion(player, subject, &choices)
    }));
    result
}

fn graveyard_offers(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<Offer> {
    let escape = super::escape::alternatives(engine, subject, player);
    let flashback = super::flashback::alternatives(engine, subject, player);
    escape
        .into_iter()
        .map(|(ability, _)| ability)
        .chain(flashback.into_iter().map(|(ability, _)| ability))
        .filter_map(|ability| {
            let choices = choices_of(engine, subject, ability);
            engine
                .additional_costs_have_completion(player, subject, &choices)
                .then(|| Offer {
                    source: subject.object(),
                    ability,
                })
        })
        .collect()
}

/// The offered cost that `choices` name. The choice of a play permission is
/// kept in the same place, and is no cost.
pub(super) fn cost_of(pack: &crate::CardPack, choices: &StackChoices) -> Option<AbilityDefId> {
    choices.offered.filter(|ability| {
        !super::play_rider::has(pack, *ability)
            && (!super::play_rider::is_permission(pack, *ability)
                || pack.catalog().ability(*ability).is_some_and(|ability| {
                    ability
                        .programs
                        .continuous
                        .iter()
                        .filter_map(|id| pack.catalog().program(*id))
                        .any(|program| decode_spell_cost_offer(program).is_some())
                }))
    })
}

/// The permissions that the player can name for this cast.
fn named_permissions(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<AbilityDefId> {
    let object = subject.object();
    let back = matches!(subject, InFlightSubject::CastBack(_));
    // Only a card of a graveyard or the top of a library has such a
    // permission.
    if engine.object_in_player_region(object, ZoneKind::Hand, player) {
        return Vec::new();
    }
    let Some(face) = super::play_permission::announced_face(engine, object, back) else {
        return Vec::new();
    };
    super::graveyard_spell_permission::permission_choices(
        engine,
        player,
        object,
        face,
        &StackChoices::default(),
    )
}

/// The election that the announcement of this spell asks, or `None` when the
/// mana cost is the only way that this list holds. A rule that waives the
/// cost is one entry, beside a permission that keeps it. Where the rule is the
/// only permission, the cast takes it, and no other cost applies (rule
/// 118.9a).
pub(super) fn election(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<Vec<ModeId>> {
    let back = matches!(subject, InFlightSubject::CastBack(_));
    // Where a choice between permissions is all that allows the cast, no other way is one.
    let named = named_permissions(engine, player, subject);
    let named_modes = (FIRST_PERMISSION..)
        .take(named.len())
        .map(ModeId)
        .collect::<Vec<_>>();
    if named.len() > 1
        && super::play_permission::announced_face(engine, subject.object(), back).is_some_and(
            |face| {
                super::graveyard_spell_permission::permission_choice_only(
                    engine,
                    player,
                    subject.object(),
                    face,
                    &StackChoices::default(),
                )
            },
        )
    {
        return Some(named_modes);
    }
    let mut modes = vec![PRINTED];
    match timed::waiver(engine, player, subject.object(), back) {
        Some(Waiver::Only) => return None,
        Some(Waiver::Choice) => modes.push(FREE_RULE),
        None => {}
    }
    if collect_evidence_cast::can_elect_face(engine, subject.object(), player, back) {
        modes.push(EVIDENCE);
    }
    if waiting_choices(engine, player, subject).is_some() {
        modes.push(LIFE_BY_VALUE);
    }
    let offered = u32::try_from(offers(engine, player, subject).len()).ok()?;
    modes.extend((0..offered).map(|index| ModeId(FIRST_OFFER + index)));
    modes.extend(named_modes);
    (modes.len() > 1).then_some(modes)
}

/// Whether a mode decision is this election.
pub(super) fn is_election(modes: &[ModeId]) -> bool {
    modes.len() > 1
        && modes
            .first()
            .is_some_and(|first| *first == PRINTED || first.0 == FIRST_PERMISSION)
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    modes: Vec<ModeId>,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    let cursor = match InFlightAction::for_subject_modes(&engine.state, meta, subject, 1, 1, modes)
    {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

/// The election that an activation with an offer of {0} asks.
pub(super) fn activation_election() -> Vec<ModeId> {
    vec![PRINTED, ModeId(FIRST_OFFER)]
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    if let InFlightSubject::ActivatedAbility(activation) = cursor.subject {
        let InFlightStage::Modes { modes, .. } = &cursor.stage else {
            return None;
        };
        return (*modes == activation_election()
            && super::keyword_offer::offer(engine, cursor.meta.player, activation).is_some())
        .then(|| (1, 1, activation_election()));
    }
    if !matches!(
        cursor.subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return None;
    }
    let InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    if !is_election(modes) {
        return None;
    }
    election(engine, cursor.meta.player, cursor.subject)
        .filter(|expected| expected == modes)
        .map(|expected| (1, 1, expected))
}

/// The label of one way to pay.
pub(super) fn label(engine: &MagicEngine, cursor: &InFlightAction, mode: ModeId) -> String {
    if mode == PRINTED {
        if let InFlightSubject::Cast(object) = cursor.subject
            && !super::escape::alternatives(engine, cursor.subject, cursor.meta.player).is_empty()
            && let Some(price) = super::escape::definition(engine, object, cursor.meta.player)
            && let Some(label) = super::escape::label(engine, &price)
        {
            return label;
        }
        if let InFlightSubject::Cast(object) = cursor.subject
            && !super::flashback::alternatives(engine, cursor.subject, cursor.meta.player)
                .is_empty()
            && let Some(price) = super::flashback::cost_id(engine, object, cursor.meta.player)
            && let Some(label) = super::flashback::label(engine, price)
        {
            return if super::flashback::face(engine, object).is_some() {
                format!("{label} (printed)")
            } else {
                label
            };
        }
        return "Pay mana cost".to_owned();
    }
    if mode == EVIDENCE {
        return "Collect evidence".to_owned();
    }
    if mode == LIFE_BY_VALUE {
        return "Pay life equal to the spell's mana value".to_owned();
    }
    if mode == FREE_RULE {
        return "Cast without paying its mana cost".to_owned();
    }
    if let Some(index) = mode.0.checked_sub(FIRST_PERMISSION) {
        return permission_label(engine, cursor, index);
    }
    if let Some(offer) = mode
        .0
        .checked_sub(FIRST_OFFER)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| {
            graveyard_offers(engine, cursor.meta.player, cursor.subject)
                .get(index)
                .copied()
        })
    {
        let choices = choices_of(engine, cursor.subject, offer.ability);
        if let Some(price) =
            super::escape::elected(engine, cursor.subject, cursor.meta.player, &choices)
            && let Some(label) = super::escape::label(engine, &price)
        {
            return label;
        }
        if let Some(price) =
            super::flashback::elected(engine, cursor.subject, cursor.meta.player, &choices)
            && let Some(label) = super::flashback::label(engine, price)
        {
            return label;
        }
    }
    let offer = if let InFlightSubject::ActivatedAbility(activation) = cursor.subject {
        super::keyword_offer::offer(engine, cursor.meta.player, activation).map(|offer| Offer {
            source: offer.source,
            ability: offer.ability,
        })
    } else {
        mode.0
            .checked_sub(FIRST_OFFER)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| {
                offers(engine, cursor.meta.player, cursor.subject)
                    .get(index)
                    .copied()
            })
    };
    if let Some(price) =
        offer.and_then(|offer| super::combat_cost_grant::stated(&engine.pack, offer.ability))
    {
        return price.label().to_owned();
    }
    offer
        .map(|offer| offer.source)
        .and_then(|source| engine.card_definition(source))
        .and_then(|definition| card_name(engine, definition))
        .map_or_else(
            || "Pay alternative cost".to_owned(),
            |name| format!("Pay alternative cost of {name}"),
        )
}

fn card_name(engine: &MagicEngine, definition: vizier_content_magic::CardDefId) -> Option<&str> {
    let face = engine.pack.default_face(definition)?;
    let name = engine.pack.catalog().registries.card_names.get(face.name)?;
    Some(&name.external_id)
}

/// The label of a chosen permission, by the card that states it.
fn permission_label(engine: &MagicEngine, cursor: &InFlightAction, index: u32) -> String {
    usize::try_from(index)
        .ok()
        .and_then(|index| {
            named_permissions(engine, cursor.meta.player, cursor.subject)
                .get(index)
                .copied()
        })
        .and_then(|ability| engine.pack.catalog().ability(ability))
        .and_then(|ability| {
            let vizier_content_magic::AbilityOwner::Face(face) = ability.owner else {
                return None;
            };
            let face = engine.pack.catalog().face(face)?;
            engine.pack.catalog().registries.card_names.get(face.name)
        })
        .map_or_else(
            || "Use this permission".to_owned(),
            |name| format!("Use the permission of {}", name.external_id),
        )
}

/// Whether the caster of `object` in the current announcement chose to pay
/// for a cast that a permission lets them make without paying.
pub(super) fn declined(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(cursor) = engine.in_flight.as_ref().filter(|cursor| {
        matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        ) && cursor.subject.object_opt() == Some(object)
    }) else {
        return false;
    };
    cursor.cast_choices.waiver_declined
        || matches!(
            &cursor.stage,
            InFlightStage::Payment(choices)
            | InFlightStage::Variables { choices, .. }
            | InFlightStage::Targets { choices, .. }
                if choices.waiver_declined
        )
}

/// Keep on the announcement of `object` that its caster pays.
fn decline(engine: &mut MagicEngine, object: ObjectId) {
    if let Some(cursor) = engine
        .in_flight
        .as_mut()
        .filter(|cursor| cursor.subject.object_opt() == Some(object))
    {
        cursor.cast_choices.waiver_declined = true;
        cursor.refresh_hash();
    }
}

/// Take the way to pay that the player chose. A choice beside the free rule
/// declines that rule, for the whole announcement.
pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    selections: &[ModeId],
) -> MagicOutcome {
    let declines = selections != [FREE_RULE]
        && engine.in_flight.as_ref().is_some_and(|cursor| {
            matches!(
                &cursor.stage,
                InFlightStage::Modes { modes, .. } if modes.contains(&FREE_RULE)
            )
        });
    if !declines {
        return take(engine, meta, subject, selections);
    }
    let original = engine.in_flight.clone();
    decline(engine, subject.object());
    let outcome = take(engine, meta, subject, selections);
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = original;
    } else {
        // A next step can open a mode decision of its own. The choices of
        // any other step already state it.
        if engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| matches!(cursor.stage, InFlightStage::Modes { .. }))
        {
            decline(engine, subject.object());
        }
    }
    outcome
}

fn take(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    selections: &[ModeId],
) -> MagicOutcome {
    let object = subject.object();
    let [selected] = selections else {
        return rejected(CommandRejection::IllegalModeDecision);
    };
    if let InFlightSubject::ActivatedAbility(activation) = subject {
        let offered = if *selected == PRINTED {
            None
        } else {
            let Some(offer) = super::keyword_offer::offer(engine, meta.player, activation) else {
                return rejected(CommandRejection::CannotPay);
            };
            Some(offer.ability)
        };
        return engine.announce_elected_activation(meta, activation, offered);
    }
    if *selected == PRINTED || *selected == FREE_RULE {
        return if matches!(subject, InFlightSubject::CastBack(_)) {
            engine.begin_cast_selected_face(meta, object, true, StackChoices::default(), false)
        } else {
            engine.begin_cast_without_offered_cost(meta, object)
        };
    }
    if *selected == LIFE_BY_VALUE {
        let Some(choices) = waiting_choices(engine, meta.player, subject) else {
            return rejected(CommandRejection::CannotPay);
        };
        return proceed(engine, meta, subject, choices);
    }
    if *selected == EVIDENCE {
        return collect_evidence_cast::choose_evidence(engine, meta, subject);
    }
    if let Some(index) = selected.0.checked_sub(FIRST_PERMISSION) {
        let Some(ability) = usize::try_from(index).ok().and_then(|index| {
            named_permissions(engine, meta.player, subject)
                .get(index)
                .copied()
        }) else {
            return rejected(CommandRejection::CannotPay);
        };
        let choices = StackChoices {
            offered: Some(ability),
            ..StackChoices::default()
        };
        if let Some(cursor) = engine.in_flight.as_mut() {
            cursor.cast_choices = choices.clone();
        }
        return proceed(engine, meta, subject, choices);
    }
    let Some(offer) = selected
        .0
        .checked_sub(FIRST_OFFER)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| offers(engine, meta.player, subject).get(index).copied())
    else {
        return rejected(CommandRejection::CannotPay);
    };
    let mut choices = choices_of(engine, subject, offer.ability);
    choices.waiver_declined = declined(engine, object);
    let flashback = super::flashback::elected(engine, subject, meta.player, &choices);
    if flashback.is_some_and(|cost| engine.pack.cost_contains_x(cost)) {
        // A grant at the card's own mana cost can include X (107.3a).
        choices.variables.clear();
    }
    if flashback.is_some()
        || super::escape::elected(engine, subject, meta.player, &choices).is_some()
    {
        // resume_cast_choices restores the unchanged election on refusal.
        return engine.resume_cast_choices(meta, object, choices);
    }
    if let Some(cursor) = engine.in_flight.as_mut() {
        cursor.cast_choices = choices.clone();
    }
    proceed(engine, meta, subject, choices)
}

/// Go on with the announcement after the way to pay is chosen.
pub(super) fn proceed(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: StackChoices,
) -> MagicOutcome {
    let object = subject.object();
    if matches!(subject, InFlightSubject::CastBack(_)) {
        return engine.begin_cast_selected_face(meta, object, true, choices, false);
    }
    if !super::adventure_layout::is_hand_cast_choice(engine, object, meta.player) {
        return engine.resume_cast_choices(meta, object, choices);
    }
    let mut cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        super::adventure_layout::face_modes(engine, meta.player, object, &choices),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    cursor.cast_choices = choices;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

/// The non-mana components that the offered cost adds to the spell's cost.
pub(super) fn added_costs<'a>(
    engine: &'a MagicEngine,
    choices: &StackChoices,
) -> &'a [vizier_content_magic::AdditionalCostDefinition] {
    cost_of(&engine.pack, choices)
        .and_then(|ability| engine.pack.catalog().ability(ability))
        // A resolving ability already paid its own costs before it offered
        // this alternative. Only a static offer can add its own parts.
        .filter(|ability| offer_of(engine, ability).is_some())
        .map_or(&[][..], |ability| ability.additional_costs.as_slice())
}

/// The offered cost that the current announcement took.
pub(super) fn elected(engine: &MagicEngine, object: ObjectId) -> Option<AbilityDefId> {
    let cursor = engine.in_flight.as_ref().filter(|cursor| {
        matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        ) && cursor.subject.object_opt() == Some(object)
    })?;
    if let InFlightStage::Payment(choices)
    | InFlightStage::Variables { choices, .. }
    | InFlightStage::Targets { choices, .. } = &cursor.stage
    {
        choices.offered
    } else {
        cursor.cast_choices.offered
    }
}

/// The permanent whose offer this cast uses: the first that offers this
/// ability and has not used it.
pub(super) fn source_of(
    engine: &MagicEngine,
    player: PlayerId,
    ability: AbilityDefId,
) -> Option<ObjectId> {
    let query = engine.rules_query();
    offered_by(engine, player)
        .into_iter()
        .filter(|offer| offer.ability == ability)
        .map(|offer| offer.source)
        .find(|source| {
            !spent(
                query,
                GrantKey {
                    source: *source,
                    ability,
                    player,
                },
            )
        })
}

pub(super) fn requirements(mana: [u8; 7]) -> Vec<ManaRequirement> {
    let [generic, white, blue, black, red, green, colorless] = mana;
    let mut requirements = Vec::new();
    for (color, count) in [
        (Color::White, white),
        (Color::Blue, blue),
        (Color::Black, black),
        (Color::Red, red),
        (Color::Green, green),
    ] {
        if count > 0 {
            requirements.push(ManaRequirement::Colored(color, i64::from(count).into()));
        }
    }
    if colorless > 0 {
        requirements.push(ManaRequirement::Colorless(i64::from(colorless).into()));
    }
    if generic > 0 {
        requirements.push(ManaRequirement::Generic(i64::from(generic).into()));
    }
    requirements
}

/// Check the payer and active record again at every retained announcement.
/// A cast for an offered price cannot also choose another casting form's
/// alternative cost. Static offers have their own source and filter check.
pub(super) fn valid_cast_cost(
    engine: &MagicEngine,
    caster: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    let Some(id) = cost_of(&engine.pack, choices) else {
        return true;
    };
    let Some(ability) = engine.pack.catalog().ability(id) else {
        return false;
    };
    if stated_offer(engine, ability).is_some() {
        return true;
    }
    // A granted keyword price and a granted flashback price are no offers
    // of a spell cost. Each is checked against its live grant.
    if super::combat_cost_grant::stated(&engine.pack, id).is_some() {
        return super::combat_cost_grant::payment(engine, caster, subject, choices, None).is_some();
    }
    if super::flashback::elected(engine, subject, caster, choices).is_some() {
        return true;
    }
    if super::escape::elected(engine, subject, caster, choices).is_some() {
        return super::casting_form::selected_cost(engine, subject, choices).is_none();
    }
    valid_waiting_cost(engine, caster, subject, choices, id)
}

fn valid_waiting_cost(
    engine: &MagicEngine,
    caster: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    ability: AbilityDefId,
) -> bool {
    if super::spell_change::life_offer(engine.rules_query(), caster) != Some(ability)
        || super::casting_form::selected_cost(engine, subject, choices).is_some()
    {
        return false;
    }
    // Rule 107.3b fixes X in the mana cost. A separate kicker cost can
    // still ask for its own X on a spell without X in its mana cost.
    choices.variables.get(&VariableId(0)).is_none_or(|x| {
        let back = matches!(subject, InFlightSubject::CastBack(_));
        *x == GameInt::ZERO
            || super::play_permission::announced_face(engine, subject.object(), back)
                .is_some_and(|face| !engine.pack.face_has_variable_mana_cost(face))
    })
}

/// What the offered cost asks in mana. The face that the caster chose after
/// the election must still be one that the offer is for.
pub(super) fn payment_options(
    engine: &MagicEngine,
    owner: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    let ability = choices.offered?;
    // The caster is the player who announced the spell.
    let player = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)
        .map_or(owner, |cursor| cursor.decision_player);
    if super::combat_cost_grant::stated(&engine.pack, ability).is_some() {
        let caster = engine
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.subject == subject)
            .map(|cursor| cursor.meta.player)
            .or_else(|| engine.priority_holder())
            .unwrap_or(player);
        let caster = super::cast_method::controller(engine, subject.object(), caster);
        let mana = super::combat_cost_grant::payment(engine, caster, subject, choices, None)?;
        return Some(vec![crate::cardpack::CostPaymentOption {
            requirements: requirements(mana),
            life: 0,
            phyrexian: 0,
        }]);
    }
    if let Some(price) = super::escape::elected(engine, subject, player, choices) {
        return engine
            .pack
            .locked_cost_payment_options(price.cost, &choices.variables);
    }
    if let Some(cost) = super::flashback::elected(engine, subject, player, choices) {
        return engine
            .pack
            .locked_cost_payment_options(cost, &choices.variables);
    }
    let Some(stated) = stated_offer(engine, engine.pack.catalog().ability(ability)?) else {
        // Recheck the actual waiting record, never a live source or a card
        // name. An expired or spent record cannot authorize payment.
        let caster = super::play_grant::caster(engine, subject)?;
        if !valid_waiting_cost(engine, caster, subject, choices, ability) {
            return None;
        }
        return priced_options(engine, subject, choices, Vec::new(), OfferedByValue::Life);
    };
    // A payment can remove the source. The cost is then already determined
    // (rule 601.2f).
    let sources = offered_by(engine, player);
    let mut own = sources.iter().filter(|offer| offer.ability == ability);
    if own.clone().next().is_some()
        && !own.any(|offer| applies(engine, player, subject, choices, *offer))
    {
        return None;
    }
    priced_options(
        engine,
        subject,
        choices,
        requirements(stated.mana),
        stated.by_value,
    )
}

fn priced_options(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    mut mana: Vec<ManaRequirement>,
    by_value: OfferedByValue,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    let mut life = 0;
    match by_value {
        OfferedByValue::Nothing => {}
        OfferedByValue::GenericMana => {
            let value = super::cost_spell_filter::announced_mana_value(engine, subject, choices)?;
            if value.get() > 0 {
                mana.push(ManaRequirement::Generic(value));
            }
        }
        OfferedByValue::Life => {
            life = u32::try_from(
                super::cost_spell_filter::announced_mana_value(engine, subject, choices)?.get(),
            )
            .ok()?;
        }
    }
    Some(vec![crate::cardpack::CostPaymentOption {
        requirements: mana,
        life,
        phyrexian: 0,
    }])
}

/// Graveyard grants may avoid extra payments in a printed alternative cost.
pub(super) fn graveyard_options(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
) -> Vec<(
    Vec<ManaRequirement>,
    super::cost_increase::AppliedStaticCostModifiers,
    u32,
)> {
    graveyard_offers(engine, player, subject)
        .into_iter()
        .filter_map(|offer| {
            let choices = choices_of(engine, subject, offer.ability);
            engine.spell_payment_options_with_static_modifiers(subject, &choices)
        })
        .flatten()
        .collect()
}

/// The payment options of every offer of this spell, for the check that the
/// player can cast it at all.
pub(super) fn offer_options(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
) -> Vec<(
    Vec<ManaRequirement>,
    super::cost_increase::AppliedStaticCostModifiers,
    u32,
)> {
    let mut options: Vec<_> = offers(engine, player, subject)
        .into_iter()
        .filter_map(|offer| {
            let choices = choices_of(engine, subject, offer.ability);
            engine.spell_payment_options_with_static_modifiers(subject, &choices)
        })
        .flatten()
        .collect();
    if let Some(choices) = waiting_choices(engine, player, subject)
        && let Some(alternatives) =
            engine.preflight_spell_payment_options(player, subject, &choices)
    {
        options.extend(alternatives);
    }
    options
}
