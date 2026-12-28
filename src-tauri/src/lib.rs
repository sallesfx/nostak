mod config;
mod hosts_manager;
mod state;
mod timer;

use serde::Serialize;
use state::AppState;
use std::sync::Once;
use tauri::{
    command,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, Wry,
};
use tauri_plugin_updater::UpdaterExt;
use timer::{TimerSnapshot, TimerState};

static INIT_SIGNALS: Once = Once::new();

pub struct TrayMenuState {
    show_item: MenuItem<Wry>,
    quit_item: MenuItem<Wry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub body: Option<String>,
}

#[command]
fn zarpar_jornada(sites: Vec<String>, state: tauri::State<AppState>) -> Result<String, String> {
    let sites_para_bloquear = if sites.is_empty() {
        let config = state.get_config()?;
        config.get_all_blocked_sites()
    } else {
        sites
    };

    let sites_ref: Vec<&str> = sites_para_bloquear.iter().map(|s| s.as_str()).collect();

    // Executa apenas o bloqueador de hosts
    hosts_manager::block_domains(&sites_ref)
        .map_err(|e| format!("Falha ao erguer as velas: {}", e))?;

    Ok("Velas erguidas! Viagem iniciada com sucesso.".into())
}

#[command]
fn ancorar_porto_seguro() -> Result<String, String> {
    hosts_manager::unblock_domains().map_err(|e| format!("Falha ao baixar âncora: {}", e))?;

    Ok("Navio ancorado em Porto Seguro. Bloqueios removidos.".into())
}

#[command]
fn obter_configuracoes(state: tauri::State<AppState>) -> Result<config::Config, String> {
    let mut cfg = state.get_config()?;
    cfg.progresso
        .sincronizar_dia_atual(&config::today_date_str());
    Ok(cfg)
}

#[command]
fn obter_estado_timer(timer: tauri::State<TimerState>) -> Result<TimerSnapshot, String> {
    Ok(timer.snapshot())
}

#[command]
fn iniciar_timer(
    app: tauri::AppHandle,
    sites: Option<Vec<String>>,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<TimerSnapshot, String> {
    let cfg = state.get_config()?;
    let sites_para_bloquear = match sites {
        Some(list) if !list.is_empty() => list,
        _ => cfg.get_all_blocked_sites(),
    };
    let sites_ref: Vec<&str> = sites_para_bloquear.iter().map(|s| s.as_str()).collect();

    hosts_manager::block_domains(&sites_ref)
        .map_err(|e| format!("Falha ao erguer as velas: {}", e))?;

    let snapshot = timer.start_or_resume(&cfg);
    timer::update_tray_tooltip(&app, &snapshot, cfg.idioma.as_deref());
    Ok(snapshot)
}

#[command]
fn pausar_timer(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<TimerSnapshot, String> {
    hosts_manager::unblock_domains().map_err(|e| format!("Falha ao baixar âncora: {}", e))?;
    let snapshot = timer.pause();
    let lang = state.get_config().ok().and_then(|c| c.idioma);
    timer::update_tray_tooltip(&app, &snapshot, lang.as_deref());
    Ok(snapshot)
}

#[command]
fn interromper_timer(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<TimerSnapshot, String> {
    hosts_manager::unblock_domains().map_err(|e| format!("Falha ao baixar âncora: {}", e))?;
    let cfg = state.mutate(|c| {
        c.registrar_sessao_interrompida();
    })?;
    let snapshot = timer.interrupt(&cfg);
    timer::update_tray_tooltip(&app, &snapshot, cfg.idioma.as_deref());
    Ok(snapshot)
}

#[command]
fn resetar_timer(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<TimerSnapshot, String> {
    hosts_manager::unblock_domains().map_err(|e| format!("Falha ao baixar âncora: {}", e))?;
    let cfg = state.get_config()?;
    let snapshot = timer.reset(&cfg);
    timer::update_tray_tooltip(&app, &snapshot, cfg.idioma.as_deref());
    Ok(snapshot)
}

#[command]
fn pular_descanso(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<TimerSnapshot, String> {
    let cfg = state.get_config()?;
    let sites = cfg.get_all_blocked_sites();
    let sites_ref: Vec<&str> = sites.iter().map(|s| s.as_str()).collect();
    hosts_manager::block_domains(&sites_ref)
        .map_err(|e| format!("Falha ao erguer as velas: {}", e))?;

    let snapshot = timer.start_or_resume(&cfg);
    timer::update_tray_tooltip(&app, &snapshot, cfg.idioma.as_deref());
    Ok(snapshot)
}

#[command]
fn alternar_categoria(
    categoria: String,
    ativa: bool,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.alternar_categoria(&categoria, ativa);
    })
}

#[command]
fn alternar_dominio_categoria(
    dominio: String,
    ativo: bool,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.alternar_dominio_categoria(&dominio, ativo);
    })
}

#[command]
fn adicionar_sereia(site: String, state: tauri::State<AppState>) -> Result<config::Config, String> {
    let (root, _) = hosts_manager::validate_and_normalize_domain(&site)?;
    state.mutate(|cfg| {
        cfg.adicionar_site_personalizado(root);
    })
}

#[command]
fn remover_sereia(site: String, state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.remover_site_personalizado(&site);
    })
}

#[command]
fn atualizar_tempos(
    tempo_foco_minutos: u64,
    tempo_pausa_minutos: u64,
    tempo_pausa_longa_minutos: Option<u64>,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<config::Config, String> {
    let cfg = state.mutate(|c| {
        c.atualizar_tempos_completo(
            tempo_foco_minutos,
            tempo_pausa_minutos,
            tempo_pausa_longa_minutos,
        );
    })?;
    timer.sync_idle_times(&cfg);
    Ok(cfg)
}

#[command]
fn atualizar_preferencias(
    som_ativo: bool,
    auto_iniciar_descanso: bool,
    minimizar_para_bandeja: Option<bool>,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.atualizar_preferencias_completo(
            som_ativo,
            auto_iniciar_descanso,
            minimizar_para_bandeja,
        );
    })
}

#[command]
fn atualizar_idioma(
    app: tauri::AppHandle,
    idioma: String,
    state: tauri::State<AppState>,
    timer: tauri::State<TimerState>,
) -> Result<config::Config, String> {
    let cfg = state.mutate(|c| {
        c.atualizar_idioma(idioma);
    })?;

    let is_en = cfg.idioma.as_deref() == Some("en");
    if let Some(menu_state) = app.try_state::<TrayMenuState>() {
        let _ = menu_state
            .show_item
            .set_text(if is_en { "Open Nostak" } else { "Abrir Nostak" });
        let _ = menu_state
            .quit_item
            .set_text(if is_en { "Quit" } else { "Sair" });
    }
    let snapshot = timer.snapshot();
    timer::update_tray_tooltip(&app, &snapshot, cfg.idioma.as_deref());
    Ok(cfg)
}

#[command]
fn resetar_progresso(state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.resetar_progresso();
    })
}

#[command]
fn adicionar_tarefa(
    texto: String,
    categoria: String,
    sessoes_estimadas: Option<u64>,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    let (config, _) = state.mutate_result(|cfg| {
        cfg.adicionar_tarefa(texto, categoria, sessoes_estimadas.unwrap_or(1))
            .ok_or_else(|| "O texto da tarefa não pode estar vazio.".to_string())
    })?;
    Ok(config)
}

#[command]
fn editar_tarefa(
    id: u64,
    texto: String,
    categoria: String,
    sessoes_estimadas: Option<u64>,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    let (config, _) = state.mutate_result(|cfg| {
        if cfg.editar_tarefa(id, texto, categoria, sessoes_estimadas.unwrap_or(1)) {
            Ok(())
        } else {
            Err("Não foi possível editar a tarefa informada.".to_string())
        }
    })?;
    Ok(config)
}

#[command]
fn selecionar_tarefa_ativa(
    id: Option<u64>,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.selecionar_tarefa_ativa(id);
    })
}

#[command]
fn alternar_tarefa(
    id: u64,
    concluida: bool,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.alternar_tarefa(id, concluida);
    })
}

#[command]
fn remover_tarefa(id: u64, state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.remover_tarefa(id);
    })
}

#[command]
fn limpar_tarefas_concluidas(state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.limpar_tarefas_concluidas();
    })
}

#[command]
fn limpar_tarefas(state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.limpar_tarefas();
    })
}

#[command]
fn aplicar_template(
    nome_template: Option<String>,
    nome: Option<String>,
    substituir: Option<bool>,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    let target_name = nome_template.or(nome).unwrap_or_default();
    let replace = substituir.unwrap_or(true);
    let (config, _) = state.mutate_result(|cfg| {
        if cfg.aplicar_template(&target_name, replace) {
            Ok(())
        } else {
            Err(format!("Template '{}' não encontrado.", target_name))
        }
    })?;
    Ok(config)
}

#[command]
fn salvar_template(nome: String, state: tauri::State<AppState>) -> Result<config::Config, String> {
    let (config, _) = state.mutate_result(|cfg| {
        if cfg.salvar_template_de_tarefas_atuais(nome) {
            Ok(())
        } else {
            Err("Informe um nome válido e tenha ao menos uma tarefa na lista para salvar o template.".to_string())
        }
    })?;
    Ok(config)
}

#[command]
fn remover_template(nome: String, state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.remover_template(&nome);
    })
}

#[command]
fn registrar_sessao_concluida(
    minutos_foco: u64,
    state: tauri::State<AppState>,
) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.registrar_sessao_concluida(minutos_foco);
    })
}

#[command]
fn registrar_sessao_interrompida(state: tauri::State<AppState>) -> Result<config::Config, String> {
    state.mutate(|cfg| {
        cfg.registrar_sessao_interrompida();
    })
}

#[command]
fn obter_versao_app(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

#[command]
async fn verificar_atualizacao(app: tauri::AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await.map_err(|e| e.to_string())? {
        Some(update) => Ok(Some(UpdateInfo {
            version: update.version,
            body: update.body,
        })),
        None => Ok(None),
    }
}

#[command]
async fn instalar_atualizacao(app: tauri::AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Err("Nenhuma atualização disponível.".to_string());
    };

    if hosts_manager::has_active_blocks() {
        let _ = hosts_manager::unblock_domains();
    }

    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;

    app.restart();
}

/// Registra tratadores de sinais do SO (SIGINT/SIGTERM) e pânico para garantir
/// que bloqueios no arquivo hosts sejam sempre revertidos em caso de encerramento inesperado.
/// Utiliza `std::sync::Once` para garantir execução run-once estritamente única e thread-safe.
pub fn register_signal_handlers() {
    INIT_SIGNALS.call_once(|| {
        let _ = ctrlc::set_handler(move || {
            println!(
                "[Nostak SRE] Sinal de encerramento (SIGINT/SIGTERM) detectado. Baixando âncoras..."
            );
            if hosts_manager::has_active_blocks() {
                let _ = hosts_manager::unblock_domains();
            }
            std::process::exit(0);
        });

        let default_panic = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic_info| {
            eprintln!(
                "[Nostak Crash] Pânico inesperado interceptado: {:?}",
                panic_info
            );
            if hosts_manager::has_active_blocks() {
                let _ = hosts_manager::unblock_domains();
            }
            default_panic(panic_info);
        }));
    });
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("URL inválida: apenas http:// e https:// são permitidos.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Falha ao abrir URL no Linux: {}", e))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Falha ao abrir URL no macOS: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Falha ao abrir URL no Windows: {}", e))?;
    }

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }

    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            register_signal_handlers();

            // Resolve o caminho canônico do arquivo de configuração (respeitando XDG/AppData em produção)
            let config_path = config::resolve_config_path(app.handle())
                .expect("Falha ao resolver caminho de configuração canônico");

            // Carrega ou inicializa a configuração persistida
            let initial_config = config::Config::load_or_create_from_path(&config_path)
                .expect("Falha crítica ao carregar configuração inicial do Nostak");

            let is_en = initial_config.idioma.as_deref() == Some("en");
            let initial_timer = TimerState::new_from_config(&initial_config);

            // Registra o AppState thread-safe associado ao caminho de persistência canônico
            app.manage(state::AppState::new_with_path(initial_config, config_path));
            app.manage(initial_timer);

            // Auto-cura de consistência (SRE Crash Recovery)
            if hosts_manager::has_active_blocks() {
                println!(
                    "[Nostak SRE] Bloqueios residuais detectados na inicialização. Reconciliando hosts..."
                );
                let _ = hosts_manager::unblock_domains();
            }

            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            #[cfg(target_os = "macos")]
            {
                if let Ok(default_menu) = tauri::menu::Menu::default(app.handle()) {
                    let _ = app.set_menu(default_menu);
                }
            }

            let show_label = if is_en { "Open Nostak" } else { "Abrir Nostak" };
            let quit_label = if is_en { "Quit" } else { "Sair" };

            let show_item = MenuItem::with_id(app, "show", show_label, true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            app.manage(TrayMenuState {
                show_item: show_item.clone(),
                quit_item: quit_item.clone(),
            });

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .tooltip("Nostak")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => {
                        if hosts_manager::has_active_blocks() {
                            println!(
                                "[Nostak] Encerrando pela bandeja. Removendo bloqueios de segurança..."
                            );
                            let _ = hosts_manager::unblock_domains();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            tray_builder.build(app)?;

            // Inicia o loop de temporizador contínuo no backend (independente da aba HTML ativa)
            timer::start_ticker(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let minimize_to_tray = window
                    .app_handle()
                    .try_state::<AppState>()
                    .and_then(|s| s.get_config().ok())
                    .map(|c| c.minimizar_para_bandeja)
                    .unwrap_or(true);

                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else if hosts_manager::has_active_blocks() {
                    println!("[Nostak] Fechando aplicação. Removendo bloqueios de segurança...");
                    let _ = hosts_manager::unblock_domains();
                }
            }
            tauri::WindowEvent::Destroyed if hosts_manager::has_active_blocks() => {
                println!(
                    "[Nostak] Janela fechada durante sessão ativa. Removendo bloqueios de segurança..."
                );
                let _ = hosts_manager::unblock_domains();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            zarpar_jornada,
            ancorar_porto_seguro,
            obter_configuracoes,
            obter_estado_timer,
            iniciar_timer,
            pausar_timer,
            interromper_timer,
            resetar_timer,
            pular_descanso,
            alternar_categoria,
            alternar_dominio_categoria,
            adicionar_sereia,
            remover_sereia,
            atualizar_tempos,
            atualizar_preferencias,
            atualizar_idioma,
            resetar_progresso,
            adicionar_tarefa,
            editar_tarefa,
            selecionar_tarefa_ativa,
            alternar_tarefa,
            remover_tarefa,
            limpar_tarefas_concluidas,
            limpar_tarefas,
            aplicar_template,
            salvar_template,
            remover_template,
            registrar_sessao_concluida,
            registrar_sessao_interrompida,
            obter_versao_app,
            verificar_atualizacao,
            instalar_atualizacao,
            open_external_url
        ])
        .run(tauri::generate_context!())
        .expect("Erro ao executar a aplicação Tauri");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_register_signal_handlers_idempotent() {
        register_signal_handlers();
        register_signal_handlers();
    }
}
