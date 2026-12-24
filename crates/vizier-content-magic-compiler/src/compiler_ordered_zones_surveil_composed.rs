use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::ability_spec::{AbilitySpec, EffectPlayer, EffectSpec};
use crate::{AbilityKind, ZoneMoveDestination, ZoneMovePlacement};

fn surveil_count(effect: &EffectSpec) -> Option<u16> {
    let EffectSpec::ReorderRegionTop {
        count,
        destination:
            Some(ZoneMoveDestination::PlayerRegion {
                region: vizier_rules::RegionKind::Graveyard,
                player: EffectPlayer::AbilityController,
                placement: ZoneMovePlacement::Top,
            }),
    } = effect
    else {
        return None;
    };
    (1..=MAXIMUM_BOUNDED_ITEMS)
        .contains(count)
        .then_some(*count)
}

pub(crate) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    if spec.kind != AbilityKind::Spell || spec.effects.len() != 2 {
        return None;
    }
    surveil_count(spec.effects.last()?)?;
    let mut primary = spec.clone();
    primary.effects.pop();
    Some(primary)
}

pub(crate) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell || spec.effects.len() != 2 {
        return None;
    }
    let count = surveil_count(spec.effects.last()?)?;
    let mut primary_spec = spec.clone();
    primary_spec.effects.pop();
    let mut program = crate::compiler::lower_one_effect_spec(&primary_spec)?;
    if program.kind != ProgramKind::Resolution
        || program
            .required_capabilities
            .contains(&Capability::PlayerDecision)
        || !matches!(program.operations.last(), Some(Operation::Return))
    {
        return None;
    }

    let mut remaining_targets = spec
        .targets
        .iter()
        .map(|target| usize::from(target.maximum))
        .sum::<usize>();
    let mut next_register = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let controller = program
        .parameters
        .iter()
        .find(|parameter| {
            if matches!(parameter.value_type, ValueType::Player | ValueType::Target) {
                if remaining_targets == 0 {
                    return parameter.value_type == ValueType::Player;
                }
                remaining_targets -= 1;
            }
            false
        })
        .copied();
    let controller = if let Some(controller) = controller {
        controller
    } else {
        let controller = Register::new(next_register, ValueType::Player);
        next_register = next_register.checked_add(1)?;
        let insertion = program
            .parameters
            .iter()
            .position(|parameter| parameter.value_type == ValueType::Ability)
            .unwrap_or(program.parameters.len());
        program.parameters.insert(insertion, controller);
        controller
    };
    let library = Register::new(next_register, ValueType::Region);
    let graveyard = Register::new(next_register.checked_add(1)?, ValueType::Region);
    let amount = Register::new(next_register.checked_add(2)?, ValueType::Int);

    let mut surveil_spec = spec.clone();
    surveil_spec.effects = vec![spec.effects.last()?.clone()];
    let tail = super::lower_effects(&surveil_spec)?;
    program.operations.pop();
    program.operations.extend(super::operations(
        controller, library, graveyard, amount, count,
    ));
    program
        .required_capabilities
        .extend(tail.required_capabilities);
    Some(program)
}

#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{ActionKind, Operation, RegionKind};

    pub(crate) fn assigned_primary_effects_keep_the_trailing_surveil() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let reminder =
            " (Look at the top card of your library. You may put it into your graveyard.)";
        let cards = [
            (
                "Generic Mephitic Effect",
                "{1}{B}",
                "Sorcery",
                "All creatures get -1/-1 until end of turn.",
            ),
            (
                "Generic Counter Effect",
                "{1}{U}{B}",
                "Instant",
                "Counter target spell.",
            ),
            (
                "Generic Token Effect",
                "{1}{U}{R}",
                "Instant",
                "Create a 3/3 blue and red Elemental creature token.",
            ),
            (
                "Generic Return Effect",
                "{1}{U}",
                "Instant",
                "Return target creature to its owner's hand.",
            ),
        ];

        for (index, (name, mana_cost, card_type, primary_text)) in cards.into_iter().enumerate() {
            let oracle_text = format!("{primary_text}\nSurveil 1.{reminder}");
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-00000000030{index}"),
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": card_type,
                "oracle_text": oracle_text,
                "keywords": ["Surveil"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset)
                .expect("primary effect and trailing surveil compile as one spell");
            let [ability] = compiled.abilities.as_slice() else {
                panic!("both clauses belong to one spell ability")
            };
            let program = &ability.program;
            let inputs = program
                .operations
                .iter()
                .find_map(|operation| match operation {
                    Operation::ApplyAction {
                        kind: ActionKind::ReorderRegionTop,
                        inputs,
                        ..
                    } => Some(inputs),
                    _ => None,
                })
                .expect("surveil reorder action");
            assert!(
                program.operations.iter().any(|operation| matches!(
                    operation, Operation::ConstInt { out, value: 1 } if *out == inputs[2]
                )),
                "{name}"
            );
            assert!(program.operations.iter().any(|operation| matches!(
                operation, Operation::ResolveRegion { out, kind: RegionKind::Graveyard, .. } if *out == inputs[3]
            )), "{name}");
            assert!(
                vizier_content_magic::sequence_staging::stages_scry_in_sequence(program),
                "{name}"
            );

            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{name}: {:?}", report.errors);
            let rendered = report.plain_text(&catalog).expect("rendered text");
            assert_eq!(rendered, format!("{primary_text}\nSurveil 1."), "{name}");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("codec roundtrip");
            assert_eq!(loaded.catalog.programs, catalog.programs, "{name}");
        }
    }
}
