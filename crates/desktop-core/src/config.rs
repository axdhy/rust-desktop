//! Versioned JSON settings. Only a missing file yields defaults.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io, path::Path};

#[derive(Serialize, Deserialize)]
struct Document<T> {
    version: u32,
    settings: T,
}

fn invalid(msg: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

pub fn load<T: Default + DeserializeOwned>(path: impl AsRef<Path>, version: u32) -> io::Result<T> {
    load_migrating(path, version, |_, _| {
        Err(invalid("settings migration required"))
    })
}

/// Upgrade one schema version per callback. Persist only after app-level validation.
pub fn load_migrating<T: Default + DeserializeOwned>(
    path: impl AsRef<Path>,
    version: u32,
    mut upgrade: impl FnMut(u32, Value) -> io::Result<Value>,
) -> io::Result<T> {
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        result => result?,
    };
    let doc: Document<Value> = serde_json::from_slice(&bytes).map_err(invalid)?;
    if doc.version > version {
        return Err(invalid("newer settings version"));
    }
    let mut value = doc.settings;
    for v in doc.version..version {
        value = upgrade(v, value)?;
    }
    serde_json::from_value(value).map_err(invalid)
}

pub fn save<T: Serialize>(path: impl AsRef<Path>, version: u32, settings: &T) -> io::Result<()> {
    let path = path.as_ref();
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(tmp.as_file_mut(), &Document { version, settings })
        .map_err(invalid)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_is_explicit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cfg.json");
        assert_eq!(load::<u32>(&path, 1).unwrap(), 0);
        save(&path, 1, &4).unwrap();
        assert!(load::<u32>(&path, 2).is_err());
        let v: u32 =
            load_migrating(&path, 3, |_, x| Ok(Value::from(x.as_u64().unwrap() + 1))).unwrap();
        assert_eq!(v, 6);
        assert_eq!(load::<u32>(&path, 1).unwrap(), 4);
        save(&path, 3, &v).unwrap();
        assert!(load::<u32>(&path, 1).is_err());
        assert_eq!(load::<u32>(&path, 3).unwrap(), 6);
    }
    #[test]
    fn malformed_is_not_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cfg.json");
        fs::write(&path, "{").unwrap();
        assert!(load::<u32>(&path, 1).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "{");
    }
}
