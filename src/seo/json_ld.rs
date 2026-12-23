use std::collections::HashMap;

use sea_orm::ColumnTrait;
use serde_json::{Map, Value, json};

use crate::content_helper::clean_title;
use crate::dcore::DcoreScope;
use crate::elastic::Elastic;
use crate::element::Element;
use crate::error::DcoreError;
use crate::models::{author, global_xeo, host, slug, xeo};
use crate::php::{is_filled, trim};

type Node = Map<String, Value>;

/// The width of the image of a page, and of the one of an author.
const PAGE_IMAGE_WIDTH: u32 = 1200;
const AUTHOR_IMAGE_WIDTH: u32 = 96;

impl DcoreScope {
    /// The structured data of the page of a slug: one graph with the organization and the site of the host, the page, its
    /// questions, its images and its videos. Nothing without active metadata.
    ///
    /// * `hostname` — the host of the request, for a page served on every host
    pub async fn json_ld(&self, slug_id: i64, hostname: &str) -> Result<Vec<Value>, DcoreError> {
        let records = self.entities();
        let slug = records
            .query::<slug::Entity>()
            .filter(slug::Column::Id.eq(slug_id))
            .one()
            .await?;
        let xeo = match &slug {
            Some(slug) => slug.xeo(&records).one().await?,
            None => None,
        };

        Ok(match slug.zip(xeo) {
            Some((slug, xeo)) => vec![json!({
                "@context": "https://schema.org",
                "@graph": self.graph(&slug, &xeo, hostname).await?,
            })],
            None => Vec::new(),
        })
    }

    async fn graph(&self, slug: &slug::Model, xeo: &xeo::Model, hostname: &str) -> Result<Vec<Node>, DcoreError> {
        let records = self.entities();
        let host = match slug.host_id > 1 {
            true => slug.host(&records).one().await?,
            false => None,
        };
        let base_url = format!("https://{}", host.as_ref().map_or(hostname, |host| &host.name));
        let element = slug.element(&records).await?;
        let language_id = match &element {
            Some(Element::Content(content)) => content.language_id.clone(),
            _ => None,
        };
        let organization = self.global_xeo("Organization", slug.host_id).await?;
        let web_site = self.global_xeo("WebSite", slug.host_id).await?;
        let blocs = self.xeo_blocs(xeo).await?;
        let blocs_of = |schema: &str| blocs.get(schema).map(Vec::as_slice).unwrap_or_default();
        let authors = match &element {
            Some(element) => element.authors(&records).all().await?,
            None => Vec::new(),
        };
        let mut graph = Vec::new();

        if let Some((organization, elastic)) = &organization {
            graph.push(self.organization(&base_url, &organization.name, elastic).await?);
        }
        if let Some((web_site, elastic)) = &web_site {
            graph.push(site(
                &base_url,
                &web_site.name,
                elastic,
                host.as_ref(),
                language_id.as_deref(),
            ));
        }

        let language = language_id.or_else(|| web_site.as_ref().and_then(|(_, elastic)| elastic.text("inLanguage")));
        graph.push(
            self.page(&base_url, blocs_of("Hero").first(), xeo, language, &authors)
                .await?,
        );

        if blocs_of("FAQ").is_empty() == false {
            graph.push(questions(blocs_of("FAQ")));
        }
        for image in blocs_of("Image") {
            graph.push(self.image(&base_url, image).await?);
        }
        graph.extend(blocs_of("Video").iter().map(video));

        Ok(graph)
    }

    /// The entry of a kind for a host, else the one of the host that answers for every other name.
    async fn global_xeo(&self, kind: &str, host_id: i64) -> Result<Option<(global_xeo::Model, Elastic)>, DcoreError> {
        let mut entries = self
            .entities()
            .query::<global_xeo::Entity>()
            .filter(global_xeo::Column::Kind.eq(kind))
            .all()
            .await?;
        let position = entries
            .iter()
            .position(|entry| entry.host_id == host_id)
            .or_else(|| entries.iter().position(|entry| entry.host_id == 1));
        let schemas = self.elastic_schemas().await?;

        Ok(position.map(|position| entries.swap_remove(position)).map(|entry| {
            let elastic = schemas.read(&entry);

            (entry, elastic)
        }))
    }

    /// The blocs of the metadata, by the name of their schema, in their order.
    async fn xeo_blocs(&self, xeo: &xeo::Model) -> Result<HashMap<String, Vec<Elastic>>, DcoreError> {
        let schemas = self.elastic_schemas().await?;
        let mut blocs: HashMap<String, Vec<Elastic>> = HashMap::new();

        for bloc in xeo.blocs(&self.entities()).all().await? {
            if let Some(schema) = schemas
                .get(bloc.elastic_schema_id)
                .filter(|schema| schema.record.active)
            {
                blocs
                    .entry(schema.record.name.clone())
                    .or_default()
                    .push(schemas.read(&bloc));
            }
        }

        Ok(blocs)
    }

    async fn organization(&self, base_url: &str, name: &str, data: &Elastic) -> Result<Node, DcoreError> {
        let mut organization = Node::new();
        let address = [
            "streetAddress",
            "postalCode",
            "addressLocality",
            "addressRegion",
            "addressCountry",
        ];

        organization.insert(
            "@type".to_owned(),
            data.get("organizationType").cloned().unwrap_or(json!("Organization")),
        );
        insert_text(&mut organization, "name", Some(name.to_owned()));
        organization.insert("url".to_owned(), json!(base_url));
        insert(
            &mut organization,
            "logo",
            self.image_url(base_url, data.text("logo").as_deref(), None).await?,
        );
        insert_filled(&mut organization, "email", data, "email");
        insert_filled(&mut organization, "telephone", data, "telephone");

        let mut postal_address = Node::from_iter([("@type".to_owned(), json!("PostalAddress"))]);
        for field in address {
            insert_filled(&mut postal_address, field, data, field);
        }
        if postal_address.len() > 1 {
            organization.insert("address".to_owned(), postal_address.into());
        }

        insert_filled(&mut organization, "vatID", data, "vatID");
        insert_filled(&mut organization, "iso6523Code", data, "iso6523Code");
        insert_lines(&mut organization, "sameAs", data.text("sameAs").as_deref());

        if filled(data, "contactType").is_some() {
            let mut contact_point = Node::from_iter([("@type".to_owned(), json!("ContactPoint"))]);

            for field in ["contactType", "telephone", "email"] {
                insert_filled(&mut contact_point, field, data, field);
            }
            organization.insert("contactPoint".to_owned(), contact_point.into());
        }

        insert_filled(&mut organization, "foundingDate", data, "foundingDate");
        if let Some(number_of_employees) = filled(data, "numberOfEmployees") {
            organization.insert(
                "numberOfEmployees".to_owned(),
                json!({"@type": "QuantitativeValue", "value": number_of_employees}),
            );
        }

        Ok(organization)
    }

    async fn page(
        &self,
        base_url: &str,
        hero: Option<&Elastic>,
        xeo: &xeo::Model,
        language: Option<String>,
        authors: &[author::Model],
    ) -> Result<Node, DcoreError> {
        let of_hero = |name: &str| hero.and_then(|hero| hero.text(name));
        let name = of_hero("title")
            .or_else(|| of_hero("name"))
            .or_else(|| xeo.title.clone());
        let headline = of_hero("overline").or_else(|| name.clone());
        let description = of_hero("description").or_else(|| xeo.description.clone());
        let image = of_hero("image").or_else(|| xeo.image.clone());
        let mut page = Node::new();

        page.insert(
            "@type".to_owned(),
            json!(xeo.jsonld_type.as_deref().unwrap_or("WebPage")),
        );
        insert_title(&mut page, "name", name.as_deref());
        insert_title(&mut page, "headline", headline.as_deref());
        insert_title(&mut page, "description", description.as_deref());
        insert(
            &mut page,
            "image",
            self.image_url(base_url, image.as_deref(), Some(PAGE_IMAGE_WIDTH))
                .await?,
        );
        insert_text(&mut page, "inLanguage", language);

        let mut persons = Vec::new();
        for author in authors {
            persons.extend(self.person(base_url, author).await?.map(Value::Object));
        }
        match persons.len() {
            0 => {}
            1 => insert(&mut page, "author", persons.pop()),
            _ => insert(&mut page, "author", Some(persons)),
        }

        if xeo.speakable.unwrap_or_default() {
            page.insert(
                "speakable".to_owned(),
                json!({"@type": "SpeakableSpecification", "cssSelector": ["article", "h1", "h2"]}),
            );
        }
        insert_lines(&mut page, "keywords", xeo.keywords.as_deref());
        page.insert(
            "isAccessibleForFree".to_owned(),
            json!(xeo.accessible_for_free.unwrap_or(true)),
        );

        Ok(page)
    }

    async fn person(&self, base_url: &str, author: &author::Model) -> Result<Option<Node>, DcoreError> {
        let full_name = format!("{} {}", author.firstname, author.lastname);
        let name = trim(&full_name);
        let mut person = Node::new();

        if name.is_empty() == false {
            person.insert("@type".to_owned(), json!("Person"));
            person.insert("name".to_owned(), json!(name));
            insert_text(&mut person, "jobTitle", author.job_title.clone());
            if let Some(works_for) = author.works_for.as_deref().filter(|works_for| is_filled(works_for)) {
                person.insert(
                    "worksFor".to_owned(),
                    json!({"@type": "Organization", "name": works_for}),
                );
            }
            insert_lines(&mut person, "knowsAbout", author.knows_about.as_deref());
            insert_text(&mut person, "url", author.url.clone());
            insert(
                &mut person,
                "image",
                self.image_url(base_url, author.image.as_deref(), Some(AUTHOR_IMAGE_WIDTH))
                    .await?,
            );
            insert_lines(&mut person, "sameAs", author.same_as.as_deref());
        }

        Ok(Some(person).filter(|person| person.is_empty() == false))
    }

    async fn image(&self, base_url: &str, data: &Elastic) -> Result<Node, DcoreError> {
        let mut image = Node::from_iter([("@type".to_owned(), json!("ImageObject"))]);

        insert_title(&mut image, "name", data.text("name").as_deref());
        insert_title(&mut image, "caption", data.text("caption").as_deref());
        insert(
            &mut image,
            "contentUrl",
            self.image_url(base_url, data.text("contentUrl").as_deref(), None)
                .await?,
        );

        Ok(image)
    }

    /// The absolute URL of a stored image, `None` without a file.
    async fn image_url(
        &self,
        base_url: &str,
        path: Option<&str>,
        width: Option<u32>,
    ) -> Result<Option<String>, DcoreError> {
        let url = match path.filter(|path| path.is_empty() == false) {
            Some(path) => self.file_url(path, width).await?,
            None => None,
        };

        Ok(url.map(|url| match url.starts_with('/') {
            true => format!("{base_url}{url}"),
            false => url,
        }))
    }
}

/// The site: its name is the one of its entry, its URL the one of the host.
fn site(base_url: &str, name: &str, data: &Elastic, host: Option<&host::Model>, language_id: Option<&str>) -> Node {
    let mut site = Node::from_iter([("@type".to_owned(), json!("WebSite"))]);

    insert_text(&mut site, "name", Some(name.to_owned()));
    site.insert("url".to_owned(), json!(base_url));
    insert(
        &mut site,
        "alternateName",
        host.and_then(|host| host.site_alternate_name.clone()),
    );
    insert(
        &mut site,
        "description",
        host.and_then(|host| host.site_description.clone()),
    );
    insert_text(
        &mut site,
        "inLanguage",
        data.text("inLanguage").or_else(|| language_id.map(str::to_owned)),
    );

    if let (Some(_), Some(target)) = (filled(data, "hasSearchAction"), filled(data, "searchTarget")) {
        site.insert(
            "potentialAction".to_owned(),
            json!({
                "@type": "SearchAction",
                "target": {"@type": "EntryPoint", "urlTemplate": target},
                "query-input": "required name=search_term_string",
            }),
        );
    }

    site
}

fn questions(blocs: &[Elastic]) -> Node {
    let questions = blocs.iter().filter(|bloc| filled(bloc, "name").is_some()).map(|bloc| {
        let mut question = Node::from_iter([("@type".to_owned(), json!("Question"))]);

        insert_title(&mut question, "name", bloc.text("name").as_deref());
        if let Some(answer) = bloc.text("acceptedAnswer").filter(|answer| is_filled(answer)) {
            question.insert(
                "acceptedAnswer".to_owned(),
                json!({"@type": "Answer", "text": clean_title(&answer)}),
            );
        }

        Value::Object(question)
    });

    Node::from_iter([
        ("@type".to_owned(), json!("FAQPage")),
        ("mainEntity".to_owned(), questions.collect()),
    ])
}

fn video(data: &Elastic) -> Node {
    let mut video = Node::from_iter([("@type".to_owned(), json!("VideoObject"))]);

    insert_title(&mut video, "name", data.text("name").as_deref());
    insert_title(&mut video, "description", data.text("description").as_deref());
    insert_filled(&mut video, "contentUrl", data, "contentUrl");

    video
}

/// The value of a property the PHP does not take for empty.
fn filled<'a>(data: &'a Elastic, name: &str) -> Option<&'a Value> {
    data.get(name).filter(|value| match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => is_filled(text),
        Value::Array(list) => list.is_empty() == false,
        Value::Object(values) => values.is_empty() == false,
    })
}

fn insert(node: &mut Node, key: &str, value: Option<impl Into<Value>>) {
    if let Some(value) = value {
        node.insert(key.to_owned(), value.into());
    }
}

fn insert_text(node: &mut Node, key: &str, text: Option<String>) {
    insert(node, key, text.filter(|text| is_filled(text)));
}

fn insert_title(node: &mut Node, key: &str, html: Option<&str>) {
    insert(node, key, html.filter(|html| is_filled(html)).map(clean_title));
}

fn insert_filled(node: &mut Node, key: &str, data: &Elastic, name: &str) {
    insert(node, key, filled(data, name).cloned());
}

/// The lines of a text that are not empty, as a list.
fn insert_lines(node: &mut Node, key: &str, text: Option<&str>) {
    let lines = text
        .unwrap_or_default()
        .split('\n')
        .map(trim)
        .filter(|line| is_filled(line))
        .collect::<Vec<&str>>();

    insert(node, key, Some(lines).filter(|lines| lines.is_empty() == false));
}
