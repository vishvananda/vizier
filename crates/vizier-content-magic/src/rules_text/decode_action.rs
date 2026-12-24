impl<'a> ProgramDecoder<'a> {
    pub(in crate::rules_text) fn action(
        &self,
        expected: ActionKind,
    ) -> Result<&'a [Register], RulesTextErrorKind> {
        let mut found = None;
        let mut count = 0_usize;
        for operation in &self.program.operations {
            match operation {
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                } => {}
                Operation::ApplyAction { kind, inputs, .. } => {
                    count += 1;
                    if *kind == expected {
                        found = Some(inputs.as_slice());
                    }
                }
                Operation::ProposeEvent { .. }
                | Operation::ProposeEventWithResult { .. }
                | Operation::NativeCall { .. }
                | Operation::EmitContribution { .. }
                | Operation::EmitSpellCostAdjustment { .. }
                | Operation::ChangeSpell { .. }
                | Operation::EmitPlayPermission { .. }
                | Operation::EmitProtection { .. }
                | Operation::EmitProhibition { .. }
                | Operation::EmitGraveyardExile { .. }
                | Operation::EmitDamageRule { .. }
                | Operation::EmitRestriction { .. }
                | Operation::ReplaceDamage { .. }
                | Operation::If { .. }
                | Operation::ForEach { .. }
                | Operation::Simultaneous { .. } => count += 1,
                _ => {}
            }
        }
        found
            .filter(|_| count == 1)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "one expected typed action",
            ))
    }
}
