//! The conversions between the HTML of the editor and markdown, and the cleaning of the titles.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::php::{ASCII_SPACE, SPACE, html_entity_decode, pattern, trim};

pub use crate::php::strip_tags;

type Rules = Vec<(Regex, &'static str)>;

fn rules<const N: usize>(rules: [(&str, &'static str); N]) -> Rules {
    rules
        .into_iter()
        .map(|(source, replacement)| (pattern(source), replacement))
        .collect()
}

fn apply(rules: &Rules, text: String) -> String {
    rules.iter().fold(text, |text, (pattern, replacement)| {
        pattern.replace_all(&text, *replacement).into_owned()
    })
}

static TAG: LazyLock<Regex> = LazyLock::new(|| pattern("<[^>]+>"));

/// The styles of markdown, the control characters and the runs of spaces.
static CLEAN_TITLE: LazyLock<Rules> = LazyLock::new(|| {
    let mut rules = rules([
        (r"==([^\n]+?)==|\+\+([^\n]+?)\+\+", "$1$2"),
        (r"\[([^\]]+)\]\([^)]+\)", "$1"),
        (r"[`*_~#\[\]>]+", ""),
        (r"[\x00-\x1F\x7F]", " "),
    ]);

    rules.push((pattern(&format!("{SPACE}+")), " "));

    rules
});

static HEADING: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"\A({ASCII_SPACE}*#+{ASCII_SPACE}+)([^\n]*)\n?\z")));

static KNOWN_HTML: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)<(?:p|strong|em|u|s|a|ul|ol|li|br|mark|code|del|ins)(?-u:\b)[^>]*>"));

static QUILL_UI: LazyLock<Regex> = LazyLock::new(|| pattern(r#"<span class="ql-ui"[^>]*></span>"#));

static QUILL_LIST: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"(?s)<ol>({ASCII_SPACE}*<li{ASCII_SPACE}+data-list="(bullet|ordered)"[^>]*>.*?)</ol>"#
    ))
});

static QUILL_KIND: LazyLock<Regex> = LazyLock::new(|| pattern(r#" data-list="[^"]*""#));

static HTML_TO_MARKDOWN: LazyLock<Rules> = LazyLock::new(|| {
    let mut rules = rules([
        ("(?s)<p>(.*?)</p>", "${1}\n\n"),
        ("(?s)<strong>(.*?)</strong>", "**${1}**"),
        ("(?s)<em>(.*?)</em>", "*${1}*"),
        ("(?s)<u>(.*?)</u>", "++${1}++"),
        ("(?s)<ins>(.*?)</ins>", "++${1}++"),
        ("(?s)<s>(.*?)</s>", "~~${1}~~"),
        ("(?s)<del>(.*?)</del>", "~~${1}~~"),
        ("(?s)<mark>(.*?)</mark>", "==${1}=="),
        ("(?s)<code>(.*?)</code>", "`${1}`"),
        ("(?s)<li>(.*?)</li>", "- ${1}\n"),
    ]);

    rules.push((pattern(&format!("(?i)<br{ASCII_SPACE}*/?>")), "  \n"));
    rules.push((
        pattern(&format!(r#"(?s)<a{ASCII_SPACE}+href="([^"]*)"[^>]*>(.*?)</a>"#)),
        "[${2}](${1})",
    ));
    rules.push((pattern("</?(?:ul|ol)>"), ""));

    rules
});

static MARKDOWN_CLEANING: LazyLock<Rules> = LazyLock::new(|| rules([(r"\n{3,}", "\n\n"), (r"[ \t]+\n", "\n")]));

/// The markers of several characters go before the ones of a single one.
static MARKDOWN_TO_HTML: LazyLock<Rules> = LazyLock::new(|| {
    rules([
        (r"\+\+([^\n]+?)\+\+", "<u>${1}</u>"),
        (r"~~([^\n]+?)~~", "<s>${1}</s>"),
        (r"==([^\n]+?)==", "<mark>${1}</mark>"),
        (r"\*\*([^\n]+?)\*\*", "<strong>${1}</strong>"),
        (r"`([^\n]+?)`", "<code>${1}</code>"),
        (r"\*([^\n]+?)\*", "<em>${1}</em>"),
        (
            r"\[([^\n]+?)\]\(([^\n]+?)\)",
            r#"<a href="${2}" target="_blank">${1}</a>"#,
        ),
    ])
});

/// A text to use as a title: its tags become a space, so that `one<br>two` stays two words, its entities are read, the
/// styles of markdown go.
pub fn clean_title(html: &str) -> String {
    let text = html_entity_decode(&TAG.replace_all(html, " "));

    trim(&apply(&CLEAN_TITLE, text)).to_owned()
}

/// A line of markdown, its text cleaned when it is a heading.
pub fn clean_heading_line(line: &str) -> String {
    match HEADING.captures(line) {
        Some(heading) => format!("{}{}", &heading[1], clean_title(&heading[2])),
        None => line.to_owned(),
    }
}

/// Whether a text holds one of the tags `html_to_markdown()` converts.
pub fn contains_known_html(text: &str) -> bool {
    KNOWN_HTML.is_match(text)
}

/// The HTML of the editor in markdown; the tags it does not know go, their text stays.
pub fn html_to_markdown(html: &str) -> String {
    let markdown = QUILL_UI.replace_all(html, "");
    // Quill writes every list as `<ol>` and gives its kind to the items
    let markdown = QUILL_LIST.replace_all(&markdown, |list: &Captures| {
        let tag = if &list[2] == "bullet" { "ul" } else { "ol" };

        format!("<{tag}>{}</{tag}>", QUILL_KIND.replace_all(&list[1], ""))
    });
    let markdown = strip_tags(&apply(&HTML_TO_MARKDOWN, markdown.into_owned()), &[]);

    trim(&apply(&MARKDOWN_CLEANING, markdown)).to_owned()
}

/// The markdown `html_to_markdown()` writes, back in HTML.
pub fn markdown_to_html(markdown: &str) -> String {
    let mut blocks: Vec<(bool, Vec<&str>)> = Vec::new();
    let mut is_apart = true;

    for line in trim(markdown).split('\n').map(trim) {
        let is_item = line.starts_with("- ");

        if line.is_empty() {
            is_apart = true;
        } else {
            match blocks.last_mut() {
                Some((is_list, lines)) if is_apart == false && *is_list == is_item => lines.push(line),
                _ => blocks.push((is_item, vec![line])),
            }
            is_apart = false;
        }
    }

    let html = blocks.into_iter().map(|(is_list, lines)| match is_list {
        true => format!(
            "<ul>{}</ul>",
            lines
                .iter()
                .map(|line| format!("<li>{}</li>", &line[2..]))
                .collect::<String>()
        ),
        false => format!("<p>{}</p>", lines.join(" ")),
    });

    apply(&MARKDOWN_TO_HTML, html.collect())
}
