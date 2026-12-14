//! Open-world weather: rain showers and thunderstorms on a deterministic schedule, with
//! lightning flashes and thunder that arrives later the farther the strike.

/// Weather choice (F1 debug menu); `Auto` follows the schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeatherMode {
    #[default]
    Auto,
    Clear,
    Rain,
    Storm,
}

impl WeatherMode {
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Rain,
            Self::Rain => Self::Storm,
            Self::Storm => Self::Clear,
            Self::Clear => Self::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (showers come and go)",
            Self::Clear => "Clear",
            Self::Rain => "Rain",
            Self::Storm => "Thunderstorm",
        }
    }
}

/// Length of one weather period (s of play).
pub const WEATHER_PERIOD: f32 = 240.0;
/// Fade between two periods (s).
const WEATHER_FADE: f32 = 45.0;

fn hash01(k: i64) -> f32 {
    let mut z = (k as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

/// `(rain, storm)` of weather period `k`.
fn period(k: i64) -> (f32, f32) {
    match k {
        i64::MIN..=0 => (0.0, 0.0),
        // The first shower comes early (4 to 8 minutes into a session).
        1 => (0.65, 0.0),
        _ => {
            if hash01(k) < 0.32 {
                let rain = 0.45 + 0.55 * hash01(k + 977);
                let storm = if hash01(k + 31) < 0.4 { 1.0 } else { 0.0 };
                (rain.max(storm * 0.85), storm)
            } else {
                (0.0, 0.0)
            }
        }
    }
}

/// Scheduled `(rain, storm)` at play time `t`, faded across period changes.
pub fn schedule(t: f32) -> (f32, f32) {
    let k = (t / WEATHER_PERIOD).floor() as i64;
    let into = t - k as f32 * WEATHER_PERIOD;
    let (cr, cs) = period(k);
    let (pr, ps) = period(k - 1);
    let w = (into / WEATHER_FADE).clamp(0.0, 1.0);
    let w = w * w * (3.0 - 2.0 * w);
    (pr + (cr - pr) * w, ps + (cs - ps) * w)
}

#[derive(Debug, Clone)]
pub struct Weather {
    pub mode: WeatherMode,
    /// Smoothed rain intensity `[0, 1]` (where rain can fall).
    pub rain: f32,
    /// Smoothed thunderstorm weight `[0, 1]`.
    pub storm: f32,
    /// Lightning brightness `[0, 1]`, decaying.
    pub flash: f32,
    next_strike: f32,
    /// Thunder on its way: `(seconds left, distance km)`.
    pending: Vec<(f32, f32)>,
    rng: u64,
    second_flash: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self { mode: WeatherMode::Auto, rain: 0.0, storm: 0.0, flash: 0.0, next_strike: 6.0, pending: Vec::new(), rng: 0x5EED_7A1D, second_flash: 0.0 }
    }
}

impl Weather {
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn target(&self, t: f32) -> (f32, f32) {
        match self.mode {
            WeatherMode::Auto => schedule(t),
            WeatherMode::Clear => (0.0, 0.0),
            WeatherMode::Rain => (0.75, 0.0),
            WeatherMode::Storm => (1.0, 1.0),
        }
    }

    /// Advances the weather; `exposed` says whether the sky is overhead (open world, outdoors).
    /// Returns the distances (km) of thunderclaps that reach the player this frame.
    pub fn update(&mut self, dt: f32, t: f32, exposed: bool) -> Vec<f32> {
        let (tr, ts) = self.target(t);
        let k = 1.0 - (-dt * 0.35).exp();
        self.rain += (tr - self.rain) * k;
        self.storm += (ts - self.storm) * k;
        self.flash *= (-dt * 9.0).exp();
        if self.second_flash > 0.0 {
            self.second_flash -= dt;
            if self.second_flash <= 0.0 {
                self.flash = self.flash.max(0.7);
            }
        }
        if self.storm > 0.5 && exposed {
            self.next_strike -= dt;
            if self.next_strike <= 0.0 {
                self.next_strike = 7.0 + self.rand() * 18.0;
                let distance = 0.15 + self.rand() * 2.85;
                self.flash = (1.15 - distance * 0.3).clamp(0.3, 1.0);
                if self.rand() < 0.5 {
                    self.second_flash = 0.12;
                }
                // Sound travels ~3 s per km.
                self.pending.push((distance * 2.9, distance));
            }
        }
        let mut out = Vec::new();
        self.pending.retain_mut(|(left, d)| {
            *left -= dt;
            if *left <= 0.0 {
                out.push(*d);
                false
            } else {
                true
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_has_showers_and_clear_spells() {
        let samples: Vec<(f32, f32)> = (0..2000).map(|i| schedule(i as f32 * 30.0)).collect();
        let rainy = samples.iter().filter(|s| s.0 > 0.3).count();
        let stormy = samples.iter().filter(|s| s.1 > 0.5).count();
        assert!(rainy > 200 && rainy < 1200, "rainy samples {rainy}");
        assert!(stormy > 30, "stormy samples {stormy}");
        assert_eq!(schedule(10.0), (0.0, 0.0), "sessions start dry");
        assert!(schedule(WEATHER_PERIOD + 100.0).0 > 0.5, "first shower");
        // Smooth: no jump larger than a fade step between 1 s samples.
        for i in 0..20_000 {
            let a = schedule(i as f32);
            let b = schedule(i as f32 + 1.0);
            assert!((a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05);
        }
    }

    #[test]
    fn storms_strike_and_thunder_follows_the_flash() {
        let mut w = Weather { mode: WeatherMode::Storm, ..Default::default() };
        let mut flashes = 0;
        let mut thunders = 0;
        let mut was_bright = false;
        for i in 0..(60 * 180) {
            let claps = w.update(1.0 / 60.0, i as f32 / 60.0, true);
            thunders += claps.len();
            if w.flash > 0.25 && !was_bright {
                flashes += 1;
            }
            was_bright = w.flash > 0.25;
        }
        assert!(w.rain > 0.9 && w.storm > 0.9);
        assert!(flashes >= 5, "flashes {flashes}");
        assert!(thunders >= 5, "thunders {thunders}");
        // Sheltered: no new strikes.
        let mut w2 = Weather { mode: WeatherMode::Storm, ..Default::default() };
        let n: usize = (0..3600).map(|i| w2.update(1.0 / 60.0, i as f32 / 60.0, false).len()).sum();
        assert_eq!(n, 0);
    }
}
