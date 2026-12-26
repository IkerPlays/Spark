//! Colors for Rhai code. It only needs to look right while typing, so it is a
//! small scanner and not a parser.

use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Plain,
    Comment,
    Text,
    Number,
    Keyword,
    /// A variable Spark gives to scripts.
    Builtin,
}

const KEYWORDS: &[&str] = &[
    "break", "const", "continue", "do", "else", "false", "fn", "for", "if", "in", "let", "loop",
    "return", "switch", "throw", "true", "try", "catch", "until", "while",
];

/// Everything a script can read or write.
pub(super) const WRITABLE: &str =
    "x, y, rotation, scale, vx, vy, visible, text, destroy, go_to, sound, state";
pub(super) const READABLE: &str = "dt, time, grounded, left, right, up, down, jump, touching";

fn is_builtin(word: &str) -> bool {
    WRITABLE
        .split(", ")
        .chain(READABLE.split(", "))
        .any(|name| name == word)
}

/// Splits code into pieces that cover it completely, each with its kind.
fn tokens(code: &str) -> Vec<(Token, &str)> {
    let mut out = Vec::new();
    let mut rest = code;
    while let Some(first) = rest.chars().next() {
        let (kind, length) = if rest.starts_with("//") {
            (Token::Comment, rest.find('\n').unwrap_or(rest.len()))
        } else if let Some(body) = rest.strip_prefix("/*") {
            let end = body.find("*/").map_or(rest.len(), |i| i + 4);
            (Token::Comment, end)
        } else if first == '"' || first == '\'' || first == '`' {
            let mut escaped = false;
            let end = rest
                .char_indices()
                .skip(1)
                .find(|&(_, c)| {
                    let closes = c == first && !escaped;
                    escaped = c == '\\' && !escaped;
                    closes
                })
                .map_or(rest.len(), |(i, c)| i + c.len_utf8());
            (Token::Text, end)
        } else if first.is_alphanumeric() || first == '_' {
            let digit = first.is_ascii_digit();
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || (digit && c == '.')))
                .unwrap_or(rest.len());
            let word = &rest[..end];
            let kind = if digit {
                Token::Number
            } else if KEYWORDS.contains(&word) {
                Token::Keyword
            } else if is_builtin(word) {
                Token::Builtin
            } else {
                Token::Plain
            };
            (kind, end)
        } else {
            (Token::Plain, first.len_utf8())
        };
        out.push((kind, &rest[..length]));
        rest = &rest[length..];
    }
    out
}

fn color(token: Token, visuals: &egui::Visuals) -> Color32 {
    let rgb = Color32::from_rgb;
    let dark = visuals.dark_mode;
    let pick = |on_dark, on_light| if dark { on_dark } else { on_light };
    match token {
        Token::Plain => visuals.text_color(),
        Token::Comment => visuals.weak_text_color(),
        Token::Text => pick(rgb(152, 214, 134), rgb(46, 122, 40)),
        Token::Number => pick(rgb(130, 190, 255), rgb(28, 96, 180)),
        Token::Keyword => pick(rgb(214, 150, 255), rgb(128, 52, 180)),
        Token::Builtin => pick(rgb(255, 193, 37), rgb(150, 98, 0)),
    }
}

pub(super) fn layout(code: &str, font: FontId, visuals: &egui::Visuals) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (kind, piece) in tokens(code) {
        job.append(
            piece,
            0.0,
            TextFormat::simple(font.clone(), color(kind, visuals)),
        );
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_cover_the_code_and_are_classified() {
        let code = "if x > 1.5 { sound = \"a\\\"b\"; } // añadir\n/* open";
        let tokens = tokens(code);
        assert_eq!(tokens.iter().map(|t| t.1).collect::<String>(), code);
        for expected in [
            (Token::Keyword, "if"),
            (Token::Builtin, "x"),
            (Token::Number, "1.5"),
            (Token::Builtin, "sound"),
            (Token::Text, "\"a\\\"b\""),
            (Token::Comment, "// añadir"),
            (Token::Comment, "/* open"),
        ] {
            assert!(tokens.contains(&expected), "{expected:?}");
        }
    }
}
