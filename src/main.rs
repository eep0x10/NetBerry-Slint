mod auth_observer;
mod configuration;
mod monitor;
mod nettools;
mod network;
mod system;
slint::include_modules!();
use serde_json::{json, Value};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FIELDS: usize = 48;
fn demo(down: bool, ts: bool) -> Vec<String> {
    let mut d = [
        "raspberry-demo",
        "Pi 3 Model B",
        "11/12 16:00",
        "ONLINE",
        "UP",
        "198.51.100.20/24",
        "02:aa:bb:cc:dd:ee",
        "12 Kbps",
        "1.3 Kbps",
        "UP",
        "192.0.2.10/24",
        "02:11:22:33:44:55",
        "2.4 Kbps",
        "0.8 Kbps",
        "DHCP",
        "example.invalid",
        "UP",
        "192.0.2.40 · wlan0",
        "CONECTADO",
        "SEM PROVA",
        "SEM PROVA",
        "198.51.100.1",
        "wlan0",
        "ATIVA",
        "192.0.2.1",
        "eth1",
        "ATIVA",
        "ATIVO",
        "ATIVO",
        "ESCUTA",
        "ESCUTA",
        "ESCUTA",
        "ATIVA",
        "DEMONSTRAÇÃO · DADOS FICTÍCIOS",
        "",
        "",
        "",
        "PARADO",
        "0 Hashes (3dias) / 0 Total",
        "TCP",
        "22",
        "SSH",
        "TCP",
        "53",
        "DNS",
        "TCP",
        "80",
        "HTTP",
    ]
    .map(String::from)
    .to_vec();
    if down {
        for (i, v) in [
            (9, "DOWN"),
            (10, "sem IPv4"),
            (12, "—"),
            (13, "—"),
            (16, "SEM TESTE"),
            (19, "SEM LINK"),
            (20, "SEM LINK"),
            (24, "—"),
            (26, "DOWN"),
            (28, "DESLIG."),
        ] {
            d[i] = v.into();
        }
    }
    if !ts {
        d[17] = "sem IP".into();
        d[18] = "OFFLINE".into();
        d[27] = "PARADO".into();
    }
    d
}
fn txt(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").into()
}
fn items(ui: &Dashboard, v: &Value) {
    ui.set_items(ModelRc::new(VecModel::from(
        v["items"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| SharedString::from(v["label"].as_str().unwrap_or("")))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    )));
}
fn data(ui: &Dashboard, d: &[String]) {
    let rows = ui.get_data();
    for (i, v) in d.iter().enumerate() {
        if rows.row_data(i).as_deref() != Some(v) {
            rows.set_row_data(i, SharedString::from(v.as_str()));
        }
    }
}
fn editfields(ui: &Dashboard, v: &Value) {
    ui.set_edit_ip(txt(v, "ip").into());
    ui.set_edit_prefix(txt(v, "prefix").into());
    ui.set_edit_gateway(txt(v, "gateway").into());
    ui.set_edit_dns(txt(v, "dns").into());
    ui.set_form_status(
        format!(
            "{} · IP exibido {}/{} · efetivo {}/{}",
            txt(v, "method"),
            txt(v, "ip"),
            txt(v, "prefix"),
            txt(&v["effective"], "ip"),
            txt(&v["effective"], "prefix")
        )
        .into(),
    );
    let hints = ["ip", "mask", "gateway", "dns"]
        .iter()
        .map(|k| SharedString::from(v["field_states"][k].as_str().unwrap_or("N/D")))
        .collect::<Vec<_>>();
    ui.set_field_hints(ModelRc::new(VecModel::from(hints)));
}
fn input(ui: &Dashboard, iface: &str, wifi: &str, domains: &[String]) -> Value {
    json!({"iface":iface,"wifi":wifi,"ip":ui.get_edit_ip().to_string(),"prefix":ui.get_edit_prefix().to_string(),"gateway":ui.get_edit_gateway().to_string(),"dns":ui.get_edit_dns().to_string(),"ssid":ui.get_edit_ssid().to_string(),"password":ui.get_edit_password().to_string(),"domain":ui.get_domain_input().to_string(),"cidr":ui.get_target_input().to_string(),"domains":domains,"method":"manual"})
}
struct State {
    d: Vec<String>,
    live: bool,
    paused: bool,
    page: i32,
    mode: i32,
    note: String,
    eth: String,
    wifi: String,
    busy: bool,
    epoch: u64,
    rows: Vec<Value>,
    pending: Option<(String, Value)>,
    domains: Vec<String>,
    down: bool,
    ts: bool,
    last_reply: Value,
    active_action: String,
    closing: bool,
}
impl State {
    fn draw(&self, ui: &Dashboard) {
        let mut d = self.d.clone();
        if self.paused {
            d[32] = "PAUSADA".into()
        }
        let(title,body,button)=match self.page{
 0=>("","",""),
 1=>("Interfaces",self.note.as_str(),""),
 2=>("Rotas e resolução",self.note.as_str(),""),
 3=>("Portas locais",self.note.as_str(),""),
 4=>("Configurações","Atualização sob demanda, sem ciclos sobrepostos.\nModo inicial: demonstração. Use --live no aparelho.\nToque nos campos para editar; use o botão de teclado.\nAções de rede podem interromper acesso remoto.\n\nConfiguração e políticas do sistema determinam permissões.\nTailscale e auxiliares v1 são opcionais.",if self.paused{"Retomar atualização"}else{"Pausar atualização"}),
 5=>("Wi-Fi",self.note.as_str(),""),
 6=>("IPv4 do cabo",self.note.as_str(),""),
 7=>("Detalhes do acesso",self.note.as_str(),""),
 8=>("Conexão por cabo",self.note.as_str(),""),
 11=>("Domínios internos",self.note.as_str(),""),
 12=>("Operação local",self.note.as_str(),""),
 15=>("MAC da interface",self.note.as_str(),"Revisar alteração"),
 16=>("Mapa de rede",self.note.as_str(),""),
 17=>("Confirmar operação",self.note.as_str(),"Confirmar"),
 18=>("Restaurar MAC",self.note.as_str(),"Restaurar"),
 20=>("Capturar MAC",self.note.as_str(),""),
 34|35=>("Proteção da ETH1",self.note.as_str(),""),
 36=>("Responder",self.note.as_str(),""),
 _=>("Operação local",self.note.as_str(),"")
 };
        d[34] = title.into();
        d[35] = body.into();
        d[36] = button.into();
        data(ui, &d);
        ui.set_busy(self.busy);
        ui.set_dialog_mode(self.mode);
    }
    fn confirm(&mut self, action: &str, p: Value, message: String) {
        self.pending = Some((action.into(), p));
        self.page = 17;
        self.mode = 0;
        self.note = format!(
            "{message}\n\nPode interromper sua conexão.\nConfirme com acesso local ao equipamento."
        );
    }
}
#[derive(Debug)]
struct Reply {
    epoch: u64,
    action: String,
    value: Result<Value, String>,
}
fn execute(action: &str, p: &Value) -> Result<Value, String> {
    match action {
        "ipv4_status" | "ipv4_apply" | "ipv4_reset" | "ipv4_field_reset" | "wifi_list"
        | "wifi_connect" => configuration::execute(action, p),
        "mac_apply" => system::apply_identity(p),
        "mac_reset" => system::restore_identity(p),
        "ports" | "remote" | "domains" | "toggle" => system::execute(action, p),
        "neighbors" => Ok(json!({"text":network::inspect(p["iface"].as_str().unwrap_or("eth1"))})),
        "copy" => system::copy_command(p["value"].as_str().unwrap_or("")),
        "terminal" => std::process::Command::new("xterm")
            .args([
                "-geometry",
                "96x34+0+0",
                "-fa",
                "DejaVu Sans Mono",
                "-fs",
                "7",
                "-T",
                "NetBerry Terminal",
            ])
            .spawn()
            .map(|_| json!({"text":"Terminal aberto na sessão gráfica."}))
            .map_err(|e| format!("xterm: {e}")),
        _ => nettools::execute(action, p),
    }
}
fn demo_reply(action: &str, p: &Value) -> Result<Value, String> {
    let a = match action {
        "ipv4_status" => {
            json!({"method":"auto","ip":"192.0.2.10","prefix":"24","gateway":"192.0.2.1","dns":"192.0.2.53","effective":{"ip":"192.0.2.10","prefix":"24"},"field_states":{"ip":"ORIGINAL","mask":"ORIGINAL","gateway":"ORIGINAL","dns":"ORIGINAL"},"text":"Configurado via DHCP\nEfetivo 192.0.2.10/24\nRecebido via DHCP 192.0.2.10/24"})
        }
        "wifi_list" => {
            json!({"text":"Selecione uma rede, informe a senha se necessário e conecte.","items":[{"label":"Demo Wi-Fi · 90% · WPA2 · salva","value":"Demo Wi-Fi"},{"label":"Visitantes Demo · 60% · aberta","value":"Visitantes Demo"}]})
        }
        "capture" => {
            json!({"text":"Cabeçalhos ARP observados · demonstração","items":[{"label":"192.0.2.20 · 02:00:00:00:00:20 · 3 ARP","value":"02:00:00:00:00:20","ip":"192.0.2.20","mac":"02:00:00:00:00:20"}]})
        }
        "map" => {
            json!({"text":"Mapa de rede · demonstração","items":[{"label":"192.0.2.1 · ativo","value":"192.0.2.1"},{"label":"192.0.2.20 · ativo","value":"192.0.2.20"}]})
        }
        "inspect" => {
            json!({"text":format!("{} · demonstração\n22/tcp open ssh\n80/tcp open http",p["ip"].as_str().unwrap_or("192.0.2.20")),"items":[{"label":"22/tcp · SSH","value":"22/tcp"},{"label":"80/tcp · HTTP","value":"80/tcp"}]})
        }
        "domains" => {
            json!({"text":"Domínios configurados e rota por eth1","items":p["domains"].as_array().map(|a|a.iter().filter_map(Value::as_str).map(|s|json!({"label":format!("{s} · UP · eth1"),"value":s})).collect::<Vec<_>>()).unwrap_or_default()})
        }
        "ports" => {
            json!({"text":"Portas locais · demonstração","items":[{"label":"TCP 22 SSH ESCUTA","value":"TCP/22"},{"label":"UDP 53 DNS ESCUTA","value":"UDP/53"},{"label":"TCP 80 HTTP ESCUTA","value":"TCP/80"}]})
        }
        "remote" => {
            json!({"text":"Tailscale Running\nOpenSSH ativo\nMagicDNS pi-demo.example.invalid\nIP 192.0.2.40\nTransporte wlan0\nPolítica Wi-Fi permitida\n\nssh pi@pi-demo.example.invalid\nssh pi@192.0.2.40\n\nDemonstração","command":"ssh pi@pi-demo.example.invalid"})
        }
        "auth" => {
            json!({"text":"Sem prova de 802.1X ou MACsec.\nIsso não confirma ausência de proteção."})
        }
        "helpers" => json!({"text":"Demonstração. Nenhum auxiliar do aparelho é invocado."}),
        "responder_status" => json!({"text":"Demonstração: Responder parado.\nModo manual."}),
        _ => {
            json!({"text":"Operação simulada. Nenhuma configuração real alterada.","ok":true,"simulated":true})
        }
    };
    Ok(a)
}
fn job(s: &mut State, action: &str, p: Value, tx: &mpsc::Sender<Reply>) {
    if s.busy {
        return;
    }
    s.busy = true;
    s.active_action = action.into();
    s.epoch += 1;
    let epoch = s.epoch;
    let action = action.to_string();
    let live = s.live;
    let tx = tx.clone();
    thread::spawn(move || {
        let result = if live {
            execute(&action, &p)
        } else {
            let mut v = demo_reply(&action, &p);
            if action == "toggle" {
                if let Ok(v) = &mut v {
                    v["key"] = p["key"].clone();
                    v["enabled"] = p["enabled"].clone();
                }
            }
            v
        };
        let _ = tx.send(Reply {
            epoch,
            action,
            value: result,
        });
    });
}
fn read_domains() -> Vec<String> {
    system::domain_names()
}

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--observe-auth") {
        let iface = args.get(1).map(String::as_str).unwrap_or("eth1");
        if let Err(e) = auth_observer::run(iface) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--auth-reset") {
        let layer = args.get(1).map(String::as_str).unwrap_or("");
        let iface = args.get(2).map(String::as_str).unwrap_or("eth1");
        if let Err(e) = auth_observer::reset(layer, iface) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--version") {
        println!("NetBerry {VERSION} · {}", std::env::consts::ARCH);
        return Ok(());
    }
    if args.iter().any(|a| a == "--self-test") {
        assert_eq!(demo(false, true).len(), FIELDS);
        assert!(network::valid_mac("02:00:00:00:00:01"));
        assert!(system::valid_domain("example.invalid"));
        println!("NetBerry {VERSION}: testes básicos OK; nenhuma interface consultada.");
        return Ok(());
    }
    let live = args.iter().any(|a| a == "--live");
    let down = args.iter().any(|a| a == "--disconnected");
    if args.iter().any(|a| {
        !matches!(
            a.as_str(),
            "--live" | "--disconnected" | "--fullscreen" | "--demo"
        )
    }) || live && (down || args.iter().any(|a| a == "--demo"))
    {
        eprintln!(
            "netberry [--demo [--disconnected] | --live] [--fullscreen] [--version | --self-test]"
        );
        std::process::exit(2)
    }
    let ui = Dashboard::new()?;
    ui.set_data(ModelRc::new(VecModel::from(vec![
        SharedString::default();
        FIELDS
    ])));
    let eth = if live {
        monitor::interface("NETBERRY_ETH", "eth1")
    } else {
        "eth1".into()
    };
    let wifi = if live {
        monitor::interface("NETBERRY_WIFI", "wlan0")
    } else {
        "wlan0".into()
    };
    ui.set_eth_name(eth.as_str().into());
    ui.set_wifi_name(wifi.as_str().into());
    let d = if live {
        let mut d = vec!["N/D".into(); FIELDS];
        d[32] = "ATIVA".into();
        d[33] = "LENDO ESTADO LOCAL".into();
        d
    } else {
        demo(down, true)
    };
    let domains = if live {
        read_domains()
    } else {
        vec!["example.invalid".into()]
    };
    let state = Rc::new(RefCell::new(State {
        d,
        live,
        paused: false,
        page: 0,
        mode: 0,
        note: "".into(),
        eth,
        wifi,
        busy: false,
        epoch: 0,
        rows: vec![],
        pending: None,
        domains,
        down,
        ts: true,
        last_reply: json!({}),
        active_action: String::new(),
        closing: false,
    }));
    state.borrow().draw(&ui);
    let (send, recv) = mpsc::sync_channel(1);
    let (done, results) = mpsc::channel::<Reply>();
    let (ask, requests) = mpsc::sync_channel::<()>(0);
    if live {
        thread::spawn(move || {
            let mut monitor = monitor::Monitor::default();
            loop {
                if send.send(monitor.sample()).is_err() || requests.recv().is_err() {
                    break;
                }
            }
        });
    }
    let timer = Timer::default();
    let weak = ui.as_weak();
    let st = state.clone();
    let mut last = Instant::now();
    timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = st.borrow_mut();
        if let Ok(reply) = results.try_recv() {
            if s.closing {
                s.closing = false;
                s.busy = false;
                s.page = 0;
                s.mode = 0;
                s.pending = None;
            } else if reply.epoch == s.epoch {
                s.busy = false;
                if s.live
                    && !matches!(
                        reply.action.as_str(),
                        "remote"
                            | "domains"
                            | "ports"
                            | "helpers"
                            | "wifi_list"
                            | "ipv4_status"
                            | "neighbors"
                            | "map"
                            | "inspect"
                            | "capture"
                            | "responder_status"
                            | "auth"
                    )
                {
                    monitor::refresh();
                }
                match reply.value {
                    Ok(value) => {
                        s.note = txt(&value, "text");
                        s.rows = value["items"].as_array().cloned().unwrap_or_default();
                        items(&ui, &value);
                        if reply.action == "ipv4_status" {
                            editfields(&ui, &value);
                        }
                        match reply.action.as_str() {
                            "capture" => {
                                s.page = 20;
                                s.mode = 3;
                            }
                            "map" | "inspect" | "neighbors" => {
                                s.page = 16;
                                s.mode = 3;
                            }
                            "domains" => {
                                s.page = 11;
                                s.mode = 3;
                            }
                            "wifi_list" => {
                                s.page = 5;
                                s.mode = 2;
                            }
                            "ports" => {
                                s.page = 3;
                                s.mode = 3;
                            }
                            _ => {}
                        }
                        if reply.action == "responder_status" {
                            s.d[37] = if value["active"].as_bool() == Some(true) {
                                "ATIVO".into()
                            } else {
                                "INDISP.".into()
                            };
                            s.d[38] = value["detail"]
                                .as_str()
                                .unwrap_or("Contadores indisponíveis")
                                .into();
                        }
                        if reply.action == "mac_apply" && !s.live {
                            s.d[11] = ui.get_mac_input().to_string();
                        }
                        if reply.action == "mac_reset" && !s.live {
                            s.d[11] = "02:11:22:33:44:55".into();
                        }
                        if reply.action == "toggle" && !s.live {
                            let p = &value;
                            if p["key"] == "eth" {
                                s.down = !s.down;
                            } else {
                                s.ts = !s.ts;
                            }
                            s.d = demo(s.down, s.ts);
                        }
                        if !s.live {
                            match reply.action.as_str() {
                                "ipv4_apply" => {
                                    s.d[10] =
                                        format!("{}/{}", ui.get_edit_ip(), ui.get_edit_prefix());
                                    s.d[14] = "MANUAL".into();
                                }
                                "ipv4_reset" => {
                                    s.d[10] = "192.0.2.10/24".into();
                                    s.d[14] = "DHCP".into();
                                }
                                "responder_on" | "responder_auto" => {
                                    s.d[37] = "ATIVO".into();
                                    s.d[38] = "0 Hashes (3dias) / 0 Total".into();
                                }
                                "responder_off" => {
                                    s.d[37] = "DESLIGADO".into();
                                }
                                _ => {}
                            }
                        }
                        if reply.action == "wifi_connect" {
                            ui.set_edit_password("".into());
                        }
                        if reply.action == "domains" {
                            if let Some(row) = s
                                .rows
                                .iter()
                                .find(|r| r["up"] == true)
                                .or_else(|| s.rows.first())
                                .cloned()
                            {
                                s.d[15] = txt(&row, "value");
                                s.d[16] = txt(&row, "status");
                            }
                        }

                        if !matches!(
                            reply.action.as_str(),
                            "capture"
                                | "map"
                                | "inspect"
                                | "wifi_list"
                                | "ipv4_status"
                                | "domains"
                                | "ports"
                                | "remote"
                                | "helpers"
                                | "responder_status"
                                | "neighbors"
                                | "auth"
                        ) {
                            s.page = 12;
                            s.mode = 0;
                        }
                        s.last_reply = value;
                    }
                    Err(error) => {
                        s.pending = None;
                        s.note = error;
                        ui.set_form_status(s.note.as_str().into());
                        if !matches!(s.page, 5 | 6 | 16 | 20) {
                            s.page = 12;
                            s.mode = 0;
                        }
                    }
                }
            }
            s.draw(&ui);
        }
        if !s.paused && live {
            if let Ok(mut d) = recv.try_recv() {
                if matches!(s.page, 17 | 18) {
                    for i in [27, 28] {
                        d[i] = s.d[i].clone();
                    }
                }
                s.d = d;
                s.d.resize(FIELDS, "N/D".into());
                s.draw(&ui);
            }
            if last.elapsed() >= Duration::from_secs(2) && ask.try_send(()).is_ok() {
                last = Instant::now();
            }
        }
    });
    let weak = ui.as_weak();
    ui.on_keyboard(move |k| {
        let Some(ui) = weak.upgrade() else { return };
        let mut value = match ui.get_input_target() {
            1 => ui.get_edit_ip(),
            2 => ui.get_edit_prefix(),
            3 => ui.get_edit_gateway(),
            4 => ui.get_edit_dns(),
            5 => ui.get_mac_input(),
            6 => ui.get_edit_ssid(),
            7 => ui.get_edit_password(),
            8 => ui.get_domain_input(),
            10 => ui.get_edit_hostname(),
            _ => ui.get_target_input(),
        }
        .to_string();
        if k == "⌫" {
            value.pop();
        } else if k == "Limpar" {
            value.clear();
        } else if value.len() < 253 {
            value.push_str(if k == "Espaço" { " " } else { &k });
        }
        let v = SharedString::from(value);
        match ui.get_input_target() {
            1 => ui.set_edit_ip(v),
            2 => ui.set_edit_prefix(v),
            3 => ui.set_edit_gateway(v),
            4 => ui.set_edit_dns(v),
            5 => ui.set_mac_input(v),
            6 => ui.set_edit_ssid(v),
            7 => ui.set_edit_password(v),
            8 => ui.set_domain_input(v),
            10 => ui.set_edit_hostname(v),
            _ => ui.set_target_input(v),
        }
    });
    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_selected(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let s = st.borrow();
        if s.busy || index < 0 {
            return;
        }
        let Some(row) = s.rows.get(index as usize).cloned() else {
            return;
        };
        let v = txt(&row, "value");
        match s.page {
            5 => {
                ui.set_edit_ssid(v.into());
                ui.set_edit_password("".into());
            }
            16 => {
                ui.set_target_input(v.into());
            }
            20 => {
                if s.live {
                    ui.set_edit_hostname(system::known_hostname(&v).into());
                }
                ui.set_mac_input(v.into());
                ui.set_target_input(txt(&row, "ip").into());
            }
            11 => {
                ui.set_domain_input(v.into());
            }
            _ => {}
        }
        s.draw(&ui);
    });
    let weak = ui.as_weak();
    ui.on_action(move|id|{
 let Some(ui)=weak.upgrade()else{return};let mut s=state.borrow_mut();
 if id==0{if s.busy{if matches!(s.active_action.as_str(),"capture"|"map"|"inspect"){nettools::cancel();s.closing=true;s.page=0;s.mode=0;s.draw(&ui);}return}ui.set_keyboard_open(false);s.page=0;s.mode=0;s.pending=None;s.rows.clear();items(&ui,&json!({}));s.draw(&ui);return}
 if id==22{nettools::cancel();s.note="Interrompendo a coleta...".into();s.draw(&ui);return}
 if s.busy{return}
 if !live && std::env::var_os("NETBERRY_UI_TRACE").is_some(){eprintln!("ACTION {id}");}
 let eth=s.eth.clone();let wifi=s.wifi.clone();let domains=s.domains.clone();let mut p=input(&ui,&eth,&wifi,&domains);
 match id{
 1=>{s.page=1;s.mode=0;s.note=format!("Wi-Fi {wifi} {}\nIPv4 {}\nMAC {}\nRX {} TX {}\n\nCabo {eth} {} {}\nIPv4 {}\nMAC {}\nRX {} TX {}",s.d[4],s.d[5],s.d[6],s.d[7],s.d[8],s.d[9],s.d[14],s.d[10],s.d[11],s.d[12],s.d[13]);}
 2=>{s.page=2;s.mode=0;s.note=format!("Padrão: via {} dev {} {}\nInterna: via {} dev {} {}",s.d[21],s.d[22],s.d[23],s.d[24],s.d[25],s.d[26]);}
 3|38=>{s.page=3;s.mode=3;job(&mut s,"ports",p,&done);}
 4=>{s.page=4;s.mode=0;}
 5|29=>{s.page=5;s.mode=2;p["iface"]=json!(wifi);job(&mut s,"wifi_list",p,&done);}
 6|28=>{s.page=6;s.mode=1;job(&mut s,"ipv4_status",p,&done);}
 7|33=>{s.page=7;s.mode=0;job(&mut s,"remote",p,&done);}
 8=>{let enabled=s.d[28]!="ATIVO";s.confirm("toggle",json!({"key":"eth","enabled":enabled,"iface":eth}),format!("{} conexão persistente de {eth}?",if enabled{"Ativar"}else{"Desativar"}));}
 9=>s.paused=!s.paused,
 10=>{
  if s.page==4{s.paused=!s.paused}
  else if s.page==15{
   let mac=ui.get_mac_input().to_string();
   if network::valid_mac(&mac){s.confirm("mac_apply",json!({"iface":eth,"mac":mac,"hostname":ui.get_edit_hostname().to_string()}),format!("Aplicar MAC {mac} em {eth}?\nHostname opcional: {}",ui.get_edit_hostname()))}else{s.note="MAC inválido. Use seis pares hexadecimais unicast.".into();}
  }else if s.page==17||s.page==18{if let Some((action,p))=s.pending.take(){job(&mut s,&action,p,&done);}}
 }
 11|32=>{s.page=11;s.mode=3;job(&mut s,"domains",p,&done);}
 12=>{s.page=15;s.mode=0;ui.set_mac_input(s.d[11].as_str().into());ui.set_edit_hostname("".into());s.note=format!("Interface {eth}\nMAC atual {}\n\nInforme o MAC da interface abaixo.\nRevise antes de confirmar.\nOriginal restaura o endereço permanente.",s.d[11]);}
 13=>{s.page=16;s.mode=3;p["cidr"]=Value::Null;job(&mut s,"map",p,&done);}
 49=>{s.page=16;s.mode=3;p["mode"]=json!("neighbors");job(&mut s,"map",p,&done);}
 14=>{s.page=12;s.mode=0;job(&mut s,"terminal",p,&done);}
 16=>{s.confirm("mac_reset",json!({"iface":eth}),format!("Restaurar o MAC permanente de {eth}?"));s.page=18;}
 20=>{s.page=20;s.mode=3;s.note="Toque em Iniciar para observar cabeçalhos ARP.\nSelecione um resultado para preencher MAC/IP.\nNenhum pacote ou credencial é salvo.".into();s.rows.clear();items(&ui,&json!({}));job(&mut s,"capture",p,&done);}
 21=>{s.page=20;s.mode=3;job(&mut s,"capture",p,&done);}
 23=>{s.page=16;s.mode=3;let cidr=ui.get_target_input().to_string();if !cidr.contains('/'){p["cidr"]=Value::Null;}s.confirm("map",p,format!("Descobrir hosts ativos na rede local {}?",if cidr.is_empty(){"da interface"}else{&cidr}));}
 24=>{let ip=ui.get_target_input().to_string();p["ip"]=json!(ip);p["cidr"]=Value::Null;s.confirm("inspect",p,format!("Consultar portas e serviços do host local {ip}?"));}
 25=>{let mac=ui.get_mac_input().to_string();if network::valid_mac(&mac){s.confirm("mac_apply",json!({"iface":eth,"mac":mac,"hostname":ui.get_edit_hostname().to_string()}),format!("Aplicar MAC selecionado {mac} em {eth}?\nHostname opcional: {}",ui.get_edit_hostname()))}else{s.note="Selecione um endereço na lista ou use o editor MAC.".into();}}
 26=>{
 if s.last_reply["method"]=="auto" && ui.get_edit_ip()==txt(&s.last_reply,"ip").as_str() && ui.get_edit_prefix()==txt(&s.last_reply,"prefix").as_str(){
  let mut changes=Vec::new();
  if ui.get_edit_gateway()!=txt(&s.last_reply,"gateway").as_str(){changes.push("gateway")}
  if ui.get_edit_dns()!=txt(&s.last_reply,"dns").as_str(){changes.push("dns")}
  p["method"]=json!("auto");p["manual_overrides"]=json!(true);p["changed_fields"]=json!(changes);
 }
 s.confirm("ipv4_apply",p,format!("Salvar IPv4 {}/{} em {eth}?\nGateway {}\nDNS {}",ui.get_edit_ip(),ui.get_edit_prefix(),ui.get_edit_gateway(),ui.get_edit_dns()));}
 27=>s.confirm("ipv4_reset",p,format!("Restaurar DHCP de IP, máscara, gateway e DNS em {eth}?")),
 30=>{p["iface"]=json!(wifi);let name=ui.get_edit_ssid().to_string();s.confirm("wifi_connect",p,format!("Conectar à rede Wi-Fi {name}?"));}
 31=>{let name=ui.get_domain_input().to_string();if system::valid_domain(&name)&&s.domains.len()<12{if !s.domains.contains(&name){s.domains.push(name);}if s.live {let _=system::save_domains(&s.domains);}p["domains"]=json!(s.domains);s.page=11;s.mode=3;job(&mut s,"domains",p,&done);}else{s.note="Nome de domínio inválido ou limite de 12 nomes atingido.".into();}}
 34|35=>{let layer=if id==34{"dot1x"}else{"macsec"};s.confirm("auth_reset",json!({"iface":eth,"layer":layer}),format!("Limpar evidência de {layer} no observador instalado?"));}
 36=>{s.page=36;s.mode=0;job(&mut s,"responder_status",p,&done);}
 37=>s.confirm("responder_auto",p,"Ativar o controle automático do auxiliar Responder existente?".into()),
 39..=42=>{p["field"]=json!(["ip","mask","gateway","dns"][(id-39)as usize]);s.confirm("ipv4_field_reset",p,format!("Restaurar campo {} do cabo?",["IP","máscara","gateway","DNS"][(id-39)as usize]));}
 43=>s.confirm("responder_on",p,"Ativar o auxiliar Responder instalado?".into()),
 44=>s.confirm("responder_off",p,"Desativar o auxiliar Responder instalado?".into()),
 47|50=>{let key=if id==47{"command"}else{"fallback"};let command=txt(&s.last_reply,key);p["value"]=json!(command);job(&mut s,"copy",p,&done);}
 48=>{let name=ui.get_domain_input().to_string();s.domains.retain(|n|n!=&name);if s.live{let _=system::save_domains(&s.domains);}p["domains"]=json!(s.domains);s.page=11;s.mode=3;job(&mut s,"domains",p,&done);}
 45=>{s.page=12;s.mode=0;job(&mut s,"helpers",p,&done);}
 46=>{let enabled=s.d[27]!="ATIVO";s.confirm("toggle",json!({"key":"tailscale","enabled":enabled,"iface":eth}),format!("{} Tailscale com configuração persistente?",if enabled{"Ativar"}else{"Desativar"}));}
 _=>{}
 }s.draw(&ui);
 });
    if args.iter().any(|a| a == "--fullscreen") {
        ui.window().set_fullscreen(true);
    }
    ui.run()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demo_survives_cable_loss() {
        let up = demo(false, true);
        let down = demo(true, true);
        assert_eq!(up.len(), FIELDS);
        assert_eq!(up[4..9], down[4..9]);
        assert_eq!(up[17], down[17]);
        assert_eq!(down[9], "DOWN");
    }
    #[test]
    fn demo_requests_never_spawn_tools() {
        for a in [
            "capture",
            "map",
            "inspect",
            "ports",
            "remote",
            "domains",
            "wifi_list",
            "ipv4_status",
        ] {
            let r =
                demo_reply(a, &json!({"domains":["example.invalid"],"ip":"192.0.2.1"})).unwrap();
            assert!(r["text"].is_string());
        }
    }
}
