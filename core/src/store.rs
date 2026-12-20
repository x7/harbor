use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};

use crate::model::Library;

const KEEP_RECENT: usize = 30;
const KEEP_DAYS: usize = 60;
const STAMP: &str = "%Y%m%d-%H%M%S%3f";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recovery {
    Restored { from: DateTime<Local>, servers: usize, damaged: Option<PathBuf> },
    Damaged { kept: PathBuf },
}

#[derive(Debug, Clone)]
pub struct Backup {
    pub path: PathBuf,
    pub taken: DateTime<Local>,
    pub servers: usize,
}

pub struct Store {
    home: PathBuf,
    path: PathBuf,
    on_disk: Option<Vec<u8>>,
}

pub fn write_atomic(path: &Path, body: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp).with_context(|| format!("Could not write to {}", tmp.display()))?;
    file.write_all(body)?;
    file.sync_all()?;
    drop(file);
    if fs::read(&tmp)? != body {
        bail!("The disk did not keep what was written to {}", tmp.display());
    }

    fs::rename(&tmp, path).with_context(|| format!("Could not replace {}", path.display()))?;
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        File::open(dir)?.sync_all()?;
    }

    Ok(())
}

fn parse(raw: &[u8]) -> Result<Library> {
    let lib: Library = serde_json::from_slice(raw)?;
    if lib.version > 1 {
        bail!("This list was saved by a newer version of Harbor");
    }

    Ok(lib)
}

impl Store {
    pub fn open(home: &Path) -> Result<(Self, Library, Option<Recovery>)> {
        fs::create_dir_all(home.join("backups")).with_context(|| format!("Could not create {}", home.display()))?;
        let mut store = Self { home: home.to_path_buf(), path: home.join("servers.json"), on_disk: None };
        let raw = match fs::read(&store.path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return store.recover(None),
            Err(e) => return Err(e).with_context(|| format!("Could not read {}", store.path.display())),
        };
        let Ok(lib) = parse(&raw) else {
            let kept = store.set_aside()?;

            return store.recover(Some(kept));
        };
        store.on_disk = Some(raw);

        Ok((store, lib, None))
    }

    fn set_aside(&self) -> Result<PathBuf> {
        let kept = self.home.join(format!("servers.damaged-{}.json", Local::now().format(STAMP)));
        fs::copy(&self.path, &kept)?;

        Ok(kept)
    }

    fn recover(mut self, damaged: Option<PathBuf>) -> Result<(Self, Library, Option<Recovery>)> {
        let Some(backup) = self.backups().into_iter().next() else {
            let note = damaged.map(|kept| Recovery::Damaged { kept });

            return Ok((self, Library::default(), note));
        };
        let lib = self.read_backup(&backup)?;
        self.put(&lib)?;
        let note = Recovery::Restored { from: backup.taken, servers: backup.servers, damaged };

        Ok((self, lib, Some(note)))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    fn put(&mut self, lib: &Library) -> Result<()> {
        let body = serde_json::to_vec_pretty(lib)?;
        if parse(&body)? != *lib {
            bail!("The server list did not survive a round trip, so it was not saved");
        }

        write_atomic(&self.path, &body)?;
        self.on_disk = Some(body);

        Ok(())
    }

    pub fn save(&mut self, lib: &Library) -> Result<()> {
        let current = fs::read(&self.path).ok();
        if current.is_some() && current != self.on_disk {
            self.set_aside_foreign(current.as_deref().unwrap_or_default())?;
        }

        self.put(lib)?;
        self.keep(lib)?;
        self.prune();

        Ok(())
    }

    fn set_aside_foreign(&self, raw: &[u8]) -> Result<()> {
        match parse(raw) {
            Ok(lib) => self.keep(&lib),
            Err(_) => self.set_aside().map(|_| ()),
        }
    }

    fn keep(&self, lib: &Library) -> Result<()> {
        let newest = self.files().into_iter().find_map(|(path, _)| parse(&fs::read(path).ok()?).ok());
        if newest.is_some_and(|old| old.same_content(lib)) {
            return Ok(());
        }

        write_atomic(&self.free_name(), &serde_json::to_vec_pretty(lib)?)
    }

    fn free_name(&self) -> PathBuf {
        let mut at = Utc::now();
        loop {
            let path = self.home.join("backups").join(format!("servers-{}Z.json", at.format(STAMP)));
            if !path.exists() {
                return path;
            }

            at += chrono::Duration::milliseconds(1);
        }
    }

    fn files(&self) -> Vec<(PathBuf, DateTime<Local>)> {
        let entries = fs::read_dir(self.home.join("backups")).into_iter().flatten().flatten();
        let mut out: Vec<_> = entries.filter_map(|e| Some((e.path(), taken_at(&e.path())?))).collect();
        out.sort_by_key(|(_, at)| std::cmp::Reverse(*at));

        out
    }

    pub fn backups(&self) -> Vec<Backup> {
        let load = |(path, taken): (PathBuf, DateTime<Local>)| {
            let servers = parse(&fs::read(&path).ok()?).ok()?.servers().len();

            Some(Backup { path, taken, servers })
        };

        self.files().into_iter().filter_map(load).collect()
    }

    pub fn read_backup(&self, backup: &Backup) -> Result<Library> {
        parse(&fs::read(&backup.path)?)
    }

    fn prune(&self) {
        let mut days = Vec::new();
        for (idx, (path, at)) in self.files().into_iter().enumerate() {
            let day = at.date_naive();
            let first_of_day = days.last() != Some(&day);
            if first_of_day {
                days.push(day);
            }

            let wanted = idx < KEEP_RECENT || (first_of_day && days.len() <= KEEP_DAYS);
            if !wanted {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn taken_at(path: &Path) -> Option<DateTime<Local>> {
    let stamp = path.file_name()?.to_str()?.strip_prefix("servers-")?.strip_suffix(".json")?;
    if let Some(utc) = stamp.strip_suffix('Z') {
        let naive = NaiveDateTime::parse_from_str(utc, STAMP).ok()?;

        return Some(Utc.from_utc_datetime(&naive).with_timezone(&Local));
    }

    let naive = NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;

    Local.from_local_datetime(&naive).earliest()
}

pub fn lock(home: &Path) -> Result<Option<File>> {
    fs::create_dir_all(home)?;
    #[cfg(unix)]
    fs::set_permissions(home, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let file = File::options().create(true).truncate(false).write(true).open(home.join("lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Node;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("harbor-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        dir
    }

    fn filled(home: &Path, servers: usize) -> Library {
        let (mut store, mut lib, _) = Store::open(home).unwrap();
        for idx in 0..servers {
            lib.add(None, Node::server(&format!("s{idx}"), "host", 3389));
            store.save(&lib).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }

        lib
    }

    #[test]
    fn survives_a_damaged_file() {
        for (idx, junk) in [&b""[..], b"{\"version\":1,", &[0; 4096]].into_iter().enumerate() {
            let home = scratch(&format!("damaged{idx}"));
            filled(&home, 4);
            fs::write(home.join("servers.json"), junk).unwrap();
            let (_, lib, note) = Store::open(&home).unwrap();
            assert_eq!(lib.servers().len(), 4);
            let Some(Recovery::Restored { damaged: Some(kept), .. }) = note else {
                panic!("no recovery note");
            };
            assert_eq!(fs::read(kept).unwrap(), junk);
            fs::remove_dir_all(home).unwrap();
        }
    }

    #[test]
    fn survives_a_deleted_file() {
        let home = scratch("deleted");
        filled(&home, 3);
        fs::remove_file(home.join("servers.json")).unwrap();
        let (_, lib, note) = Store::open(&home).unwrap();
        assert_eq!(lib.servers().len(), 3);
        assert!(matches!(note, Some(Recovery::Restored { damaged: None, .. })));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn leftover_temp_file_is_harmless() {
        let home = scratch("leftover");
        let lib = filled(&home, 2);
        fs::write(home.join("servers.tmp"), b"half a fi").unwrap();
        let (mut store, loaded, note) = Store::open(&home).unwrap();
        assert_eq!(loaded, lib);
        assert!(note.is_none());
        store.save(&lib).unwrap();
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn keeps_changes_made_by_others() {
        let home = scratch("foreign");
        let mut lib = filled(&home, 1);
        let (mut store, ..) = Store::open(&home).unwrap();
        let mut other = lib.clone();
        other.add(None, Node::server("theirs", "x", 3389));
        fs::write(home.join("servers.json"), serde_json::to_vec(&other).unwrap()).unwrap();
        lib.add(None, Node::server("mine", "y", 3389));
        store.save(&lib).unwrap();
        let kept = store.backups().iter().filter_map(|b| store.read_backup(b).ok()).any(|l| l == other);
        assert!(kept);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn old_backups_are_pruned() {
        let home = scratch("prune");
        filled(&home, KEEP_RECENT + 12);
        let (store, ..) = Store::open(&home).unwrap();
        assert!((KEEP_RECENT..=KEEP_RECENT + 1).contains(&store.files().len()));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn backups_sort_by_when_they_were_taken() {
        let home = scratch("order");
        let (mut store, mut lib, _) = Store::open(&home).unwrap();
        lib.add(None, Node::server("s", "host", 3389));
        store.save(&lib).unwrap();
        let (newest, made) = store.files().remove(0);
        assert!(newest.to_string_lossy().ends_with("Z.json"));
        assert!((Local::now() - made).num_seconds().abs() < 60);
        let old = NaiveDateTime::parse_from_str("20260101-120000000", STAMP).unwrap();
        let old = format!("servers-{}.json", old.format(STAMP));
        let later = "servers-20261101-061000000Z.json".to_string();
        let earlier = "servers-20261101-053000000Z.json".to_string();
        for name in [&old, &earlier, &later] {
            fs::write(home.join("backups").join(name), b"{}").unwrap();
        }
        let names: Vec<_> = store.files().into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names[1..], [later, earlier, old]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn second_lock_is_refused() {
        let home = scratch("lock");
        let first = lock(&home).unwrap();
        assert!(first.is_some());
        assert!(lock(&home).unwrap().is_none());
        fs::remove_dir_all(home).unwrap();
    }
}
