use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use super::dialogs::FileTask;

pub const UNAVAILABLE: Duration = Duration::from_millis(250);

pub struct NativeDialog {
    pub task: FileTask,
    rx: Receiver<(Option<PathBuf>, Duration)>,
}

pub enum Outcome {
    Pending,
    Chosen(PathBuf),
    Cancelled,

    Unavailable,
}

pub fn with_extension(path: PathBuf, ext: &str) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(ext)
    }
}

impl NativeDialog {
    pub fn spawn(task: FileTask, dir: Option<&Path>, name: &str, title: &str) -> NativeDialog {
        let (tx, rx) = channel();
        let ext = task.extension();
        let mut d = rfd::FileDialog::new()
            .set_title(title)
            .add_filter(ext.to_uppercase(), &[ext]);
        if let Some(dir) = dir.filter(|d| d.is_dir()) {
            d = d.set_directory(dir);
        }
        let opening = task.opens();
        if !opening && !name.is_empty() {
            d = d.set_file_name(name);
        }
        std::thread::spawn(move || {
            let started = Instant::now();
            let chosen = if opening {
                d.pick_file()
            } else {
                d.save_file().map(|p| with_extension(p, ext))
            };
            let _ = tx.send((chosen, started.elapsed()));
        });
        NativeDialog { task, rx }
    }

    pub fn poll(&self) -> Outcome {
        match self.rx.try_recv() {
            Ok((Some(p), _)) => Outcome::Chosen(p),
            Ok((None, took)) if took < UNAVAILABLE => Outcome::Unavailable,
            Ok((None, _)) => Outcome::Cancelled,
            Err(TryRecvError::Disconnected) => Outcome::Unavailable,
            Err(TryRecvError::Empty) => Outcome::Pending,
        }
    }
}
