# Prontidão da migração egui → zgx (11/12/2026)

**Veredito: quase pronto, mas ainda não dá para trocar.** A paridade de funções está praticamente completa. O que falta
são 4 bloqueios, quase todos de *entrega* (como o app é lançado e empacotado), e 1 de comportamento (vídeo em tela
cheia). Sem eles, quem instalar a próxima versão continua no egui ou recebe um zgx quebrado.

## Como foi verificado

Comparação do código, não só leitura de nomes:

| O que foi cruzado | egui | zgx | Resultado |
|---|---|---|---|
| Ações (`enum Act` do egui × `host.action` do zgx) | 97 ações | 104 ações no host | Todas as ações do egui têm equivalente |
| Chamadas `ui.invoke(...)` da Luau sem ação no host | — | 0 | Nenhuma chamada vai para o vazio |
| Chaves de configuração (`DEFAULTS` em `settings.rs`) | 79 | 78 usadas | Só falta `assistant_button` (a assistente, excluída de propósito) |
| Linhas das telas de Configurações (`SRow`) | 40 chaves | 39 | Idem: só a assistente |
| Atalhos (`key_act` do egui × `M.SHORTCUTS`) | 16 grupos | 24, regraváveis | Coberto; falta só Ctrl+H (ver abaixo) |
| Eventos do CEF tratados (`web::Event`) | 15 | 13 | Faltam 2: `StoreUninstall` (item 5) e `Relaunched` (já substituído por `links.rs`) |
| Testes | — | 90 testes Rust ok, 2 testes de UI Luau ok | Cobertura de UI baixa |

Módulos que só o egui usa e já têm versão zgx: `overlay.rs` (diálogos em `dialog.luau`), `downloads.rs`
(`tray.luau`/`flight.luau`), `site.rs` (painéis do endereço em `bar.luau`), `switcher.rs` (`switcher.luau`),
`swipe.rs` (`swipe.luau`), `tray.rs` (`tray.luau`), `relayout.rs` (`M.relayout` em `app.luau`), `extwin.rs`
(`zgx_extwin.rs`), `onboarding.rs` (`zgx_onboarding.rs` + `onboarding.luau`).

## Bloqueios (precisam estar feitos antes de trocar)

### 1. O app ainda abre o egui por padrão
`main.rs` só entra no zgx com `--zgx`. Todo lugar que lança o programa sem a flag abre o egui:
- atalhos do instalador (`installer/perseus.iss`: `perseus.exe` sem argumentos);
- o registro de navegador padrão (`default_browser.rs`: `"perseus.exe" "%1"`);
- o reinício depois de atualizar (`updates.rs`: `Start-Process perseus.exe`);
- o reinício do egui (`--wait-pid`) e a janela privada do egui.

**Correção:** inverter em `main.rs`, para que o zgx seja o padrão e o egui só rode com `--egui` durante a transição.
Uma mudança só resolve os quatro casos.

### 2. O build de release não leva a pasta `ui/`
`zgx_host.rs::ui_dir()` procura `ui/` ao lado do exe e, se não achar, usa `CARGO_MANIFEST_DIR`, que é o caminho da
máquina que compilou. O `release.yml` copia só `perseus-shell.exe` → `perseus.exe` e o `justfile` também não copia
a `ui/`. Numa máquina de usuário, o zgx abriria sem interface.

**Correção:** copiar `shell/ui/` para `target/release-bundle/Perseus/ui/` no `release.yml` e no `justfile`. A
alternativa é embutir os scripts no exe (`include_dir!`), o que também protege contra alguém editar os arquivos
instalados.

### 3. Vídeo em tela cheia não funciona
O CEF avisa (`web.rs` `on_fullscreen_mode_change` → `state.fullscreen`), e o egui dá a tela à página
(`main.rs` ~2127). O zgx não lê `fullscreen` em lugar nenhum: o botão de tela cheia do YouTube não faz o que se
espera.

**Correção:** no laço do host, quando `fullscreen` da aba ativa mudar, pôr a janela em tela cheia, a página ocupando
a janela toda (sem cartão, sem sidebar), e voltar ao estado anterior no Esc ou no botão do vídeo.

### 4. A janela não lembra tamanho, posição nem maximizado
O egui grava `store::save_window` ao sair e reabre igual. O zgx abre sempre em 1440×900, na posição padrão.

**Correção:** ler `store::load_window()` nas `WindowOptions` (tamanho, posição, maximizado) e gravar
`store::save_window` ao fechar. O formato do arquivo já existe e é o mesmo dos dois shells.

## Importantes (podem vir logo depois da troca)

5. **"Remover do Chrome" na Chrome Web Store** (`Event::StoreUninstall`) é ignorado no zgx. No egui, vira
   `ExtRemove`. Instalar pela loja funciona.
6. **Ctrl+H** abria o Histórico no egui (junto com Ctrl+Y). No zgx só existe Ctrl+Y. Basta somar `"ctrl+h"` aos
   padrões de `history` em `M.SHORTCUTS`.
7. **"Reiniciar para aplicar"**: o egui oferecia reiniciar depois de mudanças em extensões (`Act::Restart`). No zgx
   as extensões entram sem reiniciar (`pipe.rs`). Falta confirmar se algum caso ainda precisa reiniciar. "Instant back
   and forward" avisa "From the next start", mas não tem botão para reiniciar.
8. **Testes de UI**: só 2 testes Luau (menus e nova aba). O resto foi conferido à mão, com capturas. Antes de trocar,
   valeria ter testes de: abrir/fechar/reordenar abas, omnibox, configurações (uma por página), diálogo, editor de
   space.

## Verificações manuais pendentes
Partes feitas nesta etapa que só o mouse real confirma. Eu não controlo o mouse do usuário, então ficaram sem teste:
- arrastar a janela pela barra de endereço;
- passar o mouse na borda para a sidebar escondida aparecer numa janela que não está em tela cheia;
- busca de ícones no editor de space (digitação dentro do popup);
- Ctrl+Shift+C copiando o link (não testei para não escrever na área de transferência real);
- abrir uma aba dormindo (o fade de pontos só foi testado no início do app);
- DPI 125%/150% e dois monitores (o plano pede; não foi feito nesta rodada).

## Diferenças intencionais (não são falhas)
- Assistente removida (pedido do usuário); `assistant_button` fica sem tela.
- Pastas de abas (grupos) não são salvas, igual ao egui (`groups: vec![]` lá também).
- Ficaram de fora: "abas em pastas" e "importar para um novo space".
- Ao virar o navegador padrão, o Windows chama `perseus.exe` e, até a troca, isso abre o egui (ver bloqueio 1).

## Revisão de design pendente
Pelo `CLAUDE.md`, a revisão do Better Design (`get-review-rules`, `check-comprehension`, `inspect-spacing`) foi
feita só no editor de space e em About. As outras páginas de Configurações e as telas novas ainda precisam do
`inspect-spacing`.

## Depois da troca: limpeza (fase 6 do plano)
Com o zgx como padrão e uma versão estável publicada:
- apagar o código só do egui: `main.rs` (parte do `App`), `shell.rs`, `overlay.rs`, `settings.rs` (parte visual),
  `downloads.rs`, `site.rs`, `switcher.rs`, `swipe.rs`, `tray.rs`, `relayout.rs`, `extwin.rs`, `onboarding.rs`,
  `draw.rs`, `anim.rs`, `pages.rs`. Antes, conferir o que `zgx_onboarding.rs` ainda usa de `sky.rs`/`swoop.rs`
  (`page.rs` é usado pelo zgx);
- tirar `eframe` e `egui_extras` do `Cargo.toml`, o que deve reduzir bastante o exe e o tempo de build;
- atualizar `docs/zgx-migration-plan.md` (o "Andamento" parou na fase 4).

## Ordem sugerida
1. Bloqueio 2 (empacotar `ui/`) e bloqueio 1 (zgx padrão, `--egui` para voltar), num commit só, porque um sem o
   outro quebra.
2. Bloqueio 4 (janela lembra estado) e bloqueio 3 (tela cheia de vídeo).
3. Itens 5–7, os testes de UI do item 8 e as verificações manuais.
4. Publicar uma versão com o zgx padrão e o egui ainda dentro; depois de uma versão sem problemas, a limpeza.
