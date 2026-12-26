//! Paying what declaring attackers or blockers costs.
//!
//! A static ability may charge mana to attack or to block: Propaganda's {2}
//! for each attacker, Hipparion's {1} to block a big creature. Rules
//! 508.1h-j and 509.1d-f pay it as the declaration is made: the player
//! totals the cost, may activate mana abilities, then pays. So a declaration
//! that costs mana opens the payment prompt a spell's cost does -- the player
//! chooses the floating mana and sources that pay -- and commits with the
//! payment. Cancelling the payment takes the declaration back.
//!
//! The pending declaration is the command that opened the payment, which
//! the engine keeps, so the payment needs no second copy of it.

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::mana_ability_activation::Refusal;
use super::{
    AttackBand, BlockAssignment, CommandRejection, EngineFault, MagicCommand, MagicCommandMeta,
    MagicEngine, MagicOutcome, ManaAbilityActivation,
};
use crate::state::{MagicEventKind, ManaRequirement, StackChoices};

/// A declaration waiting on its payment.
pub(super) enum Declaration {
    Attack {
        attackers: Vec<ObjectId>,
        defender: PlayerId,
        bands: Vec<AttackBand>,
        attacker_defenders: Vec<super::AttackerDefender>,
    },
    Block {
        blocks: Vec<BlockAssignment>,
    },
}

/// What a declaration's payment did, committed with the declaration: the
/// sources' costs and taps and the mana spent, then the sources that left
/// the battlefield as they were activated.
#[derive(Default)]
pub(super) struct DeclarationPayment {
    pub before: Vec<MagicEventKind>,
    pub zone_change_batches: Vec<Vec<crate::state::ZoneChangeRequest>>,
    pub mana_activations: Vec<super::command::ManaActivationObservation>,
}

impl DeclarationPayment {
    /// The payment of a cost that takes no mana.
    pub(super) const fn free() -> Self {
        Self {
            before: Vec::new(),
            zone_change_batches: Vec::new(),
            mana_activations: Vec::new(),
        }
    }
}

fn declaration(engine: &MagicEngine, in_flight: &InFlightAction) -> Option<Declaration> {
    match &engine
        .idempotency
        .get(&(in_flight.meta.actor, in_flight.meta.command_id))?
        .command
    {
        MagicCommand::DeclareAttackers {
            attackers,
            defender,
            bands,
            attacker_defenders,
        } => Some(Declaration::Attack {
            attackers: attackers.clone(),
            defender: *defender,
            bands: bands.clone(),
            attacker_defenders: attacker_defenders.clone(),
        }),
        MagicCommand::DeclareBlockers { blocks } => Some(Declaration::Block {
            blocks: blocks.clone(),
        }),
        _ => None,
    }
}

/// Adds the life that a declaration costs `player` to what its payment does
/// (rules 118.3 and 119.4). It is paid with the rest, after the mana
/// abilities, so the life total counts what those did.
pub(super) fn with_life(
    engine: &MagicEngine,
    player: PlayerId,
    life: u32,
    payment: Option<DeclarationPayment>,
) -> Result<Option<DeclarationPayment>, CommandRejection> {
    if life == 0 {
        return Ok(payment);
    }
    if !super::life_paid_mana::can_pay_life(engine, player, life.into()) {
        return Err(CommandRejection::CannotPay);
    }
    let mut payment = payment.unwrap_or_default();
    let initial = engine
        .player(player)
        .ok_or(CommandRejection::UnknownPlayer)?
        .life;
    let paid = super::additional_cost::life_payment_mutation(
        initial,
        engine.state.active_game_id(),
        player,
        &payment.before,
        life,
    )
    .ok_or(CommandRejection::CannotPay)?;
    payment.before.push(paid);
    Ok(Some(payment))
}

/// Whether `in_flight` is a declaration's payment.
pub(super) fn is_pending(engine: &MagicEngine, in_flight: &InFlightAction) -> bool {
    in_flight.subject == InFlightSubject::CombatDeclaration
        && matches!(in_flight.stage, InFlightStage::Payment(_))
        && declaration(engine, in_flight)
            .and_then(|declaration| payer(engine, in_flight.meta.player, &declaration))
            == Some(in_flight.decision_player)
}

fn payer(engine: &MagicEngine, declarer: PlayerId, declaration: &Declaration) -> Option<PlayerId> {
    match declaration {
        Declaration::Attack { .. } => Some(declarer),
        Declaration::Block { blocks } => engine.block_cost_payer(blocks),
    }
}

/// The generic mana `declaration` costs `player`.
fn cost(engine: &MagicEngine, player: PlayerId, declaration: &Declaration) -> Option<u32> {
    match declaration {
        Declaration::Attack {
            attackers,
            defender,
            attacker_defenders,
            ..
        } => super::combat_attack_payment::generic_cost(
            engine,
            player,
            attackers,
            &super::combat_attack_payment::targets(attackers, *defender, attacker_defenders),
        ),
        Declaration::Block { blocks } => Some(engine.block_cost(blocks).generic),
    }
}

fn requirements_for(cost: u32) -> Vec<ManaRequirement> {
    vec![ManaRequirement::Generic(CheckedI64::new(i64::from(cost)))]
}

/// What the declaration in flight costs.
pub(super) fn requirements(engine: &MagicEngine) -> Option<Vec<ManaRequirement>> {
    let in_flight = engine.in_flight.as_ref()?;
    let declaration = declaration(engine, in_flight)?;
    cost(engine, in_flight.decision_player, &declaration).map(requirements_for)
}

/// The permanents the declaration in flight keeps from paying for it: an
/// attacker without vigilance is tapped as it is declared, before the cost
/// is paid (508.1f), so it cannot tap for mana.
pub(super) fn reserved_sources(engine: &MagicEngine) -> Vec<ObjectId> {
    let Some(Declaration::Attack { attackers, .. }) = engine
        .in_flight
        .as_ref()
        .filter(|in_flight| in_flight.subject == InFlightSubject::CombatDeclaration)
        .and_then(|in_flight| declaration(engine, in_flight))
    else {
        return Vec::new();
    };
    let mut reserved = super::enlist_attack::reserved_sources(engine);
    reserved.extend(
        attackers
            .into_iter()
            .filter(|attacker| !engine.object_has_keyword(*attacker, "Vigilance")),
    );
    reserved
}

/// Whether `cost` takes no mana from `player`, who may have unlimited mana.
pub(super) fn is_free(engine: &MagicEngine, player: PlayerId, cost: u32) -> bool {
    super::mana::spend_mana(
        &[],
        &requirements_for(cost),
        &super::mana::ManaSpendKind::Other,
        &engine.mana_spend_permissions(player),
        engine.unlimited_mana_for(player),
    )
    .is_some()
}

/// Asks for the declaration `meta` is making to be paid for. A land
/// sacrifice already chosen for it stays on `cursor`, which becomes the
/// payment. `command` is the declaration when it is being submitted now,
/// before the engine has recorded it.
pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cursor: Option<InFlightAction>,
    command: Option<MagicCommand>,
) -> MagicOutcome {
    // The payment reads its declaration from the engine's record of the
    // command, which the engine writes once the command returns; until then
    // it is recorded here, and the engine's own record replaces it.
    let key = (meta.actor, meta.command_id);
    let provisional = command.is_some() && !engine.idempotency.contains_key(&key);
    if let (true, Some(command)) = (provisional, command) {
        engine.idempotency.insert(
            key,
            super::StoredOutcome {
                meta,
                command,
                resumes: Vec::new(),
                outcome: MagicOutcome::DecisionAborted,
            },
        );
    }
    let outcome = ask_for_payment(engine, meta, cursor);
    if provisional {
        engine.idempotency.remove(&key);
    }
    outcome
}

fn ask_for_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cursor: Option<InFlightAction>,
) -> MagicOutcome {
    let mut cursor = match cursor {
        Some(mut cursor) => {
            cursor.subject = InFlightSubject::CombatDeclaration;
            if let Err(error) = cursor.begin_payment(StackChoices::default()) {
                return faulted(error);
            }
            cursor
        }
        None => match InFlightAction::for_payment_combat_declaration(&engine.state, meta) {
            Ok(cursor) => cursor,
            Err(error) => return faulted(error),
        },
    };
    let Some(declaration) = declaration(engine, &cursor) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let Some(player) = payer(engine, meta.player, &declaration) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    cursor.decision_player = player;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    // Either declaration can be quoted and canceled during its mana window.
    // Committing it requires paying the entire cost.
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

/// Commits the declaration in flight, paid with the floating mana its
/// payment chose and what `sources` make.
pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let Some(cursor) = engine.in_flight.take() else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let outcome = match plan(engine, meta, &cursor, sources) {
        Ok((declaration, payment)) => {
            super::mana_damage::retain_cursor(engine, &payment.mana_activations, Some(&cursor));
            match declaration {
                Declaration::Attack {
                    attackers,
                    defender,
                    bands,
                    attacker_defenders,
                } => {
                    let lands = cursor
                        .object_group_selections
                        .last()
                        .map(|selection| selection.objects.clone());
                    super::combat_attack_payment::commit_paid(
                        engine,
                        meta,
                        &attackers,
                        defender,
                        (&bands, &attacker_defenders),
                        lands,
                        payment,
                    )
                }
                Declaration::Block { blocks } => {
                    engine.declare_blockers_paid(meta, &blocks, Some(payment))
                }
            }
        }
        Err(refusal) => refusal.outcome(),
    };
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    outcome
}

fn plan(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    cursor: &InFlightAction,
    sources: &[ManaAbilityActivation],
) -> Result<(Declaration, DeclarationPayment), Refusal> {
    if !super::command::same_transaction(cursor.meta, meta)
        || cursor.subject != InFlightSubject::CombatDeclaration
    {
        return Err(Refusal::Rejected(CommandRejection::IllegalPaymentDecision));
    }
    let player = cursor.decision_player;
    let declaration = declaration(engine, cursor)
        .ok_or(Refusal::Rejected(CommandRejection::IllegalPaymentDecision))?;
    let cost =
        cost(engine, player, &declaration).ok_or(Refusal::Faulted(EngineFault::Characteristics))?;
    let before_mana = engine
        .player(player)
        .ok_or(Refusal::Rejected(CommandRejection::UnknownPlayer))?
        .mana
        .clone();
    let floating = engine
        .chosen_floating(Some(cursor), player)
        .ok_or(Refusal::Rejected(CommandRejection::CannotPay))?;
    let mut payable = floating.chosen;
    let source_plan = engine
        .source_activation_plan_for_subject(
            player,
            InFlightSubject::CombatDeclaration,
            sources,
            &cursor.activated_special_mana,
            Some(&cursor.source_mana_rewards),
            &mut payable,
        )
        .map_err(Refusal::Rejected)?;
    let payment = super::mana::spend_mana(
        &payable,
        &requirements_for(cost),
        &super::mana::ManaSpendKind::Other,
        &engine.mana_spend_permissions_for_subject(player, InFlightSubject::CombatDeclaration),
        engine.unlimited_mana_for(player),
    )
    .ok_or(Refusal::Rejected(CommandRejection::CannotPay))?;
    let mut before = source_plan.mutations;
    before.push(MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player,
        before: before_mana,
        after: floating.kept.into_iter().chain(payment.remaining).collect(),
    });
    Ok((
        declaration,
        DeclarationPayment {
            before,
            zone_change_batches: source_plan.zone_change_batches,
            mana_activations: source_plan.mana_activations,
        },
    ))
}
