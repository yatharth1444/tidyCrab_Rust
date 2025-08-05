use chrono::{DateTime, Local};
use lazy_static::lazy_static;
use notify::{RecommendedWatcher, RecursiveMode, Watcher, Config, Event};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use walkdir::WalkDir;

lazy_static! {
    static ref LOGGER: Mutex<Logger> = Mutex::new(Logger::new("organizer.log").unwrap());
}

struct Logger {
    file: fs::File,
}

impl Logger {
    fn new(log_path: &str) -> io::Result<Logger> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)?;
        Ok(Logger { file })
    }

    fn log(&mut self, message: &str) -> io::Result<()> {
        writeln!(self.file, "{}", message)?;
        self.file.flush()?;
        Ok(())
    }
}

macro_rules! log_message {
    ($($arg:tt)*) => {{
        let message = format!($($arg)*);
        println!("{}", message);
        let mut logger = LOGGER.lock().unwrap();
        logger.log(&message).unwrap();
    }};
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: {} <target_directory>", args[0]);
        std::process::exit(1);
    }

    let target_dir = &args[1];
    let path = Path::new(target_dir);

    if !path.exists() || !path.is_dir() {
        eprintln!("Invalid path: {:?}", path);
        std::process::exit(1);
    }

    log_message!("[{}] Watching: {}", timestamp(), target_dir);

    let (tx, rx) = std::sync::mpsc::channel();

    let mut watcher: RecommendedWatcher = Watcher::new(tx, Config::default()).unwrap();
    watcher.watch(path, RecursiveMode::Recursive).unwrap();

    // Initial scan
    for entry in WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let file_path = entry.path().to_path_buf();
        if let Err(e) = organize_by_date(&file_path, path) {
            log_message!("Error (initial scan): {:?}", e);
        }
    }

    // Watch for changes
    for event in rx {
        match event {
            Ok(Event { paths, .. }) => {
                for changed_path in paths {
                    if changed_path.is_file() {
                        if let Err(e) = organize_by_date(&changed_path, path) {
                            log_message!("Error: {:?}", e);
                        }
                    }
                }
            }
            Err(e) => log_message!("Watch error: {:?}", e),
        }
    }

    Ok(())
}

/// Get current timestamp
fn timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Move a file into a subfolder by extension and date
fn organize_by_date(file_path: &PathBuf, base_dir: &Path) -> io::Result<()> {
    let metadata = fs::metadata(file_path)?;
    let modified = metadata.modified()?;
    let datetime: DateTime<Local> = modified.into();

    let date_folder_name = datetime.format("%Y-%m-%d").to_string();
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("unknown");

    let new_dir = base_dir.join(ext).join(date_folder_name);
    fs::create_dir_all(&new_dir)?;

    let file_name = file_path.file_name().unwrap();
    let new_path = new_dir.join(file_name);

    if file_path != &new_path {
        fs::rename(file_path, &new_path)?;
        log_message!(
            "[{}] Moved: {:?} -> {:?}",
            timestamp(),
            file_path,
            new_path
        );
    }

    Ok(())
}
