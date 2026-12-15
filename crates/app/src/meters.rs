//! Làm mượt đồng hồ mức: lên tức thì, xuống chậm; giữ đỉnh vài trăm ms rồi tụt.

use std::time::Duration;

/// Tốc độ rơi của mức hiển thị (dB mỗi giây).
const FALL_DB_PER_S: f32 = 40.0;
/// Giữ đỉnh trước khi tụt.
const HOLD: Duration = Duration::from_millis(900);
const HOLD_FALL_DB_PER_S: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterState {
    pub level_db: f32,
    pub hold_db: f32,
    hold_age: Duration,
}

impl MeterState {
    pub const fn new(floor_db: f32) -> Self {
        Self {
            level_db: floor_db,
            hold_db: floor_db,
            hold_age: Duration::ZERO,
        }
    }

    /// `peak_db` là đỉnh đo được từ lần cập nhật trước, `dt` là thời gian trôi qua.
    pub fn update(&mut self, peak_db: f32, dt: Duration, floor_db: f32) {
        let s = dt.as_secs_f32();
        self.level_db = if peak_db >= self.level_db {
            peak_db
        } else {
            (self.level_db - FALL_DB_PER_S * s)
                .max(peak_db)
                .max(floor_db)
        };
        if peak_db >= self.hold_db {
            self.hold_db = peak_db;
            self.hold_age = Duration::ZERO;
        } else {
            self.hold_age += dt;
            if self.hold_age > HOLD {
                self.hold_db = (self.hold_db - HOLD_FALL_DB_PER_S * s).max(floor_db);
            }
        }
    }

    /// Còn đang chuyển động (cần vẽ lại) hay đã nằm đáy.
    pub fn is_settled(&self, floor_db: f32) -> bool {
        self.level_db <= floor_db && self.hold_db <= floor_db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: f32 = -60.0;
    const TICK: Duration = Duration::from_millis(33);

    #[test]
    fn rises_instantly_and_falls_gradually() {
        let mut m = MeterState::new(FLOOR);
        m.update(-6.0, TICK, FLOOR);
        assert_eq!(m.level_db, -6.0);
        m.update(FLOOR, TICK, FLOOR);
        assert!(m.level_db < -6.0 && m.level_db > -10.0);
    }

    #[test]
    fn hold_stays_then_decays_and_everything_settles() {
        let mut m = MeterState::new(FLOOR);
        m.update(-3.0, TICK, FLOOR);
        for _ in 0..20 {
            m.update(FLOOR, TICK, FLOOR); // ~660 ms
        }
        assert_eq!(m.hold_db, -3.0);
        for _ in 0..400 {
            m.update(FLOOR, TICK, FLOOR);
        }
        assert!(m.is_settled(FLOOR));
    }
}
