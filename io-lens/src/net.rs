use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use sysinfo::System;

#[derive(Debug, Clone, Serialize)]
pub struct NetConn {
    pub protocol: String,
    pub local: String,
    pub remote: String,
    pub state: String,
    pub pid: Option<u32>,
    pub process: Option<String>,
}

impl NetConn {
    pub fn to_json_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn to_text(&self) -> String {
        format!(
            "{:<6} {:<22} {:<22} {:<12} {:<8} {}",
            self.protocol,
            self.local,
            self.remote,
            self.state,
            self.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".to_string()),
            self.process.as_deref().unwrap_or("-")
        )
    }
}

pub fn tcp_state(code: &str) -> String {
    match code.to_ascii_uppercase().as_str() {
        "01" => "ESTABLISHED".to_string(),
        "02" => "SYN_SENT".to_string(),
        "03" => "SYN_RECV".to_string(),
        "04" => "FIN_WAIT1".to_string(),
        "05" => "FIN_WAIT2".to_string(),
        "06" => "TIME_WAIT".to_string(),
        "07" => "CLOSE".to_string(),
        "08" => "CLOSE_WAIT".to_string(),
        "09" => "LAST_ACK".to_string(),
        "0A" => "LISTEN".to_string(),
        "0B" => "CLOSING".to_string(),
        "0C" => "NEW_SYN_RECV".to_string(),
        _ => code.to_string(),
    }
}

fn parse_ipv4(hex: &str) -> String {
    let val = u32::from_str_radix(hex, 16).unwrap_or(0);
    format!(
        "{}.{}.{}.{}",
        val & 0xff,
        (val >> 8) & 0xff,
        (val >> 16) & 0xff,
        (val >> 24) & 0xff
    )
}

fn parse_ipv6(hex: &str) -> String {
    use std::net::Ipv6Addr;
    if hex.len() < 32 {
        return hex.to_string();
    }
    let mut addr = [0u8; 16];
    for i in 0..4 {
        let word = u32::from_str_radix(&hex[i * 8..(i + 1) * 8], 16).unwrap_or(0);
        let bytes = word.to_le_bytes();
        addr[i * 4..i * 4 + 4].copy_from_slice(&bytes);
    }
    Ipv6Addr::from(addr).to_string()
}

pub fn format_endpoint(ip: &str, port: u16, v6: bool) -> String {
    if v6 {
        format!("[{}]:{}", ip, port)
    } else {
        format!("{}:{}", ip, port)
    }
}

pub fn udp_state(code: &str) -> String {
    if code.eq_ignore_ascii_case("07") {
        "UNCONNECTED".to_string()
    } else {
        tcp_state(code)
    }
}

fn parse_addr(s: &str, v6: bool) -> (String, u16) {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 2 {
        return (s.to_string(), 0);
    }
    let ip = if v6 {
        parse_ipv6(parts[0])
    } else {
        parse_ipv4(parts[0])
    };
    let port = u16::from_str_radix(parts[1], 16).unwrap_or(0);
    (ip, port)
}

fn build_inode_map() -> HashMap<u64, u32> {
    let mut map = HashMap::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for e in entries.flatten() {
            let name = e.file_name();
            let pid: u32 = match name.to_string_lossy().parse() {
                Ok(p) => p,
                Err(_) => continue,
            };
            let fd_dir = format!("/proc/{}/fd", pid);
            if let Ok(fds) = fs::read_dir(&fd_dir) {
                for fd in fds.flatten() {
                    if let Ok(link) = fs::read_link(fd.path()) {
                        let s = link.display().to_string();
                        if let Some(rest) = s.strip_prefix("socket:[") {
                            if let Some(num) = rest.strip_suffix(']') {
                                if let Ok(ino) = num.parse::<u64>() {
                                    map.entry(ino).or_insert(pid);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    map
}

pub fn collect_net() -> Vec<NetConn> {
    let inode_pid = build_inode_map();
    let sys = System::new_all().unwrap();
    let mut conns = Vec::new();
    let specs = [
        ("tcp", "/proc/net/tcp", false),
        ("tcp6", "/proc/net/tcp6", true),
        ("udp", "/proc/net/udp", false),
        ("udp6", "/proc/net/udp6", true),
    ];
    for (proto, path, v6) in specs {
        if let Ok(content) = fs::read_to_string(path) {
            for line in content.lines().skip(1) {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if fields.len() < 10 {
                    continue;
                }
                let (lip, lport) = parse_addr(fields[1], v6);
                let (rip, rport) = parse_addr(fields[2], v6);
                let state = if proto.starts_with("udp") {
                    udp_state(fields[3])
                } else {
                    tcp_state(fields[3])
                };
                let inode: u64 = fields[9].parse().unwrap_or(0);
                let pid = if inode != 0 {
                    inode_pid.get(&inode).copied()
                } else {
                    None
                };
                let process = pid.and_then(|p| {
                    sys.process(sysinfo::Pid::from_u32(p))
                        .map(|pr| pr.name().to_string_lossy().to_string())
                });
                conns.push(NetConn {
                    protocol: proto.to_string(),
                    local: format_endpoint(&lip, lport, v6),
                    remote: format_endpoint(&rip, rport, v6),
                    state,
                    pid,
                    process,
                });
            }
        }
    }
    conns
}

pub fn filter_net(conns: Vec<NetConn>, pid: Option<u32>, state: Option<&str>) -> Vec<NetConn> {
    conns
        .into_iter()
        .filter(|c| pid.is_none_or(|p| c.pid == Some(p)))
        .filter(|c| {
            state.is_none_or(|s| c.state.eq_ignore_ascii_case(s))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcp_state_mapping() {
        assert_eq!(tcp_state("0A"), "LISTEN");
        assert_eq!(tcp_state("01"), "ESTABLISHED");
    }

    #[test]
    fn parse_ipv4_works() {
        assert_eq!(parse_ipv4("0100007F"), "127.0.0.1");
    }

    #[test]
    fn text_format() {
        let c = NetConn {
            protocol: "tcp".to_string(),
            local: "127.0.0.1:80".to_string(),
            remote: "0.0.0.0:0".to_string(),
            state: "LISTEN".to_string(),
            pid: Some(123),
            process: Some("nginx".to_string()),
        };
        let t = c.to_text();
        assert!(t.contains("tcp"));
        assert!(t.contains("nginx"));
    }

    #[test]
    fn json_format() {
        let c = NetConn {
            protocol: "tcp".to_string(),
            local: "127.0.0.1:80".to_string(),
            remote: "0.0.0.0:0".to_string(),
            state: "LISTEN".to_string(),
            pid: Some(123),
            process: Some("nginx".to_string()),
        };
        let j = c.to_json_line();
        assert!(j.contains("\"protocol\":\"tcp\""));
        assert!(j.contains("\"state\":\"LISTEN\""));
    }

    #[test]
    fn udp_state_mapping() {
        assert_eq!(udp_state("01"), "ESTABLISHED");
        assert_eq!(udp_state("07"), "UNCONNECTED");
    }

    #[test]
    fn ipv6_endpoint_bracketed() {
        assert_eq!(format_endpoint("::1", 41717, true), "[::1]:41717");
        assert_eq!(format_endpoint("::", 0, true), "[::]:0");
        assert_eq!(format_endpoint("127.0.0.1", 80, false), "127.0.0.1:80");
    }
}
