<div align="center">

# NetBerry · Rust + Slint

**Wi-Fi, cabo, rotas e serviços locais no mesmo visor de 640 × 480.**

![Linux](https://img.shields.io/badge/Linux-X11%20%2F%20XWayland-123245)
![Slint](https://img.shields.io/badge/Slint-1.19.1-088467)
![Modo inicial](https://img.shields.io/badge/in%C3%ADcio-demonstra%C3%A7%C3%A3o-0b5973)

[Montagem](#da-bancada-ao-primeiro-boot) · [Instalação](#instalar-e-compilar) · [Operação](#usar-o-painel) · [Testes](#verificar-a-instalação)

[![Do mascote em 3D ao painel no Raspberry Pi. Abra o vídeo com som.](docs/trailer.gif)](https://github.com/eep0x10/NetBerry-Slint/raw/refs/heads/main/docs/NetBerry.mp4)

**[▶ Conheça o NetBerry em 1 minuto · Com som · Full HD](https://github.com/eep0x10/NetBerry-Slint/raw/refs/heads/main/docs/NetBerry.mp4)**

*A logo e o conjunto placa–visor foram modelados em 3D. As telas vêm do aplicativo em modo de demonstração, com dados fictícios e trilha instrumental original.*

</div>

**No vídeo** · 00:08 Interfaces e IPv4 · 00:18 DNS e proteção · 00:27 Perda do cabo · 00:32 Rotas · 00:37 Serviços locais · 00:42 Controles e configurações

Uma edição experimental independente para Raspberry Pi e Linux. A tela nativa reúne duas interfaces, rotas, resolução de nomes, estado local do Tailscale e portas TCP em escuta. O desenho usa o renderizador por software do Slint. Não precisa de navegador, servidor web ou conta para abrir a demonstração.

**Comece pela demonstração.** Ela usa exemplos reservados para documentação e não lê nem altera a rede. As capturas abaixo vieram da própria aplicação. O modo local exige uma opção explícita.

## Da bancada ao primeiro boot

[Guia por etapas de montagem e diagnóstico do LCD](docs/MONTAGEM.md)

1. **Compre as peças.** Um Pi 3B ou 3B+, fonte micro-USB de 5 V e 2,5 A adequada à placa, microSD de 32 GB ou mais, leitor, teclado, mouse e monitor HDMI. Para um painel compacto, confira o [Waveshare 3.5inch HDMI LCD (E)](https://www.waveshare.com/product/3.5inch-hdmi-lcd-e.htm), SKU 21915, IPS 640 × 480. Confira o sufixo E. Se precisar de uma segunda Ethernet, inclua um adaptador USB com suporte Linux. A porta embutida costuma ser eth0.
2. **Prepare o cartão.** Faça backup. No [Raspberry Pi Imager](https://www.raspberrypi.com/software/), escolha a placa, Raspberry Pi OS (64-bit) com desktop e o microSD correto. A gravação apaga o destino. Configure conta, senha, idioma, teclado, fuso e Wi-Fi, grave, verifique e ejete. Recomendamos o desktop padrão por ter sessão gráfica e ferramentas de ajuste de tela. A edição Lite requer configuração adicional.
3. **Ligue o visor com tudo desligado.** Insira o cartão, conecte HDMI e, na montagem USB proposta, selecione USB na placa do visor e ligue Power&Touch ao Pi com cabo USB de dados. Isole os contatos pogo. Não misture essa montagem com alimentação por GPIO. Ligue teclado, mouse e por último a fonte. A receita I2C do fabricante é diferente. Confira a revisão física e o [guia completo](docs/MONTAGEM.md) antes de energizar.
4. **Configure o desktop.** Em Preferências → Control Centre → Screens ou Screen Configuration, selecione HDMI, paisagem, 640 × 480 e escala 1. Use uma frequência oferecida pela tela. Se o modo faltar, confira cabo, EDID e manual do modelo antes de mudar o boot. Teste o toque no centro e nos quatro cantos. Um cabo só de carga não transmite o toque.
5. **Abra o terminal no próprio desktop.** Confirme que `uname -m` indica `aarch64`, `getconf LONG_BIT` retorna 64 e `echo "$DISPLAY"` mostra um display X11 ou XWayland. Para compilação, prefira um computador Linux ARM64 com mais memória. O Pi 3 tem apenas 1 GB e pode ficar sem RAM durante a compilação.

## Instalar e compilar

O script de pré-requisitos deve ser executado no Raspberry Pi como usuário normal.

~~~sh
bash scripts/setup.sh --runtime
bash scripts/setup.sh --build
bash scripts/setup.sh --check
~~~

Use runtime para dependências de execução e build para ferramentas de compilação. Rust tem instruções separadas exibidas pelo script. check faz verificações locais sem instalar. Confira o plano APT, especialmente em um sistema com rede configurada.

[Funções recuperadas, instruções de MAC e diferenças ainda existentes em relação à v1](docs/PARIDADE.md)

Em Raspberry Pi OS com desktop ou Debian compatível, use uma conta normal. Os pacotes de desenvolvimento são necessários na máquina de compilação.

```sh
sudo apt update
sudo apt install git curl ca-certificates build-essential pkg-config libfontconfig1-dev \
  libxkbcommon-dev libxkbcommon-x11-0 libx11-xcb1 libxcb-shape0 libxcb-xfixes0 \
  libxrandr2 libxi6 libxcursor1 libxinerama1 fonts-dejavu-core xwayland iproute2
```

Verifique `nmcli --version` e `command -v nm-connection-editor`. Em sistemas que já usam NetworkManager, instale o editor se faltar com `sudo apt install network-manager-gnome`. Evite trocar o gerenciador de rede de uma máquina acessada remotamente. O indicador opcional de Tailscale depende da [instalação oficial](https://tailscale.com/download/linux) e de uma sessão configurada separadamente.

Instale o Rust estável seguindo [rustup](https://rustup.rs/). Abra outro terminal ou carregue o ambiente na sessão atual. A compilação desta edição usou Rust 1.101.0 e o arquivo Cargo.lock incluído.

```sh
. "$HOME/.cargo/env"
rustc --version
git clone https://github.com/eep0x10/NetBerry-Slint.git
cd NetBerry-Slint
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -j 1
./target/debug/netberry --demo
```

O primeiro build baixa dependências. O parâmetro `-j 1` reduz o paralelismo. Se houver falta de RAM, use outra máquina ARM64 com distribuição compatível e copie somente o executável para o Pi com as bibliotecas de execução instaladas. Um executável x86-64 não roda nativamente no Pi. Se baixar o ZIP do GitHub, extraia-o e entre na pasta que contém Cargo.toml em vez de clonar.

### Abrir no LCD

```sh
./target/debug/netberry --demo --fullscreen
```

Use Alt+F4 para fechar na sessão gráfica. A janela normal é fixa, então barras do desktop podem ocupar espaço em monitores de 640 × 480. Use o modo de tela cheia no visor. Para ver o cenário sem cabo e depois o estado local, execute um comando de cada vez.

```sh
./target/debug/netberry --disconnected
ip -br link
NETBERRY_WIFI=wlan0 NETBERRY_ETH=eth0 ./target/debug/netberry --live --fullscreen
```

Substitua os nomes pelos da sua placa. O padrão é wlan0 e eth1. Sem `--live`, os controles continuam simulados. Em modo local, `NETBERRY_DOMAIN` aceita um nome que você administra. Se omitido, não há consulta de domínio. A resolução usa a configuração do sistema e pode enviar uma consulta ao DNS configurado.

## Usar o painel

| Componente | Como ler e operar |
| --- | --- |
| Cabeçalho | Nome local, modelo, relógio e acesso. ONLINE representa rota padrão com interface ativa. Não comprova internet ou acesso remoto. |
| Interfaces | Confira estado, IPv4, MAC, recepção e envio. A taxa precisa de duas leituras. Toque em Wi-Fi ou cabo para abrir detalhes. Em modo local, o botão abre o editor de conexões do sistema. |
| Comunicação | Toque em Domínios internos para entender a consulta. UP indica resolução local. A linha do Tailscale mostra o endereço da interface quando disponível. IP LOCAL não garante comunicação com outro aparelho. |
| 802.1X e MACsec | SEM LINK indica ausência do enlace. SEM PROVA não confirma nem descarta proteção. Esta edição não identifica esses protocolos por inspeção de tráfego. |
| Rotas e serviços | Internet usa a rota padrão IPv4 da tabela principal. Interna mostra a primeira rota não padrão selecionada para a interface de cabo, por métrica. DIRETA indica ausência de gateway intermediário. |
| Portas locais | Acompanha TCP 22, 53 e 80 em /proc/net/tcp e tcp6. ESCUTA descreve o próprio aparelho. Os nomes de serviço são referências convencionais. |
| Atualização | Toque para congelar ou retomar o painel. As leituras locais são sequenciais, com intervalo mínimo de dois segundos entre inícios. N/D indica dado indisponível. |
| Rodapé | MACs locais e Mapa de rede mostram vizinhos conhecidos pelo sistema. Terminal abre xterm. Configurações mostra o modo, os nomes de interface e o controle de atualização. Feche pelo botão ou pelo ×. |

**Exercício sem rede.** Abra a demonstração, toque no interruptor do cabo e confirme Desativar. Confira o Wi-Fi ainda ativo e a mudança da rota interna. Repita para reconectar. Abra Rotas, feche e experimente pausar as atualizações.

![Demonstração com o cabo desligado](docs/sem-cabo.png)

**Administrar uma conexão local.** Use o aparelho presencialmente. No editor de conexões, escolha o perfil correto. Para endereço automático escolha IPv4 → Automático (DHCP). Para um endereço fixo, anote a configuração anterior e use apenas endereço, prefixo, gateway e DNS atribuídos pelo administrador. Salve e confira a nova leitura após reativar o perfil. Para voltar, restaure os valores anotados. O editor é externo e pode precisar de um monitor maior.

Em modo local, os interruptores pedem confirmação. O cabo usa as operações de conectar e desconectar do NetworkManager. Tailscale inicia ou para o serviço tailscaled com systemd. Essas operações podem interromper a sua sessão remota. O sistema determina as permissões. Não inicie o painel como root. O painel não instala serviços nem altera a política de autorização. Verifique o estado após o próximo ciclo. Um comando aceito não garante conectividade.

## Verificar a instalação

[Resultados de bancada e como medir consumo no Pi 3 de 1 GB](docs/VALIDACAO.md). A aplicação foi compilada para Linux x86-64 e ARM64. A versão ARM64 foi aberta em emulação Cortex-A53. LCD, toque físico e desempenho na placa ainda precisam de validação.

```sh
cargo test --locked -j 1
./target/debug/netberry --demo
```

Se a janela não abrir, confira DISPLAY e a presença do XWayland. Se faltar uma interface, confira os nomes com `ip -br link`. Para N/D, verifique o utilitário correspondente e as permissões. Para tela cortada ou toque deslocado, volte ao [diagnóstico do visor](docs/MONTAGEM.md).

**Limites da edição experimental.** O editor de rede é externo. O terminal é externo. A edição permite MAC manual no próprio cabo e restauração do endereço permanente. O mapa usa o cache local de vizinhos. Descoberta ativa, captura de credenciais e clonagem de hostname não estão disponíveis. Os dados de exemplo não comprovam o funcionamento dos sensores, do toque ou da rede de uma placa real.

## Privacidade e contribuição

Esta distribuição parte de um histórico novo. Não publique capturas do modo local, perfis de rede, endereços de equipamentos, domínios internos, nomes de pessoas ou saídas de diagnóstico. Reproduza problemas com o modo de demonstração. Antes de enviar mudanças, confira os arquivos preparados no Git, execute os testes e valide as duas telas em 640 × 480.

O código da interface está em `src/ui.slint`, a leitura Linux em `src/monitor.rs` e o ciclo de execução em `src/main.rs`. Confira as [condições de uso do Slint](https://slint.dev/pricing) antes de redistribuir um produto embarcado.
