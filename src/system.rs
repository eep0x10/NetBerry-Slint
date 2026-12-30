//! Local state and reversible administration, without a shell.
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
pub fn command(bin: &str, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new(bin)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{bin}: {e}"))?;
    let pipe = child.stdout.take().ok_or("Saída indisponível")?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut b = Vec::new();
        let _ = pipe.take(524288).read_to_end(&mut b);
        let _ = tx.send(String::from_utf8_lossy(&b).to_string());
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                return if s.success() {
                    rx.recv_timeout(Duration::from_millis(100))
                        .map_err(|_| "Saída indisponível".into())
                } else {
                    Err(format!(
                        "{bin}: operação recusada, confira permissões e configuração."
                    ))
                }
            }
            Ok(None) if start.elapsed() < Duration::from_secs(6) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{bin}: tempo limite"));
            }
        }
    }
}
fn domain_file() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .map(|p| p.join("netberry/domains"))
}
pub fn domain_names() -> Vec<String> {
    let raw = std::env::var("NETBERRY_DOMAINS")
        .or_else(|_| std::env::var("NETBERRY_DOMAIN"))
        .unwrap_or_else(|_| {
            domain_file()
                .and_then(|p| fs::read_to_string(p).ok())
                .unwrap_or_default()
        });
    raw.split([',', '\n'])
        .map(str::trim)
        .filter(|n| valid_domain(n))
        .take(12)
        .map(String::from)
        .collect()
}
pub fn save_domains(names: &[String]) -> Result<(), String> {
    if names.len() > 12 || !names.iter().all(|n| valid_domain(n)) {
        return Err("Domínios inválidos".into());
    }
    let p = domain_file().ok_or("Diretório pessoal indisponível")?;
    fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    let mut file = options.open(p).map_err(|e| e.to_string())?;
    file.write_all(names.join("\n").as_bytes())
        .map_err(|e| e.to_string())
}
pub fn valid_domain(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && s.split('.').all(|a| {
            !a.is_empty()
                && a.len() <= 63
                && !a.starts_with('-')
                && !a.ends_with('-')
                && a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
fn port_rows(text: &str, proto: &str) -> Vec<(u16, String, String)> {
    let mut out = Vec::new();
    for l in text.lines().skip(1) {
        let f: Vec<_> = l.split_whitespace().collect();
        if f.len() < 4 {
            continue;
        }
        if proto == "TCP" && f[3] != "0A" {
            continue;
        }
        if let Some((_, p)) = f[1].rsplit_once(':') {
            if let Ok(port) = u16::from_str_radix(p, 16) {
                out.push((
                    port,
                    proto.into(),
                    match port {
                        22 => "SSH",
                        53 => "DNS",
                        80 => "HTTP",
                        443 => "HTTPS",
                        5353 => "mDNS",
                        _ => "Serviço local",
                    }
                    .into(),
                ));
            }
        }
    }
    out
}
pub fn ports() -> Value {
    let mut rows = Vec::new();
    for (path, proto) in [
        ("/proc/net/tcp", "TCP"),
        ("/proc/net/tcp6", "TCP"),
        ("/proc/net/udp", "UDP"),
        ("/proc/net/udp6", "UDP"),
    ] {
        rows.extend(port_rows(
            &fs::read_to_string(path).unwrap_or_default(),
            proto,
        ));
    }
    rows.sort();
    rows.dedup();
    let items:Vec<_>=rows.iter().map(|(port,proto,name)|json!({"label":format!("{proto}  {port}  {name}  ESCUTA"),"value":format!("{proto}/{port}"),"port":port,"protocol":proto,"name":name})).collect();
    json!({"text":format!("PROTOCOLO | PORTA | SERVIÇO\n{}",items.iter().filter_map(|i|i["label"].as_str()).collect::<Vec<_>>().join("\n")),"items":items})
}
fn output(bin: &str, args: &[&str]) -> String {
    command(bin, args)
        .unwrap_or_else(|_| "N/D".into())
        .trim()
        .into()
}
fn policy_state(policy: &Value, link_up: bool, online: bool, ssh: bool) -> &'static str {
    let iface = policy["interface"].as_str().unwrap_or("");
    let valid = !iface.is_empty()
        && iface.len() <= 15
        && iface
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        && ["enabled", "wifi_up", "ready"]
            .iter()
            .all(|k| policy[k].is_boolean())
        && policy["updated_at"].as_f64().is_some_and(f64::is_finite);
    if !valid {
        "SEM POLÍTICA"
    } else if policy["wifi_up"] != true || !link_up {
        "SEM WI-FI"
    } else if policy["enabled"] != true || policy["ready"] != true {
        "BLOQUEADO"
    } else if !online {
        "SEM TAILSCALE"
    } else if !ssh {
        "SEM SSH"
    } else {
        "CONECTADO"
    }
}
pub fn remote() -> Value {
    let ts: Value =
        serde_json::from_str(&output("tailscale", &["status", "--json", "--peers=false"]))
            .unwrap_or(json!({}));
    let policy: Value = fs::read_to_string("/run/tailscale-wifi/status.json")
        .ok()
        .and_then(|x| serde_json::from_str(&x).ok())
        .unwrap_or(json!({}));
    let ip = ts["Self"]["TailscaleIPs"]
        .as_array()
        .and_then(|v| {
            v.iter()
                .filter_map(Value::as_str)
                .find(|s| s.parse::<Ipv4Addr>().is_ok())
        })
        .unwrap_or("N/D");
    let dns = ts["Self"]["DNSName"]
        .as_str()
        .unwrap_or("N/D")
        .trim_end_matches('.');
    let state = ts["BackendState"].as_str().unwrap_or("N/D");
    let ssh = output("systemctl", &["is-active", "ssh.service"]);
    let transport = policy["interface"].as_str().unwrap_or("N/D");
    let link_up = if transport != "N/D"
        && transport.len() <= 15
        && transport
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
    {
        fs::read_to_string(format!("/sys/class/net/{transport}/operstate"))
            .is_ok_and(|s| s.trim() == "up")
            && command("ip", &["-o", "-4", "address", "show", "dev", transport])
                .is_ok_and(|s| s.contains(" inet "))
    } else {
        false
    };
    let daemon = output(
        "systemctl",
        &[
            "show",
            "--value",
            "--property=ActiveState",
            "tailscaled.service",
        ],
    ) == "active";
    let online = daemon && state == "Running" && ts["Self"]["Online"] == true && ip != "N/D";
    let status = policy_state(&policy, link_up, online, ssh == "active");
    let allowed = if policy["ready"].is_boolean() {
        Some(status == "CONECTADO")
    } else {
        None
    };
    let user = std::env::var("NETBERRY_SSH_USER")
        .unwrap_or_else(|_| std::env::var("USER").unwrap_or_else(|_| "pi".into()));
    let user = if user
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        user
    } else {
        "pi".into()
    };
    let cmd = if dns != "N/D" {
        format!("ssh {user}@{dns}")
    } else {
        format!("ssh {user}@{ip}")
    };
    json!({"text":format!("Tailscale   {state}\nOpenSSH   {ssh}\nMagicDNS   {dns}\nIP   {ip}\nTransporte   {transport}\nPolítica Wi-Fi   {}\n\n{cmd}\nssh {user}@{ip}\n\nEstado local, sem teste de conexão remota.",allowed.map(|x|if x{"permitida"}else{"bloqueada"}).unwrap_or("não instalada")),"state":status,"ip":ip,"command":cmd,"fallback":format!("ssh {user}@{ip}"),"policy":allowed})
}
pub fn domains(names: &[String], iface: &str) -> Value {
    let mut names = names.to_vec();
    if let Ok(search) = command("nmcli", &["-g", "IP4.DOMAIN", "device", "show", iface]) {
        for n in search.split(['\n', ',', ' ']) {
            if valid_domain(n) && !names.iter().any(|s| s == n) {
                names.push(n.into());
            }
        }
    }
    names.sort();
    names.dedup();
    let mut items = Vec::new();
    for n in names.iter().take(12) {
        if !valid_domain(n) {
            continue;
        }
        let local =
            command("ip", &["-o", "-4", "address", "show", "dev", iface]).unwrap_or_default();
        let f: Vec<_> = local.split_whitespace().collect();
        let local = f
            .windows(2)
            .find(|w| w[0] == "inet")
            .and_then(|w| w[1].split('/').next())
            .unwrap_or("");
        let servers =
            command("nmcli", &["-g", "IP4.DNS", "device", "show", iface]).unwrap_or_default();
        let server = servers
            .lines()
            .find(|l| l.parse::<Ipv4Addr>().is_ok())
            .unwrap_or("");
        let answer = if !local.is_empty() && !server.is_empty() {
            command(
                "dig",
                &[
                    "+short",
                    "+time=1",
                    "+tries=1",
                    "-b",
                    local,
                    &format!("@{server}"),
                    n,
                    "A",
                ],
            )
            .unwrap_or_default()
        } else {
            String::new()
        };
        let addresses: Vec<String> = answer
            .lines()
            .filter_map(|l| l.split_whitespace().next())
            .filter(|s| s.parse::<Ipv4Addr>().is_ok())
            .map(String::from)
            .take(8)
            .collect();
        let mut route = String::new();
        for ip in &addresses {
            if let Ok(r) = command("ip", &["-4", "route", "get", ip, "from", local]) {
                let f: Vec<_> = r.split_whitespace().collect();
                route = f
                    .windows(2)
                    .find(|w| w[0] == "dev")
                    .map(|w| w[1].into())
                    .unwrap_or_default();
                if route == iface {
                    break;
                }
            }
        }
        let good = !addresses.is_empty() && route == iface;
        let status = if good {
            "UP"
        } else if addresses.is_empty() {
            "SEM DNS"
        } else {
            "OUTRA ROTA"
        };
        items.push(json!({"label":format!("{n}  {status}"),"value":n,"up":good,"route":route,"ip":addresses.first(),"status":status}));
    }
    let text = if items.is_empty() {
        "Nenhum domínio configurado.\nAdicione nomes que você administra.".into()
    } else {
        items
            .iter()
            .map(|v| {
                format!(
                    "{} · via {}",
                    v["label"].as_str().unwrap_or(""),
                    v["route"].as_str().unwrap_or("—")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    json!({"text":text,"items":items})
}
pub fn network_toggle(key: &str, enabled: bool, iface: &str) -> Result<Value, String> {
    if key == "tailscale" {
        command(
            "systemctl",
            &[
                if enabled { "enable" } else { "disable" },
                "--now",
                "tailscaled.service",
            ],
        )?;
    } else if key == "eth" {
        let id = command(
            "nmcli",
            &["-g", "GENERAL.CON-UUID", "device", "show", iface],
        )?;
        let mut id = id.trim().to_owned();
        if id.is_empty() || id == "--" {
            let all = command("nmcli", &["-g", "UUID", "connection", "show"])?;
            let mut matches = Vec::new();
            for uuid in all.lines().take(64) {
                if command(
                    "nmcli",
                    &[
                        "-g",
                        "connection.interface-name",
                        "connection",
                        "show",
                        "uuid",
                        uuid,
                    ],
                )
                .is_ok_and(|s| s.trim() == iface)
                {
                    matches.push(uuid.to_string());
                }
            }
            if matches.len() != 1 {
                return Err("Não há perfil único do cabo. Escolha o perfil no editor IPv4.".into());
            }
            id = matches.remove(0);
        }
        let id = id.as_str();
        let old = command(
            "nmcli",
            &[
                "-g",
                "connection.autoconnect",
                "connection",
                "show",
                "uuid",
                id,
            ],
        )?;
        command(
            "nmcli",
            &[
                "connection",
                "modify",
                "uuid",
                id,
                "connection.autoconnect",
                if enabled { "yes" } else { "no" },
            ],
        )?;
        let activation = if enabled {
            command(
                "nmcli",
                &[
                    "--wait",
                    "5",
                    "connection",
                    "up",
                    "uuid",
                    id,
                    "ifname",
                    iface,
                ],
            )
        } else {
            command("nmcli", &["--wait", "5", "device", "disconnect", iface])
        };
        if let Err(e) = activation {
            let _ = command(
                "nmcli",
                &[
                    "connection",
                    "modify",
                    "uuid",
                    id,
                    "connection.autoconnect",
                    old.trim(),
                ],
            );
            return Err(format!("{e} Autoconexão anterior restaurada."));
        }
    } else {
        return Err("Serviço desconhecido".into());
    }
    Ok(json!({"text":"Configuração persistente aplicada. Confira a próxima leitura."}))
}
pub fn execute(action: &str, p: &Value) -> Result<Value, String> {
    let iface = p["iface"].as_str().unwrap_or("eth1");
    if iface.is_empty()
        || iface.len() > 15
        || !iface
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    {
        return Err("Interface inválida".into());
    }
    match action {
        "ports" => Ok(ports()),
        "remote" => Ok(remote()),
        "domains" => Ok(domains(
            &p["domains"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
            iface,
        )),
        "toggle" => network_toggle(
            p["key"].as_str().unwrap_or(""),
            p["enabled"].as_bool().unwrap_or(false),
            iface,
        ),
        _ => Err("Operação desconhecida".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn domain_input() {
        assert!(valid_domain("example.invalid"));
        for x in ["", "-host", "x..y", "x\nbad", "@x", "a".repeat(64).as_str()] {
            assert!(!valid_domain(x))
        }
    }
    #[test]
    fn ports_tcp_udp() {
        let t = "head\n0: 00000000:0016 00000000:0000 0A\n1: 00000000:0035 00000000:0000 07";
        assert_eq!(port_rows(t, "TCP").len(), 1);
        assert_eq!(port_rows(t, "UDP").len(), 2);
    }
}

fn hostname_valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn original_hostname_file() -> Option<std::path::PathBuf> {
    domain_file().map(|p| p.with_file_name("original-hostname"))
}
pub fn apply_identity(p: &Value) -> Result<Value, String> {
    let iface = p["iface"].as_str().unwrap_or("eth1");
    let mac = p["mac"].as_str().unwrap_or("");
    let hostname = p["hostname"].as_str().unwrap_or("");
    if !crate::network::valid_mac(mac) {
        return Err("MAC inválido".into());
    }
    if !hostname.is_empty() && !hostname_valid(hostname) {
        return Err("Hostname inválido (rótulo ASCII de até 63 caracteres).".into());
    }
    let before = fs::read_to_string("/proc/sys/kernel/hostname")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if !hostname.is_empty() && hostname != before {
        let path = original_hostname_file().ok_or("Diretório pessoal indisponível")?;
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            let mut o = fs::OpenOptions::new();
            o.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                o.mode(0o600);
            }
            use std::io::Write;
            let mut f = o.open(path).map_err(|e| e.to_string())?;
            f.write_all(before.as_bytes()).map_err(|e| e.to_string())?;
        }
        command("hostnamectl", &["set-hostname", hostname])?;
    }
    match crate::network::change_mac(iface, mac) {
        Ok(note) => {
            if !hostname.is_empty() {
                let _ = remember_identity(mac, hostname);
            }
            Ok(
                json!({"text":format!("{note}{}",if hostname.is_empty(){String::new()}else{format!("\nHostname configurado: {hostname}")})}),
            )
        }
        Err(error) => {
            if !hostname.is_empty() && hostname != before {
                let restored = command("hostnamectl", &["set-hostname", &before]).is_ok();
                return Err(format!(
                    "{error}\nRestauração de hostname anterior: {restored}"
                ));
            }
            Err(error)
        }
    }
}
pub fn restore_identity(p: &Value) -> Result<Value, String> {
    let iface = p["iface"].as_str().unwrap_or("eth1");
    let note = crate::network::reset_mac(iface)?;
    let original = original_hostname_file()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    if !original.is_empty() {
        command("hostnamectl", &["set-hostname", original.trim()])
            .map_err(|e| format!("{note}\nFalha ao restaurar hostname: {e}"))?;
    }
    Ok(
        json!({"text":format!("{note}\nRestauração de hostname aplicada quando havia registro local.")}),
    )
}
#[cfg(test)]
mod identity_tests {
    use super::*;
    #[test]
    fn hostname_validation() {
        assert!(hostname_valid("pi-lab"));
        for n in ["-x", "x.", "x y", "x;cmd", "", "x\nbad"] {
            assert!(!hostname_valid(n))
        }
    }
}

pub fn known_hostname(mac: &str) -> String {
    let Some(path) = domain_file().map(|p| p.with_file_name("identities.json")) else {
        return String::new();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| {
            v[mac.to_ascii_lowercase()]
                .as_str()
                .filter(|s| hostname_valid(s))
                .map(String::from)
        })
        .unwrap_or_default()
}
fn remember_identity(mac: &str, hostname: &str) -> Result<(), String> {
    if !crate::network::valid_mac(mac) || !hostname_valid(hostname) {
        return Err("Identidade inválida".into());
    }
    let path = domain_file()
        .ok_or("Diretório pessoal indisponível")?
        .with_file_name("identities.json");
    let mut value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(&s).ok())
        .unwrap_or_default();
    if value.len() >= 512 && !value.contains_key(&mac.to_ascii_lowercase()) {
        return Err("Limite de associações locais atingido".into());
    }
    value.insert(mac.to_ascii_lowercase(), json!(hostname));
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    use std::io::Write;
    let mut file = o.open(path).map_err(|e| e.to_string())?;
    file.write_all(serde_json::to_string(&value).unwrap().as_bytes())
        .map_err(|e| e.to_string())
}

pub fn copy_command(value: &str) -> Result<Value, String> {
    if value.len() > 512 || value.contains('\n') || !value.starts_with("ssh ") {
        return Err("Comando SSH indisponível".into());
    }
    use std::io::Write;
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("xclip: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("Entrada indisponível")?
        .write_all(value.as_bytes())
        .map_err(|e| e.to_string())?;
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                return if s.success() {
                    Ok(json!({"text":"Comando SSH copiado para a área de transferência local."}))
                } else {
                    Err("Área de transferência indisponível".into())
                }
            }
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Tempo limite de xclip".into());
            }
        }
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    #[test]
    fn original_schema() {
        let p =
            json!({"interface":"wlan0","enabled":true,"wifi_up":true,"ready":true,"updated_at":1.});
        assert_eq!(policy_state(&p, true, true, true), "CONECTADO");
        assert_eq!(policy_state(&p, false, true, true), "SEM WI-FI");
        assert_eq!(policy_state(&p, true, false, true), "SEM TAILSCALE");
        assert_eq!(policy_state(&p, true, true, false), "SEM SSH");
        assert_eq!(
            policy_state(&json!({"allowed":true}), true, true, true),
            "SEM POLÍTICA"
        );
    }
}
