//! What the tests share: the measurements taken on `blackcube/dcore` with PHP (`php-*.json`, the ones of
//! `@blackcube/dcore`, copied as they are, never edited to make a test pass), and the tables of the CMS on the test
//! database (`DB_URL` of `.env`), under a prefix of their own. No mock.

#![allow(dead_code)]

use std::path::Path;

use blackcube_dcore::fileprovider::{CacheFile, CacheFileOptions, FileProvider, FileProviderOptions, FilesystemConfig};
use blackcube_dcore::{Dcore, DcoreConfiguration, DcoreEntity, set_table_prefix};
use blackcube_hazeltree::TreeHelper;
use blackcube_php_compat::php_float;
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::{Mutex, MutexGuard};

pub const TABLE_PREFIX: &str = "rustDcore_";

/// The prefix the tables were measured with.
const MEASURED_PREFIX: &str = "nodeDcore_";

/// The tests of one file share the tables: one at a time.
static DATABASE_LOCK: Mutex<()> = Mutex::const_new(());

/// A measurement of the PHP.
pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support").join(name);
    let json = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));

    serde_json::from_slice(&json).expect("a measurement in JSON")
}

pub async fn connect() -> DatabaseConnection {
    connect_in("+00:00").await
}

/// The test database, `NOW()` read in a time zone.
pub async fn connect_in(timezone: &'static str) -> DatabaseConnection {
    dotenvy::dotenv().ok();
    let url = std::env::var("DB_URL").expect("DB_URL in .env");
    let mut options = ConnectOptions::new(url);

    options
        .max_connections(2)
        .sqlx_logging(false)
        .map_sqlx_mysql_opts(move |options| options.timezone(timezone.to_owned()));

    Database::connect(options).await.expect("the test database")
}

pub async fn execute(database: &DatabaseConnection, sql: &str) {
    database
        .execute_unprepared(sql)
        .await
        .unwrap_or_else(|error| panic!("{error}\n{sql}"));
}

/// The CMS on its tables, dropped and created again with the rows the migrations write, and the lock that keeps the
/// other tests of the file away from them.
pub async fn dcore() -> (Dcore, MutexGuard<'static, ()>) {
    let guard = DATABASE_LOCK.lock().await;

    assert!(set_table_prefix(TABLE_PREFIX));
    let database = connect().await;

    reset_tables(&database).await;

    (Dcore::new(DcoreConfiguration::new(database)), guard)
}

pub async fn reset_tables(database: &DatabaseConnection) {
    let measured: Value = fixture("php-tables.json");
    let mut script = vec!["SET FOREIGN_KEY_CHECKS = 0".to_owned()];

    for table in measured["tables"].as_array().expect("the tables") {
        let name = prefixed(table["name"].as_str().expect("a name"));
        let create = table["create"].as_str().expect("a statement");

        script.push(format!("DROP TABLE IF EXISTS `{name}`"));
        script.push(prefixed(create));
        for row in table["rows"].as_array().expect("the rows") {
            script.push(insertion(&name, create, row));
        }
    }
    script.push("SET FOREIGN_KEY_CHECKS = 1".to_owned());

    execute(database, &script.join(";\n")).await;
}

/// Writes rows into a table of the CMS, given without its prefix, the foreign keys left unchecked.
pub async fn insert_rows(database: &DatabaseConnection, name: &str, rows: &[Value]) {
    let measured: Value = fixture("php-tables.json");
    let measured_name = format!("{MEASURED_PREFIX}{name}");
    let tables = measured["tables"].as_array().expect("the tables");
    let table = tables
        .iter()
        .find(|table| table["name"] == *measured_name)
        .expect("a table of the CMS");
    let create = table["create"].as_str().expect("a statement");
    let mut script = vec!["SET FOREIGN_KEY_CHECKS = 0".to_owned()];

    script.extend(
        rows.iter()
            .map(|row| insertion(&format!("{TABLE_PREFIX}{name}"), create, row)),
    );
    script.push("SET FOREIGN_KEY_CHECKS = 1".to_owned());

    execute(database, &script.join(";\n")).await;
}

/// A row of a tree with the bounds of its path.
pub fn node(path: &str, mut row: Value) -> Value {
    let matrix = TreeHelper::convert(path).expect("a path");

    row["path"] = path.into();
    row["left"] = php_float(TreeHelper::get_left(matrix).expect("a bound")).into();
    row["right"] = php_float(TreeHelper::get_right(matrix).expect("a bound")).into();
    row["level"] = path.split('.').count().into();

    row
}

/// The rows a statement measured on the PHP gives, its tables taken under the prefix of the suite.
pub async fn measured_rows<E: DcoreEntity>(database: &DatabaseConnection, sql: &str) -> Vec<E::Model> {
    E::find()
        .from_raw_sql(Statement::from_string(DbBackend::MySql, sql))
        .all(database)
        .await
        .unwrap_or_else(|error| panic!("{error}\n{sql}"))
}

fn prefixed(sql: &str) -> String {
    sql.replace(MEASURED_PREFIX, TABLE_PREFIX)
}

/// The statement that writes a row. A column of bits takes a number.
fn insertion(name: &str, create: &str, row: &Value) -> String {
    let row = row.as_object().expect("a row");
    let columns: Vec<String> = row.keys().map(|column| format!("`{column}`")).collect();
    let values: Vec<String> = row
        .iter()
        .map(|(column, value)| {
            let is_bit = create.contains(&format!("`{column}` bit(1)"));

            match value {
                Value::Null => "NULL".to_owned(),
                Value::Bool(value) => u8::from(*value).to_string(),
                Value::Number(value) => value.to_string(),
                Value::String(value) if is_bit => value.clone(),
                Value::String(value) => format!("'{}'", value.replace('\\', "\\\\").replace('\'', "''")),
                other => format!("'{}'", other.to_string().replace('\\', "\\\\").replace('\'', "''")),
            }
        })
        .collect();

    format!(
        "INSERT INTO `{name}` ({}) VALUES ({})",
        columns.join(", "),
        values.join(", ")
    )
}

/// Two local filesystems (`@blfs` in `fs`, `@bltmp` in `tmp`) and a cache of files (`cache`, served under `/cache`) in a
/// temporary folder, gone with the value.
pub struct Files {
    pub root: TempDir,
    pub file_provider: FileProvider,
    pub cache_file: CacheFile,
}

pub fn files() -> Files {
    let root = tempfile::tempdir().expect("a temporary folder");
    let folder = |name: &str| {
        let folder = root.path().join(name);

        std::fs::create_dir(&folder).expect("a folder");

        folder.to_str().expect("a path").to_owned()
    };
    let file_provider = FileProvider::new(FileProviderOptions {
        filesystems: vec![
            ("@blfs".to_owned(), FilesystemConfig::Local { path: folder("fs") }),
            ("@bltmp".to_owned(), FilesystemConfig::Local { path: folder("tmp") }),
        ],
        ..FileProviderOptions::default()
    })
    .expect("a file provider");
    let cache_file = CacheFile::new(CacheFileOptions {
        file_provider: file_provider.clone(),
        cache_path: Some(folder("cache")),
        cache_url: Some("/cache".to_owned()),
    });

    Files {
        root,
        file_provider,
        cache_file,
    }
}

impl Files {
    /// The files under a folder of the root — `fs`, `tmp`, `cache` —, each with its path from it, sorted.
    pub fn tree(&self, folder: &str) -> Vec<String> {
        let root = self.root.path().join(folder);
        let mut files = Vec::new();
        let mut folders = vec![root.clone()];

        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).expect("a folder") {
                let path = entry.expect("an entry").path();

                match path.is_dir() {
                    true => folders.push(path),
                    false => {
                        let path = path.strip_prefix(&root).expect("a path under the root");

                        files.push(path.to_str().expect("a path").to_owned());
                    }
                }
            }
        }
        files.sort();

        files
    }
}
