//! Exact revealed-hand spell selection, retained until its typed action exists.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

/// Matches the first printed Collective Brutality mode. Runtime modal
/// continuation and recipient-root admission must be verified separately;
/// the existing nonland exclusion is not equivalent.
pub(super) fn opponent_reveals_instant_or_sorcery(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> bool {
    use ir::{
        Count, EventZone, Expr, Instruction::Effect, ObjectFilter as F, ObjectKind, ObjectSet,
        Operation, PlayerRef, PlayerSet, TargetKind, TargetSlot, ZoneScope,
    };
    let Some(target) = super::super::super::single_announced_target(announcement) else {
        return false;
    };
    if !matches!(target.kind, TargetKind::Player)
        || !matches!(target.filter, F::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return false;
    }
    let [
        Effect {
            result: revealed,
            operation: Operation::Reveal { objects: hand },
        },
        Effect {
            result: chosen,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    count: Count::AsManyAsCan(Expr::Constant(1)),
                    objects: eligible,
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(discarded),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let target_player = |player: &PlayerRef| {
        matches!(
            player,
            PlayerRef::Target {
                slot: TargetSlot(0),
                index: 0
            }
        )
    };
    if !matches!(hand, ObjectSet::Zone {
        kind: ObjectKind::Card, filter: F::Any,
        scope: ZoneScope::Players { zone: EventZone::Hand, players: PlayerSet::One(player) },
    } if target_player(player))
        || chosen.0 != discarded.0
        || !constraints.is_empty()
    {
        return false;
    }
    let ObjectSet::Matching {
        objects,
        filter: F::AllOf(filters),
    } = eligible
    else {
        return false;
    };
    if !matches!(objects.as_ref(), ObjectSet::InZone { zone: EventZone::Hand, objects }
        if matches!(objects.as_ref(), ObjectSet::Observed(receipt) if receipt.0 == revealed.0))
        || filters.len() != 2
    {
        return false;
    }
    let owned =
        |filter: &F| matches!(filter, F::OwnedBy(PlayerSet::One(player)) if target_player(player));
    let types = |filter: &F| match filter {
        F::AnyOf(types) if types.len() == 2 => {
            types
                .iter()
                .any(|v| matches!(v, F::CardType(CardType::Instant)))
                && types
                    .iter()
                    .any(|v| matches!(v, F::CardType(CardType::Sorcery)))
        }
        _ => false,
    };
    filters.iter().any(owned) && filters.iter().any(types)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(value: serde_json::Value) -> bool {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let ir::Ability::Spell { announcement, .. } = ability else {
            panic!("printed spell")
        };
        let modes = announcement.modes.unwrap();
        let mode = &modes.options[0];
        opponent_reveals_instant_or_sorcery(&mode.announcement, &mode.body)
    }

    #[test]
    fn pinned_brutality_mode_binds_revealed_hand_choice_and_selection() {
        let original: serde_json::Value = serde_json::from_str(include_str!(
            "testdata/collective-brutality-v240-ability.json"
        ))
        .unwrap();
        assert!(matches(original.clone()));
        let ability: ir::Ability = serde_json::from_value(original.clone()).unwrap();
        let ir::Ability::Spell { announcement, .. } = ability else {
            panic!("printed spell")
        };
        let modes = announcement.modes.unwrap();
        let first = &modes.options[0];
        let source = super::super::super::Source {
            text: "",
            name: "Collective Brutality",
            clause: None,
            label: None,
            entry_choices: &[],
            has_unique_entry_number: false,
        };
        let lowered =
            super::super::mode(&first.announcement, &first.body, source).expect("typed mode");
        assert_eq!(
            lowered.targets[0].predicate,
            crate::TargetSpecPredicate::OpponentPlayer
        );
        assert!(matches!(
            lowered.effects.as_slice(),
            [crate::EffectSpec::RevealHandSpellDiscard {
                filter: vizier_rules::RevealedHandSpellTypes::InstantOrSorcery
            }]
        ));
        let mut changed = original.clone();
        changed["args"]["announcement"]["modes"]["options"][0]["body"]["instructions"][2]["args"]
            ["operation"]["args"]["objects"]["args"] = 0.into();
        assert!(!matches(changed));
        let mut changed = original.clone();
        changed["args"]["announcement"]["modes"]["options"][0]["body"]["instructions"][1]["args"]
            ["operation"]["args"]["objects"]["args"]["filter"]["args"][0]["args"][1]["args"] =
            "Artifact".into();
        assert!(!matches(changed));
        let mut changed = original;
        changed["args"]["announcement"]["modes"]["options"][0]["body"]["instructions"][1]["args"]
            ["operation"]["args"]["player"]["kind"] = "EventSubject".into();
        assert!(!matches(changed));
    }
}
