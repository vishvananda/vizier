//! A resolving ability can stage an optional ante of the payer's top card.
//!
//! The stage owns only the decision and its zone change. Whether the ability's
//! own effects run is the ordinary `effect_on` comparison, so a declined ante
//! reaches the same resolution path as any other declined payment.

use vizier_content_magic::{ResolutionPaymentCost, ResolutionPaymentOutcome};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectRole, RegionPlacement, StackChoices, ZoneChangeRequest, ZoneKind};

/// The payer and the library card their ante would move, when this ability
/// stages an ante payment and that card exists.
fn prepared<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Option<ObjectId>)> {
    let engine = engine.into();
    let ability = engine.resolution_ability(stack_object)?;
    engine.reference_object(&ability.source)?;
    let payment = engine
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    if !matches!(payment.cost, ResolutionPaymentCost::AnteTopCardOfLibrary) {
        return None;
    }
    let player = super::triggers::resolution_trigger_player(engine, &ability, payment.payer)?;
    engine.player(player)?;
    let top = engine
        .optional_location(ZoneKind::Library, Some(player))
        .and_then(|library| engine.objects_in(library).last().copied());
    // An absent ante region means this ruleset is not playing for ante, so the
    // payer has nothing they could put there.
    let top = engine.optional_location(ZoneKind::Ante, None).and(top);
    Some((player, top))
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    choice(engine, stack_object).map(|(_, candidates)| candidates)
}

/// The deciding player and, when the ante is possible, the stack object that
/// stands for accepting it.
pub(super) fn choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let (player, top) = prepared(engine, stack_object)?;
    Some((
        player,
        top.map(|_| stack_object).into_iter().collect::<Vec<_>>(),
    ))
}

pub(super) fn prompt<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<&'static str> {
    prepared(engine, stack_object).map(|_| "Ante the top card of your library?")
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    accepted: bool,
) -> MagicOutcome {
    let Some((_, top)) = prepared(engine.rules_query(), stack_object) else {
        return super::command::faulted(super::EngineFault::AbilityDefinition);
    };
    let Some(ante) = engine.rules_query().optional_location(ZoneKind::Ante, None) else {
        return engine.resolve_stack_ability_object_payment_outcome(
            meta,
            stack_object,
            ResolutionPaymentOutcome::Declined,
            StackChoices::default(),
            Vec::new(),
        );
    };
    let requests = match top.filter(|_| accepted) {
        Some(card) => vec![ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            ante,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
        None => Vec::new(),
    };
    engine.resolve_stack_ability_object_payment_outcome(
        meta,
        stack_object,
        if requests.is_empty() {
            ResolutionPaymentOutcome::Declined
        } else {
            ResolutionPaymentOutcome::Paid
        },
        StackChoices::default(),
        requests,
    )
}
