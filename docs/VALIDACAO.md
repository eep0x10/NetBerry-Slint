# Verificação de bancada

O objetivo é uso diário em Raspberry Pi 3 com 1 GB. O painel mantém 640 × 480, renderização por software, uma coleta principal por vez e atualização de valores modificados. Os formulários não são recriados durante a leitura de fundo.

## Versão 0.2.0 candidata

| Ensaio | Resultado observado |
| --- | --- |
| Linux x86-64, Rust 1.101.0, Slint 1.19.1 | Compilação e 31 testes aprovados. |
| ARM64 release | Compilação direcionada a Cortex-A53, otimização de tamanho, LTO e binário sem símbolos de depuração. |
| QEMU, CPU Cortex-A53, Xvfb 640 × 480 | Versão, teste básico, abertura do painel e navegação nas janelas IPv4, captura, mapa e configurações. Todos com dados fictícios. |
| QEMU em contêiner limitado a 512 MiB e um núcleo, sem swap | Pico VmHWM de 62.444 KiB (61,0 MiB) e VmRSS observado de 41.024 KiB (40,1 MiB) nas duas leituras após navegação. Nenhum evento OOM ou processo morto pelo limite. |
| Setup | Sintaxe, ajuda e modo de verificação local conferidos. Não foi executada instalação de pacotes no Raspberry. |

A memória acima inclui o processo QEMU e não é consumo medido no Pi. Não inclui o servidor gráfico, o desktop ou processos externos iniciados por uma operação real. Não há benchmark de CPU no hardware.

Os testes cobrem parsers, validação, limites de comando, dados de demonstração, evidência de autenticação associada ao link, DNS híbrido com DHCP, taxas, nomes e portas. Não comprovam funcionamento com todo modelo de adaptador, todas as versões do NetworkManager ou equipamentos de terceiros.

Não foram realizadas alterações reais de MAC/IP/Wi-Fi, varreduras de rede, acionamento de Responder ou observação real de autenticação. Essas operações precisam de validação na instalação autorizada do usuário. LCD e toque físico também não foram testados.

## Como repetir no aparelho

1. Comece com o modo de demonstração e o roteiro em TESTE-PI3.md.
2. Use pgrep -x netberry para localizar a instância correta e top -p PID para acompanhar CPU/memória.
3. Leia VmRSS e VmHWM em /proc/PID/status, substituindo PID pelo número real. Compare após a partida e depois de 30 minutos.
4. Confira legibilidade, toque nos cantos, resposta dos botões, campos longos e preservação das edições.
5. Observe free -h, vcgencmd get_throttled e vcgencmd measure_temp. Registre a placa, o visor, a fonte, o sistema, a escala e os acessórios.
6. Em modo local, use acesso físico ao testar interrupções de rede. Não publique dados de ambientes privados.

Investigue crescimento contínuo de memória, uso de swap, demora no toque e subtensão antes do uso permanente.

## Medição histórica

A versão inicial 0.1 teve um ensaio curto em x86-64 com 28,5 MiB de memória residente e média de 0,7% de um núcleo durante 20 s. Esse resultado é histórico, de outro executável, e não deve ser usado como medida desta versão ou do Raspberry.

