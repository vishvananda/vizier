//! Typed meld evaluation and planning; card identities come from the catalog.
use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    AttackingEntry, ConditionalZoneMovePlan, DefenderRef, ObjectReference, ObjectRole,
    RegionPlacement, TargetRef, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityDefId, AbilityOwner, MeldPair};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

pub(super) use super::program_source_parameter::source_parameter;

pub(super) fn printed_pair(query: RulesQuery<'_>, ability: AbilityDefId) -> Option<MeldPair> {
    let AbilityOwner::Face(face) = query.pack.catalog().ability(ability)?.owner else {
        return None;
    };
    let card = query.pack.catalog().face(face)?.card;
    query.pack.catalog().meld_pair(card)
}

pub(super) fn attacking(program: &vizier_rules::Program) -> Option<bool> {
    fn operand(operations: &[vizier_rules::Operation]) -> Option<vizier_rules::Register> {
        operations.iter().find_map(|operation| match operation {
            vizier_rules::Operation::ApplyAction {
                kind: ActionKind::MeldObjects,
                inputs,
                ..
            } => inputs.get(4).copied(),
            vizier_rules::Operation::ForEach { operations, .. } => operand(operations),
            _ => None,
        })
    }
    super::evaluator::constant_bool(program, operand(&program.operations)?)
}

pub(super) fn plan(
    query: RulesQuery<'_>,
    source: &TargetRef,
    partner: &TargetRef,
    ability: AbilityDefId,
    controller: PlayerId,
    attacking: bool,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    let (TargetRef::Object(source), TargetRef::Object(partner)) = (source, partner) else {
        return Ok(None);
    };
    if source == partner {
        return Ok(None);
    }
    let Some(pair) = printed_pair(query, ability) else {
        return Ok(None);
    };
    for id in [*source, *partner] {
        if !query.object(id).is_some_and(|object| {
            object.location == query.location(ZoneKind::Battlefield, None)
                && matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) || query.controller(id) != Some(controller)
            || query.owner(id) != Some(controller)
        {
            return Ok(None);
        }
    }
    // The printed condition checks current names, not the physical definitions:
    // a copy can be exiled here but will fail the physical join in exile.
    let AbilityOwner::Face(face) = query
        .pack
        .catalog()
        .ability(ability)
        .ok_or(EngineFault::AbilityDefinition)?
        .owner
    else {
        return Ok(None);
    };
    let printed_source = query
        .pack
        .catalog()
        .face(face)
        .ok_or(EngineFault::AbilityDefinition)?
        .card;
    let printed_partner = pair
        .partner(printed_source)
        .ok_or(EngineFault::AbilityDefinition)?;
    let name = query
        .pack
        .catalog()
        .card(printed_partner)
        .ok_or(EngineFault::AbilityDefinition)?
        .name;
    let current = query
        .current_characteristics(*partner)
        .map_err(|_| EngineFault::Characteristics)?;
    let creature = query
        .pack
        .creature_type()
        .ok_or(EngineFault::Characteristics)?;
    if current.name != name || !current.type_line.card_types.contains(&creature) {
        return Ok(None);
    }
    let entry = if attacking {
        let combat = query.active_flow().combat.as_ref();
        let Some(combat) = combat else {
            return Ok(None);
        };
        let Some(first) = combat
            .attackers
            .iter()
            .find(|attacker| attacker.attacker == *source)
        else {
            return Ok(None);
        };
        if !combat
            .attackers
            .iter()
            .any(|attacker| attacker.attacker == *partner)
        {
            return Ok(None);
        }
        let defender = match first
            .current_defender
            .as_ref()
            .unwrap_or(&first.declared_defender)
        {
            DefenderRef::Player(player) => TargetRef::Player(*player),
            DefenderRef::Planeswalker(ObjectReference::Live(id))
            | DefenderRef::Battle(ObjectReference::Live(id)) => TargetRef::Object(*id),
            DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
            | DefenderRef::Battle(ObjectReference::LastKnown(_)) => return Ok(None),
        };
        Some(AttackingEntry {
            controller,
            defender,
            defending_player: first.defending_player,
        })
    } else {
        None
    };
    let requests = [*source, *partner]
        .into_iter()
        .map(|id: ObjectId| {
            ZoneChangeRequest::move_to(
                id,
                query.address().game,
                query.location(ZoneKind::Exile, None),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect();
    Ok(Some(ConditionalZoneMovePlan::Meld {
        requests,
        result: pair.result,
        controller,
        entry_designations: Vec::new(),
        attacking: entry,
    }))
}

/// Materialize every legal named partner, allowing the controller to choose
/// among same-named permanents. A departed source gives an empty domain.
pub(super) fn candidates(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
    ability: AbilityDefId,
    attacking: bool,
) -> Option<Vec<ObjectReference>> {
    let ObjectReference::Live(source) = source else {
        return Some(Vec::new());
    };
    let objects = query.objects_in(query.location(ZoneKind::Battlefield, None));
    if objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    let mut candidates = Vec::new();
    for partner in objects {
        if plan(
            query,
            &TargetRef::Object(*source),
            &TargetRef::Object(*partner),
            ability,
            controller,
            attacking,
        )
        .ok()?
        .is_some()
        {
            candidates.push(ObjectReference::Live(*partner));
        }
    }
    Some(candidates)
}

pub(crate) mod entry {
    //! Meld uses the combined face's ordinary entry restrictions and counters.
    use crate::game::{EngineFault, query::RulesQuery};
    use crate::state::{ObjectRole, ObjectState, ZoneChangeBatch};
    use vizier_content_magic::AbilityDefId;
    use vizier_core::ObjectId;

    /// The abilities of the combined face of a join.
    pub(crate) fn own(
        query: RulesQuery<'_>,
        join: &crate::state::MeldJoinPlan,
    ) -> Result<Vec<AbilityDefId>, EngineFault> {
        let crate::state::MagicEventKind::ObjectCreated { object, .. } = &join.creation else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let card = object
            .representation
            .card_like()
            .ok_or(EngineFault::Characteristics)?;
        let face = card.face.face;
        let definition = card.card_definition().ok_or(EngineFault::Characteristics)?;
        Ok(query
            .pack
            .abilities(definition)
            .iter()
            .filter(|ability| ability.owner == vizier_content_magic::AbilityOwner::Face(face))
            .map(|ability| ability.id)
            .collect())
    }

    pub(crate) fn prepare(
        query: RulesQuery<'_>,
        entering: &mut ObjectState,
        retirement: &ZoneChangeBatch,
        exiled_front: ObjectId,
        entering_abilities: &[AbilityDefId],
    ) -> Result<(), EngineFault> {
        let card = entering
            .representation
            .card_like()
            .ok_or(EngineFault::Characteristics)?;
        let face = card.face.face;
        let ObjectRole::Permanent(permanent) = &entering.role else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let controller = permanent.base_controller;
        let tapped = query
            .entry_tap_by_rule(
                controller,
                crate::game::entry_restriction::Entrant::Melded {
                    retirement,
                    planned: entering,
                },
            )?
            .apply(query.intrinsic_enters_tapped_selected_face(
                exiled_front,
                Some(face),
                controller,
            )?);
        let ObjectRole::Permanent(permanent) = &mut entering.role else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        permanent.tapped |= tapped;
        entering.counters = query.entry_counters_for_abilities(
            entering_abilities,
            None,
            None,
            permanent.base_controller,
            Some(exiled_front),
        )?;
        crate::game::riot::apply_entry(
            query.pack.riot_instances(entering_abilities),
            entering.designations.make_vec_mut(),
            &mut entering.counters,
        )?;
        entering.designations.normalize();
        crate::game::saga::read_ahead_lore(
            query.pack,
            entering_abilities,
            &entering.designations,
            &mut entering.counters,
        )?;
        entering.keyword_counter_stamps =
            crate::state::keyword_counter_stamps::initial(&entering.counters, entering.created_at);
        Ok(())
    }
}

pub(crate) mod token_attacking {
    //! Created attackers use the same combat-entry owner as meld and ninjutsu.
    use crate::game::evaluator::TokenAttack;
    use crate::game::{EngineFault, MagicEngine};
    use crate::state::{AttackOrigin, AttackingEntry, MagicEventKind, TargetRef};
    use vizier_core::PlayerId;
    pub(in crate::game) fn plan(
        engine: &MagicEngine,
        controller: PlayerId,
        attack: TokenAttack,
        pending: &[MagicEventKind],
        creations: &[MagicEventKind],
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        plan_entry(engine, controller, attack, pending, creations, false)
    }

    pub(in crate::game) fn plan_copy(
        engine: &MagicEngine,
        controller: PlayerId,
        attack: TokenAttack,
        pending: &[MagicEventKind],
        creations: &[MagicEventKind],
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let check_type = matches!(attack, TokenAttack::Stated(_));
        plan_entry(engine, controller, attack, pending, creations, check_type)
    }

    fn plan_entry(
        engine: &MagicEngine,
        controller: PlayerId,
        attack: TokenAttack,
        pending: &[MagicEventKind],
        creations: &[MagicEventKind],
        check_type: bool,
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let query = engine.rules_query();
        // Several creations of one instruction share the combat record.
        let combat = pending
            .iter()
            .rev()
            .find_map(|event| {
                if let MagicEventKind::CombatChanged { after, .. } = event {
                    Some(after.as_deref())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| query.active_flow().combat.as_deref());
        let Some(combat) = combat else {
            return Ok(Vec::new());
        };
        // Tokens of a player who is not attacking enter outside combat (rule
        // 506.3b).
        if !combat.attacking_players.contains(&controller) {
            return Ok(Vec::new());
        }
        let defenders = engine.legal_defenders(controller);
        // A stated player who is no defending player leaves the tokens out of
        // combat (rule 508.4a).
        let (defending_player, origin) = match attack {
            // A blocking entry is planned by its own owner.
            TokenAttack::Not | TokenAttack::Blocking(_) => return Ok(Vec::new()),
            TokenAttack::Chosen => (defenders.first().copied(), None),
            TokenAttack::Stated(player) => (
                defenders.contains(&player).then_some(player),
                Some(AttackOrigin::PutAttackingStated),
            ),
            TokenAttack::Side(player) => (
                defenders.contains(&player).then_some(player),
                Some(AttackOrigin::PutAttackingSide),
            ),
        };
        let Some(defending_player) = defending_player else {
            return Ok(Vec::new());
        };
        // For a choice, a placeholder in the frozen mutation; effect-entry asks
        // independently for each created attacker whenever more than one
        // defender exists.
        let defender = TargetRef::Player(defending_player);
        let entry = AttackingEntry {
            controller,
            defender,
            defending_player,
        };
        let mut after = combat.clone();
        for event in creations {
            if let MagicEventKind::ObjectCreated { object, .. } = event {
                // A replacement may have substituted a noncreature, and an
                // exiled card need not be a creature in its new zone. Such a
                // token still enters and belongs to the receipt (506.3a).
                if check_type
                    && !query.with_prospective_created_permanent(object, |prospective, id| {
                        crate::game::damage_interception_policy::is_creature(&prospective, id)
                    })?
                {
                    continue;
                }
                let events = crate::game::ninjutsu::enter_attacking_in_combat(
                    query, object.id, &entry, &after,
                )?;
                if let [
                    MagicEventKind::CombatChanged {
                        after: Some(changed),
                        ..
                    },
                ] = events.as_slice()
                {
                    after = (**changed).clone();
                    if let Some(origin) = origin
                        && let Some(assignment) = after.attackers.last_mut()
                        && assignment.attacker == object.id
                    {
                        assignment.origin = origin;
                    }
                }
            }
        }
        if check_type && after.attackers.len() == combat.attackers.len() {
            return Ok(Vec::new());
        }
        // A provisional defender must not acquire a blocker declaration.
        // With several opponents the entry owner always asks, then adds
        // each actual defender to this record and later records (508.4).
        if origin.is_none() && defenders.len() > 1 {
            after
                .defending_players
                .truncate(combat.defending_players.len());
        }
        Ok(vec![MagicEventKind::CombatChanged {
            game: query.address().game,
            flow: query.active_flow_id(),
            before: Some(vizier_core::Shared::new(combat.clone())),
            after: Some(vizier_core::Shared::new(after)),
        }])
    }
}
