use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

/// Opens another app's database without taking a write lock. If the app holds it in a way
/// that blocks a read-only open, the database and its write-ahead log are copied first.
pub fn read<T>(
    path: &Path,
    query: impl Fn(&Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    match open(path).and_then(|connection| query(&connection)) {
        Ok(value) => Ok(value),
        Err(first) => {
            let copy = Copy::new(path)
                .map_err(|error| format!("Couldn't read {}: {first} ({error})", path.display()))?;
            let connection = open(&copy.database)
                .map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
            query(&connection).map_err(|error| format!("Couldn't read {}: {error}", path.display()))
        }
    }
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI,
    )?;
    connection.busy_timeout(std::time::Duration::from_millis(1500))?;
    Ok(connection)
}

pub fn table_exists(connection: &Connection, name: &str) -> bool {
    connection
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |_| Ok(()),
        )
        .is_ok()
}

/// The database plus its `-wal` and `-shm` files, all of which change as the app writes.
pub fn files(path: &Path) -> Vec<PathBuf> {
    let text = path.as_os_str().to_string_lossy();
    vec![
        path.to_path_buf(),
        PathBuf::from(format!("{text}-wal")),
        PathBuf::from(format!("{text}-shm")),
    ]
}

struct Copy {
    folder: PathBuf,
    database: PathBuf,
}

impl Copy {
    fn new(path: &Path) -> std::io::Result<Self> {
        let folder = std::env::temp_dir().join(format!(
            "ce-desktop-tools-ai-usage-{}-{}",
            std::process::id(),
            super::time::now_ms()
        ));
        std::fs::create_dir_all(&folder)?;
        let name = path.file_name().unwrap_or_default();
        let database = folder.join(name);
        std::fs::copy(path, &database)?;
        for suffix in ["-wal", "-shm"] {
            let source = PathBuf::from(format!("{}{suffix}", path.display()));
            if source.is_file() {
                let _ = std::fs::copy(
                    &source,
                    PathBuf::from(format!("{}{suffix}", database.display())),
                );
            }
        }
        Ok(Self { folder, database })
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
