//! Typed receipts for an all-player tap, selection and destruction procedure.
//! Each instruction binds its own operands; the final destruction consumes them.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
};
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Stage {
    TapLoop(u32),
    Chosen(u32),
    Tapped,
    LandLoop(u32),
    Lands(u32),
}

pub(super) fn start(scope: &Scope, instruction: &ir::Instruction) -> bool {
    if scope.resolution != super::bindings::Resolution::Activated
        || scope.extent != super::bindings::Extent::Whole
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
    {
        return false;
    }
    if let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::All,
        starting_with: None,
        in_chosen_direction: false,
        body,
        ..
    } = instruction
    {
        return matches!(body.instructions.first(), Some(ir::Instruction::Effect { operation: ir::Operation::ChooseObjects { count: ir::Count::AnyNumber, objects, .. }, .. }) if matches!(objects.battlefield_filter(), Some(ir::ObjectFilter::AllOf(filters)) if filters.iter().any(|f| matches!(f, ir::ObjectFilter::Color(color) if super::vocabulary::fixed_color(color) == Some(crate::ManaColor::White)))));
    }
    false
}

pub(super) fn instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    last: bool,
) -> Lowered<()> {
    use ir::{ObjectFilter as F, ObjectSet as S, Operation as O, PlayerRef as P, PlayerSet as PS};
    if let ir::Instruction::ForEachPlayer {
        players: PS::All,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    {
        let first = scope.coordinated_taps.is_none();
        if first || matches!(scope.coordinated_taps, Some(Stage::Tapped)) {
            scope.coordinated_taps = Some(if first {
                Stage::TapLoop(binding.0)
            } else {
                Stage::LandLoop(binding.0)
            });
            lowering.field("body", |l| super::body::lower_sequence(l, scope, body))?;
            if (first && matches!(scope.coordinated_taps, Some(Stage::Tapped)))
                || (!first && matches!(scope.coordinated_taps, Some(Stage::Lands(_))))
            {
                return Ok(());
            }
        }
    } else if let ir::Instruction::Effect { operation, result } = instruction {
        if let (
            Some(Stage::TapLoop(player)),
            O::ChooseObjects {
                player: P::Bound(chooser),
                objects,
                count: ir::Count::AnyNumber,
                constraints,
            },
        ) = (scope.coordinated_taps, operation)
            && chooser.0 == player
            && constraints.is_empty()
            && result.0 < u32::MAX - 1
            && matches!(objects.battlefield_filter(), Some(F::AllOf(filters)) if matches!(filters.as_slice(), [F::CardType(CardType::Creature), F::Color(color), F::ControlledBy(PS::One(P::Bound(controller))), F::Not(tapped)] if super::vocabulary::fixed_color(color) == Some(crate::ManaColor::White) && controller.0 == player && matches!(tapped.as_ref(), F::Tapped)))
        {
            scope.coordinated_taps = Some(Stage::Chosen(result.0));
            return Ok(());
        }
        if let (
            Some(Stage::Chosen(selected)),
            O::SetTapped {
                objects: S::Selected(choice),
                tapped: true,
            },
        ) = (scope.coordinated_taps, operation)
            && choice.0 == selected
            && last
        {
            scope.coordinated_taps = Some(Stage::Tapped);
            return Ok(());
        }
        if let (
            Some(Stage::LandLoop(player)),
            O::ChooseObjects {
                player: P::Bound(chooser),
                objects,
                count: ir::Count::UpTo(ir::Expr::Multiply(ratio, tapped)),
                constraints,
            },
        ) = (scope.coordinated_taps, operation)
            && chooser.0 == player
            && constraints.is_empty()
            && result.0 < u32::MAX - 1
            && last
            && matches!(
                objects.battlefield_filter(),
                Some(F::Subtype(SubType::Plains))
            )
            && matches!(ratio.as_ref(), ir::Expr::Constant(2))
            && matches!(tapped.as_ref(), ir::Expr::Earlier { what: ir::EarlierObjects::Tapped, measure: ir::ObjectMeasure::Count, result: None, filter: None, by: Some(P::Bound(actor)) } if actor.0 == player)
        {
            scope.coordinated_taps = Some(Stage::Lands(result.0));
            return Ok(());
        }
        if let (
            Some(Stage::Lands(chosen)),
            O::Destroy {
                objects,
                regeneration: true,
            },
        ) = (scope.coordinated_taps, operation)
            && last
            && matches!(objects.battlefield_filter(), Some(F::AllOf(filters)) if matches!(filters.as_slice(), [F::Subtype(SubType::Plains), F::InSet(set)] if matches!(set.as_ref(), S::Unselected(id) if id.0 == chosen)))
        {
            let program = crate::compiler_discard::lower_each_player_resource_sequence(
                vizier_rules::ResourceSequenceKind::<u16>::CoordinatedTapAndLandDestruction,
            );
            if scope.emitter.install_unbound_sole_program(program) {
                scope.coordinated_taps = None;
                return Ok(());
            }
        }
    }
    Err(lowering.refuse(
        "Instruction",
        instruction,
        NodeCapability::Binding("coordinated tap and land selection"),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{CompilePath, bindings::Resolution};
    use super::*;
    use serde_json::{Value, json};
    use vizier_rules::{ActionKind, Operation, ProgramKind, ResourceSequenceKind};

    fn body() -> Value {
        serde_json::from_str(r#"{"instructions":[{"args":{"binding":0,"body":{"instructions":[{"args":{"operation":{"args":{"constraints":[],"count":"AnyNumber","objects":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":"White","kind":"Color"},{"args":{"args":{"args":0,"kind":"Bound"},"kind":"One"},"kind":"ControlledBy"},{"args":{"kind":"Tapped"},"kind":"Not"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"player":{"args":0,"kind":"Bound"}},"kind":"ChooseObjects"},"result":0},"kind":"Effect"},{"args":{"operation":{"args":{"objects":{"args":0,"kind":"Selected"},"tapped":true},"kind":"SetTapped"},"result":4294967295},"kind":"Effect"}]},"in_chosen_direction":false,"players":{"kind":"All"},"starting_with":null},"kind":"ForEachPlayer"},{"args":{"binding":0,"body":{"instructions":[{"args":{"operation":{"args":{"constraints":[],"count":{"UpTo":{"args":[{"args":2,"kind":"Constant"},{"args":{"by":{"args":0,"kind":"Bound"},"filter":null,"measure":"Count","result":null,"what":"Tapped"},"kind":"Earlier"}],"kind":"Multiply"}},"objects":{"args":{"filter":{"args":"Plains","kind":"Subtype"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"player":{"args":0,"kind":"Bound"}},"kind":"ChooseObjects"},"result":1},"kind":"Effect"}]},"in_chosen_direction":false,"players":{"kind":"All"},"starting_with":null},"kind":"ForEachPlayer"},{"args":{"operation":{"args":{"objects":{"args":{"filter":{"args":[{"args":"Plains","kind":"Subtype"},{"args":{"args":1,"kind":"Unselected"},"kind":"InSet"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"regeneration":true},"kind":"Destroy"},"result":4294967294},"kind":"Effect"}]}"#).unwrap()
    }

    fn lower(value: Value) -> Lowered<vizier_rules::Program> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)?;
        Ok(scope.emitter.finish(ProgramKind::Resolution))
    }

    #[test]
    fn coordinated_selection_binds_each_player_and_each_receipt() {
        let value = body();
        let program = lower(value.clone()).unwrap();
        assert_eq!(
            program.all_players_resource_sequence(),
            Some(ResourceSequenceKind::CoordinatedTapAndLandDestruction)
        );
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::EachPlayerResourceSequence,
                continuation_slot: Some(0),
                ..
            }
        )));
        for path in [
            "/instructions/0/args/body/instructions/0/args/operation/args/player/args",
            "/instructions/0/args/body/instructions/0/args/operation/args/objects/args/filter/args/2/args/args/args",
            "/instructions/0/args/body/instructions/1/args/operation/args/objects/args",
            "/instructions/1/args/body/instructions/0/args/operation/args/player/args",
            "/instructions/1/args/body/instructions/0/args/operation/args/count/UpTo/args/1/args/by/args",
            "/instructions/2/args/operation/args/objects/args/filter/args/1/args/args",
        ] {
            let mut invalid = value.clone();
            *invalid.pointer_mut(path).expect(path) = json!(99);
            assert!(lower(invalid).is_err(), "{path}");
        }
    }

    #[test]
    fn colored_targeting_rejects_unrepresented_stack_restrictions() {
        let ability: Value = serde_json::from_str(r#"{"args":{"affected":{"Objects":{"args":{"kind":"Source"},"kind":"One"}},"changes":[{"args":{"Prohibit":{"BeTargeted":{"args":[{"args":"Spell","kind":"OnStack"},{"args":"White","kind":"Color"}],"kind":"AllOf"}}},"kind":"Rule"},{"args":{"Prohibit":{"BeTargeted":{"args":[{"args":{"args":"Spell","kind":"OnStack"},"kind":"Not"},{"args":{"args":"White","kind":"Color"},"kind":"AbilityOf"}],"kind":"AllOf"}}},"kind":"Rule"}],"kind":"Ordinary"},"kind":"Static"}"#).unwrap();
        let lower = |ability: &Value| {
            let ability: ir::Ability = serde_json::from_value(ability.clone()).unwrap();
            super::super::frame::lower_ability(&mut Lowering::default(), &ability)
        };
        assert!(lower(&ability).is_ok());
        let spells = "/args/changes/0/args/Prohibit/BeTargeted/args";
        let with = |term: Value| {
            let mut ability = ability.clone();
            ability
                .pointer_mut(spells)
                .and_then(Value::as_array_mut)
                .unwrap()
                .push(term);
            ability
        };
        // "White creature spells" is a prohibition over a predicate of the
        // targeting spell.
        let narrowed = lower(&with(json!({"kind":"CardType","args":"Creature"}))).unwrap();
        let super::super::NodeAbility::Group(group) = narrowed else {
            panic!("{narrowed:?}");
        };
        assert!(group.parts.iter().any(|part| matches!(
            &part.ability,
            super::super::NodeAbility::Static(node)
                if node.program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::EmitProhibition {
                        act: vizier_rules::ProhibitedAct::BeTargeted(vizier_rules::TargetedBy {
                            spells: true,
                            abilities: false,
                            opponents: false,
                        }),
                        predicate: Some(_),
                        ..
                    }
                ))
        )));
        // One term cannot name both spells and abilities of a source.
        let mixed = with(json!({"kind":"AbilityOf","args":{"kind":"Color","args":"White"}}));
        assert!(lower(&mixed).is_err());
        // A color alone does not say whether it is the color of the stack
        // object or of its source.
        let mut unnamed = ability.clone();
        *unnamed.pointer_mut(spells).unwrap() = json!([{"kind":"Color","args":"White"}]);
        assert!(lower(&unnamed).is_err());
    }

    #[test]
    fn raiding_party_compiles_to_coordinated_program_and_color_restrictions() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"1d9b8859-14e3-4bbe-ad92-916b25a37b31", "name":"Raiding Party", "layout":"normal", "mana_cost":"{2}{R}", "type_line":"Enchantment",
            "oracle_text":"This enchantment can't be the target of white spells or abilities from white sources.\nSacrifice an Orc: Each player may tap any number of untapped white creatures they control. For each creature tapped this way, that player chooses up to two Plains. Then destroy all Plains that weren't chosen this way by any player."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let activated = card
            .abilities
            .iter()
            .find(|ability| {
                ability.program.all_players_resource_sequence()
                    == Some(ResourceSequenceKind::CoordinatedTapAndLandDestruction)
            })
            .unwrap();
        assert!(activated.spec.targets.is_empty());
        let static_ability = card
            .abilities
            .iter()
            .find(|ability| ability.static_selector.is_some())
            .unwrap();
        assert_eq!(
            vizier_content_magic::decode_static_operations(&static_ability.program).unwrap(),
            vec![
                crate::StaticOperation::CantBeTargetedByColor {
                    origin: crate::StaticTargetingOrigin::Spell,
                    color: crate::ManaColor::White
                },
                crate::StaticOperation::CantBeTargetedByColor {
                    origin: crate::StaticTargetingOrigin::Ability,
                    color: crate::ManaColor::White
                },
            ]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
