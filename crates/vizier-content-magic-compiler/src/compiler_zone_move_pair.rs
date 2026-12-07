use std::collections::BTreeSet;

use vizier_rules::{
    Capability, IterationAuthority, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, AbilityKind, EffectSpec, PermanentType, TargetSpecPredicate, ZoneMoveDestination,
};

pub(crate) fn return_two_creatures() -> (AbilityAst, &'static str, &'static str) {
    let mut target = one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    target.minimum = 2;
    target.maximum = 2;
    (
        spell_effects(
            vec![target],
            vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerHand.into(),
            ))],
            None,
        ),
        "spell.move_two_targets_owner_hand",
        "zone.move_two_targets_owner_hand",
    )
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let kind = match spec.kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    if spec.targets.len() != 1
        || spec.targets.iter().any(|target| {
            !(matches!((target.minimum, target.maximum), (0, 1..=3) | (1, 2))
                || target.minimum >= 2 && target.maximum == target.minimum)
                || !target.distinct
        })
        || spec.effects.as_slice()
            != [EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerHand.into(),
            ))]
    {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    let source = Register::new(1, ValueType::Object);
    let targets = Register::new(2, ValueType::TargetSet);
    let target = Register::new(3, ValueType::Target);
    let owner = Register::new(4, ValueType::Player);
    let hand = Register::new(5, ValueType::Region);
    let player = Register::new(6, ValueType::Player);
    let maximum = spec.targets[0].maximum;
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![ability, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::ControllerQuery,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: player,
                kind: QueryKind::Controller,
                inputs: vec![source],
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            },
            Operation::Simultaneous {
                maximum,
                operations: vec![Operation::ForEach {
                    collection: targets,
                    item: target,
                    maximum,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::Query {
                            out: owner,
                            kind: QueryKind::Owner,
                            inputs: vec![target],
                        },
                        Operation::ResolveRegion {
                            out: hand,
                            kind: RegionKind::Hand,
                            owner: Some(owner),
                        },
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs: vec![target, hand, player],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn two_target_return_compiles_as_one_distinct_group_and_roundtrips() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a082","name":"Generic Creature Return","layout":"normal","mana_cost":"{3}{U}{U}","type_line":"Sorcery","oracle_text":"Return two target creatures to their owners' hands."}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_json_line(source, &ruleset).expect("compile");
        let [target] = card.abilities[0].spec.targets.as_slice() else {
            panic!("one target occurrence, not two independent occurrences");
        };
        assert_eq!(
            (target.minimum, target.maximum, target.distinct),
            (2, 2, true)
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load");
        let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("render");
        assert_eq!(text, "Return two target creatures to their owners' hands.");
    }
}
