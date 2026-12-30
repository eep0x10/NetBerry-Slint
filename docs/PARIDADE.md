# Estado da migração

Esta edição ainda não tem paridade integral com a v1. Operações reais de rede continuam sem teste no Raspberry.

| Recurso | Estado |
| --- | --- |
| IP, MAC, RX/TX, link, relógio e modelo | Presente |
| Configuração Wi-Fi e IPv4 | Editor externo do NetworkManager. Editor por campo, restauração por campo e teclado integrado da v1 ainda faltam. |
| MAC manual do próprio cabo | Toque no MAC, digite, revise e confirme. Altera o perfil Ethernet ativo. |
| Restaurar MAC permanente | Original, seguido de confirmação. |
| Mapa e MACs locais | IP, MAC e estado dos vizinhos IPv4 já conhecidos pelo Linux. Atualização sob demanda. |
| Descoberta ativa e investigação de hosts | Ausente. O auxiliar da v1 não acompanha o repositório original. |
| Captura de endereços por tráfego | Ausente. A tabela local não substitui a captura da v1. |
| Aplicar identidade capturada e associação MAC/hostname | Ausente. Alterar MAC manualmente não muda hostname. |
| Terminal | Externo em xterm, sem encaixe no painel. |
| Tailscale e cabo | Controle local com confirmação. Política de acesso completa e toggles persistentes da v1 ainda diferem. |
| DNS | Nome único em NETBERRY_DOMAIN. Seleção múltipla e teste de rota ETH1 da v1 ainda faltam. |
| Portas | Três portas TCP fixas. Inventário dinâmico TCP/UDP ainda falta. |
| 802.1X e MACsec | Sem prova. Observador e reset da v1 ainda não integrados. |
| Responder e contadores | Ausentes. |
| Atualização parcial e pausa | Presente |

## Administração local

Use acesso físico ao aparelho. Em modo local, toque no MAC do cabo, informe seis pares hexadecimais unicast, escolha Revisar alteração e confirme. O perfil ativo será atualizado e reativado pelo NetworkManager. Não há elevação automática. A reativação pode falhar após salvar o novo valor. Anote a configuração anterior antes de alterar.

Original configura a política permanent do NetworkManager. Em demonstração, essas ações são simuladas.

MACs locais e Mapa de rede mostram a mesma tabela. Só aparecem vizinhos conhecidos naquela interface. Tabela vazia não confirma ausência de equipamentos. Atualizar não inicia varredura. Evite compartilhar capturas reais com dados privados.

## Pré-requisitos

Execute como usuário normal no próprio Raspberry Pi.

```sh
bash scripts/setup.sh --runtime
bash scripts/setup.sh --build
bash scripts/setup.sh --check
```

Use runtime para executar e build para ferramentas de compilação. Rust é instalado separadamente como usuário normal, seguindo as instruções exibidas. check não escreve nem acessa internet, e retorna 1 para dependências ausentes, incluindo ferramentas de compilação.

O script aceita Debian e Raspberry Pi OS 64-bit e mostra o plano APT. Instalar o editor pode trazer NetworkManager, por isso confira o plano em sistemas com rede configurada. Não configura LCD, perfis de rede ou Tailscale. A sessão gráfica deve ter X11 ou XWayland.
