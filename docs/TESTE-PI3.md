# Testar o pacote ARM64 no Raspberry Pi 3

Requer Raspberry Pi OS Desktop de 64 bits, sessão X11 ou XWayland e bibliotecas glibc 2.36 ou mais recentes. A resolução lógica é 640 × 480. Para peças, montagem e ajustes de LCD, consulte MONTAGEM.md.

## Preparar

Baixe o pacote NetBerry-0.2.0-linux-arm64.tar.gz e SHA256SUMS da mesma release. No terminal da sessão gráfica, dentro da pasta dos downloads:

~~~sh
sha256sum -c SHA256SUMS
tar -xzf NetBerry-0.2.0-linux-arm64.tar.gz
cd NetBerry-0.2.0-linux-arm64
bash scripts/setup.sh --runtime --tools --install
bash scripts/setup.sh --check --tools
netberry --version
netberry --self-test
netberry --demo --fullscreen
~~~

A verificação de checksum compara os arquivos da release; ela não substitui verificação da origem do download. O pacote contém o executável, setup, unidade de observação opcional e guias. Não precisa compilar no Pi.

O modo --check verifica somente runtime, salvo se também receber --build. Falta de Rust não bloqueia um pacote já compilado. Instalar o editor NetworkManager pode interferir em um sistema que já usa outro gerenciador, portanto revise o plano APT.

## Demonstração sem rede

1. Abra IPv4 do cabo. Edite o DNS e confira que o valor permanece após alguns segundos. O ícone de teclado abre o teclado de toque.
2. Confira Wi-Fi, seleção de rede, senha oculta e Rebuscar.
3. Abra Capturar MAC. Selecione um resultado fictício, escolha Aplicar MAC e confira a confirmação.
4. Abra Mapa de rede, escolha um host fictício e Inspecionar. Confira o retorno.
5. Confira Domínios, portas TCP/UDP, detalhes do Tailscale e Configurações.
6. Pause e retome. Feche o painel com Alt+F4 na sessão gráfica.

## Estado real do próprio aparelho

Confira os nomes da placa com ip -br link. O padrão prefere eth1, ou eth0 se eth1 não existir; Wi-Fi usa wlan0. Para escolher explicitamente:

~~~sh
sudo -v
NETBERRY_ETH=eth0 NETBERRY_WIFI=wlan0 netberry --live --fullscreen
~~~

Troque eth0 por eth1 se usar um segundo adaptador Ethernet. Teste a captura e o mapa somente na rede onde você tem autorização. A captura aguarda cabeçalhos ARP por até dez segundos; lista vazia não comprova ausência de dispositivos.

O mapa ativo se limita à rede ligada à interface e a até 256 endereços por operação. Para uma rede maior, informe um CIDR menor no campo. A investigação de serviços pode levar até 40 s. Fechar o mapa solicita interrupção do processo.

## Observador passivo opcional

Depois de instalar o binário, configure a interface correta:

~~~sh
bash scripts/setup.sh --observer eth0
systemctl status netberry-auth@eth0.service
~~~

O serviço precisa de CAP_NET_RAW, observa somente os cabeçalhos e grava eventos em /run/netberry. Não grava quadros, certificados, identidades ou conteúdo de autenticação. SEM PROVA significa ausência de evidência disponível, e não ausência de proteção.

Para desativar e remover a inicialização automática:

~~~sh
sudo systemctl disable --now netberry-auth@eth0.service
~~~

## Integrações antigas

Tailscale e OpenSSH são configurados separadamente. O painel não instala autenticação ou chaves. A política Wi-Fi/Tailscale e o auxiliar Responder da v1 precisam ser fornecidos pela instalação original. Consulte PARIDADE.md. Instalar somente os pacotes APT não recria esses serviços privados.

## Memória e estabilidade

No Pi, observe o PID com pgrep -x netberry e use top -p PID, substituindo PID pelo número correto. Registre memória e latência após iniciar e após 30 minutos. Confira se não há crescimento contínuo, swap, travamentos ou subtensão. O executável foi compilado para Cortex-A53; os ensaios em emulação não constituem benchmark da placa real.

Não compartilhe capturas do modo local com IPs, MACs, domínios ou nomes de ambientes privados.

