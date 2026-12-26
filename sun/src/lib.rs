//! The engineering behind the page: where the sun is over Kolkata, what a clear sky delivers,
//! how a tracker follows it, and a small battery-limited cruise controller.
use std::f64::consts::PI;

pub const LATITUDE: f64 = 22.57;
pub const LONGITUDE: f64 = 88.36;
/// Indian Standard Time is kept for this meridian.
const IST_MERIDIAN: f64 = 82.5;

/// The sun as a unit vector: east, up, north.
#[derive(Clone, Copy, Debug)]
pub struct Sun {
    pub e: f64,
    pub u: f64,
    pub n: f64,
}

impl Sun {
    pub fn altitude(&self) -> f64 {
        self.u.clamp(-1.0, 1.0).asin().to_degrees()
    }
    /// Degrees clockwise from north.
    pub fn azimuth(&self) -> f64 {
        self.e.atan2(self.n).to_degrees().rem_euclid(360.0)
    }
}

fn declination(day: f64) -> f64 {
    (23.45 * (2.0 * PI * (284.0 + day) / 365.0).sin()).to_radians()
}

/// Hours to add to the clock (IST) to get solar time in Kolkata.
fn solar_offset(day: f64) -> f64 {
    let b = 2.0 * PI * (day - 81.0) / 364.0;
    let equation_of_time = 9.87 * (2.0 * b).sin() - 7.53 * b.cos() - 1.5 * b.sin();
    (4.0 * (LONGITUDE - IST_MERIDIAN) + equation_of_time) / 60.0
}

/// `day` counts from 1 January = 1; `hour` is Indian Standard Time.
pub fn position(day: f64, hour: f64) -> Sun {
    let (sd, cd) = declination(day).sin_cos();
    let (sl, cl) = LATITUDE.to_radians().sin_cos();
    let (sw, cw) = ((hour + solar_offset(day) - 12.0) * PI / 12.0).sin_cos();
    Sun { e: -cd * sw, u: sd * sl + cd * cw * cl, n: sd * cl - cd * cw * sl }
}

/// Sunrise and sunset, in hours of Indian Standard Time.
pub fn daylight(day: f64) -> (f64, f64) {
    let half = (-declination(day).tan() * LATITUDE.to_radians().tan()).acos() * 12.0 / PI;
    let noon = 12.0 - solar_offset(day);
    (noon - half, noon + half)
}

/// Clear-sky irradiance on level ground, W/m² (Haurwitz).
pub fn global(sun: &Sun) -> f64 {
    if sun.u <= 0.001 { 0.0 } else { 1098.0 * sun.u * (-0.059 / sun.u).exp() }
}

/// Clear-sky irradiance on a south-facing plane tilted by `tilt` degrees, W/m².
pub fn on_plane(sun: &Sun, tilt: f64) -> f64 {
    let ghi = global(sun);
    if ghi <= 0.0 {
        return 0.0;
    }
    // Meinel's direct beam, never more than the global value allows
    let air_mass = 1.0 / (sun.u + 0.50572 * (sun.altitude() + 6.07995).powf(-1.6364));
    let beam = (1353.0 * 0.7f64.powf(air_mass.powf(0.678))).min(ghi / sun.u);
    let diffuse = ghi - beam * sun.u;
    let (s, c) = tilt.to_radians().sin_cos();
    beam * (sun.u * c - sun.n * s).max(0.0) + diffuse * (1.0 + c) / 2.0 + 0.2 * ghi * (1.0 - c) / 2.0
}

/// Output of an array in kW, with the 14% system loss PVGIS assumes by default.
pub fn array_kw(kwp: f64, sun: &Sun, tilt: f64) -> f64 {
    kwp * on_plane(sun, tilt) / 1000.0 * 0.86
}

/// Rotation of a north-south single-axis tracker, radians, positive towards the east.
/// Near sunrise and sunset it backtracks, so that no row shades the next.
pub fn tracker(sun: &Sun, ground_cover: f64) -> f64 {
    if sun.u <= 0.0 {
        return 0.0;
    }
    let ideal = sun.e.atan2(sun.u);
    let fit = ideal.cos() / ground_cover;
    let angle = if fit < 1.0 { ideal - ideal.signum() * fit.acos() } else { ideal };
    angle.clamp(-55f64.to_radians(), 55f64.to_radians())
}

/// Steps the controller looks ahead, and the length of one, in seconds.
const AHEAD: usize = 16;
const STEP: f64 = 0.35;

/// An electric car following another one: a Kalman filter reads a noisy gap, and a model predictive
/// controller chooses the acceleration within what the battery may give or take.
pub struct Cruise {
    pub gap: f64,
    pub speed: f64,
    pub accel: f64,
    pub lead: f64,
    /// What the filter believes: gap and closing rate, with their covariance.
    pub belief: [f64; 2],
    covariance: [f64; 3],
    plan: [f64; AHEAD],
    seed: u32,
}

impl Cruise {
    pub const MASS: f64 = 1500.0;
    /// Battery limits, kW.
    pub const DISCHARGE: f64 = 45.0;
    pub const CHARGE: f64 = 30.0;

    pub fn new(speed: f64) -> Self {
        let gap = Self::wanted(speed);
        Cruise { gap, speed, accel: 0.0, lead: speed, belief: [gap, 0.0], covariance: [1.0, 0.0, 1.0], plan: [0.0; AHEAD], seed: 7 }
    }

    /// The gap to hold: a standstill distance plus a time headway.
    pub fn wanted(speed: f64) -> f64 {
        6.0 + 1.5 * speed
    }

    fn drag(speed: f64) -> f64 {
        if speed < 0.05 { 0.0 } else { 150.0 + 0.4 * speed * speed }
    }

    /// Battery power in kW; negative while the car is charging it.
    pub fn power(&self) -> f64 {
        let wheel = (Self::MASS * self.accel + Self::drag(self.speed)) * self.speed / 1000.0;
        // below the charging limit the friction brakes take the rest
        if wheel > 0.0 { wheel / 0.9 } else { (wheel * 0.7).max(-Self::CHARGE) }
    }

    /// The accelerations allowed at this speed by the battery, the tyres and comfort.
    fn limits(speed: f64) -> (f64, f64) {
        let v = speed.max(1.0);
        let most = (Self::DISCHARGE * 0.9 * 1000.0 / v - Self::drag(v)) / Self::MASS;
        (-6.0, most.min(2.0))
    }

    fn noise(&mut self) -> f64 {
        let mut sum = 0.0;
        for _ in 0..4 {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            sum += (self.seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5;
        }
        sum * 0.5
    }

    fn filter(&mut self, dt: f64, own_change: f64) {
        let [gap, rate] = self.belief;
        let [p00, p01, p11] = self.covariance;
        let (gap, rate) = (gap + rate * dt, rate - own_change);
        let q = 0.3 * dt;
        let (p00, p01, p11) = (p00 + 2.0 * dt * p01 + dt * dt * p11 + 0.001, p01 + dt * p11, p11 + q);
        let measured = self.gap + self.noise();
        let (k0, k1) = (p00 / (p00 + 0.35), p01 / (p00 + 0.35));
        let miss = measured - gap;
        self.belief = [gap + k0 * miss, rate + k1 * miss];
        self.covariance = [(1.0 - k0) * p00, (1.0 - k0) * p01, p11 - k1 * p01];
    }

    fn solve(&mut self) -> f64 {
        let [gap0, rate0] = self.belief;
        let v0 = self.speed;
        let lead = (v0 + rate0).max(0.0);
        for _ in 0..60 {
            // roll the plan forward
            let (mut gap, mut v) = (gap0, v0);
            let mut errors = [(0.0, 0.0); AHEAD];
            for (a, e) in self.plan.iter().zip(&mut errors) {
                gap += (lead - v) * STEP - 0.5 * a * STEP * STEP;
                v += a * STEP;
                let short = gap - Self::wanted(v);
                // being too close matters more than being too far
                *e = (short * if short < 0.0 { 0.30 } else { 0.05 }, (v - lead) * 0.5);
            }
            // then walk back for the gradient, and step within the limits
            let (mut by_gap, mut by_speed) = (0.0, 0.0);
            let old = self.plan;
            for i in (0..AHEAD).rev() {
                let (g, s) = errors[i];
                by_gap += g;
                by_speed += s - 1.5 * g;
                let before = if i == 0 { self.accel } else { old[i - 1] };
                let after = if i + 1 < AHEAD { old[i + 1] } else { old[i] };
                let slope = by_speed * STEP - 0.5 * by_gap * STEP * STEP + 0.4 * old[i] + 2.4 * (2.0 * old[i] - before - after);
                let (low, high) = Self::limits(v0);
                self.plan[i] = (old[i] - 0.04 * slope).clamp(low, high);
                // the speed at step i also moves the car during the steps after it
                by_speed -= by_gap * STEP;
            }
        }
        self.plan[0]
    }

    /// Moves everything on by `dt` seconds; the lead car heads for `target` m/s.
    pub fn step(&mut self, dt: f64, target: f64, brake: bool) {
        let rate = if brake { 5.0 } else { 1.4 };
        self.lead = (self.lead + (target - self.lead).clamp(-rate * dt, rate * dt)).max(0.0);
        let ask = self.solve();
        let (low, high) = Self::limits(self.speed);
        self.accel = (self.accel + (ask - self.accel).clamp(-12.0 * dt, 6.0 * dt)).clamp(low, high);
        let before = self.speed;
        self.speed = (self.speed + self.accel * dt).max(0.0);
        if self.speed == 0.0 {
            self.accel = self.accel.max(0.0);
        }
        self.gap += (self.lead - 0.5 * (before + self.speed)) * dt;
        self.filter(dt, self.speed - before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_heights_match_the_almanac() {
        // 90 - latitude ± 23.45 at the solstices
        for (day, height) in [(172.0, 89.1), (355.0, 44.0)] {
            let best = (0..2400).map(|m| position(day, m as f64 / 100.0).altitude()).fold(-90.0, f64::max);
            assert!((best - height).abs() < 0.5, "{day}: {best}");
        }
    }

    #[test]
    fn december_sunrise_in_kolkata() {
        // almanac: about 6:15 to 17:00 with refraction, which this leaves out
        let (up, down) = daylight(360.0);
        assert!((up - 6.27).abs() < 0.12 && (down - 16.97).abs() < 0.12, "{up} {down}");
        assert!(position(360.0, up).altitude().abs() < 0.3);
        assert!((position(360.0, up).azimuth() - 115.0).abs() < 2.0);
    }

    #[test]
    fn a_clear_noon_is_believable() {
        let noon = position(80.0, 11.7);
        assert!((900.0..1080.0).contains(&global(&noon)));
        assert!((2.0..2.7).contains(&array_kw(2.75, &noon, 22.0)));
        assert_eq!(global(&position(80.0, 0.0)), 0.0);
    }

    #[test]
    fn trackers_rest_flat_at_sunrise_and_follow_by_mid_morning() {
        let (up, _) = daylight(80.0);
        assert!(tracker(&position(80.0, up + 0.02), 0.4).abs() < 0.1);
        assert!(tracker(&position(80.0, up + 2.5), 0.4) > 0.6);
        assert!(tracker(&position(80.0, 15.5), 0.4) < -0.6);
    }

    #[test]
    fn a_steady_road_means_a_calm_battery() {
        let mut c = Cruise::new(20.0);
        let mut swing = 0.0f64;
        for i in 0..2400 {
            c.step(0.05, 20.0, false);
            if i > 1200 {
                swing = swing.max(c.accel.abs());
            }
        }
        assert!(swing < 0.25, "still pushing {swing} m/s²");
    }

    #[test]
    fn the_car_settles_brakes_and_respects_the_battery() {
        let mut c = Cruise::new(15.0);
        let (mut nearest, mut most) = (f64::MAX, 0.0f64);
        let mut run = |c: &mut Cruise, seconds: f64, target: f64, brake: bool| {
            for _ in 0..(seconds / 0.05) as usize {
                c.step(0.05, target, brake);
                nearest = nearest.min(c.gap);
                most = most.max(c.power());
            }
        };
        run(&mut c, 60.0, 25.0, false);
        assert!((c.speed - 25.0).abs() < 0.6, "speed {}", c.speed);
        assert!((c.gap - Cruise::wanted(25.0)).abs() < 5.0, "gap {}", c.gap);
        run(&mut c, 25.0, 0.0, true);
        assert!(c.speed < 0.6, "stopped at {}", c.speed);
        run(&mut c, 60.0, 25.0, false);
        assert!(nearest > 2.0, "nearest {nearest}");
        assert!(most <= Cruise::DISCHARGE * 1.03, "power {most}");
    }
}
