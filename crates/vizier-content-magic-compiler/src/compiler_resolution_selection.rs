use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{EffectPlayer, ObjectSetSelector};
use crate::{EffectRecipient, EffectSpec, ManaColor, NumberExpr, PermanentType};

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if let [
        EffectSpec::ForEachObjectSetManaAndLife {
            selector,
            color,
            life,
        },
    ] = spec.effects.as_slice()
    {
        if *life == 0 {
            return lower_mana_for_each(selector, *color);
        }
        if *color == ManaColor::Colorless && *life == 1 {
            return lower_mana_and_life_for_each(selector);
        }
        return None;
    }
    match spec.effects.as_slice() {
        [
            EffectSpec::SetChosenObjectsTapped {
                tapped: Some(tapped),
                selector: None,
                combat_roles,
                restrict_next_untap: false,
            },
        ] if combat_roles.is_empty() => Some(set_objects_tapped_program(*tapped)),
        [
            EffectSpec::CantBeBlockedUntilEndOfTurn {
                recipient: crate::EffectRecipient::Target,
            },
        ] if matches!(spec.targets.as_slice(), [target] if target.maximum > 1) => {
            Some(crate::compiler_continuous_effect::target_set_resolution(
                crate::EffectDuration::UntilEndOfTurn,
                spec.targets[0].maximum,
            ))
        }
        [
            EffectSpec::SetTapped {
                recipient: EffectRecipient::Target,
                ..
            },
        ] if matches!(spec.targets.as_slice(), [target] if target.maximum > 1) => {
            crate::compiler_effects::lower_ranged_tap(spec, spec.targets[0].maximum)
        }
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::AbilityController,
            }),
            EffectSpec::SetObjectTappedIfDamageDealtToTarget { tapped },
        ] => Some(damage_result_tap_program(*amount, *tapped)),
        _ => None,
    }
}

/// Whether a counted-object selector adds nothing beyond its region, owner and
/// card types, which is all the counted-mana programs below can express.
fn selector_counts_a_whole_region(
    selector: &ObjectSetSelector,
    region_owner: EffectPlayer,
    permanent_types: &[PermanentType],
) -> bool {
    selector.region == vizier_rules::RegionKind::Graveyard
        && selector.region_owner == Some(region_owner)
        && selector.permanent_types == permanent_types
        && selector.color.is_none()
        && selector.controller.is_none()
        && selector.owner.is_none()
        && selector.required_subtypes.is_empty()
        && selector.excluded_subtypes.is_empty()
        && selector.excluded_keywords.is_empty()
        && !selector.nontoken
        && selector.original_expansion.is_none()
        && !selector.exclude_source
}

fn lower_mana_for_each(selector: &ObjectSetSelector, color: ManaColor) -> Option<Program> {
    if !selector_counts_a_whole_region(
        selector,
        EffectPlayer::AbilityController,
        &[PermanentType::Creature],
    ) {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let graveyard = Register::new(1, ValueType::Region);
    let card_types = Register::new(2, ValueType::Int);
    let objects = Register::new(3, ValueType::ObjectSet);
    let amount = Register::new(4, ValueType::Int);
    let mana_kind = Register::new(5, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::AddResource),
            Capability::RegionQuery,
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: graveyard,
                kind: vizier_rules::RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: card_types,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![graveyard, card_types],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: amount,
                kind: vizier_rules::QueryKind::ObjectSetSize,
                inputs: vec![objects],
            },
            Operation::ConstInt {
                out: mana_kind,
                value: i64::from(color as u8),
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![controller, mana_kind, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

fn lower_mana_and_life_for_each(selector: &ObjectSetSelector) -> Option<Program> {
    if !selector_counts_a_whole_region(
        selector,
        EffectPlayer::Target,
        &[PermanentType::Artifact, PermanentType::Creature],
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let target_player = Register::new(2, ValueType::Player);
    let graveyard = Register::new(3, ValueType::Region);
    let card_types = Register::new(4, ValueType::Int);
    let objects = Register::new(5, ValueType::ObjectSet);
    let amount = Register::new(6, ValueType::Int);
    let mana_kind = Register::new(7, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::AddResource),
            Capability::LifeChangeProposal,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: target_player,
                kind: vizier_rules::QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: vizier_rules::RegionKind::Graveyard,
                owner: Some(target_player),
            },
            Operation::ConstInt {
                out: card_types,
                value: i64::from(
                    PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit(),
                ),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![graveyard, card_types],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: amount,
                kind: vizier_rules::QueryKind::ObjectSetSize,
                inputs: vec![objects],
            },
            Operation::ConstInt {
                out: mana_kind,
                value: i64::from(ManaColor::Colorless as u8),
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![controller, mana_kind, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::LifeChange,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    })
}

fn set_objects_tapped_program(tapped: bool) -> Program {
    let objects = Register::new(0, ValueType::ObjectSet);
    let tapped_value = Register::new(1, ValueType::Bool);
    let object = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::SetObjectTapped,
        )]),
        operations: vec![
            Operation::ConstBool {
                out: tapped_value,
                value: tapped,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::SetObjectTapped,
                        inputs: vec![target, tapped_value],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

fn damage_result_tap_program(amount_value: i64, tapped: bool) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let target = Register::new(2, ValueType::Target);
    let amount = Register::new(3, ValueType::Int);
    let result = Register::new(4, ValueType::DamageResult);
    let tapped_value = Register::new(5, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::SetObjectTappedIfDamageDealtToTarget),
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: player,
            },
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::ProposeEventWithResult {
                out: result,
                kind: vizier_rules::ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ConstBool {
                out: tapped_value,
                value: tapped,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTappedIfDamageDealtToTarget,
                inputs: vec![source, result, target, tapped_value],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, build_catalog, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn graveyard_reward_compiles_renders_and_rejects_near_miss_text() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000189","name":"Generic Graveyard Reward","layout":"normal","mana_cost":"{2}{B}","type_line":"Instant","oracle_text":"For each artifact or creature card in target opponent's graveyard, add {C} and you gain 1 life."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let compiled =
            crate::compiler::compile_oracle_fixture(source, &ruleset).expect("graveyard reward");
        assert!(matches!(
            &compiled.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::OpponentPlayer
        ));
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled.clone()], &linked).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&catalog).expect("rules text");
        assert_eq!(
            text,
            "For each artifact or creature card in target opponent's graveyard, add {C} and you gain 1 life."
        );

        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000191","name":"Generic Graveyard Mana","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Add {B} for each creature card in your graveyard."}"#;
        let compiled =
            crate::compiler::compile_oracle_fixture(source, &ruleset).expect("graveyard mana");
        let ability = compiled.abilities[0].clone();
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&catalog).expect("rules text");
        assert_eq!(text, "Add {B} for each creature card in your graveyard.");

        // The counted mana uses the clause's own color.
        let green = source.replace("{B} for each", "{G} for each");
        let green = crate::compiler::compile_oracle_fixture(&green, &ruleset)
            .expect("green graveyard mana");
        assert_ne!(green.abilities[0].program, ability.program);
    }
}
