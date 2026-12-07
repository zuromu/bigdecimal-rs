//! Define arithmetical context
//!

use crate::*;
use stdlib::num::NonZeroU64;

use arithmetic::store_carry;
use rounding::NonDigitRoundingData;


// const DEFAULT_PRECISION: u64 = ${RUST_BIGDECIMAL_DEFAULT_PRECISION} or 100;
include!(concat!(env!("OUT_DIR"), "/default_precision.rs"));


/// Mathematical Context
///
/// Stores rules for numerical operations, such as how to round and
/// number of digits to keep.
///
/// Defaults are defined at compile time, determined by environment
/// variables:
///
/// | Variable                                |   Description   | default  |
/// |-----------------------------------------|-----------------|----------|
/// | `RUST_BIGDECIMAL_DEFAULT_PRECISION`     | digit precision | 100      |
/// | `RUST_BIGDECIMAL_DEFAULT_ROUNDING_MODE` | rounding-mode   | HalfEven |
///
/// It is recommended that the user set explicit values of a Context and *not*
/// rely on compile time constants, but the option is there if necessary.
///
#[derive(Debug, Clone)]
pub struct Context {
    /// total number of digits
    precision: NonZeroU64,
    /// how to round
    rounding: RoundingMode,
}

impl Context {
    /// Create context with precision and rounding mode
    pub fn new(precision: NonZeroU64, rounding: RoundingMode) -> Self {
        Context {
            precision: precision,
            rounding: rounding,
        }
    }

    /// Copy context with new precision value
    pub fn with_precision(&self, precision: NonZeroU64) -> Self {
        Self {
            precision: precision,
            ..*self
        }
    }

    /// Copy context with new precision value
    pub fn with_prec<T: ToPrimitive>(&self, precision: T) -> Option<Self> {
        precision
            .to_u64()
            .and_then(NonZeroU64::new)
            .map(|prec| self.with_precision(prec))
    }

    /// Copy context with new rounding mode
    pub fn with_rounding_mode(&self, mode: RoundingMode) -> Self {
        Self {
            rounding: mode,
            ..*self
        }
    }

    /// Rounding mode 'Down' for truncating results when
    /// proper rounding is not necessary
    pub(crate) fn new_truncating(prec: u64) -> Self {
        Self {
            rounding: RoundingMode::Down,
            precision: NonZeroU64::new(prec.max(1)).unwrap(),
        }
    }

    /// Return maximum precision
    pub fn precision(&self) -> NonZeroU64 {
        self.precision
    }

    /// Return rounding mode
    pub fn rounding_mode(&self) -> RoundingMode {
        self.rounding
    }

    /// Round decimal to precision in this context, using rounding-mode
    pub fn round_decimal(&self, n: BigDecimal) -> BigDecimal {
        n.with_precision_round(self.precision(), self.rounding_mode())
    }

    /// Round decimal to precision in this context, using rounding-mode
    pub fn round_decimal_ref<'a, D: Into<BigDecimalRef<'a>>>(&self, n: D) -> BigDecimal {
        let d = n.into().to_owned();
        d.with_precision_round(self.precision(), self.rounding_mode())
    }

    /// Round the bigint to the context's precision, returning it along with
    /// the scale indicating how man digits were removed
    #[allow(dead_code)]
    pub(crate) fn round_bigint(
        self, n: num_bigint::BigInt
    ) -> WithScale<num_bigint::BigInt> {
        self.rounding.round_bigint_to_prec(n, self.precision)
    }

    /// Round the biguint to the context's precision, returning it along with
    /// the scale indicating how man digits were removed
    #[allow(dead_code)]
    pub(crate) fn round_biguint(
        self, n: num_bigint::BigUint
    ) -> WithScale<num_bigint::BigUint> {
        let ndrd = NonDigitRoundingData { mode: self.rounding, sign: Sign::Plus };
        ndrd.round_biguint_to_prec(n, self.precision)
    }

    /// Round digits x and y with the rounding mode
    #[allow(dead_code)]
    pub(crate) fn round_pair(&self, sign: Sign, x: u8, y: u8, trailing_zeros: bool) -> u8 {
        self.rounding.round_pair(sign, (x, y), trailing_zeros)
    }

    /// Round digits x and y with the rounding mode
    #[allow(dead_code)]
    pub(crate) fn round_pair_with_carry(
        &self,
        sign: Sign,
        x: u8,
        y: u8,
        trailing_zeros: bool,
        carry: &mut u8,
    ) -> u8 {
        self.rounding.round_pair_with_carry(sign, (x, y), trailing_zeros, carry)
    }

    /// Multiply two decimals, returning product rounded to this Context's precision
    ///
    /// ```
    /// # use bigdecimal::{BigDecimal, Context};
    /// let x: BigDecimal = "1.5".parse().unwrap();
    /// let y: BigDecimal = "3.1415926".parse().unwrap();
    ///
    /// let ctx = Context::default().with_prec(5).unwrap();
    /// let product = ctx.multiply(&x, &y);
    ///
    /// // rounds to 5 digits of precision
    /// assert_eq!(product, "4.7124".parse::<BigDecimal>().unwrap());
    /// // does not equal the 'full' precision
    /// assert_ne!(product, "4.71238890".parse::<BigDecimal>().unwrap());
    /// ```
    ///
    pub fn multiply<'a, L, R>(&self, lhs: L, rhs: R) -> BigDecimal
    where
        L: Into<BigDecimalRef<'a>>,
        R: Into<BigDecimalRef<'a>>,
    {
        use arithmetic::multiplication::multiply_decimals_with_context;

        let mut result = BigDecimal::zero();
        multiply_decimals_with_context(&mut result, lhs, rhs, self);
        result
    }

    /// Calculate `1/n`, rounding at this Context's precision
    ///
    /// If n is zero, return zero.
    ///
    /// ```
    /// # use bigdecimal::{BigDecimal, Context};
    /// let x: BigDecimal = "3".parse().unwrap();
    ///
    /// let ctx = Context::default().with_prec(5).unwrap();
    /// let one_over_three = ctx.invert(&x);
    ///
    /// // rounds to 5 digits of precision
    /// assert_eq!(one_over_three, "0.33333".parse::<BigDecimal>().unwrap());
    /// ```
    ///
    pub fn invert<'a, T: Into<BigDecimalRef<'a>>>(&self, n: T) -> BigDecimal {
        n.into().inverse_with_context(self)
    }
}

impl stdlib::default::Default for Context {
    fn default() -> Self {
        Self {
            precision: NonZeroU64::new(DEFAULT_PRECISION).unwrap(),
            rounding: RoundingMode::default(),
        }
    }
}

impl Context {
    /// Add two big digit references
    pub fn add_refs<'a, 'b, A, B>(&self, a: A, b: B) -> BigDecimal
    where
        A: Into<BigDecimalRef<'a>>,
        B: Into<BigDecimalRef<'b>>,
    {
        let mut sum = BigDecimal::zero();
        self.add_refs_into(a, b, &mut sum);
        sum
    }

    /// Add two decimal refs, storing value in dest
    pub fn add_refs_into<'a, 'b, A, B>(&self, a: A, b: B, dest: &mut BigDecimal)
    where
        A: Into<BigDecimalRef<'a>>,
        B: Into<BigDecimalRef<'b>>,
    {
        *dest = arithmetic::addition::add_bigdecimal_refs(a, b, Some(self));
    }
}


#[cfg(test)]
mod test_context {
    use super::*;

    #[test]
    fn constructor_and_setters() {
        let ctx = Context::default();
        let c = ctx.with_prec(44).unwrap();
        assert_eq!(c.precision.get(), 44);
        assert_eq!(c.rounding, RoundingMode::HalfEven);

        let c = c.with_rounding_mode(RoundingMode::Down);
        assert_eq!(c.precision.get(), 44);
        assert_eq!(c.rounding, RoundingMode::Down);
    }

    #[test]
    fn sum_two_references() {
        use stdlib::ops::Neg;

        let ctx = Context::default();
        let a: BigDecimal = "209682.134972197168613072130300".parse().unwrap();
        let b: BigDecimal = "3.0782968222271332463325639E-12".parse().unwrap();

        let sum = ctx.add_refs(&a, &b);
        let expected: BigDecimal =
            "209682.1349721971716913689525271332463325639".parse().unwrap();
        assert_eq!(sum, expected);

        // make negative copy of b without cloning values
        let neg_b = b.to_ref().neg();

        let sum = ctx.add_refs(&a, neg_b);
        let expected: BigDecimal =
            "209682.1349721971655347753080728667536674361".parse().unwrap();
        assert_eq!(sum, expected);

        let sum = ctx.with_prec(27).unwrap().with_rounding_mode(RoundingMode::Up).add_refs(&a, neg_b);
        let expected: BigDecimal =
            "209682.134972197165534775309".parse().unwrap();
        assert_eq!(sum, expected);
    }

    #[test]
    fn add_refs_large_exponent_gap_dectest_addx447_and_addx457() {
        let one: BigDecimal = "1".parse().unwrap();
        let ten: BigDecimal = "10".parse().unwrap();
        let tiny_neg: BigDecimal = "-77e-9999999".parse().unwrap();
        let tiny_pos: BigDecimal = "77e-9999999".parse().unwrap();

        let ctx = Context::default().with_prec(9).unwrap();

        // decTest addx447: 1 + -77e-9999999 at precision 9 (HalfEven)
        assert_eq!(ctx.add_refs(&one, &tiny_neg), one);
        assert_eq!(ctx.add_refs(&tiny_neg, &one), one);

        // decTest addx457: 10 + -77e-9999999 at precision 9 (HalfEven)
        assert_eq!(ctx.add_refs(&ten, &tiny_neg), ten);
        assert_eq!(ctx.add_refs(&tiny_neg, &ten), ten);

        // Rounding modes that move toward zero / -infinity drop 1 to 0.999999999
        let expected_down: BigDecimal = "0.999999999".parse().unwrap();
        for &mode in &[RoundingMode::Down, RoundingMode::Floor, RoundingMode::Up05] {
            let c = ctx.with_rounding_mode(mode);
            assert_eq!(c.add_refs(&one, &tiny_neg), expected_down, "mode={:?}", mode);
            assert_eq!(c.add_refs(&tiny_neg, &one), expected_down, "mode={:?}", mode);
        }

        // Same-sign tiny positive operand bumps 1 up for Up / Ceiling / Up05
        let expected_up: BigDecimal = "1.00000001".parse().unwrap();
        for &mode in &[RoundingMode::Up, RoundingMode::Ceiling, RoundingMode::Up05] {
            let c = ctx.with_rounding_mode(mode);
            assert_eq!(c.add_refs(&one, &tiny_pos), expected_up, "mode={:?}", mode);
            assert_eq!(c.add_refs(&tiny_pos, &one), expected_up, "mode={:?}", mode);
        }
        for &mode in &[
            RoundingMode::Down,
            RoundingMode::Floor,
            RoundingMode::HalfUp,
            RoundingMode::HalfDown,
            RoundingMode::HalfEven,
        ] {
            let c = ctx.with_rounding_mode(mode);
            assert_eq!(c.add_refs(&one, &tiny_pos), one, "mode={:?}", mode);
        }

        // Large positive exponent on the dominant operand
        let big_pos: BigDecimal = "1e9999999".parse().unwrap();
        let neg_77: BigDecimal = "-77".parse().unwrap();
        assert_eq!(ctx.add_refs(&big_pos, &neg_77), big_pos);
        assert_eq!(
            ctx.with_rounding_mode(RoundingMode::Down)
                .add_refs(&big_pos, &neg_77),
            "9.99999999e9999998".parse::<BigDecimal>().unwrap()
        );

        // Dominant operand already has more than prec + 2 digits
        let long_lhs: BigDecimal = "1.234567890123456789".parse().unwrap();
        let expected_long: BigDecimal = "1.23456789".parse().unwrap();
        assert_eq!(ctx.add_refs(&long_lhs, &tiny_neg), expected_long);
        assert_eq!(
            ctx.with_rounding_mode(RoundingMode::Up)
                .add_refs(&long_lhs, &tiny_neg),
            "1.23456790".parse::<BigDecimal>().unwrap()
        );

        // Verify add_refs_into also uses the fast path
        let mut dest = BigDecimal::zero();
        ctx.add_refs_into(&one, &tiny_neg, &mut dest);
        assert_eq!(dest, one);
    }

    #[test]
    fn add_refs_extreme_scale_gap_no_overflow() {
        let ctx = Context::default().with_prec(9).unwrap();

        let huge = BigDecimal::new(BigInt::from(1), -5_000_000_000_000_000_000);
        let tiny_neg = BigDecimal::new(BigInt::from(-77), 5_000_000_000_000_000_000);
        let tiny_pos = BigDecimal::new(BigInt::from(77), 5_000_000_000_000_000_000);

        assert_eq!(ctx.add_refs(&huge, &tiny_neg), huge);
        assert_eq!(ctx.add_refs(&tiny_neg, &huge), huge);
        assert_eq!(
            ctx.with_rounding_mode(RoundingMode::Down)
                .add_refs(&huge, &tiny_neg),
            BigDecimal::new(BigInt::from(999_999_999), -4_999_999_999_999_999_991)
        );
        assert_eq!(
            ctx.with_rounding_mode(RoundingMode::Up)
                .add_refs(&huge, &tiny_pos),
            BigDecimal::new(BigInt::from(100_000_001), -4_999_999_999_999_999_992)
        );

        // Scale difference near u64::MAX (i64::MAX - (-9e18) > i64::MAX)
        let max_mag = BigDecimal::new(BigInt::from(1), -9_000_000_000_000_000_000);
        let min_mag = BigDecimal::new(BigInt::from(-77), i64::MAX);
        assert_eq!(ctx.add_refs(&max_mag, &min_mag), max_mag);
        assert_eq!(
            ctx.with_rounding_mode(RoundingMode::Down)
                .add_refs(&max_mag, &min_mag),
            BigDecimal::new(BigInt::from(999_999_999), -8_999_999_999_999_999_991)
        );
    }

    #[test]
    fn add_refs_sticky_matches_exact_all_rounding_modes() {
        let modes = [
            RoundingMode::Up,
            RoundingMode::Down,
            RoundingMode::Ceiling,
            RoundingMode::Floor,
            RoundingMode::HalfUp,
            RoundingMode::HalfDown,
            RoundingMode::HalfEven,
            RoundingMode::Up05,
        ];
        let bigs = [
            "1",
            "-1",
            "10",
            "-10",
            "1.000",
            "1.5",
            "-1.5",
            "2.5",
            "-2.5",
            "5",
            "-5",
            "9.99999999",
            "-9.99999999",
            "1.000000005",
            "-1.000000005",
            "1.23456789012345",
            "-1.23456789012345",
        ];
        let smalls = [
            "1e-2",
            "-1e-2",
            "5e-2",
            "-5e-2",
            "99e-4",
            "-99e-4",
            "1e-5",
            "-1e-5",
            "77e-12",
            "-77e-12",
            "77e-25",
            "-77e-25",
            "0",
            "0e-25",
        ];
        let precs = [1u64, 2, 5, 9];

        for &prec in &precs {
            for &mode in &modes {
                let ctx = Context::default()
                    .with_prec(prec)
                    .unwrap()
                    .with_rounding_mode(mode);

                for big_str in &bigs {
                    let big: BigDecimal = big_str.parse().unwrap();
                    for small_str in &smalls {
                        let small: BigDecimal = small_str.parse().unwrap();
                        let expected = (big.clone() + small.clone())
                            .with_precision_round(ctx.precision(), ctx.rounding_mode());

                        let ab = ctx.add_refs(&big, &small);
                        let ba = ctx.add_refs(&small, &big);

                        assert_eq!(
                            ab.as_bigint_and_scale(),
                            expected.as_bigint_and_scale(),
                            "mismatch for ({}) + ({}) prec={} mode={:?}",
                            big_str, small_str, prec, mode
                        );
                        assert_eq!(
                            ba.as_bigint_and_scale(),
                            expected.as_bigint_and_scale(),
                            "mismatch for ({}) + ({}) prec={} mode={:?}",
                            small_str, big_str, prec, mode
                        );
                    }
                }
            }
        }
    }

    mod round_decimal_ref {
        use super::*;

        #[test]
        fn case_bigint_1234567_prec3() {
            let ctx = Context::default().with_prec(3).unwrap();
            let i = BigInt::from(1234567);
            let d = ctx.round_decimal_ref(&i);
            assert_eq!(d.int_val, 123.into());
            assert_eq!(d.scale, -4);
        }

        #[test]
        fn case_bigint_1234500_prec4_halfup() {
            let ctx = Context::default()
                              .with_prec(4).unwrap()
                              .with_rounding_mode(RoundingMode::HalfUp);
            let i = BigInt::from(1234500);
            let d = ctx.round_decimal_ref(&i);
            assert_eq!(d.int_val, 1235.into());
            assert_eq!(d.scale, -3);
        }

        #[test]
        fn case_bigint_1234500_prec4_halfeven() {
            let ctx = Context::default()
                              .with_prec(4).unwrap()
                              .with_rounding_mode(RoundingMode::HalfEven);
            let i = BigInt::from(1234500);
            let d = ctx.round_decimal_ref(&i);
            assert_eq!(d.int_val, 1234.into());
            assert_eq!(d.scale, -3);
        }

        #[test]
        fn case_bigint_1234567_prec10() {
            let ctx = Context::default().with_prec(10).unwrap();
            let i = BigInt::from(1234567);
            let d = ctx.round_decimal_ref(&i);
            assert_eq!(d.int_val, 1234567000.into());
            assert_eq!(d.scale, 3);
        }
    }
}
