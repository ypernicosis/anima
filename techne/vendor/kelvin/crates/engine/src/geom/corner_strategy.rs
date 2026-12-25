// Port of KiCad 10.0.8 libs/kimath/include/geometry/corner_strategy.h.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerStrategy {
    AllowAcuteCorners,
    ChamferAcuteCorners,
    RoundAcuteCorners,
    ChamferAllCorners,
    RoundAllCorners,
}
