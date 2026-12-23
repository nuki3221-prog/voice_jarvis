// Search by name: nearest folders first, system folders are skipped

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

pub const LIMIT: usize = 40;
const TIMEOUT: Duration = Duration::from_secs(45);

const SKIP: &[&str] = &[
    "windows", "system volume information", "programdata", "recovery", "msocache", "node_modules",
    "__pycache__", "venv", "winsxs", "temp", "appdata", "proc", "sys",
];

#[derive(Default)]
pub struct Job {
    pub results: Mutex<Vec<PathBuf>>,
    pub scanned: AtomicUsize,
    pub done: AtomicBool,
    cancelled: AtomicBool,
}

impl Job {
    pub fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
    }
}

pub fn start(query: &str, roots: Vec<PathBuf>) -> Arc<Job> {
    let job = Arc::new(Job::default());
    let (query, worker) = (query.trim().to_lowercase(), job.clone());
    std::thread::spawn(move || {
        walk(&worker, &query, roots);
        worker.done.store(true, Relaxed);
    });
    job
}

fn walk(job: &Job, query: &str, roots: Vec<PathBuf>) {
    let deadline = Instant::now() + TIMEOUT;

    // the home folder is searched first and must not be searched again with its drive
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        let mut queue = VecDeque::from([root]);
        while let Some(folder) = queue.pop_front() {
            if job.cancelled.load(Relaxed) || Instant::now() > deadline {
                return;
            }
            if !seen.insert(folder.clone()) {
                continue;
            }
            job.scanned.fetch_add(1, Relaxed);

            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let path = entry.path();

                // links are not followed
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                if matches(&name, query) {
                    let mut results = job.results.lock();
                    if !results.contains(&path) {
                        results.push(path.clone());
                    }
                    if results.len() >= LIMIT {
                        return;
                    }
                }
                if is_dir && !name.starts_with(['$', '.']) && !SKIP.contains(&name.as_str()) {
                    queue.push_back(path);
                }
            }
        }
    }
}

// "*.pdf" is a mask, "report 2024" means both words in any order
fn matches(name: &str, query: &str) -> bool {
    if query.contains(['*', '?']) {
        let name: Vec<char> = name.chars().collect();
        let mask: Vec<char> = query.chars().collect();
        return matches_mask(&name, &mask);
    }
    query.split_whitespace().all(|word| name.contains(word))
}

fn matches_mask(name: &[char], mask: &[char]) -> bool {
    let (mut n, mut m) = (0, 0);
    // where to return: position of the last * and what it has covered
    let mut star: Option<(usize, usize)> = None;

    while n < name.len() {
        if m < mask.len() && mask[m] == '*' {
            star = Some((m, n));
            m += 1;
        } else if m < mask.len() && (mask[m] == '?' || mask[m] == name[n]) {
            n += 1;
            m += 1;
        } else if let Some((sm, sn)) = star {
            star = Some((sm, sn + 1));
            m = sm + 1;
            n = sn + 1;
        } else {
            return false;
        }
    }
    mask[m..].iter().all(|c| *c == '*')
}

pub fn parent(path: &Path) -> String {
    path.parent().map(|p| p.display().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_masks() {
        assert!(matches("отчёт за 2024.pdf", "2024 отчёт"));
        assert!(!matches("отчёт.pdf", "отчёт 2024"));
        assert!(matches("report.pdf", "*.pdf"));
        assert!(!matches("report.pdf.exe", "*.pdf"));
        assert!(matches("img_1.jpg", "img_?.*"));
        assert!(matches("aXbXc".to_lowercase().as_str(), "a*x*c"));
    }

    #[test]
    fn finds_every_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join("node_modules")).unwrap();
        std::fs::write(home.join("Report.pdf"), "").unwrap();
        std::fs::write(home.join("node_modules").join("report.js"), "").unwrap();

        let job = start("report", vec![home.clone(), dir.path().into()]);
        while !job.done.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*job.results.lock(), [home.join("Report.pdf")]);
    }
}
