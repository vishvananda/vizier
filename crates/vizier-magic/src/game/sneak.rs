//! Sneak alternative-cost election and retained combat entry (CR 702.190).
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CombatStage, DefenderRef, ModeId, ObjectReference, ObjectRole, StackChoices, StepKind,
};
use vizier_content_magic::CostExprId;
use vizier_core::{ObjectId, PlayerId};

pub(super) use crate::state::SNEAK_CAST;
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost_id(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    let face = engine
        .state
        .objects()
        .get(object)?
        .representation
        .card_like()?
        .face
        .face;
    engine.pack.catalog().face(face)?.sneak_cost
}

fn window(engine: &MagicEngine, player: PlayerId) -> bool {
    let turn = &engine.active_flow().turn;
    engine.active_player() == Some(player)
        && turn.step == Some(StepKind::DeclareBlockers)
        && engine
            .active_flow()
            .combat
            .as_ref()
            .is_some_and(|combat| combat.stage == CombatStage::BlockersDeclared)
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object).is_some()
        && window(engine, player)
        && (engine.can_play_card_from_hand_or_exile(object, player)
            || super::library_top_permission::can_cast(engine, player, object, false))
        && !super::flashback::can_cast(engine, object, player)
        && !super::graveyard_power_cast::can_cast(engine, object, player)
        && !super::mayhem::can_play(engine, object, player)
        && !super::foretell::can_cast(engine, object, player)
        && !super::airbend::can_cast(engine, object, player)
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && super::madness::cast_source(engine, object, player).is_none()
        && super::miracle::cast_source(engine, object, player).is_none()
        && !super::plot::can_cast(engine, player, object)
}

/// Before the casting face is locked, these modes elect the casting cost.
/// Once it is locked, a modal spell's identical ordinals belong to its text.
pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    let InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    (cursor.cast_face.is_none()
        && cursor.cast_choices.sneak.is_none()
        && can_elect(engine, object, cursor.meta.player)
        && modes.as_slice() == CAST_OPTIONS)
        .then(|| (1, 1, CAST_OPTIONS.to_vec()))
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
        Ok(value) => value,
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
    selected: &[ModeId],
) -> MagicOutcome {
    let original = engine.in_flight.clone();
    // Both the printed and alternative cost elect the current casting face.
    // Retain it across subsequent spell modes, including when Sneak is declined.
    let face = engine.selected_spell_face(object);
    if let Some(cursor) = engine.in_flight.as_mut() {
        cursor.cast_face = face;
        cursor.refresh_hash();
    }
    let outcome = engine.resume_cast_choices(
        meta,
        object,
        StackChoices {
            sneak: (selected == [ModeId(2)]).then_some(crate::state::SneakCostElection),
            ..Default::default()
        },
    );
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = original;
    }
    outcome
}

pub(super) fn selected(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::Cast(object)
            && match &cursor.stage {
                InFlightStage::Payment(choices)
                | InFlightStage::Targets { choices, .. }
                | InFlightStage::Variables { choices, .. } => choices.sneak.is_some(),
                _ => false,
            }
    })
}

pub(super) fn variable_cost(engine: &MagicEngine, object: ObjectId) -> bool {
    cost_id(engine, object)
        .and_then(|cost| engine.pack.catalog().cost(cost))
        .is_some_and(|cost| {
            cost.symbols
                .contains(&vizier_content_magic::ManaSymbol::Variable)
        })
}

impl MagicEngine {
    pub(super) fn unblocked_attacker_cost_matches(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        object: ObjectId,
    ) -> bool {
        match subject {
            InFlightSubject::Cast(spell) => {
                can_elect(self, spell, player)
                    && super::ninjutsu::unblocked_attacker(self.rules_query(), player, object)
                        .is_some()
            }
            InFlightSubject::ActivatedAbility(_) => {
                self.ninjutsu_cost_matches(player, subject, object)
            }
            _ => false,
        }
    }
}

pub(super) fn capture_defender(
    engine: &MagicEngine,
    player: PlayerId,
    objects: &[ObjectReference],
) -> Option<(DefenderRef, PlayerId)> {
    let [ObjectReference::Live(object)] = objects else {
        return None;
    };
    let attacker = super::ninjutsu::unblocked_attacker(engine.rules_query(), player, *object)?;
    Some((
        attacker
            .current_defender
            .as_ref()
            .unwrap_or(&attacker.declared_defender)
            .clone(),
        attacker.defending_player,
    ))
}

pub(super) fn entry(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<super::ninjutsu::AttackingEntry> {
    let ObjectRole::Spell(spell) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    spell.choices.sneak?;
    let (defender, defending_player) = spell.choices.sneak_defender.as_ref()?;
    let defender = match defender {
        DefenderRef::Player(player) => crate::state::TargetRef::Player(*player),
        DefenderRef::Planeswalker(ObjectReference::Live(object))
        | DefenderRef::Battle(ObjectReference::Live(object)) => {
            crate::state::TargetRef::Object(*object)
        }
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
        | DefenderRef::Battle(ObjectReference::LastKnown(_)) => return None,
    };
    Some(super::ninjutsu::AttackingEntry {
        controller: spell.controller,
        defender,
        defending_player: *defending_player,
    })
}

/// Preview the elected form through production legality and payment offers.
pub(super) fn can_offer(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    prohibited: &[vizier_content_magic::ExpansionCode],
) -> bool {
    if !can_elect(engine, object, player) {
        return false;
    }
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(0),
        actor: vizier_core::ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: super::CommandOrigin::Player,
    };
    let Ok(mut cursor) = InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        CAST_OPTIONS.to_vec(),
    ) else {
        return false;
    };
    if cursor
        .begin_payment(StackChoices {
            sneak: Some(crate::state::SneakCostElection),
            ..Default::default()
        })
        .is_err()
    {
        return false;
    }
    let mut preview = engine.clone();
    preview.in_flight = Some(cursor);
    preview.can_offer_cast_form_with(player, object, prohibited)
}

/// Stage combat entry after the zone transition and before the remaining entry events.
pub(super) fn commit_entry(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    successor: ObjectId,
    mut mutations: Vec<crate::state::MagicEventKind>,
    entry: Option<super::ninjutsu::AttackingEntry>,
) -> MagicOutcome {
    let source = crate::state::RulesSource::Object(ObjectReference::Live(object));
    let priority = engine.priority_starter();
    let Some(entry) = entry else {
        return engine.commit_with_state_based(meta, source, mutations, priority);
    };
    let split = mutations
        .iter()
        .position(|event| matches!(event, crate::state::MagicEventKind::ZoneChanged(_)))
        .expect("permanent entry");
    let after = mutations.split_off(split + 1);
    engine.commit_prepared_initial(
        meta,
        source,
        super::command::InitialPlan {
            lifelink: Vec::new(),
            mutations: vec![
                super::command::InitialMutation::Events(mutations),
                super::command::InitialMutation::EnterAttacking {
                    target: successor,
                    entry,
                },
                super::command::InitialMutation::Events(after),
            ],
            mana_activations: Vec::new(),
        },
        Some(priority),
    )
}

#[cfg(test)]
#[path = "sneak_tests.rs"]
pub(super) mod tests;
