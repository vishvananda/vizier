//! Read the amount of an identified bushido ability from its typed programs.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    PermanentType, StaticOperation, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DurationKind, MAXIMUM_BOUNDED_ITEMS,
    ObjectPredicate, Operation, Program, ProgramKind, QueryKind, RegionKind, SelectorKind,
    ValueType,
};

/// The printed number or the live, all-players count defining it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BushidoAmount {
    Fixed(u16),
    AttackingCreatures,
}

/// A missing catalog identity or a bushido program this reader cannot establish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BushidoAmountError {
    MissingAbility,
    AbilityIdentityMismatch,
    MissingMechanic,
    InvalidMechanic,
    MalformedFixed,
    UnsupportedDynamic,
}

impl DefinitionCatalog {
    /// Identify a catalog ability, then decode its bushido amount. `None` means
    /// a known non-bushido mechanic.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing or mismatched catalog entry, a malformed
    /// mechanic or a bushido amount whose program cannot be evaluated here.
    pub fn bushido_amount(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<Option<BushidoAmount>, BushidoAmountError> {
        let registered = self
            .ability(ability.id)
            .ok_or(BushidoAmountError::MissingAbility)?;
        if registered != ability {
            return Err(BushidoAmountError::AbilityIdentityMismatch);
        }
        let mechanic = self
            .registries
            .mechanics
            .get(ability.mechanic)
            .ok_or(BushidoAmountError::MissingMechanic)?;
        if mechanic.external_id.trim().is_empty() {
            return Err(BushidoAmountError::InvalidMechanic);
        }
        match mechanic.external_id.as_str() {
            "keyword.bushido" => {
                let value = crate::decode_bushido(self, ability)
                    .and_then(|amount| u16::try_from(amount).ok())
                    .ok_or(BushidoAmountError::MalformedFixed)?;
                Ok(Some(BushidoAmount::Fixed(value)))
            }
            "keyword.bushido.read" => {
                if !dynamic_ability(self, ability) {
                    return Err(BushidoAmountError::UnsupportedDynamic);
                }
                Ok(Some(BushidoAmount::AttackingCreatures))
            }
            _ => Ok(None),
        }
    }
}

fn dynamic_ability(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let trigger = TriggerDefinition {
        event: TriggerEventKind::BecomesBlocking,
        additional_events: vec![TriggerEventKind::BecomesBlocked],
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&trigger)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.traits != [AbilityTrait::TriggeredAbility].into()
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
    {
        return false;
    }
    let [continuous] = ability.programs.continuous.as_slice() else {
        return false;
    };
    let Some(continuous) = catalog.program(*continuous) else {
        return false;
    };
    if !matches!(
        crate::decode_static_operation(continuous),
        Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    ) {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    ability.captures == program.captures && attacking_count_program(program)
}

// The full resolution has only a public battlefield selection, an unqualified
// attacking-creature filter, its size, and the source's equal pump.
fn attacking_count_program(program: &Program) -> bool {
    let captures = [
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
        CaptureSpec {
            tag: 2,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ];
    let [source, ability] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: candidates,
            selector: SelectorKind::ObjectsInRegion,
            inputs: region_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::SelectMatching {
            out: selected,
            objects,
            predicate: ObjectPredicate::All(parts),
            inputs: filter_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: count_inputs,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: toughness,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let registers = [
        source.index,
        ability.index,
        region.index,
        candidates.index,
        selected.index,
        count.index,
        duration.index,
    ];
    let unique_registers = registers
        .iter()
        .enumerate()
        .all(|(i, value)| !registers[..i].contains(value));
    unique_registers
        && program.kind == ProgramKind::TriggerResolution
        && program.captures == captures
        && program.required_capabilities
            == [
                Capability::CandidateSelection,
                Capability::RegionQuery,
                Capability::CoreAction(ActionKind::CreateContinuousEffect),
            ]
            .into()
        && source.value_type == ValueType::Object
        && ability.value_type == ValueType::Ability
        && region.value_type == ValueType::Region
        && candidates.value_type == ValueType::ObjectSet
        && selected.value_type == ValueType::ObjectSet
        && count.value_type == ValueType::Int
        && duration.value_type == ValueType::Duration
        && region_inputs.as_slice() == [*region]
        && *objects == *candidates
        && filter_inputs.is_empty()
        && parts.len() == 2
        && parts.contains(&ObjectPredicate::CardTypes(
            PermanentType::Creature.runtime_bit(),
        ))
        && parts.contains(&ObjectPredicate::Attacking)
        && count_inputs.as_slice() == [*selected]
        && target == source
        && power == count
        && toughness == count
        && action_inputs.as_slice() == [*ability, *duration]
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Register};

    fn attacking_program() -> Program {
        let source = Register::new(0, ValueType::Object);
        let ability = Register::new(1, ValueType::Ability);
        let region = Register::new(2, ValueType::Region);
        let candidates = Register::new(3, ValueType::ObjectSet);
        let selected = Register::new(4, ValueType::ObjectSet);
        let count = Register::new(5, ValueType::Int);
        let duration = Register::new(6, ValueType::Duration);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![source, ability],
            captures: vec![
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
                CaptureSpec {
                    tag: 2,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
            ],
            required_capabilities: [
                Capability::RegionQuery,
                Capability::CandidateSelection,
                Capability::CoreAction(ActionKind::CreateContinuousEffect),
            ]
            .into(),
            operations: vec![
                Operation::ResolveRegion {
                    out: region,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::Select {
                    out: candidates,
                    selector: SelectorKind::ObjectsInRegion,
                    inputs: vec![region],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::SelectMatching {
                    out: selected,
                    objects: candidates,
                    predicate: ObjectPredicate::All(vec![
                        ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                        ObjectPredicate::Attacking,
                    ]),
                    inputs: vec![],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Query {
                    out: count,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![selected],
                },
                Operation::Capture {
                    capture_tag: 0,
                    value: source,
                },
                Operation::Capture {
                    capture_tag: 1,
                    value: count,
                },
                Operation::Capture {
                    capture_tag: 2,
                    value: count,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::UntilEndOfTurn,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        }
    }

    #[test]
    fn attacking_count_requires_exact_public_set_and_equal_captures() {
        let program = attacking_program();
        assert!(attacking_count_program(&program));
        let mut other = program.clone();
        if let Operation::SelectMatching { predicate, .. } = &mut other.operations[2] {
            *predicate = ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
        }
        assert!(!attacking_count_program(&other));
        let mut other = program.clone();
        if let Operation::Capture { value, .. } = &mut other.operations[6] {
            *value = Register::new(7, ValueType::Int);
        }
        assert!(!attacking_count_program(&other));
        let mut other = program.clone();
        if let Operation::ResolveRegion { kind, .. } = &mut other.operations[0] {
            *kind = RegionKind::Graveyard;
        }
        assert!(!attacking_count_program(&other));
        let mut other = program;
        other.operations.insert(7, Operation::Return);
        assert!(!attacking_count_program(&other));
    }

    #[test]
    fn catalog_requires_registered_identity_and_reports_non_bushido() {
        let catalog = crate::test_packs::slice().catalog;
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| {
                catalog
                    .registries
                    .mechanics
                    .get(ability.mechanic)
                    .is_some_and(|entry| {
                        entry.external_id != "keyword.bushido"
                            && entry.external_id != "keyword.bushido.read"
                    })
            })
            .expect("a non-bushido ability");
        assert_eq!(catalog.bushido_amount(ability), Ok(None));
        let mut changed = ability.clone();
        changed.ordinal = changed.ordinal.wrapping_add(1);
        assert_eq!(
            catalog.bushido_amount(&changed),
            Err(BushidoAmountError::AbilityIdentityMismatch)
        );
        changed.id = crate::AbilityDefId::from_index(u32::MAX);
        assert_eq!(
            catalog.bushido_amount(&changed),
            Err(BushidoAmountError::MissingAbility)
        );
    }

    #[test]
    fn missing_mechanic_is_an_error() {
        let mut catalog = crate::test_packs::slice().catalog;
        catalog.abilities[0].mechanic = crate::MechanicId::from_index(u32::MAX);
        assert_eq!(
            catalog.bushido_amount(&catalog.abilities[0]),
            Err(BushidoAmountError::MissingMechanic)
        );
    }

    #[test]
    fn catalog_reads_existing_printed_bushido() {
        let catalog = crate::test_packs::set("CHK").catalog;
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| {
                catalog
                    .registries
                    .mechanics
                    .get(ability.mechanic)
                    .is_some_and(|entry| entry.external_id == "keyword.bushido")
                    && crate::decode_bushido(&catalog, ability).is_some()
            })
            .expect("a printed bushido ability in CHK");
        let amount = u16::try_from(crate::decode_bushido(&catalog, ability).unwrap()).unwrap();
        assert_eq!(
            catalog.bushido_amount(ability),
            Ok(Some(BushidoAmount::Fixed(amount)))
        );
        let index = usize::try_from(ability.id.index()).unwrap();
        let mut malformed = catalog.clone();
        malformed.abilities[index].programs.resolution = None;
        assert_eq!(
            malformed.bushido_amount(&malformed.abilities[index]),
            Err(BushidoAmountError::MalformedFixed)
        );
    }
    #[test]
    fn distinct_printed_bushido_definitions_compose_as_separate_values() {
        let catalog = crate::test_packs::set("CHK").catalog;
        let find = |amount| {
            catalog
                .abilities
                .iter()
                .find(|ability| {
                    catalog.bushido_amount(ability) == Ok(Some(BushidoAmount::Fixed(amount)))
                })
                .expect("printed bushido definition")
        };
        let one = find(1);
        let two = find(2);
        assert_ne!(one.id, two.id);
        let total: u32 = [one, two]
            .into_iter()
            .map(|ability| match catalog.bushido_amount(ability).unwrap() {
                Some(BushidoAmount::Fixed(amount)) => u32::from(amount),
                other => panic!("expected fixed bushido, got {other:?}"),
            })
            .sum();
        assert_eq!(total, 3);
    }
}
