//! The engineering behind the page: where the sun is over Kolkata, what a clear sky delivers,
//! and how a tracker follows it.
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
}
