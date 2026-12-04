# Jarvis — identidade visual

**Folha técnica.** O painel do Jarvis parece a folha de dados de um instrumento: linhas finas, rótulos pequenos em maiúsculas, números em mono, luzes de status. Nada de vidro decorativo, brilho ou gradiente por enfeite. Isso é uma ferramenta que se usa o dia todo, então a interface fica quieta e a informação aparece.

Código: `src/jarvis/identity.css` (carregado por último em `notch_app.ts`) e `src/jarvis/seasons.css`.

## Modo: claro, escuro, sistema

- `html[data-scheme="dark" | "light"]`. **Sistema** é resolvido em `applyTheme()` pelo `prefers-color-scheme` e segue a troca do Windows ao vivo.
- **O notch fica sempre escuro**: `.notch-pill`, `.notch-voice-bar`, `.notch-tip` e `.wake-strip` redeclaram os tokens escuros, porque são a extensão da borda da tela.
- O painel do Spotify continua escuro de propósito, porque imita o próprio Spotify.

## Tokens

`--ink` é um trio RGB e é usado como `rgb(var(--ink) / a)` em toda linha, hover e borda. Ele vale tinta clara no escuro e tinta escura no claro, então uma regra serve para os dois modos.

| Token | Escuro | Claro | Uso |
|---|---|---|---|
| `--ink` | `233 237 241` | `17 21 26` | linhas, hovers, tiques (`rgb(var(--ink)/a)`) |
| `--bg` | `#0d0f12` | `#f3f4f6` | painel |
| `--sidebar` | `#0a0c0e` | `#ebedf0` | barra lateral |
| `--card` | `#13161a` | `#ffffff` | cartões |
| `--well` | `#08090b` | `#e9ecef` | campos, poços |
| `--text-strong` / `--text` / `--text-2` / `--text-3` | `#fff` / `#e8ecf0` / `#b0b8c1` / `#808994` | `#06080a` / `#13171c` / `#3b434c` / `#5d6671` | hierarquia de texto |
| `--accent` | `--acc-d` | `--acc-l` | botões, item ativo, foco |
| `--accent-text` | `--acc-d` | `--acc-l-text` | destaque usado como texto (contraste AA no claro) |
| `--ok` / `--red` | `#34d399` / `#f87171` | `#059669` / `#dc2626` | status |

### Cores de destaque

`html[data-accent]`: o padrão é **Lima**, que não leva atributo; as outras são `cyan`, `amber`, `violet` e `graphite`. Cada uma define seis valores:

- `--acc-d` e `--acc-d-hi` para o escuro;
- `--acc-l`, `--acc-l-hi`, `--acc-l-fg` e `--acc-l-text` para o claro.

Lima: `#a3e635` no escuro, `#84cc16` no claro (texto `#3f6212`).

## Tipografia

- UI: **Segoe UI Variable Text** (`--font-ui`).
- Números: **Cascadia Mono** (`--font-mono`), com `tabular-nums`. Só em números: relógio, contadores, tempos de gravação e de música. Nunca em texto corrido.
- Rótulos de seção (`.sec-title` e afins): 10.5px, peso 650, maiúsculas, `letter-spacing .08em`, cor `--text-3`.
- Título de página: 18px, peso 650. A **assinatura** da identidade é `.page-title::after`, uma linha de cota com tiques nas pontas, como num desenho técnico.

## Superfícies e componentes

- Cartões: raio 10px, borda hairline de 1px e sem sombra. Nunca uma barra colorida na lateral.
- Item ativo da navegação: só o ícone na cor de destaque e o fundo `--press`. Sem barrinha.
- Status: `.status-dot` é um LED, com bisel interno e um ponto de luz. Sem halo.
- Controles nativos (checkbox, radio, range): `accent-color: var(--accent)`. Seleção de texto e barras de rolagem também seguem o tema.

## Plano de fundo

O plano de fundo é uma camada `.panel-bg` atrás do painel (`z-index:-1`, com isolation no `.notch-panel`).

- **Liso**: sem camada.
- **Grade**, **Pontos** e **Linhas**: padrões em `rgb(var(--ink)/…)`, que funcionam nos dois modos.
- **Imagem própria** e **Papel de parede**: a imagem vem do Rust (`appearance.rs`) como `data:` URL. No front ela fica desfocada sob a cor do painel com opacidade `--bg-dim`, o controle **Legibilidade** (20–90%). Com foto, a barra lateral e os cartões ficam translúcidos.

## Temas da época

Os temas da época são moderados, sem cara de efeito.

- A época troca o destaque (`html.season-X:root`, que vence o `data-accent`): Natal vermelho, Ano Novo dourado, Carnaval fúcsia, Páscoa lilás, Junina laranja, Halloween laranja-escuro e aniversário rosa.
- **Faixa** (`seasonStrip`): uma faixa de 24px em traço de linha, feita com um padrão SVG, corre no topo da coluna principal com as pontas esmaecidas. Opacidade .6.
- **Emblema** (`seasonIcon`): um ícone de linha 24×24, traço 1.5, em `currentColor`.
- **Partículas** (`attachSeasonCanvas`): só no dia especial, e nunca com `prefers-reduced-motion`.
- O mascote veste a roupa da época.

## Movimento e o mascote

Código: `src/mochi/life.ts` (o comportamento), `src/mochi/engine.ts` (o corpo) e `src/jarvis/life.css`.

- **O mascote reage ao que o Jarvis faz** (`MascotLife`, a cada quadro):
  - **ouvindo**: inclina para a frente, olhos arregalados e o corpo pulsa com a sua voz;
  - **pensando**: olha para cima e para o lado, com os pontinhos;
  - **falando**: um "aperto" por sílaba e pequenos acenos com a cabeça;
  - **aguardando Permitir**: quica com o "!";
  - **deu certo** (uma ação feita): pulinho, olhos felizes e faíscas;
  - **erro**: olhos retos e um "não" com a cabeça;
  - **aviso no notch**: olha para o texto.
- **Parado**: os olhos seguem o mouse em qualquer lugar da tela (o app manda a posição do cursor ~30×/s, ~14×/s com o painel aberto); um gesto a cada 10–25 s (olhar em volta, piscar duas vezes, espreguiçar, pulinho, piscadinha, bocejo depois de 3 min); balança discretamente com música (`danceAmp` 0.35); fica sonolento com 10 min sem uso e dorme com 30 (Zz). Qualquer atividade o acorda num susto. Em jogo/tela cheia, sem gestos nem dança. Gravando reunião, usa fone.
- **Dois cliques**: cambalhota. Um clique: o "aperto".
- **Os mascotes principais são persistentes** (`role`: `pill`, `bar`, `sidebar`, `hero`): o mesmo canvas e o mesmo motor entre redesenhos, para nenhuma animação ser cortada.
- **Início**: mascote grande ao lado da saudação. **Páginas vazias**: o mascote numa pose (dormindo, feliz, em dúvida), nunca só texto cinza.
- **Painel**: a lateral entra item por item (22 ms entre eles) e a página em seguida; trocar de página é um fade de ~160 ms; LEDs só pulsam enquanto algo acontece; o medidor de voz do notch segue o microfone de verdade.
- **Profundidade**: cartões um tom acima do painel (`--card #15191e` no escuro) com um fio de luz no topo (`--card-shadow: inset 0 1px 0`). Continua sem brilho, vidro ou gradiente.
- **Reduzir movimento** (Windows): o mascote fica parado (`still`: sem pulos, giros, respiração, dança ou partículas) — só a expressão muda e os olhos piscam; as transições do painel são desligadas.

## O acabamento do mascote

- **Corpo** (`shadeBody` em `engine.ts`): sobre a cor escolhida, luz principal de cima à esquerda, sombra suave do lado oposto, luz refletida na base, brilho largo e um reflexo pequeno e nítido, e uma borda num tom mais escuro da própria cor. Aspecto de brinquedo de vinil. Os mini mascotes continuam lisos.
- **Olhos**: olhos escuros e abertos ganham dois reflexos de luz (um grande em cima, um pequeno embaixo). Não em olhos que brilham (robô, neon) nem no pixel-art.
- **Acessórios e partes das espécies** (`finished`): desenhados numa camada e devolvidos com volume (luz em cima, sombra na base), uma borda fina escura e, os da frente, uma sombra suave sobre o corpo.

## Widgets do notch

Código: `src/jarvis/notch_widgets.ts` (estilos em `notch_motion.css`; na lateral, `layout.css`).

- **Medidores, não anéis**: cada um lê `CPU 31` (rótulo pequeno em maiúsculas + número em mono) sobre uma barra de 2 px. Cinza calmo; âmbar a partir de 75 %, vermelho a partir de 90 %. O detalhe (temperatura, GB, nome da peça) fica no balão ao passar o mouse.
- **Clima**: ícone colorido + temperatura em mono; a chance de chuva (≥ 30 %) com o ícone de gota. **Internet**: luz + ping.
- **Grupos separados por um fio** (como as seções de um painel de instrumentos).
- **Na lateral**: os grupos empilham dentro da aba de 52 px e o balão abre ao lado da aba, para o meio da tela.

## As espécies (Gato, Raposa, Robô, Fantasma, Slime, Coruja)

Código: `src/mochi/species.ts`. Folha de conferência: `dev/species-preview.html` (todas as espécies, 7 ângulos; `?only=cat&size=120&outfit=halo&pitch=0.3&light`).

- **Tudo gira junto com a cabeça.** O corpo não gira; o rosto desliza sobre ele como numa esfera. Cada parte é posicionada como o motor posiciona os olhos: um ângulo em volta da cabeça mais o giro (`around`). Nariz, focinho, bigodes, boca, bico e a tela do robô saem do **ponto médio entre os olhos** (`faceMid`), nunca de um deslocamento próprio.
- **Orelhas e tufos** (`drawEars`): assentados na borda do corpo naquele ponto (`topAt`), estreitam quando a cabeça gira (são placas viradas para a frente), a de trás vai para trás da cabeça e escurece um pouco, a de dentro só aparece de frente. Forma em duas curvas suaves (`earPath`) — nada de triângulo com cantos arredondados, que se dobra quando estreita.
- **Bigodes**: o lado que se afasta encurta. **Rabos**: a base fica sempre dentro do corpo e vai para o lado oposto ao rosto (`tailBase`); cabem no canvas. **Asas da coruja**: giram com o corpo.
- **Robô**: o rosto gira menos que a cabeça (`faceYaw` 0,55), para os olhos nunca saírem da tela; parafusos laterais com o mais próximo mais largo.
- **O Mochi não muda** (`faceYaw` = giro inteiro).

## Tamanho e posição do notch

- **Painel aberto** cresce com o monitor (`panel_size` em `island.rs`): ~62 % × 66 % da tela, entre 860 × 520 e 1120 × 720.
- **Posição** (Ajustes → Notch): **em cima** (padrão), **lateral esquerda** ou **lateral direita**. Na lateral, o notch fechado vira uma aba fina vertical (mascote, luz de status e hora), a barra de voz e o painel saem da borda, centralizados na vertical, e a faixa do modo escondido corre pela borda. Classes `html.edge-left` / `html.edge-right` (`layout.css`).
- **Com foto de fundo**: uma camada uniforme sobre a foto em toda a área de conteúdo, superfícies quase sólidas por cima e cabeçalhos fixos (dias da Agenda) translúcidos com desfoque — nunca faixas sólidas alternando com foto.

## Não fazer

- Vidro, blur decorativo ou glow como estilo. O blur existe só para tornar uma foto de fundo legível.
- Cor fixa (`#fff`, `rgba(255,255,255,…)`) em superfície do painel. Use os tokens, senão o modo claro quebra.
- Mono em texto, gradiente em texto, barras laterais coloridas em cartões.
- Ilustração cheia, guirlanda brilhante ou partículas permanentes nas épocas.
