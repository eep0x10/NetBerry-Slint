# Migração da v1 para Rust — 0.2.0 RC

A referência de código é a v1 em 3afd804. Esta edição mantém o painel de 640 × 480 e as quatro áreas principais. Os novos formulários usam o mesmo estilo e têm teclado local para toque.

**O pacote é candidato a teste no aparelho.** A compilação e a execução em emulação não substituem teste no Raspberry Pi 3 físico. Também há integrações da instalação original que não pertenciam ao repositório v1 e continuam exigindo os auxiliares originais.

| Função da v1 | Implementação atual |
| --- | --- |
| Interfaces, IP, MAC, link, DHCP/manual e RX/TX | Rust; taxas em Kbps com janela de até 10 s. Sem cabo, sem IP e indisponível são estados distintos. |
| IPv4 integrado | IP, máscara/prefixo, gateway e DNS; aplicação com revisão, validação, backup em memória, conferência do perfil e tentativa de rollback. |
| Original por campo e DHCP | Botões separados e restauração dos quatro campos. Restaurar máscara manual exige lease DHCP disponível. |
| Manter edições pendentes | Coletas de fundo atualizam o painel, sem sobrescrever o formulário. Atualizar leitura é uma ação explícita. |
| Wi-Fi integrado | Lista, sinal, segurança, perfil salvo, rede aberta, WPA/SAE e senha por stdin. Enterprise precisa de perfil pré-configurado, como na v1. |
| Teclado no visor | Números, letras, maiúsculas, símbolos, espaço e apagar. Também aceita teclado físico. |
| Capturar MAC | Observação passiva de cabeçalhos ARP na interface escolhida, sem modo promíscuo. Janela de até 10 s/64 quadros; não salva pacotes. Não é reprodução do auxiliar privado contínuo da instalação original. |
| Aplicar MAC observado ou digitado | Seleção na lista, revisão e confirmação. Modifica apenas o perfil Ethernet escolhido e o reativa pelo NetworkManager. |
| Hostname associado ao MAC | Opcional no editor de MAC. As associações criadas pelo usuário ficam em configuração privada local, fora do repositório. Selecionar um MAC conhecido reaproveita a associação registrada. |
| Original de MAC/hostname | Política permanent do NetworkManager e restauração do hostname quando há registro local. A restauração não pode reconstruir um registro antigo ausente. |
| Mapa de rede | Descoberta por nmap ao abrir o mapa, IPv4 ligado à interface selecionada. Até 256 endereços privados/de documentação por operação, para limitar trabalho no Pi 3. Também oferece cache de vizinhos. |
| Inspecionar host | Seleção, confirmação e consulta TCP com identificação leve de serviços. Sem scripts NSE. Não reproduz enriquecimentos não documentados do antigo auxiliar privado. |
| Portas locais | Inventário de sockets TCP/UDP IPv4/IPv6 do próprio Pi; primeiras três entradas na tela e lista completa ao tocar na tabela. |
| Domínios | Lista configurável, inclusão/remoção, consulta pelo DNS do cabo usando seu IPv4 de origem e conferência de rota. A configuração local fica fora do Git. |
| Tailscale e SSH | Estado do próprio aparelho, MagicDNS, transporte, comandos SSH copiáveis e leitura da política Wi-Fi original quando instalada. Não lê a lista de peers. |
| Tailscale/cabo persistentes | enable/disable do serviço e autoconexão do perfil NM, com confirmação e tentativa de restauração da autoconexão em falha. |
| 802.1X/MACsec | Observador passivo Rust opcional, apenas eventos de cabeçalho. Estado associado a link/MAC/interface; reset por camada. Compatível com o estado legado em eth1. |
| Responder | Painel, botões, estado e contadores numéricos read-only integrados ao serviço/auxiliar original. O motor Responder e o helper red-team-ops-responder-control não estão no repositório v1, não foram recriados nem instalados automaticamente. |
| Terminal | xterm externo ajustado ao visor, como janela do sistema. |
| Pausa | Disponível em Configurações; não ocupa o lugar do Responder. |

## Dependências externas que impedem afirmar paridade total

O controle original de Responder e a política de transporte Wi-Fi/Tailscale dependem de serviços e auxiliares que não foram incluídos na cópia v1. Na ausência deles, o painel mostra INDISP. ou SEM POLÍTICA. Não há uma implementação fictícia substituindo essas dependências.

Os antigos auxiliares de captura/aplicação/mapa também não acompanhavam a v1. A edição Rust fornece alternativas próprias com limites explícitos, listadas acima. Paridade exata com os comportamentos privados exige acesso a esses auxiliares e teste na instalação original.

## Operação e permissões

Execute o painel como usuário normal dentro da sessão gráfica. Para captura ARP e reset do observador, autorize sudo no mesmo terminal com sudo -v antes de iniciar o painel. Nenhuma regra sudoers é criada. Ausência de autorização produz erro e não abre o painel como root.

Mudanças de rede exigem acesso local porque podem interromper a sessão remota. Registre a configuração anterior. O backend informa quando um valor foi salvo, mas a reativação falhou. Não há promessa de rollback perfeito se o sistema ou a conexão falharem durante a restauração.

Em --demo, todas as operações são simuladas com dados reservados para documentação.

