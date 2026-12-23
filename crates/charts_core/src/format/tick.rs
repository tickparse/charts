//! Shared rational price tick quantization and half-tick rounding rules.
//!
//! Every decimal (`0.01`, `0.05`, `0.25`, `0.00000001`, `2.5`) and fractional (`1/32`, `1/64`,
//! `1/128`) increment is represented in lowest terms as `numerator / denominator`. Quantization
//! operates in signed tick-index space (`i128`) with explicit tie-breaking at half-ticks and
//! reconstructs quantized values through a single division `(ticks * numerator) / denominator`,
//! avoiding binary floating-point step drift and signed-zero artifacts.

/// Largest exact tick denominator supported (`10^15`, matching `f64` decimal precision).
pub const MAX_TICK_DENOMINATOR: u64 = 1_000_000_000_000_000;

/// Maximum decimal places accepted by built-in decimal price formatting.
pub const MAX_PRICE_PRECISION: u32 = 15;

/// Half-tick tie-breaking and directed rounding policy for price quantization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TickRounding {
    /// Ties at exact half-ticks round away from zero (`+0.5 -> +1`, `-0.5 -> -1`).
    #[default]
    HalfAwayFromZero,
    /// Ties at exact half-ticks round toward positive infinity (`+0.5 -> +1`, `-0.5 -> 0`).
    HalfUp,
    /// Ties at exact half-ticks round toward negative infinity (`+0.5 -> 0`, `-0.5 -> -1`).
    HalfDown,
    /// Ties at exact half-ticks round to the nearest even tick index (banker's rounding).
    HalfToEven,
    /// Always round toward negative infinity (floor to tick).
    Floor,
    /// Always round toward positive infinity (ceil to tick).
    Ceil,
    /// Always round toward zero (truncate to tick).
    Trunc,
}

impl TickRounding {
    /// Canonical snake_case wire name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HalfAwayFromZero => "half_away_from_zero",
            Self::HalfUp => "half_up",
            Self::HalfDown => "half_down",
            Self::HalfToEven => "half_to_even",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Trunc => "trunc",
        }
    }

    /// Parse snake_case or camelCase wire name.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "half_away_from_zero" | "halfAwayFromZero" => Some(Self::HalfAwayFromZero),
            "half_up" | "halfUp" => Some(Self::HalfUp),
            "half_down" | "halfDown" => Some(Self::HalfDown),
            "half_to_even" | "halfToEven" => Some(Self::HalfToEven),
            "floor" => Some(Self::Floor),
            "ceil" => Some(Self::Ceil),
            "trunc" => Some(Self::Trunc),
            _ => None,
        }
    }

    /// Resolve an exact half-tick (`h = 2k + 1` odd, lying strictly halfway between `low` and
    /// `high = low + 1`).
    pub(crate) fn resolve_half_tick(self, half_index: i128) -> i128 {
        let low = half_index.div_euclid(2);
        let high = low + 1;
        match self {
            Self::HalfAwayFromZero => {
                if half_index > 0 {
                    high
                } else {
                    low
                }
            }
            Self::HalfUp | Self::Ceil => high,
            Self::HalfDown | Self::Floor => low,
            Self::HalfToEven => {
                if low % 2 == 0 {
                    low
                } else {
                    high
                }
            }
            Self::Trunc => {
                if half_index > 0 {
                    low
                } else {
                    high
                }
            }
        }
    }
}

/// Exact positive rational price increment `numerator / denominator` in lowest terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PriceIncrement {
    numerator: u64,
    denominator: u64,
}

impl Default for PriceIncrement {
    fn default() -> Self {
        Self {
            numerator: 1,
            denominator: 100,
        }
    }
}

impl PriceIncrement {
    /// Construct from an exact positive rational `numerator / denominator`, reducing by GCD.
    /// Returns `None` if either term is zero or the reduced denominator exceeds
    /// [`MAX_TICK_DENOMINATOR`].
    pub fn rational(numerator: u64, denominator: u64) -> Option<Self> {
        if numerator == 0 || denominator == 0 {
            return None;
        }
        let g = gcd_u64(numerator, denominator);
        let num = numerator / g;
        let den = denominator / g;
        if den > MAX_TICK_DENOMINATOR {
            return None;
        }
        Some(Self {
            numerator: num,
            denominator: den,
        })
    }

    /// Construct an exact decimal increment `10^-precision` (clamped to `0..=15`).
    pub fn from_decimal_precision(precision: u32) -> Self {
        Self {
            numerator: 1,
            denominator: 10_u64.pow(precision.min(MAX_PRICE_PRECISION)),
        }
    }

    /// Convert a positive finite floating-point `min_move` into its shortest exact rational
    /// representation (`0.01 -> 1/100`, `0.05 -> 1/20`, `0.25 -> 1/4`, `0.03125 -> 1/32`,
    /// `0.015625 -> 1/64`, `1e-8 -> 1/10^8`, `2.5 -> 5/2`). For non-terminating decimals such
    /// as `1.0 / 3.0`, falls back to a bounded continued-fraction convergent within `4 * EPSILON`.
    pub fn from_decimal(min_move: f64) -> Option<Self> {
        if !min_move.is_finite() || min_move <= 0.0 {
            return None;
        }
        if let Some(exact) = parse_shortest_decimal_rational(min_move) {
            return Some(exact);
        }
        approximate_continued_fraction(min_move)
    }

    pub const fn numerator(self) -> u64 {
        self.numerator
    }

    pub const fn denominator(self) -> u64 {
        self.denominator
    }

    /// Numeric value `numerator / denominator` as `f64`.
    pub fn as_f64(self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }

    /// Price-scale tick base (`round(denominator / numerator)` clamped to `1..=MAX_TICK_DENOMINATOR`)
    /// consumed by `PriceTickSpanCalculator`.
    pub fn tick_base(self) -> i64 {
        (self.denominator as f64 / self.numerator as f64)
            .round()
            .clamp(1.0, MAX_TICK_DENOMINATOR as f64) as i64
    }

    /// Exact number of decimal digits needed to display every multiple of this increment without
    /// decimal truncation, or `None` when the denominator has prime factors other than 2 and 5
    /// (such as `1/3`).
    pub fn exact_decimal_precision(self) -> Option<u32> {
        let mut d = self.denominator;
        let mut twos = 0u32;
        let mut fives = 0u32;
        while d.is_multiple_of(2) {
            d /= 2;
            twos += 1;
        }
        while d.is_multiple_of(5) {
            d /= 5;
            fives += 1;
        }
        (d == 1).then(|| twos.max(fives))
    }

    /// Convert `price` to its signed integer tick index under `rounding`.
    ///
    /// Detects IEEE-754 representation noise around exact integer ticks (`0.29 / 0.01`,
    /// `0.07 / 0.01`) and exact half-ticks (`1.005 / 0.01`, `100.025 / 0.05`, `1.5e-8 / 1e-8`)
    /// so every [`TickRounding`] mode behaves deterministically on both decimal and binary-exact
    /// inputs. Returns `None` for non-finite inputs or values whose tick index exceeds `1e30`.
    pub fn tick_index(self, price: f64, rounding: TickRounding) -> Option<i128> {
        if !price.is_finite() {
            return None;
        }
        if price == 0.0 {
            return Some(0);
        }
        let num = self.numerator as f64;
        let den = self.denominator as f64;
        let scaled = {
            let prod = price * den;
            if prod.is_finite() {
                prod / num
            } else {
                (price / num) * den
            }
        };
        if !scaled.is_finite() || scaled.abs() > 1e30 {
            return None;
        }

        let half_scaled = scaled * 2.0;
        let nearest_half = half_scaled.round();
        // Relative tolerance covers the input double's decimal-to-binary ULP plus the rational
        // scaling multiply/divide while staying many orders of magnitude below real tick offsets.
        let tol = 8.0 * f64::EPSILON * nearest_half.abs().max(1.0);
        if (half_scaled - nearest_half).abs() <= tol {
            let h = nearest_half as i128;
            if h % 2 == 0 {
                return Some(h / 2);
            }
            return Some(rounding.resolve_half_tick(h));
        }

        let index = match rounding {
            TickRounding::HalfAwayFromZero
            | TickRounding::HalfUp
            | TickRounding::HalfDown
            | TickRounding::HalfToEven => scaled.round() as i128,
            TickRounding::Floor => scaled.floor() as i128,
            TickRounding::Ceil => scaled.ceil() as i128,
            TickRounding::Trunc => scaled.trunc() as i128,
        };
        Some(index)
    }

    /// Reconstruct the exact IEEE-754 `f64` for signed tick index `ticks`, never producing `-0.0`.
    pub fn price_from_ticks(self, ticks: i128) -> f64 {
        if ticks == 0 {
            return 0.0;
        }
        let value = match ticks.checked_mul(i128::from(self.numerator)) {
            Some(product) => (product as f64) / (self.denominator as f64),
            None => (ticks as f64) * (self.numerator as f64) / (self.denominator as f64),
        };
        if value == 0.0 { 0.0 } else { value }
    }

    /// Quantize `price` onto this tick grid under `rounding`. Non-finite or out-of-range inputs
    /// pass through unchanged.
    pub fn quantize(self, price: f64, rounding: TickRounding) -> f64 {
        match self.tick_index(price, rounding) {
            Some(ticks) => self.price_from_ticks(ticks),
            None => price,
        }
    }

    /// Quantize `price` under `rounding`, offset by `delta_ticks` whole ticks, and reconstruct
    /// without accumulating step drift.
    pub fn step_price(self, price: f64, delta_ticks: i128, rounding: TickRounding) -> f64 {
        match self.tick_index(price, rounding) {
            Some(ticks) => self.price_from_ticks(ticks.saturating_add(delta_ticks)),
            None => price,
        }
    }

    /// Whether `price` already sits on an exact integer multiple of this increment (within the
    /// shared floating-point tick tolerance).
    pub fn is_aligned(self, price: f64) -> bool {
        if !price.is_finite() {
            return false;
        }
        if price == 0.0 {
            return true;
        }
        let num = self.numerator as f64;
        let den = self.denominator as f64;
        let scaled = {
            let prod = price * den;
            if prod.is_finite() {
                prod / num
            } else {
                (price / num) * den
            }
        };
        if !scaled.is_finite() || scaled.abs() > 1e30 {
            return false;
        }
        let nearest = scaled.round();
        let tol = 8.0 * f64::EPSILON * nearest.abs().max(1.0);
        (scaled - nearest).abs() <= tol
    }
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Parse the shortest round-trip scientific representation (`format!("{v:e}")`) into an exact
/// reduced rational when its reduced denominator fits within `MAX_TICK_DENOMINATOR`.
fn parse_shortest_decimal_rational(value: f64) -> Option<PriceIncrement> {
    let repr = format!("{value:e}");
    let (mantissa_str, exp_str) = repr.split_once('e')?;
    let mut exp: i32 = exp_str.parse().ok()?;
    let mut mantissa: u128 = 0;
    let mut seen_dot = false;
    for byte in mantissa_str.bytes() {
        match byte {
            b'.' => seen_dot = true,
            b'0'..=b'9' => {
                mantissa = mantissa
                    .checked_mul(10)?
                    .checked_add(u128::from(byte - b'0'))?;
                if seen_dot {
                    exp -= 1;
                }
            }
            _ => return None,
        }
    }
    if mantissa == 0 {
        return None;
    }
    let (num, den): (u128, u128) = if exp >= 0 {
        let pow10 = 10_u128.checked_pow(exp as u32)?;
        (mantissa.checked_mul(pow10)?, 1)
    } else {
        let neg_exp = exp.unsigned_abs();
        if neg_exp > 38 {
            return None;
        }
        let pow10 = 10_u128.checked_pow(neg_exp)?;
        let g = gcd_u128(mantissa, pow10);
        (mantissa / g, pow10 / g)
    };
    if num == 0 || num > u128::from(u64::MAX) || den == 0 || den > u128::from(MAX_TICK_DENOMINATOR)
    {
        return None;
    }
    Some(PriceIncrement {
        numerator: num as u64,
        denominator: den as u64,
    })
}

/// Bounded continued-fraction convergent for non-terminating decimal inputs like `1.0 / 3.0`.
fn approximate_continued_fraction(value: f64) -> Option<PriceIncrement> {
    let tol = 4.0 * f64::EPSILON * value;
    let max_den = u128::from(MAX_TICK_DENOMINATOR);
    let mut x = value;
    let (mut p_prev, mut p_curr): (u128, u128) = (0, 1);
    let (mut q_prev, mut q_curr): (u128, u128) = (1, 0);
    for _ in 0..24 {
        let a_f = x.floor();
        if !a_f.is_finite() || a_f < 0.0 || a_f > u64::MAX as f64 {
            break;
        }
        let a = a_f as u128;
        let p_next = a.checked_mul(p_curr).and_then(|v| v.checked_add(p_prev));
        let q_next = a.checked_mul(q_curr).and_then(|v| v.checked_add(q_prev));
        let (Some(p_next), Some(q_next)) = (p_next, q_next) else {
            break;
        };
        if q_next > max_den || p_next > u128::from(u64::MAX) {
            break;
        }
        p_prev = p_curr;
        p_curr = p_next;
        q_prev = q_curr;
        q_curr = q_next;
        if q_curr > 0 && p_curr > 0 {
            let approx = p_curr as f64 / q_curr as f64;
            if (approx - value).abs() <= tol {
                return PriceIncrement::rational(p_curr as u64, q_curr as u64);
            }
        }
        let rem = x - a_f;
        if rem <= f64::EPSILON {
            break;
        }
        x = 1.0 / rem;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimal_and_binary_rational_increments() {
        assert_eq!(
            PriceIncrement::from_decimal(0.01),
            PriceIncrement::rational(1, 100)
        );
        assert_eq!(
            PriceIncrement::from_decimal(0.05),
            PriceIncrement::rational(1, 20)
        );
        assert_eq!(
            PriceIncrement::from_decimal(0.25),
            PriceIncrement::rational(1, 4)
        );
        assert_eq!(
            PriceIncrement::from_decimal(1.0 / 32.0),
            PriceIncrement::rational(1, 32)
        );
        assert_eq!(
            PriceIncrement::from_decimal(1.0 / 64.0),
            PriceIncrement::rational(1, 64)
        );
        assert_eq!(
            PriceIncrement::from_decimal(1.0 / 128.0),
            PriceIncrement::rational(1, 128)
        );
        assert_eq!(
            PriceIncrement::from_decimal(0.00000001),
            PriceIncrement::rational(1, 100_000_000)
        );
        assert_eq!(
            PriceIncrement::from_decimal(1e-12),
            PriceIncrement::rational(1, 1_000_000_000_000)
        );
        assert_eq!(
            PriceIncrement::from_decimal(2.5),
            PriceIncrement::rational(5, 2)
        );
        assert_eq!(
            PriceIncrement::from_decimal(1.0 / 3.0),
            PriceIncrement::rational(1, 3)
        );
        assert_eq!(PriceIncrement::from_decimal(0.0), None);
        assert_eq!(PriceIncrement::from_decimal(-0.01), None);
        assert_eq!(PriceIncrement::from_decimal(f64::NAN), None);
        assert_eq!(PriceIncrement::rational(0, 32), None);
        assert_eq!(PriceIncrement::rational(1, 0), None);
    }

    #[test]
    fn half_tick_rounding_modes_are_exact_for_positive_and_negative_prices() {
        let cent = PriceIncrement::rational(1, 100).unwrap();
        // Exact decimal half-ticks (1.005 is 1 ULP below 1.005 in IEEE-754).
        assert_eq!(cent.quantize(1.005, TickRounding::HalfAwayFromZero), 1.01);
        assert_eq!(cent.quantize(-1.005, TickRounding::HalfAwayFromZero), -1.01);
        assert_eq!(cent.quantize(1.005, TickRounding::HalfUp), 1.01);
        assert_eq!(cent.quantize(-1.005, TickRounding::HalfUp), -1.0);
        assert_eq!(cent.quantize(1.005, TickRounding::HalfDown), 1.0);
        assert_eq!(cent.quantize(-1.005, TickRounding::HalfDown), -1.01);
        assert_eq!(cent.quantize(1.005, TickRounding::HalfToEven), 1.0);
        assert_eq!(cent.quantize(1.015, TickRounding::HalfToEven), 1.02);
        assert_eq!(cent.quantize(-1.005, TickRounding::HalfToEven), -1.0);
        assert_eq!(cent.quantize(-1.015, TickRounding::HalfToEven), -1.02);
        assert_eq!(cent.quantize(1.005, TickRounding::Floor), 1.0);
        assert_eq!(cent.quantize(-1.005, TickRounding::Floor), -1.01);
        assert_eq!(cent.quantize(1.005, TickRounding::Ceil), 1.01);
        assert_eq!(cent.quantize(-1.005, TickRounding::Ceil), -1.0);
        assert_eq!(cent.quantize(1.005, TickRounding::Trunc), 1.0);
        assert_eq!(cent.quantize(-1.005, TickRounding::Trunc), -1.0);

        // Exact integer ticks never jump under Floor/Ceil due to IEEE-754 representation noise.
        assert_eq!(cent.quantize(0.29, TickRounding::Floor), 0.29);
        assert_eq!(cent.quantize(0.07, TickRounding::Ceil), 0.07);
        assert_eq!(cent.quantize(-0.29, TickRounding::Ceil), -0.29);
        assert_eq!(cent.quantize(-0.07, TickRounding::Floor), -0.07);
        assert!(cent.is_aligned(0.29));
        assert!(cent.is_aligned(0.07));
        assert!(!cent.is_aligned(0.295));

        // Never returns -0.0.
        assert_eq!(
            cent.quantize(-0.001, TickRounding::HalfAwayFromZero)
                .to_bits(),
            0.0_f64.to_bits()
        );
    }

    #[test]
    fn covers_nickel_quarter_fractional_and_high_precision_increments() {
        let nickel = PriceIncrement::from_decimal(0.05).unwrap();
        assert_eq!(nickel.quantize(0.15, TickRounding::HalfAwayFromZero), 0.15);
        assert_eq!(
            nickel.quantize(100.025, TickRounding::HalfAwayFromZero),
            100.05
        );
        assert_eq!(nickel.quantize(100.025, TickRounding::HalfToEven), 100.0);
        assert_eq!(
            nickel.quantize(-100.025, TickRounding::HalfAwayFromZero),
            -100.05
        );
        assert_eq!(nickel.quantize(-100.025, TickRounding::HalfUp), -100.0);

        let quarter = PriceIncrement::from_decimal(0.25).unwrap();
        assert_eq!(
            quarter.quantize(100.125, TickRounding::HalfAwayFromZero),
            100.25
        );
        assert_eq!(quarter.quantize(100.125, TickRounding::HalfToEven), 100.0);
        assert_eq!(quarter.quantize(100.375, TickRounding::HalfToEven), 100.5);
        assert_eq!(
            quarter.quantize(-100.125, TickRounding::HalfAwayFromZero),
            -100.25
        );

        let t32 = PriceIncrement::rational(1, 32).unwrap();
        assert_eq!(t32.tick_base(), 32);
        assert_eq!(
            t32.quantize(100.0 + 1.0 / 64.0, TickRounding::HalfAwayFromZero),
            100.0 + 1.0 / 32.0
        );
        assert_eq!(
            t32.quantize(100.0 + 1.0 / 64.0, TickRounding::HalfToEven),
            100.0
        );
        assert_eq!(
            t32.quantize(-(100.0 + 1.0 / 64.0), TickRounding::HalfAwayFromZero),
            -(100.0 + 1.0 / 32.0)
        );

        let t64 = PriceIncrement::rational(1, 64).unwrap();
        assert_eq!(t64.tick_base(), 64);
        assert_eq!(
            t64.quantize(100.0 + 1.0 / 128.0, TickRounding::HalfAwayFromZero),
            100.0 + 1.0 / 64.0
        );
        assert_eq!(
            t64.quantize(100.0 + 1.0 / 128.0, TickRounding::HalfDown),
            100.0
        );

        let sat = PriceIncrement::from_decimal(0.00000001).unwrap();
        assert_eq!(
            sat.quantize(0.00000003, TickRounding::HalfAwayFromZero),
            0.00000003
        );
        assert_eq!(
            sat.quantize(0.000000015, TickRounding::HalfAwayFromZero),
            0.00000002
        );
        assert_eq!(
            sat.quantize(-0.000000015, TickRounding::HalfAwayFromZero),
            -0.00000002
        );
        assert_eq!(
            sat.quantize(0.000000025, TickRounding::HalfToEven),
            0.00000002
        );

        // Repeated stepping incurs zero drift across 1,000 up + 1,000 down ticks.
        let mut p = 100.05;
        for _ in 0..1000 {
            p = nickel.step_price(p, 1, TickRounding::HalfAwayFromZero);
        }
        assert_eq!(p, 150.05);
        for _ in 0..1000 {
            p = nickel.step_price(p, -1, TickRounding::HalfAwayFromZero);
        }
        assert_eq!(p, 100.05);
    }
}
