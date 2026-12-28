# Changelog

Todas as mudanças notáveis do **Nostak** são documentadas neste arquivo.

## [v0.2.0] — 2026-12-28

### Correções Críticas
- **Auto-updater e links externos em produção:** corrigida a verificação de runtime IPC (`window.__TAURI_INTERNALS__.invoke`) em vez de `window.__TAURI__?.core?.invoke` (que é `undefined` com `withGlobalTauri: false`). O banner de atualização e os links da sidebar voltam a funcionar nos builds instalados.
- **Duplicação exponencial no Polkit helper (Linux):** `block_domains` agora envia apenas o bloco gerenciado do Nostak para `/usr/lib/nostak/nostak-helper apply`, impedindo que as linhas originais do `/etc/hosts` sejam duplicadas a cada sessão. O script também valida marcadores e remove linhas em branco redundantes.
- **Instância única (`tauri-plugin-single-instance`):** evita que uma segunda instância do app remova bloqueios ativos da sessão em execução na bandeja do sistema.
- **Formatação e CI:** corrigida a indentação em `src-tauri/src/lib.rs` que quebrava `cargo fmt --check`.
- **HTML de Jornada:** removida tag `</section>` e ícone decorativo duplicados em `src/jornada.html`.
- **Windows:** adicionada flag `CREATE_NO_WINDOW` em `ipconfig /flushdns` e abertura de URLs para evitar flash de terminal CMD.
- **Lista vazia:** iniciar sessão sem domínios ativos não escreve bloco vazio nem pede elevação desnecessária.
- **Áudio:** reutilização de um único `AudioContext` em `playNauticalBell`.

### Novidades e Melhorias
- **Logo V2 completa:** regenerados todos os ícones nativos (`src-tauri/icons/*`) e adicionada imagem Open Graph PNG (`landing/og-image.png`).
- **Fontes 100% offline:** `EB Garamond`, `Geist`, `Inter` e `Material Symbols Outlined` agora são servidas localmente em `src/fonts/`, com CSP endurecida (sem requisições externas).
- **Motor de Timer no backend Rust:** cronômetro contínuo mesmo ao navegar entre abas ou minimizar para a bandeja, com indicador ao vivo no cabeçalho das demais telas e **tooltip dinâmico na bandeja**.
- **Notificações nativas (`tauri-plugin-notification`):** alertas de conclusão de foco, pausa longa e retorno ao trabalho em PT/EN.
- **Ciclos Pomodoro e Pausa Longa:** pausa longa automática a cada 4 sessões (configurável em *Configurações*).
- **Progresso Diário e Sequência (Streak):** métricas de foco hoje, sequência de dias consecutivos e recorde no dashboard e na tela de Jornada.
- **Diário de Tarefas aprimorado:** edição inline, botão *Limpar Concluídas*, botão *Limpar Tudo* e confirmações em ações destrutivas (Limpar Tudo, Interromper Foco, aplicar e excluir templates).
- **Controle granular na Lista de Bloqueio:** ativar/desativar domínios individuais dentro de cada categoria e nota informativa sobre DNS Seguro (DoH) nos navegadores.
- **Configurações e Atualizador:** versão instalada visível, verificação manual de atualizações, preferência *Minimizar para a bandeja ao fechar* e tradução dinâmica do menu da bandeja.
- **Atalho de teclado:** tecla `Espaço` alterna Zarpar / Pausar / Retomar fora de inputs e modais.
- **Pipeline de release unificado:** `tagName: v__VERSION__` evita criação de tags duplicadas sem prefixo `v`.
- **Limpeza técnica:** removido CSS duplicado de `src/styles.css`, código morto `src/theme.js` e SVGs antigos `logo_nostak.svg`.

## [v0.1.8]

- Adicionado auto-updater oficial do Tauri e secrets de assinatura no workflow de release.
- Adicionado system tray com minimização para a bandeja ao fechar a janela.
- Correção para abrir links externos no navegador do sistema e ajuste de clippy.

## [v0.1.7]

- Suporte oficial ao macOS com elevação nativa (`osascript`), menu padrão e empacotamento `.dmg`.
- Suporte a internacionalização PT/EN com detecção do idioma do sistema.
- Landing page com detecção de SO e downloads diretos por plataforma.
