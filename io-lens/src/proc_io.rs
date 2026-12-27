use serde::Serialize;
use std::fs;
use sysinfo::System;

#[derive(Debug, Clone, Serialize)]
pub struct ProcIo {
    pub pid: u32,
    pub name: String,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub fds: usize,
    pub threads: usize,
}

impl ProcIo {
    pub fn to_json_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn to_text(&self) -> String {
        format!(
            "{:<8} {:<20} {:<14} {:<14} {:<8} {}",
            self.pid,
            self.name,
            self.read_bytes,
            self.write_bytes,
            self.fds,
            self.threads
        )
    }
}

fn read_proc_io(pid: u32) -> (u64, u64) {
    let mut r = 0u64;
    let mut w = 0u64;
    if let Ok(content) = fs::read_to_string(format!("/proc/{}/io", pid)) {
        for line in content.lines() {
            if let Some(v) = line.strip_prefix("read_bytes: ") {
                r = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("write_bytes: ") {
                w = v.trim().parse().unwrap_or(0);
            }
        }
    }
    (r, w)
}

pub fn collect_proc(filter_pid: Option<u32>) -> Vec<ProcIo> {
    let sys = System::new_all().unwrap();
    let mut out = Vec::new();
    for (pid, proc) in sys.processes() {
        let pidu = pid.as_u32();
        if let Some(f) = filter_pid {
            if pidu != f {
                continue;
            }
        }
        let (read_bytes, write_bytes) = read_proc_io(pidu);
        let fds = fs::read_dir(format!("/proc/{}/fd", pidu))
            .map(|d| d.count())
            .unwrap_or(0);
        let threads = fs::read_dir(format!("/proc/{}/task", pidu))
            .map(|d| d.count())
            .unwrap_or(1);
        // ensure at least 1
        let threads = if threads == 0 { 1 } else { threads };
        out.push(ProcIo {
            pid: pidu,
            name: proc.name().to_string_lossy().to_string(),
            read_bytes,
            write_bytes,
            fds,
            threads,
        });
    }
    out
}

pub fn sort_proc(list: &mut [ProcIo], field: &str) {
    match field.to_ascii_lowercase().as_str() {
        "write" | "write_bytes" => list.sort_by_key(|b| std::cmp::Reverse(b.write_bytes)),
        "fds" | "open_fds" => list.sort_by_key(|b| std::cmp::Reverse(b.fds)),
        "threads" => list.sort_by_key(|b| std::cmp::Reverse(b.threads)),
        _ => list.sort_by_key(|b| std::cmp::Reverse(b.read_bytes)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_format() {
        let p = ProcIo {
            pid: 1,
            name: "init".to_string(),
            read_bytes: 10,
            write_bytes: 20,
            fds: 3,
            threads: 1,
        };
        let t = p.to_text();
        assert!(t.contains("init"));
        assert!(t.contains("10"));
    }

    #[test]
    fn json_format() {
        let p = ProcIo {
            pid: 1,
            name: "init".to_string(),
            read_bytes: 10,
            write_bytes: 20,
            fds: 3,
            threads: 1,
        };
        let j = p.to_json_line();
        assert!(j.contains("\"pid\":1"));
        assert!(j.contains("\"read_bytes\":10"));
    }

    #[test]
    fn sort_by_read() {
        let mut v = vec![
            ProcIo { pid: 1, name: "a".into(), read_bytes: 5, write_bytes: 0, fds: 0, threads: 1 },
            ProcIo { pid: 2, name: "b".into(), read_bytes: 10, write_bytes: 0, fds: 0, threads: 1 },
        ];
        sort_proc(&mut v, "read");
        assert_eq!(v[0].pid, 2);
    }
}
