//! Match two simultaneous one-object sacrifices within one or several players.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::simultaneous_sacrifice::{
    SacrificeDomain, SacrificePair, SacrificeScope,
};

use super::{Lowered, single_announced_target, single_operation, spell_program, unannounced};
use crate::{
    EffectSpec, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let (scope, domains, damage) = if unannounced(announcement) {
        (SacrificeScope::Opponents, opponents(body)?, None)
    } else {
        let target = single_announced_target(announcement)?;
        if !spell_program::plain_player(target) {
            return None;
        }
        let (domains, damage) = target_player(body)?;
        (SacrificeScope::TargetPlayer, domains, Some(damage))
    };
    let targets = match scope {
        SacrificeScope::TargetPlayer => vec![one(TargetSpecPredicate::Player)],
        SacrificeScope::Opponents => Vec::new(),
    };
    let mechanic = "spell.simultaneous_sacrifice";
    Some((
        spell_effects(
            targets,
            vec![EffectSpec::SimultaneousSacrifice {
                pair: SacrificePair { scope, domains },
                followup: damage.map(crate::compiler_simultaneous_sacrifice::Followup::Damage),
            }],
            None,
        ),
        mechanic,
        mechanic,
    ))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::is_source_entry(event) || !unannounced(announcement) {
        return None;
    }
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::CardType(CardType::Creature),
            },
        choose: Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1))),
    } = single_operation(body)?
    else {
        return None;
    };
    let effect = EffectSpec::SimultaneousSacrifice {
        pair: SacrificePair {
            scope: SacrificeScope::Opponents,
            domains: [SacrificeDomain::Creature, SacrificeDomain::Absent],
        },
        followup: None,
    };
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
        "trigger.entry_opponents_sacrifice_creature",
        "trigger.entry_opponents_sacrifice_creature",
    ))
}

fn target_player(body: &ir::Program) -> Option<([SacrificeDomain; 2], i64)> {
    let [
        ir::Instruction::Effect {
            operation: pair, ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients: ir::Recipients::Players(players),
                    amount: ir::Expr::Constant(damage),
                    preventable: true,
                    rider: None,
                    additional,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let target = |player: &ir::PlayerRef| {
        matches!(
            player,
            ir::PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    };
    let ir::PlayerSet::One(player) = players else {
        return None;
    };
    if *damage <= 0 || !additional.is_empty() || !target(player) {
        return None;
    }
    let domains = pair_domains(pair, target)?;
    (domains == [SacrificeDomain::Artifact, SacrificeDomain::Land]).then_some((domains, *damage))
}

fn opponents(body: &ir::Program) -> Option<[SacrificeDomain; 2]> {
    let [
        ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let domains = pair_domains(
        single_operation(body)?,
        |player| matches!(player, ir::PlayerRef::Bound(player) if player.0 == binding.0),
    )?;
    (domains
        == [
            SacrificeDomain::ArtifactCreature,
            SacrificeDomain::NonartifactCreature,
        ])
    .then_some(domains)
}

fn pair_domains(
    operation: &ir::Operation,
    player_matches: impl Fn(&ir::PlayerRef) -> bool,
) -> Option<[SacrificeDomain; 2]> {
    let ir::Operation::Together(operations) = operation else {
        return None;
    };
    let [first, second] = operations.as_slice() else {
        return None;
    };
    Some([
        domain(first, &player_matches)?,
        domain(second, &player_matches)?,
    ])
}

fn domain(
    operation: &ir::Operation,
    player_matches: &impl Fn(&ir::PlayerRef) -> bool,
) -> Option<SacrificeDomain> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Not};
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(player),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
    } = operation
    else {
        return None;
    };
    if !player_matches(player) {
        return None;
    }
    match filter {
        Type(CardType::Artifact) => Some(SacrificeDomain::Artifact),
        Type(CardType::Land) => Some(SacrificeDomain::Land),
        AllOf(filters) => match filters.as_slice() {
            [Type(CardType::Creature), Type(CardType::Artifact)]
            | [Type(CardType::Artifact), Type(CardType::Creature)] => {
                Some(SacrificeDomain::ArtifactCreature)
            }
            [Type(CardType::Creature), Not(filter)] | [Not(filter), Type(CardType::Creature)]
                if matches!(filter.as_ref(), Type(CardType::Artifact)) =>
            {
                Some(SacrificeDomain::NonartifactCreature)
            }
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod single_opponent_sacrifice_tests {
    use super::*;

    #[test]
    fn printed_tithing_blade_entry_selects_one_creature_per_opponent() {
        // Exact pinned schema-239 front-face entry trigger, independent of Craft.
        let ability: ir::Ability = serde_json::from_str(r#"{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"choose":{"AsManyAsCan":{"args":1,"kind":"Constant"}},"objects":{"args":{"filter":{"args":"Creature","kind":"CardType"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"players":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"}},"kind":"Sacrifice"},"result":4294967295},"kind":"Effect"}]},"event":{"ZoneChange":{"from":null,"objects":{"args":{"kind":"Source"},"kind":"SameObject"},"to":"Battlefield"}},"intervening_if":null,"limits":{"per_turn":null,"total":null}},"kind":"Triggered"}"#).unwrap();
        let ir::Ability::Triggered {
            event,
            announcement,
            body,
            ..
        } = ability
        else {
            panic!("entry trigger")
        };
        let (ast, _, _) = entry(&event, &announcement, &body).expect("printed entry trigger");
        let spec = crate::AbilitySpec::from_ast(&ast);
        let program =
            crate::compiler_simultaneous_sacrifice::lower(&spec).expect("single-domain program");
        assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
        let (pair, damage) =
            vizier_content_magic::simultaneous_sacrifice::decode(&program).unwrap();
        assert_eq!(pair.scope, SacrificeScope::Opponents);
        assert_eq!(
            pair.domains,
            [SacrificeDomain::Creature, SacrificeDomain::Absent]
        );
        assert_eq!(pair.role_count(), Some(1));
        assert_eq!(damage, None);
        crate::default_ruleset().unwrap().verify(&program).unwrap();
        let mut invalid = program.clone();
        invalid.operations.pop();
        assert!(vizier_content_magic::simultaneous_sacrifice::decode(&invalid).is_none());
    }
}
