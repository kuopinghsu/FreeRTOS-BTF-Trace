//! Python float semantics the editor geometry depends on.

/// `math.hypot(x, y)`: CPython's `vector_norm` (lossless scaling, Dekker
/// products and a differential correction), so results match bit for bit.
pub fn hypot(x: f64, y: f64) -> f64 {
    let (ax, ay) = (x.abs(), y.abs());
    if ax.is_infinite() || ay.is_infinite() {
        return f64::INFINITY;
    }
    if ax.is_nan() || ay.is_nan() {
        return f64::NAN;
    }
    let max = ax.max(ay);
    vector_norm(&mut [ax, ay], max)
}

fn frexp_exp(x: f64) -> i32 {
    // exponent e with x = m * 2**e, 0.5 <= m < 1 (x > 0, normal or subnormal)
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 {
        let m = x * f64::powi(2.0, 54);
        return frexp_exp(m) - 54;
    }
    exp - 1022
}

fn ldexp1(e: i32) -> f64 {
    // 2**e for the exponents vector_norm uses
    if e > 1023 {
        f64::powi(2.0, 1023) * f64::powi(2.0, e - 1023)
    } else if e < -1022 {
        f64::powi(2.0, -1022) * f64::powi(2.0, e + 1022)
    } else {
        f64::from_bits(((e + 1023) as u64) << 52)
    }
}

fn dl_mul(x: f64, y: f64) -> (f64, f64) {
    let z = x * y;
    (z, x.mul_add(y, -z))
}

fn dl_fast_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let z = x - a;
    (x, b - z)
}

fn vector_norm(vec: &mut [f64], max: f64) -> f64 {
    if max == 0.0 || vec.len() <= 1 {
        return max;
    }
    let max_e = frexp_exp(max);
    if max_e < -1023 {
        for v in vec.iter_mut() {
            *v /= f64::MIN_POSITIVE;
        }
        return f64::MIN_POSITIVE * vector_norm(vec, max / f64::MIN_POSITIVE);
    }
    let scale = ldexp1(-max_e);
    let (mut csum, mut frac1, mut frac2) = (1.0f64, 0.0f64, 0.0f64);
    for &v in vec.iter() {
        let x = v * scale;
        let pr = dl_mul(x, x);
        let sm = dl_fast_sum(csum, pr.0);
        csum = sm.0;
        frac1 += pr.1;
        frac2 += sm.1;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let pr = dl_mul(-h, h);
    let sm = dl_fast_sum(csum, pr.0);
    csum = sm.0;
    frac1 += pr.1;
    frac2 += sm.1;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

/// `int(round(x))`: round half to even.
pub fn round_int(x: f64) -> i64 {
    crate::stats::common::py_round(x)
}

/// Python `int(x)`: truncation toward zero.
pub fn trunc(x: f64) -> i64 {
    x.trunc() as i64
}

/// Qt `qRound(double)`: halves round up (toward +inf) on both signs.
pub fn q_round(d: f64) -> i64 {
    if d >= 0.0 {
        (d + 0.5) as i64
    } else {
        let i = (d - 1.0).trunc();
        (d - i + 0.5).trunc() as i64 + i as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hypot_basics() {
        assert_eq!(hypot(3.0, 4.0), 5.0);
        assert_eq!(hypot(0.0, 0.0), 0.0);
        assert_eq!(hypot(-5.0, 12.0), 13.0);
        assert_eq!(round_int(2.5), 2);
        assert_eq!(round_int(3.5), 4);
    }
}
