//! Casting provenance shared by alternative costs and casting permissions.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{CastMethod, RuleTag};

/// A spell that an offer cast with the term that it is exiled instead of
/// being put into a graveyard.
pub(super) const OFFER_EXILE_CAST: RuleTag = RuleTag(70_461);
/// A paid offer in the caster's graveyard with a type-dependent destination.
pub(crate) const FILTERED_EXILE_CAST: RuleTag = RuleTag(70_593);
/// This cast replaces a stack-to-graveyard move with the owner's library bottom.
pub(crate) const OFFER_BOTTOM_CAST: RuleTag = RuleTag(70_462);

/// The method of a cast that an instruction makes while it resolves (rule
/// 608.2g). It is no suspend, flashback or other permission of the card.
fn resolving_offer(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> Option<CastMethod> {
    use vizier_rules::SpellGraveyard;
    let request = super::resolution_evaluation::draw_cast::instruction(engine)?;
    if request.copy.is_some() || request.exile_play.is_some() {
        return None;
    }
    super::resolution_evaluation::draw_cast::cast_context(engine, object, player)?;
    Some(
        match request
            .offer
            .as_ref()
            .map(|offer| offer.terms.terms.graveyard)
        {
            None | Some(SpellGraveyard::Unchanged) => CastMethod::Normal,
            Some(SpellGraveyard::ExileOwnedInstantOrSorcery) => {
                CastMethod::Alternative(FILTERED_EXILE_CAST)
            }
            Some(SpellGraveyard::Exile) => CastMethod::Alternative(OFFER_EXILE_CAST),
            Some(SpellGraveyard::OwnersLibraryBottom) => CastMethod::Alternative(OFFER_BOTTOM_CAST),
        },
    )
}

/// Resolution retains the command that began it, whose player can differ
/// from the caster named by the current rules instruction.
pub(super) fn controller(
    engine: &MagicEngine,
    object: ObjectId,
    transaction_player: PlayerId,
) -> PlayerId {
    if engine.stack_objects().is_empty() && engine.in_flight.is_none() {
        return transaction_player;
    }
    controller_slow(engine, object, transaction_player)
}

#[cold]
#[inline(never)]
fn controller_slow(
    engine: &MagicEngine,
    object: ObjectId,
    transaction_player: PlayerId,
) -> PlayerId {
    if let Some(player) = super::cascade::cast_controller(engine, object) {
        return player;
    }
    if let Some(context) = super::controlled_play::instruction_context(engine, object) {
        return context.player;
    }
    if let Some(player) = super::resolution_evaluation::draw_cast::request_player(engine)
        && super::resolution_evaluation::draw_cast::cast_context(engine, object, player).is_some()
    {
        return player;
    }
    if let Some(owner) = engine.owner(object)
        && (super::madness::cast_source(engine, object, owner).is_some()
            || super::miracle::cast_source(engine, object, owner).is_some()
            || super::delayed_free_cast::cast_context(engine, object, owner).is_some())
    {
        return owner;
    }
    transaction_player
}

pub(super) fn select(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    suspend_stack: Option<ObjectId>,
) -> CastMethod {
    if suspend_stack.is_none()
        && engine.active_flow().stack.resolving.is_none()
        && engine.state.effects().is_empty()
        && !super::bestow::selected(engine, object)
        && engine.state.active_object(object).is_some_and(|state| {
            state.designations.is_empty()
                && engine
                    .state
                    .active_instance()
                    .regions
                    .get(state.location.region)
                    .is_some_and(|region| region.kind == crate::state::ZoneKind::Hand)
        })
    {
        return CastMethod::Normal;
    }
    select_slow(engine, object, player, suspend_stack)
}

#[cold]
#[inline(never)]
fn select_slow(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    suspend_stack: Option<ObjectId>,
) -> CastMethod {
    if let Some(resolving) = super::cascade::cast_context(engine, object, player) {
        let energy = engine
            .rules_query()
            .resolution_ability(resolving)
            .is_some_and(|ability| super::energy_cast::is_procedure(engine, ability.program));
        CastMethod::Alternative(if energy {
            super::energy_cast::ENERGY_CAST
        } else {
            super::cascade::CASCADE_CAST
        })
    } else if super::bestow::selected(engine, object) {
        CastMethod::Alternative(super::bestow::BESTOW_CAST)
    } else if let Some(method) = resolving_offer(engine, object, player) {
        method
    } else if super::play_grant::exiles(engine, player, object) {
        CastMethod::Alternative(OFFER_EXILE_CAST)
    } else if super::miracle::cast_source(engine, object, player).is_some() {
        CastMethod::Alternative(super::miracle::MIRACLE_CAST)
    } else if super::madness::cast_source(engine, object, player).is_some() {
        CastMethod::Alternative(super::madness::MADNESS_CAST)
    } else if super::plot::can_cast(engine, player, object) {
        CastMethod::Alternative(super::plot::PLOT_CAST)
    } else if suspend_stack.is_some() {
        CastMethod::Alternative(
            if suspend_stack
                .is_some_and(|stack| super::cipher::casting::source(engine, stack).is_some())
            {
                super::cipher::CIPHER_CAST
            } else if super::rebound::cast_context(engine, object, player).is_some() {
                super::rebound::REBOUND_CAST
            } else {
                super::suspend::SUSPEND_CAST
            },
        )
    } else if super::jump_start::can_cast(engine, object, player) {
        CastMethod::Alternative(super::jump_start::JUMP_START_CAST)
    } else if super::graveyard_discard::can_cast(engine, object, player) {
        CastMethod::Alternative(super::graveyard_discard::GRAVEYARD_DISCARD_CAST)
    } else if super::retrace::can_cast(engine, object, player) {
        // Without a land to discard, the retrace cost cannot be paid. Another
        // permission for this card in a graveyard is then the only way, and
        // the card is cast for its mana cost (rules 601.2b and 702.81a).
        if !super::retrace::has_land(engine, player)
            && super::graveyard_spell_permission::can_start(
                engine,
                player,
                object,
                false,
                &crate::state::StackChoices::default(),
            )
        {
            CastMethod::Normal
        } else {
            CastMethod::Alternative(super::retrace::RETRACE_CAST)
        }
    } else if super::escape::can_cast(engine, object, player) {
        CastMethod::Alternative(super::escape::ESCAPE_CAST)
    } else if super::mayhem::can_play(engine, object, player) {
        CastMethod::Alternative(super::mayhem::MAYHEM_CAST)
    } else if super::graveyard_power_cast::can_cast(engine, object, player) {
        CastMethod::Alternative(super::graveyard_power_cast::HARMONIZE_CAST)
    } else if super::flashback::can_cast(engine, object, player) {
        CastMethod::Alternative(super::flashback::FLASHBACK_CAST)
    } else if super::airbend::can_cast(engine, object, player) {
        CastMethod::Alternative(super::airbend::AIRBEND_CAST)
    } else if super::foretell::can_cast(engine, object, player) {
        CastMethod::Alternative(super::foretell::FORETELL_CAST)
    } else {
        CastMethod::Normal
    }
}

/// Whether the card states the cost that was paid, so that something else
/// allowed the cast (rule 118.9). A blitz from the graveyard can be allowed
/// by the keyword itself, which the caller asks about first.
pub(super) fn pays_a_card_cost(spell: &crate::state::SpellState) -> bool {
    let CastMethod::Alternative(rule) = spell.cast_via else {
        return false;
    };
    spell.choices.surged.is_paid()
        || [
            super::evoke::EVOKE_CAST,
            super::dash::DASH_CAST,
            super::blitz::BLITZ_CAST,
            super::emerge::EMERGE_CAST,
            super::bestow::BESTOW_CAST,
            super::prowl::RULE,
            super::freerunning::RULE,
            super::spectacle::RULE,
            super::impending::IMPENDING_CAST,
            super::overload::OVERLOAD_CAST,
            super::casting_form::CLEAVE_CAST,
            super::casting_form::AWAKEN_CAST,
        ]
        .contains(&rule)
}

pub(super) const fn face_marker(method: CastMethod) -> Option<RuleTag> {
    match method {
        CastMethod::Alternative(rule)
            if rule.0 == OFFER_BOTTOM_CAST.0
                || rule.0 == FILTERED_EXILE_CAST.0
                || rule.0 == super::madness::MADNESS_CAST.0
                || rule.0 == super::jump_start::JUMP_START_CAST.0
                || rule.0 == super::graveyard_discard::GRAVEYARD_DISCARD_CAST.0
                || rule.0 == super::retrace::RETRACE_CAST.0
                || rule.0 == super::escape::ESCAPE_CAST.0
                || rule.0 == super::flashback::FLASHBACK_CAST.0
                || rule.0 == super::bestow::BESTOW_CAST.0
                || rule.0 == super::impending::IMPENDING_CAST.0
                || rule.0 == super::suspend::SUSPEND_CAST.0 =>
        {
            Some(rule)
        }
        CastMethod::Normal | CastMethod::Copy | CastMethod::Alternative(_) => None,
    }
}
