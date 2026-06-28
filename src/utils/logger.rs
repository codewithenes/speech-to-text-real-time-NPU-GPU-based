use std::fs;
use std::path::PathBuf;
use tracing_subscriber::{fmt, prelude::*, EnvFilter};
use tracing::info;

pub fn initialize_logger(enabled: bool) {
    if !enabled {
        return;
    }

    let mut log_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
    log_dir.push(".sound-to-text-real-time");
    log_dir.push("logs");
    
    if !log_dir.exists() {
        let _ = fs::create_dir_all(&log_dir);
    }

    // Set up tracing-appender for daily rolling log files
    let file_appender = tracing_appender::rolling::daily(&log_dir, "app.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    // Initialize subscriber with stdout and file outputs
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"));

    let stdout_layer = fmt::layer()
        .with_thread_ids(true)
        .with_target(false);

    let file_layer = fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_thread_ids(true);

    tracing_subscriber::registry()
        .with(filter)
        .with(stdout_layer)
        .with(file_layer)
        .init();

    // Prevent guard from dropping immediately by transferring it to a static or letting main hold it
    // For simplicity, we leak the guard so it stays active for the lifetime of the app
    std::mem::forget(_guard);
    info!("Logging initialized. Target directory: {:?}", log_dir);
}

pub fn get_logs_dir() -> PathBuf {
    let mut log_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
    log_dir.push(".sound-to-text-real-time");
    log_dir.push("logs");
    log_dir
}

pub fn clear_logs() -> Result<(), std::io::Error> {
    let log_dir = get_logs_dir();
    if log_dir.exists() {
        fs::remove_dir_all(&log_dir)?;
        fs::create_dir_all(&log_dir)?;
    }
    Ok(())
}
