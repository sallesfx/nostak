import { invokeTauri, playNauticalBell } from './ipc.js';
import { initTasks, renderTasksState } from './tasks.js';
import { renderDashboardProgress } from './progress.js';
import { openModalDialog, closeModalDialog, bindModalKeyboardTrap, nostakAlert, nostakConfirm } from './components.js';
import { t } from './i18n.js';

let pollInterval = null;
let focusMinutes = 25;
let breakMinutes = 5;
let longBreakMinutes = 15;
let somAtivo = true;
let currentPhase = 'idle'; // 'idle' | 'focus' | 'break' | 'long_break' | 'paused' | 'failed'
let secondsRemaining = focusMinutes * 60;
let cyclesCompletedInRound = 0;
let cyclesForLongBreak = 4;
let lastEventSeq = null;

function announceStatus(message, priority = 'polite') {
    const el = document.getElementById('a11y-announcer');
    if (el) {
        el.setAttribute('aria-live', priority);
        el.textContent = '';
        setTimeout(() => {
            el.textContent = message;
        }, 50);
    }
}

function focusElementSafe(elementId) {
    requestAnimationFrame(() => {
        const el = document.getElementById(elementId);
        if (el && typeof el.focus === 'function') {
            el.focus();
        }
    });
}

function formatTime(seconds) {
    const safe = Math.max(0, Math.floor(seconds || 0));
    const mins = Math.floor(safe / 60);
    const secs = safe % 60;
    return `${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}`;
}

function updateDocumentTitle() {
    const timeStr = formatTime(secondsRemaining);
    if (currentPhase === 'focus') {
        document.title = t('meta.title_focus', { time: timeStr });
    } else if (currentPhase === 'break' || currentPhase === 'long_break') {
        document.title = t('meta.title_break', { time: timeStr });
    } else if (currentPhase === 'paused') {
        document.title = t('meta.title_paused');
    } else {
        document.title = t('meta.title_default');
    }
}

function updateCycleBadgeUI() {
    const cycleBadge = document.getElementById('cycle-badge');
    if (!cycleBadge) return;
    const total = Math.max(1, cyclesForLongBreak || 4);
    const current = (currentPhase === 'focus' || currentPhase === 'paused' || currentPhase === 'idle')
        ? Math.min(total, (cyclesCompletedInRound || 0) + 1)
        : Math.min(total, Math.max(1, cyclesCompletedInRound || 1));
    cycleBadge.textContent = t('timer.cycle_badge', { current, total });
}

function updateTimerUI() {
    const timeStr = formatTime(secondsRemaining);
    const activeDisplay = document.getElementById('timer-display-active');
    const idleDisplay = document.getElementById('timer-display-idle');
    const pausedDisplay = document.getElementById('timer-display-paused');

    if (activeDisplay) activeDisplay.textContent = timeStr;
    if (idleDisplay && (currentPhase === 'idle' || currentPhase === 'failed')) {
        idleDisplay.textContent = formatTime(focusMinutes * 60);
    }
    if (pausedDisplay) {
        if (currentPhase === 'break' || currentPhase === 'long_break') {
            pausedDisplay.textContent = timeStr;
            pausedDisplay.classList.remove('opacity-60');
        } else {
            pausedDisplay.textContent = t('timer.status_paused');
            pausedDisplay.classList.add('opacity-60');
        }
    }
    updateCycleBadgeUI();
    updateDocumentTitle();
}

function updatePresetButtonsUI() {
    document.querySelectorAll('.btn-preset').forEach(btn => {
        const foco = parseInt(btn.getAttribute('data-foco'), 10);
        const isSelected = foco === focusMinutes;
        btn.classList.toggle('border-primary', isSelected);
        btn.classList.toggle('bg-primary/10', isSelected);
        btn.classList.toggle('text-primary', isSelected);
        btn.classList.toggle('font-bold', isSelected);

        btn.classList.toggle('border-outline-variant', !isSelected);
        btn.classList.toggle('text-on-surface-variant', !isSelected);
    });
}

function applyPhaseVisualState(phase) {
    const container = document.getElementById('timer-container');
    const badge = document.getElementById('status-badge');
    const title = document.getElementById('paused-phase-title');
    const resumeBtn = document.getElementById('btn-resume-voyage');

    if (phase === 'focus') {
        if (container) {
            container.className = 'state-active bg-surface-container-low border border-outline-variant rounded flex flex-col items-center justify-center text-center relative overflow-hidden min-h-[500px] transition-all duration-500';
        }
        if (badge) {
            badge.textContent = t('timer.status_focus');
            badge.className = 'font-label-md text-label-md text-primary uppercase tracking-widest px-2.5 py-1 border border-primary/50 bg-primary/10 rounded-sm';
        }
    } else if (phase === 'break') {
        if (container) {
            container.className = 'state-paused bg-surface-container-low border border-outline-variant rounded flex flex-col items-center justify-center text-center relative overflow-hidden min-h-[500px] transition-all duration-500';
        }
        if (badge) {
            badge.textContent = t('timer.status_break');
            badge.className = 'font-label-md text-label-md text-secondary uppercase tracking-widest px-2.5 py-1 border border-secondary/40 bg-secondary-container/20 rounded-sm';
        }
        if (title) title.textContent = t('timer.break_title');
        if (resumeBtn) resumeBtn.textContent = t('timer.btn_end_break');
    } else if (phase === 'long_break') {
        if (container) {
            container.className = 'state-paused bg-surface-container-low border border-outline-variant rounded flex flex-col items-center justify-center text-center relative overflow-hidden min-h-[500px] transition-all duration-500';
        }
        if (badge) {
            badge.textContent = t('timer.status_long_break');
            badge.className = 'font-label-md text-label-md text-tertiary uppercase tracking-widest px-2.5 py-1 border border-tertiary/40 bg-tertiary/10 rounded-sm';
        }
        if (title) title.textContent = t('timer.long_break_title');
        if (resumeBtn) resumeBtn.textContent = t('timer.btn_end_break');
    } else if (phase === 'paused') {
        if (container) {
            container.className = 'state-paused bg-surface-container-low border border-outline-variant rounded flex flex-col items-center justify-center text-center relative overflow-hidden min-h-[500px] transition-all duration-500';
        }
        if (badge) {
            badge.textContent = t('timer.status_paused');
            badge.className = 'font-label-md text-label-md text-secondary uppercase tracking-widest px-2.5 py-1 border border-secondary/40 bg-secondary-container/20 rounded-sm';
        }
        if (title) title.textContent = t('timer.paused_title');
        if (resumeBtn) resumeBtn.textContent = t('timer.btn_resume');
    } else if (phase === 'failed') {
        if (container) {
            container.className = 'state-failed bg-surface-container-low border border-outline-variant rounded flex flex-col items-center justify-center text-center relative overflow-hidden min-h-[500px] transition-all duration-500';
        }
        if (badge) {
            badge.textContent = t('timer.interrupted_title');
            badge.className = 'font-label-md text-label-md text-error uppercase tracking-widest px-2.5 py-1 border border-error/50 bg-error-container/20 rounded-sm';
        }
    } else {
        if (container) {
            container.className = 'state-idle bg-surface-container-low border border-outline-variant rounded flex flex-col items-center justify-center text-center relative overflow-hidden min-h-[500px] transition-all duration-500';
        }
        if (badge) {
            badge.textContent = t('timer.status_idle');
            badge.className = 'font-label-md text-label-md text-secondary uppercase tracking-widest px-2.5 py-1 border border-secondary/40 bg-secondary-container/20 rounded-sm';
        }
    }
}

async function refreshConfigState() {
    try {
        const config = await invokeTauri('obter_configuracoes');
        if (config) {
            applyConfigToTimer(config, true);
            renderTasksState(config);
        }
    } catch (e) {
        console.error('[Nostak] Erro ao recarregar configurações:', e);
    }
}

function handleTimerSnapshot(snapshot, isInitial = false) {
    if (!snapshot) return;

    const prevEventSeq = lastEventSeq;
    lastEventSeq = snapshot.event_seq ?? 0;

    focusMinutes = snapshot.focus_minutes || focusMinutes;
    breakMinutes = snapshot.break_minutes || breakMinutes;
    longBreakMinutes = snapshot.long_break_minutes || longBreakMinutes;
    cyclesCompletedInRound = snapshot.cycles_completed_in_round ?? 0;
    cyclesForLongBreak = snapshot.cycles_for_long_break || 4;
    secondsRemaining = snapshot.seconds_remaining ?? 0;

    // Preserva estado visual 'failed' até o usuário clicar em "Preparar Nova Rota"
    if (!(currentPhase === 'failed' && snapshot.phase === 'idle' && !isInitial)) {
        currentPhase = snapshot.phase || 'idle';
        applyPhaseVisualState(currentPhase);
    }

    updatePresetButtonsUI();
    updateTimerUI();

    if (!isInitial && prevEventSeq !== null && snapshot.event_seq > prevEventSeq) {
        if (snapshot.last_event === 'focus_completed') {
            if (somAtivo) playNauticalBell('focus-end');
            refreshConfigState();
            if (snapshot.phase === 'break') {
                announceStatus(t('timer.a11y_focus_end_break', { mins: breakMinutes }));
            } else if (snapshot.phase === 'long_break') {
                announceStatus(t('timer.a11y_focus_end_break', { mins: longBreakMinutes }));
            } else {
                announceStatus(t('timer.a11y_focus_end'));
                const badge = document.getElementById('status-badge');
                if (badge) badge.textContent = t('timer.status_completed');
            }
        } else if (snapshot.last_event === 'break_completed') {
            if (somAtivo) playNauticalBell('break-end');
            announceStatus(t('timer.a11y_break_end'));
            const badge = document.getElementById('status-badge');
            if (badge) badge.textContent = t('timer.status_completed');
        }
    }

    ensurePollingState();
}

function ensurePollingState() {
    const needsPoll = currentPhase === 'focus' || currentPhase === 'break' || currentPhase === 'long_break';
    if (needsPoll && !pollInterval) {
        pollInterval = setInterval(syncTimerFromBackend, 1000);
    } else if (!needsPoll && pollInterval) {
        clearInterval(pollInterval);
        pollInterval = null;
    }
}

async function syncTimerFromBackend() {
    try {
        const snap = await invokeTauri('obter_estado_timer');
        handleTimerSnapshot(snap, false);
    } catch (e) {
        console.debug('[Nostak] Falha ao sincronizar timer:', e);
    }
}

async function setTimerPreset(focoMin, pausaMin, pausaLongaMin = null) {
    if (currentPhase === 'focus') return;

    focusMinutes = focoMin;
    breakMinutes = pausaMin;
    if (pausaLongaMin !== null) longBreakMinutes = pausaLongaMin;
    secondsRemaining = focusMinutes * 60;
    updateTimerUI();
    updatePresetButtonsUI();

    try {
        const payload = {
            tempoFocoMinutos: focoMin,
            tempoPausaMinutos: pausaMin
        };
        if (pausaLongaMin !== null) {
            payload.tempoPausaLongaMinutos = pausaLongaMin;
        }
        await invokeTauri('atualizar_tempos', payload);
        await syncTimerFromBackend();
    } catch (e) {
        console.error('[Nostak] Erro ao salvar tempos:', e);
    }
}

async function startVoyage() {
    const badge = document.getElementById('status-badge');

    try {
        const cmd = (currentPhase === 'break' || currentPhase === 'long_break') ? 'pular_descanso' : 'iniciar_timer';
        const snap = await invokeTauri(cmd, cmd === 'iniciar_timer' ? { sites: [] } : {});
        currentPhase = 'focus';
        handleTimerSnapshot(snap, false);
        announceStatus(t('timer.a11y_start', { mins: focusMinutes }));
        focusElementSafe('btn-pause-voyage');
    } catch (erro) {
        console.error('[Nostak Error]', erro);
        await nostakAlert({
            title: t('timer.alert_start_error_title'),
            message: t('timer.alert_start_error_msg') + erro,
            type: 'error'
        });

        if (badge) {
            badge.textContent = t('timer.status_error');
            badge.className = 'font-label-md text-label-md text-error uppercase tracking-widest px-2.5 py-1 border border-error/50 bg-error-container/20 rounded-sm';
        }
    }
}

async function pauseVoyage() {
    try {
        const snap = await invokeTauri('pausar_timer');
        handleTimerSnapshot(snap, false);
        announceStatus(t('timer.a11y_pause'));
        focusElementSafe('btn-resume-voyage');
    } catch (erro) {
        console.error('[Nostak Error]', erro);
    }
}

async function failVoyage() {
    const confirmed = await nostakConfirm({
        title: t('timer.confirm_interrupt_title'),
        message: t('timer.confirm_interrupt_msg'),
        confirmText: t('timer.confirm_interrupt_btn'),
        cancelText: t('timer.confirm_interrupt_cancel'),
        isDestructive: true
    });
    if (!confirmed) return;

    try {
        const snap = await invokeTauri('interromper_timer');
        currentPhase = 'failed';
        applyPhaseVisualState('failed');
        handleTimerSnapshot(snap, false);
        await refreshConfigState();
        if (somAtivo) {
            playNauticalBell('voyage-failed');
        }
        announceStatus(t('timer.a11y_interrupted'), 'assertive');
        focusElementSafe('btn-restart-voyage');
    } catch (erro) {
        console.error('[Nostak Error]', erro);
    }
}

async function resetVoyage() {
    try {
        const snap = await invokeTauri('resetar_timer');
        currentPhase = 'idle';
        applyPhaseVisualState('idle');
        handleTimerSnapshot(snap, false);
        announceStatus(t('timer.a11y_ready'));
        focusElementSafe('btn-start-voyage');
    } catch (erro) {
        console.error('[Nostak Error]', erro);
    }
}

function applyConfigToTimer(config, preserveActiveTimer = true) {
    if (!config) return;
    somAtivo = config.som_ativo !== false;

    if ((!preserveActiveTimer || currentPhase === 'idle') && config.tempo_foco_minutos) {
        focusMinutes = config.tempo_foco_minutos;
        breakMinutes = config.tempo_pausa_minutos || 5;
        longBreakMinutes = config.tempo_pausa_longa_minutos || 15;
        cyclesForLongBreak = config.ciclos_para_pausa_longa || 4;
        secondsRemaining = focusMinutes * 60;
        updateTimerUI();
        updatePresetButtonsUI();
    }
    if (config.progresso) {
        renderDashboardProgress(config.progresso);
    }
}

async function initAppConfig() {
    try {
        const [config, snap] = await Promise.all([
            invokeTauri('obter_configuracoes'),
            invokeTauri('obter_estado_timer')
        ]);

        if (config) {
            applyConfigToTimer(config, true);
            initTasks(config);
        } else {
            initTasks({});
            renderDashboardProgress({});
        }
        if (snap) {
            handleTimerSnapshot(snap, true);
        }
    } catch (e) {
        console.error('[Nostak] Erro ao carregar configurações:', e);
        initTasks({});
        renderDashboardProgress({});
    }
}

function isModalOpen() {
    return Array.from(document.querySelectorAll('[role="dialog"]')).some(
        el => !el.classList.contains('hidden')
    );
}

window.addEventListener('nostak:config-updated', (e) => {
    if (e.detail) {
        applyConfigToTimer(e.detail, true);
        syncTimerFromBackend();
    }
});

document.addEventListener('DOMContentLoaded', () => {
    initAppConfig();

    document.getElementById('btn-start-voyage')?.addEventListener('click', startVoyage);
    document.getElementById('btn-pause-voyage')?.addEventListener('click', pauseVoyage);
    document.getElementById('btn-fail-voyage')?.addEventListener('click', failVoyage);
    document.getElementById('btn-resume-voyage')?.addEventListener('click', startVoyage);
    document.getElementById('btn-abort-paused-voyage')?.addEventListener('click', resetVoyage);
    document.getElementById('btn-restart-voyage')?.addEventListener('click', resetVoyage);

    document.querySelectorAll('.btn-preset').forEach(btn => {
        btn.addEventListener('click', (e) => {
            const foco = parseInt(e.currentTarget.getAttribute('data-foco'), 10);
            const pausa = parseInt(e.currentTarget.getAttribute('data-pausa'), 10);
            setTimerPreset(foco, pausa);
        });
    });

    // Atalho rápido Espaço para Zarpar / Pausar / Retomar
    document.addEventListener('keydown', (e) => {
        if (e.code !== 'Space' || e.repeat || e.metaKey || e.ctrlKey || e.altKey) return;
        if (isModalOpen()) return;
        const tag = (e.target?.tagName || '').toLowerCase();
        if (['input', 'textarea', 'select', 'button', 'a'].includes(tag) || e.target?.isContentEditable) return;

        e.preventDefault();
        if (currentPhase === 'focus') {
            pauseVoyage();
        } else if (currentPhase === 'idle' || currentPhase === 'paused' || currentPhase === 'break' || currentPhase === 'long_break') {
            startVoyage();
        } else if (currentPhase === 'failed') {
            resetVoyage();
        }
    });

    // Ao voltar para a aba/janela, sincroniza imediatamente com o backend
    window.addEventListener('focus', () => syncTimerFromBackend());

    const modal = document.getElementById('modal-custom-timer');
    const btnOpenModal = document.getElementById('btn-open-custom-timer');
    const btnCloseModal = document.getElementById('btn-close-custom-timer');
    const btnCancelModal = document.getElementById('btn-cancel-custom-timer');
    const formCustomTimer = document.getElementById('form-custom-timer');
    const inputFocus = document.getElementById('input-custom-focus');
    const inputBreak = document.getElementById('input-custom-break');
    const btnFocusMinus = document.getElementById('btn-focus-minus');
    const btnFocusPlus = document.getElementById('btn-focus-plus');
    const btnBreakMinus = document.getElementById('btn-break-minus');
    const btnBreakPlus = document.getElementById('btn-break-plus');

    const openCustomModal = () => {
        if (inputFocus) inputFocus.value = focusMinutes;
        if (inputBreak) inputBreak.value = breakMinutes;
        if (modal) openModalDialog(modal, '#input-custom-focus');
    };

    const closeCustomModal = () => {
        if (modal) closeModalDialog(modal);
    };

    if (modal) {
        bindModalKeyboardTrap(modal, closeCustomModal);
    }

    if (btnOpenModal) btnOpenModal.addEventListener('click', openCustomModal);
    if (btnCloseModal) btnCloseModal.addEventListener('click', closeCustomModal);
    if (btnCancelModal) btnCancelModal.addEventListener('click', closeCustomModal);

    if (modal) {
        modal.addEventListener('click', (e) => {
            if (e.target === modal) closeCustomModal();
        });
    }

    if (btnFocusMinus && inputFocus) {
        btnFocusMinus.addEventListener('click', () => {
            const cur = parseInt(inputFocus.value, 10) || 25;
            inputFocus.value = Math.max(1, cur - 5);
        });
    }
    if (btnFocusPlus && inputFocus) {
        btnFocusPlus.addEventListener('click', () => {
            const cur = parseInt(inputFocus.value, 10) || 25;
            inputFocus.value = Math.min(180, cur + 5);
        });
    }
    if (btnBreakMinus && inputBreak) {
        btnBreakMinus.addEventListener('click', () => {
            const cur = parseInt(inputBreak.value, 10) || 5;
            inputBreak.value = Math.max(1, cur - 1);
        });
    }
    if (btnBreakPlus && inputBreak) {
        btnBreakPlus.addEventListener('click', () => {
            const cur = parseInt(inputBreak.value, 10) || 5;
            inputBreak.value = Math.min(60, cur + 1);
        });
    }

    if (formCustomTimer) {
        formCustomTimer.addEventListener('submit', (e) => {
            e.preventDefault();
            const f = parseInt(inputFocus?.value, 10) || 25;
            const p = parseInt(inputBreak?.value, 10) || 5;
            setTimerPreset(Math.min(180, Math.max(1, f)), Math.min(60, Math.max(1, p)));
            closeCustomModal();
        });
    }

    window.addEventListener('nostak:language-changed', () => {
        applyPhaseVisualState(currentPhase);
        updateTimerUI();
        updateDocumentTitle();
    });
});

window.invokeTauri = invokeTauri;
window.startVoyage = startVoyage;
window.pauseVoyage = pauseVoyage;
window.failVoyage = failVoyage;
window.resetVoyage = resetVoyage;
window.setTimerPreset = setTimerPreset;
