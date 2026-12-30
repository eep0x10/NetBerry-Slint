mod monitor;
mod network;
slint::include_modules!();
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{cell::RefCell, process::Command, rc::Rc, sync::mpsc, thread, time::Duration};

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
struct State {
    d: Vec<String>,
    live: bool,
    paused: bool,
    page: i32,
    down: bool,
    ts: bool,
    note: String,
    eth: String,
}
impl State {
    fn draw(&self, ui: &Dashboard) {
        let mut d = self.d.clone();
        if self.paused {
            d[32] = "PAUSADA".into();
        }
        let mode = if self.live {
            "Leitura local"
        } else {
            "Demonstração"
        };
        let (title,body,button)=match self.page{
 1=>("Interfaces", format!("Wi-Fi   {}   {}\nIPv4   {}\nMAC   {}\n↓ {}     ↑ {}\n\nCabo   {}   {}   {}\nIPv4   {}\nMAC   {}\n↓ {}     ↑ {}",ui.get_wifi_name(),d[4],d[5],d[6],d[7],d[8],self.eth,d[9],d[14],d[10],d[11],d[12],d[13]),""),
 2=>("Rotas e resolução",format!("Padrão   {}   via {}   {}\nInterna   {}   via {}   {}\n\nDomínio   {}\nResolução local   {}\n\nUma rota ativa não garante acesso à internet.",d[22],d[21],d[23],d[25],d[24],d[26],d[15],d[16]),""),
 3=>("Serviços locais",format!("TCP 22     SSH   ·   {}\nTCP 53     DNS   ·   {}\nTCP 80     HTTP   ·   {}\n\nTailscale   {}   {}\n{}\n\nAs portas são locais. Os nomes indicam usos habituais.",d[29],d[30],d[31],d[27],d[18],d[17]),""),
 4=>("Configurações",format!("NetBerry  ·  {mode}\nWi-Fi    {}\nEthernet    {}\nAtualização    {}   ·   intervalo mínimo de 2 s\n\nToque em Wi-Fi ou Cabo para detalhes.\nO modo local é selecionado ao iniciar com --live.",ui.get_wifi_name(),self.eth,d[32]),if self.paused {"Retomar atualização"}else{"Pausar atualização"}),
 5|6=>{let i=if self.page==5{4}else{9};(if i==4{"Wi-Fi"}else{"IPv4 do cabo"},format!("Estado    {}\nIPv4    {}\nMAC    {}\n\n{}",d[i],d[i+1],d[i+2],if self.live {"O editor do NetworkManager abrirá em outra janela.\nEscolha o perfil correto antes de salvar."}else{"Dados fictícios. O editor do sistema está desativado."}),if self.live {"Abrir editor de conexões"}else{""})},
 7|8=>{let t=self.page==7;let active=if t {d[27]=="ATIVO"}else{d[28]=="ATIVO"};
 (if t{"Tailscale"}else{"Conexão por cabo"},format!("Estado   {}\n{}\n\n{}",if t {&d[27]}else{&d[28]},if t{&d[17]}else{&self.eth},if !self.live {"Simulação. Nenhuma conexão real será alterada."}else if self.paused {"Retome a atualização antes de alterar a conexão."}else{"Pode interromper o acesso remoto.\nConfirme somente se tiver acesso local ao dispositivo.\nO sistema pode solicitar autorização."}),if self.live && (self.paused || d[if t {27} else {28}] == "N/D") {""}else if active {"Desativar"}else{"Ativar"})},
 11=>("Domínios internos",format!("{}\n{}\n\nO modo local consulta o resolvedor do sistema para o nome\nconfigurado em NETBERRY_DOMAIN. N/D indica ausência\nde resultado ou de configuração.",d[15],d[16]),""),
 12=>("Operação local",self.note.clone(),""),
 15=>("MAC da interface",format!("Interface   {}\nMAC atual   {}\n\nInforme o novo MAC unicast abaixo.\nA alteração será aplicada ao perfil de rede.\nPode interromper sua conexão.\nO botão Original restaura a política do dispositivo.",self.eth,d[11]),"Revisar alteração"),
 16=>("Mapa de rede",self.note.clone(),""),
 17=>("Confirmar MAC",self.note.clone(),"Confirmar e aplicar"),
 18=>("Restaurar MAC",format!("Interface {}\n\nRestaurar a política de MAC original do dispositivo?\nA conexão será reativada e pode interromper o acesso.",self.eth),"Restaurar"),

 _=>("","".into(),"")};
        d[34] = title.into();
        d[35] = body;
        d[36] = button.into();
        // Retain the row model. Slint invalidates only bindings that read changed rows.
        let rows = ui.get_data();
        for (index, value) in d.iter().enumerate() {
            if rows.row_data(index).as_deref() != Some(value.as_str()) {
                rows.set_row_data(index, SharedString::from(value.as_str()));
            }
        }
    }
}
fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let live = args.iter().any(|a| a == "--live");
    let down = args.iter().any(|a| a == "--disconnected");
    if args.iter().any(|a| {
        !matches!(
            a.as_str(),
            "--live" | "--disconnected" | "--fullscreen" | "--demo"
        )
    }) || live && (down || args.iter().any(|a| a == "--demo"))
    {
        eprintln!("netberry [--demo [--disconnected] | --live] [--fullscreen]");
        std::process::exit(2)
    }
    let ui = Dashboard::new()?;
    ui.set_data(ModelRc::new(VecModel::from(vec![
        SharedString::default();
        37
    ])));
    let eth = if live {
        monitor::interface("NETBERRY_ETH", "eth1")
    } else {
        "eth1".into()
    };
    ui.set_eth_name(eth.as_str().into());
    if live {
        ui.set_wifi_name(monitor::interface("NETBERRY_WIFI", "wlan0").as_str().into());
    }
    let mut d = demo(down, true);
    if live {
        d.fill("N/D".into());
        d[32] = "ATIVA".into();
        d[33] = "LENDO ESTADO LOCAL".into();
    }
    let state = Rc::new(RefCell::new(State {
        d,
        live,
        paused: false,
        page: 0,
        down,
        ts: true,
        note: String::new(),
        eth,
    }));
    state.borrow().draw(&ui);
    let (send, recv) = mpsc::channel();
    let (done, results) = mpsc::channel::<String>();
    let (ask, requests) = mpsc::sync_channel::<()>(0);
    if live {
        thread::spawn(move || {
            let mut m = monitor::Monitor::default();
            loop {
                if send.send(m.sample()).is_err() || requests.recv().is_err() {
                    break;
                }
            }
        });
    }
    let poll = Timer::default();
    let weak = ui.as_weak();
    let st = state.clone();
    let mut last = std::time::Instant::now();
    poll.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = st.borrow_mut();
        if let Ok(msg) = results.try_recv() {
            s.note = msg;
            if s.page != 16 {s.page = 12;}
            s.draw(&ui);
        }
        if !s.paused && live && !matches!(s.page, 7 | 8 | 15 | 16 | 17) {
            if let Ok(d) = recv.try_recv() {
                s.d = d;
                s.draw(&ui);
            }
            if last.elapsed() >= Duration::from_secs(2) && ask.try_send(()).is_ok() {
                last = std::time::Instant::now();
            }
        }
    });
    if !live {
        poll.stop();
    }
    let weak = ui.as_weak();
    ui.on_action(move |id|{
 let Some(ui)=weak.upgrade()else{return};let mut s=state.borrow_mut();
 if id==12 {
 ui.set_mac_input(s.d[11].as_str().into());s.page=15;
 } else if id==13 {
 s.page=16;
 if live {
 if s.note!="Consultando vizinhos locais..." {
 s.note="Consultando vizinhos locais...".into();
 let iface=s.eth.clone();let tx=done.clone();
 thread::spawn(move||{let _=tx.send(network::inspect(&iface));});
 }
 } else {s.note=network::demo_neighbors();}
 } else if id==14 {
 if live { let tx=done.clone();thread::spawn(move||{let msg=match Command::new("xterm").spawn(){Ok(_)=>"Terminal externo aberto.",Err(_)=>"Instale xterm e abra na sessão gráfica."};let _=tx.send(msg.into());}); }
 s.note=if live {"Abrindo terminal externo."}else{"Demonstração: terminal externo desativado."}.into();s.page=12;
 } else if id==16 {
 s.page=18;
 } else if id==9 || id==10 && s.page==4 {s.paused=!s.paused;}
 else if id==10 {
 let page=s.page;
 if page==15 {
 let mac=ui.get_mac_input().to_string();
 if network::valid_mac(&mac){s.note=format!("Interface {}\nMAC solicitado {}\n\nPode interromper o acesso.\nConfirme somente com acesso físico ao aparelho.",s.eth,mac);s.page=17;}
 else{s.note="MAC inválido. Use seis pares hexadecimais e endereço unicast.".into();s.page=12;}
 }else if page==17 || page==18 {
 if live {
 let iface=s.eth.clone();let mac=ui.get_mac_input().to_string();let tx=done.clone();
 s.page=12;s.note="Aplicando configuração de MAC...".into();
 thread::spawn(move||{let r=if page==18{network::reset_mac(&iface)}else{network::change_mac(&iface,&mac)};let _=tx.send(r.unwrap_or_else(|e|e));});
 }else{s.d[11]=if page==18{"02:11:22:33:44:55".into()}else{ui.get_mac_input().to_string()};s.page=0;}
 }else if !live {
 if page==7{s.ts=!s.ts;} if page==8{s.down=!s.down;}
 s.d=demo(s.down,s.ts);s.page=0;
 }else if matches!(page,5..=8) && (!(s.paused && page>=7)) && s.note!="Aguarde a conclusão no sistema." && !(page == 7 && s.d[27]=="N/D" || page == 8 && s.d[28]=="N/D") {
 let mut cmd=match page {
 5|6=>Command::new("nm-connection-editor"),
 7=>{let mut c=Command::new("systemctl");c.args([if s.d[27]=="ATIVO"{"stop"}else{"start"},"tailscaled.service"]);c},
 _=>{let mut c=Command::new("nmcli");c.args(["device",if s.d[28]=="ATIVO"{"disconnect"}else{"connect"},&s.eth]);c}
 };
 s.page=12;s.note="Aguarde a conclusão no sistema.".into();let tx=done.clone();
 thread::spawn(move||{let ok=cmd.status().is_ok_and(|r|r.success());let _=tx.send(if ok {"Comando concluído. Confira a próxima leitura."}else{"Operação indisponível ou recusada.\nConfira os pacotes e as permissões da sessão."}.into());});
 }
 }else{s.page=id;}
 s.draw(&ui);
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
    fn demo_preserves_wifi() {
        let up = demo(false, true);
        let down = demo(true, true);
        assert_eq!(up.len(), 37);
        assert_eq!(up[4..9], down[4..9]);
        assert_eq!(up[17], down[17]);
        assert_eq!(down[9], "DOWN");
        assert_eq!(down[16], "SEM TESTE");
    }
    #[test]
    fn service_independent() {
        assert_eq!(demo(false, false)[27], "PARADO");
        assert_eq!(demo(false, false)[9], "UP");
    }
}
