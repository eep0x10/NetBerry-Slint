//! NetworkManager configuration. No shell, privilege escalation or stored Wi-Fi secrets.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

type Settings = BTreeMap<String, String>;
const FIELDS: &[&str] = &[
    "ipv4.method",
    "ipv4.addresses",
    "ipv4.gateway",
    "ipv4.dns",
    "ipv4.ignore-auto-dns",
    "ipv4.ignore-auto-routes",
    "ipv4.routes",
    "ipv4.dns-search",
];
const CAP: usize = 256 * 1024;
static MUTATION: Mutex<()> = Mutex::new(());
static BACKUPS: OnceLock<Mutex<BTreeMap<String, Settings>>> = OnceLock::new();

struct Output {
    ok: bool,
    out: String,
}

fn collect(mut stream: impl Read) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0; 4096];
    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        let available = CAP.saturating_sub(out.len());
        out.extend_from_slice(&chunk[..n.min(available)]);
    }
    out
}

fn nm(args: &[String], secret: Option<&str>, seconds: u64) -> Result<Output, String> {
    if !cfg!(target_os = "linux") {
        return Err("Configuração disponível no Linux com NetworkManager.".into());
    }
    let mut child = Command::new("/usr/bin/nmcli")
        .args(args)
        .env("LC_ALL", "C")
        .stdin(if secret.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Não foi possível iniciar /usr/bin/nmcli.".to_string())?;
    let stdout = child.stdout.take().ok_or("Saída do nmcli indisponível")?;
    let stderr = child.stderr.take().ok_or("Saída do nmcli indisponível")?;
    let out = thread::spawn(move || collect(stdout));
    let err = thread::spawn(move || collect(stderr));
    if let Some(secret) = secret {
        if let Some(mut input) = child.stdin.take() {
            if input.write_all(secret.as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out.join();
                let _ = err.join();
                return Err("Não foi possível fornecer a credencial ao NetworkManager.".into());
            }
        }
    }
    let until = Instant::now() + Duration::from_secs(seconds);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("Tempo esgotado ao aguardar NetworkManager.");
            }
        }
    };
    let bytes = out.join().unwrap_or_default();
    let _ = err.join(); // nmcli errors may contain credentials; never surface them.
    let status = status.map_err(str::to_string)?;
    if bytes.len() >= CAP {
        return Err("Resposta do NetworkManager excedeu o limite de saída.".into());
    }
    Ok(Output {
        ok: status.success(),
        out: String::from_utf8_lossy(&bytes)
            .trim_end_matches(['\r', '\n'])
            .to_string(),
    })
}

fn call(args: &[&str]) -> Result<String, String> {
    let result = nm(
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        None,
        12,
    )?;
    if result.ok {
        Ok(result.out)
    } else {
        Err("NetworkManager recusou a operação. Confira o perfil e as permissões da sessão.".into())
    }
}

fn param<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or("")
}
fn iface(p: &Value, wifi: bool) -> Result<String, String> {
    let raw = param(p, "iface");
    let value = if raw.is_empty() {
        if wifi {
            "wlan0"
        } else {
            "eth1"
        }
    } else {
        raw
    };
    if value.len() > 15
        || value.starts_with('-')
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
    {
        return Err("Interface de rede inválida.".into());
    }
    Ok(value.into())
}

fn valid_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

// nmcli -t escapes both separators and backslashes. Never split raw ':' fields.
fn fields(line: &str) -> Vec<String> {
    let mut result = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        if escaped {
            result.last_mut().unwrap().push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ':' {
            result.push(String::new());
        } else {
            result.last_mut().unwrap().push(c);
        }
    }
    if escaped {
        result.last_mut().unwrap().push('\\');
    }
    result
}

fn property(uuid: &str, name: &str) -> Result<String, String> {
    call(&[
        "--escape",
        "no",
        "-g",
        name,
        "connection",
        "show",
        "uuid",
        uuid,
    ])
}

fn active_uuid(iface: &str) -> Result<String, String> {
    let value = call(&["-g", "GENERAL.CON-UUID", "device", "show", iface])?;
    Ok(if valid_uuid(value.trim()) {
        value.trim().into()
    } else {
        String::new()
    })
}

fn profile(iface: &str) -> Result<String, String> {
    let active = active_uuid(iface)?;
    if !active.is_empty() {
        let bound = property(&active, "connection.interface-name")?;
        if bound.is_empty() || bound == iface {
            return Ok(active);
        }
        return Err("Perfil ativo vinculado a outra interface.".into());
    }
    let list = call(&["-t", "-f", "UUID", "connection", "show"])?;
    let mut candidates = Vec::new();
    for id in list.lines().filter(|s| valid_uuid(s)) {
        if property(id, "connection.interface-name")? == iface {
            candidates.push(id.to_string());
        }
    }
    if candidates.len() == 1 {
        Ok(candidates.remove(0))
    } else {
        Err("Sem perfil único para esta interface. Ative o perfil desejado no editor do NetworkManager.".into())
    }
}

fn settings(uuid: &str) -> Result<Settings, String> {
    FIELDS
        .iter()
        .map(|key| Ok((key.to_string(), property(uuid, key)?)))
        .collect()
}
fn get<'a>(s: &'a Settings, key: &str) -> &'a str {
    s.get(key).map(String::as_str).unwrap_or("")
}
fn put(s: &mut Settings, key: &str, value: impl Into<String>) {
    s.insert(key.into(), value.into());
}

fn address(raw: &str, dns: bool) -> Result<Ipv4Addr, String> {
    let ip: Ipv4Addr = raw
        .parse()
        .map_err(|_| "Endereço IPv4 inválido.".to_string())?;
    let o = ip.octets();
    if ip.is_unspecified()
        || ip.is_multicast()
        || o[0] >= 240
        || (!dns && (ip.is_loopback() || ip.is_link_local() || o[0] == 0))
    {
        return Err("Endereço IPv4 não permitido neste campo.".into());
    }
    Ok(ip)
}

fn prefix(raw: &str) -> Result<u8, String> {
    let raw = raw.trim();
    let result = if raw.contains('.') {
        let mask: Ipv4Addr = raw
            .parse()
            .map_err(|_| "Máscara IPv4 inválida.".to_string())?;
        let value = u32::from(mask);
        let n = value.leading_ones() as u8;
        let expected = if n == 0 { 0 } else { u32::MAX << (32 - n) };
        if value != expected {
            return Err("A máscara deve ter bits contíguos.".into());
        }
        n
    } else {
        raw.parse::<u8>()
            .map_err(|_| "Prefixo IPv4 inválido.".to_string())?
    };
    if !(1..=32).contains(&result) {
        return Err("Use prefixo IPv4 de 1 a 32.".into());
    }
    Ok(result)
}

fn cidr(raw: &str, supplied_prefix: &str) -> Result<(Ipv4Addr, u8), String> {
    let (host, embedded) = raw.trim().split_once('/').unwrap_or((raw.trim(), ""));
    let ip = address(host, false)?;
    let n = prefix(if embedded.is_empty() {
        supplied_prefix
    } else {
        embedded
    })?;
    if !embedded.is_empty() && !supplied_prefix.trim().is_empty() && n != prefix(supplied_prefix)? {
        return Err("Máscara e prefixo informado no IP não correspondem.".into());
    }
    let bits = u32::from(ip);
    let mask = u32::MAX << (32 - n);
    if n <= 30 && (bits & !mask == 0 || bits & !mask == !mask) {
        return Err("Use endereço de host; rede e broadcast não são válidos.".into());
    }
    Ok((ip, n))
}

fn validate_gateway(raw: &str, ip: Ipv4Addr, n: u8) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    let gw = address(raw.trim(), false)?;
    let mask = u32::MAX << (32 - n);
    let bits = u32::from(gw);
    if gw == ip
        || bits & mask != u32::from(ip) & mask
        || (n <= 30 && (bits & !mask == 0 || bits & !mask == !mask))
    {
        return Err("Gateway deve ser outro host da mesma sub-rede.".into());
    }
    Ok(gw.to_string())
}

fn dns(raw: &str) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    let mut values = Vec::new();
    for part in raw.split(',') {
        let value = address(part.trim(), true)?.to_string();
        if !values.contains(&value) {
            values.push(value);
        }
    }
    if raw.split(',').count() > 8 {
        return Err("Informe no máximo oito servidores DNS.".into());
    }
    Ok(values.join(","))
}

fn original(old: &Settings) -> Settings {
    let mut result = old.clone();
    put(&mut result, "ipv4.method", "auto");
    for k in ["ipv4.addresses", "ipv4.gateway", "ipv4.dns"] {
        put(&mut result, k, "");
    }
    for k in ["ipv4.ignore-auto-routes", "ipv4.ignore-auto-dns"] {
        put(&mut result, k, "no");
    }
    result
}

fn plan(old: &Settings, p: &Value) -> Result<Settings, String> {
    let method = param(p, "method");
    if method == "auto" && p["manual_overrides"] == true {
        let mut desired = old.clone();
        let fields = p["changed_fields"]
            .as_array()
            .ok_or("Campos modificados ausentes")?;
        let (ip, n) = cidr(param(p, "ip"), param(p, "prefix"))?;
        for field in fields.iter().filter_map(Value::as_str) {
            match field {
                "gateway" => {
                    let gw = validate_gateway(param(p, "gateway"), ip, n)?;
                    put(&mut desired, "ipv4.gateway", gw);
                }
                "dns" => {
                    let value = dns(param(p, "dns"))?;
                    put(
                        &mut desired,
                        "ipv4.ignore-auto-dns",
                        if value.is_empty() { "no" } else { "yes" },
                    );
                    put(&mut desired, "ipv4.dns", value);
                }
                _ => return Err("Campo incompatível com DHCP preservado".into()),
            }
        }
        return Ok(desired);
    }
    if method == "dhcp" || method == "auto" {
        return Ok(original(old));
    }
    if method != "manual" {
        return Err("Escolha método manual ou dhcp.".into());
    }
    let n = p
        .get("prefix")
        .and_then(Value::as_u64)
        .map(|v| v.to_string())
        .unwrap_or_else(|| param(p, "prefix").to_string());
    let (ip, n) = cidr(param(p, "ip"), &n)?;
    let mut result = old.clone();
    put(&mut result, "ipv4.method", "manual");
    put(&mut result, "ipv4.addresses", format!("{ip}/{n}"));
    put(
        &mut result,
        "ipv4.gateway",
        validate_gateway(param(p, "gateway"), ip, n)?,
    );
    put(&mut result, "ipv4.dns", dns(param(p, "dns"))?);
    // Route, search-domain, metric, policy-routing and auto-ignore policies are preserved.
    Ok(result)
}

fn address_values(raw: &str) -> Value {
    let (ip, n) = raw
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .split_once('/')
        .unwrap_or(("", ""));
    let n = n.parse::<u8>().ok().filter(|n| *n <= 32);
    let mask = n
        .map(|n| Ipv4Addr::from(if n == 0 { 0 } else { u32::MAX << (32 - n) }).to_string())
        .unwrap_or_default();
    json!({"ip": ip, "prefix": n.map(|n| n.to_string()).unwrap_or_default(), "mask": mask})
}

fn device_property(iface: &str, name: &str) -> Result<String, String> {
    call(&["--escape", "no", "-g", name, "device", "show", iface])
}

fn lease(iface: &str) -> Result<Value, String> {
    let raw = device_property(iface, "DHCP4.OPTION")?;
    let mut opts = BTreeMap::new();
    for line in raw.lines().flat_map(|l| l.split('|')) {
        if let Some((k, v)) = line.trim().split_once(" = ") {
            opts.insert(k.trim(), v.trim());
        }
    }
    let mask = opts.get("subnet_mask").copied().unwrap_or("");
    let dns = opts
        .get("domain_name_servers")
        .copied()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(",");
    Ok(
        json!({"ip": opts.get("ip_address").copied().unwrap_or(""), "prefix": prefix(mask).map(|n| n.to_string()).unwrap_or_default(), "mask":mask, "gateway":opts.get("routers").copied().unwrap_or("").split_whitespace().next().unwrap_or(""), "dns":dns}),
    )
}

fn status(iface: &str, uuid: &str) -> Result<Value, String> {
    let s = settings(uuid)?;
    let mut configured = address_values(get(&s, "ipv4.addresses"));
    configured["gateway"] = json!(get(&s, "ipv4.gateway"));
    configured["dns"] = json!(get(&s, "ipv4.dns"));
    let mut effective = address_values(&device_property(iface, "IP4.ADDRESS")?.replace('\n', ","));
    effective["gateway"] = json!(device_property(iface, "IP4.GATEWAY")?);
    effective["dns"] = json!(device_property(iface, "IP4.DNS")?.replace('\n', ","));
    let dhcp = lease(iface)?;
    let auto = get(&s, "ipv4.method") == "auto";
    let mut states = serde_json::Map::new();
    for key in ["ip", "mask", "prefix", "gateway", "dns"] {
        let original = auto
            && match key {
                "ip" | "mask" | "prefix" => get(&s, "ipv4.addresses").is_empty(),
                "gateway" => {
                    get(&s, "ipv4.gateway").is_empty() && get(&s, "ipv4.ignore-auto-routes") == "no"
                }
                _ => get(&s, "ipv4.dns").is_empty() && get(&s, "ipv4.ignore-auto-dns") == "no",
            };
        states.insert(
            key.into(),
            json!(if original { "ORIGINAL" } else { "MODIFICADO" }),
        );
    }
    let shown = |key: &str| -> String {
        let c = configured[key].as_str().unwrap_or("");
        if !c.is_empty() {
            c.to_string()
        } else {
            effective[key].as_str().unwrap_or("").to_string()
        }
    };
    let ip = shown("ip");
    let n = shown("prefix");
    let gw = shown("gateway");
    let dns = shown("dns");
    let mask = shown("mask");
    Ok(
        json!({"ok":true,"text":format!("{iface}: {} — {ip}/{n}\nGateway: {gw}\nDNS: {dns}",get(&s,"ipv4.method")), "profile":uuid,"iface":iface,"method":get(&s,"ipv4.method"),"ip":ip,"prefix":n,"mask":mask,"gateway":gw,"dns":dns,"configured":configured,"effective":effective,"dhcp":dhcp,"field_states":states,"items":[{"label":"IP","value":ip},{"label":"Prefixo","value":n},{"label":"Gateway","value":gw},{"label":"DNS","value":dns}]}),
    )
}

fn modify_args(uuid: &str, values: &Settings, previous: &Settings) -> Vec<String> {
    let mut args = vec![
        "connection".into(),
        "modify".into(),
        "uuid".into(),
        uuid.into(),
    ];
    for (key, value) in values {
        if previous.get(key) != Some(value) {
            args.push(key.clone());
            args.push(value.clone());
        }
    }
    args
}

fn equivalent(key: &str, a: &str, b: &str) -> bool {
    if key == "ipv4.dns" || key == "ipv4.addresses" {
        a.split(',').map(str::trim).collect::<Vec<_>>()
            == b.split(',').map(str::trim).collect::<Vec<_>>()
    } else {
        a == b
    }
}

fn restore(uuid: &str, iface: &str, old: &Settings, desired: &Settings, was_active: bool) -> bool {
    let modified = nm(&modify_args(uuid, old, desired), None, 15);
    if !modified.map(|o| o.ok).unwrap_or(false) {
        return false;
    }
    let activation_ok = if was_active {
        nm(
            &[
                "--wait",
                "20",
                "connection",
                "up",
                "uuid",
                uuid,
                "ifname",
                iface,
            ]
            .map(str::to_string),
            None,
            25,
        )
        .map(|o| o.ok)
        .unwrap_or(false)
    } else {
        match active_uuid(iface) {
            Ok(active) if active == uuid => nm(
                &["connection", "down", "uuid", uuid].map(str::to_string),
                None,
                15,
            )
            .map(|o| o.ok)
            .unwrap_or(false),
            Ok(active) => active.is_empty(),
            Err(_) => false,
        }
    };
    activation_ok
        && settings(uuid)
            .map(|s| old.iter().all(|(k, v)| equivalent(k, get(&s, k), v)))
            .unwrap_or(false)
}

fn commit(
    uuid: &str,
    iface: &str,
    old: Settings,
    desired: Settings,
    warning: &str,
) -> Result<Value, String> {
    if old == desired {
        let mut result = status(iface, uuid)?;
        result["changed"] = json!(false);
        return Ok(result);
    }
    let was_active = active_uuid(iface)? == uuid;
    BACKUPS
        .get_or_init(|| Mutex::new(BTreeMap::new()))
        .lock()
        .map_err(|_| "Backup ocupado")?
        .insert(uuid.into(), old.clone());
    let backup = json!({"profile":uuid,"active":was_active,"settings":old});
    let result = (|| -> Result<(), String> {
        if !nm(&modify_args(uuid, &desired, &old), None, 15)?.ok {
            return Err("NetworkManager rejeitou a configuração.".into());
        }
        let saved = settings(uuid)?;
        if !desired
            .iter()
            .all(|(k, v)| equivalent(k, get(&saved, k), v))
        {
            return Err("O perfil salvo não corresponde à configuração solicitada.".into());
        }
        if !nm(
            &[
                "--wait",
                "20",
                "connection",
                "up",
                "uuid",
                uuid,
                "ifname",
                iface,
            ]
            .map(str::to_string),
            None,
            25,
        )?
        .ok
        {
            return Err("O perfil foi salvo, mas a ativação falhou.".into());
        }
        if active_uuid(iface)? != uuid {
            return Err("Não foi possível confirmar a ativação do perfil.".into());
        }
        Ok(())
    })();
    if let Err(error) = result {
        let restored = restore(uuid, iface, &old, &desired, was_active);
        return Ok(
            json!({"ok":false,"changed":!restored,"text":format!("{error} {}", if restored {"Configuração e estado de ativação anteriores restaurados."} else {"Restauração não confirmada; abra o editor do NetworkManager."}),"backup":backup,"rollback":restored}),
        );
    }
    let mut result = match status(iface, uuid) {
        Ok(value) => value,
        Err(_) => {
            json!({"ok":true,"profile":uuid,"text":"Perfil salvo e ativado; releia o estado para atualizar os valores.","status_pending":true})
        }
    };
    result["changed"] = json!(true);
    result["backup"] = backup;
    result["warning"] = json!(warning);
    if !warning.is_empty() {
        result["text"] = json!(format!(
            "{}\n{warning}",
            result["text"].as_str().unwrap_or("Perfil salvo e ativado.")
        ));
    }
    Ok(result)
}

fn field_reset(old: &Settings, field: &str, dhcp: &Value) -> Result<(Settings, String), String> {
    let mut desired = old.clone();
    let warning = match field {
        "ip" => {
            put(&mut desired, "ipv4.method", "auto");
            put(&mut desired, "ipv4.addresses", "");
            "IP e máscara passam a DHCP; gateway, DNS e rotas preservados."
        }
        "mask" | "prefix" => {
            if get(old, "ipv4.method") == "auto" && get(old, "ipv4.addresses").is_empty() {
                return Ok((desired, String::new()));
            }
            let prefix = dhcp["prefix"].as_str().unwrap_or("");
            if prefix.is_empty() {
                return Err("Sem máscara de lease DHCP para restaurar apenas este campo. Use Restaurar DHCP para os quatro campos.".into());
            }
            let mut addresses = get(old, "ipv4.addresses")
                .split(',')
                .map(|v| v.trim().to_string())
                .collect::<Vec<_>>();
            let host = addresses
                .first()
                .and_then(|s| s.split_once('/'))
                .map(|(h, _)| h)
                .ok_or("Sem IP manual para preservar.")?
                .to_string();
            let (ip, n) = cidr(&host, prefix)?;
            validate_gateway(get(old, "ipv4.gateway"), ip, n)?;
            addresses[0] = format!("{ip}/{n}");
            put(&mut desired, "ipv4.addresses", addresses.join(","));
            "Máscara do lease DHCP reaplicada; endereço manual preservado."
        }
        "gateway" => {
            put(&mut desired, "ipv4.gateway", "");
            put(&mut desired, "ipv4.ignore-auto-routes", "no");
            if get(old, "ipv4.method") != "auto" {
                "Gateway manual removido; DHCP exige alterar o método para automático."
            } else {
                "Gateway volta a ser recebido por DHCP."
            }
        }
        "dns" => {
            put(&mut desired, "ipv4.dns", "");
            put(&mut desired, "ipv4.ignore-auto-dns", "no");
            if get(old, "ipv4.method") != "auto" {
                "DNS manual removido; DHCP exige alterar o método para automático."
            } else {
                "DNS volta a ser recebido por DHCP."
            }
        }
        _ => return Err("Campo IPv4 desconhecido.".into()),
    };
    Ok((desired, warning.into()))
}

fn saved_wifi() -> Result<BTreeMap<String, String>, String> {
    let list = call(&[
        "-t",
        "--escape",
        "yes",
        "-f",
        "UUID,TYPE",
        "connection",
        "show",
    ])?;
    let mut saved = BTreeMap::new();
    for line in list.lines() {
        let parts = fields(line);
        if parts.len() == 2
            && valid_uuid(&parts[0])
            && ["802-11-wireless", "wifi"].contains(&parts[1].as_str())
        {
            let ssid = property(&parts[0], "802-11-wireless.ssid")?;
            saved.entry(ssid).or_insert_with(|| parts[0].clone());
        }
    }
    Ok(saved)
}

fn wifi_rows(raw: &str, saved: &BTreeMap<String, String>, current: &str) -> Vec<Value> {
    let mut networks: BTreeMap<String, Value> = BTreeMap::new();
    for line in raw.lines() {
        let p = fields(line);
        if p.len() != 4 || p[1].is_empty() {
            continue;
        }
        let connected = p[0] == "*" || saved.get(&p[1]).map(|id| id == current).unwrap_or(false);
        let strength = p[3].parse::<u8>().unwrap_or(0).min(100);
        let security = p[2].clone();
        let upper = security.to_uppercase();
        let enterprise =
            upper.contains("802.1X") || upper.contains("EAP") || upper.contains("ENTERPRISE");
        let open = security.is_empty() || security == "--";
        let row = json!({"ssid":p[1],"security":security,"signal":strength,"saved":saved.contains_key(&p[1]),"profile":saved.get(&p[1]),"connected":connected,"open":open,"enterprise":enterprise});
        let replace = networks
            .get(&p[1])
            .map(|old| {
                (connected && old["connected"] != true)
                    || (old["connected"] != true
                        && strength as u64 > old["signal"].as_u64().unwrap_or(0))
            })
            .unwrap_or(true);
        if replace {
            networks.insert(p[1].clone(), row);
        }
    }
    let mut rows = networks.into_values().collect::<Vec<_>>();
    rows.sort_by(|a, b| {
        b["connected"]
            .as_bool()
            .cmp(&a["connected"].as_bool())
            .then_with(|| b["signal"].as_u64().cmp(&a["signal"].as_u64()))
            .then_with(|| a["ssid"].as_str().cmp(&b["ssid"].as_str()))
    });
    rows
}

fn wifi_list(iface: &str) -> Result<Value, String> {
    let saved = saved_wifi()?;
    let current = active_uuid(iface)?;
    let result = nm(
        &[
            "--wait",
            "20",
            "-t",
            "--escape",
            "yes",
            "-f",
            "IN-USE,SSID,SECURITY,SIGNAL",
            "device",
            "wifi",
            "list",
            "ifname",
            iface,
            "--rescan",
            "yes",
        ]
        .map(str::to_string),
        None,
        25,
    )?;
    if !result.ok {
        return Err("Não foi possível listar redes Wi-Fi. Confira a interface e o rádio.".into());
    }
    let rows = wifi_rows(&result.out, &saved, &current);
    let items = rows.iter().map(|row| json!({"label":format!("{}  {}%  {}{}",row["ssid"].as_str().unwrap_or(""),row["signal"],row["security"].as_str().unwrap_or(""),if row["saved"] == true {" · salva"} else {""}),"value":row["ssid"]})).collect::<Vec<_>>();
    Ok(
        json!({"ok":true,"text":format!("{} redes Wi-Fi em {iface}",rows.len()),"networks":rows,"items":items,"current":current,"iface":iface}),
    )
}

fn wifi_connect(iface: &str, p: &Value) -> Result<Value, String> {
    let ssid = param(p, "ssid");
    let password = param(p, "password");
    if ssid.is_empty() || ssid.len() > 32 || ssid.chars().any(char::is_control) {
        return Err("SSID inválido.".into());
    }
    if password.chars().any(char::is_control) || password.len() > 256 {
        return Err("Credencial Wi-Fi inválida.".into());
    }
    let saved = saved_wifi()?;
    let mut created = false;
    let uuid = if let Some(id) = saved.get(ssid) {
        id.clone()
    } else {
        let list = wifi_list(iface)?;
        let row = list["networks"].as_array().and_then(|rows| rows.iter().find(|v| v["ssid"] == ssid)).ok_or("Rede não está visível. Atualize a lista ou configure redes ocultas no editor do NetworkManager.")?;
        if row["enterprise"] == true {
            return Err("Rede Enterprise exige perfil com identidade/certificados. Configure no editor do NetworkManager e tente novamente.".into());
        }
        let open = row["open"] == true;
        let security = row["security"].as_str().unwrap_or("").to_uppercase();
        if !open && !(security.contains("WPA") || security.contains("SAE")) {
            return Err("Segurança Wi-Fi requer configuração no editor do NetworkManager.".into());
        }
        if !open && password.is_empty() {
            return Err("Informe a senha da rede Wi-Fi.".into());
        }
        let uuid = std::fs::read_to_string("/proc/sys/kernel/random/uuid")
            .map_err(|_| "Não foi possível gerar identificador de perfil.")?
            .trim()
            .to_string();
        if !valid_uuid(&uuid) {
            return Err("Identificador de perfil inválido.".into());
        }
        let mut args = [
            "connection",
            "add",
            "type",
            "wifi",
            "ifname",
            iface,
            "con-name",
            "NetBerry Wi-Fi",
            "connection.uuid",
            &uuid,
            "ssid",
            ssid,
        ]
        .map(str::to_string)
        .to_vec();
        if !open {
            let key_mgmt = if security.contains("WPA3") && !security.contains("WPA2") {
                "sae"
            } else {
                "wpa-psk"
            };
            args.extend(
                ["wifi-sec.key-mgmt", key_mgmt, "wifi-sec.psk-flags", "2"].map(str::to_string),
            );
        }
        if !nm(&args, None, 15)?.ok {
            return Err("Não foi possível criar o perfil Wi-Fi com as permissões atuais.".into());
        }
        created = true;
        uuid
    };
    let secret = if password.is_empty() {
        None
    } else {
        Some(format!("802-11-wireless-security.psk:{password}\n"))
    };
    let mut args = vec!["--wait".into(), "35".into()];
    args.extend(["connection", "up", "uuid", &uuid, "ifname", iface].map(str::to_string));
    if secret.is_some() {
        args.extend(["passwd-file".into(), "/dev/stdin".into()]);
    }
    let activation = nm(&args, secret.as_deref(), 40);
    let ok = activation.as_ref().map(|r| r.ok).unwrap_or(false)
        && active_uuid(iface).map(|s| s == uuid).unwrap_or(false);
    if !ok {
        let cleaned = if created {
            nm(
                &["connection", "delete", "uuid", &uuid].map(str::to_string),
                None,
                12,
            )
            .map(|r| r.ok)
            .unwrap_or(false)
        } else {
            true
        };
        return Ok(
            json!({"ok":false,"text":if cleaned {"Falha ao conectar Wi-Fi. Confira credenciais e permissões."} else {"Falha ao conectar; o perfil sem senha pode permanecer no NetworkManager."},"profile_created":created,"cleanup":cleaned}),
        );
    }
    Ok(
        json!({"ok":true,"text":format!("Conectado a {ssid}."),"ssid":ssid,"profile":uuid,"secrets_saved":false,"items":[{"label":"Rede ativa","value":ssid}]}),
    )
}

pub fn execute(action: &str, p: &Value) -> Result<Value, String> {
    let wifi = action.starts_with("wifi_");
    let iface = iface(p, wifi)?;
    match action {
        "ipv4_status" => status(&iface, &profile(&iface)?),
        "wifi_list" => wifi_list(&iface),
        "wifi_connect" => {
            let _guard = MUTATION.lock().map_err(|_| "Configuração ocupada")?;
            wifi_connect(&iface, p)
        }
        "ipv4_apply" | "ipv4_reset" | "ipv4_field_reset" => {
            let _guard = MUTATION.lock().map_err(|_| "Configuração ocupada")?;
            let uuid = profile(&iface)?;
            let old = settings(&uuid)?;
            let (desired,warning) = match action {
                "ipv4_apply" => (plan(&old,p)?,String::new()),
                "ipv4_reset" => (original(&old),"DHCP para IP, máscara, gateway e DNS; rotas e políticas existentes preservadas.".into()),
                _ => {
                    let dhcp = if ["mask","prefix"].contains(&param(p,"field")) { lease(&iface)? } else { json!({}) };
                    field_reset(&old,param(p,"field"),&dhcp)?
                }
            };
            commit(&uuid, &iface, old, desired, &warning)
        }
        _ => Err("Ação de configuração desconhecida.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn old() -> Settings {
        FIELDS
            .iter()
            .map(|k| {
                (
                    k.to_string(),
                    match *k {
                        "ipv4.method" => "manual",
                        "ipv4.addresses" => "192.0.2.10/24",
                        "ipv4.gateway" => "192.0.2.1",
                        "ipv4.dns" => "1.1.1.1",
                        "ipv4.routes" => "198.51.100.0/24 192.0.2.2",
                        "ipv4.dns-search" => "example.test",
                        _ => "no",
                    }
                    .to_string(),
                )
            })
            .collect()
    }
    #[test]
    fn validation() {
        assert_eq!(prefix("255.255.255.0").unwrap(), 24);
        for bad in ["0", "33", "255.0.255.0"] {
            assert!(prefix(bad).is_err());
        }
        for bad in [
            "192.0.2.0/24",
            "192.0.2.255/24",
            "127.0.0.1/8",
            "224.0.0.1/24",
        ] {
            assert!(cidr(bad, "").is_err());
        }
        assert!(cidr("192.0.2.1/31", "").is_ok());
        assert!(cidr("192.0.2.10/24", "16").is_err());
        assert!(validate_gateway("192.0.3.1", "192.0.2.10".parse().unwrap(), 24).is_err());
        assert_eq!(dns("1.1.1.1, 1.1.1.1,8.8.8.8").unwrap(), "1.1.1.1,8.8.8.8");
        assert!(dns("1.1.1.1,").is_err());
        assert!(dns("::1").is_err());
    }
    #[test]
    fn uuid_and_escaped_fields() {
        assert!(valid_uuid("00000000-0000-4000-8000-000000000001"));
        assert!(!valid_uuid("------------------------------------"));
        assert!(!valid_uuid("--0000000000000000000000000000000000"));
        assert_eq!(
            fields(r"*:Cafe\:Lab\\Guest:WPA2:70"),
            vec!["*", "Cafe:Lab\\Guest", "WPA2", "70"]
        );
    }
    #[test]
    fn rollback_and_route_preservation() {
        let old = old();
        let desired = plan(&old,&json!({"method":"manual","ip":"192.0.2.11","prefix":24,"gateway":"192.0.2.1","dns":"8.8.8.8"})).unwrap();
        assert_eq!(get(&desired, "ipv4.routes"), get(&old, "ipv4.routes"));
        assert_eq!(
            get(&desired, "ipv4.dns-search"),
            get(&old, "ipv4.dns-search")
        );
        let reset = original(&old);
        assert_eq!(get(&reset, "ipv4.routes"), get(&old, "ipv4.routes"));
        let undo = modify_args("00000000-0000-4000-8000-000000000001", &old, &desired);
        assert!(undo
            .windows(2)
            .any(|w| w[0] == "ipv4.addresses" && w[1] == "192.0.2.10/24"));
        assert!(!undo.iter().any(|v| v == "ipv4.routes"));
        let (dns_reset, _) = field_reset(&old, "dns", &json!({})).unwrap();
        assert_eq!(
            get(&dns_reset, "ipv4.addresses"),
            get(&old, "ipv4.addresses")
        );
        assert_eq!(get(&dns_reset, "ipv4.gateway"), get(&old, "ipv4.gateway"));
        assert!(field_reset(&old, "mask", &json!({})).is_err());
    }
    #[test]
    fn wifi_parser() {
        let rows = wifi_rows(
            "*:Cafe\\:Lab:WPA2:20\n:Cafe\\:Lab:WPA2:99\n:Guest:--:80\n:Corp:WPA2 802.1X:90",
            &BTreeMap::new(),
            "",
        );
        assert_eq!(rows[0]["ssid"], "Cafe:Lab");
        assert_eq!(rows[0]["signal"], 20);
        assert_eq!(rows[1]["enterprise"], true);
        assert_eq!(rows[2]["open"], true);
    }
}

#[cfg(test)]
mod hybrid_tests {
    use super::*;
    #[test]
    fn dns_override_keeps_dhcp() {
        let mut old = Settings::new();
        for k in FIELDS {
            old.insert((*k).into(), String::new());
        }
        put(&mut old, "ipv4.method", "auto");
        put(&mut old, "ipv4.routes", "192.0.2.0/24");
        let new=plan(&old,&json!({"method":"auto","manual_overrides":true,"changed_fields":["dns"],"ip":"192.0.2.10","prefix":"24","dns":"192.0.2.53"})).unwrap();
        assert_eq!(get(&new, "ipv4.method"), "auto");
        assert_eq!(get(&new, "ipv4.addresses"), "");
        assert_eq!(get(&new, "ipv4.routes"), "192.0.2.0/24");
        assert_eq!(get(&new, "ipv4.ignore-auto-dns"), "yes");
    }
}
