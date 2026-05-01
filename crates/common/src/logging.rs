use anyhow::Result;
use tracing_appender::non_blocking::WorkerGuard;

pub fn init_logging_stub() -> Result<WorkerGuard> {
    let (non_blocking, guard) = tracing_appender::non_blocking(std::io::sink());
    let _ = non_blocking;
    Ok(guard)
}
