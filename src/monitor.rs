//! Local Linux state only. Link/route presence does not prove Internet reachability.
use std::{
    collections::HashMap,
    fs,
    io::Read,
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const UNKNOWN: &str = "N/D";

#[derive(Default)]
pub struct Monitor {
    previous: HashMap<String, (Instant, u64, u64)>,
}

fn read(path: &str) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim_matches(char::from(0))
        .trim()
        .to_owned()
}

// No shell, bounded output and wall time. A missing utility is an unavailable metric.
fn command(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(65536).read_to_end(&mut bytes);
        let _ = send.send(
            result
                .ok()
                .map(|_| String::from_utf8_lossy(&bytes).trim().to_owned()),
        );
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    receive
                        .recv_timeout(Duration::from_millis(50))
                        .ok()
                        .flatten()
                } else {
                    None
                }
            }
            Ok(None) if start.elapsed() < Duration::from_millis(500) => {
                thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub fn interface(variable: &str, fallback: &str) -> String {
    std::env::var(variable)
        .ok()
        .filter(|v| valid_interface(v))
        .unwrap_or_else(|| fallback.to_owned())
}

fn valid_interface(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 15
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        && value != "."
        && value != ".."
        && !value.starts_with('-')
}

fn state(name: &str) -> String {
    match read(&format!("/sys/class/net/{name}/operstate")).as_str() {
        "up" => "UP",
        "down" | "lowerlayerdown" | "notpresent" => "DOWN",
        _ => UNKNOWN,
    }
    .to_owned()
}

fn address(name: &str) -> String {
    command("ip", &["-o", "-4", "address", "show", "dev", name])
        .and_then(|text| parse_address(&text))
        .unwrap_or_else(|| UNKNOWN.to_owned())
}

fn parse_address(text: &str) -> Option<String> {
    let fields: Vec<_> = text.split_whitespace().collect();
    fields
        .windows(2)
        .find(|pair| pair[0] == "inet")
        .map(|pair| pair[1].to_owned())
}

#[derive(Debug, PartialEq)]
struct Route {
    iface: String,
    gateway: String,
    metric: u32,
    default: bool,
}

fn routes(text: &str) -> Vec<Route> {
    let mut result = Vec::new();
    for line in text.lines().skip(1) {
        let f: Vec<_> = line.split_whitespace().collect();
        if f.len() < 8 || !valid_interface(f[0]) {
            continue;
        }
        let parsed = (
            u32::from_str_radix(f[1], 16),
            u32::from_str_radix(f[2], 16),
            u32::from_str_radix(f[3], 16),
            f[6].parse::<u32>(),
        );
        if let (Ok(destination), Ok(gateway), Ok(flags), Ok(metric)) = parsed {
            if flags & 1 == 0 || flags & 0x200 != 0 {
                continue;
            }
            result.push(Route {
                iface: f[0].to_owned(),
                gateway: if gateway == 0 {
                    "DIRETA".to_owned()
                } else {
                    Ipv4Addr::from(gateway.to_le_bytes()).to_string()
                },
                metric,
                default: destination == 0 && f[7] == "00000000",
            });
        }
    }
    result.sort_by_key(|route| route.metric);
    result
}

fn listening(text: &str, port: u16) -> bool {
    text.lines().skip(1).any(|line| {
        let f: Vec<_> = line.split_whitespace().collect();
        f.len() > 3
            && f[3] == "0A"
            && f[1]
                .rsplit(':')
                .next()
                .and_then(|value| u16::from_str_radix(value, 16).ok())
                == Some(port)
    })
}

fn value(text: String) -> String {
    if text.is_empty() {
        UNKNOWN.to_owned()
    } else {
        text
    }
}

fn compact_model(model: &str) -> String {
    let model = model.split(" Rev ").next().unwrap_or(model);
    value(model.replace("Raspberry Pi ", "Pi "))
}

fn ipv4_mode(name: &str) -> String {
    let uuid = command("nmcli", &["-g", "GENERAL.CON-UUID", "device", "show", name]);
    let Some(uuid) = uuid.filter(|s| !s.is_empty() && s != "--") else {
        return UNKNOWN.to_owned();
    };
    match command(
        "nmcli",
        &["-g", "ipv4.method", "connection", "show", "uuid", &uuid],
    )
    .as_deref()
    {
        Some("auto") => "DHCP",
        Some("manual") => "MANUAL",
        _ => UNKNOWN,
    }
    .to_owned()
}

impl Monitor {
    fn link(&mut self, name: &str) -> [String; 5] {
        let status = state(name);
        let mut rx = UNKNOWN.to_owned();
        let mut tx = UNKNOWN.to_owned();
        let base = format!("/sys/class/net/{name}");
        let counters = (
            read(&format!("{base}/statistics/rx_bytes")).parse::<u64>(),
            read(&format!("{base}/statistics/tx_bytes")).parse::<u64>(),
        );
        if status == "UP" {
            if let (Ok(a), Ok(b)) = counters {
                let now = Instant::now();
                if let Some((then, old_a, old_b)) =
                    self.previous.insert(name.to_owned(), (now, a, b))
                {
                    let elapsed = now.duration_since(then).as_secs_f64();
                    if elapsed > 0.0 && a >= old_a && b >= old_b {
                        rx = format!("{:.1} KiB/s", (a - old_a) as f64 / elapsed / 1024.0);
                        tx = format!("{:.1} KiB/s", (b - old_b) as f64 / elapsed / 1024.0);
                    }
                }
            } else {
                self.previous.remove(name);
            }
        } else {
            self.previous.remove(name);
        }
        [
            status,
            address(name),
            value(read(&format!("{base}/address"))),
            rx,
            tx,
        ]
    }

    /// Fixed 37-field presentation contract; unknown facts stay explicit.
    pub fn sample(&mut self) -> Vec<String> {
        let wifi = interface("NETBERRY_WIFI", "wlan0");
        let eth = interface("NETBERRY_ETH", "eth1");
        self.previous
            .retain(|name, _| name == &wifi || name == &eth);
        let mut f = vec![UNKNOWN.to_owned(); 37];
        f[0] = value(read("/proc/sys/kernel/hostname"));
        f[1] = compact_model(&read("/sys/firmware/devicetree/base/model"));
        f[2] = command("date", &["+%d/%m %H:%M"]).unwrap_or_else(|| UNKNOWN.to_owned());
        let w = self.link(&wifi);
        let e = self.link(&eth);
        f[4..9].clone_from_slice(&w);
        f[9..14].clone_from_slice(&e);
        f[14] = ipv4_mode(&eth);
        if let Ok(domain) = std::env::var("NETBERRY_DOMAIN") {
            if !domain.is_empty()
                && domain.len() <= 253
                && !domain.starts_with('-')
                && domain
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            {
                f[15] = domain.clone();
                // Optional host resolver only; NSS may contact the configured DNS server.
                f[16] = match command("getent", &["ahostsv4", &domain]) {
                    Some(answer) if !answer.is_empty() => "UP",
                    _ => UNKNOWN,
                }
                .to_owned();
            }
        }
        let ts = fs::read_dir("/sys/class/net")
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("tailscale") && valid_interface(name))
            .min();
        if let Some(name) = ts {
            let ip = address(&name);
            let status = state(&name);
            f[18] = if status == UNKNOWN && ip != UNKNOWN {
                "IP LOCAL".to_owned()
            } else {
                status
            };
            f[17] = format!("{ip} · {name}");
        }
        // These fields do not infer authentication or encryption from carrier state.
        f[19] = if f[4] == "UP" {
            "SEM PROVA"
        } else if f[4] == "DOWN" {
            "SEM LINK"
        } else {
            UNKNOWN
        }
        .to_owned();
        f[20] = if f[9] == "UP" {
            "SEM PROVA"
        } else if f[9] == "DOWN" {
            "SEM LINK"
        } else {
            UNKNOWN
        }
        .to_owned();
        let table = routes(&read("/proc/net/route"));
        for (index, route) in [
            (21, table.iter().find(|r| r.default)),
            (24, table.iter().find(|r| !r.default && r.iface == eth)),
        ] {
            if let Some(route) = route {
                f[index] = route.gateway.clone();
                f[index + 1] = route.iface.clone();
                let status = state(&route.iface);
                f[index + 2] = if status == "UP" {
                    "ATIVA".to_owned()
                } else {
                    status
                };
            }
        }
        f[3] = if f[23] == "ATIVA" {
            "ONLINE"
        } else {
            "OFFLINE"
        }
        .to_owned();
        f[27] = match command(
            "systemctl",
            &[
                "show",
                "--value",
                "--property=ActiveState",
                "tailscaled.service",
            ],
        )
        .as_deref()
        {
            Some("active") => "ATIVO",
            Some("inactive" | "failed") => "PARADO",
            _ => UNKNOWN,
        }
        .to_owned();
        let manager = command("nmcli", &["-g", "GENERAL.STATE", "device", "show", &eth]);
        f[28] = match manager.as_deref().and_then(|s| s.split_whitespace().next()) {
            Some("100") => "ATIVO",
            Some("30") => "DOWN",
            _ => UNKNOWN,
        }
        .to_owned();
        let tcp4 = fs::read_to_string("/proc/net/tcp").ok();
        let tcp6 = fs::read_to_string("/proc/net/tcp6").ok();
        for (index, port) in [(29, 22), (30, 53), (31, 80)] {
            f[index] = if tcp4.as_deref().map(|s| listening(s, port)).unwrap_or(false)
                || tcp6.as_deref().map(|s| listening(s, port)).unwrap_or(false)
            {
                "ESCUTA"
            } else if tcp4.is_some() && tcp6.is_some() {
                "SEM ESCUTA"
            } else {
                UNKNOWN
            }
            .to_owned();
        }
        f[32] = "ATIVA".to_owned();
        f[33] = "ESTADO LOCAL · SEM SONDAGEM".to_owned();
        for field in &mut f[34..37] {
            field.clear();
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interface_names_cannot_escape_sysfs_or_be_options() {
        for name in ["wlan0", "eth1", "enp0s3.10", "tailscale0"] {
            assert!(valid_interface(name));
        }
        for name in [
            "",
            "..",
            "../secret",
            "-help",
            "a/b",
            "x\n",
            "1234567890123456",
        ] {
            assert!(!valid_interface(name));
        }
    }
    #[test]
    fn address_parser_ignores_missing_ipv4() {
        assert_eq!(
            parse_address("2: eth1 inet 192.0.2.4/24 brd 192.0.2.255"),
            Some("192.0.2.4/24".to_owned())
        );
        assert_eq!(parse_address("2: eth1 inet6 ::1/128"), None);
    }
    #[test]
    fn model_name_is_compact_and_unknown_is_explicit() {
        assert_eq!(
            compact_model("Raspberry Pi 3 Model B Rev 1.2"),
            "Pi 3 Model B"
        );
        assert_eq!(compact_model(""), "N/D");
    }
    #[test]
    fn route_parser_decodes_gateway_and_ignores_down_routes() {
        let parsed = routes("Iface Destination Gateway Flags RefCnt Use Metric Mask\neth1 00000000 010200C0 0003 0 0 20 00000000\nwlan0 00000000 010200C0 0000 0 0 0 00000000\neth1 000200C0 00000000 0001 0 0 0 00FFFFFF\nbad line");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].gateway, "DIRETA");
        assert!(!parsed[0].default);
        assert_eq!(parsed[1].gateway, "192.0.2.1");
        assert!(parsed[1].default);
    }
    #[test]
    fn tcp_status_requires_listen_and_exact_port() {
        let table = "sl local_address rem_address st\n0: 00000000:0016 00000000:0000 0A\n1: 00000000:0035 00000000:0000 01\n2: 00000000:0050 00000000:0000 0A\n";
        assert!(listening(table, 22));
        assert!(listening(table, 80));
        assert!(!listening(table, 53));
        assert!(!listening("garbage", 22));
    }
}
