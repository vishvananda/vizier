//! State-dependent inputs to the single entry counter collector.
use vizier_content_magic::ProgramId;

#[derive(Default)]
pub(crate) struct EntryCounterContext<'query> {
    pub chosen_x: Option<crate::state::GameInt>,
    pub creature_died: bool,
    pub revolt: bool,
    pub mana: crate::game::mana_spent::CastingMana,
    pub kicked: bool,
    pub sunburst_counter: Option<vizier_content_magic::CounterKind>,
    pub opponents_damage: i64,
    /// Runs a count program and reads its register.
    pub prospective_count:
        Option<&'query dyn Fn(ProgramId, u16) -> Result<i64, crate::CardPackError>>,
    /// Asks the condition program of a conditional entry replacement. Without
    /// it, no conditional replacement applies.
    pub condition: Option<&'query dyn Fn(ProgramId) -> Result<bool, crate::CardPackError>>,
}
