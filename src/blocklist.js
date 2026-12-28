import { invokeTauri } from './ipc.js';
import { nostakAlert } from './components.js';
import { t, getLanguage } from './i18n.js';

let currentSites = [];
let lastRenderedBlockConfig = null;
const expandedCategories = new Set();

function sanitizeDomain(raw) {
    if (!raw) return '';
    return raw
        .trim()
        .toLowerCase()
        .replace(/^https?:\/\//i, '')
        .split('/')[0]
        .split('?')[0]
        .split('#')[0]
        .replace(/\.+$/, '')
        .trim();
}

function validateDomain(raw) {
    const trimmed = (raw || '').trim();
    if (!trimmed) {
        return t('blocklist.val_empty');
    }
    const clean = sanitizeDomain(trimmed);
    if (!clean) {
        return t('blocklist.val_invalid');
    }
    if (clean.includes(' ')) {
        return t('blocklist.val_spaces');
    }
    const domainRegex = /^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,}$/i;
    if (!domainRegex.test(clean)) {
        return t('blocklist.val_format');
    }
    if (currentSites.includes(clean)) {
        return t('blocklist.val_exists', { domain: clean });
    }
    return null;
}

export function renderConfiguracoes(config) {
    if (!config) return;
    lastRenderedBlockConfig = config;

    const ativas = config.categorias_ativas || [];
    const desativados = new Set((config.dominios_desativados || []).map(d => d.toLowerCase()));
    const categoriasMap = config.categorias || {};

    document.querySelectorAll('[data-category]').forEach(card => {
        const catId = card.getAttribute('data-category');
        const input = card.querySelector('.toggle-input');
        const statusLabel = card.querySelector('.category-status');
        const isAtiva = ativas.includes(catId);

        if (input) {
            input.checked = isAtiva;
            input.setAttribute('aria-checked', String(isAtiva));
        }
        if (statusLabel) {
            statusLabel.textContent = isAtiva ? t('blocklist.status_enabled') : t('blocklist.status_disabled');
            statusLabel.classList.toggle('text-on-surface-variant', !isAtiva);
            statusLabel.classList.toggle('text-primary', isAtiva);
        }

        // Controle granular de domínios dentro da categoria
        const domains = Array.isArray(categoriasMap[catId]) ? categoriasMap[catId] : [];
        const activeCount = domains.filter(d => !desativados.has(d.toLowerCase())).length;
        const expandBtn = card.querySelector('.btn-toggle-domains');
        const expandLabel = card.querySelector('.domains-btn-label');
        const expandIcon = card.querySelector('.domains-expand-icon');
        const panel = card.querySelector('.category-domains');

        if (expandLabel) {
            expandLabel.textContent = t('blocklist.btn_expand_domains', { active: activeCount, total: domains.length });
        }

        const isExpanded = expandedCategories.has(catId);
        if (expandBtn) expandBtn.setAttribute('aria-expanded', String(isExpanded));
        if (expandIcon) expandIcon.textContent = isExpanded ? 'expand_less' : 'expand_more';

        if (panel) {
            panel.classList.toggle('hidden', !isExpanded);
            panel.innerHTML = '';
            domains.forEach(dom => {
                const enabled = !desativados.has(dom.toLowerCase());
                const row = document.createElement('label');
                row.className = 'flex items-center gap-2 text-xs text-on-surface-variant hover:text-on-surface cursor-pointer select-none py-0.5';

                const cb = document.createElement('input');
                cb.type = 'checkbox';
                cb.className = 'domain-toggle-checkbox w-3.5 h-3.5 shrink-0';
                cb.checked = enabled;
                cb.setAttribute('data-domain', dom);

                const txt = document.createElement('span');
                txt.className = 'truncate font-mono text-[11px]';
                txt.textContent = dom;

                row.append(cb, txt);
                panel.appendChild(row);
            });
        }
    });

    // Atualiza as sereias personalizadas
    const sites = config.sites_personalizados || [];
    currentSites = sites.map(s => s.toLowerCase());
    const countBadge = document.getElementById('custom-sites-count');
    const listContainer = document.getElementById('custom-sites-list');
    const emptyState = document.getElementById('custom-sites-empty');

    if (countBadge) {
        countBadge.textContent = t('blocklist.custom_count', { count: sites.length });
    }

    if (listContainer) {
        listContainer.innerHTML = '';
        if (sites.length === 0) {
            if (emptyState) emptyState.classList.remove('hidden');
        } else {
            if (emptyState) emptyState.classList.add('hidden');
            sites.forEach(site => {
                const item = document.createElement('div');
                item.className = 'flex items-center justify-between bg-surface-container-low border border-outline-variant rounded-sm px-4 py-3 group hover:border-outline transition-colors';
                const removeTitle = getLanguage() === 'en' ? 'Remove Siren' : 'Remover Sereia';
                const removeAria = t('blocklist.btn_remove_aria', { domain: site });

                const left = document.createElement('div');
                left.className = 'flex items-center gap-3 overflow-hidden';
                const icon = document.createElement('span');
                icon.className = 'material-symbols-outlined text-secondary text-xl';
                icon.textContent = 'block';
                const nameEl = document.createElement('span');
                nameEl.className = 'font-body-md text-sm text-on-surface truncate';
                nameEl.textContent = site;
                left.append(icon, nameEl);

                const btn = document.createElement('button');
                btn.type = 'button';
                btn.className = 'btn-remove-site text-on-surface-variant hover:text-error hover:bg-error/10 w-7 h-7 flex items-center justify-center transition-colors rounded-sm shrink-0';
                btn.setAttribute('data-site', site);
                btn.title = removeTitle;
                btn.setAttribute('aria-label', removeAria);
                const closeIcon = document.createElement('span');
                closeIcon.className = 'material-symbols-outlined text-lg';
                closeIcon.setAttribute('aria-hidden', 'true');
                closeIcon.textContent = 'close';
                btn.appendChild(closeIcon);

                item.append(left, btn);
                listContainer.appendChild(item);
            });
        }
    }
}

async function carregarConfiguracoes() {
    try {
        const config = await invokeTauri('obter_configuracoes');
        if (config) {
            renderConfiguracoes(config);
        }
    } catch (e) {
        console.error('[Nostak] Erro ao obter configurações:', e);
    }
}

document.addEventListener('DOMContentLoaded', () => {
    carregarConfiguracoes();

    // Alternância de categorias
    document.querySelectorAll('[data-category] .toggle-input').forEach(input => {
        input.addEventListener('change', async (e) => {
            const card = e.target.closest('[data-category]');
            const catId = card.getAttribute('data-category');
            const ativa = e.target.checked;
            e.target.setAttribute('aria-checked', String(ativa));
            const statusLabel = card.querySelector('.category-status');

            if (statusLabel) {
                statusLabel.textContent = ativa ? t('blocklist.status_enabled') : t('blocklist.status_disabled');
                statusLabel.classList.toggle('text-on-surface-variant', !ativa);
                statusLabel.classList.toggle('text-primary', ativa);
            }

            try {
                const configAtualizada = await invokeTauri('alternar_categoria', { categoria: catId, ativa });
                if (configAtualizada) {
                    renderConfiguracoes(configAtualizada);
                }
            } catch (err) {
                console.error(`[Nostak] Erro ao alternar categoria ${catId}:`, err);
                e.target.checked = !ativa;
                e.target.setAttribute('aria-checked', String(!ativa));
                await nostakAlert({
                    title: t('blocklist.alert_toggle_error_title'),
                    message: t('blocklist.alert_toggle_error_msg') + err,
                    type: 'error'
                });
            }
        });
    });

    // Expandir/recolher e alternar domínios individuais dentro de cada categoria
    document.querySelectorAll('[data-category]').forEach(card => {
        const catId = card.getAttribute('data-category');
        card.querySelector('.btn-toggle-domains')?.addEventListener('click', () => {
            if (expandedCategories.has(catId)) {
                expandedCategories.delete(catId);
            } else {
                expandedCategories.add(catId);
            }
            if (lastRenderedBlockConfig) renderConfiguracoes(lastRenderedBlockConfig);
        });

        card.querySelector('.category-domains')?.addEventListener('change', async (e) => {
            const cb = e.target.closest('.domain-toggle-checkbox');
            if (!cb) return;
            const dominio = cb.getAttribute('data-domain');
            const ativo = cb.checked;
            try {
                const configAtualizada = await invokeTauri('alternar_dominio_categoria', { dominio, ativo });
                if (configAtualizada) {
                    renderConfiguracoes(configAtualizada);
                }
            } catch (err) {
                console.error(`[Nostak] Erro ao alternar domínio ${dominio}:`, err);
                cb.checked = !ativo;
            }
        });
    });

    // Adicionar novo site com validação inline silenciosa
    const formAdd = document.getElementById('form-add-sereia');
    const inputSite = document.getElementById('input-new-sereia');
    const errorMsg = document.getElementById('sereia-error-msg');

    const showError = (msg) => {
        if (!errorMsg || !inputSite) return;
        errorMsg.textContent = msg;
        errorMsg.classList.remove('hidden');
        inputSite.setAttribute('aria-invalid', 'true');
        inputSite.classList.add('border-error');
        inputSite.classList.remove('border-outline-variant');
    };

    const clearError = () => {
        if (!errorMsg || !inputSite) return;
        errorMsg.textContent = '';
        errorMsg.classList.add('hidden');
        inputSite.setAttribute('aria-invalid', 'false');
        inputSite.classList.remove('border-error');
        inputSite.classList.add('border-outline-variant');
    };

    if (inputSite) {
        inputSite.addEventListener('input', () => {
            if (inputSite.getAttribute('aria-invalid') === 'true') {
                clearError();
            }
        });

        inputSite.addEventListener('blur', () => {
            const val = inputSite.value.trim();
            if (val) {
                const erro = validateDomain(val);
                if (erro) {
                    showError(erro);
                } else {
                    clearError();
                }
            } else {
                clearError();
            }
        });
    }

    if (formAdd && inputSite) {
        formAdd.addEventListener('submit', async (e) => {
            e.preventDefault();
            const val = inputSite.value.trim();
            const erro = validateDomain(val);

            if (erro) {
                showError(erro);
                inputSite.focus();
                return;
            }

            const cleanSite = sanitizeDomain(val);
            try {
                const configAtualizada = await invokeTauri('adicionar_sereia', { site: cleanSite });
                inputSite.value = '';
                clearError();
                if (configAtualizada) {
                    renderConfiguracoes(configAtualizada);
                }
            } catch (err) {
                showError(t('blocklist.alert_add_error_msg') + err);
                inputSite.focus();
            }
        });
    }

    // Remover site
    const listContainer = document.getElementById('custom-sites-list');
    if (listContainer) {
        listContainer.addEventListener('click', async (e) => {
            const btn = e.target.closest('.btn-remove-site');
            if (!btn) return;

            const site = btn.getAttribute('data-site');
            if (!site) return;

            try {
                const configAtualizada = await invokeTauri('remover_sereia', { site });
                if (configAtualizada) {
                    renderConfiguracoes(configAtualizada);
                }
            } catch (err) {
                await nostakAlert({
                    title: t('blocklist.alert_remove_title'),
                    message: t('blocklist.alert_remove_msg') + err,
                    type: 'error'
                });
            }
        });
    }

    window.addEventListener('nostak:language-changed', () => {
        if (lastRenderedBlockConfig) {
            renderConfiguracoes(lastRenderedBlockConfig);
        }
    });
});
