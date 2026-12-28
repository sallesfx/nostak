/**
 * Módulo central de comunicação IPC com o backend Rust (Tauri v2).
 * Inclui fallback seguro para visualização em navegador comum e utilitário de áudio náutico.
 */

let sharedAudioCtx = null;

export function isTauriRuntime() {
    if (typeof window === 'undefined') return false;
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {
        return true;
    }
    return typeof (window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke) === 'function';
}

export async function invokeTauri(cmd, args = {}) {
    // 1. Suporte padrão com withGlobalTauri: false (Tauri v2 internals)
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {
        return await window.__TAURI_INTERNALS__.invoke(cmd, args);
    }
    // 2. Fallback caso withGlobalTauri esteja habilitado
    if (window.__TAURI__) {
        const invokeFn = window.__TAURI__.core?.invoke || window.__TAURI__.invoke;
        if (typeof invokeFn === 'function') {
            return await invokeFn(cmd, args);
        }
    }
    console.warn(`[Nostak Simulation] Tauri IPC não detectado. Executando ${cmd}`, args);
    return simulateTauriCommand(cmd, args);
}

/**
 * Toca um sino náutico suave sintetizado via Web Audio API (sem arquivos externos),
 * reutilizando um único AudioContext para evitar vazamento de recursos.
 */
export function playNauticalBell(type = 'focus-end') {
    try {
        const AudioCtx = window.AudioContext || window.webkitAudioContext;
        if (!AudioCtx) return;

        if (!sharedAudioCtx || sharedAudioCtx.state === 'closed') {
            sharedAudioCtx = new AudioCtx();
        }
        const ctx = sharedAudioCtx;
        if (ctx.state === 'suspended') {
            ctx.resume().catch(() => {});
        }

        let notes;
        let waveType = 'sine';
        let stepDelay = 0.35;
        let decayTime = 1.4;
        let gainPeak = 0.22;

        if (type === 'focus-end') {
            notes = [528, 792]; // Acorde ascendente suave (Dó5 -> Sol5)
        } else if (type === 'voyage-failed') {
            notes = [440, 349, 261]; // Tríade menor descendente (Lá4 -> Fá4 -> Dó4 - aviso náutico)
            waveType = 'triangle';
            stepDelay = 0.22;
            decayTime = 0.9;
            gainPeak = 0.26;
        } else {
            notes = [660, 528]; // Pausa concluída / retorno ao foco (Mi5 -> Dó5)
        }

        notes.forEach((freq, idx) => {
            const startTime = ctx.currentTime + idx * stepDelay;
            const osc = ctx.createOscillator();
            const gain = ctx.createGain();

            osc.type = waveType;
            osc.frequency.setValueAtTime(freq, startTime);

            gain.gain.setValueAtTime(0.001, startTime);
            gain.gain.exponentialRampToValueAtTime(gainPeak, startTime + 0.03);
            gain.gain.exponentialRampToValueAtTime(0.0001, startTime + decayTime);

            osc.connect(gain);
            gain.connect(ctx.destination);

            osc.start(startTime);
            osc.stop(startTime + decayTime + 0.05);
        });
    } catch (e) {
        console.warn('[Nostak] Áudio indisponível:', e);
    }
}

function getDefaultCategories() {
    return {
        redes_sociais: ['instagram.com', 'x.com', 'twitter.com', 'tiktok.com', 'facebook.com', 'reddit.com'],
        streaming_e_videos: ['youtube.com', 'netflix.com', 'twitch.tv', 'primevideo.com'],
        noticias_e_portais: ['g1.globo.com', 'uol.com.br', 'ge.globo.com', 'cnnbrasil.com.br'],
        jogos: ['steamcommunity.com', 'roblox.com', 'epicgames.com', 'discord.com']
    };
}

function getDefaultTemplates() {
    return [
        {
            nome: 'Alemão',
            itens: [
                { texto: 'Leitura e vocabulário em alemão', categoria: 'Foco', sessoes_estimadas: 1 },
                { texto: 'Gramática e exercícios práticos', categoria: 'Rotina', sessoes_estimadas: 2 }
            ]
        },
        {
            nome: 'Matemática',
            itens: [
                { texto: 'Estudo de teoria e conceitos', categoria: 'Foco', sessoes_estimadas: 2 },
                { texto: 'Prática e resolução de exercícios', categoria: 'Urgente', sessoes_estimadas: 3 }
            ]
        }
    ];
}

function garantirTarefaAtivaMock(cfg) {
    const valida = cfg.tarefas.some(t => t.id === cfg.tarefa_ativa_id && !t.concluida);
    if (!valida) {
        const prox = cfg.tarefas.find(t => !t.concluida);
        cfg.tarefa_ativa_id = prox ? prox.id : null;
    }
}

function getMockConfig() {
    const raw = localStorage.getItem('nostak_mock_config');
    if (raw) {
        try {
            const parsed = JSON.parse(raw);
            if (typeof parsed.som_ativo !== 'boolean') parsed.som_ativo = true;
            if (typeof parsed.auto_iniciar_descanso !== 'boolean') parsed.auto_iniciar_descanso = true;
            if (typeof parsed.minimizar_para_bandeja !== 'boolean') parsed.minimizar_para_bandeja = true;
            if (!parsed.tempo_pausa_longa_minutos) parsed.tempo_pausa_longa_minutos = 15;
            if (!parsed.ciclos_para_pausa_longa) parsed.ciclos_para_pausa_longa = 4;
            if (!Array.isArray(parsed.dominios_desativados)) parsed.dominios_desativados = [];
            if (!parsed.categorias || typeof parsed.categorias !== 'object') parsed.categorias = getDefaultCategories();
            if (!Array.isArray(parsed.templates_tarefas) || parsed.templates_tarefas.length === 0) {
                parsed.templates_tarefas = getDefaultTemplates();
            }
            if (Array.isArray(parsed.tarefas)) {
                parsed.tarefas.forEach(t => {
                    if (!t.sessoes_estimadas) t.sessoes_estimadas = 1;
                    if (typeof t.sessoes_concluidas !== 'number') t.sessoes_concluidas = 0;
                });
            } else {
                parsed.tarefas = [];
            }
            garantirTarefaAtivaMock(parsed);
            if (!parsed.progresso) {
                parsed.progresso = {
                    total_minutos_foco: 0,
                    sessoes_concluidas: 0,
                    sessoes_interrompidas: 0,
                    maior_sessao_minutos: 0,
                    sereias_silenciadas: 0,
                    minutos_hoje: 0,
                    sessoes_hoje: 0,
                    ultima_data_foco: null,
                    sequencia_dias: 0,
                    maior_sequencia_dias: 0
                };
            }
            return parsed;
        } catch (_) {}
    }
    return {
        tempo_foco_minutos: 25,
        tempo_pausa_minutos: 5,
        tempo_pausa_longa_minutos: 15,
        ciclos_para_pausa_longa: 4,
        som_ativo: true,
        auto_iniciar_descanso: true,
        minimizar_para_bandeja: true,
        idioma: null,
        categorias_ativas: ['redes_sociais', 'streaming_e_videos'],
        sites_personalizados: [],
        dominios_desativados: [],
        categorias: getDefaultCategories(),
        tarefa_ativa_id: 2,
        tarefas: [
            { id: 1, texto: 'Mapear rota de águas profundas', categoria: 'Rotina', concluida: true, sessoes_estimadas: 1, sessoes_concluidas: 1 },
            { id: 2, texto: 'Limpar convés de distrações digitais', categoria: 'Urgente', concluida: false, sessoes_estimadas: 1, sessoes_concluidas: 0 },
            { id: 3, texto: 'Calibrar sextante de produtividade', categoria: 'Rotina', concluida: false, sessoes_estimadas: 2, sessoes_concluidas: 0 },
            { id: 4, texto: 'Navegar por 45 min sem interrupção', categoria: 'Foco', concluida: false, sessoes_estimadas: 2, sessoes_concluidas: 0 }
        ],
        templates_tarefas: getDefaultTemplates(),
        progresso: {
            total_minutos_foco: 0,
            sessoes_concluidas: 0,
            sessoes_interrompidas: 0,
            maior_sessao_minutos: 0,
            sereias_silenciadas: 0,
            minutos_hoje: 0,
            sessoes_hoje: 0,
            ultima_data_foco: null,
            sequencia_dias: 0,
            maior_sequencia_dias: 0
        }
    };
}

function saveMockConfig(cfg) {
    localStorage.setItem('nostak_mock_config', JSON.stringify(cfg));
    return cfg;
}

const MOCK_TIMER_KEY = 'nostak_mock_timer';

function getMockTimer(cfg) {
    const raw = sessionStorage.getItem(MOCK_TIMER_KEY);
    if (raw) {
        try {
            const st = JSON.parse(raw);
            if ((st.phase === 'focus' || st.phase === 'break' || st.phase === 'long_break') && st.targetEndTs) {
                const rem = Math.max(0, Math.round((st.targetEndTs - Date.now()) / 1000));
                st.seconds_remaining = rem;
                if (rem === 0) {
                    if (st.phase === 'focus') {
                        st.cycles_completed_in_round = (st.cycles_completed_in_round || 0) + 1;
                        const isLong = st.cycles_completed_in_round >= (cfg.ciclos_para_pausa_longa || 4);
                        st.event_seq = (st.event_seq || 0) + 1;
                        st.last_event = 'focus_completed';
                        if (cfg.auto_iniciar_descanso !== false) {
                            st.phase = isLong ? 'long_break' : 'break';
                            const dur = (isLong ? (cfg.tempo_pausa_longa_minutos || 15) : (cfg.tempo_pausa_minutos || 5)) * 60;
                            st.seconds_remaining = dur;
                            st.total_seconds = dur;
                            st.targetEndTs = Date.now() + dur * 1000;
                        } else {
                            if (isLong) st.cycles_completed_in_round = 0;
                            st.phase = 'idle';
                            st.seconds_remaining = (cfg.tempo_foco_minutos || 25) * 60;
                            st.total_seconds = st.seconds_remaining;
                            st.targetEndTs = null;
                        }
                    } else {
                        if (st.phase === 'long_break') st.cycles_completed_in_round = 0;
                        st.phase = 'idle';
                        st.seconds_remaining = (cfg.tempo_foco_minutos || 25) * 60;
                        st.total_seconds = st.seconds_remaining;
                        st.targetEndTs = null;
                        st.event_seq = (st.event_seq || 0) + 1;
                        st.last_event = 'break_completed';
                    }
                    sessionStorage.setItem(MOCK_TIMER_KEY, JSON.stringify(st));
                }
            }
            return st;
        } catch (_) {}
    }
    const focus = cfg.tempo_foco_minutos || 25;
    return {
        phase: 'idle',
        seconds_remaining: focus * 60,
        total_seconds: focus * 60,
        focus_minutes: focus,
        break_minutes: cfg.tempo_pausa_minutos || 5,
        long_break_minutes: cfg.tempo_pausa_longa_minutos || 15,
        cycles_completed_in_round: 0,
        cycles_for_long_break: cfg.ciclos_para_pausa_longa || 4,
        event_seq: 0,
        last_event: null,
        targetEndTs: null
    };
}

function saveMockTimer(st) {
    sessionStorage.setItem(MOCK_TIMER_KEY, JSON.stringify(st));
    return st;
}

function simulateTauriCommand(cmd, args) {
    const cfg = getMockConfig();
    switch (cmd) {
        case 'obter_configuracoes':
            return cfg;
        case 'obter_versao_app':
            return '0.2.0';
        case 'verificar_atualizacao':
            return null;
        case 'instalar_atualizacao':
            return null;
        case 'obter_estado_timer':
            return getMockTimer(cfg);
        case 'iniciar_timer':
        case 'pular_descanso': {
            const st = getMockTimer(cfg);
            if (st.phase === 'idle' || st.phase === 'break' || st.phase === 'long_break') {
                if (st.phase === 'long_break') st.cycles_completed_in_round = 0;
                st.focus_minutes = cfg.tempo_foco_minutos || 25;
                st.seconds_remaining = st.focus_minutes * 60;
                st.total_seconds = st.seconds_remaining;
            }
            st.phase = 'focus';
            st.targetEndTs = Date.now() + st.seconds_remaining * 1000;
            return saveMockTimer(st);
        }
        case 'pausar_timer': {
            const st = getMockTimer(cfg);
            if (st.phase === 'focus') {
                st.phase = 'paused';
                st.targetEndTs = null;
            }
            return saveMockTimer(st);
        }
        case 'interromper_timer': {
            const st = getMockTimer(cfg);
            cfg.progresso.sessoes_interrompidas += 1;
            saveMockConfig(cfg);
            st.phase = 'idle';
            st.seconds_remaining = (cfg.tempo_foco_minutos || 25) * 60;
            st.total_seconds = st.seconds_remaining;
            st.targetEndTs = null;
            st.event_seq = (st.event_seq || 0) + 1;
            st.last_event = 'voyage_failed';
            return saveMockTimer(st);
        }
        case 'resetar_timer': {
            const st = getMockTimer(cfg);
            if (st.phase === 'long_break') st.cycles_completed_in_round = 0;
            st.phase = 'idle';
            st.focus_minutes = cfg.tempo_foco_minutos || 25;
            st.seconds_remaining = st.focus_minutes * 60;
            st.total_seconds = st.seconds_remaining;
            st.targetEndTs = null;
            return saveMockTimer(st);
        }
        case 'atualizar_tempos': {
            cfg.tempo_foco_minutos = args.tempoFocoMinutos ?? cfg.tempo_foco_minutos;
            cfg.tempo_pausa_minutos = args.tempoPausaMinutos ?? cfg.tempo_pausa_minutos;
            if (typeof args.tempoPausaLongaMinutos === 'number') {
                cfg.tempo_pausa_longa_minutos = args.tempoPausaLongaMinutos;
            }
            const st = getMockTimer(cfg);
            if (st.phase === 'idle') {
                st.focus_minutes = cfg.tempo_foco_minutos;
                st.break_minutes = cfg.tempo_pausa_minutos;
                st.long_break_minutes = cfg.tempo_pausa_longa_minutos;
                st.seconds_remaining = cfg.tempo_foco_minutos * 60;
                st.total_seconds = st.seconds_remaining;
                saveMockTimer(st);
            }
            return saveMockConfig(cfg);
        }
        case 'atualizar_preferencias':
            if (typeof args.somAtivo === 'boolean') cfg.som_ativo = args.somAtivo;
            if (typeof args.autoIniciarDescanso === 'boolean') cfg.auto_iniciar_descanso = args.autoIniciarDescanso;
            if (typeof args.minimizarParaBandeja === 'boolean') cfg.minimizar_para_bandeja = args.minimizarParaBandeja;
            return saveMockConfig(cfg);
        case 'atualizar_idioma':
            if (args.idioma === 'pt' || args.idioma === 'en') cfg.idioma = args.idioma;
            return saveMockConfig(cfg);
        case 'resetar_progresso':
            cfg.progresso = {
                total_minutos_foco: 0,
                sessoes_concluidas: 0,
                sessoes_interrompidas: 0,
                maior_sessao_minutos: 0,
                sereias_silenciadas: 0,
                minutos_hoje: 0,
                sessoes_hoje: 0,
                ultima_data_foco: null,
                sequencia_dias: 0,
                maior_sequencia_dias: 0
            };
            return saveMockConfig(cfg);
        case 'alternar_categoria':
            if (args.ativa && !cfg.categorias_ativas.includes(args.categoria)) {
                cfg.categorias_ativas.push(args.categoria);
            } else if (!args.ativa) {
                cfg.categorias_ativas = cfg.categorias_ativas.filter(c => c !== args.categoria);
            }
            return saveMockConfig(cfg);
        case 'alternar_dominio_categoria': {
            const dom = String(args.dominio || '').trim().toLowerCase();
            if (dom) {
                if (args.ativo) {
                    cfg.dominios_desativados = cfg.dominios_desativados.filter(d => d !== dom);
                } else if (!cfg.dominios_desativados.includes(dom)) {
                    cfg.dominios_desativados.push(dom);
                }
            }
            return saveMockConfig(cfg);
        }
        case 'adicionar_sereia':
            if (args.site && !cfg.sites_personalizados.includes(args.site)) {
                cfg.sites_personalizados.push(args.site);
            }
            return saveMockConfig(cfg);
        case 'remover_sereia':
            cfg.sites_personalizados = cfg.sites_personalizados.filter(s => s !== args.site);
            return saveMockConfig(cfg);
        case 'adicionar_tarefa': {
            const nextId = cfg.tarefas.reduce((max, t) => Math.max(max, t.id), 0) + 1;
            const sessoesEstimadas = Math.max(1, args.sessoesEstimadas || 1);
            cfg.tarefas.push({
                id: nextId,
                texto: args.texto,
                categoria: args.categoria || 'Rotina',
                concluida: false,
                sessoes_estimadas: sessoesEstimadas,
                sessoes_concluidas: 0
            });
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        }
        case 'editar_tarefa': {
            const t = cfg.tarefas.find(item => item.id === args.id);
            if (t && String(args.texto || '').trim()) {
                t.texto = String(args.texto).trim();
                t.categoria = args.categoria || t.categoria;
                t.sessoes_estimadas = Math.max(1, args.sessoesEstimadas || 1);
                t.concluida = t.sessoes_concluidas >= t.sessoes_estimadas;
            }
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        }
        case 'alternar_tarefa': {
            const t = cfg.tarefas.find(item => item.id === args.id);
            if (t) {
                t.concluida = args.concluida;
                if (args.concluida && t.sessoes_concluidas < t.sessoes_estimadas) {
                    t.sessoes_concluidas = t.sessoes_estimadas;
                }
            }
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        }
        case 'remover_tarefa':
            cfg.tarefas = cfg.tarefas.filter(item => item.id !== args.id);
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        case 'limpar_tarefas_concluidas':
            cfg.tarefas = cfg.tarefas.filter(item => !item.concluida);
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        case 'limpar_tarefas':
            cfg.tarefas = [];
            cfg.tarefa_ativa_id = null;
            return saveMockConfig(cfg);
        case 'selecionar_tarefa_ativa':
            cfg.tarefa_ativa_id = args.id ?? null;
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        case 'aplicar_template': {
            const target = (args.nome || args.nomeTemplate || '').toLowerCase();
            const tpl = cfg.templates_tarefas.find(t => t.nome.toLowerCase() === target);
            if (tpl) {
                if (args.substituir !== false) {
                    cfg.tarefas = [];
                    cfg.tarefa_ativa_id = null;
                }
                let nextId = cfg.tarefas.reduce((max, t) => Math.max(max, t.id), 0) + 1;
                let firstNewId = null;
                tpl.itens.forEach(item => {
                    if (firstNewId === null) firstNewId = nextId;
                    cfg.tarefas.push({
                        id: nextId++,
                        texto: item.texto,
                        categoria: item.categoria || 'Rotina',
                        concluida: false,
                        sessoes_estimadas: Math.max(1, item.sessoes_estimadas || 1),
                        sessoes_concluidas: 0
                    });
                });
                if (cfg.tarefa_ativa_id === null && firstNewId !== null) {
                    cfg.tarefa_ativa_id = firstNewId;
                }
                garantirTarefaAtivaMock(cfg);
            }
            return saveMockConfig(cfg);
        }
        case 'salvar_template': {
            const nome = (args.nome || '').trim();
            if (!nome) throw new Error('Informe um nome para o template.');
            if (cfg.tarefas.length === 0) throw new Error('Adicione ao menos uma tarefa antes de salvar um template.');
            const itens = cfg.tarefas.map(t => ({
                texto: t.texto,
                categoria: t.categoria,
                sessoes_estimadas: Math.max(1, t.sessoes_estimadas || 1)
            }));
            cfg.templates_tarefas = cfg.templates_tarefas.filter(t => t.nome.toLowerCase() !== nome.toLowerCase());
            cfg.templates_tarefas.push({ nome, itens });
            return saveMockConfig(cfg);
        }
        case 'remover_template':
            cfg.templates_tarefas = cfg.templates_tarefas.filter(t => t.nome.toLowerCase() !== (args.nome || '').toLowerCase());
            return saveMockConfig(cfg);
        case 'registrar_sessao_concluida': {
            const mins = args.minutosFoco || cfg.tempo_foco_minutos || 25;
            cfg.progresso.total_minutos_foco += mins;
            cfg.progresso.sessoes_concluidas += 1;
            cfg.progresso.minutos_hoje = (cfg.progresso.minutos_hoje || 0) + mins;
            cfg.progresso.sessoes_hoje = (cfg.progresso.sessoes_hoje || 0) + 1;
            cfg.progresso.sequencia_dias = Math.max(1, cfg.progresso.sequencia_dias || 0);
            cfg.progresso.maior_sequencia_dias = Math.max(cfg.progresso.maior_sequencia_dias || 0, cfg.progresso.sequencia_dias);
            if (mins > cfg.progresso.maior_sessao_minutos) {
                cfg.progresso.maior_sessao_minutos = mins;
            }
            cfg.progresso.sereias_silenciadas += (cfg.categorias_ativas.length * 4) + cfg.sites_personalizados.length;

            garantirTarefaAtivaMock(cfg);
            if (cfg.tarefa_ativa_id !== null) {
                const t = cfg.tarefas.find(item => item.id === cfg.tarefa_ativa_id && !item.concluida);
                if (t) {
                    t.sessoes_concluidas = (t.sessoes_concluidas || 0) + 1;
                    if (t.sessoes_concluidas >= (t.sessoes_estimadas || 1)) {
                        t.concluida = true;
                    }
                }
            }
            garantirTarefaAtivaMock(cfg);
            return saveMockConfig(cfg);
        }
        case 'registrar_sessao_interrompida':
            cfg.progresso.sessoes_interrompidas += 1;
            return saveMockConfig(cfg);
        default:
            return `[Simulado] Comando ${cmd} executado.`;
    }
}

window.invokeTauri = invokeTauri;
window.playNauticalBell = playNauticalBell;
