//! Financial price formatter backed by [`PriceIncrement`] and [`TickRounding`], with grouped
//! integer digits as the engine presentation default.
//!
//! Note: reference uses U+2212 (minus sign) instead of '-' because it has the same advance width as
//! '+', keeping axis labels stable when values flip sign.

use super::tick::{MAX_PRICE_PRECISION, PriceIncrement, TickRounding};

pub const MINUS_SIGN: char = '\u{2212}';

/// Largest denominator accepted for fractional display (supports 2..=1024, covering 1/4, 1/8,
/// 1/16, 1/32, 1/64, 1/128, 1/256, 1/512, and 1/1024).
pub const MAX_FRACTIONAL_DENOMINATOR: u32 = 1024;

/// Presentation style for fractional price labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FractionalStyle {
    /// Mixed fraction notation (`118 1/32`, `118 33/64`, `1/32`, `118`).
    #[default]
    Slash,
    /// Exchange/Treasury apostrophe quote notation (`118'01` for 1/32, `110'165` for 1/64
    /// half-32nds, `105'002`/`005`/`007` for 1/128 quarter-32nds, `450'3` for 1/8 grains).
    Quote,
}

impl FractionalStyle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Slash => "slash",
            Self::Quote => "quote",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "slash" => Some(Self::Slash),
            "quote" => Some(Self::Quote),
            _ => None,
        }
    }
}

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

    /// Parse a decimal price label (accepting ASCII `-`, Unicode `−`, optional `+`, and thousands
    /// commas) back into its finite `f64` value.
    pub fn parse(&self, text: &str) -> Option<f64> {
        parse_decimal_price(text)
    }
}

/// Fractional price formatter and round-trip parser sharing [`PriceIncrement`] and
/// [`TickRounding`] with decimal quantization and snapping.
#[derive(Clone, Debug)]
pub struct FractionalFormatter {
    increment: PriceIncrement,
    denominator: u32,
    style: FractionalStyle,
    rounding: TickRounding,
}

impl FractionalFormatter {
    /// Construct a fractional formatter with `denominator` in `2..=MAX_FRACTIONAL_DENOMINATOR`.
    pub fn new(
        increment: PriceIncrement,
        denominator: u32,
        style: FractionalStyle,
        rounding: TickRounding,
    ) -> Option<Self> {
        if !(2..=MAX_FRACTIONAL_DENOMINATOR).contains(&denominator) {
            return None;
        }
        Some(Self {
            increment,
            denominator,
            style,
            rounding,
        })
    }

    pub const fn denominator(&self) -> u32 {
        self.denominator
    }

    pub const fn style(&self) -> FractionalStyle {
        self.style
    }

    pub fn quantize(&self, price: f64) -> f64 {
        self.increment.quantize(price, self.rounding)
    }

    pub fn format(&self, price: f64) -> String {
        if !price.is_finite() {
            return String::new();
        }
        let Some(ticks) = self.increment.tick_index(price, self.rounding) else {
            return format!("{price}");
        };
        let negative = ticks < 0;
        let abs_ticks = ticks.unsigned_abs();
        let inc_num = u128::from(self.increment.numerator());
        let inc_den = u128::from(self.increment.denominator());
        let scaled = abs_ticks.saturating_mul(inc_num);

        let mut int_part = scaled / inc_den;
        let rem = scaled % inc_den;
        let disp_den = u128::from(self.denominator);
        let mut frac_num = round_unsigned_ratio(
            rem.saturating_mul(disp_den),
            inc_den,
            self.rounding,
            negative,
        );
        if frac_num >= disp_den {
            frac_num -= disp_den;
            int_part += 1;
        }

        let sign = if negative && (int_part > 0 || frac_num > 0) {
            MINUS_SIGN.to_string()
        } else {
            String::new()
        };

        match self.style {
            FractionalStyle::Slash => {
                if frac_num == 0 {
                    format!("{sign}{}", format_integer(int_part))
                } else if int_part == 0 {
                    format!("{sign}{frac_num}/{}", self.denominator)
                } else {
                    format!(
                        "{sign}{} {frac_num}/{}",
                        format_integer(int_part),
                        self.denominator
                    )
                }
            }
            FractionalStyle::Quote => match self.denominator {
                32 => format!("{sign}{}'{:02}", format_integer(int_part), frac_num),
                64 => {
                    let thirty_seconds = frac_num / 2;
                    let half = if frac_num.is_multiple_of(2) { '0' } else { '5' };
                    format!(
                        "{sign}{}'{:02}{half}",
                        format_integer(int_part),
                        thirty_seconds
                    )
                }
                128 => {
                    let thirty_seconds = frac_num / 4;
                    let quarter = match frac_num % 4 {
                        0 => '0',
                        1 => '2',
                        2 => '5',
                        _ => '7',
                    };
                    format!(
                        "{sign}{}'{:02}{quarter}",
                        format_integer(int_part),
                        thirty_seconds
                    )
                }
                den => {
                    let width = (den - 1).to_string().len();
                    format!(
                        "{sign}{}'{}",
                        format_integer(int_part),
                        number_to_string_with_leading_zero(frac_num, width)
                    )
                }
            },
        }
    }

    /// Parse a slash fraction (`"118 1/32"`, `"−118 33/64"`, `"1/32"`), exchange quote
    /// (`"118'01"`, `"110'165"`, `"118-16"`, `"105'007"`, `"450'3"`), or plain decimal back into
    /// its exact `f64` value.
    pub fn parse(&self, text: &str) -> Option<f64> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (negative, body) = strip_sign(trimmed);
        if body.is_empty() {
            return None;
        }

        // 1. Mixed or pure slash fraction: `[whole ]num/den`.
        if let Some((left, den_str)) = body.split_once('/') {
            if den_str.contains('/') {
                return None;
            }
            let den = parse_unsigned_digits(den_str.trim(), false)?;
            if den == 0 {
                return None;
            }
            let left = left.trim();
            let (whole, num) = if let Some((w_str, n_str)) = left.rsplit_once(char::is_whitespace) {
                (
                    parse_unsigned_digits(w_str.trim(), true)?,
                    parse_unsigned_digits(n_str.trim(), false)?,
                )
            } else {
                (0, parse_unsigned_digits(left, false)?)
            };
            return rational_to_signed_f64(negative, whole, num, den);
        }

        // 2. Exchange quote notation: `whole'frac` or `whole-frac`.
        if let Some((whole_str, frac_str)) = body.split_once('\'').or_else(|| body.split_once('-'))
        {
            if frac_str.contains('\'') || frac_str.contains('-') {
                return None;
            }
            let whole = parse_unsigned_digits(whole_str.trim(), true)?;
            let rhs = frac_str.trim();
            let disp_den = u128::from(self.denominator);
            let frac_num = match self.denominator {
                64 => {
                    if let Some((t32_str, sub_str)) = rhs.split_once('.') {
                        let t32 = parse_unsigned_digits(t32_str, false)?;
                        if t32 >= 32 {
                            return None;
                        }
                        let half = match sub_str {
                            "0" => 0u128,
                            "5" => 1u128,
                            _ => return None,
                        };
                        t32 * 2 + half
                    } else if rhs.len() == 3 && rhs.bytes().all(|b| b.is_ascii_digit()) {
                        let t32 = parse_unsigned_digits(&rhs[..2], false)?;
                        if t32 >= 32 {
                            return None;
                        }
                        let half = match rhs.as_bytes()[2] {
                            b'0' => 0u128,
                            b'5' => 1u128,
                            _ => return None,
                        };
                        t32 * 2 + half
                    } else if rhs.len() == 2 && rhs.bytes().all(|b| b.is_ascii_digit()) {
                        let t32 = parse_unsigned_digits(rhs, false)?;
                        if t32 >= 32 {
                            return None;
                        }
                        t32 * 2
                    } else {
                        return None;
                    }
                }
                128 => {
                    if rhs.len() == 3 && rhs.bytes().all(|b| b.is_ascii_digit()) {
                        let t32 = parse_unsigned_digits(&rhs[..2], false)?;
                        if t32 >= 32 {
                            return None;
                        }
                        let q = match rhs.as_bytes()[2] {
                            b'0' => 0u128,
                            b'2' => 1u128,
                            b'5' => 2u128,
                            b'7' => 3u128,
                            _ => return None,
                        };
                        t32 * 4 + q
                    } else if rhs.len() == 2 && rhs.bytes().all(|b| b.is_ascii_digit()) {
                        let t32 = parse_unsigned_digits(rhs, false)?;
                        if t32 >= 32 {
                            return None;
                        }
                        t32 * 4
                    } else {
                        return None;
                    }
                }
                _ => {
                    let frac = parse_unsigned_digits(rhs, false)?;
                    if frac >= disp_den {
                        return None;
                    }
                    frac
                }
            };
            return rational_to_signed_f64(negative, whole, frac_num, disp_den);
        }

        // 3. Whole integer or plain decimal fallback.
        parse_decimal_price(trimmed)
    }
}

fn strip_sign(text: &str) -> (bool, &str) {
    if let Some(rest) = text.strip_prefix(MINUS_SIGN) {
        (true, rest.trim_start())
    } else if let Some(rest) = text.strip_prefix('-') {
        (true, rest.trim_start())
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest.trim_start())
    } else {
        (false, text)
    }
}

fn parse_unsigned_digits(text: &str, allow_commas: bool) -> Option<u128> {
    if text.is_empty() {
        return None;
    }
    let mut acc: u128 = 0;
    let mut saw_digit = false;
    for byte in text.bytes() {
        match byte {
            b'0'..=b'9' => {
                acc = acc.checked_mul(10)?.checked_add(u128::from(byte - b'0'))?;
                saw_digit = true;
            }
            b',' if allow_commas && saw_digit => {}
            _ => return None,
        }
    }
    saw_digit.then_some(acc)
}

fn rational_to_signed_f64(negative: bool, whole: u128, num: u128, den: u128) -> Option<f64> {
    let total = whole.checked_mul(den)?.checked_add(num)?;
    if total == 0 {
        return Some(0.0);
    }
    let abs_val = (total as f64) / (den as f64);
    if !abs_val.is_finite() {
        return None;
    }
    Some(if negative { -abs_val } else { abs_val })
}

/// Parse a formatted decimal price string (accepting ASCII `-`, Unicode `−`, optional `+`, and
/// grouped thousands commas) into its finite `f64` value, normalizing `-0.0` to `0.0`.
pub fn parse_decimal_price(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (negative, body) = strip_sign(trimmed);
    if body.is_empty() {
        return None;
    }
    let mut clean = String::with_capacity(body.len() + 1);
    if negative {
        clean.push('-');
    }
    let mut seen_dot = false;
    let mut saw_digit = false;
    for byte in body.bytes() {
        match byte {
            b'0'..=b'9' => {
                clean.push(byte as char);
                saw_digit = true;
            }
            b',' if !seen_dot && saw_digit => {}
            b'.' if !seen_dot => {
                clean.push('.');
                seen_dot = true;
            }
            _ => return None,
        }
    }
    if !saw_digit {
        return None;
    }
    let value: f64 = clean.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(if value == 0.0 { 0.0 } else { value })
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
        // Decimal round-trip parsing matches quantized values bit-for-bit.
        assert_eq!(f.parse(&f.format(1_234.56)), Some(1_234.56));
        assert_eq!(f.parse(&f.format(-1_234.56)), Some(-1_234.56));
        assert_eq!(f.parse(&f.format(-0.001)), Some(0.0));
        assert_eq!(f.parse("not-a-number"), None);
    }

    #[test]
    fn fractional_slash_and_quote_round_trip_32nds_64ths_128ths_and_8ths() {
        // 1/32 slash + quote exhaustive tick round-trip (positive & negative).
        for style in [FractionalStyle::Slash, FractionalStyle::Quote] {
            let f32 = FractionalFormatter::new(
                PriceIncrement::rational(1, 32).unwrap(),
                32,
                style,
                TickRounding::HalfAwayFromZero,
            )
            .unwrap();
            for whole in [-118_i32, 0, 118, 1_234] {
                for num in 0..32_i32 {
                    let value = if whole < 0 {
                        whole as f64 - num as f64 / 32.0
                    } else {
                        whole as f64 + num as f64 / 32.0
                    };
                    let formatted = f32.format(value);
                    let parsed = f32.parse(&formatted).expect(&formatted);
                    assert_eq!(
                        parsed.to_bits(),
                        value.to_bits(),
                        "1/32 {style:?} round-trip failed for {value} -> {formatted}"
                    );
                }
            }
            assert_eq!(f32.parse(&f32.format(-1.0 / 32.0)), Some(-1.0 / 32.0));
            assert_eq!(f32.parse(&f32.format(-0.001)), Some(0.0));
        }

        // Exact expected strings for 1/32.
        let slash32 = FractionalFormatter::new(
            PriceIncrement::rational(1, 32).unwrap(),
            32,
            FractionalStyle::Slash,
            TickRounding::HalfAwayFromZero,
        )
        .unwrap();
        assert_eq!(slash32.format(118.0), "118");
        assert_eq!(slash32.format(118.0 + 1.0 / 32.0), "118 1/32");
        assert_eq!(slash32.format(118.0 + 16.0 / 32.0), "118 16/32");
        assert_eq!(slash32.format(1.0 / 32.0), "1/32");
        assert_eq!(slash32.format(-1.0 / 32.0), "\u{2212}1/32");
        assert_eq!(slash32.format(-(118.0 + 1.0 / 32.0)), "\u{2212}118 1/32");

        let quote32 = FractionalFormatter::new(
            PriceIncrement::rational(1, 32).unwrap(),
            32,
            FractionalStyle::Quote,
            TickRounding::HalfAwayFromZero,
        )
        .unwrap();
        assert_eq!(quote32.format(118.0), "118'00");
        assert_eq!(quote32.format(118.0 + 1.0 / 32.0), "118'01");
        assert_eq!(quote32.format(118.0 + 16.0 / 32.0), "118'16");
        assert_eq!(quote32.format(-1.0 / 32.0), "\u{2212}0'01");
        assert_eq!(quote32.parse("118-16"), Some(118.5));

        // 1/64 slash + quote exhaustive tick round-trip (CME ZN half-32nds).
        for style in [FractionalStyle::Slash, FractionalStyle::Quote] {
            let f64_fmt = FractionalFormatter::new(
                PriceIncrement::rational(1, 64).unwrap(),
                64,
                style,
                TickRounding::HalfAwayFromZero,
            )
            .unwrap();
            for whole in [-110_i32, 0, 110] {
                for num in 0..64_i32 {
                    let value = if whole < 0 {
                        whole as f64 - num as f64 / 64.0
                    } else {
                        whole as f64 + num as f64 / 64.0
                    };
                    let formatted = f64_fmt.format(value);
                    let parsed = f64_fmt.parse(&formatted).expect(&formatted);
                    assert_eq!(
                        parsed.to_bits(),
                        value.to_bits(),
                        "1/64 {style:?} round-trip failed for {value} -> {formatted}"
                    );
                }
            }
        }
        let quote64 = FractionalFormatter::new(
            PriceIncrement::rational(1, 64).unwrap(),
            64,
            FractionalStyle::Quote,
            TickRounding::HalfAwayFromZero,
        )
        .unwrap();
        assert_eq!(quote64.format(110.0), "110'000");
        assert_eq!(quote64.format(110.0 + 1.0 / 64.0), "110'005");
        assert_eq!(quote64.format(110.0 + 33.0 / 64.0), "110'165");
        assert_eq!(quote64.format(110.0 + 63.0 / 64.0), "110'315");
        assert_eq!(quote64.parse("110'16.5"), Some(110.0 + 33.0 / 64.0));
        assert_eq!(quote64.parse("110'320"), None);
        assert_eq!(quote64.parse("110'163"), None);

        // 1/128 (quarter-32nds) and 1/8 (CBOT grains) quote round-trip.
        let quote128 = FractionalFormatter::new(
            PriceIncrement::rational(1, 128).unwrap(),
            128,
            FractionalStyle::Quote,
            TickRounding::HalfAwayFromZero,
        )
        .unwrap();
        assert_eq!(quote128.format(105.0 + 1.0 / 128.0), "105'002");
        assert_eq!(quote128.format(105.0 + 3.0 / 128.0), "105'007");
        assert_eq!(quote128.parse("105'007"), Some(105.0 + 3.0 / 128.0));

        let quote8 = FractionalFormatter::new(
            PriceIncrement::rational(1, 8).unwrap(),
            8,
            FractionalStyle::Quote,
            TickRounding::HalfAwayFromZero,
        )
        .unwrap();
        assert_eq!(quote8.format(450.0 + 3.0 / 8.0), "450'3");
        assert_eq!(quote8.parse("450'3"), Some(450.375));
        assert!(
            FractionalFormatter::new(
                PriceIncrement::rational(1, 2).unwrap(),
                1,
                FractionalStyle::Slash,
                TickRounding::HalfAwayFromZero
            )
            .is_none()
        );
    }
}
