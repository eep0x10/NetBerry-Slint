# Verificação de bancada

O objetivo é leitura diária em Raspberry Pi 3 com 1 GB de RAM. O painel usa janela de 640 × 480, renderização por software e um modelo mantido em memória. As atualizações entregam ao Slint apenas valores diferentes. Não há animação contínua, navegador nem histórico gravado em disco.

## Evidência disponível

| Ensaio | Resultado |
| --- | --- |
| Linux x86-64, Rust 1.101.0 e Slint 1.19.1, perfil dev sem símbolos de depuração | Compilação e sete testes unitários aprovados. |
| Demonstração em Xvfb, 640 × 480 | Foram verificados os quatro resumos, os detalhes de Wi-Fi, cabo e domínio, a pausa, a simulação do Tailscale e a desconexão e reconexão do cabo. |
| AArch64, compilação cruzada em Debian Bookworm | Executável aberto com QEMU em modo de usuário, CPU Cortex-A53 emulada. Tela inicial e janela Interfaces observadas por X11. |
| Linux x86-64, modo local, contêiner com 512 MiB e um núcleo, sem swap | Pico de memória residente do processo de 29.140 KiB (28,5 MiB). Em uma janela de aproximadamente 20 s após inicialização foram usados 14 ticks de CPU a 100 Hz, incluindo filhos já encerrados, aproximadamente 0,7% de um núcleo. |

O ambiente de medição não tinha todos os serviços, perfis ou interfaces da placa. A memória não inclui o servidor gráfico, o desktop, os processos filhos nem a compilação. O teste curto não estima consumo no ARM. Não houve troca real de perfil, acionamento de serviço do sistema nem teste físico do LCD.

## Como repetir no aparelho

1. Feche outras instâncias. Inicie o aplicativo no desktop com o modo que pretende avaliar.
2. Em outro terminal, identifique o processo com `pgrep -x netberry`. Se houver mais de um, escolha a instância correta.
3. Use `top -p NUMERO` e `grep -E 'VmRSS|VmHWM' /proc/NUMERO/status`, substituindo NUMERO pelo PID. Registre memória atual e pico depois da partida e novamente após 30 minutos. Veja a memória disponível do sistema com `free -h`.
4. Confira toque nos cantos, legibilidade a distância normal, tempo de abertura dos resumos e preservação da tela durante atualização. Repita com Wi-Fi e cabo em estados diferentes. Use acesso físico ao testar interrupções de rede.
5. Confira alimentação e temperatura com `vcgencmd get_throttled` e `vcgencmd measure_temp`. Registre modelo, sistema, escala e acessórios. Não publique saídas contendo dados de rede.

Investigue crescimento contínuo da memória, demora no toque, uso de swap ou subtensão antes de deixar o aparelho em operação permanente.
