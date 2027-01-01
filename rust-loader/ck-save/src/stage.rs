use super::Error;
use ck_pal::{inspect_file_handle, open_directory_identity, FileIdentity};
use std::ffi::OsStr;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

const PART: &str = ".ck-save-part";

fn linked(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    m.is_symlink()
}

fn plain_dirs(path: &Path) -> Result<(), Error> {
    if path.components().any(|p| p == Component::ParentDir) {
        return Err(Error::Output);
    }
    let absolute = std::path::absolute(path)?;
    for ancestor in absolute.ancestors() {
        let m = fs::symlink_metadata(ancestor)?;
        if !m.is_dir() || linked(&m) {
            return Err(Error::Output);
        }
    }
    Ok(())
}

pub(crate) struct Stage {
    dir: PathBuf,
    _pin: File,
    id: FileIdentity,
    file: File,
    pub(crate) dest: PathBuf,
    pub(crate) cleanable: bool,
}

pub(crate) fn transaction<T>(
    root: &Path,
    directory: &str,
    name: &str,
    body: impl FnOnce(&mut Stage) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut stage = Stage::create(root, directory, name)?;
    let result = body(&mut stage);
    let collision =
        matches!(&result, Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists);
    stage.cleanup(result.is_ok(), collision);
    result
}

impl Stage {
    pub(crate) fn create(root: &Path, directory: &str, name: &str) -> Result<Self, Error> {
        plain_dirs(root)?;
        let dir = root.canonicalize()?.join(directory);
        fs::create_dir(&dir)?;
        let (pin, id) = open_directory_identity(&dir).map_err(|_| Error::Output)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(dir.join(PART))?;
        let stage = Self {
            dest: dir.join(name),
            dir,
            cleanable: true,
            _pin: pin,
            id,
            file,
        };
        stage.check(false, false)?;
        Ok(stage)
    }

    fn pinned_dir(&self) -> Result<(), Error> {
        plain_dirs(&self.dir)?;
        let (_, observed) = open_directory_identity(&self.dir).map_err(|_| Error::Output)?;
        if !self.id.same_object(&observed) {
            return Err(Error::Output);
        }
        Ok(())
    }

    fn same_file(&self, path: &Path, links: u32) -> Result<(), Error> {
        let m = fs::symlink_metadata(path)?;
        if !m.is_file() || linked(&m) {
            return Err(Error::Output);
        }
        let named = File::open(path)?;
        let a = inspect_file_handle(&self.file).map_err(|_| Error::Output)?;
        let b = inspect_file_handle(&named).map_err(|_| Error::Output)?;
        if a.link_count != links
            || b.link_count != links
            || a.is_reparse_point
            || b.is_reparse_point
            || !a.identity.same_object(&b.identity)
            || (cfg!(windows) && !a.identity.has_strong_file_id())
        {
            return Err(Error::Output);
        }
        Ok(())
    }

    fn check(&self, allow_collision: bool, published: bool) -> Result<(), Error> {
        self.pinned_dir()?;
        let links = if published { 2 } else { 1 };
        let mut part = false;
        let mut dest = false;
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            if entry.file_name() == OsStr::new(PART) {
                self.same_file(&entry.path(), links)?;
                part = true;
            } else if Some(entry.file_name().as_os_str()) == self.dest.file_name() {
                if published {
                    self.same_file(&entry.path(), links)?;
                } else if !allow_collision {
                    return Err(Error::Output);
                }
                dest = true;
            } else {
                return Err(Error::Output);
            }
        }
        if !part || (published && !dest) {
            return Err(Error::Output);
        }
        Ok(())
    }

    pub(crate) fn write(&mut self, original: &[u8], patches: &[(usize, u32)]) -> Result<(), Error> {
        write_stage(&mut self.file, original, patches, File::sync_all)
    }

    pub(crate) fn readback(&mut self, size: usize) -> Result<Vec<u8>, Error> {
        self.check(true, false)?;
        if self.file.metadata()?.len() != size as u64 {
            return Err(Error::Mismatch);
        }
        self.file.rewind()?;
        let mut bytes = vec![0; size];
        self.file.read_exact(&mut bytes)?;
        if self.file.read(&mut [0])? != 0 {
            return Err(Error::Mismatch);
        }
        Ok(bytes)
    }

    pub(crate) fn publish(&self) -> Result<(), Error> {
        self.check(true, false)?;
        fs::hard_link(self.dir.join(PART), &self.dest)?;
        Ok(())
    }

    fn plain_collision(&self) -> Result<(), Error> {
        self.pinned_dir()?;
        let m = fs::symlink_metadata(&self.dest)?;
        if !m.is_file() || linked(&m) {
            return Err(Error::Output);
        }
        let dest = ck_pal::inspect_path(&self.dest).map_err(|_| Error::Output)?;
        if dest.link_count != 1
            || dest.is_reparse_point
            || (cfg!(windows) && !dest.identity.has_strong_file_id())
        {
            return Err(Error::Output);
        }
        Ok(())
    }

    fn cleanup(self, published: bool, collision: bool) {
        if !self.cleanable
            || (collision && self.plain_collision().is_err())
            || self.check(collision, published).is_err()
        {
            return;
        }
        if fs::remove_file(self.dir.join(PART)).is_ok()
            && !published
            && !collision
            && self.pinned_dir().is_ok()
        {
            drop(self.file);
            let _ = fs::remove_dir(&self.dir);
        }
    }
}

fn write_stage(
    f: &mut File,
    original: &[u8],
    patches: &[(usize, u32)],
    sync: impl FnOnce(&File) -> std::io::Result<()>,
) -> Result<(), Error> {
    let mut cursor = 0;
    for &(offset, value) in patches {
        f.write_all(&original[cursor..offset])?;
        f.write_all(&value.to_le_bytes())?;
        cursor = offset + 4;
    }
    f.write_all(&original[cursor..])?;
    sync(f)?;
    Ok(())
}

#[cfg(test)]
mod tests;
