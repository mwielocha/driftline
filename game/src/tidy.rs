//! Every text on screen tidied before it is laid out: a number that comes
//! out as minus nothing ("-0", "-0.0": a tiny negative rounded away) shown
//! as plain 0.

use bevy::prelude::*;

/// `s` with each standalone negative zero ("-0", "-0.0", "-0.00", not
/// part of a name or a longer number: "VGC-0523", "2-0" untouched)
/// without its sign; None if there is none.
pub fn no_negative_zero(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut cut = Vec::new();
    let mut i = 0;
    while i + 1 < b.len() {
        let starts = b[i] == b'-' && b[i + 1] == b'0' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'.' || b[i - 1] == b'_'));
        if !starts {
            i += 1;
            continue;
        }
        // the number: 0, then (after a point) only zeros
        let mut j = i + 2;
        let mut zero = true;
        if j < b.len() && b[j].is_ascii_digit() {
            // ("-01": not a zero as written)
            zero = false;
        } else if j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
            j += 1;
            while j < b.len() && b[j].is_ascii_digit() {
                zero &= b[j] == b'0';
                j += 1;
            }
        }
        if zero {
            cut.push(i);
        }
        i = j;
    }
    if cut.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    let mut from = 0;
    for c in cut {
        out.push_str(&s[from..c]);
        from = c + 1;
    }
    out.push_str(&s[from..]);
    Some(out)
}

/// (PostUpdate, before the text is measured)
pub fn texts(mut texts: Query<&mut Text, Changed<Text>>, mut spans: Query<&mut TextSpan, Changed<TextSpan>>) {
    for mut t in texts.iter_mut() {
        if let Some(s) = no_negative_zero(&t.0) {
            t.0 = s;
        }
    }
    for mut t in spans.iter_mut() {
        if let Some(s) = no_negative_zero(&t.0) {
            t.0 = s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::no_negative_zero as f;

    #[test]
    fn negative_zero_is_zero() {
        assert_eq!(f("-0").as_deref(), Some("0"));
        assert_eq!(f("speed -0 m/s, -0.0 g, (-0.00%)").as_deref(), Some("speed 0 m/s, 0.0 g, (0.00%)"));
        assert_eq!(f("at -0.").as_deref(), Some("at 0."));
        assert_eq!(f("x-0 -0km").as_deref(), Some("x-0 0km"));
        for kept in ["-0.5", "-0.05 rad", "-01", "VGC-0523", "IND-0", "2-0", "1.-0", "-10", "0", "+0"] {
            assert_eq!(f(kept), None, "{kept}");
        }
    }
}
