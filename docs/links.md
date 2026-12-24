# Links and routes

An element — a content or a tag — has a route, `dcore-c-12` or `dcore-t-3`, and a slug that gives its link. A menu or a
bloc keeps the route: the address of the page can change.

```rust,no_run
use blackcube_dcore::{DcoreError, DcoreScope, ElementRoute};

async fn links(scope: &DcoreScope) -> Result<(), DcoreError> {
    let entities = scope.entities();

    let url = entities.url("dcore-c-12").await?; // Some("/about")
    let urls = entities.urls(&["dcore-c-12", "dcore-t-3"]).await?; // a few statements, whatever the count
    println!("{url:?}, {}", urls.len());

    // The first value that leads somewhere: a route gives its URL, any other text is given as it is
    let href = entities.first_url(&[None, Some("dcore-c-12"), Some("https://example.org")]).await?;
    println!("{href:?}");

    if let Ok(route) = "dcore-c-12".parse::<ElementRoute>()
        && let Some(element) = entities.element(route).await?
        && let Some(link) = element.link(&entities).await?
    {
        println!("{}", link.with_template("host", "www.example.com").href()); // //www.example.com/about
    }

    Ok(())
}
```

A URL is a path (`/about`), or an absolute one (`//www.example.com/about`) for a slug served on one host only, or the
target of a slug that redirects. It is `None` for a text that is not a route, for an element without a slug and, with
`entities()`, for one a visitor cannot see.

`Link` is a href, relations and attributes: `with_href()`, `with_rel()`, `without_rel()`, `with_attribute()`,
`without_attribute()`, `with_template()` each give the link changed.

## Hosts and parameters

```rust,no_run
use blackcube_dcore::{DcoreError, DcoreScope};

async fn settings(scope: &DcoreScope) -> Result<(), DcoreError> {
    let host = scope.host("www.example.com").await?; // the active host of that name, else the host 1
    let name = scope.parameter("PROJECT", "NAME", Some("fr")).await?; // NAME.FR, else NAME

    println!("{:?}, {name:?}", host.map(|host| &host.name));

    Ok(())
}
```

## Handlers

The type of an element names the handler of its page: `element.handler(&records)` gives that name, and
`records.element_of_handler(name, language_id)` the first active element whose type has it — the page of an error.
`blackcube-ssr` does the routing.

## Texts

`content_helper` converts the texts of the editor: `html_to_markdown()`, `markdown_to_html()`, `clean_title()`,
`strip_tags()`.
