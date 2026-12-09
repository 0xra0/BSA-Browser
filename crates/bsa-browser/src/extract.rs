//! Port of `Classes/ExtractOperation.cs` — the background extraction engine
//! with progress events, cancellation, speed monitoring and the duplicate
//! filename counter.
//!
//! The C# BackgroundWorker events become an MPSC channel of [`ExtractEvent`]
//! that the egui app polls each frame; cancellation is an `AtomicBool`.

use sharp_bsa_ba2::{ArchiveEntry, BinaryReader, TextEncoding};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Port of `ProgressType` (event kinds).
#[derive(Debug, Clone)]
pub enum ExtractEvent {
    /// `StateChangeEventArgs`
    StateChange {
        file_name: String,
        count: usize,
        files_total: usize,
    },
    /// `ProgressPercentageUpdateEventArgs`
    ProgressPercentageUpdate {
        progress_percentage: u32,
        /// `TimeSpan.RemainingEstimate` in milliseconds.
        remaining_estimate_ms: i64,
    },
    /// `ErrorEventArgs`
    Error {
        entry_path: String,
        message: String,
    },
    /// `CompletedEventArgs` — raised on normal completion.
    Completed {
        successful: usize,
        /// (entry full path, exception message) pairs.
        exceptions: Vec<(String, String)>,
    },
    /// `Completed?.Invoke(this, null)` on cancellation.
    Cancelled,
}

/// Port of `ExtractOperation`.
pub struct ExtractOperation {
    folder: String,
    use_folder_path: bool,
    simulate: bool,
    files: Vec<ArchiveEntry>,
}

impl ExtractOperation {
    /// Port of the constructor; `files` are cloned entries (each carries its
    /// `ArchiveInfo`, so multi-archive batches work as in C#).
    pub fn new(
        folder: &str,
        files: Vec<ArchiveEntry>,
        use_folder_path: bool,
        simulate: bool,
    ) -> Self {
        Self {
            folder: folder.to_string(),
            use_folder_path,
            simulate,
            files,
        }
    }

    /// Port of `Start()` — spawns the worker and speed-monitor threads.
    pub fn start(self) -> ExtractHandle {
        let (tx, rx) = std::sync::mpsc::channel::<ExtractEvent>();
        let cancel = Arc::new(AtomicBool::new(false));
        let total_written = Arc::new(AtomicU64::new(0));
        let speed = Arc::new(AtomicU64::new(0));
        let stop_monitor = Arc::new(AtomicBool::new(false));

        // Port of StartMonitorSpeed: samples the summed BytesWritten once per
        // second and keeps an average of the last 5 samples.
        {
            let stop = Arc::clone(&stop_monitor);
            let total = Arc::clone(&total_written);
            let speed = Arc::clone(&speed);
            std::thread::spawn(move || {
                let mut prev_bytes_written: u64 = 0;
                let mut speeds: Vec<u64> = Vec::with_capacity(5);
                let mut sw = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    if sw.elapsed().as_millis() < 1000 {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        continue;
                    }
                    let new_speed = total.load(Ordering::Relaxed) - prev_bytes_written;
                    prev_bytes_written += new_speed;

                    // Find average speed based on last 5 speeds
                    if speeds.len() >= 5 {
                        speeds.remove(0);
                    }
                    speeds.insert(0, new_speed);
                    speed.store(
                        speeds.iter().sum::<u64>() / speeds.len().max(1) as u64,
                        Ordering::Relaxed,
                    );
                    sw = Instant::now();
                }
            });
        }

        let cancel_worker = Arc::clone(&cancel);
        let total_worker = Arc::clone(&total_written);
        let files = self.files;
        let folder = self.folder.clone();
        let use_folder_path = self.use_folder_path;
        let simulate = self.simulate;

        let join = std::thread::spawn(move || {
            worker_do_work(
                files,
                &folder,
                use_folder_path,
                simulate,
                &cancel_worker,
                &total_worker,
                &tx,
            );
        });

        ExtractHandle {
            rx,
            cancel,
            stop_monitor,
            speed,
            join: Some(join),
        }
    }
}

/// Handle to a running extraction: poll events, request cancel, read speed.
pub struct ExtractHandle {
    rx: std::sync::mpsc::Receiver<ExtractEvent>,
    cancel: Arc<AtomicBool>,
    stop_monitor: Arc<AtomicBool>,
    speed: Arc<AtomicU64>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl ExtractHandle {
    /// Non-blocking event poll for the egui update loop.
    pub fn try_recv(&self) -> Option<ExtractEvent> {
        self.rx.try_recv().ok()
    }

    /// Port of `Cancel()`.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// `SpeedBytes` (bytes/second, averaged over the last 5 samples).
    pub fn speed_bytes(&self) -> u64 {
        self.speed.load(Ordering::Relaxed)
    }

    pub fn is_finished(&self) -> bool {
        self.join.as_ref().is_none_or(|j| j.is_finished())
    }
}

impl Drop for ExtractHandle {
    fn drop(&mut self) {
        self.cancel();
        self.stop_monitor.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Port of `Worker_DoWork`.
fn worker_do_work(
    mut files: Vec<ArchiveEntry>,
    folder: &str,
    use_folder_path: bool,
    simulate: bool,
    cancel: &AtomicBool,
    total_written: &AtomicU64,
    tx: &std::sync::mpsc::Sender<ExtractEvent>,
) {
    let mut extracted: HashMap<String, u32> = HashMap::new();
    let mut exceptions: Vec<(String, String)> = Vec::new();
    let mut prev_progress: i64 = 0;
    let mut count: usize = 0;
    let start_extraction = Instant::now();
    let files_total = files.len();
    let mut per_entry_written: Vec<u64> = vec![0; files.len()];

    // Reader cache: one BinaryReader per archive, like the C# shared
    // BinaryReader on the worker thread.
    struct ReaderCache {
        readers: HashMap<String, BinaryReader>,
    }

    impl ReaderCache {
        fn get(&mut self, entry: &ArchiveEntry) -> std::io::Result<&mut BinaryReader> {
            let key = entry.archive.full_path.to_string_lossy().into_owned();
            if !self.readers.contains_key(&key) {
                // Matches the C# default `new BinaryReader(stream, Encoding.UTF7)`
                // used by SharedExtractParams.
                let encoding = TextEncoding::Utf7;
                self.readers
                    .insert(key.clone(), BinaryReader::new(Path::new(&key), encoding)?);
            }
            Ok(self.readers.get_mut(&key).unwrap())
        }
    }

    let mut readers = ReaderCache {
        readers: HashMap::new(),
    };

    for index in 0..files.len() {
        if cancel.load(Ordering::Relaxed) {
            // e.Cancel = true → Completed(null)
            let _ = tx.send(ExtractEvent::Cancelled);
            return;
        }

        let entry = &mut files[index];

        // Update current file and count
        let _ = tx.send(ExtractEvent::StateChange {
            file_name: entry.file_name(),
            count,
            files_total,
        });

        // contains_key / get_mut / insert in separate branches is the
        // deliberate shape of the duplicate-name quirk.
        #[allow(clippy::map_entry)]
        let mut run = |entry: &mut ArchiveEntry,
                   readers: &mut ReaderCache|
         -> Result<Option<String>, String> {
            if use_folder_path {
                if !simulate {
                    let reader = readers.get(entry).map_err(|e| e.to_string())?;
                    entry
                        .extract(reader, folder, use_folder_path)
                        .map_err(|e| e.to_string())?;
                } else {
                    let reader = readers.get(entry).map_err(|e| e.to_string())?;
                    entry
                        .get_data_stream(reader)
                        .map_err(|e| e.to_string())?;
                }
                return Ok(None);
            }

            // Keep track of what files have been extracted previously and add
            // a number to files with identical filenames. (contains_key /
            // get_mut / insert in separate branches is the deliberate shape
            // of the duplicate-name quirk — clippy::map_entry.)
            let file_name = entry.file_name();
            if extracted.contains_key(&file_name) {
                let filename = sharp_bsa_ba2::utils::path_utils::file_name_without_extension(
                    &entry.full_path,
                )
                .to_string();
                let extension =
                    sharp_bsa_ba2::utils::path_utils::extension(&entry.full_path).to_string();
                let n = extracted.get_mut(&file_name).unwrap();
                *n += 1;
                let new_name = format!("{} ({}){}", filename, n, extension);

                if !simulate {
                    let reader = readers.get(entry).map_err(|e| e.to_string())?;
                    entry
                        .extract_as(reader, folder, use_folder_path, &new_name)
                        .map_err(|e| e.to_string())?;
                } else {
                    let reader = readers.get(entry).map_err(|e| e.to_string())?;
                    entry
                        .get_data_stream(reader)
                        .map_err(|e| e.to_string())?;
                }
                Ok(None)
            } else {
                if !simulate {
                    let reader = readers.get(entry).map_err(|e| e.to_string())?;
                    entry
                        .extract(reader, folder, use_folder_path)
                        .map_err(|e| e.to_string())?;
                } else {
                    let reader = readers.get(entry).map_err(|e| e.to_string())?;
                    entry
                        .get_data_stream(reader)
                        .map_err(|e| e.to_string())?;
                }
                extracted.insert(file_name, 0);
                Ok(None)
            }
        };

        if let Err(message) = run(entry, &mut readers) {
            exceptions.push((entry.full_path.clone(), message.clone()));
            let _ = tx.send(ExtractEvent::Error {
                entry_path: entry.full_path.clone(),
                message,
            });
        }

        // Track summed BytesWritten for the speed monitor (C# sums
        // Files.Sum(x => x.BytesWritten) once per second).
        per_entry_written[index] = entry.bytes_written;
        total_written.store(per_entry_written.iter().sum(), Ordering::Relaxed);

        count += 1;
        let progress = ((count as f64 / files_total.max(1) as f64) * 100.0).round() as i64;
        if progress > prev_progress {
            // EstimateTimeRemaining = elapsed / count * (total - count)
            let elapsed_ms = start_extraction.elapsed().as_millis() as i64;
            let remaining =
                elapsed_ms / count.max(1) as i64 * files_total.saturating_sub(count) as i64;
            prev_progress = progress;
            let _ = tx.send(ExtractEvent::ProgressPercentageUpdate {
                progress_percentage: progress as u32,
                remaining_estimate_ms: remaining,
            });
        }
    }

    if !cancel.load(Ordering::Relaxed) {
        let _ = tx.send(ExtractEvent::Completed {
            successful: count - exceptions.len(),
            exceptions,
        });
    }
}
