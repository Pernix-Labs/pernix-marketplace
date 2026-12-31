//! Text of a time and of an actor in stored lines (D7, D12). An expert mark uses the same text.

use core::fmt;

use crate::actor::{Actor, AgentActor};
use crate::text::{TextError, TextField, parse_agent_name, parse_handle, parse_model_name};
use crate::time::Millis;

const DAY_MS: i64 = 86_400_000;
/// 0000-01-01T00:00:00.000Z.
const DATE_MIN: i64 = -719_528 * DAY_MS;
/// 10000-01-01T00:00:00.000Z, first value written as decimal ms.
const DATE_END: i64 = 2_932_897 * DAY_MS;

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's algorithm).
const fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of `days_from_civil`: `(year, month, day)`.
const fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

const fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` for years 0000-9999, decimal ms otherwise (D12).
pub struct TimeText(pub Millis);

impl fmt::Display for TimeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = self.0.0;
        if !(DATE_MIN..DATE_END).contains(&ms) {
            return write!(f, "{ms}");
        }
        let (y, mo, d) = civil_from_days(ms.div_euclid(DAY_MS));
        let r = ms.rem_euclid(DAY_MS);
        let (h, mi, s, milli) = (r / 3_600_000, r / 60_000 % 60, r / 1000 % 60, r % 1000);
        write!(f, "{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{milli:03}Z")
    }
}

/// Decimal value of all-digit `b`, `None` if empty or not digits.
fn digits(b: &[u8]) -> Option<i64> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(b.iter().fold(0, |n, c| n * 10 + i64::from(c - b'0')))
}

/// Accepts exactly what `TimeText` writes.
pub fn parse_time(s: &str) -> Option<Millis> {
    let b = s.as_bytes();
    if b.len() == 24 && b.get(23) == Some(&b'Z') {
        let sep = [
            (4, b'-'),
            (7, b'-'),
            (10, b'T'),
            (13, b':'),
            (16, b':'),
            (19, b'.'),
        ];
        if !sep.iter().all(|&(i, c)| b.get(i) == Some(&c)) {
            return None;
        }
        let field = |from: usize, to: usize| digits(b.get(from..to)?);
        let (y, mo, d) = (field(0, 4)?, field(5, 7)?, field(8, 10)?);
        let (h, mi, sec, milli) = (
            field(11, 13)?,
            field(14, 16)?,
            field(17, 19)?,
            field(20, 23)?,
        );
        if !(1..=12).contains(&mo)
            || !(1..=days_in_month(y, mo)).contains(&d)
            || h > 23
            || mi > 59
            || sec > 59
        {
            return None;
        }
        let ms = days_from_civil(y, mo, d) * DAY_MS + ((h * 60 + mi) * 60 + sec) * 1000 + milli;
        return Some(Millis(ms));
    }
    let rest = b.strip_prefix(b"-").unwrap_or(b);
    if rest.first() == Some(&b'0') || !rest.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let ms: i64 = s.parse().ok()?;
    // Canonical only: in-range values must use the date form.
    (!(DATE_MIN..DATE_END).contains(&ms)).then_some(Millis(ms))
}

/// `human` | `system` | `<handle> <agent> <model|_>[ foreman]` (D7; `_` = no model since E2).
/// `_` is outside the model grammar, so a v0.0.5 model named `foreman` keeps its meaning.
const NO_MODEL: &str = "_";

pub struct ActorText<'a>(pub &'a Actor);

impl fmt::Display for ActorText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Actor::Human => f.write_str("human"),
            Actor::System => f.write_str("system"),
            Actor::Agent(a) => {
                write!(f, "{} {} ", a.handle, a.agent)?;
                match &a.model {
                    Some(m) => write!(f, "{m}")?,
                    None => f.write_str(NO_MODEL)?,
                }
                if a.foreman {
                    f.write_str(" foreman")?;
                }
                Ok(())
            }
        }
    }
}

/// Inverse of `ActorText`; each part validated by the P2 parsers.
pub fn parse_actor(s: &str) -> Result<Actor, TextError> {
    match s {
        "human" => return Ok(Actor::Human),
        "system" => return Ok(Actor::System),
        _ => {}
    }
    let shape = TextError::Shape {
        field: TextField::Handle,
    };
    let mut it = s.split(' ');
    let (Some(h), Some(a), Some(m)) = (it.next(), it.next(), it.next()) else {
        return Err(shape);
    };
    let foreman = match (it.next(), it.next()) {
        (None, _) => false,
        (Some("foreman"), None) => true,
        _ => return Err(shape),
    };
    let m = (m != NO_MODEL).then_some(m);
    Ok(Actor::Agent(AgentActor {
        handle: parse_handle(h)?,
        agent: parse_agent_name(a)?,
        model: m.map(parse_model_name).transpose()?,
        foreman,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(ms: i64) -> String {
        TimeText(Millis(ms)).to_string()
    }

    #[test]
    fn time_round_trip_at_bounds() {
        for (ms, text) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (1_794_904_802_113, "2026-11-17T08:40:02.113Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (DATE_MIN, "0000-01-01T00:00:00.000Z"),
            (DATE_END - 1, "9999-12-31T23:59:59.999Z"),
            (DATE_END, "253402300800000"),
            (DATE_MIN - 1, "-62167219200001"),
            (i64::MIN, "-9223372036854775808"),
            (i64::MAX, "9223372036854775807"),
        ] {
            assert_eq!(time(ms), text);
            assert_eq!(parse_time(text), Some(Millis(ms)), "{text}");
        }
        let mut x = 0x5052_4e58_u64;
        for _ in 0..10_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let ms = x.cast_signed() >> (x % 40);
            assert_eq!(parse_time(&time(ms)), Some(Millis(ms)), "{ms}");
        }
    }

    #[test]
    fn time_rejects_non_canonical() {
        for bad in [
            "",
            "-",
            "0",
            "-0",
            "5",
            "+253402300800000",
            "0253402300800000",
            "2026-02-29T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "2026-00-01T00:00:00.000Z",
            "2026-01-01T24:00:00.000Z",
            "2026-01-01T00:60:00.000Z",
            "2026-01-01T00:00:60.000Z",
            "2026-01-01 00:00:00.000Z",
            "2026-01-01T00:00:00.000z",
            "2026-01-01T00:00:00Z",
            "+026-01-01T00:00:00.000Z",
            "99999999999999999999",
        ] {
            assert_eq!(parse_time(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn actor_text_both_ways() {
        let agent = |foreman| {
            Actor::Agent(AgentActor {
                handle: parse_handle("term_8ca9cfc5-1b2c").unwrap(),
                agent: parse_agent_name("claude").unwrap(),
                model: Some(parse_model_name("claude-opus-5.5").unwrap()),
                foreman,
            })
        };
        for (a, text) in [
            (Actor::Human, "human"),
            (Actor::System, "system"),
            (agent(false), "term_8ca9cfc5-1b2c claude claude-opus-5.5"),
            (
                agent(true),
                "term_8ca9cfc5-1b2c claude claude-opus-5.5 foreman",
            ),
        ] {
            assert_eq!(ActorText(&a).to_string(), text);
            assert_eq!(parse_actor(text), Ok(a));
        }
        // E2: no model is the `_` marker; a model named `foreman` keeps v0.0.5's meaning.
        let named_foreman = |foreman| {
            let Actor::Agent(mut x) = agent(foreman) else {
                unreachable!()
            };
            x.model = Some(parse_model_name("foreman").unwrap());
            Actor::Agent(x)
        };
        for (a, text) in [
            (named_foreman(false), "term_8ca9cfc5-1b2c claude foreman"),
            (
                named_foreman(true),
                "term_8ca9cfc5-1b2c claude foreman foreman",
            ),
        ] {
            assert_eq!(ActorText(&a).to_string(), text);
            assert_eq!(parse_actor(text), Ok(a));
        }
        for foreman in [false, true] {
            let Actor::Agent(mut x) = agent(foreman) else {
                unreachable!()
            };
            x.model = None;
            let a = Actor::Agent(x);
            let text = if foreman {
                "term_8ca9cfc5-1b2c claude _ foreman"
            } else {
                "term_8ca9cfc5-1b2c claude _"
            };
            assert_eq!(ActorText(&a).to_string(), text);
            assert_eq!(parse_actor(text), Ok(a));
        }
        for bad in [
            "",
            "Human",
            "term_8c",
            "term_8c claude",
            "term_8c claude m foreman x",
            "term_8c claude m boss",
            "term_8c  claude m",
            "x claude m",
            "term_8c Claude m",
        ] {
            assert!(parse_actor(bad).is_err(), "{bad:?}");
        }
    }
}
