/// Whether this spell elected the second kicker cost that it prints (rule
/// 702.33b). `times_kicked` counts both kickers (702.33d).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SecondKickerPayment {
    #[default]
    Unpaid,
    Paid,
}
