//! What a few functions of PHP give, for the texts the PHP and this crate must write the same.

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// The `\s` of a PHP pattern with the `u` modifier.
pub const SPACE: &str =
    r"[\t\n\x0B\x0C\r \u{85}\u{a0}\u{1680}\u{180e}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}]";

/// The `\s` of a PHP pattern without the `u` modifier.
pub const ASCII_SPACE: &str = r"[\t\n\x0B\x0C\r ]";

static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"&(?:#(?:[xX]((?:0[xX])?[0-9a-fA-F]+)|([0-9]+))|([A-Za-z0-9]+));"));

pub fn pattern(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of the crate")
}

/// `trim()`
pub fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// What `empty()` does not take for empty.
pub fn is_filled(text: &str) -> bool {
    text.is_empty() == false && text != "0"
}

/// `html_entity_decode()` with the entities of HTML 5: an entity without its semicolon, an unknown name and a number
/// HTML 5 forbids are left as they are written.
pub fn html_entity_decode(text: &str) -> String {
    let decode = |entity: &Captures| {
        let number = |digits: &str, radix| u32::from_str_radix(digits, radix).ok().filter(|code| is_allowed(*code));
        let decoded = match (entity.get(1), entity.get(2), entity.get(3)) {
            (Some(digits), _, _) => number(digits.as_str().trim_start_matches("0x").trim_start_matches("0X"), 16),
            (_, Some(digits), _) => number(digits.as_str(), 10),
            _ => None,
        };

        decoded
            .and_then(char::from_u32)
            .map(String::from)
            .or_else(|| named_entity(&entity[0]).map(str::to_owned))
            .unwrap_or_else(|| entity[0].to_owned())
    };

    ENTITY.replace_all(text, decode).into_owned()
}

fn named_entity(entity: &str) -> Option<&'static str> {
    entities::ENTITIES
        .iter()
        .find(|known| known.entity == entity)
        .map(|known| known.characters)
}

fn is_allowed(code: u32) -> bool {
    matches!(code, 0x20..=0x7e | 0x09 | 0x0a | 0x0c | 0xa0..=0xd7ff)
        || ((0xe000..=0x10ffff).contains(&code)
            && (code & 0xffff) < 0xfffe
            && (0xfdd0..=0xfdef).contains(&code) == false)
}

/// Where `strip_tags()` is in the text.
#[derive(Clone, Copy, PartialEq)]
enum Strip {
    Text,
    Tag,
    Php,
    Declaration,
    Comment,
}

/// `strip_tags()`, read character by character as PHP does: a `<` followed by a space is text, a `>` between quotes does
/// not close a tag, a tag left open takes the rest of the text.
pub fn strip_tags(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let at = |position: usize| characters.get(position).copied();
    let before = |position: usize, word: &str| {
        let length = word.len();

        position >= length
            && characters[position - length..position]
                .iter()
                .map(char::to_ascii_lowercase)
                .eq(word.chars())
    };
    let mut stripped = String::with_capacity(text.len());
    let mut state = Strip::Text;
    let mut depth = 0_usize;
    let mut brackets = 0_i64;
    let mut quote = None;
    let mut last = '\0';
    let mut is_xml = false;

    for (position, character) in characters.iter().copied().enumerate() {
        let previous = position.checked_sub(1).and_then(at);
        let is_before_space = at(position + 1).is_some_and(|next| matches!(next, ' ' | '\t'..='\r'));
        let is_quote = matches!(character, '"' | '\'');
        let is_closing = character == '>' && depth == 0 && quote.is_none();

        if character == '>' && depth > 0 && state != Strip::Comment {
            depth -= 1;
        } else {
            match state {
                Strip::Text => match character {
                    '<' if quote.is_none() && is_before_space => stripped.push(character),
                    '<' if quote.is_none() => state = Strip::Tag,
                    '<' | '\0' => {}
                    '>' if quote.is_some() => {}
                    _ => stripped.push(character),
                },
                Strip::Tag => match character {
                    '<' if quote.is_none() && is_before_space == false => depth += 1,
                    '>' if is_closing && (is_xml == false || previous != Some('-')) => {
                        is_xml = false;
                        state = Strip::Text;
                    }
                    '!' if previous == Some('<') => {
                        state = Strip::Declaration;
                        last = character;
                    }
                    '?' if previous == Some('<') => {
                        brackets = 0;
                        state = Strip::Php;
                    }
                    _ if is_quote => quote = toggled(quote, character),
                    _ => {}
                },
                Strip::Php => match character {
                    '(' | ')' if matches!(last, '"' | '\'') == false => {
                        last = character;
                        brackets += if character == '(' { 1 } else { -1 };
                    }
                    '>' if is_closing && brackets == 0 && last != '"' && previous == Some('?') => state = Strip::Text,
                    'l' | 'L' if position > 4 && before(position, "<?xm") => {
                        state = Strip::Tag;
                        is_xml = true;
                    }
                    _ if is_quote && previous != Some('\\') => {
                        if last == character {
                            last = '\0';
                        } else if last != '\\' {
                            last = character;
                        }
                        quote = toggled(quote, character);
                    }
                    _ => {}
                },
                Strip::Declaration => match character {
                    '>' if is_closing => state = Strip::Text,
                    '-' if position >= 2 && before(position, "!-") => state = Strip::Comment,
                    'e' | 'E' if position > 6 && before(position, "doctyp") => state = Strip::Tag,
                    _ if is_quote && previous != Some('\\') => quote = toggled(quote, character),
                    _ => {}
                },
                Strip::Comment => {
                    if character == '>' && quote.is_none() && before(position, "--") {
                        state = Strip::Text;
                    }
                }
            }
        }
    }

    stripped
}

fn toggled(quote: Option<char>, character: char) -> Option<char> {
    match quote {
        None => Some(character),
        Some(open) if open == character => None,
        open => open,
    }
}
