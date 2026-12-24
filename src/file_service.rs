//! The files of the records: moved from the temporary filesystem under their owner when it is saved, copied with a
//! duplicated bloc, deleted with what kept them (`Blackcube\Dcore\Services\FileService`).

use std::str::FromStr;
use std::sync::LazyLock;

use blackcube_fileprovider::{FileConfig, FileProvider, Filesystem};
use regex::Regex;
use sea_orm::{ActiveModelTrait, EntityName, EntityTrait, IdenStatic, Iterable, ModelTrait, PrimaryKeyToColumn, Value};

use crate::dcore::DcoreScope;
use crate::elastic::{Elastic, ElasticModel, ElasticRecord};
use crate::entity::bare_table_name;
use crate::error::DcoreError;
use crate::models::bloc;

/// What separates the files of a value: a comma, the spaces around it left out (`/\s*,\s*/` of the PHP).
static FILE_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\t\n\x0B\x0C\r ]*,[\t\n\x0B\x0C\r ]*").expect("a pattern"));

/// The values of the file properties of a record, by property, in the order of its schema.
pub type FileValues = Vec<(String, Option<String>)>;

/// File operations and the file properties of the blocs and of the elements. Every access to a file goes through the
/// [`FileProvider`]; a file is moved from `@bltmp/` to `@blfs/`.
#[derive(Clone)]
pub struct FileService {
    file_provider: FileProvider,
}

impl FileService {
    pub fn new(file_provider: FileProvider) -> Self {
        Self { file_provider }
    }

    /// The path of the files of a record, without an alias: the name of its table, then its primary key.
    ///
    /// * a single key — `contents/42`
    /// * a composite key — `globalxeos/hosts/1/kinds/Organization`
    pub fn build_entity_path<M: ModelTrait>(entity: &M) -> String {
        let directory = bare_table_name(M::Entity::default().table_name()).to_ascii_lowercase();
        let columns: Vec<<M::Entity as EntityTrait>::Column> = <M::Entity as EntityTrait>::PrimaryKey::iter()
            .map(|key| key.into_column())
            .collect();

        match columns.as_slice() {
            [column] => format!("{directory}/{}", key_text(entity.get(*column))),
            columns => {
                let mut segments = vec![directory];

                for column in columns {
                    let name = column.as_str();
                    let name = name.strip_suffix("Id").unwrap_or(name);

                    segments.push(format!("{}s", name.to_ascii_lowercase()));
                    segments.push(key_text(entity.get(*column)));
                }

                segments.join("/")
            }
        }
    }

    pub fn can_handle(&self, path: &str) -> bool {
        self.file_provider.can_handle(path)
    }

    pub async fn delete(&self, path: &str) -> Result<(), DcoreError> {
        Ok(self.file_provider.delete(path).await?)
    }

    /// Deletes every file of a bloc from `@blfs/`.
    pub async fn delete_bloc_files<P: ModelTrait>(&self, bloc: &bloc::Model, parent: &P) -> Result<(), DcoreError> {
        let directory = format!(
            "{}/{}/{}",
            self.file_provider.get_default_alias(),
            Self::build_entity_path(parent),
            Self::build_entity_path(bloc),
        );

        self.delete_directory(&directory).await
    }

    /// Deletes a directory; nothing when it is not there.
    pub async fn delete_directory(&self, path: &str) -> Result<(), DcoreError> {
        if self.file_provider.directory_exists(path).await? {
            self.file_provider.delete_directory(path).await?;
        }

        Ok(())
    }

    /// Deletes the files that were kept and are not anymore: the stored ones (`@blfs/`) of `initial` that `kept` does
    /// not have.
    pub async fn delete_removed_files(&self, initial: &FileValues, kept: &FileValues) -> Result<(), DcoreError> {
        let kept = flatten_file_values(kept);

        for file in flatten_file_values(initial) {
            if kept.contains(&file) == false && self.is_stored(&file).await? {
                self.file_provider.delete(&file).await?;
            }
        }

        Ok(())
    }

    /// Copies the stored files of a bloc to `@blfs/{base_path}/{filename}` and makes its properties point to the
    /// copies. The bloc is saved when a file was copied.
    pub async fn duplicate_bloc_files(
        &self,
        scope: &DcoreScope,
        bloc: &mut bloc::Model,
        base_path: &str,
    ) -> Result<(), DcoreError> {
        let (mut elastic, file_fields) = self.file_properties(scope, bloc).await?;
        let mut is_modified = false;

        for name in &file_fields {
            if let Some(current) = file_value(&elastic, name).filter(|value| value.is_empty() == false) {
                let mut copies = Vec::new();

                for file in split_files(&current) {
                    match self.is_stored(file).await? {
                        true => {
                            let target = self.target_path(base_path, file);

                            self.file_provider
                                .copy_file(file, &target, FileConfig::default())
                                .await?;
                            copies.push(target);
                            is_modified = true;
                        }
                        false => copies.push(file.to_owned()),
                    }
                }
                elastic.set(name, copies.join(", "));
            }
        }
        if file_fields.is_empty() == false {
            bloc.set_extras(elastic.to_json());
        }
        if is_modified {
            bloc.save_extras(scope).await?;
        }

        Ok(())
    }

    /// The values of the file properties of a bloc, to compare before and after it is saved.
    pub async fn extract_file_values(&self, scope: &DcoreScope, bloc: &bloc::Model) -> Result<FileValues, DcoreError> {
        let (elastic, file_fields) = self.file_properties(scope, bloc).await?;

        Ok(file_fields
            .into_iter()
            .map(|name| {
                let value = file_value(&elastic, &name);

                (name, value)
            })
            .collect())
    }

    pub async fn file_exists(&self, path: &str) -> Result<bool, DcoreError> {
        Ok(self.file_provider.file_exists(path).await?)
    }

    /// The names of the file properties of a schema, by id: the ones whose format is `file` or `files`. The schemas are
    /// read once for a scope.
    pub async fn file_fields(&self, scope: &DcoreScope, schema_id: i64) -> Result<Vec<String>, DcoreError> {
        let schemas = scope.elastic_schemas().await?;

        Ok(schemas
            .get(schema_id)
            .map(|schema| schema.file_fields())
            .unwrap_or_default())
    }

    pub fn get_default_alias(&self) -> &str {
        self.file_provider.get_default_alias()
    }

    pub fn get_temp_alias(&self) -> &str {
        self.file_provider.get_temp_alias()
    }

    pub fn is_temp_path(&self, path: &str) -> bool {
        self.file_provider.is_temp_path(path)
    }

    pub async fn mime_type(&self, path: &str) -> Result<String, DcoreError> {
        Ok(self.file_provider.mime_type(path).await?)
    }

    /// Moves the files of a bloc: `@bltmp/` to `@blfs/{parent path}/blocs/{bloc id}/`. The bloc is saved when a file
    /// was moved.
    pub async fn process_bloc_files<P: ModelTrait>(
        &self,
        scope: &DcoreScope,
        bloc: &mut bloc::Model,
        parent: &P,
    ) -> Result<(), DcoreError> {
        let base_path = format!("{}/{}", Self::build_entity_path(parent), Self::build_entity_path(bloc));

        self.process_elastic_files(scope, bloc, &base_path).await
    }

    /// Moves the files of the free properties of a record: `@bltmp/` to `@blfs/{entity path}/`. Any record with free
    /// properties: a content, a tag, a GlobalXeo. It is saved when a file was moved.
    pub async fn process_entity_files<M: ElasticModel>(
        &self,
        scope: &DcoreScope,
        entity: &mut M,
    ) -> Result<(), DcoreError> {
        let base_path = Self::build_entity_path(entity);

        self.process_elastic_files(scope, entity, &base_path).await
    }

    /// Moves the files of the columns of a record without free properties: `@bltmp/` to `@blfs/{base_path}/`. The
    /// record is not saved: the caller does it.
    ///
    /// * `attributes` — the names of the columns to process (`["image"]`); a name the table does not have, and a
    ///   column that keeps no text, are left
    /// * `base_path` — without its alias (`tags/3/xeo/5`)
    pub async fn process_regular_files<A: ActiveModelTrait>(
        &self,
        model: &mut A,
        attributes: &[&str],
        base_path: &str,
    ) -> Result<(), DcoreError> {
        for attribute in attributes {
            let column = <A::Entity as EntityTrait>::Column::from_str(attribute).ok();
            let current = column.and_then(|column| match model.get(column).into_value() {
                Some(Value::String(Some(current))) => Some((column, current.to_string())),
                _ => None,
            });

            if let Some((column, current)) = current.filter(|(_, current)| current.is_empty() == false) {
                let processed = self.process_file_values(&current, base_path).await?;

                if processed != current {
                    model.set(column, processed.into());
                }
            }
        }

        Ok(())
    }

    pub async fn read(&self, path: &str) -> Result<Vec<u8>, DcoreError> {
        Ok(self.file_provider.read(path).await?)
    }

    pub async fn write(&self, path: &str, contents: &[u8]) -> Result<(), DcoreError> {
        Ok(self.file_provider.write(path, contents, FileConfig::default()).await?)
    }

    /// The free properties of a record and the names of the ones that keep files.
    async fn file_properties(
        &self,
        scope: &DcoreScope,
        record: &impl ElasticRecord,
    ) -> Result<(Elastic, Vec<String>), DcoreError> {
        let schemas = scope.elastic_schemas().await?;
        let file_fields = record
            .schema_id()
            .and_then(|schema_id| schemas.get(schema_id))
            .map(|schema| schema.file_fields())
            .unwrap_or_default();

        Ok((schemas.read(record), file_fields))
    }

    /// Whether a file is one of the stored ones: handled, not a temporary one, and there.
    async fn is_stored(&self, file: &str) -> Result<bool, DcoreError> {
        let is_stored = self.file_provider.can_handle(file)
            && self.file_provider.is_temp_path(file) == false
            && self.file_provider.file_exists(file).await?;

        Ok(is_stored)
    }

    /// Moves the temporary files of the file properties of a record under `base_path`, and saves the record when one
    /// was moved.
    async fn process_elastic_files<M: ElasticModel>(
        &self,
        scope: &DcoreScope,
        record: &mut M,
        base_path: &str,
    ) -> Result<(), DcoreError> {
        let (mut elastic, file_fields) = self.file_properties(scope, record).await?;
        let mut is_modified = false;

        for name in &file_fields {
            if let Some(current) = file_value(&elastic, name).filter(|value| value.is_empty() == false) {
                let processed = self.process_file_values(&current, base_path).await?;

                if processed != current {
                    elastic.set(name, processed);
                    is_modified = true;
                }
            }
        }
        if is_modified {
            record.set_extras(elastic.to_json());
            record.save_extras(scope).await?;
        }

        Ok(())
    }

    /// Moves the temporary files of a value to `@blfs/{base_path}/`: one file, or several separated by commas. A
    /// temporary file that is not there is kept as it is written.
    async fn process_file_values(&self, value: &str, base_path: &str) -> Result<String, DcoreError> {
        let mut processed = Vec::new();

        for file in split_files(value) {
            let is_moved = self.file_provider.is_temp_path(file) && self.file_provider.file_exists(file).await?;

            match is_moved {
                true => {
                    let target = self.target_path(base_path, file);

                    self.file_provider
                        .move_file(file, &target, FileConfig::default())
                        .await?;
                    processed.push(target);
                }
                false => processed.push(file.to_owned()),
            }
        }

        Ok(processed.join(", "))
    }

    /// Where a file goes under `base_path`, on the default filesystem.
    fn target_path(&self, base_path: &str, file: &str) -> String {
        format!(
            "{}/{base_path}/{}",
            self.file_provider.get_default_alias(),
            basename(file)
        )
    }
}

/// `basename()` of the PHP: what follows the last slash, the trailing ones left out.
fn basename(path: &str) -> &str {
    let path = path.trim_end_matches('/');

    path.rsplit('/').next().unwrap_or(path)
}

/// The value of a file property: a text, `None` for any other value.
fn file_value(elastic: &Elastic, name: &str) -> Option<String> {
    elastic.get(name).and_then(|value| value.as_str()).map(str::to_owned)
}

/// The files of the values, in one list.
fn flatten_file_values(values: &FileValues) -> Vec<String> {
    values
        .iter()
        .filter_map(|(_, value)| value.as_deref())
        .flat_map(split_files)
        .map(str::to_owned)
        .collect()
}

/// The value of a column of a primary key as PHP writes it in a path: a number or a text.
fn key_text(value: Value) -> String {
    match value {
        Value::TinyInt(Some(key)) => key.to_string(),
        Value::SmallInt(Some(key)) => key.to_string(),
        Value::Int(Some(key)) => key.to_string(),
        Value::BigInt(Some(key)) => key.to_string(),
        Value::TinyUnsigned(Some(key)) => key.to_string(),
        Value::SmallUnsigned(Some(key)) => key.to_string(),
        Value::Unsigned(Some(key)) => key.to_string(),
        Value::BigUnsigned(Some(key)) => key.to_string(),
        Value::String(Some(key)) => key.to_string(),
        _ => String::new(),
    }
}

/// The files of a value, the empty ones left out.
fn split_files(value: &str) -> impl Iterator<Item = &str> {
    FILE_SEPARATOR.split(value).filter(|file| file.is_empty() == false)
}
