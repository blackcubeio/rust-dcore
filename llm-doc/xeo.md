# dcore — SEO

Methods of `DcoreScope` (`src/seo/`). They read as a visitor: what is not published is not written. For the same database each output is the one of PHP, byte for byte (`tests/support/php-seo.json`). The tags of the head and the answers to the requests are in `blackcube-ssr`.

`Site { scheme, hostname }`: how the pages of the request are addressed.

## `await xeo(slug_id)? -> Option<Xeo>` (`src/seo/xeo.rs`)

`Xeo`: `language_id`, `alternates: Vec<Alternate { language_id, link }>`, `canonical: Option<Link>`, `title`, `description`, `image` (a `@blfs/` path), `noindex`, `nofollow`, `keywords` (one per line), `og_type`, `twitter_card`, `json_ld` (always empty here).

| Input | Result |
|---|---|
| no such slug, or one a visitor cannot see | `None` |
| no active Xeo | `language_id` and `alternates` only |
| an active Xeo | the fields above; `canonical` from `canonical_slug_id`; `og_type` (`website` by default) and `twitter_card` (`summary` by default) when enabled |
| the slug of a content that has a language | `language_id`; `alternates`: the page itself, then each translation that has a language and a slug |
| the slug of a tag | neither language nor alternates |

`Xeo::of_element(&element)`: the language alone, for an error page.

## `await json_ld(slug_id, hostname)? -> Vec<Value>` (`src/seo/json_ld.rs`)

Empty unless the slug has an active Xeo. Base URL: `https://<name of the host>` when the slug has `host_id > 1`, `https://<hostname>` otherwise. One `{"@context": "https://schema.org", "@graph": […]}` with, in order:

| Node | Source |
|---|---|
| `Organization` (or `organizationType`) | the global Xeo of kind `Organization` of the host, else of the host 1: name, `url`, `logo`, `email`, `telephone`, `address`, `vatID`, `iso6523Code`, `sameAs`, `contactPoint`, `foundingDate`, `numberOfEmployees` |
| `WebSite` | the global Xeo of kind `WebSite`: name, `url`, `alternateName` and `description` of the host when `host_id > 1`, `inLanguage`, `SearchAction` |
| `jsonld_type` of the Xeo | name, headline, description, image from the first active SEO bloc of the schema `Hero`, else from the Xeo; `inLanguage`, `author`, `speakable`, `keywords`, `isAccessibleForFree` |
| `FAQPage`, `ImageObject`, `VideoObject` | the active SEO blocs of the schemas `FAQ`, `Image`, `Video` |

The images go through `scope.file_url()` (`files.md`).

## Documents

| Method | Behaviour |
|---|---|
| `robots(&host) -> Option<String>` | `rawData` of the active global Xeo of kind `Robots` of the host |
| `sitemap(&host, site) -> Option<String>` | each published content, then tag, whose slug is active and has an active sitemap: `loc`, `lastmod` (`dateUpdate`), `changefreq`, `priority`; then the URLs of the `rawData` XML of the global Xeo of kind `Sitemap` whose `loc` is new; `None` without a URL. A raw XML that is not well formed is ignored |
| `markdown(&host, path, site) -> Option<String>` | the element of the slug of the host whose path is exactly `path` (as stored, without `.md`) |
| `element_markdown(&element, RecordsKind, site) -> String` | below |
| `llms(site, language_id) -> Option<String>`, `llms_full(…)` | below |

### `element_markdown` (`src/seo/markdown.rs`)

The element, then each of its blocs in order, each by the `md_mapping` template of its schema, line by line:

| Template | Gives |
|---|---|
| `{field}` | the value, empty when missing |
| `{?field}` | the value; the line goes when it is empty |
| `{field:rich}` | HTML converted to markdown |
| `{a} OR {b}` | the first value that is not empty; the line goes when both are |
| `{#field}` | as many `#` as the value |

A bloc whose schema has no template is left out. A stored image takes its public URL, one without a URL goes; an internal link becomes absolute. The text ends with one line feed.

### `llms`, `llms_full` (`src/seo/llms.rs`)

- Root: the `llm_menu` of level 1 whose element has the language asked, else the first one. No root, or no parameter `PROJECT` / `NAME` → `None`.
- `# <NAME>`, then `> <SUMMARY>` when set, both read in the language of the root (`NAME.FR`), else in their plain form.
- A node linked to an element that is not published, or without an active slug, is left out with its descendants; a node linked to nothing is kept.
- Level 2 → `## <name of the node, else title of the Xeo of the element, else its name>`; an element with an address → `- [<name>](<scheme>://<hostname>/<path>.md): <description>`, the description left out when it is empty or the same as the name.
- `llms_full` adds under each node the markdown of its element, the headings two levels down.
