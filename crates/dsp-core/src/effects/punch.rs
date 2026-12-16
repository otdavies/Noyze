//! Punch: a level-independent transient shaper.
//!
//! Attack: ratio (in dB) of a fast to a slow attack follower, positive only
//! while a hit is rising. Sustain: ratio of a slow-release to a fast-release
//! follower, positive in the tail after a hit. Both are stereo-linked, so the
//! image never shifts, and the result is energy-matched to the input.

use crate::audio::{energy_match_gain, fast_db_to_gain, fast_gain_to_db, one_pole_coeff, Stereo};
use crate::config::PunchConfig;

struct Follower {
    att: f32,
    rel: f32,
    v: f32,
}

impl Follower {
    fn new(att_ms: f32, rel_ms: f32, sr: u32) -> Self {
        Self { att: one_pole_coeff(att_ms, sr), rel: one_pole_coeff(rel_ms, sr), v: 0.0 }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let c = if x > self.v { self.att } else { self.rel };
        self.v = c * self.v + (1.0 - c) * x;
        self.v
    }
}

pub fn process(st: &mut Stereo, sr: u32, cfg: &PunchConfig) {
    let attack = cfg.attack.clamp(-1.0, 1.0);
    let sustain = cfg.sustain.clamp(-1.0, 1.0);
    if attack.abs() < 1e-3 && sustain.abs() < 1e-3 {
        return;
    }
    let before = st.mean_square();
    let mut fast_a = Follower::new(0.3, 60.0, sr);
    let mut slow_a = Follower::new(25.0, 60.0, sr);
    let mut fast_r = Follower::new(0.3, 25.0, sr);
    let mut slow_r = Follower::new(0.3, 300.0, sr);
    let smooth = one_pole_coeff(0.8, sr);
    let mut g_db = 0.0f32;
    const MAX_DB: f32 = 9.0;

    for i in 0..st.len() {
        let x = st.l[i].abs().max(st.r[i].abs()) + 1e-9;
        let hit = fast_gain_to_db(fast_a.tick(x) / slow_a.tick(x)).clamp(0.0, 24.0);
        let tail = fast_gain_to_db(slow_r.tick(x) / fast_r.tick(x)).clamp(0.0, 24.0);
        let target = (attack * hit * 0.8 + sustain * tail * 0.5).clamp(-MAX_DB, MAX_DB);
        g_db = smooth * g_db + (1.0 - smooth) * target;
        let g = fast_db_to_gain(g_db);
        st.l[i] *= g;
        st.r[i] *= g;
    }
    st.scale(energy_match_gain(before, st.mean_square()));
}
