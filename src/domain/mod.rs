//! The rules, without macOS or egui: when to move and along which path.

pub mod motion;
pub mod session;

/// Uniform random value in `lo..hi`.
fn rand_range(rng: &mut fastrand::Rng, lo: f64, hi: f64) -> f64 {
    lo + rng.f64() * (hi - lo)
}
