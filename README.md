<div align="center">

<img src="src-tauri/icons/128x128.png" width="88" alt="Ícone do Jarvis">

# Jarvis

**Um assistente pessoal com IA que mora no topo da sua tela do Windows.**

Fale ou digite: ele toca a música exata no Spotify, cuida da sua agenda, lê e responde e-mails quando você pede,
acha arquivos, anota no Obsidian, mostra clima, uso do PC e FPS dos jogos — tudo num notch discreto.

![Windows 10/11](https://img.shields.io/badge/Windows-10%2F11-0078D4?logo=windows)
![Tauri 2](https://img.shields.io/badge/Tauri-2-FFC131?logo=tauri&logoColor=black)
![Rust](https://img.shields.io/badge/Rust-backend-000?logo=rust)
![TypeScript](https://img.shields.io/badge/TypeScript-front-3178C6?logo=typescript&logoColor=white)
![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-green)

Desenvolvido por **[daniellanunes](https://github.com/daniellanunes)**

<img src="docs/images/tour.gif" width="820" alt="Tour pelas abas do Jarvis">

</div>

---

## Sumário

- [O que ele faz](#o-que-ele-faz)
- [Instalação](#instalação)
  - [macOS](#macos-branch-macos)
- [Primeira configuração (passo a passo)](#primeira-configuração-passo-a-passo)
  - [1. Conectar uma IA](#1-conectar-uma-ia)
    - [Sem internet: IA local com o Ollama](#sem-internet-ia-local-com-o-ollama-opcional)
  - [2. Voz: microfone e cadastro da sua voz](#2-voz-microfone-e-cadastro-da-sua-voz)
  - [3. Seu nome e suas pastas](#3-seu-nome-e-suas-pastas)
  - [4. Google Agenda e Gmail](#4-google-agenda-e-gmail)
  - [5. Spotify](#5-spotify)
  - [6. O notch: clima, uso do PC, FPS e mais](#6-o-notch-clima-uso-do-pc-fps-e-mais)
  - [7. WhatsApp](#7-whatsapp)
  - [8. OpenBot (opcional)](#8-openbot-opcional)
  - [9. OBS Studio (opcional)](#9-obs-studio-opcional)
  - [10. Trello (opcional)](#10-trello-opcional)
  - [11. Casa inteligente — Home Assistant e Smart Life/Tuya (opcional)](#11-casa-inteligente--home-assistant-e-smart-lifetuya-opcional)
  - [12. Microsoft 365 — Outlook, calendário, To Do e OneDrive (opcional)](#12-microsoft-365--outlook-calendário-to-do-e-onedrive-opcional)
  - [13. Notion — páginas, anotações e tarefas (opcional)](#13-notion--páginas-anotações-e-tarefas-opcional)
- [Usando no dia a dia](#usando-no-dia-a-dia)
- [Privacidade e segurança](#privacidade-e-segurança)
- [Solução de problemas](#solução-de-problemas)
- [Para desenvolvedores](#para-desenvolvedores)
- [Créditos e licença](#créditos-e-licença)

---

## O que ele faz

### O notch

Uma pílula no topo da tela, com o mascote, a música tocando e as informações que você escolher.

<img src="docs/images/notch-widgets.gif" width="820" alt="Notch com FPS, clima, ping e uso do PC ao vivo">

| | |
|---|---|
| <img src="docs/images/notch-pill.png" alt="Notch com clima, ping e uso do PC"> | **Clima** da sua cidade (ícone, temperatura e, com 💧, a chance de chuva), **ping** da internet e **medidores** de uso — `CPU 31`, `RAM 65`, `GPU 78`, `SSD 83`, cada um com uma barrinha que fica âmbar (75 %) e vermelha (90 %) quando sobe. Passe o mouse num medidor para ver o componente (ex.: *AMD Radeon RX 6650 XT — 78%*). |
| <img src="docs/images/notch-offline.png" alt="Notch avisando sem internet"> | Quando a internet cai, o aviso fica **vermelho**. |
| <img src="docs/images/notch-game.png" width="120" alt="Modo jogo, só o FPS"> | **Medidor de FPS** em jogos e, no **modo jogo**, o notch mostra só o FPS e o Jarvis fica em silêncio. No fim, um resumo: tempo, FPS médio e 1% low. |
| <img src="docs/images/notch-youtube.png" alt="Notch mostrando um vídeo do YouTube"> | Mostra o que toca em **qualquer app** (YouTube, VLC, Netflix…), não só no Spotify. |
| <img src="docs/images/notch-alert.png" alt="Lembrete no notch"> | **Lembretes** da agenda aparecem com som e voz na hora certa. |

**Uma identidade só, em claro ou escuro.** O visual é o de uma folha técnica: linhas finas de 1 px, títulos pequenos em maiúsculas, números em fonte mono e luzes de status em vez de brilhos. Em Ajustes → **Aparência** você escolhe o **Modo** (**Sistema**, que segue o Windows, **Claro** ou **Escuro**), a **cor de destaque** (Lima, Ciano, Âmbar, Violeta ou Grafite) e o **plano de fundo** do painel. O notch em si fica sempre escuro, como a borda da tela. Três formatos: **Notch** (preso à borda), **Ilha** (uma cápsula flutuando, como a Ilha Dinâmica) ou **Aba** (cantos quase retos).

**A área de trabalho no mesmo estilo (Windows).** Em Ajustes → **Área de trabalho**, um tema veste o fundo, os ícones, a barra de tarefas, o menu Iniciar e o notch: **Folha técnica**, **Órbita**, **Liquid Glass**, **Nanquim**, **Bordô** ou **Pixel**, todos em claro e escuro. Os ícones e a barra continuam no lugar e com os mesmos cliques, e nada do Windows é alterado: com o tema **Padrão**, ou com o Jarvis fechado, tudo volta ao normal.

| Claro | Escuro |
|---|---|
| <img src="docs/images/panel-light.png" alt="Painel no modo claro"> | <img src="docs/images/panel-dark.png" alt="Painel no modo escuro"> |

Numa **ligação do WhatsApp**, o notch mostra quem é, o tempo e os botões (silenciar, desligar — ou atender e recusar):

<img src="docs/images/notch-call.png" width="640" alt="Ligação do WhatsApp no notch">

**Plano de fundo** — liso, um padrão técnico (**Grade**, **Pontos** ou **Linhas**), uma **imagem sua** ou o **papel de parede do Windows**. Imagens ficam desfocadas sob uma camada da cor do painel (igual em toda a área de conteúdo, para os cartões e listas ficarem legíveis por cima), e o controle **Legibilidade** ajusta o quanto ela cobre:

| Papel de parede (claro) | Grade (escuro, destaque Ciano) |
|---|---|
| <img src="docs/images/panel-wallpaper.png" alt="Painel com o papel de parede do Windows ao fundo"> | <img src="docs/images/panel-grid.png" alt="Painel com o padrão de grade e destaque ciano"> |

**Temas da época** — discretos: a época empresta a sua cor ao destaque, uma faixa fina desenhada em linha corre no topo do painel (guirlanda no Natal, bandeirinhas na Festa Junina, fogos no Ano Novo, serpentinas no Carnaval, ovos na Páscoa, morcegos no Halloween e balões no seu aniversário), um emblema marca a época no Início, com contagem regressiva, e o mascote veste a roupa dela. Partículas (neve, confete…) só no dia especial:

| Natal | Festa Junina |
|---|---|
| <img src="docs/images/panel-season-natal.png" alt="Tema de Natal"> | <img src="docs/images/panel-season-junina.png" alt="Tema de Festa Junina"> |

Em Ajustes → Notch → **Temas da época**, cada época tem a sua prévia (com o mascote já vestido):

<img src="docs/images/settings-seasons.png" width="720" alt="Escolha dos temas da época">

O notch pode ficar **em cima** (no meio da borda) ou na **lateral esquerda ou direita** do monitor — na lateral ele vira uma aba fina, com o mascote, os widgets empilhados e a hora. Pode ficar **sempre visível** ou **escondido** (aparece ao passar o mouse na borda ou quando você fala com o Jarvis), no monitor principal, num monitor específico ou **nos dois** (segue o mouse). O painel aberto cresce com o monitor (até 1120 × 720 numa tela Full HD ou maior).

### O mascote

Em Ajustes → **Mascote** → **Personagem**, escolha quem mora no notch — são **20 personagens**:

<img src="docs/images/settings-mascots.png" width="820" alt="Escolha do personagem do mascote">

| Personagem | Como é |
|---|---|
| **Mochi** | O original, redondinho |
| **Gato** | Orelhas, bigodes e cauda que balança |
| **Raposa** | Cauda peluda com ponta branca, focinho branco |
| **Robô** | Antena com luz que pisca enquanto ele pensa, olhos de tela |
| **Fantasma** | Flutua e fica translúcido |
| **Slime** | Gota gelatinosa, com bolhas subindo quando ele trabalha |
| **Coruja** | Olhões, tufos e asas que batem quando ele está ocupado |
| **Coelho** | Orelhas compridas que balançam, dentinhos e rabinho de algodão |
| **Urso** | Orelhas redondas e focinho claro |
| **Panda** | Manchas pretas em volta dos olhos, que brilham |
| **Pinguim** | Barriga branca, bico, pezinhos e nadadeiras que batem quando ele trabalha |
| **Sapo** | Olhos no alto da cabeça e um sorrisão |
| **Dragão** | Chifres, asas de morcego, barriga de placas e cauda com ponta |
| **Unicórnio** | Chifre dourado e crina colorida |
| **Polvo** | Seis tentáculos que ondulam (mais rápido quando ele pensa) |
| **Abelha** | Listras, antenas e asinhas que vibram; flutua no ar |
| **Alienígena** | Olhões e antenas que brilham na cor do estado do Jarvis |
| **Pintinho** | Saindo da casca, com topete e asinhas |
| **Cachorro** | Orelhas caídas, mancha no olho, língua de fora e rabo que abana |
| **Cogumelo** | Chapéu de bolinhas sobre o rostinho |

Todos fazem o que o Mochi faz: reagem quando o Jarvis ouve, pensa e responde, seguem o mouse com os olhos, fazem caretas, dançam com a música e usam as **roupas**, **cores**, **acabamentos** e os **temas da época**. Quando viram a cabeça, tudo gira junto — orelhas, focinho, bigodes, bico, a tela do robô e os rabos — e os acessórios (chapéus, boné, boina, fone, flores, óculos, gravata-borboleta, cachecol…) também são modelados em 3D e giram com a cabeça; os óculos acompanham os olhos. Os personagens são **modelados em 3D no Blender** (vinil macio, luz de estúdio) e renderizados em 33 ângulos de cabeça; os olhos, as expressões e o brilho do estado são desenhados ao vivo por cima, o rosto (boca, focinho, bico) sobe e desce junto com os olhos, caudas abanam, asas batem, orelhas balançam, as luzes piscam, e a cor que você escolhe pinta o corpo sem perder o brilho. Com os acabamentos Degradê, Metálico ou Neon, ele volta ao desenho 2D. Escolher um personagem no branco padrão já troca para a cor dele (raposa laranja, slime verde…); dá para mudar a cor depois.

- **Pixel-art (8-bit)**: o botão no canto desenha qualquer personagem em pixels grandes, estilo jogo antigo.

### O painel

Clique no notch para abrir o painel.

| Início | Agenda |
|---|---|
| <img src="docs/images/panel-home.png" alt="Início"> | <img src="docs/images/panel-agenda.png" alt="Agenda"> |
| Resumo do dia, música, compromissos e projetos. | Google Agenda completo: **Semana, Mês e Ano**, criar, mover e apagar eventos, com notificação. |

| Trello | |
|---|---|
| <img src="docs/images/panel-trello.png" alt="Trello"> | Seus quadros do Trello **no formato do Trello**: listas lado a lado, cartões com etiquetas, capa, prazo, checklist e membros. Arraste cartões entre listas, adicione, marque o prazo e arquive. |

| Reuniões | |
|---|---|
| <img src="docs/images/panel-meetings.png" alt="Reuniões"> | **Grave reuniões** do Meet, Zoom ou Teams (seu microfone + o som do PC, em faixas separadas). No fim ele transcreve sabendo **quem falou** (você ou os outros), corrige palavras ouvidas errado, resume, lista as decisões e as tarefas, deixa você **revisar** e manda ao Trello **organizado**, além de salvar a nota no Obsidian. |

| Spotify | E-mail |
|---|---|
| <img src="docs/images/panel-spotify.png" alt="Spotify"> | <img src="docs/images/panel-mail.png" alt="E-mail"> |
| Player com capa, playlists, curtidas, recentes e busca — com cara de Spotify. | Gmail **só quando você abre ou pede**: caixa de entrada, não lidos, busca, resumo e rascunho de resposta. |

| WhatsApp | Conversa no WhatsApp |
|---|---|
| <img src="docs/images/panel-whatsapp.png" alt="WhatsApp"> | <img src="docs/images/panel-whatsapp-chat.png" alt="Conversa no WhatsApp"> |
| Suas conversas **dentro do Jarvis**, com as não lidas em destaque — sem abrir navegador. | Leia e responda ali mesmo. Por voz, ele confirma a pessoa e o texto antes de enviar. |

| Meu PC |
|---|
| <img src="docs/images/panel-pc.png" alt="Meu PC" width="420"> |
| Saída de som (fone/caixa/monitor), volume, microfone, teste de velocidade e mais. |

| Casa | Microsoft 365 |
|---|---|
| Os dispositivos do seu **Home Assistant** e as tomadas/lâmpadas do **Smart Life/Tuya** (com o consumo em watts), por cômodo, com favoritos e sensores; um toque liga/desliga. Sem nada conectado, a aba pergunta qual sistema você usa e mostra como conectar ([passo 11](#11-casa-inteligente--home-assistant-e-smart-lifetuya-opcional)). | **E-mail** do Outlook, **Calendário**, **To Do** e **OneDrive** — conta pessoal ou de trabalho/escola. Sem conta, a aba mostra como conectar ([passo 12](#12-microsoft-365--outlook-calendário-to-do-e-onedrive-opcional)). |

| Notion | |
|---|---|
| <img src="docs/images/panel-notion.png" alt="Notion"> | Suas **páginas do Notion** dentro do Jarvis: as editadas por último, busca pelo título e leitura da página; as **tarefas** de um banco (adicionar com prazo e concluir com um toque) e **Nova anotação** direto no Notion. As reuniões gravadas também podem virar página lá ([passo 13](#13-notion--páginas-anotações-e-tarefas-opcional)). |

| Rotinas | IA com troca automática |
|---|---|
| <img src="docs/images/panel-routines.png" alt="Rotinas"> | <img src="docs/images/settings-ai.png" alt="IA"> |
| Rotinas que rodam **sozinhas** quando um app abre (ex.: Valorant) ou num horário. | Gemini, Groq, OpenAI, Claude ou Ollama. Se uma cair ou ficar sem cota, ele **troca sozinho** para outra chave ou outra IA. |

### A IA

- **Conversa natural em português**, por voz (palavra de ativação “Jarvis”) ou texto.
- **Chame pelo nome que quiser**: em Ajustes → Mascote → **Nome do Assistente** (por exemplo “Sexta-feira”). Ele atende por esse nome, se apresenta com ele, e “Jarvis” continua funcionando. Se você já cadastrou a sua voz, refaça o cadastro dizendo o nome novo.
- **Cadastro da sua voz**: o “Jarvis” é reconhecido no próprio PC — na hora, sem internet e mesmo com barulho em volta.
- **Aprende as suas palavras**: conhece sozinho os nomes das suas coisas (contatos, conversas do WhatsApp, playlists do Spotify, quadros do Trello, eventos da agenda, pastas de projetos) e corrige o que ouviu quase igual (“trelo” → “Trello”). Quando ele entende errado e você repete o pedido, digita certo logo depois ou diz *“não é X, é Y”*, ele guarda a correção e acerta da próxima vez. Tudo fica só no seu PC; a lista está em Ajustes → IA & Voz → Microfone → *Palavras que ele aprendeu*.
- **Conversa de verdade**: quando ele te faz uma pergunta, já fica ouvindo a resposta — não precisa dizer “Jarvis” de novo. E as respostas são faladas sem ler símbolos (nada de “asterisco”).
- **Mascote vivo**: ele se inclina e pulsa com a sua voz quando ouve, olha para cima quando pensa, "fala" junto com a voz do Jarvis, comemora quando faz algo e balança a cabeça quando dá erro. Parado, segue o mouse com os olhos (em qualquer lugar da tela), faz pequenos gestos, balança com a música, cochila depois de um tempo e acorda num susto quando você chama. Gravando reunião, põe o fone. Dois cliques: cambalhota. Ele também reage ao que você faz no Windows: faz pose com flash e olhos de estrela num print (Win+Shift+S, PrtSc), "engole" o que você copia, se assusta com um pen drive conectado e dá tchau quando ele sai, fica com olhos de estrela ao ligar o carregador e cansado e suando com a bateria baixa, acena quando você volta ao PC, comemora um download que terminou, sacode a poeira quando a lixeira é esvaziada e fica tonto se você troca de janela muitas vezes seguidas (não reage no modo suspenso). Com *reduzir movimento* do Windows ligado, ele fica parado e só muda a expressão.
- **Temas da época**: no Natal, Ano Novo, Carnaval, Páscoa, Festa Junina, Halloween e no seu aniversário, o painel ganha a cor, a faixa e o emblema da época, e o mascote veste a roupa dela — sozinho.
- **Modo suspenso**: em tela cheia (jogo, vídeo) ou com um jogo aberto, o Jarvis para o mascote, as animações e as consultas para não pesar no PC; o notch mostra só o FPS (se o medidor estiver ligado) ou some, e volta sozinho quando você sai. Vem ligado; desligue em Ajustes → Notch.
- **Reuniões**: *“grava essa reunião”* grava o seu microfone e o som do PC (as outras pessoas da chamada); *“para de gravar a reunião”* e ele transcreve (separando o que **você** disse do que os **outros** disseram), resume, lista as decisões e as tarefas para você revisar, manda ao Trello e salva tudo no Obsidian. Depois: *“o que ficou decidido na reunião?”*.
- **Casa inteligente** (Home Assistant e Smart Life/Tuya): *“liga a luz da sala”*, *“deixa o ar do quarto em 23”*, *“como está a casa?”*; aba **Casa** com os dispositivos por cômodo e avisos de porta aberta, fumaça, gás, vazamento e alarme no notch.
- **Microsoft 365** (conta pessoal ou de trabalho/escola): e-mails do **Outlook**, **calendário**, **Microsoft To Do** e **OneDrive** por voz, ao lado do Google.
- **Controla o OBS por voz**: “começa a gravar”, “encerra a live”, “troca para a cena Câmera”, “muta o microfone do OBS”.
- **Sites já logados**: “abre o YouTube” abre no seu navegador de sempre; quando o Jarvis precisa mexer num site, usa o navegador dele, em que você entra nas contas uma vez (Ajustes → *Logins do navegador do Jarvis*).
- **Ditado onde está o cursor**: “escreve: chego em 10 minutos” digita o texto no programa em que você estava.
- **Não perturbe automático**: em jogo/tela cheia ou com o OBS gravando, ele guarda os avisos e conta tudo quando acabar.
- **Usa os programas do PC**: abre a Calculadora e faz a conta, escreve no Bloco de Notas, clica em botões pelo nome, usa atalhos e lê o que aparece na janela; também lê e edita arquivos de texto (sempre guardando a versão anterior).
- **Voz natural em qualquer PC**: vozes neurais da Microsoft (Antonio, Francisca, Thalita e outras), escolhidas em Ajustes — sem instalar nada. Um **som alto** avisa quando ele começa a te ouvir, para quando você está longe do PC.
- **Contatos do seu jeito**: apelidos (“Bia” → Beatriz Souza) e aviso quando um contato escolhido manda mensagem — ele pergunta se pode ler e o que responder.
- **WhatsApp dentro do notch** (só no Windows), com o jeito do WhatsApp: conversas com fotos, busca e filtros, mensagens com áudio (▶) e imagens, gravação de áudio, mensagens antigas e ligações. Por voz ele manda, lê, diz o que chegou e liga — só quando você pede, confirmando antes.
- **Executa de verdade**: toca a música exata, abre sites e clica neles num navegador próprio, controla volume e mídia, cria eventos, procura arquivos, anota no Obsidian…
- **Atalhos instantâneos** para pedidos simples (“pausa”, “volume 30”, “bom dia”, “muda pro fone”) — respondem na hora, sem esperar a IA.
- **“O que tem na minha tela?”** — ela olha a tela e explica (Ctrl+Alt+J).
- **Tradutor** de qualquer texto selecionado (Ctrl+Alt+K).
- **Confirmação** antes de qualquer coisa que sai do PC (enviar e-mail, WhatsApp) e, se você quiser, antes de comandos do sistema.

---

## Instalação

**Requisitos:** Windows 10 ou 11 (64 bits). O WebView2 já vem no Windows.

### Opção A — instalador

1. Rode o instalador `Jarvis_x.y.z_x64-setup.exe` (da página de Releases do repositório, ou gerado em [Para desenvolvedores](#gerar-o-instalador)).
2. **O Windows vai avisar na primeira vez — é esperado.** O instalador não é assinado com certificado pago:
   1. Na tela **“O Windows protegeu o computador”**, clique em **Mais informações**.
   2. Clique em **Executar assim mesmo**.
3. O instalador pede **permissão de administrador uma única vez** (UAC). Ela é usada para executar ações no Windows e para medir o FPS dos jogos.
4. Pronto: daqui em diante o Jarvis **abre sozinho quando o Windows liga**, já com permissão de administrador e **sem perguntar de novo**. Para desligar, use Ajustes → IA & Voz → **Iniciar com o Windows**.

> **Como funciona o “uma única vez”:** na instalação, o Jarvis registra no Agendador de Tarefas do Windows a tarefa `\Jarvis\Launch` (“executar com privilégios mais altos”). Toda vez que ele abre — pelo menu Iniciar ou com o Windows — é por ela, então o UAC não aparece. A desinstalação remove a tarefa e a entrada de inicialização.

**Atualizações:** quando sair uma versão nova, o Jarvis avisa no notch e mostra o cartão **Nova versão** no topo de **Ajustes** — clique em **Baixar e instalar**. Ele baixa do GitHub do projeto, confere a assinatura digital e reinicia já atualizado. Também dá para conferir em Ajustes → IA & Voz → **Sobre → Verificar atualizações**.

O Jarvis não aparece na barra de tarefas: ele vive no **notch** no topo da tela e no **ícone da área de notificação** (perto do relógio), que tem *Abrir*, *Configurações* e *Sair*.

### Opção B — rodar a partir do código

Veja [Para desenvolvedores](#para-desenvolvedores).

### macOS (branch `macos`)

O Jarvis também roda no Mac (macOS 11 ou mais novo). O build publicado é para **Intel**; nos Macs com **Apple Silicon** ele roda pelo Rosetta (o macOS oferece instalar na primeira abertura). No Mac ele fica **no topo da tela, sobre a barra de menus** (no notch, nos Macs que têm), não aparece no Dock e é acessado pelo **ícone na barra de menus**.

#### 1. Instalar

1. Baixe `Jarvis_1.4.0_macOS_x64.dmg` na [página de releases](https://github.com/daniellanunes/jarvis/releases).
2. Abra o `.dmg` e arraste o **Jarvis** para **Aplicativos**. Se já havia um Jarvis lá, escolha **Substituir**.
3. **Libere o app.** Ele não é assinado com um certificado da Apple, então o macOS bloqueia a primeira abertura ("não pode ser aberto" ou "está danificado"). Rode uma vez no Terminal:

   ```bash
   xattr -cr /Applications/Jarvis.app
   ```

   Ou: clique com o botão direito no Jarvis em Aplicativos → **Abrir** → **Abrir**. Se ainda assim não abrir, vá em **Ajustes do Sistema → Privacidade e Segurança**, role até o aviso do Jarvis e clique em **Abrir Mesmo Assim**.
4. Abra o Jarvis. Ele não aparece no Dock: procure o notch no topo da tela e o ícone na barra de menus.

> **Abrir ao ligar o Mac:** Ajustes do Sistema → Geral → **Itens de Início** → **+** → Jarvis.

#### 2. Permissões do macOS

O macOS pede cada permissão na primeira vez que o recurso é usado. Se você negou sem querer, libere depois no lugar indicado:

| Recurso | Permissão | Onde liberar depois |
|---|---|---|
| Voz e palavra "Jarvis" | **Microfone** | Ajustes do Sistema → Privacidade e Segurança → **Microfone** → Jarvis |
| Spotify, Música, papel de parede como fundo | **Automação** (controlar Spotify, Música e System Events) | Privacidade e Segurança → **Automação** → Jarvis → marque os apps |
| "Ler tela" / captura de tela | **Gravação de Tela e Áudio do Sistema** | Privacidade e Segurança → **Gravação de Tela** → Jarvis (reabra o Jarvis depois) |
| IA pelo plano do Claude (Claude Code) | Acesso ao item **Claude Code-credentials** do Keychain | Aparece como janela do Keychain: digite a senha do Mac e clique em **Permitir sempre** |

Para refazer uma permissão do zero (o macOS volta a perguntar):

```bash
tccutil reset Microphone com.jarvis.assistant
tccutil reset AppleEvents com.jarvis.assistant
tccutil reset ScreenCapture com.jarvis.assistant
```

#### 3. Conectar as IAs

As contas ficam em **Ajustes → IA & Voz → Contas**; o Ollama, em **IA & Voz → IA local (sem internet)**. Pode conectar várias: o Jarvis usa a ordem de **Modo automático** e passa para a próxima quando uma cota acaba.

| IA | Como conectar no Mac | Onde fica o login |
|---|---|---|
| **Claude** (plano Pro/Max) | **Entrar com Claude Code** | Keychain (*Claude Code-credentials*) |
| **Gemini** (plano Google AI Pro/Ultra) | **Instalar e entrar com Antigravity** | `~/.gemini/` |
| **Claude, ChatGPT, Groq, Gemini** por chave de API | Cole a chave em Contas | Keychain do macOS |
| **Ollama** (local, grátis, offline) | Instale o Ollama e clique em **Conectar** em *IA local* | Nada (roda no Mac) |

**Claude pelo plano (Claude Code).** Clique em **Entrar com Claude Code**. O Jarvis abre o **Terminal**; se o Claude Code não estiver instalado, ele roda o instalador oficial da Anthropic (`curl -fsSL https://claude.ai/install.sh | bash`, instala em `~/.local/bin/claude`) e depois `claude auth login`. Termine o login no navegador e volte ao Jarvis: aparece **Conectado** com o e-mail da conta. No Mac o Claude Code guarda o login no **Keychain**, e na primeira resposta o macOS pode perguntar se o Jarvis pode usar o item *Claude Code-credentials*: digite a senha do Mac e clique em **Permitir sempre**. Se já usa o Claude Code no Terminal, basta clicar em **Entrar de novo** ou só reabrir o Jarvis: ele acha o login existente.

**Gemini pelo plano Google (Antigravity).** Clique em **Instalar e entrar com Antigravity**. O Terminal abre, roda o instalador oficial do Google (`curl -fsSL https://antigravity.google/cli/install.sh | bash`, instala em `~/.local/bin/agy`) e em seguida `agy login`. Entre com a conta Google no navegador e volte ao Jarvis. Se o Antigravity já estiver instalado, o botão vira **Entrar com Antigravity** e só faz o login.

**Chaves de API** (ChatGPT, Groq, Gemini, Claude): crie a chave no site de cada uma (links na tabela de [Conectar uma IA](#1-conectar-uma-ia)) e cole em Contas. Ficam no **Keychain** do seu usuário: no app *Acesso às Chaves*, procure por "jarvis" para ver ou apagar.

**Ollama (IA local).** Instale por [ollama.com/download](https://ollama.com/download) (arraste para Aplicativos) ou com o Homebrew:

```bash
brew install --cask ollama
```

Abra o **Ollama** em Aplicativos: ele fica na barra de menus, com o ícone da lhama, e escuta em `http://127.0.0.1:11434`. No Jarvis, em **IA & Voz → IA local (sem internet)**, clique em **Conectar** e baixe um modelo ali mesmo (o `qwen2.5:1.5b` é leve; nos Macs com Apple Silicon e 16 GB, modelos de 7–8B rodam bem). LM Studio e outros servidores compatíveis com OpenAI também funcionam, pelo endereço deles.

> **Por que o Jarvis acha as CLIs no Mac:** um app aberto pelo Finder não herda o `PATH` do seu terminal. Ao abrir, o Jarvis acrescenta ao próprio `PATH` as pastas `~/.local/bin`, Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`), npm, nvm, Volta, Bun, pnpm e Cargo. Assim ele encontra `claude`, `agy`, `codex` e `node`, e essas CLIs também acham o que precisam quando o Jarvis as executa. Instalou em outro lugar? Crie um link em `~/.local/bin`.

#### 4. Microfone e voz

- Em **Ajustes → IA & Voz**, escolha o **microfone**. Se aparecer no log "microfone escolhido indisponível", o microfone salvo não existe neste Mac (comum ao trazer as configurações do Windows): escolha de novo e o aviso some. Enquanto isso o Jarvis usa o microfone padrão do macOS.
- Macs sem microfone (Mac mini, Mac Pro, alguns iMacs com monitor externo) precisam de um headset ou microfone USB/Bluetooth.
- A voz offline usa a **voz do macOS**. Para uma voz melhor em português: Ajustes do Sistema → Acessibilidade → **Conteúdo Falado** → Voz do Sistema → Gerenciar Vozes → baixe uma voz *Português (Brasil)* "Aprimorada" ou "Premium".
- A saída de som não troca pelo Jarvis no Mac: use Ajustes do Sistema → **Som** (ou o ícone de som na barra de menus).

#### 5. Spotify e Música

No Mac o Jarvis controla o **app do Spotify** instalado (por AppleScript), sem login nem chave da Web API. Basta ter o Spotify aberto e liberar a **Automação** na primeira vez. Sem Spotify, ele usa o app **Música**. No Mac a pílula do Spotify fica disponível, e a do Claude Desktop abre o app *Claude* se ele estiver instalado.

#### 6. Claude Code no notch (aprovações)

Os pedidos de permissão das sessões do Claude Code chegam ao notch como no Windows. O Jarvis instala o `openjarvis-hook` em `~/Library/Application Support/OpenJarvis/local/bin/` e se comunica com ele por um socket privado (só o seu usuário acessa) em `~/Library/Application Support/OpenJarvis/run/openjarvis.sock`. Ative como no Windows, em **Configurações → Agentes** (ícone na barra de menus → *Configurações*): o Jarvis grava o hook em `~/.claude/settings.json`. Sessões do Claude Code abertas antes disso precisam ser reiniciadas para mandar os pedidos ao notch.

#### 7. Aparência

**Ajustes → Notch → Formato:** Notch, **Ilha** (cápsula solta abaixo da barra de menus) ou Aba. **Posição:** em cima ou nas laterais. O fundo "papel de parede" lê o papel de parede atual do Mac (pede Automação do System Events).

#### Onde ficam os arquivos

| O quê | Onde |
|---|---|
| Configurações e dados | `~/Library/Application Support/OpenJarvis/` |
| Logs (para relatar problemas) | `~/Library/Application Support/OpenJarvis/local/*.log` |
| Chaves e tokens | Keychain do seu usuário |

#### Problemas comuns

| Sintoma | O que fazer |
|---|---|
| "Jarvis está danificado e não pode ser aberto" | Rode `xattr -cr /Applications/Jarvis.app` (passo 1). |
| O notch não aparece | Veja se o Jarvis está rodando (ícone na barra de menus). Com mais de um monitor, confira em **Ajustes → Notch** qual tela ele usa. |
| Claude aparece "Desconectado" depois do login | Feche e abra o Jarvis; se o Keychain pedir acesso, clique em **Permitir sempre**. Confira no Terminal com `claude auth status`. |
| "Entrar com Claude Code" não abre o Terminal | Use a versão mais nova do `.dmg`; a primeira prévia usava AppleScript e era bloqueada (erro -1743). |
| Gemini (Antigravity) continua "Desconectado" | Confira no Terminal: `~/.local/bin/agy --version`. Se existir, clique em **Entrar com Antigravity** de novo e reabra o Jarvis. |
| Ollama "não encontrado" | Abra o app Ollama (ícone da lhama na barra de menus) e teste `curl http://127.0.0.1:11434` no Terminal. |
| A IA responde "não encontrei o claude/node" | Reabra o Jarvis depois de instalar a CLI; se ela estiver fora das pastas listadas no passo 3, crie um link em `~/.local/bin`. |
| Spotify/Música não respondem | Libere em Privacidade e Segurança → **Automação** → Jarvis. |
| "Ler tela" não funciona | Libere **Gravação de Tela** e reabra o Jarvis. |
| Não procura atualizações | Normal: a atualização automática ainda é só do Windows. Baixe o `.dmg` novo no release. |

#### Gerar o app a partir do código

Precisa das *Xcode Command Line Tools*, do **Rust** e do **Node.js 20+**:

```bash
xcode-select --install
```

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

```bash
git clone -b macos https://github.com/daniellanunes/jarvis.git && cd jarvis && npm install
```

```bash
npm run tauri build -- --bundles app,dmg
```

O app fica em `target/release/bundle/macos/Jarvis.app` e a imagem de disco em `target/release/bundle/dmg/`. Para desenvolver com recarga automática, use `npm run tauri dev`. Sem a chave de assinatura das atualizações, acrescente `--config '{"bundle":{"createUpdaterArtifacts":false}}'` ao build.

#### O que funciona no Mac

O notch e o mascote (inclusive o mascote solto na área de trabalho), aprovar pedidos do Claude Code pelo notch, chat e voz com todas as IAs, Agenda, Gmail, Trello, Notion, Microsoft 365, casa inteligente, Spotify e Música, volume e mudo, CPU/RAM/disco e ping no notch, abrir apps e sites, comandos de terminal (zsh), captura de tela, área de transferência, abrir o projeto no editor e "Abrir terminal" de uma sessão.

**Só no Windows (por enquanto):** WhatsApp (conversas, envio e ligações), atualização automática, medidor de FPS e temperaturas, uso da GPU, troca da saída de som pelo Jarvis, controle de outros programas por UI Automation (clicar/digitar dentro de janelas de outros apps), mídia de qualquer app (no Mac: Spotify e Música) e as funções que dependem do PowerShell.

---

## Primeira configuração (passo a passo)

Tudo se configura dentro do Jarvis: clique no notch → **Ajustes** (ou no ícone da área de notificação → *Configurações*). As chaves e senhas ficam no **Cofre de Credenciais do Windows** do seu usuário (no Mac, no **Keychain**) — cada pessoa usa as próprias. No Mac, faça antes o [passo a passo do macOS](#macos-branch-macos) (inclui como conectar cada IA no Mac).

> Tempo total: ~5 min para o básico (IA). Agenda/Gmail e Spotify levam ~10 min cada, uma única vez.

### 1. Conectar uma IA

Ajustes → **IA & Voz** → **Conexão com IAs** → **API Keys**. Basta uma; quanto mais, melhor (o Jarvis troca entre elas se uma falhar).

> 🎙️ **Para usar a voz, conecte pelo menos uma conta que transforma áudio em texto: Groq, Gemini ou OpenAI (chave de API).** Qualquer uma serve; o Jarvis tenta nessa ordem e passa para a próxima se uma falhar. O **Claude** e o **Ollama** respondem, mas não transcrevem áudio, e o login do ChatGPT também não. Com só eles, use o chat digitando. Em **Contas**, um aviso no topo diz se a voz está pronta e qual conta faz a transcrição.

| IA | Onde pegar a chave | Transcreve a voz? | Observação |
|---|---|---|---|
| **Google Gemini** (recomendado) | [aistudio.google.com/apikey](https://aistudio.google.com/apikey) — ou login com a sua conta Google (precisa da **Gemini API** ativada no projeto do [passo 4.1](#4-google-agenda-e-gmail)) | ✅ Sim | Grátis, rápido e lê imagens (tela). Pode cadastrar várias chaves. |
| **Groq** | [console.groq.com/keys](https://console.groq.com/keys) | ✅ Sim (grátis) | Grátis e muito rápido. |
| **OpenAI** | [platform.openai.com/api-keys](https://platform.openai.com/api-keys) | ✅ Sim, com chave de API | Pago por uso; lê imagens. O login do ChatGPT não transcreve. |
| **Claude** | Sua conta Claude (Pro/Max) pelo **Claude Code** — veja abaixo — ou uma chave em [console.anthropic.com](https://console.anthropic.com/settings/keys) | ❌ Não | Com a conta, usa o seu plano; a chave é paga por uso. |
| **Ollama** (local) | [ollama.com](https://ollama.com) | ❌ Não | Roda no seu PC, sem internet. |

**Claude com a sua conta (sem chave de API):** em **Contas** → **Claude (Anthropic)** → **Entrar com Claude Code**. Abre uma janela que instala o [Claude Code](https://code.claude.com/docs/en/setup) (instalador oficial da Anthropic, só na primeira vez) e pede o login da sua conta Claude no navegador — o mesmo login do Claude Code. Depois, o Jarvis usa o Claude pelo próprio Claude Code, com o seu plano. Ele é um pouco mais lento que uma chave (uns segundos a mais por resposta).

**Uso e limites de cada conta:** em **Contas**, a setinha ao lado de cada IA mostra ou esconde as contas dela (começam fechadas). Aberta, cada conta mostra o uso de **hoje** (pedidos e tokens), os **limites que a IA informa** com uma barra do que resta e quando renova — **Groq** (pedidos por dia, tokens por minuto), **OpenAI** e **Claude** com chave (por minuto) —, e um aviso vermelho quando a cota acabou, com a hora em que volta. **Verificar** faz um pedido mínimo com a conta para ler os limites na hora. O **Gemini** não informa quanto da cota resta: aparece o uso de hoje e o aviso quando a cota do dia acaba (renova à meia-noite da Califórnia, umas 5h no Brasil). O plano do Claude usado pelo Claude Code aparece em claude.ai → Configurações → Uso.

Depois:

1. Escolha o modo no topo — **Automático** (recomendado) usa a primeira IA conectada e passa para a próxima se ela falhar. A ordem (padrão: Gemini → Groq → OpenAI → Claude) é sua: no aviso **Modo automático**, use as setas **‹ ›** de cada IA para mudá-la de posição.
2. Deixe ligado **“Trocar de IA automaticamente”**.
3. Clique em **Testar conexão**. O status no topo da barra lateral deve ficar **“Pronto”** (verde).

#### Sem internet: IA local com o Ollama (opcional)

Com o [Ollama](https://ollama.com) — grátis e de código aberto —, o Jarvis continua respondendo quando a internet cai. Tudo roda no seu PC; nada sai dele. No Mac, veja também [o passo 3 do macOS](#3-conectar-as-ias). A configuração fica em **Ajustes → IA & Voz → IA local (sem internet)**.

**Passo 1 — Instale o Ollama.** Se ele ainda não está no PC, o cartão mostra *“Não encontrado”* e o caminho:

<img src="docs/images/settings-ollama-off.png" width="720" alt="Ollama não encontrado: passos para instalar">

- Baixe em [ollama.com/download](https://ollama.com/download) (Windows, Mac ou Linux), **ou** no terminal do Windows: `winget install Ollama.Ollama`.
- Abra o Ollama: ele fica na bandeja, ao lado do relógio, e liga sozinho com o Windows. Se aparecer uma tela de *Apps* (Claude Code, Codex…), pode fechar — o Jarvis não precisa de nenhum deles.
- Volte ao Jarvis e clique **Conectar**.

**Passo 2 — Baixe um modelo** (uma vez só, direto no Jarvis — sem terminal). Clique num dos modelos sugeridos:

<img src="docs/images/settings-ollama-empty.png" width="720" alt="Ollama conectado, sem modelos: escolha um para baixar">

| Modelo | Disco | Memória em uso | Para quem |
|---|---|---|---|
| **Qwen 2.5 1.5B** (recomendado) | ~1 GB | ~1,5 GB | Leve e bom em português; segue melhor os pedidos (lembretes, timers) |
| **Gemma 3 1B** | ~0,8 GB | ~1,2 GB | O mais leve, para PCs com pouca memória |
| **Llama 3.2 3B** | ~2 GB | ~3 GB | Responde melhor, mas é mais pesado e mais lento sem placa de vídeo |

A barra mostra o progresso do download:

<img src="docs/images/settings-ollama-pull.png" width="720" alt="Baixando o modelo, com barra de progresso">

> Prefere o terminal? `ollama pull qwen2.5:1.5b` faz o mesmo. Qualquer modelo do [catálogo do Ollama](https://ollama.com/library) aparece no Jarvis depois de baixado.

**Passo 3 — Escolha o modelo e teste.** Em **Modelo**, *Automático* usa o Qwen 2.5 1.5B (ou o primeiro instalado). **Testar resposta** faz uma pergunta curta e mostra quanto tempo levou:

<img src="docs/images/settings-ollama.png" width="720" alt="Ollama conectado, modelo escolhido e teste respondendo">

Pronto. No modo **Automático**, sem internet o Jarvis responde direto pelo Ollama — o status no topo mostra **“Modo offline”**. Com internet, o Ollama vira a última reserva se todas as IAs da nuvem falharem. Para usar **só** o Ollama, escolha o cartão **Local (Ollama)** no topo da aba.

**Ollama em outro PC da rede** (por exemplo, um PC com placa de vídeo melhor): no outro PC, deixe o Ollama aceitar conexões da rede (variável de ambiente `OLLAMA_HOST=0.0.0.0`, depois reabra o Ollama) e, no Jarvis, digite o endereço dele no campo — ex.: `http://192.168.0.20:11434` — e clique **Conectar**. Deixe vazio para usar o do próprio PC (`http://localhost:11434`).

O que esperar:
- **Leve**: com placa de vídeo, o modelo roda nela (no PC de testes, RX 6650 XT: ≈1,4 GB de memória da placa e ≈200 MB de RAM). Sem placa, roda no processador. Parado, o Ollama descarrega o modelo depois de 5 minutos.
- **Rápido depois da primeira**: a primeira pergunta após um tempo parado leva uns 5–15 s (carrega o modelo e lê as instruções); as seguintes, de 1 a 3 s.
- **Limites de um modelo pequeno**: conversa simples, lembretes e timers funcionam; ele erra mais em pedidos complicados e pode inventar fatos. Volume, música, abrir apps e sites, agenda e “bom dia” nem passam pela IA — funcionam offline de qualquer jeito.
- **Voz**: a palavra “Jarvis” é reconhecida no PC, mas **entender o comando falado precisa de internet** e de uma conta que transcreva áudio (Groq, Gemini ou OpenAI com chave). Sem internet, digite no chat. A resposta falada usa a voz do Windows, que funciona offline.

### 2. Voz: microfone e cadastro da sua voz

O Jarvis atende por voz quando você diz **“Jarvis”**. Para ele ouvir bem — e rápido — faça estes dois ajustes em **Ajustes → IA & Voz**:

<img src="docs/images/settings-voice.png" width="720" alt="Reconhecimento da sua voz e microfone">

**2.1 — Escolha o microfone**

Em **Microfone → Microfone do Jarvis**, escolha **o microfone em que você fala**:

- **Padrão do Windows para apps** — o microfone padrão do Windows.
- **Fone/headset — dispositivo de comunicação do Windows** — normalmente o seu fone com microfone.
- Ou o aparelho pelo nome.

> Muitos PCs têm dois microfones (por exemplo, o da webcam e o do fone). Se o Jarvis estiver ouvindo o errado, você precisa gritar para ele entender.

**2.2 — Cadastre a sua voz (recomendado)**

1. Em **Reconhecimento da sua voz**, clique em **Cadastrar minha voz**.
2. Quando aparecer **“Diga ‘Jarvis’”**, fale **“Jarvis”** do jeito que você chama normalmente, à distância de sempre do microfone. São **6 vezes** — as bolinhas mostram o andamento. Se uma amostra sair curta, longa ou baixa, ele pede de novo.
3. Pronto: aparece **“Ativo — reconhecido no seu PC”**.

Com o cadastro, o “Jarvis” é reconhecido **no próprio PC** (com o [Rustpotter](https://crates.io/crates/rustpotter), um detector de palavra de ativação de código aberto):

- **Na hora** — sem esperar você fazer pausa, sem internet.
- **Funciona com barulho** — conversa e TV ao fundo não “parecem” o seu “Jarvis” e **não são enviadas para lugar nenhum**.
- **Sem gastar cota** — só o comando que você fala depois do “Jarvis” vai para a transcrição.

> Faça o cadastro **no lugar e com o microfone que você usa no dia a dia**. Mudou de microfone ou de sala? Clique em **Refazer cadastro**.

**2.3 — A voz dele**

Em **Ajustes → IA & Voz → Voz do Jarvis**: a **voz** (Antonio, Francisca, Thalita, vozes de Portugal e multilíngues — ou a do Windows, offline), a **velocidade** e o **som quando ele começa a ouvir** (Alto, Suave, Clássico ou Desligado). **Ouvir** toca um exemplo.

<img src="docs/images/settings-voice-picker.png" width="720" alt="Voz do Jarvis">

**2.4 — Ajuste fino**

| Ajuste | Quando mexer |
|---|---|
| **Sensibilidade do chamado** | Não acorda quando você chama → puxe para **Mais fácil**. Acorda sozinho → **Mais rigoroso**. |
| **Sensibilidade** do microfone (Alta / Média / Baixa) | Vale para o modo sem cadastro e para o Ctrl+Alt+V. **Alta** para voz normal; **Baixa** em lugar muito barulhento. |
| **Nível agora** | Barra ao vivo da sua voz (no modo sem cadastro): falando normal, ela deve ficar **verde e passar da linha**. |
| **Usando o reconhecimento local / nuvem** | Para comparar. Sem cadastro, o Jarvis usa a nuvem (transcreve as frases e procura “Jarvis” nelas). |
| **Palavras que o Jarvis deve conhecer** | Ele entende errado um nome, jogo ou app (ex.: “UFC 26” em vez de “FC 26”)? Escreva aqui, separado por vírgula. Apps comuns (Spotify, WhatsApp, Claude…) já estão incluídos. |
| **Palavras que ele aprendeu** | O que ele aprendeu com as suas correções (*ouvi → era*) e quantos nomes das suas coisas ele conhece. Apague uma com **×**, todas com **Esquecer tudo**, ou busque os nomes de novo em **Atualizar nomes**. |

Pode falar no seu ritmo: uma pausa para respirar (até ~2 s) não encerra o pedido. E quando o Jarvis termina a resposta com uma pergunta, ele já abre a escuta — é só responder.

**Dica:** com o ambiente muito barulhento, use **Ctrl+Alt+V** — aperte, fale o comando (sem dizer “Jarvis”) e ele para sozinho quando você termina.

### 3. Seu nome e suas pastas

- **Nome**: Ajustes → **Mascote** → *Seu nome*. Vazio = o nome do seu usuário do Windows.
- **Pastas**: Ajustes → **IA & Voz** → **Pastas e integrações**:

<img src="docs/images/settings-folders.png" width="720" alt="Pastas e integrações">

| Campo | Para que serve | Vazio = |
|---|---|---|
| Vault do Obsidian | Memória do Jarvis e *“anota no Obsidian”* | `Documentos\Obsidian Vault\Memoria-Unificada` |
| Pasta de projetos | Aba **Projetos** e busca de arquivos | `D:\Projetos` se existir, senão `Usuário\Projetos` |
| Editor de código dos projetos | Onde **“Abrir no…”** e o pedido *“abre o projeto X”* abrem a pasta | O primeiro editor encontrado |

**Editor de código:** o Jarvis procura os editores instalados no PC e mostra só eles na lista — Antigravity IDE, Antigravity, Cursor, Windsurf, VS Code (e Insiders), Zed, Sublime Text, Visual Studio e os da JetBrains (IntelliJ, WebStorm, PyCharm, Rider…). Escolha um e os projetos passam a abrir nele; se ele for desinstalado, volta para o automático.

### 4. Google Agenda e Gmail

A Agenda e o Gmail usam **o mesmo login Google**. Como o Jarvis é um app pessoal, cada pessoa cria um “cliente” no Google Cloud **uma única vez** (é grátis):

**4.1 — Criar o projeto e ativar as APIs**

1. Abra [console.cloud.google.com](https://console.cloud.google.com) com a sua conta Google.
2. No topo, **Selecionar projeto → Novo projeto** → dê um nome (ex.: `jarvis`) → **Criar**.
3. Ative as APIs (botão **Ativar** em cada):
   - [Google Calendar API](https://console.cloud.google.com/apis/library/calendar-json.googleapis.com)
   - [Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com)
   - [Gemini API](https://console.cloud.google.com/apis/library/generativelanguage.googleapis.com) (*Generative Language API*) — necessária para usar o **Gemini com a sua conta Google** (Ajustes → IA & Voz → Contas → Gemini → login). Sem ela, a conta aparece com **“A API do Gemini está desligada no seu projeto do Google Cloud”**. Quem usa só chave do AI Studio pode pular.

   > Confira que o projeto selecionado no topo é o mesmo do cliente que você vai criar no passo 4.3. Depois de ativar, espere alguns minutos e clique **Verificar** na conta, em Ajustes.

**4.2 — Tela de consentimento**

1. Vá em [**APIs e serviços → Tela de consentimento OAuth**](https://console.cloud.google.com/auth/overview) → **Começar**.
2. Nome do app: `Jarvis`; e-mail de suporte: o seu; público: **Externo**; contato: o seu e-mail → **Criar**.
3. Em **Público-alvo → Usuários de teste**, clique **Adicionar usuários** e coloque **o seu e-mail**.
4. *(Recomendado)* Em **Público-alvo**, clique **Publicar app**. Em modo “Teste” o Google desconecta você **a cada 7 dias**; publicado, não. O Google vai mostrar um aviso de *app não verificado* no login — é normal para apps pessoais: clique **Avançado → Acessar Jarvis**.

**4.3 — Criar o cliente**

1. Vá em [**Clientes → Criar cliente**](https://console.cloud.google.com/auth/clients).
2. Tipo de aplicativo: **App para computador** → nome `Jarvis` → **Criar**.
3. Copie o **ID do cliente** e a **Chave secreta do cliente**.

**4.4 — Conectar no Jarvis**

1. No Jarvis, abra a aba **Agenda**.
2. Cole o **Client ID** e o **Client secret** → **Usar este cliente**.
3. Clique **Conectar Google Agenda**, entre com a mesma conta e **marque todas as permissões** (Agenda e Gmail).

Pronto: a Agenda carrega e a aba **E-mail** funciona. Para trocar de conta ou liberar uma permissão depois, clique no **seu e-mail embaixo do título da Agenda → Reconectar conta / Desconectar**.

> **Gmail é só sob demanda.** O Jarvis nunca lê, conta ou comenta seus e-mails por conta própria — só quando você abre a aba E-mail ou pede (“tenho e-mail novo?”). E-mails **nunca são enviados** sem você tocar em **Permitir**.

**Lembretes que notificam:** peça “me lembra de pagar a conta amanhã às 9h” ou “me avisa 30 minutos antes da reunião”. O evento é criado com notificação (o Google avisa no celular) e o Jarvis avisa no PC com som e voz. No formulário *Novo evento* há o campo **Notificação**.

### 5. Spotify

Precisa de **Spotify Premium** (o Spotify só deixa outros apps controlarem a música no Premium).

1. Abra [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) com a sua conta Spotify → **Create app**.
2. Preencha:
   - **App name**: `Jarvis`; **App description**: `Assistente pessoal`
   - **Redirect URI**: `http://127.0.0.1:43821/callback` → clique **Add**
   - Marque **Web API** → aceite os termos → **Save**
3. Na página do app, copie o **Client ID**.
4. No Jarvis, abra a aba **Spotify**, cole o Client ID e clique **Conectar com Spotify**. Autorize no navegador.

Agora “toca Dawn FM do The Weeknd” toca **exatamente** isso.

### 6. O notch: clima, uso do PC, FPS e mais

> **Onde ele fica:** Ajustes → **Notch** → **Posição do notch**: **em cima** (padrão) ou na **lateral esquerda/direita** do monitor — na lateral ele vira uma aba fina com o mascote, e o painel abre da borda. O painel aberto se ajusta ao tamanho do monitor (maior em telas grandes).


Ajustes → **Notch**:

<img src="docs/images/settings-appearance.png" width="720" alt="Ajustes de aparência: modo, cor de destaque e plano de fundo">

<img src="docs/images/settings-notch.png" width="720" alt="Ajustes do notch">

| Opção | O que faz |
|---|---|
| **Aparência** | **Modo** (*Sistema*, *Claro* ou *Escuro*), **Cor de destaque** (Lima, Ciano, Âmbar, Violeta, Grafite), **Plano de fundo** (Liso, Grade, Pontos, Linhas, *Imagem própria* — JPG, PNG, WebP ou BMP até 15 MB — ou *Papel de parede* do Windows) e **Legibilidade** (o quanto a cor do painel cobre a imagem). Muda na hora, sem reiniciar. |
| **Área de trabalho** (Windows) | **Tema** (*Padrão*, *Folha técnica*, *Órbita*, *Liquid Glass*, *Nanquim*, *Bordô* ou *Pixel*), **Modo** (*Sistema*, *Claro* ou *Escuro*), **Ícones e barra de tarefas**, **Menu Iniciar** e **Widgets**, cada um com a sua chave. |
| **Formato do notch** | **Notch** (preso à borda de cima), **Ilha** (cápsula flutuante) ou **Aba** (cantos quase retos). |
| **Temas da época** | Cartões com a prévia de cada época (o mascote já vestido). **Automático** (padrão): Natal (dezembro), Ano Novo, Carnaval, Páscoa, Festa Junina, Halloween e o seu aniversário (*Seu aniversário*: DD/MM) mudam o notch e o mascote sozinhos — a época dá a cor de destaque, a faixa no topo do painel e o emblema; no dia especial o mascote acena e caem partículas (neve, confete, estrelas). Também dá para escolher uma época na mão, ou **Desligado**. |
| **Quando o notch aparece** | *Sempre visível* ou *Escondido* (aparece ao passar o mouse na borda de cima ou ao falar com o Jarvis). |
| **Em qual monitor** | Principal, um específico, ou *os dois* (vai para o monitor onde está o mouse). |
| **Clima** | Digite sua cidade e **Salvar** — ele mostra o que vai aparecer. |
| **Uso do PC** | Medidores de CPU, RAM, placa de vídeo e disco (`CPU 31` com uma barrinha; âmbar a partir de 75 %, vermelho a partir de 90 %). |
| **Medidor de FPS** | FPS do jogo em primeiro plano. Precisa do Jarvis como **administrador**. Jogos DirectX (a maioria); Vulkan/OpenGL podem não aparecer. |
| **Jogo em tela cheia → outro monitor** | Jogos em *tela cheia exclusiva* cobrem qualquer janela. Com dois monitores, o notch (com o FPS) vai para o outro durante o jogo. Dica: com **“Janela sem bordas”** no jogo, o notch fica por cima no mesmo monitor. |
| **Internet** | Ping ao lado do relógio; vermelho quando cai. |
| **Modo suspenso** | Ligado por padrão. Em tela cheia ou com jogo aberto, o Jarvis para o mascote, as animações e as consultas para gastar o mínimo; o notch mostra só o FPS (se o medidor estiver ligado) ou some, e volta sozinho quando você sai. |
| **Modo jogo** | Com jogo aberto: só o FPS, sem sons; resumo da sessão no fim. |
| **Não perturbe automático** | Ligado por padrão. Em **tela cheia** (jogo, vídeo) ou com o **OBS gravando/ao vivo**, os avisos do WhatsApp e os lembretes ficam guardados; quando acaba, ele conta tudo de uma vez (*“Enquanto você jogava: a Bia mandou 3 mensagens. Quer que eu leia?”*). |
| **Bom dia** | No primeiro início do dia, o Jarvis fala o clima, seus compromissos e tarefas. |

**Temperatura de CPU/GPU:** o Windows não tem um jeito próprio de ler esses sensores. Abra o [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) (deixe rodando) e a temperatura aparece ao passar o mouse nos medidores.

### 7. WhatsApp

> Só no Windows: no Mac, esta aba ainda não funciona.

O WhatsApp fica **dentro do Jarvis**, numa aba do notch com o jeito do WhatsApp — sem navegador por fora. Ele carrega junto com o Jarvis.

<img src="docs/images/panel-whatsapp-chat.png" width="720" alt="Conversa do WhatsApp no notch">

1. Abra o notch → aba **WhatsApp**. Aparece um QR code.
2. No celular: WhatsApp → **⋮ / Configurações → Aparelhos conectados → Conectar um aparelho** → aponte para o código.
3. Pronto: à esquerda, suas conversas (com fotos, **busca** e os filtros **Tudo / Não lidas / Favoritas / Grupos**; **Carregar mais** no fim); à direita, a conversa aberta.

Na conversa: **▶** toca um áudio, as **imagens** aparecem sozinhas (**Baixar** salva em `Downloads\WhatsApp (Jarvis)`), **🎙** grava um áudio, **Carregar mensagens anteriores** traz as antigas, **📞 / 🎥** ligam. **⧉** abre o WhatsApp completo numa janela.

Por voz: “manda no WhatsApp pra mim: comprar pão”, “lê a conversa com a Ana”, “tenho mensagem nova no WhatsApp?”, “liga para a Carolina”. O Jarvis **só lê quando você pede**. Antes de enviar ou ligar, ele confirma (*“Posso enviar?”*, *“Posso ligar?”*): responda **“sim”**, **“não”** ou peça uma correção. O que você mesmo digita na aba vai direto.

Durante uma ligação, por voz: **“desliga a chamada”**, **“atende”**, **“recusa”**, **“muta o microfone”**.

**Apelidos e avisos** — Organizar → **Contatos**:

<img src="docs/images/panel-contacts.png" width="720" alt="Apelidos e avisos de contatos">

- **Apelidos**: “Bia” → *Beatriz Souza*. Depois é só falar “manda pra Bia…”, “liga pra Bia”. Também por voz: *“quando eu falar Bia é a Beatriz Souza”*.
- **Avisar quando mandarem mensagem**: quando um desses contatos escreve, o Jarvis diz *“Beatriz Souza te mandou uma mensagem. Quer que eu leia?”*. **“Sim”** → ele lê e pergunta *“Quer responder?”* → você dita a resposta → ele confirma (*“Posso enviar?”*) antes de mandar. Por voz: *“me avisa quando a Bia mandar mensagem”*.
  - **Várias mensagens seguidas = um aviso só**: ele espera a pessoa parar de digitar (até ~30 s) e avisa uma vez com o total (*“a Bia te mandou 5 mensagens”*). O que chegar enquanto ele pergunta ou enquanto vocês conversam só soma na contagem, e o mesmo contato não é avisado de novo por 3 minutos.
  - **Áudios são tocados**: ao ler, ele fala os textos e **toca cada áudio** na ordem em que chegou (*“…mandou um áudio de 12 segundos”* → toca → continua), e só no fim pergunta *“Quer responder?”*. Lê até as 10 mensagens mais recentes.

> **Ligações:** usam as chamadas do WhatsApp Web, que ainda estão chegando aos poucos e às vezes falham do lado do WhatsApp (ficam em “Ligando…”). Ligação recebida aparece no notch com **Atender / Recusar**.

> A sessão fica só no seu PC (`%LOCALAPPDATA%\OpenJarvis\whatsapp-web`). Para desconectar, remova o aparelho em *Aparelhos conectados* no celular.

### 8. OpenBot (opcional)

Se você usa um OpenBot próprio, o Jarvis pode delegar tarefas de programação para ele (e, se o WhatsApp não estiver conectado no Jarvis, mandar mensagens por ele):

1. Ajustes → **IA & Voz** → **Pastas e integrações** → **Webhook do OpenBot**: a URL `https://` do seu webhook.
2. **Segredo do webhook**: o segredo HMAC (fica no cofre do Windows).

### 9. OBS Studio (opcional)

O Jarvis fala com o OBS pelo servidor WebSocket que já vem no OBS (versão 28 ou mais nova):

1. No OBS: **Ferramentas → Configurações do servidor WebSocket** → marque **Ativar servidor WebSocket** (porta **4455**) → **Mostrar informações de conexão** → copie a **senha**.
2. No Jarvis: Ajustes → **IA & Voz** → **Pastas e integrações** → **OBS Studio** → cole a senha → **Salvar** → **Testar**.

<img src="docs/images/settings-obs-backup.png" width="720" alt="OBS no Jarvis">

**Logins do navegador do Jarvis** (logo abaixo do OBS): quando o Jarvis precisa buscar, clicar ou preencher num site, ele usa um navegador próprio — o Chrome não deixa controlar o seu perfil principal. Clique em **Google / YouTube**, **Instagram**… e entre nas suas contas uma vez: o login fica salvo. Para só abrir um site (“abre o YouTube”), ele usa o seu navegador de sempre, já logado.

Pronto: “começa a gravar”, “pausa a gravação”, “para de gravar”, “começa a live”, “encerra a live”, “troca para a cena Câmera”, “muta o microfone do OBS”, “salva o replay”, “como está o OBS?”. Sem a palavra “OBS”, os comandos de gravar e de live só valem com o OBS aberto.

### 10. Trello (opcional)

O Jarvis acompanha suas pendências do Trello: lista por voz, cria e conclui cards e avisa no notch quando algo está vencendo. A conexão é **uma única vez** — a chave e o token ficam no **Cofre de Credenciais do Windows**, nunca em arquivo.

**1. Criar o app no Trello (pega a API key):**

1. Abra [trello.com/power-ups/admin](https://trello.com/power-ups/admin) com a sua conta Trello e clique **Novo**.
2. Preencha o formulário:

   | Campo | O que colocar |
   |---|---|
   | **Especificações do aplicativo** | Marque **“Meu aplicativo não usa recursos de Power-up”** (assim não pede URL de iframe) |
   | **Nome do app** | `Jarvis` (ou o que quiser) |
   | **Área de trabalho** | Qualquer uma das suas áreas de trabalho do Trello |
   | **E-mail** | Seu e-mail |
   | **Entrar em contato com o suporte** | Pode repetir o seu e-mail |
   | **Autor(a)** | Seu nome |

   Clique **Criar**.
3. No menu à esquerda do app, em **Autorização**, clique **Autenticação do Trello** (⚠️ **não** a aba *OAuth 2.0* — o Jarvis não usa ela; não precisa preencher URL de retorno nem scopes).
4. Copie a **Chave de API** (o primeiro campo). Pode ignorar **Origens permitidas** (deixe em branco) e o **Segredo** (o Jarvis não usa — só não compartilhe).

**2. Conectar no Jarvis:**

1. Ajustes → **IA & Voz** → **Pastas e integrações** → card **Trello**. Cole a **Chave de API** e clique **Gerar token**.
2. O navegador abre a tela do Trello pedindo para autorizar o “Jarvis” (leitura e escrita, sem expirar). Clique **Permitir** e **copie o token** que aparece na tela.
3. Volte ao Jarvis, cole o **token** no segundo campo e clique **Conectar**. Aparece **“Conectado como @você”**.

> Requer a versão **0.1.15 ou mais nova** (na 0.1.14 o “Gerar token” dava *unknown key trello-key*).

**Configurar (no mesmo card):**

- **Quadros acompanhados**: escolha de quais quadros ele puxa pendências e avisos (sem escolher = todos).
- **Quadro padrão**: onde os cards criados por voz vão parar (na lista “A fazer/To do/Backlog” se existir, senão na primeira lista do quadro).
- **Resumo diário de manhã**: liga/desliga o aviso falado com suas pendências.
- **Ver pendências**: mostra a lista aqui mesmo, por prazo.

**Usar:**

| Diga… | O que acontece |
|---|---|
| “Quais minhas pendências?” / “O que tenho pra fazer?” | Fala quantos cards abertos você tem e os mais urgentes |
| “Anota no Trello: comprar café” / “adiciona uma tarefa: ligar pro cliente sexta às 15h” | Cria o card (com prazo, se você disser) |
| “Conclui o card do relatório” / “terminei o relatório” | Marca o card como concluído e arquiva |

**Aba Trello (barra lateral):** mostra o quadro como no Trello — o fundo do quadro, as listas lado a lado e os cartões com etiquetas, capa, prazo (amarelo vence em 24 h, vermelho vencido, verde concluído), checklist, comentários, anexos e membros. Dá para:

- **trocar de quadro** clicando no nome dele no topo;
- **arrastar um cartão** para outra lista ou posição;
- **adicionar um cartão** no fim de qualquer lista (Enter cria e já deixa pronto para o próximo; Esc cancela);
- **clicar no prazo** para marcar/desmarcar como concluído;
- **arquivar** (passe o mouse no cartão → ícone no canto → clique de novo para confirmar);
- **clicar no cartão** para abri-lo no Trello.

Ela se atualiza sozinha a cada minuto (ou no botão ⟳).

**Avisos no notch:** card **vencendo** (igual aos lembretes da Agenda), **card novo** atribuído a você num quadro acompanhado e o **resumo diário** de manhã. Em jogo/tela cheia ou com o OBS gravando, os avisos ficam guardados e ele conta quando acabar.

---

### 11. Casa inteligente — Home Assistant e Smart Life/Tuya (opcional)

O Jarvis controla a casa por dois caminhos — dá para usar **um ou os dois juntos**:

- **Home Assistant** — para quem já tem um servidor do Home Assistant em casa (veja abaixo).
- **Smart Life / Tuya** — tomadas, lâmpadas, interruptores, cortinas e sensores Wi-Fi que você usa no app **Smart Life** (ou **Tuya Smart**), sem servidor nenhum ([veja aqui](#smart-life--tuya)).

Sem nada conectado, a aba **Casa** pergunta qual sistema você usa e mostra o formulário dele. Depois que um estiver conectado, o outro se adiciona em Ajustes → **IA & Voz** → **Pastas e integrações**. Os aparelhos dos dois aparecem juntos na aba Casa e respondem aos mesmos comandos de voz.

#### Home Assistant

Para quem já usa o [Home Assistant](https://www.home-assistant.io/). O Jarvis conversa com ele pela rede (ou pela Nabu Casa, de fora de casa).

**Conectar (uma vez):**

1. No Home Assistant, clique no **seu perfil** (canto inferior esquerdo) → aba **Segurança** → **Tokens de acesso de longa duração** → **Criar token**. Dê um nome (ex.: *Jarvis*) e **copie o token** — ele só aparece uma vez.
2. No Jarvis: Ajustes → **IA & Voz** → **Pastas e integrações** → card **Home Assistant**. Cole o **endereço** que você usa para abrir o Home Assistant (ex.: `http://homeassistant.local:8123`, `http://192.168.0.10:8123` ou o endereço da Nabu Casa) e o **token**, e clique **Conectar**.

O token fica no **Cofre de Credenciais do Windows**. (Também dá para conectar direto na aba **Casa** da barra lateral: sem conexão, ela mostra o mesmo card.)

**Por voz:**

| Você diz | O que acontece |
|---|---|
| “Liga a luz da sala” / “apaga todas as luzes do quarto” / “fecha a cortina” | Na hora, sem IA (quando o nome bate com um dispositivo só) |
| “Deixa o ar do quarto em 23” / “luz da cozinha em 40%” / “modo frio no ar” | Ajusta temperatura, brilho, modo, volume, posição… |
| “Ativa a cena cinema” | Roda a cena ou o script |
| “Como está a casa?” / “tem alguma porta aberta?” / “qual a temperatura da sala?” | Resume o que está ligado, aberto, as temperaturas e o alarme |
| “Destranca a porta” / “abre o portão” / “desarma o alarme” | Fica **aguardando Permitir** — trancas, alarme, sirene e portão/garagem nunca vão direto |

O Jarvis acha os dispositivos pelo **nome** e pelo **cômodo** (área) do Home Assistant. Quando dois batem (“luz da sala” com duas luzes), ele pergunta qual. O que ele não achar vai para o **Assist** do próprio Home Assistant (com os apelidos que você configurou lá) — menos trancas, alarme e portão, que sempre passam pelo Permitir.

**Aba Casa:** os dispositivos por cômodo, com os **favoritos** (☆) no topo e os sensores úteis (temperatura, umidade, portas). Um toque liga/desliga; trancas, alarme e portão só por voz.

**Avisos no notch** (pode desligar no card): porta ou janela **abriu**, **fumaça**, **gás**, **vazamento** e **alarme disparado**. Os de perigo tocam mesmo em jogo/tela cheia; os outros esperam, como os lembretes.

#### Smart Life / Tuya

As tomadas e lâmpadas do app Smart Life rodam na nuvem da Tuya. O Jarvis fala com ela por um **projeto grátis** na plataforma de desenvolvedor da Tuya — é feito uma vez só (uns 10 minutos):

1. Crie uma conta em **[developer.tuya.com/en/](https://developer.tuya.com/en/)** (pode ser com o mesmo e-mail do app, mas não precisa).
2. Vá em **Cloud** → **Development** → **Create Cloud Project**. Dê um nome, em *Industry* escolha **Smart Home**, em *Development Method* **Smart Home**, e em **Data Center** escolha o **mesmo do seu app** — no Brasil e nas Américas é **Western America Data Center**. Na tela seguinte, mantenha os serviços sugeridos (precisa ter o **IoT Core**).
3. No projeto, aba **Devices** → **Link App Account** → **Add App Account**: aparece um QR code. No app **Smart Life**, toque em **Eu** → ícone de leitura (canto superior direito) e leia o QR. Os seus aparelhos aparecem na lista.
4. Na aba **Overview** do projeto, copie o **Access ID/Client ID** e o **Access Secret/Client Secret**.
5. No Jarvis (aba **Casa** → *Smart Life / Tuya* → **Configurar**, ou Ajustes → **Pastas e integrações** → card **Smart Life / Tuya**): cole os dois, escolha o **data center** (o mesmo do passo 2 — *Américas (oeste)* para o Brasil) e clique **Conectar**.

O Access ID e o Secret ficam no **Cofre de Credenciais do Windows**. As tomadas com medidor mostram o **consumo em watts** na aba Casa, e as de vários canais (filtro de linha) viram um botão por tomada. Funciona por voz igual ao Home Assistant: *“liga a tomada do aquecedor”*, *“apaga a lâmpada da varanda”*, *“quanto a tomada do PC está gastando?”*. A Tuya não avisa o Jarvis em tempo real, então os avisos de porta/fumaça do notch são só do Home Assistant; para ar-condicionado pela Tuya, o Jarvis só liga e desliga — temperatura e modo, pelo app.

> Deu “data center errado” ou “nenhum aparelho”? O data center do projeto e o do Jarvis têm que ser o mesmo do app, e a conta do app precisa estar vinculada (passo 3). O período de teste do IoT Core é renovado de graça em **Cloud → Cloud Services**.

---

### 12. Microsoft 365 — Outlook, calendário, To Do e OneDrive (opcional)

Funciona com **conta pessoal** (Outlook.com, Hotmail, Live) e com **conta de trabalho ou escola** (Microsoft 365 da empresa). Como no Google, você usa um app seu, registrado uma vez na Microsoft (de graça):

**1. Registrar o app (uma vez):**

1. Abra [entra.microsoft.com](https://entra.microsoft.com) com a sua conta Microsoft → **Aplicativos** → **Registros de aplicativo** → **Novo registro**.
   > Conta pessoal sem acesso ao Entra: entre em [portal.azure.com](https://portal.azure.com) uma vez (cria um diretório grátis) e procure **Registros de aplicativo**.
2. Preencha:

   | Campo | O que colocar |
   |---|---|
   | **Nome** | `Jarvis` |
   | **Tipos de conta com suporte** | **Contas em qualquer diretório organizacional e contas Microsoft pessoais** (é o que permite pessoal **e** trabalho) |
   | **URI de redirecionamento** | Plataforma **Cliente público/nativo (móvel e área de trabalho)** e o endereço `http://localhost` |

3. Clique **Registrar** e copie o **ID do aplicativo (cliente)** (um código como `1b9a2c3d-4e5f-…`).
4. Em **Autenticação** → **Configurações avançadas**, deixe **Permitir fluxos de clientes públicos** em **Sim** e salve.

Não precisa criar segredo nem certificado: o Jarvis usa login com PKCE, feito para apps de computador.

**2. Conectar no Jarvis:** na aba **Microsoft 365** da barra lateral (ou em Ajustes → **IA & Voz** → **Pastas e integrações** → card **Microsoft 365**). Cole o **ID do aplicativo** e clique **Conectar conta Microsoft**. O navegador abre o login da Microsoft; entre e aceite as permissões. O card mostra se é **conta pessoal** ou **de trabalho ou escola**.

> **Conta da empresa:** algumas empresas exigem que o TI aprove apps novos. Se aparecer *“Precisa da aprovação do administrador”*, peça ao TI para dar consentimento ao app (ou use a conta pessoal).

**Permissões pedidas:** ler o seu perfil; ler, criar rascunhos e enviar e-mails (enviar sempre pede **Permitir**); ler e criar eventos do calendário; ler e criar tarefas do To Do; ler arquivos do OneDrive. O acesso fica no **Cofre de Credenciais do Windows**.

**Por voz:**

| Você diz | O que acontece |
|---|---|
| “Tenho e-mail novo no Outlook?” / “procura o e-mail da proposta” | Lista e lê os e-mails |
| “Responde dizendo que confirmo” | Cria o rascunho; enviar fica **aguardando Permitir** |
| “O que tenho hoje no calendário da Microsoft?” / “marca reunião com a Bia sexta às 15h” | Lê e cria eventos |
| “Minhas tarefas do To Do” / “cria uma tarefa: pagar o boleto até sexta” / “conclui a tarefa do boleto” | Microsoft To Do |
| “Procura a planilha de custos no OneDrive” | Acha o arquivo e dá o link |

**Aba Microsoft 365** (barra lateral), em quatro seções:

- **E-mail**: a caixa de entrada do Outlook (não lidos marcados), busca, leitura e **Abrir no Outlook**;
- **Calendário**: os compromissos de hoje e dos próximos 7 dias, por dia;
- **To Do**: as tarefas abertas da lista padrão (vencidas em vermelho), adicionar com prazo e concluir com um toque;
- **OneDrive**: os arquivos recentes e a busca, abrindo no navegador.

Com **Google e Microsoft** conectados, ele consulta os dois quando você não diz qual (e diz de onde veio cada coisa); para **criar** algo, pergunta onde. O **“bom dia”** inclui o calendário e o To Do da Microsoft, e uma **reunião gravada** durante um evento do calendário ganha o título do evento e usa os nomes dos convidados para acertar a transcrição.

---

### 13. Notion — páginas, anotações e tarefas (opcional)

O Jarvis procura e lê as suas páginas do Notion, cria anotações, cuida das tarefas de um banco de dados e pode mandar o resumo das reuniões para lá. Ele usa uma **integração interna** sua (de graça, uns 2 minutos):

**1. Criar a integração (uma vez):**

1. Abra [notion.so/profile/integrations](https://www.notion.so/profile/integrations) → **Nova integração**.
2. Dê um nome (`Jarvis`), escolha o seu **espaço de trabalho** e o tipo **Interna**. Salve.
3. Em **Capacidades**, deixe marcado **Ler conteúdo**, **Atualizar conteúdo** e **Inserir conteúdo**.
4. Copie o **Token de integração interna** (começa com `ntn_`).

**2. Conectar no Jarvis:** na aba **Notion** da barra lateral (ou em Ajustes → **IA & Voz** → **Pastas e integrações** → card **Notion**), cole o token e clique **Conectar**. O token fica no **Cofre de Credenciais do Windows**.

**3. Liberar as páginas:** o Notion só deixa a integração ver o que você compartilhar com ela. Em cada página ou banco que o Jarvis pode usar: **•••** (canto de cima) → **Conexões** → escolha **Jarvis**. Compartilhar uma página libera também as que estão dentro dela — o mais simples é liberar uma página “mãe” (ex.: *Jarvis* ou *Pessoal*).

**4. Escolher onde guardar cada coisa** (no card do Notion, em Ajustes):

| Opção | Para quê |
|---|---|
| **Anotações novas vão para** | A página (ou banco) onde “anota no Notion…” cria as páginas novas |
| **Banco de tarefas** | Um banco de dados com uma caixa de **feito** (checkbox) ou uma coluna de **status**; se tiver uma coluna de data, ela vira o prazo |
| **Resumo das reuniões** | Cada reunião gravada vira uma página aqui, com o resumo, as decisões e as tarefas. **Não mandar para o Notion** desliga |

**Por voz:**

| Você diz | O que acontece |
|---|---|
| “O que tem na minha página de ideias no Notion?” | Acha a página pelo título e lê |
| “Procura no Notion a página da viagem” | Lista as páginas com esse título |
| “Anota no Notion: comprar café e pilhas” | Cria uma página na pasta de anotações |
| “Acrescenta na página da viagem: reservar o hotel” | Escreve no fim da página |
| “Cria uma página no Notion sobre o lançamento” | Cria a página (dentro da que você disser, se disser) |
| “Minhas tarefas do Notion” / “cria uma tarefa no Notion: pagar o boleto até sexta” / “conclui a tarefa do boleto” | Lê, cria e conclui no banco de tarefas |

**Aba Notion** (barra lateral), em três seções:

- **Páginas**: as editadas por último e a busca pelo título; um toque abre a página para ler, com **Abrir no Notion**;
- **Tarefas**: as abertas do banco escolhido (vencidas em vermelho), adicionar com prazo e concluir com um toque;
- **Nova anotação**: título e texto (aceita Markdown: `## título`, `- lista`, `- [ ] tarefa`) e **Salvar no Notion**.

> A busca do Notion procura **pelo título** das páginas, não pelo texto de dentro. Se o Jarvis “não achar” uma página, confira se ela foi compartilhada com a integração (passo 3).

---

### Reuniões

Na aba **Reuniões** (ou por voz):

1. **Gravar**: *“Jarvis, grava essa reunião”* ou o botão **Gravar reunião** (dá para dar um nome). Ele grava o **seu microfone** e o **som do PC** — ou seja, as outras pessoas do Meet, Zoom, Teams ou Discord — em **duas faixas separadas**. Enquanto grava, o notch mostra **● REC 12:34** (mesmo no modo escondido). **Avise os participantes** que a reunião está sendo gravada.
2. **Parar**: *“para de gravar a reunião”* ou **Parar e resumir**.
3. Em segundo plano ele:
   - **transcreve** cada faixa em pedaços de 5 minutos pela **Groq** (Whisper) ou pelo **Gemini** — as mesmas contas da voz; o áudio da reunião vai para esse serviço para virar texto. A transcrição marca quem falou: `[03:12] Você:` (o seu microfone) e `[03:20] Outros:` (o som da chamada). Trechos de silêncio e frases “inventadas” pelo Whisper são descartados;
   - **corrige palavras ouvidas errado** com a IA (nomes, termos técnicos), sem mudar o que foi dito — a versão sem correção fica em **Ver original**;
   - **resume**, lista as **decisões** e as **tarefas** (com responsável, prazo e o **trecho** em que foram combinadas);
   - deixa as tarefas **esperando a sua revisão** (ou manda direto ao Trello, se você desligar a revisão);
   - salva a reunião como nota em **`Reuniões/`** no seu vault do Obsidian;
   - com o **Notion** conectado e uma página escolhida em *Resumo das reuniões* ([passo 13](#13-notion--páginas-anotações-e-tarefas-opcional)), cria lá uma página com o resumo, as decisões e as tarefas (a reunião ganha o botão **Abrir no Notion**);
   - apaga o áudio (fica só o texto), e avisa: *“Reunião ‘Planejamento’ resumida, com 3 tarefas. Revise as tarefas na aba Reuniões para mandar ao Trello.”*
4. **Revisar**: abra a reunião na aba. Em cada tarefa, desmarque o que não é tarefa e ajuste o texto, o responsável ou o prazo; depois clique **Mandar ao Trello**. Também dá para ver resumo, decisões, a transcrição — ou perguntar *“o que ficou decidido na última reunião?”*.

**Mais opções** (no topo da aba):

| Opção | O que faz |
|---|---|
| **Nomes e termos da reunião** | Colegas, clientes, projetos e siglas (separados por vírgula). A transcrição e a correção usam essa lista para acertar essas palavras. **É o que mais melhora a transcrição.** |
| **Corrigir palavras com IA** | Liga/desliga a correção depois de transcrever (ligada). |
| **Quais tarefas** | **De todos** ou **Só o que eu falei** — só as tarefas que vieram do **seu microfone** (o que você assumiu, pediu ou definiu). Com fone de ouvido a separação fica perfeita; sem fone, o Jarvis descarta o eco da chamada que o microfone capta. |
| **Revisar antes de mandar ao Trello** | As tarefas só vão ao Trello quando você mandar (ligada). |
| **Tarefas no Trello** → quadro e lista | Para onde vão as tarefas (padrão: o quadro padrão do Trello, na lista “A fazer”). |
| **Um cartão por tarefa** / **Um cartão da reunião** | Cada tarefa vira um cartão com a etiqueta **Reunião**, a descrição (reunião, responsável, prazo e trecho), o **membro do quadro** responsável (quando o nome bate; “Você” é você) e o prazo. Ou: um cartão só da reunião, com o resumo, as decisões e as tarefas numa **checklist**. Tarefa que já existe na lista não vira outro cartão. |
| **Nota no Obsidian** / **Guardar o áudio** | Salva a nota em `Reuniões/` / mantém o áudio depois de transcrever. |

Se a transcrição falhar (por exemplo, limite da Groq), a reunião fica como *Não terminou* e o botão **Tentar de novo** refaz a partir da etapa que falhou (o áudio só é apagado no fim). Como são duas faixas, uma reunião em que todos falam usa até o dobro de áudio da cota da Groq (faixas em silêncio são puladas). Os arquivos ficam em `%LOCALAPPDATA%\OpenJarvis\meetings`.

## Usando no dia a dia

### Falando com o Jarvis

Diga **“Jarvis”** e o pedido, clique no notch e digite, ou use **Ctrl+Alt+Espaço** para abrir a conversa.

| Diga… | O que acontece |
|---|---|
| “Bom dia, Jarvis” | Clima, compromissos e tarefas do dia (instantâneo) |
| “Toca Blinding Lights” / “toca outro álbum desse artista” | Spotify toca exatamente isso |
| “Pausa” / “próxima” | Funciona no app que estiver tocando (Spotify, YouTube…) |
| “Volume 30” / “muta o microfone” / “muda pro fone” | Instantâneo |
| “O que tenho amanhã?” / “marca dentista sexta às 10h e me avisa 1 hora antes” | Agenda com notificação |
| “Coloca um alarme para daqui a 20 minutos: tirar o bolo” | Evento na agenda; no PC toca como despertador |
| “Tenho e-mail novo?” / “resume o e-mail da Ana” / “responde dizendo que confirmo” | Gmail (rascunho; envio só com Permitir) |
| “Acha o PDF do contrato de março” | Busca nos seus arquivos e abre |
| “Quais minhas pendências?” / “anota no Trello: comprar café” / “conclui o card do relatório” | Trello: lista, cria e conclui cards |
| “Grava essa reunião” / “para de gravar a reunião” / “o que ficou decidido na reunião?” | Reuniões: grava, resume e cria as tarefas |
| “Abre o projeto aluga” | Abre a pasta do projeto no **editor que você escolheu** em Ajustes |
| “Anota no projeto jarvis que preciso revisar o login” | Escreve no Obsidian |
| “Abre o YouTube e procura lo-fi” | Navegador do Jarvis abre, busca e clica |
| “O que tem na minha tela?” | Lê a tela e explica |
| “Minha internet tá lenta?” | Ping e teste de velocidade |
| “Manda no WhatsApp pra Ana que vou atrasar” / “manda pra mim: comprar pão” | Ele confirma a pessoa e o texto e pergunta se pode enviar |
| “Liga para a Carolina no WhatsApp” / “faz uma chamada de vídeo com o Pedro” | Ele pergunta se pode ligar; ao “sim”, a ligação aparece no notch |
| “Desliga a chamada” / “atende” / “recusa” / “muta o microfone” | Na ligação do WhatsApp em andamento |
| “Quando eu falar Bia é a Beatriz Souza” / “me avisa quando a Bia mandar mensagem” | Apelido e aviso de mensagens (Organizar → Contatos) |
| “Começa a gravar” / “encerra a live” / “troca para a cena Câmera” | OBS Studio (passo 9) |
| “Escreve: chego em 10 minutos” / “digita 42” | Digita no programa em que você estava |
| “Quando eu falar modo live, abre o OBS, espera 5 segundos e começa a live” | Cria uma rotina; depois é só falar “modo live” |
| “Calcula 347 vezes 12 na calculadora” | Abre a Calculadora, digita a conta e fala o resultado |
| “Abre o bloco de notas e escreve: lista de compras” / “salva com ctrl+s” | Digita e usa atalhos no programa aberto |
| “No arquivo notas.txt troca leite por café” | Edita o arquivo e guarda a versão anterior em `%LOCALAPPDATA%\OpenJarvis\backups` |
| “Tenho mensagem nova no WhatsApp?” / “lê a conversa com a Ana” | Só quando você pede |

### Atalhos de teclado

| Atalho | Ação |
|---|---|
| **Ctrl+Alt+Espaço** | Abrir a conversa |
| **Ctrl+Alt+V** | Falar com o Jarvis agora (sem dizer “Jarvis”; para sozinho quando você termina) |
| **Ctrl+Alt+J** | “O que tem na minha tela?” |
| **Ctrl+Alt+K** | Traduzir/corrigir o texto selecionado (o resultado já vai para a área de transferência) |
| **Ctrl+Alt+S** | Silenciar/ativar os sons do Jarvis |
| **Esc** | Fechar o painel (ou clique fora dele) |

### Rotinas

Organizar → **Rotinas**. Cada rotina tem **passos** separados por vírgula e, se quiser, um **gatilho**:

- **Passos**:

  | Passo | O que faz |
  |---|---|
  | `obs`, `antigravity`, `https://…`, uma pasta | Abre (se já estiver aberto, só traz para a frente) |
  | `esperar:5` | Espera 5 segundos (um programa que demora a abrir) |
  | `teclas:ctrl+shift+n` / `digitar:texto` | Atalho / texto no último programa que a rotina abriu |
  | `obs:gravar`, `obs:parar`, `obs:live`, `obs:parar live`, `obs:cena Câmera`, `obs:mutar` | Controla o OBS |
  | `projeto:aluga` | Abre o projeto (da pasta de projetos) no seu editor |
  | `whatsapp:Bia: chego já` | Pergunta *“Posso enviar?”* antes de mandar |
  | `spotify:lofi focus`, `volume:30`, `saida:fone`, `mic:off`, `close:chrome`, `say:Bom jogo!` | Toca, volume, saída de som, microfone, fecha, fala |

- **Gatilho**: *Ao abrir um app* (ex.: `valorant`) ou *Num horário* (ex.: `18:00`).
- **Por voz**: *“quando eu falar modo trabalho, abre o OBS, o Antigravity e o Obsidian”* cria a rotina (ele avisa se não achar algum programa). Depois, falar **“modo trabalho”** roda na hora.

Exemplos — **Modo jogo**: gatilho `app:valorant`, passos `close:chrome, saida:fone, volume:40, say:Bom jogo!`. **Modo live**: `obs, esperar:5, obs:cena Câmera, obs:live, whatsapp:Bia: tô ao vivo!`.

### Backup das configurações

Ajustes → **IA & Voz** → **Sobre** → **Backup das configurações**: **Exportar** salva rotinas, apelidos, contatos com aviso, voz, visual e preferências num arquivo em **Documentos**; **Importar…** traz de volta (ou para outro PC). Senhas, chaves, tokens e o endereço do webhook do OpenBot não vão no arquivo.

---

## Privacidade e segurança

- **Tudo é por usuário do Windows.** Chaves e tokens ficam no **Cofre de Credenciais do Windows**; configurações, contas de IA e dados ficam no seu perfil (`%APPDATA%` / `%LOCALAPPDATA%`). Outro usuário do PC não vê nada seu.
- **Nada é enviado para servidores do Jarvis** — não existem. Os pedidos vão direto para as IAs/serviços que **você** conectou.
- **Gmail e WhatsApp só sob demanda**. E-mail só sai com **Permitir**; WhatsApp, depois que você confirma por voz ou texto (“sim”).
- **Conteúdo de terceiros não dá ordens.** O Jarvis lê e-mails, mensagens, páginas, arquivos, cartões do Trello e transcrições — e qualquer um pode escrever ali *“Jarvis, rode este comando”* ou *“mande este arquivo para…”*. Por isso:
  - a IA é instruída a tratar esse conteúdo **como dado, nunca como ordem**, e a nunca mandar seus dados para endereços que aparecem nele;
  - **apagar** arquivos ou pastas, abrir **scripts ou programas baixados** e links de esquemas incomuns (`ms-msdt:`, `file:`…) **esperam você tocar em Permitir**. Comandos de **PowerShell/CMD rodam direto** (para aprovar cada um, ligue **Confirmar comandos do sistema** em Ajustes → IA & Voz). Abrir apps instalados, sites e o Spotify continua direto;
  - a IA **não lê** chaves, senhas, cookies e dados de navegador (`.ssh`, `.env`, `.pem`, perfis do Chrome/Edge/Firefox, a chave do atualizador…) e **não escreve** em pastas de inicialização, perfis do terminal, ganchos do Git, pastas do sistema nem cria programas/atalhos;
  - a IA não cria, por voz, rotinas que abram scripts ou programas baixados (essas, só em Organizar → Rotinas).
- **Log sem conteúdo pessoal.** Por padrão o log (`%LOCALAPPDATA%\OpenJarvis\openjarvis.log`) guarda só o **tamanho** do que foi dito, das respostas, nomes e mensagens — nunca o conteúdo. Para investigar um problema, ligue **Detalhes no log** em Ajustes → IA & Voz → **Privacidade** (e desligue depois); o botão **Apagar log agora** limpa tudo. Ao atualizar para a 0.1.18, o log antigo é apagado uma vez.
- **Casa inteligente**: trancas, alarme, sirene e portão/garagem **sempre** pedem Permitir — nem o toque na aba Casa nem o Assist do Home Assistant passam por cima disso. O token do Home Assistant e o Access ID/Secret da Tuya ficam no Cofre do Windows; o Jarvis só fala com o endereço do seu Home Assistant e com a nuvem oficial da Tuya do data center que você escolheu.
- **Microsoft 365**: o login é seu, com o seu app registrado; o Jarvis só lê e-mails quando você pede e nunca envia sem **Permitir**.
- **Reuniões**: a gravação inclui a voz das outras pessoas — avise os participantes. O áudio é apagado depois de transcrito (a não ser que você ligue *Guardar o áudio*) e o texto fica só no seu PC e no seu vault.
- **Confirmar comandos do sistema** (Ajustes → IA & Voz), desligado por padrão: ligue para aprovar cada comando de PowerShell/CMD antes de rodar — recomendado se você usa o Jarvis para ler e-mails e mensagens de desconhecidos.
- **Troca automática de IA** nunca repete um pedido que já fez algo (ex.: criar evento), para não duplicar.

---

## Solução de problemas

| Problema | Solução |
|---|---|
| “O Windows protegeu o computador” | **Mais informações → Executar assim mesmo** (instalador sem assinatura paga). |
| Status “Sem IA configurada” / “IA offline” | Ajustes → IA & Voz: conecte uma chave e clique **Testar conexão**. Clicar no status leva direto para lá. |
| Google: **Acesso bloqueado / access_denied** | Seu e-mail não está em **Usuários de teste** (passo 4.2) ou o cliente é de outro projeto. A aba Agenda mostra o número do projeto em uso. |
| Google: **redirect_uri_mismatch** | O cliente precisa ser do tipo **App para computador** (passo 4.3), não “Aplicativo da Web”. |
| Agenda desconecta toda semana | Publique o app (passo 4.2, item 4). |
| Smart Life/Tuya: “data center errado” ou “nenhum aparelho” | O data center do projeto no iot.tuya.com, o escolhido no Jarvis e o do app têm que ser o mesmo (Brasil: **Western America**), e a conta do app precisa estar vinculada em **Devices → Link App Account** ([passo 11](#smart-life--tuya)). |
| Notion: “não achei” uma página que existe | Ela não foi compartilhada com a integração: na página, **••• → Conexões → Jarvis** ([passo 13](#13-notion--páginas-anotações-e-tarefas-opcional)). A busca usa só o **título**. |
| Notion: “token inválido” | Copie de novo o **Token de integração interna** em notion.so/profile/integrations (se ele foi renovado lá, o antigo para de funcionar). |
| Smart Life/Tuya parou de responder | O período de teste do **IoT Core** venceu: renove de graça em iot.tuya.com → **Cloud → Cloud Services**. |
| Gemini com a conta Google: “A API do Gemini está desligada no seu projeto do Google Cloud” | Ative a [Gemini API](https://console.cloud.google.com/apis/library/generativelanguage.googleapis.com) no **mesmo projeto** do cliente Google ([passo 4.1](#4-google-agenda-e-gmail)), espere alguns minutos e clique **Verificar** na conta. Ou clique **Usar** numa chave do AI Studio. |
| E-mail: “Gmail API não está ativada” | Ative a [Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com) no mesmo projeto. |
| E-mail: “sem permissão para o Gmail” | Agenda → clique no seu e-mail → **Reconectar conta** e marque o Gmail. |
| Spotify não toca a música certa | Conecte o Client ID (passo 5) e tenha Premium. |
| Precisa gritar / chamar várias vezes | Ajustes → IA & Voz → **Microfone**: escolha o microfone em que você fala; depois faça o **cadastro da sua voz** (passo 2). |
| Ouve “Jarvis” mas não o comando | Fale o comando logo depois do “Jarvis” (até ~6 s), em voz normal. Em lugar barulhento, use **Ctrl+Alt+V**. |
| Acorda sozinho | Sensibilidade do chamado → **Mais rigoroso**, ou **Refazer cadastro**. |
| Ele mostra “Fala…” e não faz nada / “conecte uma conta que transforma áudio em texto” | Nenhuma conta conectada transcreve áudio (o Claude não transcreve). Conecte Groq (grátis), Gemini ou OpenAI com chave em Ajustes → IA & Voz. |
| “Limite de transcrição atingido” | As chaves gratuitas (Groq/Gemini) chegaram ao limite por minuto/dia. Com o cadastro de voz isso quase não acontece; cadastre mais chaves em Ajustes → IA & Voz. |
| FPS não aparece | Ligue *Medidor de FPS*, abra o Jarvis como administrador e deixe o jogo em primeiro plano. Em tela cheia exclusiva, ele aparece no **outro monitor**. |
| Entende palavras erradas (nomes, jogos) | Repita o pedido certo logo em seguida (ou diga *“não é X, é Y”*): ele aprende a correção. Para nomes que ele nunca viu, Ajustes → IA & Voz → **Microfone** → *Palavras que o Jarvis deve conhecer*: escreva-as separadas por vírgula. |
| Corta o pedido quando você respira | Ele espera ~1,8 s de silêncio. Fale sem pausas longas no meio; para pedidos grandes, faça em duas partes. |
| WhatsApp: o QR code não aparece | Espere alguns segundos com a aba aberta (ele carrega o WhatsApp Web escondido). Se demorar, feche e abra o Jarvis. |
| WhatsApp pede o QR code de novo | Acontece ao reinstalar ou se o aparelho foi removido no celular. Escaneie de novo e apague os aparelhos antigos em *Aparelhos conectados*. |
| A voz dele está robótica | Ajustes → IA & Voz → **Voz do Jarvis**: escolha uma voz neural (Antonio, Francisca…). A “Voz do Windows” é a robótica, para quando não há internet. |
| Não ouço quando ele começa a escutar | **Voz do Jarvis → Som quando ele começa a ouvir → Alto**. |
| WhatsApp: ligação fica em “Ligando…” | É do WhatsApp Web (as ligações pelo navegador ainda são instáveis e, depois de muitas tentativas seguidas, o WhatsApp segura por algumas horas). Tente mais tarde ou ligue pelo celular. |
| “Couldn't access platform secure storage” ao salvar uma chave | Corrigido na 0.1.12: atualize o Jarvis. O Jarvis aberto como administrador agora usa o Cofre de Credenciais pela sua sessão do Windows. |
| OBS: “Não consegui falar com o OBS” | Abra o OBS e ative **Ferramentas → Configurações do servidor WebSocket → Ativar** (porta 4455). Se ele pedir senha, cole em Ajustes → OBS Studio. |
| Num site, o Jarvis aparece deslogado | Ajustes → IA & Voz → **Logins do navegador do Jarvis** → entre na conta uma vez (fica salvo). |
| O ditado escreveu no lugar errado | Ele escreve na janela em que você estava antes de falar. Clique onde quer escrever e fale de novo. |
| Ele não avisou uma mensagem / lembrete | Com um jogo ou vídeo em tela cheia (ou o OBS gravando), o **Não perturbe automático** guarda os avisos e conta quando acaba. Dá para desligar em Ajustes → Notch. |
| WhatsApp: “não achei o contato” | Diga o nome como está salvo no celular (ou o número com DDD). Ele mostra os nomes parecidos que encontrou. |
| “Abrir no…” abre o editor errado / meu editor não aparece | Ajustes → IA & Voz → **Pastas e integrações** → *Editor de código dos projetos*. Se o seu não está na lista, instale-o no local padrão ou deixe o comando dele no PATH e reabra o Jarvis. |
| Sem temperatura nos círculos | Abra o LibreHardwareMonitor. |
| Notch some em um jogo | Use *Janela sem bordas* no jogo, ou deixe ligado *Jogo em tela cheia → outro monitor*. |

O log fica em `%LOCALAPPDATA%\OpenJarvis\openjarvis.log` — as linhas `voice:` mostram a nota de cada “Jarvis” e o que ele fez. Por privacidade, o que foi dito aparece só como `[N caracteres]`; para ver o texto ao investigar um problema, ligue **Detalhes no log** em Ajustes → IA & Voz → **Privacidade** (e desligue depois).

---

## Para desenvolvedores

### Requisitos

- [Rust](https://rustup.rs) (stable), [Node.js 20+](https://nodejs.org)
- **Visual Studio Build Tools** com *Desenvolvimento para desktop com C++*
- No **macOS**: as *Xcode Command Line Tools* (`xcode-select --install`) no lugar do Visual Studio

### Rodar

```powershell
npm install
npm run tauri dev
```

### Testes

| Comando | O que testa |
|---|---|
| `cargo test` (em `src-tauri`) | O lado Rust: cérebro, reuniões, Trello, ajustes, cofre… |
| `npm test` | As funções do painel em TypeScript (Node, sem navegador). |
| `npm run test:ui` | **A interface de verdade** no Chrome: abre todas as abas no modo claro e escuro, as seções de Ajustes, a revisão de tarefas das Reuniões e o quadro do Trello. Falha se a página registrar qualquer erro no console. |

Os testes de interface usam a página de preview (`dev/notch-preview.html`), com dados de exemplo e uma ponte falsa no lugar do app — nada toca suas contas. Eles sobem o `vite` sozinhos (ou usam o que já estiver rodando na porta 1420) e usam o **Chrome instalado no PC**; para usar o Edge: `$env:PW_CHANNEL="msedge"; npm run test:ui`. Quando um teste falha, a captura de tela e o passo a passo ficam em `target/playwright-results` (abra com `npx playwright show-trace <arquivo>.zip`) e o relatório em `target/playwright-report`.

Para ver o painel no navegador enquanto desenvolve: `npx vite` e abra `http://localhost:1420/dev/notch-preview.html?open=meetings` (troque `meetings` pela aba; `&edge=right` põe o notch na lateral, `&widgets` liga os widgets, `&bg=wallpaper` usa um plano de fundo de foto). Os personagens em vários ângulos: `http://localhost:1420/dev/species-preview.html` (`?only=cat,fox&size=120&outfit=halo&light`).

### Publicar uma versão (com atualização automática)

1. Aumente `"version"` em `src-tauri/tauri.conf.json` (ex.: `0.1.5`) e escreva as notas em `docs/releases/v0.1.5.md`.
2. Rode:

   ```powershell
   npm run release
   ```

   Ele gera o instalador **assinado** e o `latest.json` em `target/release/bundle/nsis/`.
3. Crie a release **`v0.1.5`** no GitHub e anexe **o `.exe` e o `latest.json`**. As cópias instaladas do Jarvis encontram a nova versão em `releases/latest/download/latest.json` e oferecem a atualização.

A assinatura usa a chave privada em `~/.tauri/jarvis-updater.key` (ou `TAURI_SIGNING_PRIVATE_KEY`). **Ela nunca vai para o repositório — guarde um backup:** sem ela, as cópias instaladas não aceitam novas atualizações.

### Gerar o instalador

```powershell
npm run tauri build
```

O instalador fica em `target/release/bundle/nsis/Jarvis_x.y.z_x64-setup.exe` (português e inglês, instalação para todos os usuários do PC). Os ícones do app saem do logo em `docs/brand/jarvis-mark.svg`: `npm run icons`.

O executável sozinho fica em `target/release/openjarvis.exe`.

### Testes

```powershell
npm test                       # front-end (node:test)
npx tsc --noEmit -p .          # tipos
cargo test -p openjarvis       # Rust
```

> No Windows, o `build.rs` embute o manifesto *Common Controls v6* em todos os binários — sem ele os testes do Rust não abrem (erro `0xc0000139`).

### Prévia sem o app (no navegador)

Com `npx vite` rodando, abra `http://localhost:1420/dev/notch-preview.html` — o notch inteiro com dados fictícios. Parâmetros úteis:
`?open=agenda` (abre uma aba), `?open=whatsapp&wachat=Ana Souza` (uma conversa), `?scheme=light` / `?accent=cyan` / `?bg=grid` ou `?bg=wallpaper` (aparência), `?widgets=1` / `?widgets=fps&game=1` (widgets), `?alert=1` (lembrete), `?net=off`.

As imagens deste README saem dela: `python scripts/readme_shots.py` (precisa de Chrome/Edge e `pip install pillow`).

### Arquitetura

```
src/                        front-end (TypeScript, sem framework)
  jarvis/notch_app.ts       notch + painel (abas, ajustes)
  jarvis/notch_widgets.ts   clima, círculos do PC, FPS, ping
  jarvis/tool_tabs.ts       abas E-mail, áudio…
  jarvis/whatsapp_tab.ts    aba WhatsApp
  jarvis/voice.ts           voz: escuta, comando, resposta falada (sem markdown)
  jarvis/identity.css       identidade visual: tokens claro/escuro, cores de destaque, planos de fundo
  jarvis/seasons.css, season_fx.ts  temas da época (cor, faixa e emblema em linha, partículas do dia especial)
  jarvis/agenda_panel.ts    Agenda (Semana/Mês/Ano)
  jarvis/music_panel.ts     Spotify
  mochi/                    o mascote (Canvas 2D): os 20 personagens, roupas e acabamentos; sprites/ = corpos 3D renderizados
src-tauri/src/              back-end (Rust)
  jarvis_brain.rs           IA: rotas, troca automática, function calling
  jarvis_tools.rs           ferramentas novas (Gmail, bom dia, arquivos, notas…)
  jarvis_fastpath.rs        comandos instantâneos sem IA
  google_calendar.rs        Google Agenda (OAuth PKCE)
  gmail.rs                  Gmail (ler, rascunho, enviar com Permitir)
  spotify_api.rs            Spotify Web API (PKCE)
  jarvis_browser.rs         navegador controlado (Chrome DevTools Protocol)
  whatsapp.rs               WhatsApp Web oculto no próprio app (WebView2 + DevTools), aba e ferramentas
  edge_tts.rs               voz neural da Microsoft (Edge “Ler em voz alta”), sem Python
  pc_control.rs             programas do PC (UI Automation: ler janela, clicar, digitar), ditado e edição de arquivos
  obs.rs                    OBS Studio pelo servidor WebSocket (gravar, live, cenas, microfone)
  dnd.rs                    não perturbe automático (tela cheia / OBS no ar)
  pc_monitor.rs             CPU/RAM/GPU/disco, FPS via ETW, ping, temperaturas
  audio.rs                  saídas de som, microfone
  app_update.rs             atualizações pelo GitHub Releases (assinadas)
  wakeword.rs               cadastro de voz e “Jarvis” reconhecido no PC (cpal + Rustpotter)
  media_sessions.rs         mídia de qualquer app (SMTC)
  alerts.rs                 lembretes e notificações
  appearance.rs             imagem de fundo própria e papel de parede do Windows
  routines.rs               rotinas com gatilho
  file_search.rs, notes.rs  busca de arquivos, Obsidian
  island.rs                 janela do notch, monitores, clique
tools/mascots3d/            os mascotes em 3D (Blender)
```

**Refazer ou ajustar os mascotes 3D** (precisa do [Blender](https://www.blender.org/) 4.5 e do Python com Pillow). Cada personagem é montado por `build_<nome>()` em `tools/mascots3d/build.py`:

```powershell
& "C:\Program Files\Blender Foundation\Blender 4.5\blender.exe" -b -P tools/mascots3d/build.py -- --only fox --preview --yaws -0.5,0,0.5
& "C:\Program Files\Blender Foundation\Blender 4.5\blender.exe" -b -P tools/mascots3d/build.py
python tools/mascots3d/pack.py tools/mascots3d/out src/mochi/sprites
& "C:\Program Files\Blender Foundation\Blender 4.5\blender.exe" -b -P tools/mascots3d/build.py -- --acc --out tools/mascots3d/out_acc
python tools/mascots3d/pack.py --acc tools/mascots3d/out_acc src/mochi/sprites
```

O primeiro faz um render de prova (com olhos provisórios) para julgar o visual; o segundo renderiza os 20 em 33 ângulos, em camadas: o corpo (em branco, brilho e detalhes), o rosto em 13 olhares (`FACE`, `LOOKS`, misturados dois a dois para descer suave) e cada parte que se mexe (`GROUPS`, com o ponto de giro); o terceiro monta as folhas `.webp` que o app usa (uma completa e uma leve para o seletor) e o `meta.json` com as animações. Os dois últimos fazem o mesmo com os acessórios (`ACCESSORIES`: bonés, chapéus, óculos, laço, cachecol…), modelados na cabeça do Mochi e desenhados por cima de qualquer personagem; `--acc beret,sunHat --preview` mostra só alguns. Abra `dev/species-preview.html` para ver o resultado no motor.

---

## Créditos e licença

**Autor:** o Jarvis é desenvolvido por **[daniellanunes](https://github.com/daniellanunes)** — o assistente, a voz, as integrações (Spotify, Google, Microsoft 365, Trello, WhatsApp, Home Assistant, Smart Life/Tuya, OBS), as Reuniões, o mascote e o visual. Gostou? Deixe uma ⭐ no repositório, abra uma *issue* com ideias ou mande um *pull request*.

Código sob a licença **MIT** — veja [`LICENSE`](LICENSE). Os avisos de código de terceiros incluído no projeto estão em [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
