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

## Não fazer

- Vidro, blur decorativo ou glow como estilo. O blur existe só para tornar uma foto de fundo legível.
- Cor fixa (`#fff`, `rgba(255,255,255,…)`) em superfície do painel. Use os tokens, senão o modo claro quebra.
- Mono em texto, gradiente em texto, barras laterais coloridas em cartões.
- Ilustração cheia, guirlanda brilhante ou partículas permanentes nas épocas.
