//! Financial price formatter backed by [`PriceIncrement`] and [`TickRounding`], with grouped
//! integer digits as the engine presentation default.
//!
//! Note: reference uses U+2212 (minus sign) instead of '-' because it has the same advance width as
//! '+', keeping axis labels stable when values flip sign.

use super::tick::{MAX_PRICE_PRECISION, PriceIncrement, TickRounding};

pub const MINUS_SIGN: char = '\u{2212}';

/// Pads `value` with leading zeros to `length` digits. Port of `numberToStringWithLeadingZero`.
fn number_to_string_with_leading_zero(value: u128, length: usize) -> String {
    assert!(length <= 16, "invalid length");
    if length == 0 {
        return value.to_string();
    }
    let s = value.to_string();
    if s.len() >= length {
        s[s.len() - length..].to_string()
    } else {
        format!("{}{}", "0".repeat(length - s.len()), s)
    }
}

/// Groups an integer price with the conventional financial thousands separator.
fn format_integer(value: u128) -> String {
    let digits = value.to_string();
    let separators = digits.len().saturating_sub(1) / 3;
    let mut grouped = String::with_capacity(digits.len() + separators);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// Round exact non-negative rational `numerator / denominator` with `negative` sign context using
/// `rounding`. Used to project quantized tick multiples onto decimal display digits without
/// floating-point overflow or drift.
fn round_unsigned_ratio(
    numerator: u128,
    denominator: u128,
    rounding: TickRounding,
    negative: bool,
) -> u128 {
    let q = numerator / denominator;
    let r = numerator % denominator;
    if r == 0 {
        return q;
    }
    let twice_r = r.saturating_mul(2);
    let bump = match rounding {
        TickRounding::HalfAwayFromZero => twice_r >= denominator,
        TickRounding::HalfUp => {
            if negative {
                twice_r > denominator
            } else {
                twice_r >= denominator
            }
        }
        TickRounding::HalfDown => {
            if negative {
                twice_r >= denominator
            } else {
                twice_r > denominator
            }
        }
        TickRounding::HalfToEven => {
            twice_r > denominator || (twice_r == denominator && !q.is_multiple_of(2))
        }
        TickRounding::Floor => negative,
        TickRounding::Ceil => !negative,
        TickRounding::Trunc => false,
    };
    if bump { q + 1 } else { q }
}

#[derive(Clone, Debug)]
pub struct PriceFormatter {
    increment: PriceIncrement,
    fractional_length: usize,
    rounding: TickRounding,
}

impl Default for PriceFormatter {
    fn default() -> Self {
        Self::new(100, 1.0)
    }
}

impl PriceFormatter {
    /// `price_scale` = 10^precision (e.g. 100 for 2 decimals), `min_move` = minimal price step
    /// in scaled units (usually 1).
    pub fn new(price_scale: i64, min_move: f64) -> Self {
        let min_move = if !min_move.is_finite() || min_move <= 0.0 {
            1.0
        } else {
            min_move
        };
        let price_scale = if price_scale <= 0 { 100 } else { price_scale };

        let mut fractional_length = 0usize;
        let mut base = price_scale as f64;
        while base > 1.0 && fractional_length < MAX_PRICE_PRECISION as usize {
            base /= 10.0;
            fractional_length += 1;
        }

        let increment = if (min_move - min_move.round()).abs() <= 1e-12 && min_move >= 1.0 {
            PriceIncrement::rational(min_move.round() as u64, price_scale as u64)
        } else {
            PriceIncrement::from_decimal(min_move / price_scale as f64)
        }
        .unwrap_or_else(|| PriceIncrement::from_decimal_precision(fractional_length as u32));

        Self {
            increment,
            fractional_length,
            rounding: TickRounding::HalfAwayFromZero,
        }
    }

    /// Constructs from a priceFormat option: precision + minMove (e.g. precision 2, minMove 0.01).
    pub fn from_precision(precision: u32, min_move: f64) -> Self {
        let precision = precision.min(MAX_PRICE_PRECISION);
        let increment = PriceIncrement::from_decimal(min_move)
            .unwrap_or_else(|| PriceIncrement::from_decimal_precision(precision));
        Self::from_increment(increment, precision, TickRounding::HalfAwayFromZero)
    }

    /// Constructs directly from a shared rational [`PriceIncrement`], decimal precision, and
    /// [`TickRounding`] tie-breaking policy.
    pub fn from_increment(
        increment: PriceIncrement,
        precision: u32,
        rounding: TickRounding,
    ) -> Self {
        Self {
            increment,
            fractional_length: precision.min(MAX_PRICE_PRECISION) as usize,
            rounding,
        }
    }

    /// Returns a copy using `rounding` for quantization and half-tick ties.
    pub fn with_rounding(mut self, rounding: TickRounding) -> Self {
        self.rounding = rounding;
        self
    }

    /// Quantize `price` onto this formatter's tick grid using the same shared path as formatting.
    pub fn quantize(&self, price: f64) -> f64 {
        self.increment.quantize(price, self.rounding)
    }

    pub fn format(&self, price: f64) -> String {
        if !price.is_finite() {
            return String::new();
        }
        let Some(ticks) = self.increment.tick_index(price, self.rounding) else {
            return format!("{price:.*}", self.fractional_length);
        };
        let negative = ticks < 0;
        let abs_ticks = ticks.unsigned_abs();
        let num = u128::from(self.increment.numerator());
        let den = u128::from(self.increment.denominator());
        let scaled_num = abs_ticks.saturating_mul(num);

        let mut int_part = scaled_num / den;
        let remainder = scaled_num % den;
        let frac_length = self.fractional_length;
        let scale10 = 10_u128.pow(frac_length as u32);
        let mut frac_part = round_unsigned_ratio(
            remainder.saturating_mul(scale10),
            den,
            self.rounding,
            negative,
        );
        if frac_part >= scale10 {
            frac_part -= scale10;
            int_part += 1;
        }

        let sign = if negative && (int_part > 0 || frac_part > 0) {
            MINUS_SIGN.to_string()
        } else {
            String::new()
        };
        if frac_length > 0 {
            format!(
                "{}{}.{}",
                sign,
                format_integer(int_part),
                number_to_string_with_leading_zero(frac_part, frac_length)
            )
        } else {
            format!("{}{}", sign, format_integer(int_part))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_two_decimals() {
        let f = PriceFormatter::new(100, 1.0);
        assert_eq!(f.format(1.5), "1.50");
        assert_eq!(f.format(0.0), "0.00");
        assert_eq!(f.format(123.456), "123.46");
        assert_eq!(f.format(123.454), "123.45");
        assert_eq!(f.format(62_000.0), "62,000.00");
        assert_eq!(f.format(1_234_567.89), "1,234,567.89");
    }

    #[test]
    fn negative_uses_unicode_minus_and_suppresses_negative_zero() {
        let f = PriceFormatter::new(100, 1.0);
        assert_eq!(f.format(-1.5), "\u{2212}1.50");
        assert_eq!(f.format(-62_000.0), "\u{2212}62,000.00");
        assert_eq!(f.format(-0.001), "0.00");
        assert_eq!(f.format(-0.0), "0.00");
    }

    #[test]
    fn integer_scale_rounds_consistently_with_shared_tick_quantizer() {
        let f = PriceFormatter::new(1, 1.0);
        assert_eq!(f.format(5.2), "5");
        assert_eq!(f.format(5.5), "6");
        assert_eq!(f.format(5.7), "6");
        assert_eq!(f.format(-5.5), "\u{2212}6");
        assert_eq!(
            f.clone()
                .with_rounding(TickRounding::HalfToEven)
                .format(5.5),
            "6"
        );
        assert_eq!(f.with_rounding(TickRounding::HalfToEven).format(4.5), "4");
    }

    #[test]
    fn three_decimals_and_high_precision_without_float_overflow() {
        let f = PriceFormatter::new(1000, 1.0);
        assert_eq!(f.format(0.1234), "0.123");
        assert_eq!(f.format(0.0005), "0.001");

        let sat = PriceFormatter::from_precision(8, 0.00000001);
        assert_eq!(sat.format(0.00000001), "0.00000001");
        assert_eq!(sat.format(0.000000015), "0.00000002");
        assert_eq!(sat.format(-0.000000015), "\u{2212}0.00000002");
        assert_eq!(sat.format(999_999.12345678), "999,999.12345678");

        let p12 = PriceFormatter::from_precision(12, 1e-12);
        assert_eq!(p12.format(0.123456789012), "0.123456789012");
        assert_eq!(p12.format(-0.123456789012), "\u{2212}0.123456789012");
    }

    #[test]
    fn carry_into_integer_part() {
        let f = PriceFormatter::new(100, 1.0);
        assert_eq!(f.format(1.999), "2.00");
        assert_eq!(f.format(-1.999), "\u{2212}2.00");
    }

    #[test]
    fn from_precision_and_rational_increment_rounding() {
        let f = PriceFormatter::from_precision(2, 0.01);
        assert_eq!(f.format(10.5), "10.50");
        assert_eq!(f.format(1.005), "1.01");
        assert_eq!(f.format(-1.005), "\u{2212}1.01");

        let nickel = PriceFormatter::from_precision(2, 0.05);
        assert_eq!(nickel.format(100.025), "100.05");
        assert_eq!(
            nickel
                .clone()
                .with_rounding(TickRounding::HalfToEven)
                .format(100.025),
            "100.00"
        );

        let quarter = PriceFormatter::from_precision(2, 0.25);
        assert_eq!(quarter.format(100.125), "100.25");
        assert_eq!(
            quarter
                .with_rounding(TickRounding::HalfDown)
                .format(100.125),
            "100.00"
        );

        let t32 = PriceFormatter::from_increment(
            PriceIncrement::rational(1, 32).unwrap(),
            5,
            TickRounding::HalfAwayFromZero,
        );
        assert_eq!(t32.format(100.0 + 1.0 / 64.0), "100.03125");
        assert_eq!(
            t32.with_rounding(TickRounding::HalfToEven)
                .format(100.0 + 1.0 / 64.0),
            "100.00000"
        );
    }
}
