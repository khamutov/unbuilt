//! The comment file of a board on disk: read it, change it under a lock, write it whole by a
//! rename, and remove it when no comment is left. It writes nowhere but the `comments` folder of
//! a board, and removes nothing but a comment file that became empty.

use crate::comments::{BrokenFile, CommentFile, Op, apply, parse, render};
use crate::paths::Place;
use crate::refusal::Refusal;
use crate::stamp::Stamp;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

#[derive(Debug)]
pub enum StoreError {
    Refused(Refusal),
    /// The file on disk has lines that are not comments, so it is not changed.
    Broken(BrokenFile),
    Io(io::Error),
}

impl From<Refusal> for StoreError {
    fn from(refusal: Refusal) -> Self {
        StoreError::Refused(refusal)
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        StoreError::Io(error)
    }
}

/// A file as it was and as it is after a change.
#[derive(Debug)]
pub struct Changed {
    pub before: CommentFile,
    pub after: CommentFile,
}

impl Changed {
    pub fn is_change(&self) -> bool {
        self.before != self.after
    }
}

/// No comments are a missing file.
pub fn read(place: &Place) -> Result<CommentFile, StoreError> {
    match fs::read(&place.file) {
        Ok(data) => parse(&data).map_err(StoreError::Broken),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(CommentFile::default()),
        Err(error) => Err(error.into()),
    }
}

/// Reads the file, applies the operation and writes the result once, if it differs. The lock is
/// held from the read to the write: one for the threads of this process, and one on the board's
/// page for another process, so a `unbuilt comments resolve` while `unbuilt serve` runs loses
/// nothing.
pub fn update(place: &Place, op: Op, at: Stamp) -> Result<Changed, StoreError> {
    static THREADS: Mutex<()> = Mutex::new(());
    let _threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
    let page = File::open(&place.page)?;
    page.lock()?;

    let before = read(place)?;
    let after = apply(before.clone(), op, at)?;
    let changed = Changed { before, after };
    if changed.is_change() {
        write(place, &changed.after)?;
    }
    Ok(changed)
}

fn write(place: &Place, file: &CommentFile) -> io::Result<()> {
    if file.comments.is_empty() {
        return match fs::remove_file(&place.file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let text = render(file).map_err(io::Error::other)?;
    let folder = place
        .file
        .parent()
        .ok_or_else(|| io::Error::other("the comment file has no folder"))?;
    match fs::create_dir(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    replace(
        folder,
        &place.file,
        &place.board.to_string(),
        text.as_bytes(),
    )
}

/// Writes a file beside `target`, in the same folder, and renames it over `target`, so a reader
/// sees the old file or the new one and never half of either.
fn replace(folder: &Path, target: &Path, stem: &str, data: &[u8]) -> io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let temporary = folder.join(format!(
        ".{stem}.jsonl.{}-{}.tmp",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .and_then(|mut out| {
            out.write_all(data)?;
            out.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, target));
    if written.is_err() {
        fs::remove_file(&temporary).ok();
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments::{Author, NewComment, Pin, Status, Target, TargetText, Text};
    use crate::names::{BoardName, FlowId, ProductName};
    use crate::paths::Design;
    use tempfile::TempDir;

    fn setup() -> (TempDir, Place) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("p/boards")).unwrap();
        fs::write(dir.path().join("p/boards/b.html"), "<html></html>").unwrap();
        let design = Design::open(dir.path()).unwrap();
        let place = design
            .place(
                &ProductName::parse("p").unwrap(),
                &BoardName::parse("b").unwrap(),
            )
            .unwrap();
        (dir, place)
    }

    fn add(text: &str) -> Op {
        Op::Add(NewComment {
            flow: FlowId::parse("f").unwrap(),
            pin: Pin::from_parts(None, None, None, 1, 2).unwrap(),
            target: Target::empty(),
            target_text: TargetText::empty(),
            text: Text::parse(text).unwrap(),
        })
    }

    fn now() -> Stamp {
        Stamp::parse("2026-12-01T14:20:05Z").unwrap()
    }

    fn entries(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn no_file_is_no_comments_and_a_first_comment_makes_the_folder_and_the_file() {
        let (_dir, place) = setup();
        assert_eq!(read(&place).unwrap(), CommentFile::default());
        assert!(!place.file.exists());
        update(&place, add("one"), now()).unwrap();
        let on_disk = fs::read_to_string(&place.file).unwrap();
        assert!(on_disk.starts_with(r#"{"id":1,"status":"open","flow":"f""#));
        assert!(on_disk.ends_with("\n"));
        assert_eq!(read(&place).unwrap().comments.len(), 1);
    }

    #[test]
    fn a_write_leaves_the_file_and_nothing_beside_it() {
        let (_dir, place) = setup();
        for n in 0..5 {
            update(&place, add(&format!("c{n}")), now()).unwrap();
        }
        assert_eq!(entries(place.file.parent().unwrap()), ["b.jsonl"]);
    }

    #[test]
    fn an_empty_file_is_removed_and_nothing_else_is() {
        let (_dir, place) = setup();
        let comments = place.file.parent().unwrap().to_path_buf();
        update(&place, add("only"), now()).unwrap();
        fs::write(comments.join("other.jsonl"), "keep").unwrap();
        let id = read(&place).unwrap().comments[0].id;
        update(&place, Op::Delete { id }, now()).unwrap();
        assert_eq!(entries(&comments), ["other.jsonl"]);
        assert!(place.page.exists());
    }

    #[test]
    fn a_change_that_changes_nothing_writes_nothing() {
        let (_dir, place) = setup();
        update(&place, add("one"), now()).unwrap();
        let id = read(&place).unwrap().comments[0].id;
        let resolve = || Op::SetStatus {
            id,
            to: Status::Resolved,
            by: Author::Agent,
            note: None,
        };
        assert!(update(&place, resolve(), now()).unwrap().is_change());
        let before = fs::metadata(&place.file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(!update(&place, resolve(), now()).unwrap().is_change());
        assert_eq!(
            fs::metadata(&place.file).unwrap().modified().unwrap(),
            before
        );
    }

    #[test]
    fn a_broken_file_is_reported_and_left_as_it_is() {
        let (_dir, place) = setup();
        fs::create_dir(place.file.parent().unwrap()).unwrap();
        fs::write(&place.file, "not json\n").unwrap();
        assert!(matches!(
            update(&place, add("x"), now()),
            Err(StoreError::Broken(_))
        ));
        assert_eq!(fs::read_to_string(&place.file).unwrap(), "not json\n");
    }

    #[test]
    fn a_refused_operation_leaves_the_file_as_it_is() {
        let (_dir, place) = setup();
        update(&place, add("one"), now()).unwrap();
        let before = fs::read(&place.file).unwrap();
        let missing = crate::comments::CommentId::new(7).unwrap();
        assert!(matches!(
            update(&place, Op::Delete { id: missing }, now()),
            Err(StoreError::Refused(Refusal::NotFound(_)))
        ));
        assert_eq!(fs::read(&place.file).unwrap(), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_write_that_cannot_finish_keeps_the_old_file_and_leaves_no_temporary_file() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, place) = setup();
        update(&place, add("one"), now()).unwrap();
        let before = fs::read(&place.file).unwrap();
        let folder = place.file.parent().unwrap();
        fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
        let can_write_anyway = File::create(folder.join("probe")).is_ok();
        let outcome = update(&place, add("two"), now());
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
        if can_write_anyway {
            return;
        }
        assert!(matches!(outcome, Err(StoreError::Io(_))));
        assert_eq!(fs::read(&place.file).unwrap(), before);
        assert_eq!(entries(folder), ["b.jsonl"]);
    }

    #[test]
    fn writes_at_the_same_time_lose_none() {
        let (_dir, place) = setup();
        let place = std::sync::Arc::new(place);
        let handles: Vec<_> = (0..16)
            .map(|n| {
                let place = place.clone();
                std::thread::spawn(move || update(&place, add(&format!("c{n}")), now()).is_ok())
            })
            .collect();
        for handle in handles {
            assert!(handle.join().unwrap());
        }
        let file = read(&place).unwrap();
        let mut ids: Vec<u32> = file.comments.iter().map(|c| c.id.get()).collect();
        ids.sort();
        assert_eq!(ids, (1..=16).collect::<Vec<_>>());
    }
}
