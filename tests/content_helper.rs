//! The conversions of the texts, against the 6682 values the PHP gave (`php-content-helper.json`).

use blackcube_dcore::content_helper;
use serde_json::{Value, json};

fn compare(name: &str, convert: impl Fn(&str) -> Value) {
    let measured = include_str!("support/php-content-helper.json");
    let measured: Value = serde_json::from_str(measured).expect("the measurement parses");
    let cases = measured[name].as_array().expect("the cases");
    let different = cases
        .iter()
        .filter(|case| convert(case[0].as_str().expect("a text")) != case[1])
        .map(|case| {
            format!(
                "{} gives {}, {} expected",
                case[0],
                convert(case[0].as_str().expect("a text")),
                case[1]
            )
        })
        .collect::<Vec<String>>();

    assert!(
        different.is_empty(),
        "{name}: {} of {}\n{}",
        different.len(),
        cases.len(),
        different[..different.len().min(12)].join("\n")
    );
}

#[test]
fn a_title_is_cleaned_as_the_php_does() {
    compare("cleanTitle", |text| json!(content_helper::clean_title(text)));
}

#[test]
fn a_heading_is_cleaned_as_the_php_does() {
    compare("cleanHeadingLine", |text| {
        json!(content_helper::clean_heading_line(text))
    });
}

#[test]
fn known_html_is_found_as_the_php_does() {
    compare("containsKnownHtml", |text| {
        json!(content_helper::contains_known_html(text))
    });
}

#[test]
fn html_becomes_the_markdown_of_the_php() {
    compare("htmlToMarkdown", |text| json!(content_helper::html_to_markdown(text)));
}

#[test]
fn markdown_becomes_the_html_of_the_php() {
    compare("markdownToHtml", |text| json!(content_helper::markdown_to_html(text)));
}

/// `php-strip-tags.json` is the measurement of `@blackcube/php-compat`: `strip_tags()` on a corpus, for each of a list of
/// allowed tags.
#[test]
fn the_allowed_tags_are_kept_as_the_php_does() {
    let measured = include_str!("support/php-strip-tags.json");
    let measured: Value = serde_json::from_str(measured).expect("the measurement parses");
    let mut compared = 0;

    for (index, allowed) in measured["allowed"].as_array().expect("the tags").iter().enumerate() {
        let allowed = match allowed {
            Value::Null => Some(Vec::new()),
            Value::Array(names) => Some(names.iter().map(|name| name.as_str().expect("a name")).collect()),
            // A text of tags: the function takes names
            _ => None,
        };

        for case in measured["stripped"].as_array().expect("the cases") {
            if let Some(allowed) = &allowed {
                let given = content_helper::strip_tags(case[0].as_str().expect("a text"), allowed);

                assert_eq!(json!(given), case[1][index], "{}, {allowed:?}", case[0]);
                compared += 1;
            }
        }
    }
    println!("{compared} compared");
}
