//! T-3358 (plan unit P-19, B-9; ruling OD-3, requirements R-30, R-31; 06a AL-24 and AL-37): the
//! sender's ladders. When a message is not answered, the sender's sidecar re-sends the same
//! message id on a fixed ladder of its priority class until it is answered or ended. This is
//! code on a schedule, never a model turn (R-30.a4).
//!
//! Two ladders (R-30.a1, R-30.a2):
//! * normal (priority below 5): each rung twice, at 1 min, 5 min, 15 min, 1 h, 4 h, 1 day,
//!   3 days, 1 week, 1 month, 1 quarter, 1 year. 22 polls, each interval counted from the
//!   previous poll (R-30.e).
//! * urgent (priority 5 or higher): poll moments after the send: 15 s, 30 s, 45 s; 1, 2, 3, 4,
//!   5, 10, 15, 30, 45 min; 1, 2, 3, 4, 8, 12, 16, 20, 24 h; 2..7 days; 2, 3, 4 weeks; 1, 2, 3
//!   months; 2, 3, 4 quarters; 2 years. The moments R-30.a2 lists are 37; its text says "43
//!   polls". The listed moments are built; the count is reported as a discrepancy in the task.
//!
//! Jitter and the early re-send refusal (R-56, ARC4 6.3.5, AL-24, E-54): each rung waits its
//! interval times a factor drawn uniformly from [0.8, 1.2], once per (message, rung), and
//! stored with the message so a restart does not draw an earlier time. A re-send earlier than
//! 0.8 of its rung is refused by this ledger whatever asked for it.
//!
//! This module is the schedule only. `send.rs` keeps the durable record per message and does
//! the re-send; the switch is there too.

const S: u64 = 1_000;
const MIN: u64 = 60 * S;
const H: u64 = 60 * MIN;
const D: u64 = 24 * H;
const W: u64 = 7 * D;
/// A month is 30 days, a quarter 91 days, a year 365 days: the ladder needs fixed lengths.
const MONTH: u64 = 30 * D;
const QUARTER: u64 = 91 * D;
const YEAR: u64 = 365 * D;

/// The normal ladder: the interval before each poll, counted from the previous one.
pub const NORMAL: [u64; 22] =
    [MIN, MIN, 5 * MIN, 5 * MIN, 15 * MIN, 15 * MIN, H, H, 4 * H, 4 * H, D, D, 3 * D, 3 * D, W, W, MONTH, MONTH, QUARTER, QUARTER, YEAR, YEAR];

/// The urgent ladder as R-30.a2 states it: poll moments after the send.
pub const URGENT_MOMENTS: [u64; 37] = [
    15 * S,
    30 * S,
    45 * S,
    MIN,
    2 * MIN,
    3 * MIN,
    4 * MIN,
    5 * MIN,
    10 * MIN,
    15 * MIN,
    30 * MIN,
    45 * MIN,
    H,
    2 * H,
    3 * H,
    4 * H,
    8 * H,
    12 * H,
    16 * H,
    20 * H,
    24 * H,
    2 * D,
    3 * D,
    4 * D,
    5 * D,
    6 * D,
    7 * D,
    2 * W,
    3 * W,
    4 * W,
    MONTH,
    2 * MONTH,
    3 * MONTH,
    2 * QUARTER,
    3 * QUARTER,
    4 * QUARTER,
    2 * YEAR,
];

/// Priority 5 or higher is urgent (R-30.a2). Anything that does not parse is normal.
pub fn is_urgent(priority: &str) -> bool {
    priority.trim().parse::<i64>().is_ok_and(|p| p >= 5)
}

/// How many polls the ladder of this class has.
pub fn rungs(urgent: bool) -> u32 {
    if urgent { URGENT_MOMENTS.len() as u32 } else { NORMAL.len() as u32 }
}

/// The interval before poll number `rung` (0-based), counted from the previous poll (or from
/// the send for rung 0). `None` after the last rung: the ladder has ended.
pub fn interval(urgent: bool, rung: u32) -> Option<u64> {
    let r = rung as usize;
    if urgent {
        let at = *URGENT_MOMENTS.get(r)?;
        Some(if r == 0 { at } else { at - URGENT_MOMENTS[r - 1] })
    } else {
        NORMAL.get(r).copied()
    }
}

pub const FACTOR_MIN_PPM: u32 = 800_000;
pub const FACTOR_MAX_PPM: u32 = 1_200_000;

/// A jitter factor in parts per million, uniform over [0.8, 1.2], from 64 random bits.
pub fn factor_from(bits: u64) -> u32 {
    FACTOR_MIN_PPM + (bits % u64::from(FACTOR_MAX_PPM - FACTOR_MIN_PPM + 1)) as u32
}

/// A fresh jitter factor from the system's random source.
pub fn draw_factor() -> u32 {
    use rand_core::RngCore;
    factor_from(rand_core::OsRng.next_u64())
}

fn scaled(interval: u64, ppm: u32) -> u64 {
    (u128::from(interval) * u128::from(ppm) / 1_000_000) as u64
}

/// When poll `rung` is due: the previous send plus the rung's interval times its stored
/// factor. `None` after the last rung. A factor outside [0.8, 1.2] (a damaged record) is
/// pulled back into the range: it can never make a re-send earlier than 0.8 of the rung.
pub fn due_at(last_send_ms: u64, urgent: bool, rung: u32, factor_ppm: u32) -> Option<u64> {
    let f = factor_ppm.clamp(FACTOR_MIN_PPM, FACTOR_MAX_PPM);
    Some(last_send_ms.saturating_add(scaled(interval(urgent, rung)?, f)))
}

/// The ledger's own check (FCW-107): is a re-send at `now_ms` earlier than 0.8 of its rung?
/// True also after the last rung: there is no rung left to re-send on.
pub fn too_early(now_ms: u64, last_send_ms: u64, urgent: bool, rung: u32) -> bool {
    match interval(urgent, rung) {
        None => true,
        Some(i) => now_ms < last_send_ms.saturating_add(scaled(i, FACTOR_MIN_PPM)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r30e_the_normal_ladder_is_each_rung_twice_22_polls() {
        assert_eq!(rungs(false), 22);
        let want = [1, 1, 5, 5, 15, 15, 60, 60, 240, 240, 1440, 1440, 4320, 4320, 10080, 10080, 43200, 43200, 131040, 131040, 525600, 525600];
        for (r, m) in want.iter().enumerate() {
            assert_eq!(interval(false, r as u32), Some(m * MIN), "rung {r}");
        }
        assert_eq!(interval(false, 22), None, "after the last rung the ladder has ended");
        // a little more than two years in all
        let total: u64 = NORMAL.iter().sum();
        assert!(total > 2 * YEAR && total < 3 * YEAR, "{total}");
    }

    #[test]
    fn r30e_the_urgent_ladder_polls_at_the_stated_moments() {
        // the first twelve, as R-30.e states them: 15 s, 30 s, 45 s, then 1, 2, 3, 4, 5, 10, 15, 30, 45 min
        let mut at = 0;
        let mut moments = vec![];
        for r in 0..rungs(true) {
            at += interval(true, r).unwrap();
            moments.push(at);
        }
        assert_eq!(&moments[..12], &[15 * S, 30 * S, 45 * S, MIN, 2 * MIN, 3 * MIN, 4 * MIN, 5 * MIN, 10 * MIN, 15 * MIN, 30 * MIN, 45 * MIN]);
        assert_eq!(moments, URGENT_MOMENTS.to_vec(), "intervals add up to the moments");
        assert_eq!(*moments.last().unwrap(), 2 * YEAR, "the last poll is at two years");
        assert!(URGENT_MOMENTS.windows(2).all(|w| w[0] < w[1]), "strictly later each time");
        assert_eq!(interval(true, rungs(true)), None);
    }

    #[test]
    fn priority_five_and_up_is_urgent() {
        for (p, u) in [("5", true), ("9", true), ("4", false), ("0", false), ("-9", false), ("", false), ("high", false), (" 7 ", true)] {
            assert_eq!(is_urgent(p), u, "{p:?}");
        }
    }

    /// E-54: 10^4 attempts at random times; every accepted one is at or after 0.8 of its rung,
    /// every earlier one is refused; the factors cover [0.8, 1.2] evenly.
    #[test]
    fn e54_no_resend_earlier_than_point_eight_of_its_rung_and_the_jitter_is_uniform() {
        // a small deterministic generator: the test must not depend on the system's randomness
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut factors = vec![];
        let (mut accepted, mut refused) = (0u32, 0u32);
        for _ in 0..10_000 {
            let urgent = next() % 2 == 0;
            let rung = (next() % u64::from(rungs(urgent))) as u32;
            let i = interval(urgent, rung).unwrap();
            let last = next() % (10 * YEAR);
            let f = factor_from(next());
            factors.push(f);
            // the scheduled time is never early
            let due = due_at(last, urgent, rung, f).unwrap();
            assert!(!too_early(due, last, urgent, rung), "the scheduled time is refused: rung {rung} factor {f}");
            assert!(due <= last + i * 12 / 10, "later than 1.2 of the rung");
            // an attempt at a random time inside 0..1.5 of the rung
            let attempt = last + next() % (i * 3 / 2);
            if too_early(attempt, last, urgent, rung) {
                refused += 1;
                assert!(attempt < last + i * 8 / 10);
            } else {
                accepted += 1;
                assert!(attempt >= last + i * 8 / 10 - 1, "accepted before 0.8 of the rung");
            }
        }
        assert!(accepted > 3000 && refused > 4000, "both cases met: {accepted} accepted, {refused} refused");
        assert!(factors.iter().all(|f| (FACTOR_MIN_PPM..=FACTOR_MAX_PPM).contains(f)));
        // Kolmogorov-Smirnov against uniform on [0.8, 1.2]: D below the 1% critical value
        factors.sort_unstable();
        let n = factors.len() as f64;
        let d = factors
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let u = f64::from(*f - FACTOR_MIN_PPM) / f64::from(FACTOR_MAX_PPM - FACTOR_MIN_PPM);
                ((k as f64 + 1.0) / n - u).abs().max((u - k as f64 / n).abs())
            })
            .fold(0.0, f64::max);
        assert!(d < 1.628 / n.sqrt(), "KS distance {d} is above the 1% critical value");
    }

    #[test]
    fn a_damaged_factor_never_makes_a_resend_early_or_endlessly_late() {
        assert_eq!(due_at(1000, false, 0, 0), Some(1000 + 48_000), "pulled up to 0.8");
        assert_eq!(due_at(1000, false, 0, u32::MAX), Some(1000 + 72_000), "pulled down to 1.2");
        assert_eq!(due_at(1000, false, 22, 1_000_000), None);
        assert!(too_early(5, 0, false, 22), "no rung left: nothing to re-send on");
        assert_eq!(due_at(u64::MAX - 5, false, 0, 1_000_000), Some(u64::MAX), "no overflow");
    }

    #[test]
    fn the_system_draw_stays_in_range() {
        for _ in 0..1000 {
            assert!((FACTOR_MIN_PPM..=FACTOR_MAX_PPM).contains(&draw_factor()));
        }
    }
}
