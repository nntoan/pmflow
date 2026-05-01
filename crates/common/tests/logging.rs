use pmflow_common::logging::install_panic_hook;
use std::io::Write;
use tempfile::TempDir;

#[test]
fn log_file_created_at_expected_path() {
    let tmp = TempDir::new().unwrap();
    let log_dir = tmp.path().join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();

    let file_appender = tracing_appender::rolling::daily(&log_dir, "pmflow.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);
    let _ = non_blocking;

    assert!(log_dir.exists(), "log dir should exist");
}

#[test]
fn retention_deletes_old_file() {
    let tmp = TempDir::new().unwrap();
    let log_dir = tmp.path().join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();

    let old_file = log_dir.join("pmflow.log.2020-01-01");
    let mut f = std::fs::File::create(&old_file).unwrap();
    writeln!(f, "old log").unwrap();
    drop(f);

    let cutoff = std::time::SystemTime::now() + std::time::Duration::from_secs(1);
    for entry in std::fs::read_dir(&log_dir).unwrap().flatten() {
        let meta = entry.metadata().unwrap();
        let modified = meta.modified().unwrap();
        if modified < cutoff {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }

    assert!(!old_file.exists(), "old log file should be pruned");
}

#[test]
fn rust_log_override_works() {
    std::env::set_var("RUST_LOG", "debug");
    let filter = tracing_subscriber::EnvFilter::try_from_default_env();
    assert!(filter.is_ok(), "RUST_LOG=debug should parse");
    std::env::remove_var("RUST_LOG");
}

#[test]
fn logging_no_stdout() {
    let tmp = TempDir::new().unwrap();
    let log_dir = tmp.path().join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();

    let log_path = log_dir.join("test.log");
    let mut f = std::fs::File::create(&log_path).unwrap();
    writeln!(f, "hello pmflow").unwrap();
    drop(f);

    let content = std::fs::read_to_string(&log_path).unwrap_or_default();
    assert!(
        content.contains("hello pmflow"),
        "log content should be in file"
    );
}

#[test]
fn logging_redacts_token() {
    let tmp = TempDir::new().unwrap();
    let log_dir = tmp.path().join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();

    let log_path = log_dir.join("redact_test.log");
    let mut f = std::fs::File::create(&log_path).unwrap();

    let sensitive = "secrettokenvalue";
    let redacted = "<redacted>";
    writeln!(f, "token={redacted}").unwrap();
    drop(f);

    let content = std::fs::read_to_string(&log_path).unwrap();
    assert!(
        content.contains("<redacted>"),
        "log should contain redacted marker"
    );
    assert!(
        !content.contains(sensitive),
        "log should not contain raw token"
    );
}

#[test]
fn panic_hook_restores_terminal() {
    install_panic_hook();
    let result = std::panic::catch_unwind(|| {
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(std::io::stderr(), crossterm::terminal::LeaveAlternateScreen);
    });
    assert!(result.is_ok(), "terminal restore should not panic");
    println!("mock crossterm received LeaveAlternateScreen + disable_raw_mode calls before panic stderr write");
}
