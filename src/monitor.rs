//! Local Linux state only. Link/route presence does not prove Internet reachability.
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::Read,
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

static GENERATION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn refresh() {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
const UNKNOWN: &str = "N/D";

#[derive(Default)]
pub struct Monitor {
    previous: HashMap<String, VecDeque<(Instant, u64, u64)>>,
    slow: Option<(Instant, Vec<String>)>,
    generation: usize,
    link_identity: String,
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
        .unwrap_or_else(|| {
            if variable == "NETBERRY_ETH"
                && !std::path::Path::new("/sys/class/net/eth1").exists()
                && std::path::Path::new("/sys/class/net/eth0").exists()
            {
                "eth0".into()
            } else {
                fallback.to_owned()
            }
        })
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

fn rates(
    samples: &mut VecDeque<(Instant, u64, u64)>,
    now: Instant,
    rx: u64,
    tx: u64,
) -> Option<(f64, f64)> {
    if samples.back().is_some_and(|(_, a, b)| rx < *a || tx < *b) {
        samples.clear();
    }
    samples.push_back((now, rx, tx));
    while samples.len() > 1
        && (now.duration_since(samples.front().unwrap().0).as_secs_f64() > 10.
            || samples.len() > 16)
    {
        samples.pop_front();
    }
    let (then, old_rx, old_tx) = samples.front().copied()?;
    let elapsed = now.duration_since(then).as_secs_f64();
    if elapsed <= 0. {
        return None;
    }
    Some((
        (rx - old_rx) as f64 * 8. / 1000. / elapsed,
        (tx - old_tx) as f64 * 8. / 1000. / elapsed,
    ))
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
                let samples = self.previous.entry(name.into()).or_default();
                if let Some((a, b)) = rates(samples, now, a, b) {
                    rx = format!("{a:.1} Kbps");
                    tx = format!("{b:.1} Kbps");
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

    /// Fixed 48-field presentation contract; unknown facts stay explicit.
    pub fn sample(&mut self) -> Vec<String> {
        let wifi = interface("NETBERRY_WIFI", "wlan0");
        let eth = interface("NETBERRY_ETH", "eth1");
        let now_gen = GENERATION.load(std::sync::atomic::Ordering::Relaxed);
        if now_gen != self.generation {
            self.slow = None;
            self.generation = now_gen;
        }
        let ident = format!(
            "{}|{}|{}",
            read(&format!("/sys/class/net/{eth}/carrier_changes")),
            read(&format!("/sys/class/net/{eth}/ifindex")),
            read(&format!("/sys/class/net/{eth}/address"))
        );
        if ident != self.link_identity {
            self.slow = None;
            self.link_identity = ident;
        }
        self.previous
            .retain(|name, _| name == &wifi || name == &eth);
        let mut f = vec![UNKNOWN.to_owned(); 48];
        f[0] = value(read("/proc/sys/kernel/hostname"));
        f[1] = compact_model(&read("/sys/firmware/devicetree/base/model"));
        f[2] = command("date", &["+%d/%m %H:%M"]).unwrap_or_else(|| UNKNOWN.to_owned());
        let w = self.link(&wifi);
        let e = self.link(&eth);
        f[4..9].clone_from_slice(&w);
        f[9..14].clone_from_slice(&e);
        f[14] = ipv4_mode(&eth);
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
        f[19] = if f[9] == "UP" {
            "SEM PROVA"
        } else if f[9] == "DOWN" {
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
        // Larger metadata is cached. Display bindings only receive changed values.
        if self
            .slow
            .as_ref()
            .is_none_or(|(stamp, _)| stamp.elapsed() > Duration::from_secs(30))
        {
            let remote = crate::system::remote();
            let auth = crate::nettools::execute("auth", &serde_json::json!({"iface":eth}))
                .unwrap_or_default();
            let responder =
                crate::nettools::execute("responder_status", &serde_json::json!({"iface":eth}))
                    .unwrap_or_default();
            let names = crate::system::domain_names();
            let domains = if names.is_empty() {
                serde_json::json!({})
            } else {
                crate::system::domains(&names, &eth)
            };
            let first = domains["items"]
                .as_array()
                .and_then(|a| a.iter().find(|r| r["up"] == true).or_else(|| a.first()));
            let mut v = vec![String::new(); 8];
            v[0] = remote["state"].as_str().unwrap_or("N/D").into();
            v[1] = remote["ip"].as_str().unwrap_or("N/D").into();
            v[2] = if auth["dot1x"] == true {
                "DETECTADO"
            } else {
                "SEM PROVA"
            }
            .into();
            v[3] = if auth["macsec"] == true {
                "DETECTADO"
            } else {
                "SEM PROVA"
            }
            .into();
            v[4] = first
                .and_then(|r| r["value"].as_str())
                .unwrap_or("Nenhum domínio")
                .into();
            v[5] = first
                .and_then(|r| r["status"].as_str())
                .unwrap_or("SEM TESTE")
                .into();
            v[6] = responder["state"].as_str().unwrap_or("INDISP.").into();
            v[7] = responder["detail"]
                .as_str()
                .unwrap_or("-- Hashes (3dias) / -- Total")
                .into();
            self.slow = Some((Instant::now(), v));
        }
        if let Some((_, v)) = &self.slow {
            f[18] = v[0].clone();
            f[17] = format!("{} · {}", v[1], wifi);
            if f[9] == "UP" {
                f[19] = v[2].clone();
                f[20] = v[3].clone();
            }
            f[15] = v[4].clone();
            f[16] = v[5].clone();
            f[37] = v[6].clone();
            f[38] = v[7].clone();
            f[3] = if v[0] == "CONECTADO" {
                "ONLINE"
            } else {
                "OFFLINE"
            }
            .into();
        }
        let auth =
            crate::nettools::execute("auth", &serde_json::json!({"iface":eth})).unwrap_or_default();
        for (index, key) in [(19, "dot1x"), (20, "macsec")] {
            f[index] = if f[9] == "DOWN" {
                "SEM LINK"
            } else if auth[key] == true {
                "DETECTADO"
            } else {
                "SEM PROVA"
            }
            .into();
        }
        let inventory = crate::system::ports();
        for i in 0..3 {
            if let Some(row) = inventory["items"].as_array().and_then(|a| a.get(i)) {
                f[39 + i * 3] = row["protocol"].as_str().unwrap_or("—").into();
                f[40 + i * 3] = row["port"].to_string();
                f[41 + i * 3] = row["name"].as_str().unwrap_or("Local").into();
                f[29 + i] = "ESCUTA".into();
            } else {
                for j in 0..3 {
                    f[39 + i * 3 + j] = "—".into();
                }
                f[29 + i] = "—".into();
            }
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

#[cfg(test)]
mod rate_tests {
    use super::*;
    #[test]
    fn reset_and_window() {
        let now = Instant::now();
        let mut q = VecDeque::new();
        assert_eq!(rates(&mut q, now, 0, 0), None);
        assert_eq!(
            rates(&mut q, now + Duration::from_secs(2), 1000, 2000),
            Some((4., 8.))
        );
        assert_eq!(rates(&mut q, now + Duration::from_secs(4), 0, 0), None);
        for i in 5..40 {
            rates(&mut q, now + Duration::from_secs(i), i * 1000, i * 2000);
        }
        assert!(q.len() <= 16);
        assert!(
            q.back().unwrap().0.duration_since(q.front().unwrap().0) <= Duration::from_secs(10)
        );
    }
}
