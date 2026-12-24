# SEO

```rust,no_run
use blackcube_dcore::{DcoreError, DcoreScope, Site};

async fn seo(scope: &DcoreScope, slug_id: i64) -> Result<(), DcoreError> {
    let site = Site { scheme: "https", hostname: "www.example.com" };

    let xeo = scope.xeo(slug_id).await?;
    let json_ld = scope.json_ld(slug_id, site.hostname).await?;
    println!("{:?}, {} graph", xeo.and_then(|xeo| xeo.title), json_ld.len());

    if let Some(host) = scope.host(site.hostname).await? {
        let robots = scope.robots(host).await?;
        let sitemap = scope.sitemap(host, site).await?;
        let page = scope.markdown(host, "about", site).await?;
        println!("{robots:?} {sitemap:?} {page:?}");
    }

    let llms = scope.llms(site, Some("en")).await?;
    let llms_full = scope.llms_full(site, Some("en")).await?;
    println!("{llms:?} {llms_full:?}");

    Ok(())
}
```

| | |
|---|---|
| `xeo(slug_id)` | `None` for a slug a visitor cannot see; title, description, image, `noindex`, `nofollow`, keywords, canonical link, Open Graph and Twitter types when the Xeo of the slug is active; `alternates`: the page and its translations that have a language and a slug |
| `json_ld(slug_id, hostname)` | nothing without an active Xeo; one graph: organization, web site, the type of the page, FAQ, images, videos. The global entry of the host, else the one of the host 1 |
| `robots(host)` | the text of the active `Robots` entry of the host |
| `sitemap(host, site)` | the published contents and tags whose slug and sitemap are active, then the URLs of the `Sitemap` entry of the host; `None` without a URL |
| `markdown(host, path, site)` | the markdown of the element behind a path — the path of its slug, as it is stored —, `None` without one |
| `element_markdown(element, kind, site)` | the markdown of an element: the `mdMapping` template of each schema, line by line; stored images by their public URL, internal links absolute |
| `llms(site, language_id)`, `llms_full(…)` | `llms.txt` and `llms-full.txt`, from the tree of `llm_menu` |

For the same database, these texts and the JSON-LD are the ones of the PHP, byte for byte.

`blackcube-ssr` answers these documents and writes the tags of the head from `xeo()` and `json_ld()`.

## llms.txt

The tree of `llm_menu` is written under the parameters `PROJECT` / `NAME` and `PROJECT` / `SUMMARY`, read in the
language of the root that is served (`NAME.FR`, `SUMMARY.FR`), else in their plain form. A node of level 2 is a section
heading; a node linked to a content or a tag is a link to its markdown version. The root served is the first one whose
element is in the language asked, else the first one.

A node linked to a content or a tag that is not published, or whose slug is not active, is left out with the nodes under
it. A node of level 2 linked to nothing stays: it is the heading of the nodes under it.
