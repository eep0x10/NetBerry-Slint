# Montagem do NetBerry Slint no Raspberry Pi 3

Este guia prepara o computador, o visor e o toque antes de instalar o aplicativo. O alvo é uma área útil de **640 × 480 pixels, em paisagem, com escala 1**. A instalação e a execução do aplicativo Rust/Slint estão no [README](../README.md).

**Estado de validação:** roteiro elaborado com documentação dos fabricantes. A montagem, a negociação de vídeo, o reconhecimento USB e o desempenho no Raspberry Pi precisam ser confirmados no equipamento físico. Este documento não relata um teste de bancada realizado.

## 1. O que comprar

| Item | Especificação para esta montagem | Conferência antes da compra |
| --- | --- | --- |
| Computador | Raspberry Pi **3 Model B ou 3 Model B+** | Confira o nome impresso na placa. |
| Visor | Waveshare **3.5inch HDMI LCD (E)**, **SKU 21915**, IPS, **640 × 480**, toque capacitivo | Confira a letra **(E)** e o SKU; existem outros visores de 3,5 polegadas com resolução e conexão diferentes. |
| Fonte do Pi | Fonte confiável **5 V / 2,5 A**, com saída **micro-USB** | O conector de alimentação do Pi 3 não é USB-C. Prefira fonte apropriada ao Pi e cabo curto de boa qualidade. |
| Cartão | microSD de **32 a 64 GB**, de procedência confiável | 32 GB é o ponto de partida deste projeto; 64 GB dá mais espaço para ferramentas e compilação. |
| Leitor | Leitor microSD USB para o PC | Pode ser um leitor SD com adaptador microSD. |
| Vídeo | Cabo **HDMI tipo A macho → HDMI tipo A macho** | O Pi 3 usa HDMI de tamanho normal. Confira também o conector do exemplar do visor. |
| Toque e alimentação do visor | Cabo **USB-A → USB-C com dados** | Cabo somente de carga pode iluminar o visor sem transmitir o toque. |
| Configuração inicial | Teclado e mouse USB | Mantenha-os disponíveis até validar o toque e a aplicação. |
| Proteção e suporte | Base isolante, suporte ou gabinete compatível, com ventilação | Não deixe placas ou pinos encostarem em metal. Confira dimensões e acesso aos conectores antes de encomendar gabinete. |

A identificação e as características do visor constam na [página do produto Waveshare](https://www.waveshare.com/product/3.5inch-hdmi-lcd-e.htm) e na [página alternativa do mesmo produto](https://www.waveshare.com/3.5inch-hdmi-lcd-e.htm). Confirme com o vendedor quais cabos e espaçadores acompanham a unidade; não presuma que o anúncio inclui todos os itens da tabela.

O HDMI padrão do Pi 3, a alimentação de 5 V / 2,5 A e o armazenamento mínimo recomendado para o desktop são documentados no [guia inicial da Raspberry Pi](https://www.raspberrypi.com/documentation/computers/getting-started.html). Comprar 64 GB é uma escolha de folga para este projeto, não um requisito do visor.

## 2. Entenda as três conexões

```text
Fonte 5 V / 2,5 A ── micro-USB ──► alimentação do Raspberry Pi 3

Raspberry Pi 3 HDMI ── HDMI ──► entrada HDMI do visor

Raspberry Pi 3 USB-A ── USB com dados ──► USB-C “Power&Touch” do visor
                                           chave de toque: USB
```

O HDMI transporta a imagem. O USB fornece alimentação ao visor e transporta o toque. A fonte micro-USB alimenta o Pi, que também passa a sustentar a carga do visor pela porta USB.

**Esta montagem usa a chave em USB e não utiliza GPIO, pogo pins ou I2C.** Monte o visor ao lado do Pi ou em suporte que mantenha os contatos de mola afastados da placa. Não encaixe o conjunto sobre o Pi seguindo uma foto de montagem por pogo, nem conecte cabos ao cabeçalho GPIO.

A [wiki oficial do visor](https://www.waveshare.com/wiki/3.5inch_HDMI_LCD_%28E%29) documenta a seleção USB e a conexão Power&Touch para outros computadores. Sua receita específica para Raspberry Pi usa I2C/pogo e configurações distintas. Usar o caminho USB no Pi é a escolha de integração deste projeto e exige a validação descrita abaixo; não constitui uma montagem física já homologada aqui.

## 3. Prepare o cartão no PC

1. Salve em outro local qualquer arquivo que deseje preservar no cartão. A gravação do sistema apaga seu conteúdo.
2. Instale o **Raspberry Pi Imager** obtido pelo site oficial da Raspberry Pi.
3. Conecte o leitor com o microSD ao PC.
4. No Imager, selecione o dispositivo **Raspberry Pi 3** correspondente ao seu modelo.
5. Escolha **Raspberry Pi OS com Desktop, 64-bit**. Confira a descrição: precisa incluir ambiente gráfico. Evite selecionar Lite para este roteiro.
6. Selecione o cartão pelo tamanho e pelo dispositivo correto. Confira novamente antes de gravar, especialmente se houver discos externos conectados.
7. Na personalização, defina seu próprio usuário e senha. Ajuste idioma, teclado, fuso horário e país de Wi-Fi. Se desejar Wi-Fi, informe sua rede local; Ethernet também serve para a configuração inicial.
8. Acesso remoto não é necessário para este guia. Mantenha a configuração inicial simples.
9. Grave a imagem e aguarde a verificação do Imager. Ejete o cartão pelo sistema antes de removê-lo.

Os nomes e a ordem das telas podem mudar entre versões do Imager. A referência é a [instalação oficial com Imager](https://www.raspberrypi.com/documentation/computers/getting-started.html#install-an-operating-system). A edição Desktop e o suporte do Raspberry Pi 3 à arquitetura de 64 bits estão descritos em [Raspberry Pi OS: edições e arquitetura](https://www.raspberrypi.com/documentation/computers/os.html).

## 4. Ligue o hardware pela primeira vez

1. Deixe a fonte fora da tomada e o Pi sem alimentação.
2. Coloque o Pi e o visor em superfícies isolantes e estáveis. Não pressione o vidro nem apoie peso sobre os conectores.
3. No verso do visor, coloque o seletor de interface de toque em **USB**. Faça isso com o equipamento desligado.
4. Insira o microSD no Pi sem forçar.
5. Conecte o cabo HDMI entre o Pi e o visor.
6. Conecte o USB-A em uma porta USB do Pi e o USB-C na porta **Power&Touch** do visor.
7. Conecte teclado, mouse e, se for usar, Ethernet.
8. Conecte a fonte à entrada **micro-USB de alimentação do Pi** e então à tomada.
9. Aguarde a inicialização e conclua eventuais telas de boas-vindas. Use o mouse enquanto o toque ainda não estiver validado.

Se houver uma atualização inicial do sistema, aguarde sua conclusão e reinicie quando solicitado. Não retire o cartão ou a alimentação durante a gravação. Para desligar depois, use a opção de desligamento do desktop, aguarde o término e só então retire a fonte.

## 5. Ajuste a imagem antes do aplicativo

O objetivo é que o próprio desktop esteja correto antes de abrir o NetBerry.

1. Abra as preferências de tela. Nas versões atuais, procure **Preferences → Control Centre → Screens**. Versões anteriores podem usar **Screen Configuration**.
2. Selecione o visor conectado por HDMI.
3. Escolha **640 × 480** entre os modos disponíveis.
4. Use a frequência oferecida para esse modo pelo sistema/visor. Não copie uma frequência de outro modelo de tela.
5. Escolha orientação **Normal**, em paisagem, e escala **1.0 / 100%**.
6. Aplique e confirme apenas se a imagem estiver estável e totalmente visível. Se ficar ilegível, aguarde a reversão automática quando disponível.
7. Confirme que não há espelhamento ou rotação indesejada. Mantenha o visor como única tela durante a validação.

A configuração de resolução, orientação e escala e a negociação por **EDID** estão descritas na [documentação de telas da Raspberry Pi](https://www.raspberrypi.com/documentation/computers/configuration.html#configure-display-settings). EDID é a informação que o monitor fornece sobre os modos de vídeo aceitos. O painel ser fisicamente 640 × 480 não garante que essa seja a resolução selecionada automaticamente.

### Se 640 × 480 não aparecer

Primeiro desligue corretamente, confira HDMI e USB, reconecte-os e inicialize com o visor já conectado. Teste outro cabo HDMI e, para isolar a falha, um monitor HDMI conhecido. Registre qual combinação apresentou imagem.

Para consultar o que o kernel detectou, abra o Terminal do próprio desktop e execute:

```sh
for porta in /sys/class/drm/card*-HDMI-A-*; do
    [ -d "$porta" ] || continue
    printf '\n%s\n' "$porta"
    cat "$porta/status"
    cat "$porta/modes"
    wc -c < "$porta/edid"
done
```

É uma consulta local: não altera a tela. `connected` indica uma conexão detectada; a lista de modos mostra resoluções expostas ao sistema, não qual está ativa. O tamanho do arquivo EDID acima de zero indica dados presentes, mas não prova que eles são corretos. Confirme o modo ativo nas preferências de tela.

Se o modo continuar ausente ou o EDID vier vazio, leve essas informações, a revisão impressa no visor e a versão do sistema ao suporte do fabricante. **Não há uma linha de timings customizados validada neste pacote.** Não aplique automaticamente `hdmi_cvt`, `hdmi_mode`, overlays I2C ou arquivos de outro visor. Receitas antigas podem pertencer à pilha de vídeo anterior ou ao caminho pogo/I2C, enquanto este roteiro usa desktop moderno e USB.

## 6. Valide orientação e toque

Com teclado e mouse ainda conectados:

1. Toque no centro de um botão grande do desktop. A ação deve acontecer sob o dedo.
2. Repita perto de cada um dos quatro cantos, usando elementos visuais seguros.
3. Arraste uma janela pela barra de título para verificar continuidade do movimento.
4. Se a imagem estiver invertida fisicamente, corrija a orientação da tela pelas preferências e repita os cinco pontos. Para o NetBerry, preserve a área em paisagem de 640 × 480.
5. Reinicie e repita o teste para confirmar que as configurações persistiram.

Se o toque atuar no canto oposto, em outro eixo ou longe do dedo, há um problema de orientação ou mapeamento. Corrija a associação do dispositivo à tela quando essa opção existir no configurador. Não comece por copiar matrizes de calibração aleatórias.

O NetBerry deste pacote usa **X11**, inclusive por **XWayland** quando o desktop é Wayland. Portanto, teste também o toque dentro do aplicativo depois de seguir o README: funcionar no desktop não prova que todos os eventos chegam corretamente à janela Slint. Utilitários de configuração X11, como `xinput` e `xrandr`, não devem ser tratados como configuração global de um desktop Wayland.

Para registrar a sessão em uso, execute no Terminal aberto dentro do desktop:

```sh
printf 'Sessão: %s\n' "$XDG_SESSION_TYPE"
printf 'DISPLAY: %s\n' "$DISPLAY"
uname -m
```

`aarch64` é a arquitetura esperada para esta instalação de 64 bits. Em uma sessão Wayland, uma variável `DISPLAY` preenchida é um indício de disponibilidade de XWayland; a prova final é abrir e interagir com o aplicativo. Siga o README para dependências e seleção do backend.

## 7. Diagnóstico rápido

| Sintoma | Próxima verificação |
| --- | --- |
| Nada acende | Confira a fonte do Pi, seu conector micro-USB e o cabo USB Power&Touch. |
| Visor acende, mas fica sem sinal | Confira HDMI nas duas pontas; inicialize com os cabos conectados; teste outro cabo e outro monitor. |
| Imagem aparece, mas não existe toque | Confira chave em USB, porta Power&Touch e cabo com dados. Teste outra porta USB e outro cabo conhecido. |
| Toque deslocado ou invertido | Confira orientação, escala e associação à tela; repita centro e quatro cantos. |
| Aplicativo cortado ou grande demais | Confira desktop em 640 × 480, escala 1 e configurações de escala do aplicativo no README. Uma janela com bordas e painel do desktop pode ter menos área útil que a tela. |
| Desktop funciona, aplicativo não abre | Confira as dependências e o backend do README. Execute dentro da sessão gráfica com acesso a `DISPLAY`. |
| Pisca, reinicia ou mostra aviso de alimentação | Confira fonte, cabos e periféricos. Desligue antes de rearranjar a montagem. Não atribua o problema ao software sem isolar a alimentação. |
| A tela apaga após algum tempo | Confira a opção de economia/blanking nas preferências; teste se mouse ou toque a desperta antes de diagnosticar falha elétrica. |

Para observar o reconhecimento local do USB, compare a saída de `lsusb` com o visor conectado e desconectado. Se o comando não estiver instalado, essa ausência não é evidência de defeito do visor. Um dispositivo listado também não prova, sozinho, que o toque está calibrado.

## 8. Checklist para encerrar a montagem

- [ ] SKU, modelo do Pi e cabos conferidos.
- [ ] Fonte micro-USB apropriada e placas protegidas contra contato acidental.
- [ ] HDMI e USB Power&Touch conectados; chave em USB; pogo/GPIO sem contato.
- [ ] Raspberry Pi OS Desktop 64-bit inicia sem falhas observadas.
- [ ] Desktop em 640 × 480, paisagem e escala 1.
- [ ] Centro, cantos e arraste respondem corretamente ao toque.
- [ ] Configurações persistem depois de reiniciar.
- [ ] Aplicativo instalado pelo README, visível por inteiro e com toque testado na própria janela.
- [ ] Desligamento pelo sistema funciona antes de retirar a alimentação.

Marque somente o que foi observado no equipamento. Para uma ocorrência, anote modelo/revisão do visor, modelo do Pi, edição do sistema, tipo de sessão, resolução ativa e passo exato que reproduz o problema. Isso separa uma falha de montagem de uma limitação ainda não validada do aplicativo.
