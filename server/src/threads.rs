//! The thread budget of the server, sized for a Raspberry Pi 4 (ADR-0128):
//! the frame thread and the sender keep their priority, the web, report and
//! project work gives way to them.

/// The threads of the server's runtime for a computer with `n` cores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Threads for HTTP, websockets and commands.
    pub web_workers: usize,
    /// Threads for project import and export and the library search.
    pub blocking_threads: usize,
}

/// The budget for `cores` cores.
// @req NFR-106
pub fn budget(cores: usize) -> Budget {
    Budget {
        web_workers: if cores <= 2 { 1 } else { 2 },
        blocking_threads: if cores <= 4 { 1 } else { 2 },
    }
}

/// The cores of this computer.
pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

/// Lowers the priority of the calling thread, on Linux only: raising one
/// needs privileges, so the threads that must not delay a frame are lowered.
/// Where `renice` is missing or refused, nothing changes.
// @req NFR-106
pub fn lower_priority() {
    if !cfg!(target_os = "linux") {
        return;
    }
    // The link reads "<process>/task/<thread>".
    let Ok(link) = std::fs::read_link("/proc/thread-self") else {
        return;
    };
    let Some(id) = link.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let _ = std::process::Command::new("renice")
        .args(["-n", "10", "-p", id])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    // @req NFR-106
    #[test]
    fn the_thread_counts_follow_the_number_of_cores() {
        let of = |n| {
            let b = budget(n);
            (b.web_workers, b.blocking_threads)
        };
        assert_eq!(of(2), (1, 1));
        assert_eq!(of(4), (2, 1));
        assert_eq!(of(8), (2, 2));
    }
}
