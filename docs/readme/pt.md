<p align="center"><img src="../images/banner.png" alt="AllPeripheral: um único aplicativo local para teclados, mouses, headsets e controles de marcas diferentes" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">Baixar</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">Demonstração ao vivo</a> ·
  <a href="../devices.md">Dispositivos compatíveis</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">Conte sobre o seu dispositivo</a> ·
  <a href="../verify.md">Confira por conta própria</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <a href="zh.md">简体中文</a> · <a href="ja.md">日本語</a> · <a href="ko.md">한국어</a> · <a href="de.md">Deutsch</a> · <a href="fr.md">Français</a> · <a href="it.md">Italiano</a> · <b>Português</b> · <a href="ru.md">Русский</a>
</p>

*Esta é uma tradução do README em inglês, que é o que vale em caso de diferença. [Correções](../../CONTRIBUTING.md) são bem-vindas.*

Ter um teclado de uma marca, um mouse de outra e um headset de uma terceira costuma significar três programas, cada um com seus próprios serviços rodando em segundo plano. O AllPeripheral é uma alternativa gratuita e de código aberto: um único serviço pequeno no seu computador, com uma página para configurar todos eles.

**Versão alfa:** por enquanto, dois dispositivos foram testados em hardware real, ambos no Windows. A maior parte do código foi escrita por agentes de IA, e [foi assim que fizemos](../how-ai-was-used.md).

- Sem conta, sem nuvem, sem telemetria. Ele só se conecta à internet se você pedir que procure novas versões, o que vem desativado por padrão, ou que procure firmware com o fwupd no Linux, e [você pode conferir](../verify.md).
- Um único executável de 12 MB escrito em Rust, sem navegador embutido. Em repouso, ele usou 4 MB de memória privada, e 0,03 segundo de processador em 30 segundos (Windows 11).
- Ele nunca grava firmware, apenas configurações, perfis e macros. Antes da primeira alteração, salva o valor original, quando o dispositivo permite a leitura, para que você possa voltar atrás.
- Suas configurações ficam em um arquivo que você pode exportar, e o código é software livre.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="Página do teclado: cada tecla mostra sua profundidade de atuação">
</picture>

> [!IMPORTANT]
> Testados em hardware real, no Windows: Razer Huntsman V3 Pro TKL e Logitech PRO X SUPERLIGHT 2c. Também não foram testados em hardware real: os adaptadores USB, as câmeras, a vibração dos controles que não sejam o do Xbox Series X, a emulação de controles, o Equalizer APO e o firmware pelo fwupd. Ainda não testados nesses dois: a reprodução de macros, a cor de cada tecla, a reconexão, a volta da suspensão e o uso junto com o Synapse ou o G HUB. Os demais vêm do trabalho público de outros projetos livres e estão à espera de alguém que os tenha. O aplicativo os marca como não testados e pergunta antes da primeira alteração. [Conte como o seu funciona](../../CONTRIBUTING.md#report-a-device).

## O que você pode alterar

| | Dependendo do modelo |
|---|---|
| **Teclados** | Iluminação e cor de cada tecla, o que cada tecla faz, ponto de atuação, Rapid Trigger, SOCD (Snap Tap na Razer), macros, perfis integrados |
| **Mouses** | DPI e seus estágios, taxa de polling, distância de lift-off, botões, roda, sensor, iluminação, macros, perfis integrados, bateria |
| **Headsets** | Equalizador, retorno do microfone, microfone, mix jogo/chat, cancelamento de ruído, desligamento automático, iluminação, bateria |
| **Adaptadores USB para fones com fio** | Equalizador por bandas, com a frequência e a largura de cada uma, salvo no adaptador |
| **Controles** (Xbox, PlayStation, Nintendo e compatíveis) | Teste de botões, analógicos e deriva, vibração, luzes, zonas mortas, curvas, gatilhos, o que cada botão faz |
| **Controladores de stream** (Elgato Stream Deck, Ajazz, Mirabox e similares) | O que cada tecla, botão giratório ou pedal faz, seu texto e sua cor, brilho |
| **Câmeras** | Exposição, cor, foco, zoom, campo de visão e HDR, perfis, prévia com grade e histograma |

Cada dispositivo tem sua página com um desenho: pressione um botão, uma tecla ou a roda para mudar o que ele faz. As outras configurações ficam em cartões que você pode mover, redimensionar e ocultar, e uma visão geral reúne seus dispositivos, o áudio e as cenas. Você pode buscar qualquer configuração (Ctrl+K), desfazer mudanças, testar botões e teclas, e usar a mesma luz em todos os dispositivos ou apagá-la com a tela bloqueada e, no Windows, quando o computador não estiver em uso. Você também pode apagar as luzes à noite, entre os horários que escolher, ou com um atalho.

Um botão ou uma tecla configurável também pode acionar um atalho, uma cena ou uma macro do programa. Essas macros só existem no Windows e vêm desativadas por padrão. Ao preparar um atalho, você pode criar a cena ou a macro de que ele precisa.

As teclas de um controlador de stream fazem o mesmo que um atalho: mudar de perfil, aplicar uma cena, trocar o áudio, silenciar o microfone, apagar as luzes, alterar uma configuração, executar uma macro ou abrir algo. O programa desenha o nome do que cada uma faz, ou o texto e a cor que você escolher; não é possível usar imagens próprias. Cada perfil guarda todas as teclas, então uma tecla que muda o perfil do controlador de stream oferece páginas. As telas se apagam com as outras luzes. Com o computador bloqueado, as teclas só mudam a página, o brilho, as luzes e a saída de áudio. Quando o programa é fechado, o dispositivo volta à própria tela. Feche antes o programa do fabricante: os dois responderiam às mesmas teclas. Em um sistema Linux que não informa se está bloqueado (sem logind), elas sempre têm esse limite: não abrem nada, não executam macros nem cenas e não silenciam o microfone. Nenhum deles foi testado em hardware real ainda.

Alguns modelos têm uma segunda camada de funções, usada enquanto uma tecla ou um botão fica pressionado: Fn nos teclados, e G-Shift (Logitech), Hypershift (Razer) ou Easy-Shift (ROCCAT) nos mouses. Se o modelo de um teclado, mouse ou headset não for conhecido, ele tem sua página mesmo assim: suas teclas podem executar macros, cenas, programas e trocas de áudio e, no Windows, os botões do meio e laterais do mouse também. Quem faz isso é o computador, então nada muda dentro do dispositivo. Se um conhecido não puder ser aberto, a visão geral diz o motivo: outro programa o está usando ou falta permissão. Cada dispositivo também tem um botão para **salvar** que mostra o que não pôde ser salvo e por quê.

Também há páginas para o resto da mesa, e você pode desativar as que não usa:

- **Som:** volume, balanço e dispositivo padrão de cada saída e microfone, um teste de alto-falantes e um teste do microfone. Se você instalar o [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), também um equalizador para o computador inteiro, redução de ruído e efeitos de voz. É opcional.
- **Microfones:** volume, balanço e dispositivo padrão de cada um, um teste ao vivo, além do reforço e do ganho automático quando o sistema os oferece. O que um headset guarda sobre o próprio microfone também fica aqui. Com o Equalizer APO, qualquer microfone tem predefinições de voz.
- **Luzes:** um efeito, uma paleta ou luzes salvas para todos os seus dispositivos.
- **Controles:** as zonas mortas, as curvas e as mudanças de botões precisam da emulação, que vem desativada por padrão e usa drivers que você mesmo instala. [Muitos jogos a proíbem](../anti-cheat.md). Os modelos da lista de dispositivos guardam tudo isso por conta própria e não precisam dela.
- **Atualizações:** a versão que cada dispositivo tem e a página oficial do fabricante. No Linux, também pode instalar firmware pelo fwupd.

E mais: seus próprios perfis para cada dispositivo, que você pode compartilhar um a um em um arquivo, exportação e importação, início com o computador, dez temas com suas próprias cores, transparência e tamanhos, e dez idiomas.

O ícone ao lado do relógio abre um pequeno painel com o perfil e a bateria de cada dispositivo e os dispositivos de áudio do sistema. Ao passar o mouse sobre ele, aparecem todas as baterias, e no lugar do logo (no macOS, ao lado dele) ele pode mostrar o nível de um dispositivo, ou o mais baixo: escolha em **Preferências > Bateria no ícone**. Atalhos globais mudam de perfil, aumentam, diminuem ou alternam uma configuração de um dispositivo (o DPI, o brilho, o retorno do microfone), trocam a saída ou a entrada de áudio padrão (para som, para chamadas ou para ambos), silenciam o microfone e abrem um programa, um arquivo ou uma página da web, e uma cena muda várias coisas de uma vez. No Linux e no macOS, o painel é o menu do ícone. O equalizador traz seis curvas prontas e guarda as suas.

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="Visão geral: dispositivos, áudio, microfone e cenas"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="Página do mouse com DPI, distância de lift-off e taxa de polling"></td>
    <td><img src="../images/headset-dark.png" alt="Página do headset com o equalizador"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="Página dos controles com o teste de botões e analógicos"></td>
    <td><img src="../images/sound-dark.png" alt="Página de som com cada saída e microfone"></td>
  </tr>
</table>

Estas capturas de tela mostram dispositivos de exemplo, os mesmos da [demonstração ao vivo](https://iveliank.github.io/AllPeripheral/), que roda no seu navegador sem mexer nos seus dispositivos. O headset não foi testado.

## Dispositivos compatíveis

**[Procure seu modelo na lista completa](../devices.md)**, com o que pode ser alterado em cada um e se ele já foi testado.

Mais de 2900 modelos de mais de 300 marcas:

| | Marcas com mais modelos |
|---|---|
| **Mouses** (mais de 950) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **Teclados** (mais de 1700) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **Headsets e áudio** (mais de 200) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze, e adaptadores USB da FiiO, Moondrop, Tanchjim e outros |
| **Controles** (16) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX e o DualSense Edge da Sony, os que guardam as próprias configurações |
| **Controladores de stream** (mais de 40) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **Mousepads, bases e suportes** (mais de 40) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT: só as luzes |

O quanto você pode alterar varia muito. Em cerca de 500 deles, é só a iluminação ou o nível da bateria: procure o seu antes de instalar.

Dois drivers funcionam sem lista, porque o próprio dispositivo informa o que sabe fazer: o de Logitech HID++ e o de teclados com firmware VIA ou Vial de qualquer marca. O segundo não foi testado em hardware real. Mais de 2000 teclados VIA já vêm com o desenho incluído; os demais precisam de um arquivo de definição. As luzes dos dispositivos que seguem o padrão de iluminação dinâmica do Windows 11 (HID LampArray) também funcionam sem lista, e também não foram testadas em hardware real. As configurações são guardadas por modelo: dois dispositivos idênticos conectados ao mesmo tempo aparecem como um só, e uma segunda unidade recebe as configurações e os valores originais da primeira. Já os Stream Decks são diferenciados entre si. Se o seu dispositivo não estiver lá, [peça a inclusão](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## Instalação

**Windows 10 e 11.** Baixe o instalador da [versão mais recente](https://github.com/IvelianK/AllPeripheral/releases). Ele não pede direitos de administrador. Ainda não é assinado, então o Windows pode mostrar um aviso: [confira o arquivo](../verify.md) antes de abri-lo. Para abrir a página novamente, use o ícone ao lado do relógio ou o menu Iniciar. Para remover, use **Configurações > Aplicativos**.

**Linux.** Baixe o `.deb`, `.rpm`, `.apk` ou `.pkg.tar.zst` da sua distribuição, ou o `.tar.gz` para qualquer outra, da [versão mais recente](https://github.com/IvelianK/AllPeripheral/releases). Os pacotes incluem as regras do udev que dão ao seu usuário acesso aos dispositivos; com o `.tar.gz`, você mesmo as copia. Teclados com VIA ou Vial podem precisar de [uma linha própria](../packaging.md#keyboards-with-via-or-vial). Enquanto você estiver com a sessão aberta no próprio computador, qualquer programa em execução com o seu usuário poderá se comunicar com os dispositivos dessas regras, inclusive teclados. Ninguém testou ainda com um dispositivo real no Linux. [Quais sistemas foram verificados, e como](../packaging.md).

**macOS 11 ou posterior.** Baixe `macos-universal.zip` da [versão mais recente](https://github.com/IvelianK/AllPeripheral/releases), para Apple silicon e Intel. Ele inicia nos Macs do GitHub, mas ninguém testou ainda com um dispositivo real em um Mac. Não é assinado com um certificado da Apple, então o macOS o bloqueia na primeira vez: [como abrir e de qual permissão ele precisa](../packaging.md#macos).

Feche o software do fabricante antes de usar o AllPeripheral: dois programas falando com o mesmo dispositivo atrapalham um ao outro. Você pode desinstalar o do fabricante se não precisar das atualizações de firmware dele nem das funções que faltam aqui. O que um dispositivo salva na própria memória permanece quando você sai do AllPeripheral; o resto precisa dele em execução.

## Como funciona

```mermaid
flowchart LR
  P["Página no seu navegador"] <-->|"127.0.0.1, com uma chave"| S["Serviço do AllPeripheral"]
  S <-->|HID| K["Teclado"]
  S <-->|HID| M["Mouse"]
  S <-->|HID| H["Headset"]
  S --- F[("Suas configurações, em um arquivo")]
```

1. Ele reconhece seus dispositivos pelo identificador USB. Alguns, como os de Logitech HID++ e VIA, informam o que suportam; para os demais, ele usa uma tabela para cada modelo.
2. Cada alteração é verificada, enviada e, se o dispositivo permitir, lida de novo para confirmação. O que não pode ser lido fica marcado: muitos headsets só aceitam alterações.
3. Ele foi feito para reaplicar suas configurações quando você conecta o dispositivo, faz login ou tira o computador da suspensão. A reconexão e a volta da suspensão ainda não foram testadas em dispositivos reais.

Ele não instala drivers nem examina outros processos. Os controles são lidos com XInput, evdev ou HID, e as câmeras pelos controles do sistema. Ele deixa um ícone ao lado do relógio; feche a página quando quiser.

Em um terminal, `--background` o inicia sem abrir o navegador e `--quit` fecha a cópia em execução.

`allperipheral --restore [arquivo]` inicia com a última cópia das suas configurações, ou com esse arquivo. Repetir alterna entre as duas últimas. As cópias ficam ao lado de `config.json` e são feitas sozinhas quando a versão muda. Não use isso com um arquivo de outra pessoa: importe-o em Preferências, que primeiro mostra o que ele traz.

`--scene "Nome"` aplica uma cena na cópia em execução, para um atalho na área de trabalho, um Stream Deck ou uma tarefa agendada. A página das cenas tem um botão que copia o comando completo; no PowerShell, escreva `&` antes dele. Ele espera a cena ser aplicada e termina com 0 se tudo deu certo, 1 se algo falhou, 2 se o AllPeripheral não está em execução, 3 se não há nenhuma cena com esse nome e 4 se, depois de dois minutos e meio, ainda não terminou.

`--set DISPOSITIVO CONFIGURAÇÃO MUDANÇA` muda uma configuração na cópia em execução, mostra o valor que ela tem agora e termina com os mesmos números, com 3 se o dispositivo, a configuração ou a mudança não fizer sentido. O dispositivo é o identificador dele em `--status` ou o nome, e, se a configuração não existir, aparece a lista das que há. A mudança pode ser:

| Mudança | O que faz |
|---|---|
| `800`, `on`, `off` ou uma opção | Define esse valor |
| `+100` ou `-100` | Aumenta ou diminui o valor, até o limite |
| `800 1600 3200` | O próximo da lista a cada uso |
| `next` ou `previous` | A opção seguinte ou a anterior |
| `=-3` | Define um valor negativo |

Por exemplo, `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. A página dos atalhos copia o comando completo dos que mudam uma configuração. Um modelo que ninguém testou só é alterado por aqui depois que você aceita o aviso na página dele.

`--status` mostra seus dispositivos em JSON, com a bateria, se estão carregando e o perfil, para uma barra de status ou um script. Ele termina com 0, com 2 se o AllPeripheral não está em execução e com 1 se algo falhou. No Windows, envie a saída para outro programa ou para um arquivo, por exemplo `allperipheral --status | ConvertFrom-Json`.

## Jogos e anti-cheat

O AllPeripheral não lê os jogos nem injeta código, mas nenhum programa pode garantir o que um anti-cheat vai fazer. O Snap Tap e as macros podem violar as regras de um jogo mesmo quando é o próprio dispositivo que os executa. [Leia isto antes de jogar](../anti-cheat.md).

## Segurança e privacidade

- Relate uma vulnerabilidade de forma privada: [SECURITY.md](../../SECURITY.md).
- O que é armazenado e onde: [PRIVACY.md](../../PRIVACY.md). As macros são armazenadas sem criptografia, então não grave senhas.
- Como verificar um download e que nada sai do seu computador: [docs/verify.md](../verify.md).

Os protocolos não são oficiais. Um comando errado poderia deixar um dispositivo mal configurado ou, no pior dos casos, inutilizável, e os termos de garantia do seu dispositivo podem ser relevantes. O AllPeripheral é oferecido sem garantia, na medida permitida pela lei, como explicam as seções 15 a 17 da [licença](../../LICENSE). Isso não limita os direitos que a lei dá a você.

## Comparação com outros projetos

Outros são mais maduros em sua área e podem atender você melhor:

| Se você quer | Veja |
|---|---|
| Iluminação para o computador inteiro, com efeitos e plugins | [OpenRGB](https://openrgb.org) |
| Razer no Linux, com drivers próprios | [OpenRazer](https://openrazer.github.io) com [Polychromatic](https://polychromatic.app) |
| Logitech no Linux, com pareamento de receptores e regras | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Mouses gamer no Linux, pelos pacotes da sua distribuição | [Piper](https://github.com/libratbag/piper) |
| Headsets pela linha de comando ou por um script | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| Mouses e teclados em uma página web, sem instalar nada | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

O AllPeripheral é para quem quer teclado, mouse, headset e controle em um só programa, sem conta e sem nuvem.

## Como a IA foi usada

Agentes de IA escreveram a maior parte do código, dirigidos pelo mantenedor: os agentes são instruídos a nunca escrever de memória um byte de um protocolo, o que é uma regra e não uma prova, por isso cada driver indica sua fonte para você comparar; toda alteração passa pelos mesmos testes; agentes separados tentam provar que o trabalho está errado; e só conta como testado o que foi testado em um dispositivo real. A maior parte do suporte a dispositivos foi escrita em muito pouco tempo, e nenhuma pessoa independente a revisou. [O método completo, e seus limites](../how-ai-was-used.md).

## Compilar e contribuir

```sh
cargo test
cargo build --release --locked
```

Você precisa do Rust 1.89 ou mais recente, pelo [rustup](https://rustup.rs), e de um compilador C. Testar um dispositivo, traduzir ou corrigir um bug: tudo é bem-vindo. Comece pelo [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Créditos

Este projeto existe porque outras pessoas publicaram o que aprenderam: [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) e [muitos outros](../../THIRD_PARTY.md). O [OpenMouse](https://github.com/OpenMouse-Project/openmouse) inspirou a ideia.

## Marcas registradas

O AllPeripheral é um projeto independente, sem vínculo com nenhum fabricante nem patrocínio ou aprovação de nenhum deles. Os nomes de marcas, produtos e funções pertencem aos seus donos e são usados apenas para dizer com quais dispositivos ele é compatível. "Compatível" significa que o aplicativo inclui um protocolo para o dispositivo, testado ou não. Não significa que o fabricante o tenha certificado. [Mais detalhes](../trademarks.md).

## Licença

GPL-3.0. Nosso próprio código é GPL-3.0-or-later; o que foi adaptado de HeadsetControl, OpenLinkHub, VIA e dos demais projetos indicados assim em THIRD_PARTY.md é GPL-3.0-only. As partes adaptadas de projetos MIT e Apache-2.0 mantêm esses avisos em [THIRD_PARTY.md](../../THIRD_PARTY.md). Cada arquivo indica sua licença.
