//! Bounded LRC expansion. No network, cache, audio or preparation access.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub seconds: f64,
    pub text: String,
}
pub(super) const MAX_BYTES: usize = 1024 * 1024;
const MAX_ROWS: usize = 32_768;
/// Compatibility reader: decline the complete document on a budget error.
/// Interactive callers use `checked_lines` to show the reason.
pub fn lines(lrc: &str) -> Vec<Line> {
    checked_lines(lrc).unwrap_or_default()
}
pub fn checked_lines(lrc: &str) -> Result<Vec<Line>, String> {
    if lrc.len() > MAX_BYTES {
        return Err("Lyrics are too large. Keep them under 1 MiB.".into());
    }
    let offset = lrc
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .parse::<f64>()
                .ok()
        })
        .filter(|v| v.is_finite())
        .unwrap_or(0.)
        / 1000.;
    let mut lines = Vec::new();
    let mut text_bytes = 0usize;
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(s) = rest.strip_prefix('[') {
            let Some((stamp, tail)) = s.split_once(']') else {
                break;
            };
            let Some((minute, second)) = stamp.split_once(':') else {
                break;
            };
            let (Ok(m), Ok(s)) = (minute.parse::<u32>(), second.parse::<f64>()) else {
                break;
            };
            if !s.is_finite() || !(0. ..60.).contains(&s) {
                break;
            }
            if lines.len() + times.len() >= MAX_ROWS {
                return Err("Lyrics have too many timed rows (limit 32,768). Shorten the lyrics and try again.".into());
            }
            times.push((m as f64 * 60. + s + offset).max(0.));
            rest = tail;
        }
        let text = rest.trim();
        text_bytes = times
            .len()
            .checked_mul(text.len())
            .and_then(|bytes| text_bytes.checked_add(bytes))
            .filter(|bytes| *bytes <= MAX_BYTES)
            .ok_or("Timed lyrics repeat too much text. Shorten the lyrics and try again.")?;
        for seconds in times {
            lines.push(Line {
                seconds,
                text: text.into(),
            });
        }
    }
    lines.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_timestamps_respect_the_lyrics_cache_budget() {
        let input = format!("{}{}", "[00:01]".repeat(300), "x".repeat(5000));
        assert!(input.len() < MAX_BYTES);
        assert!(
            lines(&input)
                .iter()
                .map(|line| line.text.len())
                .sum::<usize>()
                <= MAX_BYTES
        );
        assert!(
            checked_lines(&input)
                .unwrap_err()
                .contains("repeat too much")
        );
        assert!(
            lines(&input).is_empty(),
            "never return a partially accepted document"
        );
    }
    #[test]
    fn expansion_budget_applies_across_lines_and_counts_utf8_bytes() {
        let row = format!("{}{}", "[00:01]".repeat(100), "é".repeat(3000));
        assert!(checked_lines(&row).is_ok());
        assert!(checked_lines(&format!("{row}\n{row}")).is_err());
    }
    #[test]
    fn empty_text_cannot_bypass_the_timed_row_budget() {
        assert_eq!(
            checked_lines(&"[00:01]".repeat(MAX_ROWS)).unwrap().len(),
            MAX_ROWS
        );
        assert!(
            checked_lines(&"[00:01]".repeat(MAX_ROWS + 1))
                .unwrap_err()
                .contains("timed rows")
        );
    }
    #[test]
    fn raw_input_has_a_separate_byte_budget() {
        let text = "x".repeat(MAX_BYTES - "[00:01]".len());
        assert_eq!(
            checked_lines(&format!("[00:01]{text}")).unwrap()[0].text,
            text
        );
        assert!(checked_lines(&"x".repeat(MAX_BYTES + 1)).is_err());
    }
    #[test]
    fn ordinary_offsets_refrains_and_invalid_stamps_keep_their_behavior() {
        let got =
            checked_lines("[offset:100]\n[00:03][00:01]Héllo\n[00:02.50]World\n[00:99]Invalid")
                .unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].text, "Héllo");
        assert_eq!(got[1].text, "World");
        assert!((got[0].seconds - 1.1).abs() < 1e-9);
        assert!((got[2].seconds - 3.1).abs() < 1e-9);
    }
}
