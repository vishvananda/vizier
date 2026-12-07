#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DelayedObjectEvent {
    ZoneChange {
        from_zone: AbilityZone,
        to_zone: AbilityZone,
    },
    ZoneChangeOrUntap {
        from_zone: AbilityZone,
        to_zone: AbilityZone,
    },
    ControllerChange,
    SpellCast {
        controller_scope: TriggerControllerScope,
        object_filter: Box<TargetSpecPredicate>,
    },
}
