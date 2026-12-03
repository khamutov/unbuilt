//! Noticing that the design folder changed. A thread walks the folder a few times a second and
//! compares what it finds with the walk before: each file's path, modification time and length. No
//! operating system watcher is used, so it behaves the same on every system and on a folder that a
//! container or a network share holds. A file name that starts with a dot is skipped, as the
//! server refuses it too, and a file that vanishes while the walk is under way is skipped.
//!
//! The comparison is a function of two snapshots, [`changed`], and the waiting that merges a burst
//! of writes into one announcement is a function of snapshots and clock readings, [`Tracker`]. Only
//! [`scan`] and [`Watcher`] touch the disk and the clock.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

/// The most files one walk records. A design folder has hundreds, so this leaves room, and a
/// folder that holds more than this, such as one with a `node_modules` in it, still costs one
/// bounded walk each time. Files are taken in path order, so the files past the limit are always
/// the same ones, and a change to one of those is not noticed.
pub const MAX_FILES: usize = 5_000;
/// The time between two walks.
pub const POLL: Duration = Duration::from_millis(150);
/// How long the folder must stay as the last walk found it before a change is announced. It is
/// shorter than `POLL`, so the next walk that finds nothing new is the one that announces.
const QUIET: Duration = Duration::from_millis(100);
/// The longest a change waits for the folder to settle. A build that writes without a pause is
/// announced at least this often.
const MAX_HOLD: Duration = Duration::from_secs(1);

/// What a walk saw of one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

/// Every file of a walk, by its path from the folder's root with `/` between the names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot(BTreeMap<String, Mark>);

impl Snapshot {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl FromIterator<(String, Mark)> for Snapshot {
    fn from_iter<I: IntoIterator<Item = (String, Mark)>>(files: I) -> Self {
        Snapshot(files.into_iter().collect())
    }
}

/// The paths that are in one snapshot and not the other, or that differ in modification time or
/// length, in path order.
pub fn changed(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut paths: Vec<String> = after
        .0
        .iter()
        .filter(|(path, mark)| before.0.get(*path) != Some(mark))
        .map(|(path, _)| path.clone())
        .chain(
            before
                .0
                .keys()
                .filter(|path| !after.0.contains_key(*path))
                .cloned(),
        )
        .collect();
    paths.sort();
    paths
}

/// A walk, and whether it stopped at `MAX_FILES`.
#[derive(Debug)]
pub struct Scan {
    pub snapshot: Snapshot,
    pub truncated: bool,
}

/// Walks `root`. A folder is read in name order and its files come before its folders, so the
/// walk is the same on every run. A symlink to a file is recorded as the file it names, and a
/// symlink to a folder is not followed, so a loop cannot trap the walk.
pub fn scan(root: &Path, limit: usize) -> Scan {
    let mut files = BTreeMap::new();
    let mut truncated = false;
    let mut pending = vec![(root.to_path_buf(), String::new())];
    'walk: while let Some((folder, prefix)) = pending.pop() {
        let Ok(read) = fs::read_dir(&folder) else {
            continue;
        };
        let mut entries: Vec<_> = read.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        let mut folders = Vec::new();
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let meta = if kind.is_symlink() {
                fs::metadata(&path)
            } else {
                entry.metadata()
            };
            let Ok(meta) = meta else {
                continue;
            };
            let relative = format!("{prefix}{name}");
            if meta.is_dir() {
                if !kind.is_symlink() {
                    folders.push((path, format!("{relative}/")));
                }
            } else if meta.is_file() {
                if files.len() >= limit {
                    truncated = true;
                    break 'walk;
                }
                files.insert(
                    relative,
                    Mark {
                        modified: meta.modified().ok(),
                        len: meta.len(),
                    },
                );
            }
        }
        pending.extend(folders.into_iter().rev());
    }
    Scan {
        snapshot: Snapshot(files),
        truncated,
    }
}

/// When the folder began to differ from what was announced last, and when it last moved.
#[derive(Debug, Clone, Copy)]
struct Moving {
    first: Instant,
    last: Instant,
}

/// Turns walks into announcements. A burst of writes, or an editor that writes a file by creating
/// another and renaming it into place, is one announcement that holds every path, and a change that
/// is undone before it is announced is not announced.
#[derive(Debug)]
pub struct Tracker {
    /// What the pages were last told, and so what a new announcement is measured against.
    announced: Snapshot,
    /// The newest walk.
    latest: Snapshot,
    moving: Option<Moving>,
}

impl Tracker {
    pub fn new(start: Snapshot) -> Tracker {
        Tracker {
            announced: start.clone(),
            latest: start,
            moving: None,
        }
    }

    /// Takes the walk made at `now`. The answer is the paths to announce, when the folder has
    /// differed from the last announcement and has been still for a moment, or has not been still
    /// for `MAX_HOLD`.
    pub fn observe(&mut self, now: Instant, walk: Snapshot) -> Option<Vec<String>> {
        if walk != self.latest {
            self.latest = walk;
            let moving = self.moving.get_or_insert(Moving {
                first: now,
                last: now,
            });
            moving.last = now;
        }
        let moving = self.moving?;
        if self.latest == self.announced {
            self.moving = None;
            return None;
        }
        let settled = now.saturating_duration_since(moving.last) >= QUIET;
        let held = now.saturating_duration_since(moving.first) >= MAX_HOLD;
        if !(settled || held) {
            return None;
        }
        let paths = changed(&self.announced, &self.latest);
        self.announced = self.latest.clone();
        self.moving = None;
        Some(paths)
    }
}

/// The thread that walks the folder. It stops, and is joined, when the watcher is dropped.
pub struct Watcher {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Makes the first walk here, before it returns, so that a file written after `start` returns
    /// is a change and not part of what the thread starts from. `announce` runs on the thread.
    pub fn start(root: &Path, announce: impl Fn(&[String]) + Send + 'static) -> Watcher {
        let first = scan(root, MAX_FILES).snapshot;
        let root = root.to_path_buf();
        let (stop, quit) = mpsc::channel::<()>();
        let thread = thread::spawn(move || {
            let mut tracker = Tracker::new(first);
            while let Err(RecvTimeoutError::Timeout) = quit.recv_timeout(POLL) {
                let walk = scan(&root, MAX_FILES).snapshot;
                if let Some(paths) = tracker.observe(Instant::now(), walk) {
                    announce(&paths);
                }
            }
        });
        Watcher {
            stop: Some(stop),
            thread: Some(thread),
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(seconds: u64, len: u64) -> Mark {
        Mark {
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
            len,
        }
    }

    fn snap(files: &[(&str, u64, u64)]) -> Snapshot {
        files
            .iter()
            .map(|(path, seconds, len)| ((*path).to_owned(), mark(*seconds, *len)))
            .collect()
    }

    #[test]
    fn nothing_changed_when_the_snapshots_are_the_same() {
        let both = snap(&[("a.css", 1, 10), ("p/b.html", 2, 20)]);
        assert_eq!(changed(&both, &both.clone()), Vec::<String>::new());
        assert_eq!(
            changed(&Snapshot::default(), &Snapshot::default()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_file_that_is_new_gone_later_or_longer_has_changed_and_the_list_is_in_path_order() {
        let before = snap(&[
            ("p/keep.css", 1, 10),
            ("p/gone.html", 1, 10),
            ("p/grew.css", 1, 10),
            ("p/touched.css", 1, 10),
        ]);
        let after = snap(&[
            ("p/keep.css", 1, 10),
            ("p/grew.css", 1, 11),
            ("p/touched.css", 2, 10),
            ("a/new.html", 3, 5),
        ]);
        assert_eq!(
            changed(&before, &after),
            ["a/new.html", "p/gone.html", "p/grew.css", "p/touched.css"]
        );
    }

    #[test]
    fn a_file_with_an_unreadable_time_differs_from_one_with_a_time() {
        let none = Mark {
            modified: None,
            len: 1,
        };
        let before: Snapshot = [("a".to_owned(), none)].into_iter().collect();
        assert_eq!(changed(&before, &snap(&[("a", 1, 1)])), ["a"]);
        assert!(changed(&before, &before.clone()).is_empty());
    }

    fn at(base: Instant, millis: u64) -> Instant {
        base + Duration::from_millis(millis)
    }

    #[test]
    fn a_change_is_announced_by_the_first_walk_that_finds_nothing_new() {
        let base = Instant::now();
        let start = snap(&[("a.css", 1, 1)]);
        let mut tracker = Tracker::new(start.clone());
        assert_eq!(tracker.observe(at(base, 0), start.clone()), None);
        let after = snap(&[("a.css", 2, 1)]);
        assert_eq!(
            tracker.observe(at(base, 150), after.clone()),
            None,
            "it just moved, and may move again"
        );
        assert_eq!(
            tracker.observe(at(base, 300), after.clone()),
            Some(vec!["a.css".to_owned()])
        );
        assert_eq!(tracker.observe(at(base, 450), after), None, "said once");
    }

    #[test]
    fn writes_in_a_burst_are_one_announcement_that_names_every_path() {
        let base = Instant::now();
        let mut tracker = Tracker::new(Snapshot::default());
        let mut files = Vec::new();
        for (n, name) in ["a.css", "b.css", "c.html", "d.json"].iter().enumerate() {
            files.push((*name, 1, 1));
            let walk = snap(&files);
            assert_eq!(tracker.observe(at(base, 150 * n as u64), walk), None);
        }
        let last = snap(&files);
        assert_eq!(
            tracker.observe(at(base, 150 * 4), last),
            Some(vec![
                "a.css".to_owned(),
                "b.css".to_owned(),
                "c.html".to_owned(),
                "d.json".to_owned()
            ])
        );
    }

    #[test]
    fn a_folder_that_never_settles_is_announced_once_a_second() {
        let base = Instant::now();
        let mut tracker = Tracker::new(Snapshot::default());
        let mut said = Vec::new();
        for n in 0..14u64 {
            let walk = snap(&[("a.css", n + 1, 1)]);
            if let Some(paths) = tracker.observe(at(base, 150 * n), walk) {
                said.push((n, paths));
            }
        }
        assert_eq!(
            said.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            [7],
            "the first walk that is a second after the first move"
        );
        assert_eq!(said[0].1, ["a.css"]);
    }

    #[test]
    fn a_file_that_comes_and_goes_between_announcements_says_nothing() {
        let base = Instant::now();
        let start = snap(&[("a.css", 1, 1)]);
        let mut tracker = Tracker::new(start.clone());
        let with_temp = snap(&[("a.css", 1, 1), ("4913", 2, 0)]);
        assert_eq!(tracker.observe(at(base, 150), with_temp), None);
        assert_eq!(tracker.observe(at(base, 300), start.clone()), None);
        assert_eq!(tracker.observe(at(base, 450), start.clone()), None);
        assert_eq!(tracker.observe(at(base, 2000), start), None);
    }

    #[test]
    fn a_file_renamed_into_place_is_a_change_of_that_path_once() {
        let base = Instant::now();
        let start = snap(&[("p/a.html", 1, 10)]);
        let mut tracker = Tracker::new(start.clone());
        let saved = snap(&[("p/a.html", 5, 12)]);
        assert_eq!(tracker.observe(at(base, 150), saved.clone()), None);
        assert_eq!(
            tracker.observe(at(base, 300), saved),
            Some(vec!["p/a.html".to_owned()])
        );
    }

    #[test]
    fn a_clock_that_runs_backwards_does_not_panic() {
        let base = Instant::now();
        let mut tracker = Tracker::new(Snapshot::default());
        let walk = snap(&[("a", 1, 1)]);
        tracker.observe(at(base, 500), walk.clone());
        tracker.observe(base, walk);
    }

    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in [
            ("p/index.html", "i"),
            ("p/a b.css", "ab"),
            ("p/sub/deep.html", "d"),
            ("p/.secret", "s"),
            ("p/.git/config", "c"),
            (".hidden.css", "h"),
        ] {
            let file = dir.path().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        dir
    }

    #[test]
    fn a_walk_records_files_by_slash_path_and_skips_names_that_start_with_a_dot() {
        let dir = tree();
        let found = scan(dir.path(), MAX_FILES);
        assert!(!found.truncated);
        assert_eq!(
            changed(&Snapshot::default(), &found.snapshot),
            ["p/a b.css", "p/index.html", "p/sub/deep.html"]
        );
        let mark = found.snapshot.0["p/a b.css"];
        assert_eq!(mark.len, 2);
        assert!(mark.modified.is_some());
    }

    #[test]
    fn a_walk_of_a_folder_that_is_not_there_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let found = scan(&dir.path().join("missing"), MAX_FILES);
        assert!(found.snapshot.is_empty() && !found.truncated);
    }

    #[test]
    fn a_walk_stops_at_the_limit_with_the_same_files_each_time() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["z.css", "a.css", "m.css", "q/b.css", "b/c.css"] {
            let file = dir.path().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, name).unwrap();
        }
        let first = scan(dir.path(), 3);
        assert!(first.truncated);
        assert_eq!(first.snapshot.len(), 3);
        for _ in 0..5 {
            assert_eq!(scan(dir.path(), 3).snapshot, first.snapshot);
        }
        assert_eq!(
            changed(&Snapshot::default(), &first.snapshot),
            ["a.css", "m.css", "z.css"],
            "the files of a folder come before the files of its folders"
        );
        let all = scan(dir.path(), 5);
        assert!(!all.truncated, "a limit that is met is not exceeded");
        assert_eq!(all.snapshot.len(), 5);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_to_a_file_is_a_file_a_dangling_one_is_nothing_and_a_loop_is_not_entered() {
        use std::os::unix::fs::symlink;
        let dir = tree();
        symlink("index.html", dir.path().join("p/alias.html")).unwrap();
        symlink("missing.html", dir.path().join("p/dangling.html")).unwrap();
        symlink(dir.path(), dir.path().join("p/loop")).unwrap();
        let found = scan(dir.path(), MAX_FILES);
        assert!(!found.truncated);
        assert_eq!(
            changed(&Snapshot::default(), &found.snapshot),
            [
                "p/a b.css",
                "p/alias.html",
                "p/index.html",
                "p/sub/deep.html"
            ]
        );
    }

    #[test]
    fn a_walk_copes_with_files_and_folders_that_come_and_go_under_it() {
        let dir = tree();
        let root = dir.path().to_path_buf();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let churn = thread::spawn(move || {
            let mut n = 0u32;
            while !flag.load(std::sync::atomic::Ordering::SeqCst) {
                let folder = root.join(format!("p/churn{}", n % 3));
                fs::create_dir_all(&folder).ok();
                fs::write(folder.join("x.css"), "x").ok();
                fs::remove_dir_all(&folder).ok();
                n += 1;
            }
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        for _ in 0..200 {
            let found = scan(dir.path(), MAX_FILES);
            assert!(found.snapshot.0.contains_key("p/index.html"));
            if Instant::now() > deadline {
                break;
            }
        }
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        churn.join().unwrap();
    }
}
