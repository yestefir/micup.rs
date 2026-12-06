use crate::{Error, Result};

use super::{MAX_VOLUME, MIN_VOLUME};

pub fn scale_volume(samples: &[i16], factor: f32) -> Result<Vec<i16>> {
    if !factor.is_finite() {
        return Err(Error::Configuration("Micup audio volume must be finite"));
    }
    let mut scaled = samples.to_vec();
    scale_volume_in_place(&mut scaled, factor.clamp(MIN_VOLUME, MAX_VOLUME));
    Ok(scaled)
}

pub(super) fn scale_volume_in_place(samples: &mut [i16], factor: f32) {
    for sample in samples {
        *sample = (f32::from(*sample) * factor).round() as i16;
    }
}

#[cfg(test)]
mod tests {
    use super::scale_volume;

    #[test]
    fn scales_clamps_and_rounds_samples() {
        assert_eq!(
            scale_volume(&[-20_000, -3, 3, 20_000], 2.0).unwrap(),
            [i16::MIN, -6, 6, i16::MAX]
        );
        assert_eq!(scale_volume(&[100, -100], 3.0).unwrap(), [200, -200]);
    }

    #[test]
    fn player_volume_clamps_finite_values() {
        assert_eq!(super::super::player::normalize_volume(-1.0).unwrap(), 0.0);
        assert_eq!(super::super::player::normalize_volume(3.0).unwrap(), 2.0);
    }

    #[test]
    fn rejects_non_finite_volume() {
        assert!(scale_volume(&[1], f32::NAN).is_err());
        assert!(scale_volume(&[1], f32::INFINITY).is_err());
    }
}
