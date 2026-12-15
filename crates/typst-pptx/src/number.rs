//! `PowerPoint`'s auto-numbering schemes (`a:buAutoNum`) for typst's numbered
//! lists. The scheme comes from the enum's numbering pattern ("a." is
//! `alphaLcPeriod`); a numbering function has no pattern, so its scheme is
//! read from the labels typst drew, one scheme for the whole list.

/// The numeral kinds `PowerPoint` numbers with, by typst's pattern symbol.
const KINDS: [(&str, &str); 5] = [
    ("1", "arabic"),
    ("a", "alphaLc"),
    ("A", "alphaUc"),
    ("i", "romanLc"),
    ("I", "romanUc"),
];

/// The scheme for a kind and the affixes around the number: "a" between ""
/// and "." is `alphaLcPeriod`. `None` when `PowerPoint` has no such scheme.
fn scheme(kind: &str, prefix: &str, suffix: &str) -> Option<&'static str> {
    const SCHEMES: [&str; 16] = [
        "arabicPeriod",
        "arabicParenR",
        "arabicParenBoth",
        "arabicPlain",
        "alphaLcPeriod",
        "alphaLcParenR",
        "alphaLcParenBoth",
        "alphaUcPeriod",
        "alphaUcParenR",
        "alphaUcParenBoth",
        "romanLcPeriod",
        "romanLcParenR",
        "romanLcParenBoth",
        "romanUcPeriod",
        "romanUcParenR",
        "romanUcParenBoth",
    ];
    let affix = match (prefix, suffix) {
        ("", ".") => "Period",
        ("", ")") => "ParenR",
        ("(", ")") => "ParenBoth",
        ("", "") => "Plain",
        _ => return None,
    };
    SCHEMES.into_iter().find(|s| s.strip_prefix(kind) == Some(affix))
}

/// The scheme for a typst numbering pattern's symbol ("1", "a", "I", ...)
/// and the affixes around it; why not, when `PowerPoint` has none.
pub(crate) fn from_pattern(
    symbol: &str,
    prefix: &str,
    suffix: &str,
) -> Result<&'static str, String> {
    let label = format!("{prefix}{symbol}{suffix}");
    let kind = KINDS
        .iter()
        .find(|(s, _)| *s == symbol)
        .map(|(_, kind)| *kind)
        .ok_or_else(|| format!("PowerPoint has no numbering like {label:?}"))?;
    scheme(kind, prefix, suffix)
        .ok_or_else(|| format!("PowerPoint has no numbering like {label:?}"))
}

/// A label's affixes and number: "(iv)" is ("(", ")", "iv").
fn split(label: &str) -> Option<(&str, &str, &str)> {
    let label = label.trim();
    let (prefix, rest) = match label.strip_prefix('(') {
        Some(rest) => ("(", rest),
        None => ("", label),
    };
    let (body, suffix) = match rest.strip_suffix('.') {
        Some(body) => (body, "."),
        None => match rest.strip_suffix(')') {
            Some(body) => (body, ")"),
            None => (rest, ""),
        },
    };
    (!body.is_empty()).then_some((prefix, body, suffix))
}

/// The number a label shows in a scheme: "i." is 9 in `alphaLcPeriod` and
/// 1 in `romanLcPeriod`. `None` when the label isn't in that scheme.
pub(crate) fn number(label: &str, scheme_name: &str) -> Option<u32> {
    let (prefix, body, suffix) = split(label)?;
    let (_, kind) = KINDS
        .iter()
        .find(|(_, kind)| scheme(kind, prefix, suffix) == Some(scheme_name))?;
    value(body, kind)
}

/// A number written in a kind of numerals.
fn value(body: &str, kind: &str) -> Option<u32> {
    match kind {
        "arabic" => body
            .chars()
            .all(|c| c.is_ascii_digit())
            .then(|| body.parse().ok())
            .flatten(),
        "alphaLc" | "alphaUc" => {
            let lower = kind == "alphaLc";
            let mut chars = body.chars();
            let c = chars.next()?;
            let ok = chars.next().is_none()
                && c.is_ascii_alphabetic()
                && c.is_ascii_lowercase() == lower;
            ok.then(|| u32::from(c.to_ascii_lowercase()) - u32::from('a') + 1)
        }
        "romanLc" | "romanUc" => {
            let lower = kind == "romanLc";
            body.chars()
                .all(|c| c.is_ascii_lowercase() == lower)
                .then(|| roman(body))
                .flatten()
        }
        _ => None,
    }
}

/// A roman numeral's value ("iv" is 4), in either case; `None` otherwise.
fn roman(s: &str) -> Option<u32> {
    let value = |c: char| match c.to_ascii_lowercase() {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        'c' => Some(100),
        'd' => Some(500),
        'm' => Some(1000),
        _ => None,
    };
    let values: Vec<i64> = s.chars().map(value).collect::<Option<_>>()?;
    let mut total = 0;
    for (i, v) in values.iter().enumerate() {
        if values.get(i + 1).is_some_and(|next| next > v) {
            total -= v;
        } else {
            total += v;
        }
    }
    u32::try_from(total).ok().filter(|&n| n > 0)
}

/// One scheme for all of a list's labels, for a list typst numbered with a
/// function: the first kind (arabic, letters, roman numerals) that reads
/// every label, preferring numbers that count up by one from 1, then ones
/// that count up by one. "a." to "m." are letters, so "i." is 9; "i." and
/// "ii." are roman numerals; "i." alone is 1.
pub(crate) fn guess(labels: &[&str]) -> Result<&'static str, String> {
    let first = labels.first().ok_or("no labels")?;
    let (prefix, _, suffix) = split(first)
        .ok_or_else(|| format!("PowerPoint has no numbering like {first:?}"))?;
    let mut readable = vec![];
    for (_, kind) in KINDS {
        let Some(name) = scheme(kind, prefix, suffix) else {
            continue;
        };
        let numbers: Option<Vec<u32>> = labels.iter().map(|l| number(l, name)).collect();
        if let Some(numbers) = numbers {
            let counting = numbers.windows(2).all(|w| w[1] == w[0] + 1);
            readable.push((counting && numbers[0] == 1, counting, name));
        }
    }
    readable
        .iter()
        .find(|r| r.0)
        .or_else(|| readable.iter().find(|r| r.1))
        .or(readable.first())
        .map(|r| r.2)
        .ok_or_else(|| format!("PowerPoint has no numbering like {first:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_map_to_schemes() {
        assert_eq!(from_pattern("1", "", "."), Ok("arabicPeriod"));
        assert_eq!(from_pattern("a", "", ")"), Ok("alphaLcParenR"));
        assert_eq!(from_pattern("I", "(", ")"), Ok("romanUcParenBoth"));
        assert_eq!(from_pattern("1", "", ""), Ok("arabicPlain"));
        // No Greek numbering, no "1:" in PowerPoint.
        assert!(from_pattern("α", "", ".").is_err());
        assert!(from_pattern("1", "", ":").is_err());
    }

    #[test]
    fn labels_read_in_their_scheme() {
        assert_eq!(number("1.", "arabicPeriod"), Some(1));
        assert_eq!(number("12)", "arabicParenR"), Some(12));
        assert_eq!(number("(3)", "arabicParenBoth"), Some(3));
        assert_eq!(number("b.", "alphaLcPeriod"), Some(2));
        // In a letter list, "i." is the ninth item, not roman 1.
        assert_eq!(number("i.", "alphaLcPeriod"), Some(9));
        assert_eq!(number("i.", "romanLcPeriod"), Some(1));
        assert_eq!(number("IX.", "romanUcPeriod"), Some(9));
        assert_eq!(number("b.", "alphaUcPeriod"), None);
        assert_eq!(number("1.1.", "arabicPeriod"), None);
        assert_eq!(number("(1.", "arabicPeriod"), None);
    }

    #[test]
    fn a_list_without_a_pattern_gets_one_scheme() {
        let letters = ["a.", "b.", "c.", "d.", "e.", "f.", "g.", "h.", "i.", "j."];
        assert_eq!(guess(&letters), Ok("alphaLcPeriod"));
        assert_eq!(guess(&["i.", "ii.", "iii."]), Ok("romanLcPeriod"));
        assert_eq!(guess(&["i."]), Ok("romanLcPeriod"));
        assert_eq!(guess(&["3)", "4)"]), Ok("arabicParenR"));
        assert!(guess(&["1.1.", "1.2."]).is_err());
    }
}
