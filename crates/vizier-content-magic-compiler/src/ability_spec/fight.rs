/// Which creature supplies one side of a fight effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FightParticipant {
    Source,
    TargetGroup(u16),
}
