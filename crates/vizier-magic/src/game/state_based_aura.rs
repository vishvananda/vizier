//! Attachment legality shared by state checks and explicit Aura attachment.

use crate::game::EngineFault;
use crate::game::query::active_game;
use crate::game::query_environment::RulesEnvironment;
use crate::state::{
    MagicState, ObjectReference, ObjectRole, PlayerParticipation, RelationEndpoint, ZoneKind,
    derive_characteristics_shared, derive_controller,
};
use vizier_content_magic::TargetPredicate;

pub(in crate::game) fn aura_target_legal(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: vizier_core::ObjectId,
    predicate: &TargetPredicate,
    target: RelationEndpoint,
    keep_existing: bool,
) -> Result<bool, EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    if let RelationEndpoint::Player(player) = target {
        let player_is_present = active_game(state)
            .players
            .get(&player)
            .is_some_and(|state| matches!(state.participation, PlayerParticipation::Playing));
        let enchants_player = match predicate {
            TargetPredicate::Player | TargetPredicate::PlayerOrPlaneswalker => true,
            TargetPredicate::OpponentPlayer | TargetPredicate::OpponentPlayerOrPlaneswalker => {
                derive_controller(state, pack.catalog(), rules, aura)
                    .map_err(|_| EngineFault::Characteristics)?
                    .is_some_and(|controller| {
                        crate::state::players_are_opponents(active_game(state), controller, player)
                    })
            }
            _ => false,
        };
        let protected = crate::game::rule_query_effect::player_has_rule(
            queries.query(state),
            player,
            crate::game::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING,
        );
        return Ok(player_is_present && enchants_player && !protected);
    }
    let RelationEndpoint::Object(target) = target else {
        return Ok(false);
    };
    let Some(target_state) = state.objects().get(target) else {
        return Ok(false);
    };
    let bound_reanimation = reanimated_host(state, queries, aura, predicate, target);
    if matches!(target_state.role, ObjectRole::ZoneCard) {
        if bound_reanimation.is_some() {
            return Ok(false);
        }
        let TargetPredicate::ZoneCards {
            zone,
            card_types,
            required_supertypes,
            required_subtypes,
        } = predicate
        else {
            return Ok(false);
        };
        let zone_matches = active_game(state)
            .regions
            .get(target_state.location.region)
            .is_some_and(|region| {
                matches!(
                    (zone, region.kind),
                    (
                        vizier_content_magic::AbilityZone::Graveyard,
                        ZoneKind::Graveyard
                    )
                )
            });
        let current = derive_characteristics_shared(state, pack.catalog(), rules, target)
            .map_err(|_| EngineFault::Characteristics)?;
        return Ok(zone_matches
            && (card_types.is_empty()
                || card_types
                    .iter()
                    .any(|card_type| current.type_line.card_types.contains(card_type)))
            && required_supertypes
                .iter()
                .all(|supertype| current.type_line.supertypes.contains(supertype))
            && required_subtypes
                .iter()
                .all(|subtype| current.type_line.subtypes.contains(subtype)));
    }
    if !matches!(target_state.role, ObjectRole::Permanent(_)) {
        return Ok(false);
    }
    let current = derive_characteristics_shared(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    if crate::game::protection::protection_prevents_attachment(state, pack, rules, target, aura)? {
        return Ok(false);
    }
    if crate::state::aura_attachment_prohibited(
        state,
        pack.catalog(),
        rules,
        target,
        aura,
        keep_existing,
    )
    .map_err(|_| EngineFault::Characteristics)?
    {
        return Ok(false);
    }
    Ok(match predicate {
        TargetPredicate::PermanentTypeColors { card_types, colors } => {
            crate::game::query::permanent_type_colors_match(
                queries.query(state),
                target,
                card_types,
                colors,
            )
        }
        TargetPredicate::CreatureWithAttachedAura => {
            crate::game::query::attached_aura_target::matches_target(
                queries.query(state),
                &crate::state::TargetRef::Object(target),
                &ObjectReference::Live(aura),
            )
        }
        // The Aura's controller reads the predicate's controller input, and
        // the Aura's text substitutions map its words (rule 303.4d).
        TargetPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        } => {
            let Some(aura_controller) = derive_controller(state, pack.catalog(), rules, aura)
                .map_err(|_| EngineFault::Characteristics)?
            else {
                return Ok(false);
            };
            crate::game::query::target_object_matches(
                queries.query(state),
                aura_controller,
                Some(&ObjectReference::Live(aura)),
                target,
                (*domain, predicate, inputs),
                &crate::game::text_words::substitutions(
                    queries.query(state),
                    &ObjectReference::Live(aura),
                ),
            )
        }
        TargetPredicate::PermanentCharacteristics { .. } => {
            let aura_controller =
                crate::state::derive_characteristics(state, pack.catalog(), rules, aura)
                    .map_err(|_| EngineFault::Characteristics)?
                    .controller;
            crate::game::query::permanent_characteristics_match(
                queries.query(state),
                target,
                predicate,
                aura_controller,
                Some(&ObjectReference::Live(aura)),
            )
        }
        TargetPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        } => {
            card_types
                .iter()
                .any(|id| current.type_line.card_types.contains(id))
                || subtypes
                    .iter()
                    .any(|id| current.type_line.subtypes.contains(id))
        }
        TargetPredicate::PermanentTypes(types) => types
            .iter()
            .any(|card_type| current.type_line.card_types.contains(card_type)),
        TargetPredicate::ObjectNumericComparison(comparison) => {
            crate::game::query::numeric_target_matches(
                queries.query(state),
                target,
                comparison,
                None,
            )
        }
        TargetPredicate::NonCommanderCreature => {
            !crate::state::commander::is_commander(state, target_state)
                && pack
                    .creature_type()
                    .is_some_and(|creature| current.type_line.card_types.contains(&creature))
        }
        TargetPredicate::SourceControllerPermanentTypes(types) => {
            let source_controller = derive_controller(state, pack.catalog(), rules, aura)
                .map_err(|_| EngineFault::Characteristics)?;
            source_controller == current.controller
                && types
                    .iter()
                    .any(|card_type| current.type_line.card_types.contains(card_type))
        }
        TargetPredicate::PermanentSubtypes(subtypes) => subtypes
            .iter()
            .any(|subtype| current.type_line.subtypes.contains(subtype)),
        TargetPredicate::Permanent => true,
        TargetPredicate::CreaturePowerAtMost(maximum) => {
            pack.creature_type()
                .is_some_and(|creature| current.type_line.card_types.contains(&creature))
                && current
                    .power
                    .is_some_and(|power| power <= crate::state::GameInt::new(*maximum))
        }
        TargetPredicate::ZoneCards { card_types, .. } if let Some(matched) = bound_reanimation => {
            matched
                && card_types
                    .iter()
                    .any(|card_type| current.type_line.card_types.contains(card_type))
        }
        TargetPredicate::ZoneCards { card_types, .. }
            if derive_characteristics_shared(state, pack.catalog(), rules, aura)
                .map_err(|_| EngineFault::Characteristics)?
                .abilities
                .iter()
                .filter_map(|id| pack.catalog().ability(*id))
                .any(|ability| {
                    [
                        vizier_rules::ActionKind::MoveAttachedObject,
                        vizier_rules::ActionKind::RelocateAttachedObjectWithTapState,
                    ]
                    .into_iter()
                    .any(|action| {
                        crate::game::ordered_zones::definition_has_action(pack, ability, action)
                    })
                }) =>
        {
            card_types
                .iter()
                .any(|card_type| current.type_line.card_types.contains(card_type))
        }
        _ => false,
    })
}
fn reanimated_host(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    aura: vizier_core::ObjectId,
    predicate: &TargetPredicate,
    target: vizier_core::ObjectId,
) -> Option<bool> {
    match predicate {
        TargetPredicate::ZoneCards {
            zone: vizier_content_magic::AbilityZone::Graveyard,
            card_types,
            required_supertypes,
            required_subtypes,
        } if required_supertypes.is_empty()
            && required_subtypes.is_empty()
            && queries
                .pack
                .creature_type()
                .is_some_and(|creature| card_types == &[creature]) =>
        {
            crate::game::aura_reanimation::restriction(queries.query(state), aura, target)
        }
        _ => None,
    }
}
