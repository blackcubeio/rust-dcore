# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

## [1.1.0] - 2027-01-01

- `type::Model::no_language`: the `noLanguage` column of `types`, added by `blackcube/dcore` 2.1.0. The table has to
  carry the column: reading a type fails on a base that has not been migrated.

## [1.0.1] - 2026-12-31

- README: a Getting started section that links the starters.

## [1.0.0] - 2026-12-24

The port of `blackcube/dcore` 2.0.0.

- The 25 tables of the CMS and their relations, on sea-orm and `blackcube-hazeltree`; the free properties of a record,
  by its schema.
- What a visitor sees (`entities()`) and what the administration reads (`models()`): the scopes `active`, `language`,
  `at_date`, `available`, `publishable`, the preview, and the cache of the results by table (`Cache`, `MemoryCache`).
- Links, routes of the elements, hosts, parameters by language, search by relevance.
- Writing: the blocs and the authors in their order, the tags, the translations, the deletion of an element with what
  belongs to it.
- SEO: the metadata of a page, JSON-LD, `robots.txt`, `sitemap.xml`, the markdown of a page, `llms.txt` and
  `llms-full.txt`, byte for byte the ones of the PHP.
- Files, on `blackcube-fileprovider`: the URL of a stored file by its cache of files, and `FileService` — the files of
  the free properties moved under their owner, copied with a duplicated bloc, deleted with it.
- Not ported: the migrations and the upgrades of the database, the add-ons, the import and the export.
- Documentation: `docs/` for developers, `llm-doc/` for LLMs, shipped in the crate; the examples of `docs/` are compiled by
  the tests.
