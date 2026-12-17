//! `dt`-clamped 3D IMU complementary orientation and gravity micro-tremor filter.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**`.

use super::{ImuOrientationState, ImuSampleInput};

const fn imu_min_dt_s() -> f64 {
    0.001
}
const fn imu_max_dt_s() -> f64 {
    0.25
}
const fn imu_default_complementary_alpha() -> f64 {
    0.96
}
const fn imu_min_gravity_magnitude() -> f64 {
    0.1
}
const fn imu_accel_smooth_tau_s() -> f64 {
    0.095
}
const fn imu_accel_smooth_max_delta_deg() -> f64 {
    6.0
}
const fn imu_half_turn_deg() -> f64 {
    180.0
}
const fn imu_full_turn_deg() -> f64 {
    360.0
}
const fn imu_quarter_turn_deg() -> f64 {
    90.0
}

fn wrap_signed_degrees(deg: f64) -> f64 {
    let wrapped = (deg + imu_half_turn_deg()).rem_euclid(imu_full_turn_deg()) - imu_half_turn_deg();
    if wrapped <= -imu_half_turn_deg() + f64::EPSILON {
        imu_half_turn_deg()
    } else {
        wrapped
    }
}

fn smooth_unit_gravity(
    prev: ImuOrientationState,
    next_unit: (f64, f64, f64),
    dt: f64,
) -> (f64, f64, f64) {
    let (nx, ny, nz) = next_unit;
    let prev_mag = (prev.filtered_gravity_x * prev.filtered_gravity_x
        + prev.filtered_gravity_y * prev.filtered_gravity_y
        + prev.filtered_gravity_z * prev.filtered_gravity_z)
        .sqrt();
    if dt <= 0.0 || prev_mag < imu_min_gravity_magnitude() {
        return next_unit;
    }
    let pnx = prev.filtered_gravity_x / prev_mag;
    let pny = prev.filtered_gravity_y / prev_mag;
    let pnz = prev.filtered_gravity_z / prev_mag;
    let angle_deg = (pnx * nx + pny * ny + pnz * nz)
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    if angle_deg >= imu_accel_smooth_max_delta_deg() {
        return next_unit;
    }
    let k = 1.0 - (-dt / imu_accel_smooth_tau_s()).exp();
    let sx = pnx + k * (nx - pnx);
    let sy = pny + k * (ny - pny);
    let sz = pnz + k * (nz - pnz);
    let smag = (sx * sx + sy * sy + sz * sz).sqrt().max(f64::EPSILON);
    (sx / smag, sy / smag, sz / smag)
}

pub(super) fn step_imu_orientation_filter_impl(
    prev: ImuOrientationState,
    sample: ImuSampleInput,
) -> ImuOrientationState {
    let gyro_valid = sample.gyro_x_rad_s.is_finite()
        && sample.gyro_y_rad_s.is_finite()
        && sample.gyro_z_rad_s.is_finite();
    let (gx, gz, gyro_mag) = if gyro_valid {
        let mag = (sample.gyro_x_rad_s * sample.gyro_x_rad_s
            + sample.gyro_y_rad_s * sample.gyro_y_rad_s
            + sample.gyro_z_rad_s * sample.gyro_z_rad_s)
            .sqrt();
        (sample.gyro_x_rad_s, sample.gyro_z_rad_s, mag)
    } else {
        (0.0, 0.0, 0.0)
    };

    let accel_finite =
        sample.accel_x.is_finite() && sample.accel_y.is_finite() && sample.accel_z.is_finite();
    let accel_mag = if accel_finite {
        (sample.accel_x * sample.accel_x
            + sample.accel_y * sample.accel_y
            + sample.accel_z * sample.accel_z)
            .sqrt()
    } else {
        0.0
    };
    let accel_valid = accel_finite && accel_mag >= imu_min_gravity_magnitude();

    if !prev.initialized {
        if !accel_valid {
            return ImuOrientationState {
                gyro_motion_magnitude_rad_s: gyro_mag,
                ..prev
            };
        }
        let (nx, ny, nz) = (
            sample.accel_x / accel_mag,
            sample.accel_y / accel_mag,
            sample.accel_z / accel_mag,
        );
        return ImuOrientationState {
            initialized: true,
            roll_deg: wrap_signed_degrees(nx.atan2(-ny).to_degrees()),
            pitch_deg: nz
                .atan2(nx.hypot(ny))
                .to_degrees()
                .clamp(-imu_quarter_turn_deg(), imu_quarter_turn_deg()),
            gyro_motion_magnitude_rad_s: gyro_mag,
            filtered_gravity_x: nx,
            filtered_gravity_y: ny,
            filtered_gravity_z: nz,
        };
    }

    let dt = if sample.dt_seconds.is_finite() && sample.dt_seconds > 0.0 {
        sample.dt_seconds.clamp(imu_min_dt_s(), imu_max_dt_s())
    } else {
        0.0
    };
    let alpha = if sample.complementary_alpha.is_finite()
        && sample.complementary_alpha > 0.0
        && sample.complementary_alpha <= 1.0
    {
        sample.complementary_alpha
    } else {
        imu_default_complementary_alpha()
    };

    let pred_roll = wrap_signed_degrees(prev.roll_deg + gz.to_degrees() * dt);
    let pred_pitch = (prev.pitch_deg + gx.to_degrees() * dt)
        .clamp(-imu_quarter_turn_deg(), imu_quarter_turn_deg());
    if !accel_valid {
        return ImuOrientationState {
            initialized: true,
            roll_deg: pred_roll,
            pitch_deg: pred_pitch,
            gyro_motion_magnitude_rad_s: gyro_mag,
            ..prev
        };
    }

    let next_unit = (
        sample.accel_x / accel_mag,
        sample.accel_y / accel_mag,
        sample.accel_z / accel_mag,
    );
    let accel_roll = wrap_signed_degrees(next_unit.0.atan2(-next_unit.1).to_degrees());
    let accel_pitch = next_unit
        .2
        .atan2(next_unit.0.hypot(next_unit.1))
        .to_degrees()
        .clamp(-imu_quarter_turn_deg(), imu_quarter_turn_deg());

    let roll_error = wrap_signed_degrees(accel_roll - pred_roll);
    let next_roll = wrap_signed_degrees(pred_roll + (1.0 - alpha) * roll_error);
    let next_pitch = (alpha * pred_pitch + (1.0 - alpha) * accel_pitch)
        .clamp(-imu_quarter_turn_deg(), imu_quarter_turn_deg());
    let (fgx, fgy, fgz) = smooth_unit_gravity(prev, next_unit, dt);

    ImuOrientationState {
        initialized: true,
        roll_deg: next_roll,
        pitch_deg: next_pitch,
        gyro_motion_magnitude_rad_s: gyro_mag,
        filtered_gravity_x: fgx,
        filtered_gravity_y: fgy,
        filtered_gravity_z: fgz,
    }
}
