# Plano: shell egui → zgx + Luau

Objetivo: trocar só a camada de desenho do `shell/` (egui, ~20k linhas) por scripts Luau rodados pelo zgx 0.2.1,
mantendo todo o resto do Rust (CEF, extensões, downloads, senhas, blocker, song_id, store…). Referência: o
`ask-browser/app` (host Rust de 163 linhas + `ui/*.luau`). A branch `zgx-shell` é ignorada.

## Como o shell está hoje (o que muda e o que fica)

| Fica em Rust (sem egui, só reaproveita) | Vira Luau |
|---|---|
| `web.rs` (CEF, eventos, downloads, permissões), `page.rs`, `pages.rs` | `shell.rs` (layout: tabstrip/sidebar/card/bars) |
| `ext.rs`, `ext/crx.rs`, `ext_bridge/`, `extwin.rs` | `overlay.rs` (menus, tips, diálogos, omni, toast, find, pop) |
| `blocker.rs`, `passwords.rs`, `mailcodes.rs`, `store.rs`, `import.rs` | `settings.rs`, `onboarding.rs`, `downloads.rs` (parte visual) |
| `search.rs`, `site.rs`, `updates.rs`, `default_browser.rs`, `feedback.rs` | `switcher.rs` (Ctrl+Tab), `draw.rs`, `theme.rs` → `tokens.luau` |
| `song_id/`, `tray.rs`, `pipe.rs`, `win.rs` (DWM, cantos, hit-test) | `anim.rs`, `swoop.rs`, `sky.rs`, `relayout.rs` → `anime.animate`/`ui.effect` |
| `l10n.rs` + `l10n_pt.json` (publicado como `ui.shared("l10n")`) | `icons_data.rs` → `icon_data.luau` (Lucide) |

`main.rs` (2.5k linhas) se divide: o `App` com estado + `Act` vira o "modelo" Rust que publica estado e recebe ações;
`impl eframe::App::update` some.

Peças egui-específicas que exigem decisão:
- `swipe.rs` + `swipe.glsl` (shader glow): portar para `zgx-fx` ou refazer como animação de snapshot. Fase 5.
- `overlay::take_grab`/`grab_pixels` (captura da página para animação): usar snapshot do CEF como imagem no zgx.

## Arquitetura alvo

```
shell/
  src/main.rs        host zgx (como ask/app/src/main.rs): janela Titlebar::Hidden, fonte Geist, ScriptHost, watch
  src/bridge.rs      NOVO: estado Rust → ui.shared(...)  e  host.action(nome, ...) → Act
  src/*.rs           módulos de serviço atuais, sem `use eframe`
  ui/app.luau        → shell.luau, tokens, kit, model, bar, sidebar, tabstrip, menus, omni, settings, onboarding…
```

Contrato Rust↔Luau (um só lugar, `bridge.rs`):
- Publicado (`ui.shared`): `tabs`, `spaces`, `active`, `page_state` (url, título, loading, áudio, zoom),
  `downloads`, `settings`, `l10n`, `theme`, `suggestions`, `permission_asks`, `toasts`, `ext_actions`.
- Ações (`host.action`): `navigate`, `tab_new/close/select/move/pin/mute`, `space_*`, `back/forward/reload`,
  `omni_query`, `download_op`, `answer_permission`, `setting_set`, `ext_click`, `window_*`, `page_rect`.
- Atalhos: `zgx_run::serve_commands` (como o ask), substituindo `bind_keys` do egui.

## O risco nº 1: a página CEF dentro da janela zgx

Hoje as páginas são janelas-filhas CEF do HWND do egui (`win::hwnd` via raw-window-handle). O zgx 0.2.1 não expõe
HWND publicamente e desenha com wgpu/D3D12 + DirectComposition.
- Plano A: pegar o HWND da janela zgx (`FindWindowW` pelo título, como o `shot::grab` do ask, ou subclass via
  `win.rs`) e manter CEF como filhas, posicionadas pelo retângulo que o Luau reporta (`page_rect`, como o
  `page_live_resize` do ask original).
- Limite do Plano A: UI do zgx **não** passa por cima de uma HWND filha. Menus/omni/diálogos sobre a página
  precisam ser popups (zgx já cria `ZgxPopup` como janelas próprias) — verificar no spike.
- Plano B (se A falhar): CEF em OSR (offscreen) e textura no zgx. Mais custoso (input, IME, DPI); só se A não servir.

### Resultado da fase 0 (08/12/2026): Plano A funciona, com 4 ajustes

Spike em `spikes/zgx-cef/` (zgx 0.2.1, CEF 158, AMD). Página CEF filha + menu zgx por cima, abrindo na hora e
fechando por clique na barra ou na página. O que foi preciso:

1. **Superfície de redirecionamento.** O zgx sempre cria a janela com `WS_EX_NOREDIRECTIONBITMAP`
   (`window_info.rs`); assim filhas CEF ficam transparentes (com ou sem GPU/DComp no Chromium). Precisa virar opção
   do zgx. No spike: `ZGX_REDIRECT=1` numa cópia de `zgx-desktop` (`[patch.crates-io]`).
2. **Foco numa filha não é "app inativo".** O CEF toma o foco de teclado logo após o clique; o zgx então (a) fecha
   menus em `Focused(false)` e (b) segura popups em `app_active` (só `native_focused`). Corrigido contando a janela
   como ativa enquanto ela ou uma filha está em primeiro plano (`still_foreground`). Também precisa ir para o zgx.
3. **Acordar o loop.** Com o CEF na sua thread (`multi_threaded_message_loop`), mudanças do script só pintavam com
   outro evento. Paliativo: `PostMessage(WM_NULL)` a cada 16 ms. Rodar o CEF na thread do zgx
   (`do_message_loop_work`) **travou** o zgx (tela branca): o CEF despacha as mensagens do Win32 por dentro do loop.
4. **Clique na página fecha menus.** O zgx não ouve cliques na janela do CEF: hook `WH_MOUSE` na thread do CEF
   (como `web.rs::page_mouse` do egui) → `ui.shared("page_press")` → o Luau fecha o menu.

Pendentes: HWND por `FindWindowW` (pedir acessor ao zgx); setas/Enter no menu com o foco no CEF (não testado);
confirmar se o paliativo 3 ainda é necessário depois do ajuste 2.

## Andamento

- **Fase 1, primeiro passo (08/12/2026):** `perseus-shell --zgx [--open <url>]` abre o shell zgx no mesmo
  executável do egui (`src/zgx_host.rs`, `ui/app.luau`): barra com voltar/avançar/recarregar, endereço (usa
  `search::to_url`), botões da janela, uma aba CEF via o `web.rs` de sempre (`Web::with_wake`, `Web::place`, sem
  egui). `zgx-desktop/` é a cópia corrigida (`zgx-desktop.patch`).
- **Fase 1 concluída (09/12/2026):** `Titlebar::Inset`, ou seja, o zgx desenha os botões do Windows com snap
  layouts, cantos e bordas de resize (o `win.rs` do egui não é preciso; só `exclude_from_capture` na janela
  privada). `--screenshot <png>` espera a página carregar e usa `PrintWindow` (pega o CEF). Eventos do `web`:
  links de nova aba carregam na aba única e permissões são negadas, até haver abas e diálogos (fases 2 a 4).

- **Fase 2 (09/12/2026), mudada de rumo:** em vez de tirar o `App` do `main.rs` (cheio de tipos do egui; o egui
  sai no fim), o que os dois shells dividem é o disco: `src/bridge.rs` (sem egui, com testes) lê e grava as abas e os
  espaços nos mesmos arquivos do `store.rs` (`session.txt`, `spaces.txt`). O zgx tem barra de abas (selecionar,
  fechar, nova aba), troca de espaço, abas da sessão dormindo até ficarem na frente, links de nova aba e popups
  (`Event::Popup` → `Web::adopt`). Testes manuais: use `LOCALAPPDATA=<pasta>` para não mexer no perfil real.

- **Fase 3 (09/12/2026):** o layout do egui (sidebar de 248 pt com navegação, endereço, abas e espaços; a página num
  cartão arredondado). O host publica a paleta do `theme.rs` (`theme`, pelo tint/seed salvos) e os glifos Lucide do
  `icons_data.rs` (`icons`), então cores e ícones são os mesmos. Diferenças que ficam: o cartão começa abaixo dos
  botões do Windows (a janela do CEF os cobriria); favicons, Chats/Arquivo, mostrar/ocultar sidebar, favoritos e
  downloads entram com a fase 4.

- **Fase 4, primeira parte (09/12/2026):** menu de contexto da aba (recarregar, duplicar, fixar, silenciar, fechar,
  fechar as outras), atalhos do `key_act` do egui (`ui.command` com a janela em foco; o host repassa os da página
  em `page_key`), aviso de permissão como balão sob o endereço (um popup do zgx fica sobre o CEF) e toast de
  download. Faltam: omnibox com sugestões, busca na página, Ctrl+Tab com lista, tooltips, diálogos de extensão,
  editor de espaço e feedback.

- **Interface do ask (09/12/2026):** `shell/ui/` agora é a do ask-browser (`tokens`, `kit`, `icon_data`, `menus`,
  `sidebar`, `bar` copiados como estão; mudanças marcadas `perseus:`). `model.luau` mantém a API do ask, mas lê
  abas/espaços do host (`ui.shared("model")`, todas as abas) e cada mudança vira uma ação do host. A janela é
  `Titlebar::Hidden` como a do ask (os botões do Windows ficam no cabeçalho da sidebar); o Luau diz ao host onde o
  cartão começa (`card_left`) e onde a sidebar flutua sobre a página (`sidebar_cover`). Pastas (grupos) ficam só no
  Luau, sem salvar; o player é um vazio.

## Fases (cada uma termina com o app rodando)

0. **Spike (1–2 dias)** — host zgx mínimo em `shell/` + uma aba CEF filha redimensionando com a janela + um menu
   zgx abrindo por cima da página. Decide A ou B. Sem isso, nada mais começa.
1. **Esqueleto** — `main.rs` novo (copiar o do ask), `win.rs` aplicado ao HWND do zgx (DWM, cantos, resize edges,
   snap do maximizar), `--screenshot` mantido. Remover `eframe`/`egui_extras` do `Cargo.toml` no fim desta fase atrás
   de uma feature `egui` para poder comparar lado a lado.
2. **Bridge + modelo** — extrair o estado de `main.rs::App` para `bridge.rs`; publicar tabs/spaces/page_state;
   ações básicas. Rust testável sem UI.
3. **Shell principal em Luau** — tokens/kit (reaproveitar `tokens.luau`, `kit.luau` do ask, ajustando à paleta do
   `theme.rs`), tabstrip, sidebar (peek, resize, pins), barra/endereço, placements compact/docked, controles da janela.
4. **Overlays** — menus/submenus, tooltips, omni + sugestões, find, toast, diálogos (permissões, instalar extensão,
   editor de space, feedback), Ctrl+Tab switcher.
5. **Telas** — settings, onboarding, downloads, senhas/mailcodes UI, store; swipe/grab de página.
6. **Limpeza (feita em 16/12/2026)** — o shell egui saiu: o `App` do `main.rs`, `--egui` e seus módulos; do egui
   ficam só os tipos de geometria e cor (o crate `egui`, sem `eframe`). Era: apagar `draw.rs`, `anim.rs`, `swoop.rs`, `sky.rs`, `relayout.rs`, `overlay.rs`, `shell.rs`,
   `settings.rs` visual etc.; `just`/installer copiando `ui/` (ou scripts embutidos no release); bump de versão.

## Verificação por fase
- `--screenshot` comparado com o egui nas mesmas telas (placements, tema claro/escuro, pt/en).
- Checklist de comportamento por fase: abrir/fechar/arrastar aba, navegar, download, permissão, extensão,
  Ctrl+Tab, maximizar/snap, DPI 100/150%.

## Antes de começar
- A branch `zgx-shell` (29 commits, último 08/12/2026) não será usada; apagar só depois de confirmado.
- Confirmar no spike: HWND do zgx acessível e popups zgx sobre filhas CEF.
