# dcore — Links and routes

## Slug

`slug::Model`: `host_id` (1: served on every host; another id: that host only), `path`, `target_url` + `http_code` (a redirection), `active`.

| Call | Result |
|---|---|
| `await slug.element(&records)? -> Option<Element>` | its content, else its tag |
| `await slug.link(&records)? -> Link` | a redirection (both `target_url` and `http_code`): the target as it is; otherwise `//{host}/<path without leading slashes>`, `{host}` replaced by the name of the host when `host_id > 1` |
| `await element.link(&records)? -> Option<Link>` | the link of its slug with the attribute `hrefLang`; `None` without a slug |

## `Link` (`src/link.rs`)

`Link::new(href)`, `Link::to_path(path)`; each `with_…` / `without_…` consumes the link and gives it changed.

| `link = Link::to_path("/about")` | Result |
|---|---|
| `link.href()` | `/about`: the href without `//{host}` |
| `link.is_templated()` | `true` |
| `link.with_template("host", "www.example.com").href()` | `//www.example.com/about` |

Also `rels()`, `with_rel()`, `without_rel()`, `attributes()`, `with_attribute(name, value)`, `without_attribute(name)`, `with_href(href)`. An absolute URL is the scheme, `:` and the href once the host is given — not for the target of a redirection, already whole.

## Routes (`src/element.rs`)

`ElementRoute { kind: ElementKind, id: i64 }`, format `dcore-c-<id>` (content), `dcore-t-<id>` (tag). `"dcore-c-12".parse::<ElementRoute>()` → `Err(NotARoute)` for anything else (`dcore-x-1`, `/about`, `dcore-c-12 `); `to_string()` writes it; `element.route()`.

| Method of `Records` | Behaviour |
|---|---|
| `element(route) -> Option<Element>` | with `entities()`, `None` for one a visitor cannot see |
| `url(route: &str) -> Option<String>` | the href of its slug; `None` for a text that is not a route, an element not read, or without a slug |
| `urls(&[&str]) -> HashMap<String, Option<String>>` | a key for each route given; one statement for the contents, one for the tags, one for the slugs. With `entities()`, what was read is kept for the scope |
| `first_url(&[Option<&str>]) -> Option<String>` | the first value that leads somewhere: a route gives its URL, another text is given as it is; `None` and empty texts are skipped, and so is a route without a URL |
| `element_of_handler(handler, language_id: Option<&str>) -> Option<Element>` | the type whose `handler` is this name, then its first active content (then tag), in the language, else in any |

Many routes on a page (a menu): one `urls()`, not a loop of `url()`.

## Hosts and parameters (`src/dcore.rs`)

| Method of `DcoreScope` | Behaviour |
|---|---|
| `host(hostname) -> Option<&host::Model>` | the active host of that name, else the host `1` when it is active; the hosts are read once |
| `parameter(domain, name, language_id) -> Option<String>` | with a language, `NAME.FR`, else `NAME`; the parameters are read once |

## Handlers

`await element.handler(&records)?` is the `handler` of its type. Which code answers for a name belongs to `blackcube-ssr` (`Handlers`) and to the binding.

## `content_helper`

`clean_title(html)`, `clean_heading_line(line)`, `contains_known_html(text)`, `html_to_markdown(html)`, `markdown_to_html(markdown)`, `strip_tags(text, allowed: &[&str])` (`strip_tags()` of PHP, `allowed` given as names).
