//! User-initiated, bounded network observations. No packet or credential database is written.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn cancel() {
    CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}
const OUTPUT_LIMIT: usize = 512 * 1024;
const AUTH_CONTROL: &str = "/usr/local/sbin/red-team-ops-eth1-auth-observer";
const RESPONDER_CONTROL: &str = "/usr/local/sbin/red-team-ops-responder-control";
const AUTH_STATE: &str = "/run/red-team-ops/eth1-auth-observer.json";

struct Output {
    text: String,
    success: bool,
    timed_out: bool,
    truncated: bool,
}

/// Never invokes a shell; reads both pipes concurrently and bounds retained output.
fn run(program: &str, args: &[String], seconds: u64) -> Result<Output, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.env("LC_ALL", "C");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|e| {
        format!("Não foi possível iniciar {program}: {e}. Confira instalação e permissões.")
    })?;
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(16);
    for mut pipe in [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let sender = tx.clone();
        thread::spawn(move || {
            let mut buffer = [0; 4096];
            loop {
                match pipe.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if sender.send(buffer[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
    }
    drop(tx);
    let start = Instant::now();
    let cancellable = program.ends_with("nmap") || args.iter().any(|a| a.ends_with("tcpdump"));
    let mut bytes = Vec::new();
    let mut truncated = false;
    let mut timed_out = false;
    let status = loop {
        for _ in 0..16 {
            if let Ok(chunk) = rx.try_recv() {
                append_output(&mut bytes, &chunk, &mut truncated);
            } else {
                break;
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => (),
            Err(e) => {
                stop_child(&mut child);
                let _ = child.wait();
                return Err(format!("Falha ao acompanhar processo: {e}"));
            }
        }
        if cancellable && CANCEL.load(std::sync::atomic::Ordering::SeqCst)
            || start.elapsed() >= Duration::from_secs(seconds)
        {
            timed_out = true;
            stop_child(&mut child);
            break child
                .wait()
                .map_err(|e| format!("Falha ao encerrar processo: {e}"))?;
        }
        thread::sleep(Duration::from_millis(25));
    };
    // An inherited pipe must not keep the callback blocked after its child exits.
    let drain_until = Instant::now() + Duration::from_millis(150);
    loop {
        match rx.recv_timeout(Duration::from_millis(10)) {
            Ok(chunk) => append_output(&mut bytes, &chunk, &mut truncated),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => (),
        }
        if Instant::now() >= drain_until {
            break;
        }
    }
    Ok(Output {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        success: status.success(),
        timed_out: timed_out || status.code() == Some(124),
        truncated,
    })
}

fn append_output(bytes: &mut Vec<u8>, chunk: &[u8], truncated: &mut bool) {
    let remaining = OUTPUT_LIMIT.saturating_sub(bytes.len());
    bytes.extend_from_slice(&chunk[..remaining.min(chunk.len())]);
    *truncated |= chunk.len() > remaining;
}

fn stop_child(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        // The process group also includes sudo/helper descendants; do not leave scans running.
        extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        unsafe {
            kill(-(child.id() as i32), 15);
        }
        std::thread::sleep(Duration::from_millis(100));
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        unsafe {
            kill(-(child.id() as i32), 9);
        }
    }
    let _ = child.kill();
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| (*s).to_owned()).collect()
}

fn tool(name: &str) -> Result<String, String> {
    for dir in [
        "/usr/bin",
        "/usr/sbin",
        "/bin",
        "/sbin",
        "/usr/local/bin",
        "/usr/local/sbin",
    ] {
        let path = format!("{dir}/{name}");
        if executable(&path) {
            return Ok(path);
        }
    }
    Err(format!("{name} não está disponível. Instale/configure a ferramenta no sistema antes de usar esta ação."))
}

fn executable(path: &str) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn checked(output: Output) -> Result<Output, String> {
    if output.timed_out {
        return Err("Tempo limite atingido; o processo foi encerrado.".to_owned());
    }
    if !output.success {
        return Err(format!(
            "A ferramenta falhou. Confira permissões/sudo sem senha e configuração. {}",
            output.text.chars().take(1000).collect::<String>()
        ));
    }
    Ok(output)
}

fn helper(path: &str, parameters: &[&str], timeout: u64) -> Result<Output, String> {
    if !executable(path) {
        return Err(format!(
            "Auxiliar v1 ausente ou sem execução: {path}. Nenhum auxiliar foi instalado."
        ));
    }
    let mut values = args(&["-n", path]);
    values.extend(parameters.iter().map(|s| (*s).to_owned()));
    checked(run(&tool("sudo")?, &values, timeout)?)
}

fn iface(payload: &Value) -> Result<&str, String> {
    let name = payload
        .get("iface")
        .and_then(Value::as_str)
        .unwrap_or("eth1");
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 15
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
        || name.starts_with('-')
    {
        return Err("Interface inválida.".to_owned());
    }
    if !Path::new(&format!("/sys/class/net/{name}")).is_dir() {
        return Err(format!("Interface {name} não existe neste sistema Linux."));
    }
    Ok(name)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cidr {
    network: u32,
    prefix: u8,
}
impl Cidr {
    fn parse(text: &str) -> Result<Self, String> {
        let (address, prefix) = text
            .split_once('/')
            .ok_or("Informe IPv4/CIDR, por exemplo 192.168.1.0/24.")?;
        let ip: Ipv4Addr = address.parse().map_err(|_| "IPv4 inválido.")?;
        let prefix: u8 = prefix.parse().map_err(|_| "Prefixo CIDR inválido.")?;
        if prefix > 32 {
            return Err("Prefixo CIDR inválido.".into());
        }
        Ok(Self {
            network: u32::from(ip) & mask(prefix),
            prefix,
        })
    }
    fn contains(self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & mask(self.prefix) == self.network
    }
    fn contains_cidr(self, other: Self) -> bool {
        other.prefix >= self.prefix && other.network & mask(self.prefix) == self.network
    }
    fn text(self) -> String {
        format!("{}/{}", Ipv4Addr::from(self.network), self.prefix)
    }
    fn permitted(self) -> bool {
        self.prefix >= 24
            && [
                "10.0.0.0/8",
                "172.16.0.0/12",
                "192.168.0.0/16",
                "192.0.2.0/24",
                "198.51.100.0/24",
                "203.0.113.0/24",
            ]
            .iter()
            .any(|range| Self::parse(range).unwrap().contains_cidr(self))
    }
}
fn mask(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    }
}

fn interface_networks(name: &str) -> Result<Vec<(Ipv4Addr, Cidr)>, String> {
    let output = checked(run(
        &tool("ip")?,
        &args(&["-j", "-4", "addr", "show", "dev", name]),
        4,
    )?)?;
    let value: Value =
        serde_json::from_str(&output.text).map_err(|_| "Resposta inválida de ip addr.")?;
    let mut result = Vec::new();
    if let Some(interfaces) = value.as_array() {
        for interface in interfaces {
            if let Some(addresses) = interface.get("addr_info").and_then(Value::as_array) {
                for address in addresses {
                    if let (Some(local), Some(prefix)) = (
                        address.get("local").and_then(Value::as_str),
                        address.get("prefixlen").and_then(Value::as_u64),
                    ) {
                        if let (Ok(ip), Ok(cidr)) =
                            (local.parse(), Cidr::parse(&format!("{local}/{prefix}")))
                        {
                            result.push((ip, cidr));
                        }
                    }
                }
            }
        }
    }
    if result.is_empty() {
        return Err(format!(
            "{name} não possui IPv4; use o modo de vizinhos ou configure a interface."
        ));
    }
    Ok(result)
}

fn choose_scope(requested: Option<&str>, networks: &[(Ipv4Addr, Cidr)]) -> Result<Cidr, String> {
    let scope = if let Some(value) = requested.filter(|s| !s.trim().is_empty()) {
        Cidr::parse(value.trim())?
    } else {
        let (ip, network) = networks
            .iter()
            .find(|(ip, network)| {
                Cidr {
                    network: u32::from(*ip) & mask(network.prefix.max(24)),
                    prefix: network.prefix.max(24),
                }
                .permitted()
            })
            .ok_or("Nenhuma rede IPv4 privada/de documentação está ligada à interface.")?;
        Cidr {
            network: u32::from(*ip) & mask(network.prefix.max(24)),
            prefix: network.prefix.max(24),
        }
    };
    if !scope.permitted() {
        return Err(
            "Escopo permitido: IPv4 RFC1918 ou documentação, no máximo 256 endereços (/24 a /32)."
                .into(),
        );
    }
    if !networks
        .iter()
        .any(|(_, network)| network.contains_cidr(scope))
    {
        return Err(
            "O CIDR precisa pertencer a uma rede conectada à interface selecionada.".into(),
        );
    }
    Ok(scope)
}

fn result(text: String, items: Vec<Value>) -> Value {
    json!({"text": text, "items": items})
}

fn neighbors(name: &str) -> Result<Value, String> {
    let output = checked(run(
        &tool("ip")?,
        &args(&["-j", "-4", "neigh", "show", "dev", name]),
        4,
    )?)?;
    let entries: Value =
        serde_json::from_str(&output.text).map_err(|_| "Resposta inválida de ip neigh.")?;
    let items = entries.as_array().map(|rows| rows.iter().filter_map(|row| {
        let ip = row.get("dst")?.as_str()?.parse::<Ipv4Addr>().ok()?;
        let mac = row.get("lladdr").and_then(Value::as_str).unwrap_or("MAC desconhecido");
        Some(json!({"label": format!("{ip} · {mac}"), "value": ip.to_string(), "ip": ip.to_string(), "mac": mac}))
    }).collect::<Vec<_>>()).unwrap_or_default();
    Ok(result(
        format!(
            "{} vizinho(s) no cache de {name}. Consulta local; nenhum probe enviado.",
            items.len()
        ),
        items,
    ))
}

fn map_command(name: &str, scope: Cidr) -> Vec<String> {
    args(&[
        "-sn",
        "-n",
        "-e",
        name,
        "--max-retries",
        "1",
        "--host-timeout",
        "4s",
        "-oG",
        "-",
        &scope.text(),
    ])
}

fn map(payload: &Value) -> Result<Value, String> {
    let name = iface(payload)?;
    if payload.get("mode").and_then(Value::as_str) == Some("neighbors")
        || payload.get("neighbors_only").and_then(Value::as_bool) == Some(true)
    {
        return neighbors(name);
    }
    let scope = choose_scope(
        payload.get("cidr").and_then(Value::as_str),
        &interface_networks(name)?,
    )?;
    let output = checked(run(&tool("nmap")?, &map_command(name, scope), 45)?)?;
    let mut hosts = BTreeMap::new();
    for line in output
        .text
        .lines()
        .filter(|line| line.starts_with("Host: ") && line.contains("Status: Up"))
    {
        if let Some(ip) = line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<Ipv4Addr>().ok())
            .filter(|ip| scope.contains(*ip))
        {
            hosts.insert(ip, json!({"label": format!("{ip} · ativo"), "value": ip.to_string(), "ip": ip.to_string()}));
        }
    }
    let items = hosts.into_values().collect::<Vec<_>>();
    Ok(
        json!({"text": format!("{} host(s) responderam em {} via {name}. Ausência de resposta não prova host desligado.", items.len(), scope.text()), "items": items, "cidr": scope.text(), "truncated": output.truncated}),
    )
}

fn inspect_command(name: &str, ip: Ipv4Addr) -> Vec<String> {
    args(&[
        "-sT",
        "-sV",
        "--version-light",
        "--top-ports",
        "100",
        "-n",
        "-Pn",
        "-e",
        name,
        "--max-retries",
        "1",
        "--host-timeout",
        "30s",
        "-oN",
        "-",
        &ip.to_string(),
    ])
}

fn inspect(payload: &Value) -> Result<Value, String> {
    let name = iface(payload)?;
    let ip: Ipv4Addr = payload
        .get("ip")
        .and_then(Value::as_str)
        .ok_or("Selecione o IPv4 de um host.")?
        .parse()
        .map_err(|_| "IPv4 inválido.")?;
    let networks = interface_networks(name)?;
    let requested = payload
        .get("cidr")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{ip}/32"));
    let scope = choose_scope(Some(&requested), &networks)?;
    if !scope.contains(ip) {
        return Err("O host precisa estar no CIDR selecionado.".into());
    }
    let output = checked(run(&tool("nmap")?, &inspect_command(name, ip), 40)?)?;
    let items = output
        .text
        .lines()
        .filter_map(|line| {
            let port = line.split_whitespace().next()?;
            if !port.ends_with("/tcp") || port.trim_end_matches("/tcp").parse::<u16>().is_err() {
                return None;
            }
            Some(json!({"label": line.trim(), "value": port}))
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"text": format!("{ip} via {name} · TCP connect, 100 portas comuns, identificação leve de serviço.\n{}", output.text.trim()), "items": items, "ip": ip.to_string(), "truncated": output.truncated}),
    )
}

fn capture_command(name: &str) -> Vec<String> {
    // 42 bytes contain Ethernet + ARP headers only; no full packets, pcap, IP payload or credentials.
    args(&[
        "-n", "-p", "-l", "-e", "-tt", "-s", "42", "-c", "64", "-i", name, "arp",
    ])
}

fn valid_mac(text: &str) -> bool {
    text.len() == 17
        && text.split(':').count() == 6
        && text
            .split(':')
            .all(|part| part.len() == 2 && u8::from_str_radix(part, 16).is_ok())
}

fn parse_arp(text: &str) -> Vec<Value> {
    let mut pairs: BTreeMap<(String, Ipv4Addr), u32> = BTreeMap::new();
    for line in text
        .lines()
        .filter(|line| line.contains("ARP") || line.contains("ARP,"))
    {
        let words = line.split_whitespace().collect::<Vec<_>>();
        let source = words
            .iter()
            .position(|word| *word == ">")
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| words.get(i))
            .copied();
        let pair = if let Some(i) = words.iter().position(|word| *word == "is-at") {
            i.checked_sub(1)
                .and_then(|prev| words.get(prev).zip(words.get(i + 1)))
                .map(|(ip, mac)| (*mac, *ip))
        } else {
            words
                .iter()
                .position(|word| *word == "tell")
                .and_then(|i| words.get(i + 1))
                .and_then(|ip| source.map(|mac| (mac, *ip)))
        };
        if let Some((mac, address)) = pair {
            let mac = mac.trim_matches(',').to_ascii_lowercase();
            if let Ok(ip) = address.trim_matches(',').parse::<Ipv4Addr>() {
                if valid_mac(&mac) && !ip.is_unspecified() {
                    *pairs.entry((mac, ip)).or_default() += 1;
                }
            }
        }
    }
    pairs.into_iter().map(|((mac, ip), count)| json!({"label": format!("{ip} · {mac} · {count} ARP"), "value": mac, "ip": ip.to_string(), "mac": mac, "count": count})).collect()
}

fn capture(payload: &Value) -> Result<Value, String> {
    let name = iface(payload)?;
    if read_local(&format!("/sys/class/net/{name}/type")) != "1" {
        return Err(
            "A captura de cabeçalhos ARP exige uma interface Ethernet (ARPHRD_ETHER).".into(),
        );
    }
    let mut parameters = args(&[
        "-n",
        &tool("timeout")?,
        "--signal=TERM",
        "--kill-after=1",
        "10s",
        &tool("tcpdump")?,
    ]);
    parameters.extend(capture_command(name));
    let output = run(&tool("sudo")?, &parameters, 10)?;
    if !output.success && !output.timed_out {
        return checked(output).map(|_| unreachable!());
    }
    let items = parse_arp(&output.text);
    Ok(
        json!({"text": format!("{} par(es) MAC/IPv4 observado(s) em {name}. Apenas cabeçalhos ARP; limite 10 s ou 64 quadros. Ausência de ARP não prova rede vazia. Nenhum pacote salvo.", items.len()), "items": items, "truncated": output.truncated}),
    )
}

fn read_json(path: &str) -> Result<Value, String> {
    let file = File::open(path).map_err(|e| format!("Estado indisponível em {path}: {e}"))?;
    let mut content = String::new();
    file.take((OUTPUT_LIMIT + 1) as u64)
        .read_to_string(&mut content)
        .map_err(|e| format!("Falha ao ler estado: {e}"))?;
    if content.len() > OUTPUT_LIMIT {
        return Err("Arquivo de estado excede o limite de 512 KiB.".into());
    }
    serde_json::from_str(&content).map_err(|_| format!("JSON inválido em {path}."))
}

fn read_local(path: &str) -> String {
    let mut value = String::new();
    if let Ok(file) = File::open(path) {
        let _ = file.take(512).read_to_string(&mut value);
    }
    value.trim().to_owned()
}

fn auth_evidence(
    observed: &Value,
    carrier: &str,
    changes: &str,
    ifindex: &str,
    mac: &str,
    now: f64,
) -> Value {
    let updated = observed
        .get("updated_at")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let fresh = now >= updated && now - updated < 6.0;
    let current = fresh
        && carrier == "1"
        && !mac.is_empty()
        && !ifindex.is_empty()
        && !changes.is_empty()
        && observed.get("carrier").and_then(Value::as_str) == Some(carrier)
        && observed.get("carrier_changes").and_then(Value::as_str) == Some(changes)
        && observed.get("ifindex").and_then(Value::as_str) == Some(ifindex)
        && observed.get("mac").and_then(Value::as_str) == Some(mac);
    let has = |name: &str| {
        current
            && observed
                .get("events")
                .and_then(Value::as_array)
                .is_some_and(|events| events.iter().any(|event| event.as_str() == Some(name)))
    };
    let dot1x = if has("eap_tls") {
        "EAP-TLS"
    } else if has("eap_success") {
        "EAP OK"
    } else if has("eap_request") || has("eapol") {
        "EAPOL"
    } else {
        ""
    };
    let macsec = if has("macsec_frame") {
        "QUADRO"
    } else if has("mka") {
        "MKA VISTO"
    } else {
        ""
    };
    let fallback = if carrier != "1" {
        "SEM LINK"
    } else if !current {
        "OBSERVADOR OFF / DESATUALIZADO"
    } else {
        "ESCUTANDO; SEM EVIDÊNCIA"
    };
    json!({"text": "Evidências locais de 802.1X/MACsec na eth1. Ausência de eventos não comprova ausência de proteção.",
        "items": [{"label": format!("802.1X / EAP · {}", if dot1x.is_empty() { fallback } else { dot1x }), "value": "dot1x"},
                  {"label": format!("MACsec · {}", if macsec.is_empty() { fallback } else { macsec }), "value": "macsec"}],
        "dot1x": !dot1x.is_empty(), "macsec": !macsec.is_empty(), "current": current,
        "dot1x_evidence": if dot1x.is_empty() { fallback } else { dot1x }, "macsec_evidence": if macsec.is_empty() { fallback } else { macsec }})
}

fn auth(payload: &Value) -> Result<Value, String> {
    let name = iface(payload)?;
    let path = format!("/run/netberry/auth-{name}.json");
    let observed = match read_json(&path).or_else(|_| read_json(AUTH_STATE)) {
        Ok(v) => v,
        Err(e) => {
            return Ok(result(
                format!("{e}\nObservador indisponível. Configure o serviço netberry-auth@{name}."),
                vec![],
            ))
        }
    };
    let base = format!("/sys/class/net/{name}");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    Ok(auth_evidence(
        &observed,
        &read_local(&format!("{base}/carrier")),
        &read_local(&format!("{base}/carrier_changes")),
        &read_local(&format!("{base}/ifindex")),
        &read_local(&format!("{base}/address")),
        now,
    ))
}

fn helpers() -> Value {
    let entries = [
        ("Captura MAC v1", "/usr/local/sbin/red-team-ops-mac-capture"),
        ("Aplicar MAC v1", "/usr/local/sbin/red-team-ops-mac-apply"),
        ("Mapa v1", "/usr/local/sbin/red-team-ops-network-map"),
        (
            "Controle de rede v1",
            "/usr/local/sbin/red-team-ops-network-control",
        ),
        ("IPv4 eth1 v1", "/usr/local/sbin/red-team-ops-eth1-ip"),
        ("Wi-Fi v1", "/usr/local/sbin/red-team-ops-wifi"),
        ("Domínios v1", "/usr/local/sbin/red-team-ops-domains"),
        ("Responder v1", RESPONDER_CONTROL),
        ("Observador 802.1X/MACsec", AUTH_CONTROL),
    ];
    let mut items = entries.iter().map(|(name, path)| json!({"label": format!("{name} · {}", if executable(path) { "disponível" } else { "ausente/sem execução" }), "value": path, "available": executable(path)})).collect::<Vec<_>>();
    for (name, path) in [
        ("Estado Responder", "/run/red-team-ops/responder.json"),
        ("Estado observador", AUTH_STATE),
        ("Estado mapa v1", "/run/red-team-ops/network-map.json"),
    ] {
        let state = match read_json(path) {
            Ok(_) => "JSON legível (não comprova serviço ativo)".to_owned(),
            Err(error) => error,
        };
        items.push(json!({"label": format!("{name} · {state}"), "value": path}));
    }
    for name in ["ip", "nmap", "tcpdump", "sudo"] {
        items.push(json!({"label": format!("{name} · {}", tool(name).unwrap_or_else(|_| "ausente".into())), "value": name}));
    }
    result("Auxiliares existentes: presença e leitura de estado somente. Nenhum serviço iniciado, instalado ou modificado.".into(), items)
}

fn responder_status() -> Result<Value, String> {
    let status = run(
        "systemctl",
        &args(&[
            "show",
            "--value",
            "--property=ActiveState",
            "responder.service",
        ]),
        3,
    )
    .ok()
    .filter(|o| o.success)
    .map(|o| o.text.trim().to_owned())
    .unwrap_or("indisponível".into());
    let load = run(
        "systemctl",
        &args(&[
            "show",
            "--value",
            "--property=LoadState",
            "responder.service",
        ]),
        3,
    )
    .ok()
    .filter(|o| o.success)
    .map(|o| o.text.trim().to_owned())
    .unwrap_or_default();
    let original = read_json("/run/red-team-ops/responder.json").unwrap_or(Value::Null);
    let auto = !Path::new("/var/lib/red-team-ops/responder-manual-off").exists();
    let ready = original["ready"] == true;
    let label = if load == "not-found" || load.is_empty() {
        "INDISP."
    } else if status == "active" {
        "ATIVO"
    } else if !auto {
        "DESLIGADO"
    } else if original
        .get("error")
        .is_some_and(|e| e.as_str().is_some_and(|s| !s.is_empty()))
    {
        "ERRO"
    } else if status == "activating" || ready {
        "INICIANDO"
    } else {
        "AGUARDANDO"
    };
    let c = if load.is_empty() || load == "not-found" {
        Value::Null
    } else {
        counts()
    };
    let detail = format!(
        "{} Hashes (3dias) / {} Total",
        c["recent"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or("--".into()),
        c["total"]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or("--".into())
    );
    Ok(
        json!({"text":format!("Responder {label}\n{detail}\nModo {}\nControle v1 {}\n\nServiço e política são da instalação original.",if auto{"automático"}else{"manual"},if executable(RESPONDER_CONTROL){"disponível"}else{"ausente"}),"items":[],"state":label,"active":status=="active","auto_enabled":auto,"ready":ready,"counts":c,"detail":detail}),
    )
}

fn counts() -> Value {
    let statement="SELECT COUNT(*), COALESCE(SUM(CASE WHEN timestamp >= datetime('now','-3 days') AND timestamp < datetime('now') THEN 1 ELSE 0 END),0) FROM responder WHERE type NOT LIKE 'Cleartext%' AND (NULLIF(hash,'') IS NOT NULL OR NULLIF(fullhash,'') IS NOT NULL)";
    let result = (|| -> Result<Value, String> {
        let output = checked(run(
            &tool("sudo")?,
            &args(&[
                "-n",
                &tool("sqlite3")?,
                "-readonly",
                "/usr/share/responder/Responder.db",
                statement,
            ]),
            3,
        )?)?;
        let nums = output
            .text
            .trim()
            .split('|')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Contadores indisponíveis")?;
        if nums.len() != 2 {
            return Err("Contadores inválidos".into());
        }
        Ok(json!({"total":nums[0],"recent":nums[1]}))
    })();
    result.unwrap_or(Value::Null)
}

pub fn execute(action: &str, payload: &Value) -> Result<Value, String> {
    if !cfg!(target_os = "linux") {
        return Err("Esta ação requer Linux com as ferramentas/auxiliares configurados. O preview não executa ações de rede.".into());
    }
    if matches!(action, "capture" | "map" | "inspect") {
        CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    match action {
        "capture" => capture(payload),
        "map" => map(payload),
        "inspect" => inspect(payload),
        "helpers" => Ok(helpers()),
        "auth" => auth(payload),
        "auth_reset" => {
            let name = iface(payload)?;
            let layer = payload["layer"].as_str().ok_or("Camada ausente")?;
            if !["dot1x", "macsec"].contains(&layer) {
                return Err("Camada inválida".into());
            }
            if Path::new(&format!("/run/netberry/auth-{name}.json")).exists() {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                checked(run(
                    &tool("sudo")?,
                    &args(&[
                        "-n",
                        exe.to_str().ok_or("Executável inválido")?,
                        "--auth-reset",
                        layer,
                        name,
                    ]),
                    8,
                )?)?;
            } else {
                helper(AUTH_CONTROL, &["reset", layer], 8)?;
            }
            Ok(result(
                "Evidência reiniciada. Aguarde novos eventos; a proteção da rede não foi alterada."
                    .into(),
                vec![],
            ))
        }
        "responder_status" => responder_status(),
        "responder_on" | "responder_auto" => {
            helper(RESPONDER_CONTROL, &["manual-on"], 25)?;
            Ok(result("Modo permitido pelo auxiliar v1 ativado (manual-on). Disponibilidade e início dependem da configuração existente.".into(), vec![]))
        }
        "responder_off" | "responder_manual" => {
            helper(RESPONDER_CONTROL, &["manual-off"], 25)?;
            Ok(result(
                "Desativação manual solicitada ao auxiliar v1 (manual-off).".into(),
                vec![],
            ))
        }
        _ => Err(format!("Ação de ferramentas desconhecida: {action}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_boundaries_and_interface_scope() {
        let networks = [(
            "192.168.8.42".parse().unwrap(),
            Cidr::parse("192.168.8.42/24").unwrap(),
        )];
        assert_eq!(
            choose_scope(None, &networks).unwrap().text(),
            "192.168.8.0/24"
        );
        assert!(choose_scope(Some("192.168.9.0/24"), &networks).is_err());
        assert!(choose_scope(Some("192.168.8.0/23"), &networks).is_err());
        assert!(choose_scope(Some("192.168.8.255/32"), &networks).is_ok());
        for value in [
            "8.8.8.0/24",
            "127.0.0.0/24",
            "169.254.0.0/24",
            "172.15.255.0/24",
            "172.32.0.0/24",
            "192.168.0.0/16",
        ] {
            assert!(!Cidr::parse(value).unwrap().permitted(), "{value}");
        }
        for value in [
            "10.0.0.0/24",
            "172.16.0.0/24",
            "172.31.255.0/24",
            "192.168.255.0/24",
            "192.0.2.0/24",
            "198.51.100.0/24",
            "203.0.113.0/24",
        ] {
            assert!(Cidr::parse(value).unwrap().permitted(), "{value}");
        }
        assert!(Cidr::parse("1.2.3.4/33").is_err());
        assert_eq!(Cidr::parse("0.0.0.0/0").unwrap().network, 0);
    }

    #[test]
    fn wider_local_network_automatically_limits_to_local_24() {
        let networks = [(
            "10.9.4.27".parse().unwrap(),
            Cidr::parse("10.9.4.27/16").unwrap(),
        )];
        assert_eq!(choose_scope(None, &networks).unwrap().text(), "10.9.4.0/24");
        assert!(choose_scope(Some("10.9.8.0/24"), &networks).is_ok());
        assert!(choose_scope(Some("10.10.8.0/24"), &networks).is_err());
    }

    #[test]
    fn arp_parsing_retains_only_address_pairs() {
        let packet = "1000.00 00:11:22:33:44:55 > ff:ff:ff:ff:ff:ff, ethertype ARP (0x0806), length 42: Request who-has 192.168.1.1 tell 192.168.1.10, length 28\n1001.00 aa:bb:cc:dd:ee:ff > 00:11:22:33:44:55, ethertype ARP (0x0806), length 42: Reply 192.168.1.1 is-at aa:bb:cc:dd:ee:ff, length 28\nnot an ARP record\nsecret text\n";
        let rows = parse_arp(packet);
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .any(|row| row["ip"] == "192.168.1.10" && row["mac"] == "00:11:22:33:44:55"));
        assert!(!serde_json::to_string(&rows).unwrap().contains("secret"));
    }

    #[test]
    fn command_contracts_are_bounded_and_no_scripts_or_files() {
        let capture = capture_command("eth1");
        assert!(capture.windows(2).any(|w| w == ["-s", "42"]));
        assert!(capture.windows(2).any(|w| w == ["-c", "64"]));
        assert_eq!(capture.last().unwrap(), "arp");
        assert!(!capture
            .iter()
            .any(|s| ["-w", "-A", "-X", "-XX"].contains(&s.as_str())));
        let scan = inspect_command("eth1", "192.0.2.1".parse().unwrap());
        assert!(scan.iter().any(|s| s == "-sT"));
        assert!(scan.iter().any(|s| s == "--version-light"));
        assert!(!scan.iter().any(|s| s.contains("script") || s == "-A"));
        let map = map_command("eth1", Cidr::parse("192.0.2.0/24").unwrap());
        assert_eq!(map.last().unwrap(), "192.0.2.0/24");
        assert!(map.iter().any(|s| s == "-sn"));
    }

    #[test]
    fn stale_or_wrong_link_observer_cannot_claim_detection() {
        let observed = json!({"carrier": "1", "carrier_changes": "2", "ifindex": "5", "mac": "00:11:22:33:44:55", "updated_at": 100.0, "events": ["eap_tls", "mka"]});
        let current = auth_evidence(&observed, "1", "2", "5", "00:11:22:33:44:55", 101.0);
        assert_eq!(current["dot1x"], true);
        assert_eq!(current["macsec"], true);
        assert_eq!(
            auth_evidence(&observed, "1", "2", "5", "00:11:22:33:44:55", 107.0)["dot1x"],
            false
        );
        assert_eq!(
            auth_evidence(&observed, "1", "3", "5", "00:11:22:33:44:55", 101.0)["dot1x"],
            false
        );
        assert_eq!(
            auth_evidence(&observed, "0", "2", "5", "00:11:22:33:44:55", 101.0)["macsec"],
            false
        );
        assert_eq!(
            auth_evidence(&observed, "1", "2", "5", "00:11:22:33:44:55", 99.0)["current"],
            false
        );
    }

    #[test]
    fn output_memory_has_fixed_cap() {
        let mut bytes = vec![0; OUTPUT_LIMIT - 2];
        let mut truncated = false;
        append_output(&mut bytes, &[1, 2, 3], &mut truncated);
        assert_eq!(bytes.len(), OUTPUT_LIMIT);
        assert!(truncated);
    }
}
