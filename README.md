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

## Pacote ARM64 0.2.0 RC

[Baixar o pacote pronto e SHA256SUMS](https://github.com/eep0x10/NetBerry-Slint/releases/tag/v0.2.0-rc1) · [Testar no Pi 3](docs/TESTE-PI3.md) · [Paridade e integrações externas](docs/PARIDADE.md)

Extraia o pacote no Raspberry Pi OS Desktop de 64 bits. Dentro da pasta extraída:

~~~sh
bash scripts/setup.sh --runtime --tools --install
bash scripts/setup.sh --check --tools
netberry --version
netberry --self-test
netberry --demo --fullscreen
~~~

Não precisa compilar no Pi. O executável é direcionado ao Cortex-A53 e usa renderização por software. É uma versão candidata para teste no equipamento. Responder e a política original de transporte Tailscale são integrações externas que continuam dependendo da instalação v1.

![Painel 0.2 executado em emulação ARM64 com dados fictícios](docs/painel-0.2.png)

O vídeo de apresentação mostra uma revisão anterior. As funções atuais e suas dependências estão descritas nos guias desta versão.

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
bash scripts/setup.sh --runtime --tools
bash scripts/setup.sh --build
bash scripts/setup.sh --check --tools --build
~~~

Use runtime para dependências de execução e build para ferramentas de compilação. Rust tem instruções separadas exibidas pelo script. check faz verificações locais sem instalar; sem --build não exige Rust. Confira o plano APT, especialmente em um sistema com rede configurada.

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

Substitua os nomes pelos da sua placa. O padrão é wlan0 e eth1, com fallback para eth0 se eth1 não existir. Sem `--live`, os controles continuam simulados. Em modo local, `NETBERRY_DOMAIN` aceita um nome que você administra. Se omitido, não há consulta de domínio. A resolução usa a configuração do sistema e pode enviar uma consulta ao DNS configurado.

## Usar o painel

| Componente | Como ler e operar |
| --- | --- |
| Cabeçalho | Nome local, modelo, relógio e disponibilidade de acesso via Tailscale, SSH e política Wi-Fi. Não é um teste externo de internet. |
| Interfaces | Estado, IPv4, MAC e RX/TX em Kbps. Toque no Wi-Fi para escolher/conectar uma rede, no IP do cabo para o editor IPv4 ou no MAC para revisar uma mudança de identidade local. |
| Comunicação | Domínios, DNS pelo cabo e rota. Toque no Tailscale para detalhes, comandos SSH copiáveis e controle do serviço. |
| 802.1X e MACsec | SEM LINK e SEM PROVA são distintos. O observador passivo Rust é opcional no setup. Toque no cartão para solicitar reset da evidência da camada. |
| Rotas e serviços | Internet usa a rota padrão IPv4 da tabela principal. Interna mostra a primeira rota não padrão selecionada para a interface de cabo, por métrica. DIRETA indica ausência de gateway intermediário. |
| Portas locais | Primeiras três entradas do inventário TCP/UDP local. Toque na tabela para a lista completa. |
| Atualização | Pause e retome em Configurações. Leituras sequenciais sem sobreposição; consultas maiores usam cache. N/D indica indisponibilidade. |
| Rodapé | Capturar MAC observa cabeçalhos ARP; Mapa de rede descobre e inspeciona hosts locais; Terminal abre xterm; Configurações reúne pausa e diagnóstico. |

**Exercício sem rede.** Abra a demonstração, toque no interruptor do cabo e confirme Desativar. Confira o Wi-Fi ainda ativo e a mudança da rota interna. Repita para reconectar. Abra Rotas, feche e experimente pausar as atualizações.

![Demonstração com o cabo desligado](docs/sem-cabo.png)

**Administrar uma conexão local.** Use acesso físico. No editor IPv4, altere IP, prefixo/máscara, gateway ou DNS e revise antes de confirmar. Editar apenas gateway/DNS pode preservar DHCP. Há Original por campo e Original · DHCP. Um botão de teclado permite editar no visor. Edições pendentes não são sobrescritas pela coleta.

**Capturar e aplicar MAC.** Abra Capturar MAC, aguarde até dez segundos, selecione um resultado e revise Aplicar MAC. Também pode digitar um endereço no editor do MAC. Hostname é opcional e explícito. A associação fica local, fora do Git. Original restaura o MAC permanente e o hostname quando existe registro anterior. As operações podem interromper a rede.

**Descobrir e inspecionar.** Mapa de rede inicia descoberta limitada à rede conectada da interface. Informe CIDR para selecionar um trecho de até 256 endereços, ou use Vizinhos para consultar o cache. Selecione um IP e Inspecionar para portas TCP e serviços. Só execute em redes autorizadas.

**Privilégios.** Execute o painel como usuário normal. Para captura ARP e reset do observador, use sudo -v no mesmo terminal antes de iniciar netberry --live. O setup não cria permissões sudoers. Os controles NM/systemd dependem das permissões da sessão. Falta de autorização é exibida como erro.

**Integrações v1.** O painel de Responder lê estado e contadores numéricos e chama o auxiliar original quando instalado. Não instala o motor ou recria o helper privado ausente do repositório. SEM POLÍTICA no Tailscale indica que a política original de transporte não foi encontrada. Consulte [PARIDADE.md](docs/PARIDADE.md).

## Verificar a instalação

[Resultados de bancada e como medir consumo no Pi 3 de 1 GB](docs/VALIDACAO.md). A aplicação foi compilada para Linux x86-64 e ARM64. A versão ARM64 foi aberta em emulação Cortex-A53. LCD, toque físico e desempenho na placa ainda precisam de validação.

```sh
cargo test --locked -j 1
./target/debug/netberry --demo
```

Se a janela não abrir, confira DISPLAY e a presença do XWayland. Se faltar uma interface, confira os nomes com `ip -br link`. Para N/D, verifique o utilitário correspondente e as permissões. Para tela cortada ou toque deslocado, volte ao [diagnóstico do visor](docs/MONTAGEM.md).

**Limites da versão candidata.** Não houve teste físico do LCD, alteração real de perfis ou ensaio de conectividade no Pi. Captura e descoberta têm limites documentados de tempo e quantidade. Auxiliares privados da v1 não são reconstruídos automaticamente. Veja a [matriz de migração](docs/PARIDADE.md).

## Privacidade e contribuição

Esta distribuição parte de um histórico novo. Não publique capturas do modo local, perfis de rede, endereços de equipamentos, domínios internos, nomes de pessoas ou saídas de diagnóstico. Reproduza problemas com o modo de demonstração. Antes de enviar mudanças, confira os arquivos preparados no Git, execute os testes e valide as duas telas em 640 × 480.

O código da interface está em `src/ui.slint`, a leitura Linux em `src/monitor.rs` e o ciclo de execução em `src/main.rs`. O código desta edição é distribuído sob [GPL-3.0-only](LICENSE), utilizando a opção GPLv3 do Slint. As dependências mantêm suas próprias licenças, relacionadas em THIRD-PARTY-NOTICES.md no pacote. O código correspondente está neste repositório.
