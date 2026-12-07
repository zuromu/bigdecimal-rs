//! addition routines
//!

use crate::*;
use super::*;


pub(crate) fn add_bigdecimals(
    mut a: BigDecimal,
    mut b: BigDecimal,
) -> BigDecimal {
    if b.is_zero() {
        a.extend_scale_to(b.scale);
        return a;
    }

    if a.is_zero() {
        b.extend_scale_to(a.scale);
        return b;
    }

    let (a, b) = match a.scale.cmp(&b.scale) {
        Ordering::Equal => (a, b),
        Ordering::Less => (a.take_and_scale(b.scale), b),
        Ordering::Greater => (b.take_and_scale(a.scale), a),
    };

    add_aligned_bigdecimals(a, b)
}

fn add_aligned_bigdecimals(
    mut a: BigDecimal,
    mut b: BigDecimal,
) -> BigDecimal {
    debug_assert_eq!(a.scale, b.scale);
    if a.int_val.bits() >= b.int_val.bits() {
        a.int_val += b.int_val;
        a
    } else {
        b.int_val += a.int_val;
        b
    }
}


pub(crate) fn add_bigdecimal_refs<'a, 'b, Lhs, Rhs>(
    lhs: Lhs,
    rhs: Rhs,
    ctx: Option<&Context>,
) -> BigDecimal
where
    Rhs: Into<BigDecimalRef<'a>>,
    Lhs: Into<BigDecimalRef<'b>>,
{
    use stdlib::cmp::Ordering::*;

    let lhs = lhs.into();
    let rhs = rhs.into();
    let sum = if rhs.is_zero() {
        let scale_diff = rhs.scale.saturating_sub(lhs.scale).max(0).min(15);
        lhs.to_owned_with_scale(lhs.scale + scale_diff)
    } else if lhs.is_zero() {
        let scale_diff = lhs.scale.saturating_sub(rhs.scale).max(0).min(15);
        rhs.to_owned_with_scale(rhs.scale + scale_diff)
    } else {
        match lhs.scale.cmp(&rhs.scale) {
            Equal => add_aligned_bigdecimal_ref_ref(lhs, rhs),
            Greater => add_unaligned_bigdecimal_ref_ref(lhs, rhs, ctx),
            Less => add_unaligned_bigdecimal_ref_ref(rhs, lhs, ctx),
        }
    };

    match ctx {
        Some(ctx) => sum.with_precision_round(ctx.precision(), ctx.rounding_mode()),
        None => sum,
    }
}


pub(crate) fn addassign_bigdecimals(
    lhs: &mut BigDecimal,
    rhs: BigDecimal,
) {
    if rhs.is_zero() {
        return;
    }
    if lhs.is_zero() {
        *lhs = rhs;
        return;
    }
    lhs.add_assign(rhs.to_ref());
}


pub(crate) fn addassign_bigdecimal_ref<'a, T: Into<BigDecimalRef<'a>>>(
    lhs: &mut BigDecimal,
    rhs: T,
) {
    // TODO: Replace to_owned() with efficient addition algorithm
    let rhs = rhs.into().to_owned();
    match lhs.scale.cmp(&rhs.scale) {
        Ordering::Less => {
            let scaled = lhs.with_scale(rhs.scale);
            lhs.int_val = scaled.int_val + &rhs.int_val;
            lhs.scale = rhs.scale;
        }
        Ordering::Greater => {
            let scaled = rhs.with_scale(lhs.scale);
            lhs.int_val += scaled.int_val;
        }
        Ordering::Equal => {
            lhs.int_val += &rhs.int_val;
        }
    }
}

pub(crate) fn addassign_scaled_biguint(
    lhs: &mut WithScale<BigUint>,
    rhs: WithScale<&BigUint>,
) {
    use stdlib::cmp::Ordering::*;

    if rhs.value.is_zero() {
        return;
    }
    match diff(lhs.scale, rhs.scale) {
        (Equal, _) => {
            lhs.value += rhs.value;
        }
        (Less, d) => {
            lhs.scale += d as i64;
            multiply_by_ten_to_the_uint(&mut lhs.value, d);
            lhs.value += rhs.value;
        }
        (Greater, d) => {
            let mut tmp = rhs.value.clone();
            multiply_by_ten_to_the_uint(&mut tmp, d);
            lhs.value += tmp;
        }
    }
}


/// Add BigDecimal references which have the same scale (integer addition)
fn add_aligned_bigdecimal_ref_ref(
    lhs: BigDecimalRef, rhs: BigDecimalRef
) -> BigDecimal {
    debug_assert!(!lhs.is_zero() && !rhs.is_zero());
    debug_assert_eq!(lhs.scale, rhs.scale);

    if lhs.digits.bits() >= rhs.digits.bits() {
        lhs.to_owned() + rhs
    } else {
        rhs.to_owned() + lhs
    }
}

fn add_unaligned_bigdecimal_ref_ref(
    lhs: BigDecimalRef, rhs: BigDecimalRef, ctx: Option<&Context>,
) -> BigDecimal {
    debug_assert!(!lhs.is_zero() && !rhs.is_zero());
    debug_assert!(lhs.scale >= rhs.scale);

    if let Some(ctx) = ctx {
        if let Some(compressed) = add_unaligned_with_sticky(lhs, rhs, ctx) {
            return compressed;
        }
    }

    let scale_diff = (lhs.scale as i128 - rhs.scale as i128) as u64;

    let shifted_rhs_digits = rhs.digits * ten_to_the_uint(scale_diff);
    let shifted_rhs_int = BigInt::from_biguint(rhs.sign, shifted_rhs_digits);
    let shifted_rhs = BigDecimal::new(shifted_rhs_int, lhs.scale);

    shifted_rhs + lhs
}

/// When `lhs` lies completely below the rounding boundary of `rhs` for `ctx`,
/// replace `lhs` with a single sticky digit (+/-1) positioned strictly below
/// both `rhs`'s least significant digit and the guard digit of `rhs + lhs`.
///
/// Precondition: `lhs` and `rhs` are non-zero and `lhs.scale > rhs.scale`.
fn add_unaligned_with_sticky(
    lhs: BigDecimalRef,
    rhs: BigDecimalRef,
    ctx: &Context,
) -> Option<BigDecimal> {
    use stdlib::convert::TryFrom;

    let rhs_len = count_decimal_digits_uint(rhs.digits) as i128;
    let lhs_len = count_decimal_digits_uint(lhs.digits) as i128;

    let rhs_lsd = -(rhs.scale as i128);
    let rhs_msd = rhs_lsd + rhs_len - 1;
    let lhs_msd = -(lhs.scale as i128) + lhs_len - 1;

    // Even when opposite-sign subtraction borrows from a leading 1 of `rhs`
    // (dropping the sum's MSD to `rhs_msd - 1`), the `prec`-th significant
    // digit is at `rhs_msd - prec` and its guard digit is at
    // `rhs_msd - prec - 1`. Placing the sticky digit at or below
    // `rhs_msd - prec - 2` (and strictly below `rhs_lsd`) preserves every
    // significant digit, the guard digit, any borrow chain, and the
    // trailing-zeros flag for all rounding modes.
    let prec = ctx.precision().get() as i128;
    let sticky_pos = (rhs_lsd - 1).min(rhs_msd - prec - 2);

    if lhs_msd > sticky_pos {
        return None;
    }

    // Because `rhs_lsd > sticky_pos >= lhs_msd >= -lhs.scale`:
    //   `rhs.scale < -sticky_pos <= lhs.scale`
    // so `sticky_scale` fits in `i64` and `shift >= 1` fits in `u64`.
    let shift = u64::try_from(rhs_lsd - sticky_pos).ok()?;
    let sticky_scale = i64::try_from(-sticky_pos).ok()?;

    let mut shifted_rhs_digits = rhs.digits.clone();
    multiply_by_ten_to_the_uint(&mut shifted_rhs_digits, shift);

    if rhs.sign == lhs.sign {
        shifted_rhs_digits += 1u8;
    } else {
        shifted_rhs_digits -= 1u8;
    }

    let int_val = BigInt::from_biguint(rhs.sign, shifted_rhs_digits);
    Some(BigDecimal::new(int_val, sticky_scale))
}


#[cfg(test)]
mod test {
    use super::*;

    include!("addition.tests.rs");
}
