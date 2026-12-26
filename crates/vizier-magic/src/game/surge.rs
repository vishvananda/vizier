//! The election of one printed alternative cost that an ability of the spell
//! states: surge after an earlier cast by this player or a teammate (CR
//! 702.117), a printed "If <condition>, you may pay ... rather than pay" cost
//! (CR 118.9), and impending (CR 702.176a). The player announces it before X
//! and the total cost (CR 601.2b). All use one election,
//! `StackChoices::surged`; the spell's cast method tells them apart.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ObjectReference, RuleTag, StackChoices};
use vizier_content_magic::{AbilityDefinition, AdditionalCostDefinition, CardDefId, CostExprId};
use vizier_core::{ObjectId, PlayerId};

pub(super) const RULE: RuleTag = RuleTag(702_117);
/// Cast provenance of a printed conditional alternative cost.
const CONDITIONAL_RULE: RuleTag = RuleTag(1_189);
/// The compiler's mechanic for a printed conditional alternative cost.
const CONDITIONAL: &str = "casting.conditional_alternative_cost";
const IMPENDING: &str = "casting.impending";
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    ability_of(&engine.pack, engine.card_definition(object)?)
}

pub(super) fn ability_of(
    pack: &crate::CardPack,
    definition: CardDefId,
) -> Option<&AbilityDefinition> {
    let mechanics = &pack.catalog().registries.mechanics;
    let gated = ["surge", CONDITIONAL, IMPENDING].map(|name| mechanics.id_for(name));
    if gated.iter().all(Option::is_none) {
        return None;
    }
    pack.abilities(definition)
        .into_iter()
        .find(|ability| gated.contains(&Some(ability.mechanic)) && ability.activation.is_some())
}

/// What the elected cost of this card is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alternative {
    Surge,
    Condition,
    Impending,
}

fn alternative(engine: &MagicEngine, object: ObjectId) -> Alternative {
    let mechanics = &engine.pack.catalog().registries.mechanics;
    let printed = ability(engine, object).map(|ability| ability.mechanic);
    let is = |name| mechanics.id_for(name).is_some_and(|id| printed == Some(id));
    if is(CONDITIONAL) {
        Alternative::Condition
    } else if is(IMPENDING) {
        Alternative::Impending
    } else {
        Alternative::Surge
    }
}

/// The non-mana components that the current election adds to the spell's cost.
pub(super) fn selected_costs(
    engine: &MagicEngine,
    object: ObjectId,
) -> &[AdditionalCostDefinition] {
    if !selected(engine, object) {
        return &[];
    }
    ability(engine, object).map_or(&[][..], |ability| ability.additional_costs.as_slice())
}

pub(super) fn rule(engine: &MagicEngine, object: ObjectId) -> RuleTag {
    match alternative(engine, object) {
        Alternative::Surge => RULE,
        Alternative::Condition => CONDITIONAL_RULE,
        Alternative::Impending => super::impending::IMPENDING_CAST,
    }
}

pub(super) fn label(engine: &MagicEngine, object: ObjectId) -> &'static str {
    match alternative(engine, object) {
        Alternative::Surge => "Pay surge cost",
        Alternative::Condition => "Pay alternative cost",
        Alternative::Impending => "Pay impending cost",
    }
}

/// Whether the permission that lets `player` cast the card replaces its mana
/// cost, beyond those that `casting_form::available` and escape exclude. A
/// prepared copy casts another face than the one that prints the condition.
fn permission_sets_cost(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    super::miracle::cost_id(engine, object, player).is_some()
        || super::delayed_free_cast::cast_context(engine, object, player).is_some()
        || super::cascade::cast_context(engine, object, player).is_some()
        || super::blitz::graveyard_allowed(engine, object, player)
        || super::warp::graveyard_allowed(engine, object, player)
        || super::prepared::cast_face(engine.rules_query(), object).is_some()
}

/// Whether the printed condition holds as `player` announces the spell (CR
/// 601.2b). One program evaluation. The cost applies from any zone that the
/// player may cast from, unless the permission has a cost of its own (CR
/// 118.9a). A modal spell ability is excluded: its mode decision would be
/// read as this cost election.
fn condition_holds(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    engine.has_cast_permission(player, object, false, &StackChoices::default())
        && !permission_sets_cost(engine, object, player)
        && engine
            .spell_ability(object)
            .is_none_or(|spell| spell.mode_choice.is_none())
        // A printed alternative without a condition has no program.
        && ability(engine, object).is_some_and(|ability| {
            ability.programs.condition.is_none_or(|program| {
                matches!(
                    super::condition_program::holds(
                        engine.rules_query(),
                        program,
                        &ObjectReference::Live(object),
                        player,
                    ),
                    Ok(true)
                )
            })
        })
}

pub(super) fn cost(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    ability(engine, object)?.activation.as_ref()?.mana_cost
}

/// The current spell is not counted until announcement and payment commit.
/// `TurnUsage` is reset by the existing turn owner; resolution is irrelevant.
pub(super) fn eligible(engine: &MagicEngine, player: PlayerId) -> bool {
    let game = engine.state.active_instance();
    game.players.iter().any(|(caster, state)| {
        state.turn_usage.spells_cast > crate::state::GameInt::ZERO
            && (*caster == player
                || game
                    .teams
                    .values()
                    .any(|team| team.members.contains(&player) && team.members.contains(caster)))
    })
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost(engine, object).is_some()
        && match alternative(engine, object) {
            Alternative::Surge => eligible(engine, player),
            // Impending has no condition; it needs what every alternative
            // cost needs.
            Alternative::Condition | Alternative::Impending => {
                condition_holds(engine, object, player)
            }
        }
        && super::casting_form::available(engine, InFlightSubject::Cast(object))
        && !super::escape::can_cast(engine, object, player)
        && components_have_completion(engine, object, player)
}

/// An alternative cost that cannot be paid in full is not offered (CR 118.3).
fn components_have_completion(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    ability(engine, object).is_none_or(|ability| {
        ability.additional_costs.is_empty()
            || engine.additional_costs_have_completion(
                player,
                InFlightSubject::Cast(object),
                &minimum_choices(engine, object),
            )
    })
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    can_elect(engine, object, cursor.decision_player).then(|| (1, 1, CAST_OPTIONS.to_vec()))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        CAST_OPTIONS.to_vec(),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    modes: &[ModeId],
) -> MagicOutcome {
    engine.resume_cast_choices(
        meta,
        object,
        StackChoices {
            surged: (modes == [ModeId(2)]).into(),
            ..Default::default()
        },
    )
}

/// Read only the typed election retained by the current casting continuation.
pub(super) fn selected(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::Cast(object)
            && match &cursor.stage {
                super::in_flight::InFlightStage::Payment(choices)
                | super::in_flight::InFlightStage::Variables { choices, .. }
                | super::in_flight::InFlightStage::Targets { choices, .. } => {
                    choices.surged.is_paid()
                }
                _ => cursor.cast_choices.surged.is_paid(),
            }
    })
}

pub(super) fn variable_cost(engine: &MagicEngine, object: ObjectId) -> bool {
    hand_value_color(engine, object).is_some() || mana_variable(engine, object)
}

/// Whether the alternative's own mana holds X. The printed mana cost is not
/// paid.
pub(super) fn mana_variable(engine: &MagicEngine, object: ObjectId) -> bool {
    cost(engine, object)
        .and_then(|cost| engine.pack.catalog().cost(cost))
        .is_some_and(|cost| {
            cost.symbols
                .contains(&vizier_content_magic::ManaSymbol::Variable)
        })
}

/// The color of the hand card whose mana value states the alternative's X.
#[expect(
    clippy::option_option,
    reason = "no such cost, a card of any color, or a card of one color"
)]
fn hand_value_color(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Option<vizier_content_magic::ManaColor>> {
    ability(engine, object)?
        .additional_costs
        .iter()
        .find_map(|cost| {
            if let AdditionalCostDefinition::ExileCardFromHand {
                color,
                mana_value_x: true,
                count: _,
            } = cost
            {
                Some(*color)
            } else {
                None
            }
        })
}

/// The mana values of the cards that the payer can exile, in order. One pass
/// over the hand.
fn hand_values(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> Option<Vec<i64>> {
    let color = hand_value_color(engine, object)?;
    let hand = engine.location(crate::state::ZoneKind::Hand, Some(player));
    let mut values = engine
        .objects_in(hand)
        .iter()
        .filter(|card| {
            engine.hand_exile_cost_matches(player, InFlightSubject::Cast(object), color, **card)
        })
        .filter_map(|card| engine.hand_card_mana_value(*card))
        .collect::<Vec<_>>();
    values.sort_unstable();
    values.dedup();
    Some(values)
}

/// The values of X while the elected alternative takes it from a hand card
/// (rules 107.3a and 601.2b).
pub(super) fn hand_value_range(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<super::additional_cost::ChosenXCostRange> {
    let InFlightSubject::Cast(object) = subject else {
        return None;
    };
    if !selected(engine, object) {
        return None;
    }
    let values = hand_values(engine, player, object)?;
    Some(super::additional_cost::ChosenXCostRange {
        minimum: values.first().copied().unwrap_or(0),
        maximum: values.last().copied().unwrap_or(0),
        values: Some(values),
    })
}

pub(super) fn minimum_choices(engine: &MagicEngine, object: ObjectId) -> StackChoices {
    let mut choices = StackChoices {
        surged: true.into(),
        ..Default::default()
    };
    if variable_cost(engine, object) {
        // A hand card states X: the least one that is there.
        let value = engine
            .owner(object)
            .and_then(|owner| hand_values(engine, owner, object))
            .and_then(|values| values.first().copied())
            .unwrap_or(0);
        choices.variables.insert(
            crate::state::VariableId(0),
            crate::state::GameInt::new(value),
        );
    }
    choices
}

pub(super) fn payment_options(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    // A printed condition is read only at announcement. Paying the cost can
    // make it false (CR 601.2b, 601.2h).
    if alternative(engine, object) != Alternative::Condition {
        can_elect(engine, object, engine.owner(object)?).then_some(())?;
    }
    engine
        .pack
        .locked_cost_payment_options(cost(engine, object)?, &choices.variables)
}

pub(super) fn offer_options(
    engine: &MagicEngine,
    subject: InFlightSubject,
    object: ObjectId,
    player: PlayerId,
) -> Vec<(
    Vec<crate::state::ManaRequirement>,
    super::cost_increase::AppliedStaticCostModifiers,
    u32,
)> {
    if !matches!(subject, InFlightSubject::Cast(_)) || !can_elect(engine, object, player) {
        return Vec::new();
    }
    engine
        .spell_payment_options_with_static_modifiers(subject, &minimum_choices(engine, object))
        .unwrap_or_default()
}

pub(super) fn elected(engine: &MagicEngine, object: ObjectId, choices: &StackChoices) -> bool {
    choices.surged.is_paid() || selected(engine, object)
}

#[cfg(test)]
#[path = "surge_tests.rs"]
pub(crate) mod tests;
