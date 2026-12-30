//! Which modules compute otherwise in machine code than in Luau's interpreter, see `settle`.

/// Whether `source` takes the rest of a division or uses vectors. Not counted is `a % b` with `b` written as 1, 2, 4, 8, ..: every step of `a - floor(a / b) * b` is exact then but the
/// last, which both round alike. A `%` in a comment or a string is none.
pub fn differs(source: &str) -> bool {
    if !source.contains('%') && !source.contains("vector") {
        return false;
    }
    let code = code(source);
    code.contains("vector") || code.match_indices('%').any(|(at, _)| !starts_with_power_of_two(&code[at + 1..]))
}

/// Whether the right side of a `%` is such a number and nothing that belongs to it follows.
fn starts_with_power_of_two(after: &str) -> bool {
    let after = after.trim_start();
    let (number, rest) = after.split_at(after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len()));
    let whole = !rest.starts_with(|c: char| c == '.' || c == '_' || c.is_ascii_alphanumeric()) || rest.starts_with("..");
    whole && !rest.trim_start().starts_with(['^', ':']) && number.parse().is_ok_and(u64::is_power_of_two)
}

/// `source` without its comments and strings; of `a {x} b` in backticks the `x` stays.
fn code(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut code = Vec::with_capacity(bytes.len());
    // For each string in backticks around this place: how many `{` are open in its value.
    let mut around: Vec<usize> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &bytes[at..];
        let skip = match rest[0] {
            b'-' if rest.starts_with(b"--") => {
                let line = || rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
                long(&rest[2..]).map_or_else(line, |length| 2 + length)
            }
            b'[' => long(rest).unwrap_or(0),
            quote @ (b'"' | b'\'') => 1 + text(&rest[1..], &[quote]),
            b'{' => {
                around.last_mut().into_iter().for_each(|open| *open += 1);
                0
            }
            b'}' if around.last().is_some_and(|open| *open > 0) => {
                around.last_mut().into_iter().for_each(|open| *open -= 1);
                0
            }
            // The begin of a string in backticks, or its next piece after a value.
            b'`' | b'}' if rest[0] == b'`' || around.pop().is_some() => {
                let length = 1 + text(&rest[1..], b"`{");
                if bytes.get(at + length - 1) == Some(&b'{') {
                    around.push(0);
                }
                length
            }
            _ => 0,
        };
        code.push(if skip == 0 { rest[0] } else { b' ' });
        at += skip.max(1);
    }
    String::from_utf8_lossy(&code).into_owned()
}

/// How long the text in front is, with the one of `ends` that ends it.
fn text(rest: &[u8], ends: &[u8]) -> usize {
    let mut at = 0;
    while at < rest.len() && !ends.contains(&rest[at]) {
        at += match rest[at..] {
            // The brace of `\u{1F600}` begins no value.
            [b'\\', b'u', b'{', ..] => 3,
            [b'\\', ..] => 2,
            _ => 1,
        };
    }
    at + 1
}

/// How long `[[ .. ]]` or `[==[ .. ]==]` is, if one begins here.
fn long(rest: &[u8]) -> Option<usize> {
    let level = rest.get(1..)?.iter().take_while(|b| **b == b'=').count();
    if rest[0] != b'[' || rest.get(1 + level) != Some(&b'[') {
        return None;
    }
    let close = [b"]", &rest[1..=level], b"]"].concat();
    let inside = &rest[2 + level..];
    Some(inside.windows(close.len()).position(|w| w == close).map_or(rest.len(), |at| 2 + level + at + close.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_differs() {
        for source in [
            "return a % b",
            "return a%7",
            "a %= 4",
            "return a % 0.5",
            "return a % 2.5",
            "return a % 2 ^ 0.5",
            "return a % 2 :: number ^ 0.5",
            "return a % 1e3",
            "return a % 1_0",
            "return a % 0x3",
            "return a % 2, b % 3",
            "return a -- text\n % b",
            "return a % --[[ 4 ]] b",
            "return vector.dot(a, b)",
            "local v = vector",
            // What hides nothing.
            "local s = 'it\\'s' return a % b",
            "local s = \"a\\\n b\" return a % b, '\"'",
            "local s = \"\\z\n  b\" return a % b, '\"'",
            "local s = [==[ ]] ]==] return a % b",
            "--[==[ ]] ]==] return a % b",
            "-- [[ one line\nreturn a % b -- ]]",
            "local s = `it's {x}` return a % b, 'x'",
            "local s = `{a % b}`",
            "local s = `{ { n = a % b }.n }%`",
            "local s = `{f(`it's {a % b}`)}`",
            "local s = `\\u{41} it's \\{` return a % b, 'x'",
            "local s = `-- {x}` return a % b",
            "local t = { `{x}` } return a % b",
        ] {
            assert!(differs(source), "{source}");
        }
        for source in [
            "return a % 1",
            "return a%2 == 0",
            "return a % 1024 // 3, b % 4 .. 'x'",
            "return a % --[[ b ]] 8",
            "return a -- 10 % of b",
            "return --[[ a % b\n]] a",
            "return '10 % of', \"%d % b\", [[a % b]], [=[ a % b ]] ]=]",
            "return `{x}% of {y} % b`",
            "return `{ { n = x }.n } % b {`{y} % b`} % b`",
            "return a / b",
            "-- a vector\nreturn a",
        ] {
            assert!(!differs(source), "{source}");
        }
    }
}
