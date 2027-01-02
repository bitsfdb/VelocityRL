/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */

const invoke = (...args) => window.__TAURI__?.core?.invoke(...args);
const openDialog = async (options) => {
    if (window.__TAURI__?.dialog?.open) {
        return await window.__TAURI__.dialog.open(options);
    }
    return await invoke('plugin:dialog|open', { options });
};

const API_BASE = 'https://api.velocityrl.tech';
const PRIVACY_POLICY_URL = 'https://velocityrl.tech/privacy.html';

function normItemSlot(slot) {
    if (!slot) return '';
    const s = slot.toLowerCase();
    if (s.includes('decal')) return 'Decal';
    return slot;
}

function getItemDecalBody(item) {
    if (!item) return '';
    const slot = normSlot(item.Slot || item.slot || '');
    if (!slot.includes('decal') && !normSlot(item.category || '').includes('decal')) return '';
    const name = item.Product || item.product || item.name || '';
    if (name.includes(':')) {
        return name.split(':')[0].trim();
    }
    const quality = (item.Quality || item.quality || '').toLowerCase();
    if (quality === 'black market' || quality === 'blackmarket') {
        return '';
    }
    const pkg = (item.AssetPackage || item.asset_package || item.internal_name || '').toLowerCase();
    const bodyMap = [
        ['octane', 'Octane'],
        ['fennec', 'Fennec'],
        ['musclecar', 'Dominus'],
        ['dominus', 'Dominus'],
        ['force', 'Breakout'],
        ['breakout', 'Breakout'],
        ['vanquish', 'Merc'],
        ['merc', 'Merc'],
        ['wheatbread', 'Samurai'],
        ['samurai', 'Samurai'],
        ['twinzer', 'Twinzer'],
        ['dingo', 'Dingo'],
        ['takumi', 'Takumi'],
        ['skyline', 'Nissan Skyline'],
        ['batman', 'Batmobile'],
        ['aftershock', 'Aftershock'],
        ['animagp', 'Animus GP'],
        ['backfire', 'Backfire'],
        ['centio', 'Centio'],
        ['cyclone', 'Cyclone'],
        ['diestro', 'Diestro'],
        ['esper', 'Esper'],
        ['gizmo', 'Gizmo'],
        ['grog', 'Grog'],
        ['hotshot', 'Hotshot'],
        ['imperator', 'Imperator DT5'],
        ['jager', 'Jäger 619'],
        ['mantis', 'Mantis'],
        ['masamune', 'Masamune'],
        ['maverick', 'Maverick'],
        ['nemesis', 'Nemesis'],
        ['paladin', 'Paladin'],
        ['peregrine', 'Peregrine TT'],
        ['ripper', 'Ripper'],
        ['roadhog', 'Road Hog'],
        ['scarab', 'Scarab'],
        ['sentinel', 'Sentinel'],
        ['tyrano', 'Tyranno'],
        ['venom', 'Venom'],
        ['werewolf', 'Werewolf'],
        ['xdevil', 'X-Devil'],
        ['zippy', 'Zippy'],
    ];
    for (const [key, label] of bodyMap) {
        if (pkg.includes(key)) return label;
    }
    return '';
}

function escHtml(str) {
    return String(str).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;');
}

let ownedItem = null;
let wantedItem = null;
let items = [];
function normalizeItems(rawList) {
    if (!Array.isArray(rawList)) return [];
    return rawList.filter(Boolean).map(it => {
        const id = it.ID !== undefined ? it.ID : it.id;
        const pkg = it.AssetPackage || it.asset_package || '';
        if (id === 12968 || pkg === 'boost_alphadevreward') {
            return {
                ...it,
                Product: 'Dev Boost',
                product: 'Dev Boost',
                LongLabel: 'Dev Boost (Alpha Dev Reward)',
                long_label: 'Dev Boost (Alpha Dev Reward)'
            };
        }
        return it;
    });
}
let currentCategory = 'All';

let ownedSearch, wantedSearch, ownedResults, wantedResults, applyBtn, statusText, progressBarContainer, progressFill, backupContainer;
let swapBusy = false;

let currentLanguage = 'en';
let localeData = {};

async function loadLocale(lang) {
    try {
        if (window.__TAURI__?.core?.invoke) {
            return await invoke('load_locale', { lang });
        }
    } catch (e) {
        console.warn('Locale command failed, trying fetch:', e);
    }
    try {
        const res = await fetch(`locales/locale_${lang}.json`);
        if (res.ok) return await res.json();
    } catch (e) {
        console.warn('Failed to load locale file:', e);
    }
    return null;
}

function getNestedTranslation(obj, path) {
    if (!obj || !path) return null;
    return path.split('.').reduce((prev, curr) => (prev && prev[curr] !== undefined) ? prev[curr] : null, obj);
}

function t(key, fallback = '') {
    const val = getNestedTranslation(localeData, key);
    return val !== null && val !== undefined ? val : fallback;
}

async function setAppLanguage(lang) {
    const supported = ['en', 'es', 'fr', 'de', 'pt', 'it', 'nl', 'tr', 'ru'];
    if (!lang || !supported.includes(lang)) {
        lang = 'en';
    }
    currentLanguage = lang;
    const loaded = await loadLocale(lang);
    if (loaded) {
        localeData = loaded;
        if (window.__TAURI__?.core?.invoke && loaded.logs && typeof loaded.logs === 'object') {
            invoke('set_app_locale_logs', { logs: loaded.logs }).catch(() => {});
        }
    }

    document.querySelectorAll('[data-i18n]').forEach(el => {
        const key = el.getAttribute('data-i18n');
        const translation = getNestedTranslation(localeData, key);
        if (translation) {
            const label = el.matches('.nav-item') ? el.querySelector('span') : null;
            (label || el).textContent = translation;
            if (el.matches('.nav-item')) el.setAttribute('aria-label', translation);
        }
    });

    document.querySelectorAll('[data-i18n-placeholder]').forEach(el => {
        const key = el.getAttribute('data-i18n-placeholder');
        const translation = getNestedTranslation(localeData, key);
        if (translation) {
            el.setAttribute('placeholder', translation);
        }
    });

    const langSelect = document.getElementById('app-language');
    // Rows already on screen were written in the old language.
    if (document.querySelector('.plugin-row')) renderInstalledPlugins();
    if (document.getElementById('compile-lock')?.open) lockWhileCompiling(true);
    if (langSelect && langSelect.value !== lang) {
        langSelect.value = lang;
    }

}

let appLoading = true;
let swallowUiUntil = 0;

function isAppLoading() {
    const boot = document.getElementById('velocity-boot');
    if (!boot || boot.classList.contains('is-leaving')) {
        return false;
    }
    return appLoading;
}

function setShellInert(_on) {
    document.querySelector('.sidebar')?.removeAttribute('inert');
    document.querySelector('main')?.removeAttribute('inert');
}

function releaseAppLoading() {
    appLoading = false;
    swallowUiUntil = 0;
    document.body.classList.remove('is-loading');
    setShellInert(false);
    const overlay = document.getElementById('app-loading-overlay');
    if (overlay) {
        overlay.hidden = true;
        overlay.style.display = 'none';
        overlay.setAttribute('aria-busy', 'false');
        overlay.setAttribute('aria-hidden', 'true');
    }
    validateSwapInputs();
    const restoreBtn = document.getElementById('restore-btn');
    if (restoreBtn && restoreBtn.dataset.busy !== '1') restoreBtn.disabled = false;
    invoke('app_window_focus').catch(() => {});
    try { window.focus(); } catch (_) {}
}
window.releaseAppLoading = releaseAppLoading;

function wireLoadingGate() {
    // Intentionally no capturing interception so clicks, focus, and drags are never blocked
}

async function fetchItemsFromAPI() {
    const allItems = [];
    const limit = 200;
    let offset = 0;

    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), 10000);

    try {
        while (true) {
            const res = await fetch(`${API_BASE}/v2/rl/products?limit=${limit}&offset=${offset}`, {
                signal: controller.signal
            });
            if (!res.ok) throw new Error(`API ${res.status}`);
        const data = await res.json();
        for (const p of data.products) {
            allItems.push({
                id: p.id,
                product: p.name,
                slot: p.category,
                quality: p.quality,
                asset_package: p.internal_name || p.asset_package,
                asset_path: p.asset_path || p.AssetPath || '',
                object_name: p.object_name || p.ObjectName || null,
                object_class: p.object_class || p.ObjectClass || null,
                is_multi_asset_package: p.is_multi_asset_package ?? p.IsMultiAssetPackage ?? null,
                package_item_count: p.package_item_count ?? p.PackageItemCount ?? null,
                compatible_body_id: p.compatible_body_id ?? p.CompatibleBodyId ?? null,
                compatible_body_name: p.compatible_body_name ?? p.CompatibleBodyName ?? null,
                image_url: p.thumbnail_url ? `${API_BASE}${p.thumbnail_url}` : '',
                paintable: p.paintable ?? p.Paintable,
                paints: p.paints ?? p.Paints,
                paint: p.paint ?? p.Paint,
                attributes: p.Attributes || p.attributes,
            });
        }
        if (allItems.length >= data.meta.total_filtered || data.products.length < limit) break;
        offset += limit;
    }
    } finally {
        clearTimeout(timeoutId);
    }

    return allItems;
}

function formatError(err) {
    if (err == null || err === '') return 'An unexpected issue occurred. Please retry.';
    let raw = '';
    if (typeof err === 'string') {
        raw = err;
    } else if (err instanceof Error) {
        raw = err.message || String(err);
    } else if (typeof err === 'object') {
        raw = err.message || err.error || JSON.stringify(err);
    } else {
        raw = String(err);
    }

    const lower = raw.toLowerCase();
    if (lower.includes('os error 32') || lower.includes('os error 33') || lower.includes('locked by another') || lower.includes('file is in use')) {
        return 'Game file is currently in use. Please close Rocket League and retry.';
    }
    if (lower.includes('os error 5') || lower.includes('access is denied') || lower.includes('permission denied')) {
        return 'Permission denied. Please run VelocityRL as Administrator.';
    }
    if (lower.includes('game directory not set') || lower.includes('cookedpcconsole') || lower.includes('could not find tagame')) {
        return 'Rocket League directory not found. Please verify your game path in Settings.';
    }
    if (lower.includes('base64') || lower.includes('decode error') || lower.includes('invalid image')) {
        return 'Could not read image file. Please use a standard PNG, JPG, or WebP image.';
    }

    let cleaned = raw
        .replace(/\(pid\s*:\s*\d+\)|\bpid\s*:\s*\d+|\(PID\s*\d+\)|\bPID\s*\d+/gi, '')
        .replace(/\(os error \d+\)/gi, '')
        .replace(/0x[0-9a-fA-F]{4,16}/g, '')
        .replace(/at\s+[\w\.\/\\:]+\.(rs|js):\d+(:\d+)?/gi, '')
        .replace(/\s+/g, ' ')
        .trim();

    return cleaned || 'An unexpected issue occurred. Please retry.';
}

function linkifyUrls(text) {
    if (!text) return '';
    const str = String(text);
    const urlRegex = /(https?:\/\/[^\s<"']+)/g;
    let lastIdx = 0;
    let match;
    let html = '';
    while ((match = urlRegex.exec(str)) !== null) {
        html += escHtml(str.substring(lastIdx, match.index));
        let url = match[0];
        let trailing = '';
        if (/[.,;)]$/.test(url) && !url.includes('(')) {
            trailing = url.slice(-1);
            url = url.slice(0, -1);
        }
        const safeUrl = escHtml(url);
        const jsUrl = url.replace(/\\/g, '\\\\').replace(/'/g, "\\'");
        html += `<a href="#" class="toast-external-link" style="text-decoration:underline;color:#60a5fa;font-weight:600;word-break:break-all;" onclick="event.preventDefault(); event.stopPropagation(); window.__TAURI__.core.invoke('plugin:shell|open', { path: '${jsUrl}' })">${safeUrl}</a>` + escHtml(trailing);
        lastIdx = match.index + match[0].length;
    }
    html += escHtml(str.substring(lastIdx));
    return html;
}

function showToast(message, type = 'success', duration) {
    if (type !== 'error') return;
    const container = document.getElementById('toast-container');
    if (!container) return;

    const raw = type === 'error' ? formatError(message) : String(message);
    // Every error goes into the app log, so it is in Export Diagnostics too.
    if (type === 'error') invoke('append_launch_log', { message: `ui error: ${raw}` }).catch(() => {});
    // The same error already on screen: don't stack another copy.
    if ([...container.querySelectorAll('.toast')].some(t => t.dataset.raw === raw)) return;
    const toast = document.createElement('div');
    toast.className = `toast ${type}`;
    toast.dataset.raw = raw;
    let closed = false;
    const close = () => {
        if (closed) return;
        closed = true;
        toast.style.animation = 'toastSlideOut 0.3s cubic-bezier(0.16, 1, 0.3, 1) forwards';
        setTimeout(() => toast.remove(), 300);
    };

    const contentEl = document.createElement('div');
    contentEl.className = 'toast-content';

    if (type === 'error') {
        const discordLink = 'https://discord.gg/2HhBNbrGMj';
        contentEl.innerHTML = `<div class="toast-error-body">${linkifyUrls(raw)}</div><a href="#" class="toast-link" onclick="event.preventDefault(); window.__TAURI__.core.invoke('plugin:shell|open', { path: '${discordLink}' })">Join Support Discord</a>`;
        const copyBtn = document.createElement('button');
        copyBtn.className = 'toast-copy-btn';
        copyBtn.type = 'button';
        copyBtn.textContent = 'Copy';
        copyBtn.title = 'Copy full error';
        copyBtn.addEventListener('click', async (e) => {
            e.preventDefault();
            e.stopPropagation();
            try {
                await navigator.clipboard.writeText(raw);
            } catch {

                const ta = document.createElement('textarea');
                ta.value = raw;
                document.body.appendChild(ta);
                ta.select();
                document.execCommand('copy');
                ta.remove();
            }
            copyBtn.textContent = 'Copied';
            setTimeout(() => { copyBtn.textContent = 'Copy'; }, 1500);
        });
        const closeBtn = document.createElement('button');
        closeBtn.className = 'toast-close-btn';
        closeBtn.type = 'button';
        closeBtn.textContent = '✕';
        closeBtn.title = 'Dismiss';
        closeBtn.setAttribute('aria-label', 'Dismiss');
        closeBtn.addEventListener('click', e => { e.preventDefault(); e.stopPropagation(); close(); });
        toast.appendChild(contentEl);
        toast.appendChild(copyBtn);
        toast.appendChild(closeBtn);
    } else {
        contentEl.innerHTML = raw;
        toast.appendChild(contentEl);
    }

    container.appendChild(toast);

    const ttl = Number(duration) > 0 ? Number(duration) : (type === 'error' ? 8000 : 6000);
    setTimeout(close, ttl);
}

const qColorMap = {
    'Common': 'q-common',
    'Uncommon': 'q-uncommon',
    'Rare': 'q-rare',
    'Very Rare': 'q-veryrare',
    'VeryRare': 'q-veryrare',
    'Import': 'q-import',
    'Exotic': 'q-exotic',
    'Black Market': 'q-blackmarket',
    'BlackMarket': 'q-blackmarket',
    'Limited': 'q-limited',
    'Premium': 'q-premium',
    'Legacy': 'q-legacy'
};

const qBgMap = {
    'Common': 'bg-common',
    'Uncommon': 'bg-uncommon',
    'Rare': 'bg-rare',
    'Very Rare': 'bg-veryrare',
    'VeryRare': 'bg-veryrare',
    'Import': 'bg-import',
    'Exotic': 'bg-exotic',
    'Black Market': 'bg-blackmarket',
    'BlackMarket': 'bg-blackmarket',
    'Limited': 'bg-limited',
    'Premium': 'bg-premium',
    'Legacy': 'bg-legacy'
};

function getQualityBgClass(q) {
    if (!q) return 'bg-common';
    if (qBgMap[q]) return qBgMap[q];
    const clean = String(q).trim().toLowerCase().replace(/[\s_-]+/g, '');
    const map = {
        'common': 'bg-common',
        'uncommon': 'bg-uncommon',
        'rare': 'bg-rare',
        'veryrare': 'bg-veryrare',
        'import': 'bg-import',
        'exotic': 'bg-exotic',
        'blackmarket': 'bg-blackmarket',
        'limited': 'bg-limited',
        'premium': 'bg-premium',
        'legacy': 'bg-legacy',
    };
    return map[clean] || 'bg-common';
}

const PAINT_NAMES = {
    0: 'None',
    1: 'Crimson', 2: 'Lime', 3: 'Black', 4: 'Sky Blue', 5: 'Cobalt',
    6: 'Burnt Sienna', 7: 'Forest Green', 8: 'Purple', 9: 'Pink', 10: 'Orange',
    11: 'Grey', 12: 'Titanium White', 13: 'Saffron', 14: 'Gold',
    15: 'Rose Gold', 16: 'White Gold', 17: 'Onyx', 18: 'Platinum',
    19: 'Sky Blue Glow', 20: 'Cobalt Glow', 21: 'Burnt Sienna Glow',
    22: 'Forest Green Glow', 23: 'Lime Glow', 24: 'Orange Glow',
    25: 'Pink Glow', 26: 'Purple Glow', 27: 'Crimson Glow',
    28: 'Titanium White Glow', 29: 'Saffron Glow',
};

const PAINT_SWATCH_COLORS = {
    0: 'linear-gradient(135deg, #333 45%, #777 45%, #777 55%, #333 55%)',
    1: '#DC143C', 2: '#32CD32', 3: '#0a0a0a', 4: '#00B4FF', 5: '#0047AB',
    6: '#8B4513', 7: '#228B22', 8: '#800080', 9: '#FF69B4', 10: '#FF8C00',
    11: '#808080', 12: '#F5F5F5', 13: '#F4C430', 14: '#FFD700',
    15: '#B76E79', 16: '#D4AF37', 17: '#353839', 18: '#E5E4E2',
    19: '#38BDF8', 20: '#3B82F6', 21: '#A26C45', 22: '#4ADE80',
    23: '#BEF264', 24: '#FB923C', 25: '#F472B6', 26: '#C084FC',
    27: '#F87171', 28: '#FFFFFF', 29: '#FDE047',
};

const PAINT_TEXT_COLORS = {
    0: '#09090b',
    1: '#DC143C',
    2: '#65a30d',
    3: '#09090b',
    4: '#0284c7',
    5: '#1d4ed8',
    6: '#854d0e',
    7: '#15803d',
    8: '#7e22ce',
    9: '#db2777',
    10: '#ea580c',
    11: '#4b5563',
    12: '#09090b',
    13: '#ca8a04',
    14: '#b45309',
    15: '#9f1239',
    16: '#a16207',
    17: '#09090b',
    18: '#334155',
    19: '#0284c7',
    20: '#2563eb',
    21: '#92400e',
    22: '#16a34a',
    23: '#65a30d',
    24: '#ea580c',
    25: '#db2777',
    26: '#9333ea',
    27: '#dc2626',
    28: '#09090b',
    29: '#ca8a04',
};

function getPaintBgColor(paint) {
    if (paint === null || paint === undefined) return '#3f3f46';
    if (typeof paint === 'number') {
        return PAINT_SWATCH_COLORS[paint] || '#3f3f46';
    }
    const str = String(paint).trim();
    if (str.startsWith('#') || str.startsWith('rgb') || str.startsWith('linear-gradient')) {
        return str;
    }
    if (!isNaN(Number(str))) {
        return PAINT_SWATCH_COLORS[Number(str)] || '#3f3f46';
    }
    for (const [id, name] of Object.entries(PAINT_NAMES)) {
        if (name.toLowerCase() === str.toLowerCase()) {
            return PAINT_SWATCH_COLORS[Number(id)] || '#3f3f46';
        }
    }
    return '#3f3f46';
}

function getPaintBadgeTextColor(bg) {
    if (!bg) return '#ffffff';
    if (bg.startsWith('linear-gradient')) return '#ffffff';
    let hex = bg.trim();
    if (hex.startsWith('#')) {
        hex = hex.slice(1);
        if (hex.length === 3) {
            hex = hex.split('').map(c => c + c).join('');
        }
        if (hex.length === 6) {
            const r = parseInt(hex.substring(0, 2), 16);
            const g = parseInt(hex.substring(2, 4), 16);
            const b = parseInt(hex.substring(4, 6), 16);
            const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
            return lum > 0.65 ? '#09090b' : '#ffffff';
        }
    }
    return '#ffffff';
}

function getPaintTextColor(paint) {
    const bg = getPaintBgColor(paint);
    return getPaintBadgeTextColor(bg);
}

function renderPaintBadgeHtml(paintIdOrName) {
    const raw = paintIdOrName;
    let label = 'None';
    let bg = '#3f3f46';
    if (typeof raw === 'number') {
        label = raw === 0 ? 'None' : paintLabel(raw);
        bg = getPaintBgColor(raw);
    } else if (raw) {
        const str = String(raw).trim();
        if (str.toLowerCase() === 'all variants' || str.toLowerCase() === 'all paints') {
            return `<span class="paint-badge-pill paint-white-pill" style="background:linear-gradient(135deg, #ec4899, #3b82f6); color:#ffffff; font-weight:800; border:none; box-shadow:0 1px 6px rgba(59, 130, 246, 0.4);">All Variants</span>`;
        }
        if (str.startsWith('#')) {
            label = str.toUpperCase();
            bg = str;
        } else if (!isNaN(Number(str))) {
            const num = Number(str);
            label = num === 0 ? 'None' : paintLabel(num);
            bg = getPaintBgColor(num);
        } else if (str.toLowerCase() === 'default' || str.toLowerCase() === 'none') {
            label = 'None';
            bg = getPaintBgColor(0);
        } else {
            label = str;
            bg = getPaintBgColor(str);
        }
    }
    const fg = getPaintBadgeTextColor(bg);
    return `<span class="paint-badge-pill paint-white-pill" style="background:${bg}; color:${fg}; font-weight:700;">${escHtml(label)}</span>`;
}

function paintLabel(id) {
    if (Number(id) === 0) return 'None';
    return PAINT_NAMES[id] || PAINT_NAMES[String(id)] || `Paint ${id}`;
}

let ownedPaintId = '0';
let wantedPaintId = '0';
let ownedCustomHex = null;
let wantedCustomHex = null;

function emptyStateHtml() {
    return '<div class="empty-state"><p>No item selected</p></div>';
}

function renderSelectedItem(container, item, onClear) {
    if (!container) return;
    if (!item) {
        container.innerHTML = emptyStateHtml();
        container.classList.remove('selected');
        return;
    }
    const isTarget = container.id === 'wanted-selected';
    const pName = item?.Product || item?.product || 'Unknown';
    const pQuality = item?.Quality || item?.quality || 'Common';
    const pSlot = item?.Slot || item?.slot || '';
    const pId = item?.ID ?? item?.id;
    const pImg = item?.image_url || item?.src || '';
    const bgClass = getQualityBgClass(pQuality);
    const decalBody = getItemDecalBody(item);
    const decalBadge = decalBody ? `<span class="quality-badge" style="background:rgba(91,140,255,0.18);color:#93c5fd;border:1px solid rgba(91,140,255,0.35);">${escHtml(decalBody)} Decal</span>` : '';

    const isPaintable = isTarget && itemIsPaintable(item);
    if (!isTarget) {
        ownedPaintId = '0';
        ownedCustomHex = null;
    } else if (!isPaintable) {
        wantedPaintId = '0';
        wantedCustomHex = null;
    }
    const currentPaintId = Number((isTarget ? wantedPaintId : '0') || 0);
    const currentCustomHex = isTarget ? wantedCustomHex : null;
    const isCustomActive = !!(currentCustomHex && !currentPaintId);

    const itemPaintsList = Array.isArray(item.Paints) && item.Paints.length > 0 
        ? item.Paints 
        : (Array.isArray(item.paints) && item.paints.length > 0 ? item.paints : null);

    let displayPaints = [{ id: 0, name: 'None' }];
    if (itemPaintsList) {
        for (const p of itemPaintsList) {
            const pid = Number(p.id ?? p.ID);
            const pname = p.label || p.Label || p.name || p.Name || paintLabel(pid);
            if (pid > 0 && !displayPaints.some(dp => dp.id === pid)) {
                displayPaints.push({ id: pid, name: pname });
            }
        }
    } else if (isPaintable) {
        for (const [pid, pname] of Object.entries(PAINT_NAMES)) {
            const numId = Number(pid);
            if (numId > 0) {
                displayPaints.push({ id: numId, name: pname });
            }
        }
    }

    const paintChipsHtml = isPaintable ? `
        <div class="card-paint-chips-wrap">
            <div class="card-paint-chips-scroll">
                ${displayPaints.map(p => {
                    const bg = getPaintBgColor(p.id);
                    const fg = getPaintBadgeTextColor(bg);
                    return `
                    <button type="button" 
                            class="paint-chip-pill ${p.id === currentPaintId && !isCustomActive ? 'is-active' : ''}" 
                            data-paint="${p.id}"
                            title="${escHtml(p.name)}"
                            style="background:${bg}; color:${fg};">
                        ${escHtml(p.name)}
                    </button>
                    `;
                }).join('')}
                <button type="button" 
                        class="paint-chip-pill paint-chip-custom ${isCustomActive ? 'is-active' : ''}" 
                        data-custom="true"
                        title="Custom Color Picker"
                        style="background:${currentCustomHex || 'rgba(139, 92, 246, 0.2)'}; color:${currentCustomHex ? getPaintBadgeTextColor(currentCustomHex) : '#c4b5fd'}; position:relative;">
                    <span class="custom-color-dot" style="display:inline-block; width:8px; height:8px; border-radius:50%; background:${currentCustomHex || '#8b5cf6'}; margin-right:4px;"></span>
                    ${currentCustomHex ? escHtml(currentCustomHex.toUpperCase()) : 'Custom'}
                    <input type="color" class="paint-color-picker-input" value="${currentCustomHex || '#ff007f'}" style="opacity:0; position:absolute; left:0; top:0; width:100%; height:100%; cursor:pointer;">
                </button>
            </div>
        </div>
    ` : '';

    const clearBtnHtml = `
        <button type="button" class="card-clear-btn" title="Clear selection" aria-label="Clear selection">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
                <line x1="18" y1="6" x2="6" y2="18"></line>
                <line x1="6" y1="6" x2="18" y2="18"></line>
            </svg>
        </button>
    `;

    const activeBadgeContent = isCustomActive ? renderPaintBadgeHtml(currentCustomHex) : renderPaintBadgeHtml(currentPaintId);

    container.innerHTML = `
        ${clearBtnHtml}
        ${pImg ? `<img src="${escHtml(pImg)}" class="selected-img" />` : ''}
        <h2>${escHtml(pName)}</h2>
        <div style="display:flex;align-items:center;justify-content:center;gap:6px;flex-wrap:wrap;margin:4px 0;">
            <span class="quality-badge ${bgClass}">${escHtml(pQuality)}</span>
            ${decalBadge}
            ${isPaintable ? `<div class="selected-paint-badge-wrap">${activeBadgeContent}</div>` : ''}
        </div>
        <p class="item-slot-label">${escHtml(pSlot)}${decalBody ? ` (${escHtml(decalBody)})` : ''}</p>
        ${paintChipsHtml}
    `;

    const clearBtn = container.querySelector('.card-clear-btn');
    if (clearBtn && typeof onClear === 'function') {
        clearBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            if (isTarget) {
                wantedPaintId = '0';
                wantedCustomHex = null;
            } else {
                ownedPaintId = '0';
                ownedCustomHex = null;
            }
            onClear();
        });
    }

    if (isPaintable) {
        container.querySelectorAll('.paint-chip-pill[data-paint]').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                const pid = btn.dataset.paint;
                wantedPaintId = pid;
                wantedCustomHex = null;
                container.querySelectorAll('.paint-chip-pill').forEach(b => {
                    b.classList.toggle('is-active', b.dataset.paint === pid);
                });
                const badgeWrap = container.querySelector('.selected-paint-badge-wrap');
                if (badgeWrap) {
                    badgeWrap.innerHTML = renderPaintBadgeHtml(Number(pid));
                }
                validateSwapInputs();
            });
        });

        const customBtn = container.querySelector('.paint-chip-custom');
        const colorInput = container.querySelector('.paint-color-picker-input');
        if (colorInput) {
            colorInput.addEventListener('input', (e) => {
                e.stopPropagation();
                const hex = e.target.value;
                wantedCustomHex = hex;
                wantedPaintId = '0';
                container.querySelectorAll('.paint-chip-pill').forEach(b => {
                    b.classList.remove('is-active');
                });
                customBtn?.classList.add('is-active');
                if (customBtn) {
                    customBtn.style.background = hex;
                    customBtn.style.color = getPaintBadgeTextColor(hex);
                    const dot = customBtn.querySelector('.custom-color-dot');
                    if (dot) dot.style.background = hex;
                }
                const badgeWrap = container.querySelector('.selected-paint-badge-wrap');
                if (badgeWrap) {
                    badgeWrap.innerHTML = renderPaintBadgeHtml(hex);
                }
                validateSwapInputs();
            });
        }
    }

    container.classList.add('selected');
}

async function initVersionBadge() {
    try {
        const info = await invoke('get_build_info');
        const label = `v${info.version} · ${info.build_number}`;
        const btn = document.getElementById('version-btn');
        if (btn) {
            btn.textContent = `What's New · ${label}`;
            btn.title = `VelocityRL ${label} (${info.build_hash})`;
        }
    } catch (_) {
        // fallback: keep the hardcoded text from index.html
    }
}

async function init() {
    wireLoadingGate();
    try {
        window.__TAURI__?.event?.listen('prepatched-progress', (evt) => {
            const p = evt?.payload || {};
            const file = p.file || 'game files';
            const percent = Math.min(100, Math.max(0, p.percent || 0));
            const stage = p.stage || 'downloading';

            let label = '';
            if (stage === 'downloading') {
                const dlMb = p.downloaded ? (p.downloaded / (1024 * 1024)).toFixed(1) : '0';
                const totMb = p.total ? (p.total / (1024 * 1024)).toFixed(1) : '0';
                label = `Downloading ${file} (${dlMb}MB / ${totMb}MB · ${percent}%)`;
            } else if (stage === 'verifying') {
                label = `Verifying ${file}...`;
            } else if (stage === 'installing') {
                label = `Applying ${file}...`;
            } else if (stage === 'completed') {
                label = `${file} updated`;
            }

            // Status bar: show "Patching files..." while prepatched files are
            // downloaded/installed, then return to the normal "bitsfdb".
            if (stage === 'completed') {
                updateStatus('bitsfdb', false);
                showProgress(false);
            } else {
                updateStatus(stage === 'downloading' ? `Patching files... ${percent}%` : 'Patching files...', false);
                showProgress(true, percent);
            }

            // Update app-loading overlay
            const loadingText = document.querySelector('.app-loading-text');
            if (loadingText && label) loadingText.textContent = label;
            const loadingFill = document.getElementById('app-loading-fill');
            if (loadingFill) loadingFill.style.width = `${percent}%`;
            const loadingPct = document.getElementById('app-loading-percent');
            if (loadingPct) loadingPct.textContent = `${percent}%`;

            // Update boot lockup
            const bootInfo = document.getElementById('boot-progress-info');
            const bootText = document.getElementById('boot-progress-text');
            const bootNum = document.getElementById('boot-progress-num');
            const bootTrack = document.querySelector('.boot-track');
            const bootTrackFill = document.getElementById('boot-track-fill') || document.querySelector('.boot-track i');

            if (bootInfo) bootInfo.style.display = 'flex';
            if (bootText && label) bootText.textContent = label;
            if (bootNum) bootNum.textContent = `${percent}%`;
            if (bootTrack) bootTrack.style.width = '200px';
            if (bootTrackFill) {
                bootTrackFill.style.animation = 'none';
                bootTrackFill.style.width = `${percent}%`;
                bootTrackFill.style.transform = 'none';
            }
            if (stage === 'completed') {
                setTimeout(() => {
                    if (bootInfo) bootInfo.style.display = 'none';
                }, 800);
            }
        });

        let inventoryUpdateDebounceTimer = null;
        window.__TAURI__?.event?.listen('inventory-updated', () => {
            if (inventoryUpdateDebounceTimer) clearTimeout(inventoryUpdateDebounceTimer);
            inventoryUpdateDebounceTimer = setTimeout(async () => {
                try {
                    await refreshBackups();
                } catch (e) {
                    console.error('Failed to auto-refresh inventory on update:', e);
                }
            }, 250);
        });
    } catch (_) {}
    initVersionBadge();
    ownedSearch = document.getElementById('owned-search');
    wantedSearch = document.getElementById('wanted-search');
    ownedResults = document.getElementById('owned-results');
    wantedResults = document.getElementById('wanted-results');
    applyBtn = document.getElementById('apply-swap');
    statusText = document.getElementById('status-text');
    progressBarContainer = document.getElementById('progress-bar-container');
    progressFill = document.getElementById('progress-fill');
    backupContainer = document.getElementById('backup-container');
    wireRestoreSearch();

    setupSearch(ownedSearch, ownedResults, (item) => {
        if (!item) return;
        ownedItem = item;
        renderSelectedItem(document.getElementById('owned-selected'), item, clearOwned);
        if (ownedSearch) ownedSearch.value = item?.Product || item?.product || 'Unknown';
        validateSwapInputs();
    });

    setupSearch(wantedSearch, wantedResults, (item) => {
        if (!item) return;
        wantedItem = item;
        renderSelectedItem(document.getElementById('wanted-selected'), item, clearWanted);
        if (wantedSearch) wantedSearch.value = item?.Product || item?.product || 'Unknown';
        validateSwapInputs();
    });

    document.querySelectorAll('.nav-item[data-tab]').forEach(btn => {
        btn.onclick = () => {
            if (isAppLoading()) return;
            document.querySelectorAll('.nav-item').forEach(b => b.classList.remove('active'));
            document.querySelectorAll('.tab-content').forEach(t => t.classList.remove('active'));
            btn.classList.add('active');
            document.getElementById(btn.dataset.tab).classList.add('active');
            if (btn.dataset.tab === 'spawner-tab') {
                if (!catalogInitialized) {
                    initCatalogGrid();
                    renderCatalogGridPage();
                }
                refreshSwapRlHint().catch(() => {});
            }
            if (btn.dataset.tab === 'avatars-tab') initAvatarTab();
            if (btn.dataset.tab === 'decals-tab') initDecalsTab();
            if (btn.dataset.tab === 'titles-tab') {
                if (!titlesTabReady) initTitlesTab();
            }
            if (btn.dataset.tab === 'customization-tab' || btn.dataset.tab === 'names-tab') initCustomizationTab();
            if (btn.dataset.tab === 'ranks-tab') initRanksTab();
            if (btn.dataset.tab === 'network-tab') initNetworkTab();
            if (btn.dataset.tab === 'camera-tab') initCameraTab();
            if (btn.dataset.tab === 'maps-tab') initWorkshopTab();
            if (btn.dataset.tab === 'misc-tab') initMiscTab();
            if (btn.dataset.tab === 'bot-detector-tab') initBotDetectorTab();
            if (btn.dataset.tab === 'docs-tab') initPluginsTab();
        };
    });

    document.querySelectorAll('.subtab-btn').forEach(btn => {
        btn.onclick = () => {
            if (isAppLoading()) return;
            const paneId = btn.dataset.subtab;
            if (!paneId) return;
            const parentTab = btn.closest('.tab-content');
            if (parentTab) {
                parentTab.querySelectorAll('.subtab-strip > .subtab-btn[data-subtab]').forEach(b => b.classList.remove('active'));
                parentTab.querySelectorAll('.subtab-pane').forEach(p => p.classList.remove('active'));
            } else {
                document.querySelectorAll('.subtab-strip > .subtab-btn[data-subtab]').forEach(b => b.classList.remove('active'));
                document.querySelectorAll('.subtab-pane').forEach(p => p.classList.remove('active'));
            }
            btn.classList.add('active');
            document.getElementById(paneId)?.classList.add('active');
            if (paneId === 'spawner-pane') {
                if (!catalogInitialized) {
                    initCatalogGrid();
                    renderCatalogGridPage();
                }
            }
            if (paneId === 'custom-avatar-pane') initAvatarTab();
            if (paneId === 'custom-palette-pane') initMiscTab();
            if (paneId === 'custom-decals-pane') initDecalsTab();
            if (paneId === 'custom-ads-pane') initAds();
            if (paneId === 'custom-friends-pane') initFakeFriends();
            if (paneId === 'custom-balls-pane') initBallsTab();
            if (paneId === 'custom-titlescreen-pane') initTitleScreenPane();
            if (paneId === 'restore-pane') refreshBackups();
            if (paneId === 'presets-pane') { refreshPresets(); }
            if (paneId === 'maplib-pane') refreshWorkshopLibrary();
            if (paneId === 'mappresets-pane') refreshWorkshopPresets();
            if (paneId === 'weather-pane') { initWeather(); renderWeather(); }
            if (paneId === 'merge-pane') initMerge();
        };
    });

    document.querySelectorAll('.cat-btn').forEach(btn => {
        btn.onclick = () => {
            if (isAppLoading()) return;
            document.querySelectorAll('.cat-btn').forEach(b => b.classList.remove('active'));
            btn.classList.add('active');
            currentCategory = btn.dataset.slot;
            ownedSearch.dispatchEvent(new Event('input'));
            wantedSearch.dispatchEvent(new Event('input'));
        };
    });

    if (applyBtn) applyBtn.onclick = handleApply;
    const restoreBtnEl = document.getElementById('restore-btn');
    if (restoreBtnEl) restoreBtnEl.onclick = handleRestore;
    const revertPatchesBtn = document.getElementById('dev-revert-patches-btn');
    if (revertPatchesBtn) revertPatchesBtn.onclick = async () => {
        if (isAppLoading()) return;
        revertPatchesBtn.disabled = true;
        try {
            const result = await invoke('revert_game_patches');
            showToast(result, 'success');
        } catch (err) {
            showToast(String(err), 'error');
        } finally {
            revertPatchesBtn.disabled = false;
        }
    };

    const redownloadPrepatchedBtn = document.getElementById('dev-redownload-prepatched-btn');
    if (redownloadPrepatchedBtn) redownloadPrepatchedBtn.onclick = async () => {
        if (isAppLoading()) return;
        redownloadPrepatchedBtn.disabled = true;
        showProgress(true, 0);
        showToast('Redownloading prepatched UPK packages...', 'info');
        try {
            const res = await invoke('force_redownload_prepatched_upks');
            if (res && res.status === 'Success') {
                showToast('Prepatched UPK packages successfully reinstalled!', 'success');
            } else if (res && res.status === 'UpToDate') {
                showToast('Prepatched UPKs are already up to date.', 'success');
            } else if (res && res.status === 'Deferred') {
                showToast('Rocket League is running. Close the game and retry.', 'warning');
            } else if (res && res.status === 'VersionMismatch') {
                showToast('Game version mismatch. API installation blocked.', 'warning');
            } else {
                showToast(res?.details?.error || res?.details?.message || 'Prepatched download completed.', 'info');
            }
            await refreshDevPanel();
        } catch (err) {
            showToast(`Failed to redownload prepatched UPKs: ${err}`, 'error');
        } finally {
            showProgress(false);
            const bootInfo = document.getElementById('boot-progress-info');
            if (bootInfo) bootInfo.style.display = 'none';
            redownloadPrepatchedBtn.disabled = false;
        }
    };

    document.getElementById('website-btn').onclick = () => {
        if (isAppLoading()) return;
        window.__TAURI__.core.invoke('plugin:shell|open', { path: 'https://velocityrl.tech' });
    };
    document.getElementById('settings-btn').onclick = async () => {
        if (isAppLoading()) return;
        const cfg = await invoke('get_config').catch(() => ({ game_dir: '', language: 'en', minimize_to_tray: false }));
        document.getElementById('game-dir').value = cfg.game_dir || '';
        const langSelect = document.getElementById('app-language');
        if (langSelect) langSelect.value = cfg.language || currentLanguage || 'en';
        const minTrayToggle = document.getElementById('minimize-to-tray');
        if (minTrayToggle) {
            minTrayToggle.checked = !!cfg.minimize_to_tray;
            syncNameSpoofSwitchAria(minTrayToggle);
        }
        document.getElementById('settings-modal').classList.add('active');
    };
    const versionBtn = document.getElementById('version-btn');
    if (versionBtn) {
        versionBtn.onclick = async (e) => {
            e.preventDefault();
            if (e.shiftKey) {
                document.getElementById('dev-modal')?.classList.add('active');
                await refreshDevPanel();
                return;
            }
            openChangelog();
        };
        versionBtn.onkeydown = async (e) => {
            if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                if (e.shiftKey) {
                    document.getElementById('dev-modal')?.classList.add('active');
                    await refreshDevPanel();
                    return;
                }
                openChangelog();
            }
        };
    }
    document.getElementById('close-changelog').onclick = () => document.getElementById('changelog-modal').classList.remove('active');
    document.getElementById('changelog-modal').onclick = (e) => { if (e.target === document.getElementById('changelog-modal')) document.getElementById('changelog-modal').classList.remove('active'); };
    document.getElementById('toggle-changelog-startup').onclick = async () => {
        const cfg = await invoke('get_config').catch(() => ({}));
        const newVal = cfg.changelog_on_startup === false;
        await invoke('save_config', { config: { ...cfg, changelog_on_startup: newVal } }).catch(() => {});
        document.getElementById('toggle-changelog-startup').textContent = newVal ? "Don't show on startup" : 'Show on startup';
        showToast(newVal ? 'Changelog will show on startup' : "Changelog hidden on startup", 'success');
    };
    document.getElementById('refresh-changelog-btn')?.addEventListener('click', () => openChangelog(true));
    document.getElementById('cancel-settings').onclick = handleCancelSettings;
    document.getElementById('close-settings').onclick = handleSaveSettings;
    document.getElementById('browse-dir').onclick = handleBrowse;
    document.getElementById('autodetect-dir').onclick = handleAutoDetect;
    document.getElementById('app-language')?.addEventListener('change', async (e) => {
        const newLang = e.target.value;
        await setAppLanguage(newLang);
        const cfg = await invoke('get_config').catch(() => ({}));
        await invoke('save_config', { config: { ...cfg, language: newLang } }).catch(() => {});
        invoke('get_items', { lang: newLang }).then(fetched => {
            if (fetched) {
                const raw = Array.isArray(fetched) ? fetched : (fetched.items || fetched.Items || []);
                items = normalizeItems(raw);
            }
        }).catch(() => {});
        const toastMsg = newLang === 'es' ? 'Idioma cambiado a Español' :
            newLang === 'fr' ? 'Langue changée en Français' :
            newLang === 'de' ? 'Sprache auf Deutsch geändert' :
            newLang === 'pt' ? 'Idioma alterado para Português' :
            newLang === 'it' ? 'Lingua cambiata in Italiano' :
            newLang === 'nl' ? 'Taal gewijzigd naar Nederlands' :
            newLang === 'tr' ? 'Dil Türkçe olarak ayarlandı' :
            newLang === 'ru' ? 'Язык изменён на Русский' :
            'Language set to English';
        showToast(toastMsg, 'success');
    });
    document.getElementById('settings-modal').onclick = (e) => {
        if (e.target === document.getElementById('settings-modal')) handleCancelSettings();
    };

    document.getElementById('close-dev-modal')?.addEventListener('click', () => {
        document.getElementById('dev-modal').classList.remove('active');
    });
    document.getElementById('dev-modal')?.addEventListener('click', (e) => {
        if (e.target === document.getElementById('dev-modal')) document.getElementById('dev-modal').classList.remove('active');
    });
    document.getElementById('dev-refresh-btn')?.addEventListener('click', refreshDevPanel);
    document.getElementById('dev-fetch-catalog-btn')?.addEventListener('click', forceFetchCatalog);
    document.getElementById('dev-check-psynet-btn')?.addEventListener('click', async () => {
        const msg = document.getElementById('dev-action-msg');
        if (msg) msg.textContent = 'Testing config.psynet.gg connection…';
        try {
            const health = await invoke('check_config_psynet');
            if (health.ok) {
                if (msg) msg.textContent = 'config.psynet.gg OK';
                showToast('config.psynet.gg OK', 'success');
            } else {
                if (msg) msg.innerHTML = `FAIL: ${linkifyUrls(health.details)}`;
                showToast(`Check failed: ${health.details}`, 'error');
            }
            setTimeout(refreshDevPanel, 500);
        } catch (e) {
            if (msg) msg.innerHTML = 'Check failed: ' + linkifyUrls(formatError(e));
            showToast('Check error: ' + e, 'error');
        }
    });
    document.getElementById('dev-save-config-btn')?.addEventListener('click', async () => {
        const cfgEl = document.getElementById('dev-proxy-config');
        if (!cfgEl) return;
        try {
            JSON.parse(cfgEl.value);
            await invoke('save_psynet_config_json', { raw: cfgEl.value });
            showToast('Proxy config saved.', 'success');
        } catch (e) {
            showToast('Save failed: ' + e, 'error');
        }
    });
    document.getElementById('dev-save-replay-identity-btn')?.addEventListener('click', async () => {
        const pidEl = document.getElementById('dev-replay-player-id');
        const rnEl = document.getElementById('dev-replay-real-name');
        if (!pidEl || !rnEl) return;
        try {
            await invoke('save_replay_identity', { realName: rnEl.value, playerId: pidEl.value });
            showToast('Replay vault identity saved.', 'success');
            const cfgEl = document.getElementById('dev-proxy-config');
            if (cfgEl) {
                try {
                    const raw = await invoke('get_psynet_config_json');
                    cfgEl.value = JSON.stringify(JSON.parse(raw), null, 2);
                } catch {}
            }
        } catch (e) {
            showToast('Save failed: ' + e, 'error');
        }
    });
    document.getElementById('dev-open-log-btn')?.addEventListener('click', async () => {
        try {
            await invoke('open_log_folder');
        } catch (e) {
            showToast('Could not open log folder: ' + e, 'error');
        }
    });
    document.getElementById('dev-save-gamedir-btn')?.addEventListener('click', async () => {
        const input = document.getElementById('dev-game-dir-input');
        if (!input) return;
        const c = await invoke('get_config').catch(() => ({}));
        await invoke('save_config', { config: { ...c, game_dir: input.value.trim() } });
        showToast('Game dir saved.', 'success');
    });
    document.getElementById('dev-restart-proxy-btn')?.addEventListener('click', async () => {
        try {
            await invoke('restart_psynet_proxy');
            showToast('Proxy restarted.', 'success');
        } catch (e) {
            showToast('Proxy restart failed: ' + e, 'error');
        }
        setTimeout(refreshDevPanel, 1000);
    });
    document.getElementById('dev-stop-proxy-btn')?.addEventListener('click', async () => {
        try {
            await invoke('stop_psynet_proxy', { revertHosts: false });
            showToast('Proxy stopped.', 'success');
        } catch (e) {
            showToast('Proxy stop failed: ' + e, 'error');
        }
        setTimeout(refreshDevPanel, 1000);
    });
    document.getElementById('dev-delete-certs-btn')?.addEventListener('click', async () => {
        const msg = document.getElementById('dev-action-msg');
        if (msg) msg.textContent = 'Deleting certificates…';
        try {
            const res = await invoke('delete_ca_certificates');
            showToast(res || 'Certificates deleted.', 'success');
            if (msg) msg.textContent = res || 'Certificates deleted.';
        } catch (e) {
            showToast('Delete failed: ' + e, 'error');
            if (msg) msg.textContent = 'Delete failed: ' + e;
        }
        setTimeout(refreshDevPanel, 1000);
    });
    document.getElementById('dev-save-proxydir-btn')?.addEventListener('click', async () => {
        const input = document.getElementById('dev-proxy-dir-input');
        const msg = document.getElementById('dev-action-msg');
        if (!input) return;
        try {
            const saved = await invoke('save_proxy_dir', { path: input.value.trim() });
            if (msg) msg.textContent = saved ? `Saved: ${saved}` : 'Proxy dir reset to auto-detect.';
            setTimeout(refreshDevPanel, 500);
        } catch (e) {
            if (msg) msg.textContent = 'Save failed: ' + e;
        }
    });
    const triggerExportDiagnostics = async (msgEl) => {
        if (msgEl) msgEl.textContent = 'Bundling diagnostics…';
        try {
            await invoke('export_diagnostics');
            if (msgEl) msgEl.textContent = 'Diagnostics zip copied to clipboard.';
            showToast('Zip copied to clipboard! Paste directly into Discord or chat.', 'success');
        } catch (e) {
            if (msgEl) msgEl.textContent = 'Export failed: ' + e;
            showToast('Export failed: ' + e, 'error');
        }
    };
    document.getElementById('settings-dev-panel-btn')?.addEventListener('click', async () => {
        document.getElementById('dev-modal')?.classList.add('active');
        await refreshDevPanel();
    });
    document.getElementById('settings-export-diag-btn')?.addEventListener('click', () => {
        triggerExportDiagnostics(document.getElementById('settings-action-msg'));
    });
    document.getElementById('dev-export-diag-btn')?.addEventListener('click', () => {
        triggerExportDiagnostics(document.getElementById('dev-action-msg'));
    });

    setTimeout(checkForUpdates, 4000);
    await loadData();
}

let loadingPercent = 0;
const loadingSteps = {
    'Checking for repairs...': 5,
    'Loading item database...': 15,
    'Downloading item database (fallback)...': 20,
    'Loading config...': 30,
    'Checking pre-patched game files...': 45,
    'Loading customizations...': 55,
    'Ensuring PsyNet hosts...': 65,
    'Starting proxy server...': 75,
    'Caching item catalog...': 85,
    'Pre-warming titles & tools...': 90,
    'Starting up...': 95,
};

function updateLoadingText(text) {
    const p = document.querySelector('.app-loading-text');
    if (p) p.textContent = text;
    const fill = document.getElementById('app-loading-fill');
    const pct = document.getElementById('app-loading-percent');
    if (loadingSteps[text] !== undefined) {
        loadingPercent = loadingSteps[text];
    }
    if (fill) fill.style.width = loadingPercent + '%';
    if (pct) pct.textContent = loadingPercent + '%';

    const bootInfo = document.getElementById('boot-progress-info');
    if (bootInfo) bootInfo.style.display = 'flex';
    const bootText = document.getElementById('boot-progress-text');
    if (bootText) bootText.textContent = text;
    const bootNum = document.getElementById('boot-progress-num');
    if (bootNum) bootNum.textContent = loadingPercent + '%';
    const bootTrack = document.querySelector('.boot-track');
    if (bootTrack) bootTrack.style.width = '200px';
    const bootFill = document.getElementById('boot-track-fill') || document.querySelector('.boot-track i');
    if (bootFill) {
        bootFill.style.width = loadingPercent + '%';
    }
}

async function loadBackups() {
    refreshBackups();
}

async function loadData() {
    const loadWatchdog = setTimeout(() => {
        console.warn('loadData safety watchdog triggered after 15s — releasing overlay');
        releaseAppLoading();
    }, 15000);

    try {
        updateStatus('Please Wait...', false);
        updateLoadingText('Loading config...');

        const repairTask = invoke('check_integrity').catch(e => { console.warn('Repair check failed:', e); return null; });
        const [config, itemsResult] = await Promise.all([
            invoke('get_config').catch(e => { console.warn('Config load failed:', e); return { game_dir: '', language: 'en' }; }),
            invoke('get_items').catch(() => null),
        ]);

        if (config && config.language) {
            await setAppLanguage(config.language);
        } else {
            await setAppLanguage('en');
        }

        // A newer item list arrived after the window loaded the old one.
        window.__TAURI__?.event?.listen('catalog-updated', async () => {
            const fetched = await invoke('get_items').catch(() => null);
            if (!fetched) return;
            items = normalizeItems(Array.isArray(fetched) ? fetched : (fetched.items || fetched.Items || []));
            renderCatalogGridPage();
            updateCatalogSelectionUi();
        });

        if (itemsResult) {
            const raw = Array.isArray(itemsResult) ? itemsResult : (itemsResult.items || itemsResult.Items || []);
            items = normalizeItems(raw);
        } else {
            invoke('get_items').catch(() => {}).then(fetched => {
                if (fetched) {
                    const raw = Array.isArray(fetched) ? fetched : (fetched.items || fetched.Items || []);
                    items = normalizeItems(raw);
                    renderCatalogGridPage();
                    updateCatalogSelectionUi();
                }
            });
        }

        if (config && config.game_dir) {
            document.getElementById('game-dir').value = config.game_dir;
        } else {

            invoke('detect_game_dir').catch(() => []).then(async (installs) => {
                if (!installs || !installs.length) {
                    const langSelect = document.getElementById('app-language');
                    if (langSelect) langSelect.value = currentLanguage;
                    document.getElementById('settings-modal').classList.add('active');
                    return;
                }
                // First run: never save a guess silently; ask in Settings.
                document.getElementById('settings-modal').classList.add('active');
                if (installs.length === 1) {
                    showInstallConfirm(installs[0], []);
                } else {
                    showInstallChooser(installs);
                }
            });
        }

        updateStatus('bitsfdb', false);
        invoke('cleanup_temp_files').catch(() => {});

        updateLoadingText('Starting proxy server...');
        // Do NOT call ensure_psynet_hosts before the native proxy is listening —
        // that orphans config.psynet.gg → 127.0.0.1 and breaks RL/EOS online.
        autoStartPsyNetProxy().catch(async (e) => {
            console.warn('proxy autostart:', e);
            try { await invoke('stop_psynet_proxy', { revertHosts: true }); } catch (_) {}
        });

        updateLoadingText('Caching item catalog...');
        wirePresetsUI();
        initCatalogGrid();
        if (items && items.length) {
            preloadCatalogImages(items, 60).catch(() => {});
        }
        renderCatalogGridPage();
        updateCatalogSelectionUi();

        // Network downloads and title prewarming must not hold up the usable UI.
        (async () => {
            const repair = await repairTask;
            if (repair?.repaired) {
                sessionStorage.setItem('velocityrl_repair_report', JSON.stringify(repair));
            }
            if (config && config.game_dir) {

                try {
                    const res = await invoke('ensure_game_patches');
                    if (res) {
                        if (res.status === 'Deferred') {
                            showToast('Close Rocket League, then use Settings → Install API Files to verify this build.', 'warning', 6000);
                            return;
                        } else if (res.status === 'VersionMismatch') {
                            const localV = res.details?.local_version || 'Unknown';
                            const serverV = res.details?.server_version || 'Unknown';
                            showToast(`RL Version Mismatch: Game ${localV} vs API ${serverV}. API installation blocked to prevent game instability.`, 'warning', 9000);
                        } else if (res.status === 'Success') {
                            showToast('Pre-patched game files verified & updated.', 'success');
                            refreshPaletteStatus();
                        } else if (res.status === 'UpToDate') {
                            refreshPaletteStatus();
                        } else if (res.status === 'Failed') {
                            showToast(res.details?.error || 'API verification failed. No new files installed.', 'error', 9000);
                        }
                    }
                    await updateGamePatchStatusUI();
                } catch (err) {
                    showToast('API file check failed: ' + err, 'error', 9000);
                } finally {
                    // A failed download sends no "completed" event; never leave
                    // the status stuck on "Patching files...".
                    if (statusText && statusText.textContent.startsWith('Patching files')) {
                        updateStatus('bitsfdb', false);
                        showProgress(false);
                    }
                }
            }

        })().catch(err => console.warn('Background game patch check failed:', err));
        updateLoadingText('Pre-warming titles & tools...');
        initTitlesTab().catch(e => console.warn('Pre-warming titles failed:', e));
        refreshSwapRlHint(true).catch(() => {});
        startRlRunningPoll();

        updateLoadingText('Starting up...');
        loadingPercent = 100;
        const fill = document.getElementById('app-loading-fill');
        const pct = document.getElementById('app-loading-percent');
        if (fill) fill.style.width = '100%';
        if (pct) pct.textContent = '100%';
        clearTimeout(loadWatchdog);
        await new Promise(r => setTimeout(r, 150));
        releaseAppLoading();
    } catch (err) {
        clearTimeout(loadWatchdog);
        releaseAppLoading();
        updateStatus('Init Failure', true);
        appDialog({ title: 'Initialization Failed', message: `VelocityRL failed to start:\n${err.message || err}` }).catch(() => {});
        console.error(err);
        invoke('report_diagnostic', { payload: {
            event:     'init_fail',
            context:   'init',
            message:   String(err?.message ?? err),
            backtrace: err?.stack ?? null,
        }}).catch(() => {});
    }
}

function clearOwned() {
    ownedItem = null;
    ownedPaintId = '0';
    const container = document.getElementById('owned-selected');
    if (container) {
        container.innerHTML = emptyStateHtml();
        container.classList.remove('selected');
    }
    const oSearch = document.getElementById('owned-search');
    if (oSearch) oSearch.value = '';
    validateSwapInputs();
}

function clearWanted() {
    wantedItem = null;
    wantedPaintId = '0';
    const container = document.getElementById('wanted-selected');
    if (container) {
        container.innerHTML = emptyStateHtml();
        container.classList.remove('selected');
    }
    const searchInput = document.getElementById('wanted-search');
    if (searchInput) searchInput.value = '';
    setGlobalPaint('0');
    validateSwapInputs();
}

window.clearOwned = clearOwned;
window.clearWanted = clearWanted;

const RESTORE_SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#6b7280" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="17 1 21 5 17 9"/><path d="M3 11V9a4 4 0 0 1 4-4h14"/><polyline points="7 23 3 19 7 15"/><path d="M21 13v2a4 4 0 0 1-4 4H3"/></svg>';

let presetsLoadedOnce = false;

let presetModalState = {
    preset: null,
    isImport: false,
    code: null,
    missingMaps: [],
    itemsPage: 1,
    itemsPerPage: 6,
    mapsPage: 1,
    mapsPerPage: 4,
};

async function openPresetPreviewModal(preset, { isImport = false, code = null } = {}) {
    const modal = document.getElementById('preset-preview-modal');
    if (!modal) return;

    presetModalState.preset = preset;
    presetModalState.isImport = isImport;
    presetModalState.code = code;
    presetModalState.itemsPage = 1;
    presetModalState.mapsPage = 1;

    const titleEl = document.getElementById('preset-preview-title');
    if (titleEl) titleEl.textContent = preset.name || 'Preset Loadout';

    const swaps = preset.swaps || [];
    const maps = preset.maps || [];

    const badgeItems = document.getElementById('preset-badge-items');
    if (badgeItems) {
        badgeItems.textContent = `${swaps.length} / 50 Items`;
        badgeItems.style.display = swaps.length > 0 ? 'inline-flex' : 'none';
    }
    const badgeMaps = document.getElementById('preset-badge-maps');
    if (badgeMaps) {
        badgeMaps.textContent = `${maps.length} / 30 Maps`;
        badgeMaps.style.display = maps.length > 0 ? 'inline-flex' : 'none';
    }

    const library = await invoke('workshop_get_map_library').catch(() => []);
    const mapsWithStatus = maps.map(m => {
        const isDownloaded = library.some(e =>
            (e.name && m.name && e.name.toLowerCase() === m.name.toLowerCase()) ||
            (m.download_url && e.source_url === m.download_url) ||
            (m.id && e.path && e.path.includes(m.id))
        );
        return { ...m, isDownloaded };
    });
    presetModalState.preset.maps = mapsWithStatus;

    const missingMaps = mapsWithStatus.filter(m => !m.isDownloaded);
    presetModalState.missingMaps = missingMaps;

    const banner = document.getElementById('preset-download-banner');
    const bannerTitle = document.getElementById('preset-download-banner-title');
    const bannerDesc = document.getElementById('preset-download-banner-desc');
    if (banner && bannerTitle && bannerDesc) {
        if (maps.length > 0) {
            banner.style.display = 'block';
            if (missingMaps.length > 0) {
                bannerTitle.textContent = `${missingMaps.length} map${missingMaps.length === 1 ? '' : 's'} to download`;
                bannerDesc.textContent = `${maps.length - missingMaps.length} already in your library. When you proceed, ${missingMaps.length} will be downloaded and saved to your Workshop Library automatically.`;
            } else {
                bannerTitle.textContent = `All ${maps.length} map${maps.length === 1 ? '' : 's'} already downloaded`;
                bannerDesc.textContent = `All maps in this preset are ready locally.`;
            }
        } else {
            banner.style.display = 'none';
        }
    }

    const tabItemsBtn = document.getElementById('preset-tab-items-btn');
    const tabMapsBtn = document.getElementById('preset-tab-maps-btn');
    const itemsView = document.getElementById('preset-items-view');
    const mapsView = document.getElementById('preset-maps-view');

    const switchTab = (tab) => {
        if (tab === 'maps') {
            tabMapsBtn?.classList.add('active');
            tabItemsBtn?.classList.remove('active');
            if (mapsView) mapsView.style.display = 'flex';
            if (itemsView) itemsView.style.display = 'none';
            renderPresetMapsPage();
        } else {
            tabItemsBtn?.classList.add('active');
            tabMapsBtn?.classList.remove('active');
            if (itemsView) itemsView.style.display = 'flex';
            if (mapsView) mapsView.style.display = 'none';
            renderPresetItemsPage();
        }
    };

    if (tabItemsBtn) {
        tabItemsBtn.style.display = swaps.length > 0 ? 'inline-block' : 'none';
        tabItemsBtn.onclick = () => switchTab('items');
    }
    if (tabMapsBtn) {
        tabMapsBtn.style.display = maps.length > 0 ? 'inline-block' : 'none';
        tabMapsBtn.onclick = () => switchTab('maps');
    }

    if (swaps.length === 0 && maps.length > 0) {
        switchTab('maps');
    } else {
        switchTab('items');
    }

    const actionBtn = document.getElementById('preset-preview-action');
    const progressWrap = document.getElementById('preset-download-progress-wrap');
    if (progressWrap) progressWrap.style.display = 'none';

    if (actionBtn) {
        actionBtn.disabled = false;
        if (isImport) {
            actionBtn.textContent = missingMaps.length > 0
                ? `Download ${missingMaps.length} Map${missingMaps.length === 1 ? '' : 's'} & Save`
                : 'Save Preset';
        } else {
            actionBtn.textContent = missingMaps.length > 0
                ? `Download ${missingMaps.length} Map${missingMaps.length === 1 ? '' : 's'} & Apply`
                : 'Apply Preset';
        }

        actionBtn.onclick = async () => {
            actionBtn.disabled = true;
            if (missingMaps.length > 0) {
                if (progressWrap) progressWrap.style.display = 'flex';
                const pStatus = document.getElementById('preset-download-progress-status');
                const pCount = document.getElementById('preset-download-progress-count');
                const pBar = document.getElementById('preset-download-progress-bar');
                if (pStatus) pStatus.textContent = `Downloading 1 of ${missingMaps.length}: ${missingMaps[0].name}...`;
                if (pCount) pCount.textContent = `0 / ${missingMaps.length}`;
                if (pBar) pBar.style.width = '10%';

                try {
                    await invoke('preset_download_missing_maps', { maps: missingMaps });
                    if (pBar) pBar.style.width = '100%';
                    if (pStatus) pStatus.textContent = 'All maps downloaded successfully.';
                } catch (err) {
                    showToast(`Some maps failed to download: ${err}`, 'warning');
                }
            }

            if (isImport && code) {
                try {
                    const saved = await invoke('import_preset_code', { code });
                    showToast(`Preset <strong>${escHtml(saved.name)}</strong> saved`, 'success');
                    modal.classList.remove('active');
                    refreshPresets();
                } catch (err) {
                    showToast(String(err), 'error');
                    actionBtn.disabled = false;
                }
            } else if (!isImport && preset.id) {
                const safety = await promptPresetApplySafety(preset.name);
                if (safety === 'cancel') {
                    actionBtn.disabled = false;
                    return;
                }
                if (safety === 'save_and_apply') {
                    const name = await appDialog({ title: 'Save Current Preset', message: 'Name for your current loadout:', input: 'My Saved Loadout', okLabel: 'Save & Continue' });
                    if (name && name.trim()) {
                        await invoke('save_preset', { name: name.trim() }).catch(e => showToast(String(e), 'error'));
                        await refreshPresets();
                    }
                }
                modal.classList.remove('active');
                await applyPresetDirect(preset);
            }
        };
    }

    const closeBtn = document.getElementById('preset-preview-close');
    const cancelBtn = document.getElementById('preset-preview-cancel');
    const closeModal = () => modal.classList.remove('active');
    if (closeBtn) closeBtn.onclick = closeModal;
    if (cancelBtn) cancelBtn.onclick = closeModal;

    modal.classList.add('active');
}

function renderPresetItemsPage() {
    const swaps = presetModalState.preset?.swaps || [];
    const list = document.getElementById('preset-items-list');
    const pageInfo = document.getElementById('preset-items-page-info');
    const prevBtn = document.getElementById('preset-items-prev');
    const nextBtn = document.getElementById('preset-items-next');
    if (!list) return;

    if (!swaps.length) {
        list.innerHTML = '<div class="backup-empty">No item swaps in this preset.</div>';
        if (pageInfo) pageInfo.textContent = 'Page 0 of 0';
        if (prevBtn) prevBtn.disabled = true;
        if (nextBtn) nextBtn.disabled = true;
        return;
    }

    const perPage = presetModalState.itemsPerPage;
    const totalPages = Math.ceil(swaps.length / perPage) || 1;
    presetModalState.itemsPage = Math.max(1, Math.min(presetModalState.itemsPage, totalPages));
    const page = presetModalState.itemsPage;

    const start = (page - 1) * perPage;
    const itemsToShow = swaps.slice(start, start + perPage);

    list.innerHTML = itemsToShow.map(s => {
        const slot = normItemSlot(s.slot || 'Item');
        let wantedItemObj = findItemByProductId(s.wanted_id);
        if (!wantedItemObj && s.wanted_name) {
            wantedItemObj = Array.isArray(items) ? items.find(it => it && (it.Product || it.product || '').toLowerCase() === s.wanted_name.toLowerCase()) : null;
        }
        let ownedItemObj = findItemByProductId(s.owned_id);
        if (!ownedItemObj && s.owned_name) {
            ownedItemObj = Array.isArray(items) ? items.find(it => it && (it.Product || it.product || '').toLowerCase() === s.owned_name.toLowerCase()) : null;
        }

        const pImg = wantedItemObj?.image_url || wantedItemObj?.src || ownedItemObj?.image_url || ownedItemObj?.src || '';
        const targetPaint = s.custom_paint_hex ? renderPaintBadgeHtml(s.custom_paint_hex) : (s.paint_id > 0 ? renderPaintBadgeHtml(s.paint_id) : '');

        const decalBody = s.asset_package ? getItemDecalBody({ AssetPackage: s.asset_package, Product: s.owned_name, Slot: 'Decal' }) : (slot === 'Decal' ? getItemDecalBody({ Product: s.owned_name, Slot: 'Decal' }) : '');
        const decalPill = (decalBody && decalBody !== 'Universal') ? `<span style="font-size:10px;padding:2px 5px;background:rgba(91,140,255,0.18);color:#93c5fd;border-radius:3px;font-weight:600;margin-left:4px;">${escHtml(decalBody)}</span>` : '';

        return `
            <div class="preset-item-row" style="display:flex; align-items:center; gap:10px; padding:6px 10px; background:rgba(255,255,255,0.03); border:1px solid rgba(255,255,255,0.06); border-radius:6px;">
                <div class="preset-item-thumb-wrap" style="width:34px; height:34px; border-radius:5px; background:rgba(0,0,0,0.25); border:1px solid rgba(255,255,255,0.08); display:flex; align-items:center; justify-content:center; flex-shrink:0; overflow:hidden;">
                    ${pImg ? `<img src="${escHtml(pImg)}" class="preset-item-thumb" alt="${escHtml(s.wanted_name || slot)}" style="width:100%; height:100%; object-fit:contain;" onerror="this.style.display='none';this.nextElementSibling.style.display='flex';" />` : ''}
                    <div class="preset-item-thumb-fallback" style="${pImg ? 'display:none;' : 'display:flex;'}; width:100%; height:100%; align-items:center; justify-content:center; font-size:11px; font-weight:700; color:var(--text-secondary);">
                        ${escHtml(slot.charAt(0))}
                    </div>
                </div>
                <div style="flex:1; min-width:0;">
                    <div style="display:flex; align-items:center; gap:4px; margin-bottom:2px;">
                        <span class="preset-item-slot" style="font-size:11px; font-weight:600; color:var(--text-secondary); text-transform:uppercase; letter-spacing:0.04em;">${escHtml(slot)}${decalPill}</span>
                    </div>
                    <div class="preset-item-names" style="display:flex; align-items:center; gap:6px; font-size:13px; flex-wrap:wrap;">
                        <span style="color:var(--text);font-weight:500;">${escHtml(s.owned_name || 'Stock')}</span>
                        <span class="preset-item-arrow" style="color:var(--text-secondary); opacity:0.6;">→</span>
                        <span style="color:var(--accent-blue, #60a5fa);font-weight:600;">${escHtml(s.wanted_name || 'Item')}</span>
                    </div>
                </div>
                ${targetPaint ? `<div style="flex-shrink:0;">${targetPaint}</div>` : ''}
            </div>
        `;
    }).join('');

    if (pageInfo) pageInfo.textContent = `Page ${page} of ${totalPages} (${swaps.length} items)`;
    if (prevBtn) {
        prevBtn.disabled = page <= 1;
        prevBtn.onclick = () => { presetModalState.itemsPage--; renderPresetItemsPage(); };
    }
    if (nextBtn) {
        nextBtn.disabled = page >= totalPages;
        nextBtn.onclick = () => { presetModalState.itemsPage++; renderPresetItemsPage(); };
    }
}

function renderPresetMapsPage() {
    const maps = presetModalState.preset?.maps || [];
    const list = document.getElementById('preset-maps-list');
    const pageInfo = document.getElementById('preset-maps-page-info');
    const prevBtn = document.getElementById('preset-maps-prev');
    const nextBtn = document.getElementById('preset-maps-next');
    if (!list) return;

    if (!maps.length) {
        list.innerHTML = '<div class="backup-empty" style="grid-column:1/-1;">No workshop maps in this preset.</div>';
        if (pageInfo) pageInfo.textContent = 'Page 0 of 0';
        if (prevBtn) prevBtn.disabled = true;
        if (nextBtn) nextBtn.disabled = true;
        return;
    }

    const perPage = presetModalState.mapsPerPage;
    const totalPages = Math.ceil(maps.length / perPage) || 1;
    presetModalState.mapsPage = Math.max(1, Math.min(presetModalState.mapsPage, totalPages));
    const page = presetModalState.mapsPage;

    const start = (page - 1) * perPage;
    const mapsToShow = maps.slice(start, start + perPage);

    list.innerHTML = mapsToShow.map(m => {
        const thumb = m.thumbnail_url
            ? `<img class="preset-map-thumb" src="${escHtml(m.thumbnail_url)}" alt="${escHtml(m.name)}" onerror="this.outerHTML='<div class=\\'preset-map-thumb-placeholder\\'>Map</div>'">`
            : `<div class="preset-map-thumb-placeholder">Map</div>`;
        const pill = m.isDownloaded
            ? `<span class="map-status-pill map-status-downloaded">In Library</span>`
            : `<span class="map-status-pill map-status-pending">Needs Download</span>`;
        return `
            <div class="preset-map-card">
                ${thumb}
                <div class="preset-map-info">
                    <h4 class="preset-map-name" title="${escHtml(m.name)}">${escHtml(m.name)}</h4>
                    ${pill}
                </div>
            </div>
        `;
    }).join('');

    if (pageInfo) pageInfo.textContent = `Page ${page} of ${totalPages} (${maps.length} maps)`;
    if (prevBtn) {
        prevBtn.disabled = page <= 1;
        prevBtn.onclick = () => { presetModalState.mapsPage--; renderPresetMapsPage(); };
    }
    if (nextBtn) {
        nextBtn.disabled = page >= totalPages;
        nextBtn.onclick = () => { presetModalState.mapsPage++; renderPresetMapsPage(); };
    }
}

async function refreshPresets() {
    const list = document.getElementById('preset-list');
    if (!list) return;
    try {
        const presets = await invoke('get_presets');
        if (!presets.length) {
            list.innerHTML = '<div class="backup-empty">No presets yet. Set up swaps, then click "Save current as preset".</div>';
        } else {
            list.innerHTML = '';
            presets.forEach(p => {
                const row = document.createElement('div');
                row.className = 'backup-item';
                row.style.display = 'flex';
                row.style.alignItems = 'center';
                row.style.gap = '10px';

                const swapCount = (p.swaps || []).length;
                const mapCount = (p.maps || []).length;
                const swapBadge = `<span class="preset-stat-badge" style="font-size:10px;padding:2px 6px;">${swapCount} items</span>`;
                const mapBadge = mapCount > 0 ? `<span class="preset-stat-badge" style="font-size:10px;padding:2px 6px;background:rgba(33,150,243,0.1);color:#2196f3;border-color:rgba(33,150,243,0.3);">${mapCount} maps</span>` : '';
                const summaryLine = (p.swaps || []).slice(0, 3).map(s => `${s.owned_name} → ${s.wanted_name}`).join(', ') + ((p.swaps || []).length > 3 ? '...' : '');

                row.innerHTML = `
                    <div style="flex:1;min-width:0;">
                        <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                            <strong>${escHtml(p.name)}</strong>
                            ${swapBadge}
                            ${mapBadge}
                        </div>
                        <div style="font-size:12px;color:var(--muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;margin-top:2px;">${escHtml(summaryLine || (mapCount > 0 ? `${mapCount} map(s)` : 'Empty preset'))}</div>
                    </div>`;
                const mkBtn = (label, cls, fn) => {
                    const b = document.createElement('button');
                    b.className = `action-btn ${cls}`;
                    b.textContent = label;
                    b.style.padding = '6px 12px';
                    b.style.fontSize = '12px';
                    b.onclick = fn;
                    return b;
                };
                row.appendChild(mkBtn('Apply', '', () => applyPreset(p)));
                row.appendChild(mkBtn('View', 'action-btn-secondary', () => openPresetPreviewModal(p, { isImport: false })));
                row.appendChild(mkBtn('Share', 'action-btn-secondary', (e) => sharePreset(p, e.currentTarget)));
                row.appendChild(mkBtn('Delete', 'action-btn-secondary', async () => {
                    await invoke('delete_preset', { id: p.id });
                    refreshPresets();
                }));
                list.appendChild(row);
            });
        }
        presetsLoadedOnce = true;
        refreshSwapHistory();
    } catch (e) {
        list.innerHTML = `<div class="backup-empty">Failed to load presets: ${escHtml(String(e))}</div>`;
    }
}

async function applyPresetDirect(p) {
    updateStatus('Applying preset...', false);
    showProgress(true, 30);
    try {
        const results = await invoke('apply_preset', { id: p.id });
        showProgress(true, 100);
        const fails = results.filter(r => r.startsWith('FAIL'));
        if (fails.length === 0) {
            showToast(`Preset <strong>${escHtml(p.name)}</strong> applied`, 'success');
        } else {
            showToast(`Preset applied with ${fails.length} failure(s) — see swap history`, 'warning');
        }
        await refreshBackups();
    } catch (e) {
        showToast(String(e), 'error');
    } finally {
        setTimeout(() => { showProgress(false); updateStatus('bitsfdb', false); }, 1500);
    }
}

async function promptPresetApplySafety(presetName) {
    const activeSwaps = await invoke('get_swaps').catch(() => []);
    if (!activeSwaps || activeSwaps.length <= 5) {
        return 'apply';
    }

    return new Promise(resolve => {
        const overlay = document.getElementById('app-dialog-overlay');
        if (!overlay) { resolve('apply'); return; }
        const titleEl = document.getElementById('app-dialog-title');
        const msgEl = document.getElementById('app-dialog-message');
        const inputGroup = document.getElementById('app-dialog-input-group');
        const okBtn = document.getElementById('app-dialog-ok');
        const cancelBtn = document.getElementById('app-dialog-cancel');
        const closeBtn = document.getElementById('app-dialog-close');

        titleEl.textContent = 'Active Loadout Detected';
        msgEl.textContent = `You already have a loadout equipped (${activeSwaps.length} items), would you like to save it before applying "${presetName || 'this preset'}"?`;
        inputGroup.style.display = 'none';

        const saveApplyBtn = document.createElement('button');
        saveApplyBtn.className = 'action-btn action-btn-primary';
        saveApplyBtn.type = 'button';
        saveApplyBtn.textContent = 'Save & Apply';
        saveApplyBtn.style.background = 'var(--accent, #6366f1)';
        saveApplyBtn.style.color = '#ffffff';

        const applyDirectBtn = document.createElement('button');
        applyDirectBtn.className = 'action-btn action-btn-secondary';
        applyDirectBtn.type = 'button';
        applyDirectBtn.textContent = 'Apply Without Saving';

        okBtn.style.display = 'none';
        cancelBtn.textContent = 'Cancel';
        cancelBtn.style.display = '';

        const btnRow = okBtn.parentElement;
        btnRow.insertBefore(applyDirectBtn, okBtn);
        btnRow.insertBefore(saveApplyBtn, applyDirectBtn);

        overlay.classList.add('active');

        const cleanup = (val) => {
            overlay.classList.remove('active');
            saveApplyBtn.remove();
            applyDirectBtn.remove();
            okBtn.style.display = '';
            okBtn.onclick = cancelBtn.onclick = closeBtn.onclick = null;
            resolve(val);
        };

        saveApplyBtn.onclick = () => cleanup('save_and_apply');
        applyDirectBtn.onclick = () => cleanup('apply');
        cancelBtn.onclick = () => cleanup('cancel');
        closeBtn.onclick = () => cleanup('cancel');
    });
}

async function applyPreset(p) {
    const maps = p.maps || [];
    const library = await invoke('workshop_get_map_library').catch(() => []);
    const missing = maps.filter(m => !library.some(e =>
        (e.name && m.name && e.name.toLowerCase() === m.name.toLowerCase()) ||
        (m.download_url && e.source_url === m.download_url)
    ));
    if (missing.length > 0) {
        openPresetPreviewModal(p, { isImport: false });
        return;
    }

    const safety = await promptPresetApplySafety(p.name);
    if (safety === 'cancel') return;
    if (safety === 'save_and_apply') {
        const name = await appDialog({ title: 'Save Current Preset', message: 'Name for your current loadout:', input: 'My Saved Loadout', okLabel: 'Save & Continue' });
        if (name && name.trim()) {
            await invoke('save_preset', { name: name.trim() }).catch(e => showToast(String(e), 'error'));
            await refreshPresets();
        }
    }

    await applyPresetDirect(p);
}

let installedPlugins = [];
const pluginSource = id => window.__TAURI__.core.invoke('plugins_script', { id });
// Setups marked live are asked for by the game, so an edit needs no compile.
function sendLiveSetups() {
    const on = PluginHost.enabled(), setups = {};
    for (const p of installedPlugins) {
        const option = on.has(p.id) && p.options?.find(o => o.live && o.type === 'setups');
        if (!option) continue;
        setups[p.id] = String(PluginHost.values(p)[option.id] ?? '');
        if (p.declared) setups[p.declared] ??= setups[p.id]; // its code may ask by the name it gives itself
    }
    window.__TAURI__?.core?.invoke('plugins_live', { setups })?.catch?.(() => {});
}

// What a compile would see: a live setup only matters for how many tens of keys it needs.
const compiledShape = (plugin, values) => JSON.stringify(Object.entries(values).filter(([id]) => !plugin.options.some(o => o.id === id && o.type === 'position')).map(([id, v]) =>
    [id, plugin.options.some(o => o.id === id && o.live) ? Math.ceil(Math.max(1, splitSetups(v).length) / 10) : v]));

const syncPlugins = () => { sendLiveSetups(); return PluginHost.sync(installedPlugins, pluginSource, text => showToast(escHtml(text), 'success')); };

// Game files can't change under a running game, so plugins are locked while it is open.
let pluginsLocked = false;
let pluginsPending = false; // ticked, but not in the game files yet
let pluginsQueue = Promise.resolve();
let pluginsCompiling = false;
const COMPILING = "Compiling, please don't start Rocket League!";
async function checkPluginsLock() {
    let running = false;
    try { running = await window.__TAURI__.core.invoke('is_rocket_league_running'); } catch (e) { console.warn(e); }
    if (running !== pluginsLocked) {
        pluginsLocked = running;
        renderInstalledPlugins();
        if (!running) await compileGamePlugins();
    }
    return running;
}
// Also keeps watching while a compile is waiting for the game to close.
setInterval(() => {
    if (pluginsPending || document.getElementById('plugins-installed-list')?.offsetParent) checkPluginsLock();
}, 3000);

// A Plugins screen string, with {name} style blanks filled in.
// The patching screen can open before the language file has loaded.
const PLUGIN_ENGLISH = {"uninstall": "Uninstall", "uninstall_confirm": "Uninstall {name}? Its files are deleted from your plugins folder. Your settings for it are kept.", "close_game_first": "Close Rocket League first, then uninstall.", "installed": "Installed", "browse": "Browse", "yours": "Your plugins", "yours_desc": "Switch on what you want in your game.", "open_folder": "Open folder", "browse_desc": "Plugins we have read and published.", "website": "Open on the website", "compiling": "Compiling", "dont_start": "Don't start Rocket League.", "not_yet": "Not in your game yet", "not_yet_desc": "Close Rocket League and keep VelocityRL open.", "running": "Rocket League is open", "running_desc": "Close it to switch plugins on or off.", "up_to_date": "Your game is up to date", "nothing_on": "Nothing switched on", "count_on": "{on} of {all} switched on", "none": "No plugins yet. Open the folder and add one.", "no_description": "No description.", "needs": "Needs {name}", "turn_on": "Turn on {name}", "about": "About", "settings": "Settings", "checking": "Checking…", "version": "Version", "not_set": "Not set", "changes": "Changes", "requires": "Needs", "nothing": "Nothing", "folder": "Folder", "close": "Close", "cancel": "Cancel", "save": "Save", "saved_live": "Saved. It works on your next key press.", "verified": "Verified", "verified_desc": "This is the reviewed code from the marketplace.", "not_verified": "Not verified", "not_verified_desc": "It has not been reviewed, or was changed since.", "not_checked": "Not checked", "no_market": "Could not reach the marketplace.", "paste": "Press Ctrl+V to paste a copied setup", "add": "Add", "setup_n": "Impulse setup {n}", "no_location": "That has no \"player location\" line", "max_setups": "30 setups is the most", "empty_slot": "Empty: the next one you add goes here", "clash_title": "These two can't both be on", "clash": "{a} isn't compatible with {b}: they change the same part of the game. Turn one of them off.", "turn_off": "Turn off {name}", "close_first": "Close Rocket League first", "none_published": "Nothing published yet.", "lock_title": "PATCHING ROCKET LEAGUE", "lock_text": "PLEASE DON'T START ROCKET LEAGUE", "player": "Car", "ball": "Ball", "location": "Position", "velocity": "Speed", "rotation": "Rotation", "angularvelocity": "Spin", "name": "Name", "remove": "Remove setup", "install": "Install", "update": "Update", "is_installed": "Installed", "installed_one": "{name} installed. Turn it on under Installed.", "by_id": "Plugin ID", "reset": "Reset settings", "press_key": "Press a key…", "move": "Move on screen", "whats_new": "New in {version}: {changes}"};
const tp = (key, values = {}) => t(`plugins.${key}`, PLUGIN_ENGLISH[key] ?? key).replace(/\{(\w+)\}/g, (m, k) => values[k] ?? m);

// Says whether what is switched on is really in the game.
function renderPluginState() {
    const box = document.getElementById('plugins-state');
    if (!box) return;
    const on = PluginHost.enabled();
    const active = installedPlugins.filter(p => !p.error && on.has(p.id)).length;
    const [kind, title, detail] = pluginsCompiling ? ['busy', tp('compiling'), tp('dont_start')]
        : pluginsPending ? ['waiting', tp('not_yet'), tp('not_yet_desc')]
        : pluginsLocked ? ['locked', tp('running'), tp('running_desc')]
        : ['ready', tp(active ? 'up_to_date' : 'nothing_on'), tp('count_on', { on: active, all: installedPlugins.length })];
    box.dataset.kind = kind;
    box.hidden = !installedPlugins.length;
    box.innerHTML = `<i aria-hidden="true"></i><div><strong>${title}</strong><span>${escHtml(detail)}</span></div>`;
}

const PLUGIN_ICONS = {
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
};

// The plugin picked in the Plugins sidebar; empty shows them all.
let pluginSelected = '';

// Two letters stand in for a plugin's picture.
const pluginTile = name => `<b class="plugin-tile" aria-hidden="true">${escHtml(String(name).split(/\s+/).filter(Boolean).slice(0, 2).map(w => w[0]).join('').toUpperCase())}</b>`;

function renderPluginSide() {
    const list = document.getElementById('plugin-side-list');
    if (!list) return;
    const on = PluginHost.enabled();
    list.innerHTML = installedPlugins.map(p => `<button type="button" data-pick="${escHtml(p.id)}" class="${p.id === pluginSelected ? 'is-picked' : ''}${on.has(p.id) && !p.error ? ' is-on' : ''}">${pluginTile(p.name)}<span>${escHtml(p.name)}</span></button>`).join('');
    document.querySelector('.plugin-side')?.classList.toggle('has-pick', !!pluginSelected);
}

function pickPlugin(id) {
    pluginSelected = id;
    renderInstalledPlugins();
}

document.getElementById('plugin-side-list')?.addEventListener('click', event => {
    const pick = event.target.closest('[data-pick]');
    if (!pick) return;
    document.querySelector('[data-subtab="plugins-installed-pane"]').click();
    pickPlugin(pick.dataset.pick);
});
document.querySelector('[data-subtab="plugins-installed-pane"]')?.addEventListener('click', event => {
    if (event.isTrusted) pickPlugin('');
});
document.querySelector('[data-subtab="plugins-browse-pane"]')?.addEventListener('click', () => pickPlugin(''));

function setSidebar(collapsed) {
    document.body.classList.toggle('sidebar-collapsed', collapsed);
    document.getElementById('sidebar-toggle')?.setAttribute('aria-expanded', String(!collapsed));
    // The icon rail has no labels, so each icon names itself on hover.
    document.querySelectorAll('.sidebar .nav-item').forEach(item => {
        item.title = collapsed ? item.querySelector('span')?.textContent || '' : '';
    });
    localStorage.setItem('vrl.sidebarCollapsed', collapsed ? '1' : '');
}
setSidebar(!!localStorage.getItem('vrl.sidebarCollapsed'));
document.getElementById('sidebar-toggle')?.addEventListener('click', () => setSidebar(!document.body.classList.contains('sidebar-collapsed')));

function renderInstalledPlugins(problem) {
    const box = document.getElementById('plugins-installed-list');
    const on = PluginHost.enabled();
    const icon = (i, kind, label) => `<button type="button" class="plugin-icon" data-plugin="${i}" data-${kind} aria-label="${escHtml(label)}" title="${tp(kind === 'info' ? 'about' : 'settings')}"><svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">${PLUGIN_ICONS[kind]}</svg></button>`;
    if (!installedPlugins.some(p => p.id === pluginSelected)) pluginSelected = '';
    renderPluginSide();
    box.innerHTML = installedPlugins.length ? installedPlugins.map((p, i) => {
        if (pluginSelected && p.id !== pluginSelected) return '';
        const state = PluginHost.state(p.id);
        const notes = [...(p.changes || []), ...p.needs.map(n => tp('needs', { name: n })), state?.status].filter(Boolean);
        const buttons = (state?.buttons || []).map(b => `<button type="button" class="action-btn action-btn-secondary" data-plugin="${i}" data-button="${Number(b.id)}">${escHtml(b.label)}</button>`).join('');
        return `<div class="plugin-row${on.has(p.id) && !p.error ? ' is-on' : ''}${p.error ? ' is-broken' : ''}">
            ${pluginTile(p.name)}
            <div class="plugin-text">
                <h3>${escHtml(p.name)} <small>${escHtml(p.version)}</small></h3>
                <p>${escHtml(p.error || p.description || tp('no_description'))}</p>
                ${notes.length ? `<ul>${notes.map(n => `<li>${escHtml(n)}</li>`).join('')}</ul>` : ''}
            </div>
            <div class="plugin-actions">${buttons}${pluginSelected ? '' : `<button type="button" class="action-btn action-btn-secondary" data-plugin="${i}" data-uninstall>${tp('uninstall')}</button>`}${icon(i, 'info', `${tp('about')}: ${p.name}`)}
                <input type="checkbox" role="switch" class="plugin-check" data-plugin="${i}" data-toggle aria-label="${escHtml(tp('turn_on', { name: p.name }))}" ${on.has(p.id) ? 'checked' : ''} ${p.error || pluginsLocked ? 'disabled' : ''}></div></div>`;
    }).join('') : `<div class="backup-empty">${escHtml(problem || tp('none'))}</div>`;
    renderPluginState();
    renderPluginPage();
}

async function loadPlugins() {
    let problem = '';
    try { installedPlugins = await window.__TAURI__.core.invoke('plugins_installed') || []; }
    catch (e) { installedPlugins = []; problem = formatError(e); }
    renderInstalledPlugins(problem);
    await checkPluginsLock();
    await syncPlugins();
    await compileGamePlugins();
}

// Plugins that change the game are compiled into its files on this PC.
// Covers the whole window until the compile ends. Escape cannot close it.
function lockWhileCompiling(on) {
    let lock = document.getElementById('compile-lock');
    if (!lock) {
        lock = document.createElement('dialog');
        lock.id = 'compile-lock';
        lock.innerHTML = '<div tabindex="-1" autofocus><h1></h1><p></p></div>';
        lock.addEventListener('cancel', event => event.preventDefault());
        lock.addEventListener('keydown', event => event.preventDefault());
        lock.addEventListener('close', () => { if (pluginsCompiling) lock.showModal(); });
        document.body.appendChild(lock);
    }
    lock.querySelector('h1').textContent = tp('lock_title');
    lock.querySelector('p').textContent = tp('lock_text');
    if (on && !lock.open) lock.showModal();
    if (!on && lock.open) lock.close();
}

// One block per setup: an optional name line, then its `player …` and `ball …` lines.
function splitSetups(text) {
    const blocks = [];
    let block = [], located = false;
    for (const line of String(text ?? '').replace(/;/g, ';\n').split('\n').map(l => l.trim()).filter(Boolean)) {
        const field = /^(player|ball) /i.test(line), start = /^player location/i.test(line);
        if (located && (!field || start)) { blocks.push(block); block = []; located = false; }
        block.push(line);
        located ||= start;
    }
    if (located) blocks.push(block);
    return blocks.map(b => b.join('\n'));
}

const SETUP_FIELDS = ['location', 'velocity', 'rotation', 'angularvelocity'];

// A pasted setup block as { name, values }: values[player|ball][field] = [x, y, z].
function readSetup(block) {
    if (/^player location empty/im.test(block)) return { name: '', empty: true, values: [0, 1].map(() => SETUP_FIELDS.map(() => [0, 0, 0])) };
    const lines = block.split('\n');
    const name = /^(player|ball) /i.test(lines[0]) ? '' : lines[0];
    const values = [0, 1].map(() => SETUP_FIELDS.map(() => [0, 0, 0]));
    for (const part of block.toLowerCase().split(/[;\n]/)) {
        const [, who, field, rest] = /^\s*(player|ball)\s+(\w+)\s+(.*)$/.exec(part) || [];
        const at = SETUP_FIELDS.indexOf(field);
        if (at < 0) continue;
        rest.split(/[\s,]+/).map(Number).filter(Number.isFinite).slice(0, 3).forEach((n, i) => { values[who === 'ball' ? 1 : 0][at][i] = n; });
    }
    return { name, values };
}

// A removed live setup keeps its place, so the other setups keep their keys.
const writeSetup = ({ name, values, empty }) => empty ? 'player location empty;' : [name.replace(/[\n;]/g, ' ').trim(), ...['player', 'ball'].flatMap((who, w) =>
    SETUP_FIELDS.map((field, f) => `${who} ${field} ${values[w][f].join(' ')};`))].filter(Boolean).join('\n');

function setupCard(setup, i, open) {
    if (setup.empty) return `<details class="setup-card" data-setup="${i}"><summary><b>${i + 1}</b><span>${tp('empty_slot')}</span></summary></details>`;
    const table = (who, w) => `<fieldset><legend>${tp(who)}</legend>
        <span></span><span>X</span><span>Y</span><span>Z</span>
        ${SETUP_FIELDS.map((field, f) => `<span>${tp(field)}</span>${setup.values[w][f].map((n, a) =>
            `<input type="number" step="any" data-at="${w},${f},${a}" value="${Number(n)}" aria-label="${tp(who)} ${tp(field)} ${'XYZ'[a]}">`).join('')}`).join('')}
    </fieldset>`;
    return `<details class="setup-card" data-setup="${i}" ${open ? 'open' : ''}>
        <summary><b>${i + 1}</b><span>${escHtml(setup.name || tp('setup_n', { n: i + 1 }))}</span></summary>
        <div class="setup-body">
            <label class="setup-name"><span>${tp('name')}</span><input type="text" maxlength="60" data-name value="${escHtml(setup.name)}"></label>
            <div class="setup-tables">${table('player', 0)}${table('ball', 1)}</div>
            <button type="button" class="setup-remove" data-remove="${i}">${tp('remove')}</button>
        </div></details>`;
}

// Stores new values and brings the game up to date.
// A setting with `show_if` is there only while the others have those values.
function showPluginOptions(plugin, page) {
    const values = PluginHost.values(plugin);
    for (const option of plugin.options || []) {
        const section = page.querySelector(`[data-option="${CSS.escape(option.id)}"]`);
        if (section) section.hidden = !Object.entries(option.show_if || {}).every(([id, wanted]) => [wanted].flat().includes(values[id]));
    }
}

// The name plugins see in velocity.input, from a key or mouse event.
function pluginKeyName(event) {
    if (event.type === 'mousedown') return ['MOUSE1', 'MOUSE3', 'MOUSE2', 'MOUSE4', 'MOUSE5'][event.button] || '';
    const code = event.code;
    const plain = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-2])))$/.exec(code);
    if (plain) return plain[1] || plain[2] || plain[3];
    const named = { Space: 'SPACE', ShiftLeft: 'SHIFT', ShiftRight: 'SHIFT', ControlLeft: 'CTRL', ControlRight: 'CTRL', AltLeft: 'ALT', AltRight: 'ALT', Tab: 'TAB', CapsLock: 'CAPS', Enter: 'ENTER', ArrowUp: 'UP', ArrowDown: 'DOWN', ArrowLeft: 'LEFT', ArrowRight: 'RIGHT' };
    return named[code] || '';
}

function renderOption(section, plugin, option, value) {
    const label = escHtml(option.label || option.id), choices = option.choices || [], type = option.type;
    const name = escHtml(`${plugin.id}.${option.id}`);
    const limits = ['min', 'max', 'step'].map(k => option[k] == null ? '' : `${k}="${Number(option[k])}"`).join(' ');
    const boxes = (kind, chosen) => `<span class="plugin-pills" role="group" aria-label="${label}">${choices.map(choice => `<label><input type="${kind}" name="${name}" value="${escHtml(choice)}" ${chosen(choice) ? 'checked' : ''}><span>${escHtml(choice)}</span></label>`).join('')}</span>`;
    // A few choices are shown side by side; a long list stays a dropdown.
    const pills = type === 'multiselect' || (type === 'select' && choices.length <= 6);
    const control = type === 'toggle' ? `<input type="checkbox" role="switch" class="plugin-check" ${value ? 'checked' : ''}>`
        : type === 'multiselect' ? boxes('checkbox', choice => [value].flat().includes(choice))
        : pills ? boxes('radio', choice => choice === value)
        : type === 'select' ? `<select>${choices.map(choice => `<option ${choice === value ? 'selected' : ''}>${escHtml(choice)}</option>`).join('')}</select>`
        : type === 'color' ? `<input type="color" aria-label="${label}" value="${escHtml(/^#[0-9a-f]{6}$/i.test(value) ? value : '#ffffff')}">`
        : type === 'slider' ? `<span class="plugin-slider"><input type="range" ${limits} value="${Number(value) || 0}"><output></output></span>`
        : type === 'position' ? `<button type="button" class="action-btn action-btn-secondary" data-move>${tp('move')}</button>`
        : type === 'key' ? `<button type="button" class="action-btn action-btn-secondary" data-key>${escHtml(value || tp('not_set'))}</button>`
        : `<input type="${type === 'number' ? 'number' : 'text'}" ${type === 'number' ? `step="any" ${limits}` : ''} maxlength="200" value="${escHtml(String(value ?? ''))}">`;
    const row = pills || ['color', 'key', 'position'].includes(type) ? 'div' : 'label';
    section.innerHTML = `<${row} class="plugin-option"><span>${label}</span>${control}</${row}>${option.description ? `<p class="plugin-help">${escHtml(option.description)}</p>` : ''}`;
    const store = next => {
        savePluginValues(plugin, { ...PluginHost.values(plugin), [option.id]: next });
        showPluginOptions(plugin, section.parentElement);
    };
    const range = section.querySelector('input[type="range"]');
    if (range) {
        const shown = () => { section.querySelector('output').textContent = range.value; };
        range.addEventListener('input', shown);
        shown();
    }
    section.addEventListener('change', event => {
        const el = event.target;
        if (type === 'multiselect') return store([...section.querySelectorAll('input:checked')].map(box => box.value));
        if (type === 'toggle') return store(el.checked);
        if (type === 'number' || type === 'slider') {
            const held = Math.min(option.max ?? Infinity, Math.max(option.min ?? -Infinity, Number(el.value) || 0));
            el.value = held;
            return store(held);
        }
        store(el.value);
    });
    section.querySelector('[data-move]')?.addEventListener('click', () => openMoveHud(plugin.id));
    const button = section.querySelector('[data-key]');
    button?.addEventListener('click', () => {
        button.textContent = tp('press_key');
        const heard = event => {
            event.preventDefault();
            event.stopPropagation();
            const cleared = ['Backspace', 'Delete'].includes(event.code), cancel = event.code === 'Escape';
            const key = pluginKeyName(event);
            if (!key && !cleared && !cancel) return;
            removeEventListener('keydown', heard, true);
            removeEventListener('mousedown', heard, true);
            const next = cancel ? PluginHost.values(plugin)[option.id] : key;
            button.textContent = next || tp('not_set');
            if (!cancel) store(next);
        };
        // Added after this click, so the click itself is not taken as the key.
        setTimeout(() => { addEventListener('keydown', heard, true); addEventListener('mousedown', heard, true); });
    });
}

function savePluginValues(plugin, next) {
    const before = PluginHost.values(plugin);
    if (JSON.stringify(next) === JSON.stringify(before)) return;
    PluginHost.setOptions(plugin.id, next);
    PluginHost.stop(plugin.id); // its script starts again with the new values
    syncPlugins();
    if (compiledShape(plugin, next) !== compiledShape(plugin, before)) compileGamePlugins();
}

// Set while a page with setups is open: pasting a copied setup anywhere on it adds it.
let pasteSetups = null;
document.addEventListener('paste', event => {
    const text = event.clipboardData?.getData('text') || '';
    if (!pasteSetups || !document.getElementById('plugin-page')?.offsetParent || !/^\s*player location/im.test(text)) return;
    event.preventDefault();
    pasteSetups(text);
});

// The picked plugin's own page: its options, then what it is.
// Kept apart from the list so redraws there never close a card or steal typing.
let pageShown = '';
function renderPluginPage(force) {
    const page = document.getElementById('plugin-page');
    if (!page) return;
    const plugin = installedPlugins.find(p => p.id === pluginSelected);
    const key = plugin ? `${plugin.id}|${currentLanguage}` : '';
    if (!force && key === pageShown) return;
    const open = new Set([...page.querySelectorAll('.setup-card[open]')].map(d => d.dataset.setup));
    pageShown = key;
    page.innerHTML = '';
    pasteSetups = null;
    if (!plugin) return;
    const values = PluginHost.values(plugin);
    if (plugin.page) {
        const box = document.createElement('section');
        box.className = 'plugin-section';
        page.append(box);
        Promise.all([window.__TAURI__.core.invoke('plugins_html', { id: plugin.id, which: 'page' }), window.__TAURI__.core.invoke('plugins_elements', { id: plugin.id })])
            .then(([html, elements]) => { if (box.isConnected && html) PluginHost.mount(plugin, box, html, elements); })
            .catch(e => { box.textContent = formatError(e); });
    }
    let heading = '';
    for (const option of plugin.options || []) {
        const value = values[option.id], label = escHtml(option.label || option.id);
        const section = document.createElement('section');
        section.className = 'plugin-section';
        if (option.type === 'setups') {
            const setups = splitSetups(value).map(readSetup);
            const store = list => savePluginValues(plugin, { ...PluginHost.values(plugin), [option.id]: list.map(writeSetup).join('\n\n') });
            section.innerHTML = `<header><h3>${label}</h3><small>${setups.filter(s => !s.empty).length} / 30</small></header>
                <div class="setup-cards">${setups.map((setup, i) => setupCard(setup, i, open.has(String(i)))).join('')}</div>
                <div class="setup-add"><textarea rows="2" spellcheck="false" placeholder="${tp('paste')}"></textarea>
                <button type="button" class="action-btn action-btn-secondary" data-add>${tp('add')}</button></div>`;
            section.addEventListener('change', event => {
                const card = event.target.closest('.setup-card');
                if (!card) return;
                const setup = setups[Number(card.dataset.setup)];
                if (event.target.matches('[data-name]')) {
                    setup.name = event.target.value;
                    card.querySelector('summary span').textContent = setup.name || tp('setup_n', { n: Number(card.dataset.setup) + 1 });
                } else {
                    const [w, f, a] = event.target.dataset.at.split(',').map(Number);
                    setup.values[w][f][a] = Number(event.target.value) || 0;
                }
                store(setups);
                showToast(tp('saved_live'), 'success');
            });
            section.addEventListener('click', event => {
                const remove = event.target.closest('[data-remove]');
                if (remove) {
                    const at = Number(remove.dataset.remove);
                    const left = option.live ? setups.map((s, i) => i === at ? { ...s, empty: true } : s) : setups.filter((_, i) => i !== at);
                    while (left.at(-1)?.empty) left.pop(); // nothing after it to keep in place
                    store(left);
                    return renderPluginPage(true);
                }
                if (event.target.closest('[data-add]')) add(section.querySelector('textarea').value);
            });
            const add = text => {
                const added = splitSetups(text).map(readSetup);
                if (!added.length) return showToast(tp('no_location'), 'error');
                const next = [...setups];
                for (const setup of added) { // empty slots are filled first
                    const free = next.findIndex(s => s.empty);
                    if (free < 0) next.push(setup); else next[free] = setup;
                }
                if (next.length > 30) return showToast(tp('max_setups'), 'error');
                store(next);
                renderPluginPage(true);
            };
            pasteSetups = add;
        } else {
            renderOption(section, plugin, option, value);
        }
        if (option.section && option.section !== heading) page.insertAdjacentHTML('beforeend', `<h3 class="plugin-heading">${escHtml(option.section)}</h3>`);
        heading = option.section;
        section.dataset.option = option.id;
        page.appendChild(section);
    }
    // Back to what the author chose. Pasted setups are the player's own, so they stay.
    const resettable = (plugin.options || []).filter(o => o.type !== 'setups');
    if (resettable.length) {
        const reset = document.createElement('button');
        reset.type = 'button';
        reset.className = 'action-btn action-btn-secondary plugin-reset';
        reset.textContent = tp('reset');
        reset.addEventListener('click', () => {
            const next = { ...PluginHost.values(plugin) };
            for (const o of resettable) next[o.id] = o.default ?? null;
            savePluginValues(plugin, next);
            renderPluginPage(true);
        });
        page.append(reset);
    }
    showPluginOptions(plugin, page);
    window.vrlColorPickers?.();
    page.insertAdjacentHTML('beforeend', `<section class="plugin-section"><header><h3>${tp('about')}</h3></header>${pluginFacts(plugin)}</section>`);
    showVerified(plugin, page);
}

// Switches it off, deletes its folder and takes its code back out of the game.
async function uninstallPlugin(plugin) {
    // Its code can't come out of the game files while the game is running.
    if (plugin.code && PluginHost.enabled().has(plugin.id) && await checkPluginsLock()) return showToast(tp('close_game_first'), 'error');
    if (!await appDialog({ title: plugin.name, message: tp('uninstall_confirm', { name: plugin.name }), okLabel: tp('uninstall') })) return;
    PluginHost.setEnabled(installedPlugins, plugin.id, false);
    PluginHost.stop(plugin.id);
    try { await window.__TAURI__.core.invoke('plugins_uninstall', { id: plugin.id }); }
    catch (e) { return showToast(formatError(e), 'error'); }
    pluginSelected = '';
    await loadPlugins();
    syncPlugins();
    await compileGamePlugins();
}

// Version, what it changes and needs, and whether it was reviewed.
function pluginFacts(plugin) {
    const row = (name, value) => `<dt>${name}</dt><dd>${escHtml(value)}</dd>`;
    return `<div class="plugin-status">${tp('checking')}</div>
        <dl>${row(tp('version'), plugin.version || tp('not_set'))}${row(tp('changes'), (plugin.changes || []).join(', ') || tp('nothing'))}${row(tp('requires'), plugin.needs.join(', ') || tp('nothing'))}${row(tp('folder'), plugin.id)}</dl>`;
}

function showVerified(plugin, box) {
    const status = (title, why, yes) => {
        const line = box.querySelector('.plugin-status');
        if (!line) return;
        line.innerHTML = `<b>${title}</b><span>${why}</span>`;
        line.classList.toggle('is-verified', !!yes);
    };
    window.__TAURI__.core.invoke('plugins_verified', { id: plugin.id })
        .then(yes => yes ? status(`✓ ${tp('verified')}`, tp('verified_desc'), true)
            : status(tp('not_verified'), tp('not_verified_desc')))
        .catch(() => status(tp('not_checked'), tp('no_market')));
}

// A window with a title bar, a scrolling body and a footer. Removed when closed.
function pluginDialog(plugin, title, body, footer) {
    document.getElementById('plugin-window')?.remove();
    const box = document.createElement('dialog');
    box.id = 'plugin-window';
    box.innerHTML = `<form method="dialog">
        <header><div><small>${title}</small><h2>${escHtml(plugin.name)}</h2></div><button value="close" class="plugin-x" aria-label="${tp('close')}">&times;</button></header>
        <div class="plugin-body">${body}</div>
        <footer>${footer}</footer></form>`;
    box.addEventListener('close', () => box.remove());
    document.body.appendChild(box);
    return box;
}

function showPluginInfo(plugin) {
    const box = pluginDialog(plugin, tp('about'),
        `<p>${escHtml(plugin.description || tp('no_description'))}</p>${pluginFacts(plugin)}`,
        `<button value="close" class="action-btn">${tp('close')}</button>`);
    box.showModal();
    showVerified(plugin, box);
}

function showPluginClash(first, second) {
    const pair = [first, second].map(id => installedPlugins.find(p => p.id === id) || { id, name: id });
    document.getElementById('plugin-window')?.remove();
    const box = document.createElement('dialog');
    box.id = 'plugin-window';
    box.innerHTML = `<form method="dialog">
        <header><h2>${tp('clash_title')}</h2><button value="" class="plugin-x" aria-label="${tp('close')}">&times;</button></header>
        <div class="plugin-body"><p>${tp('clash', { a: `<b>${escHtml(pair[0].name)}</b>`, b: `<b>${escHtml(pair[1].name)}</b>` })}</p></div>
        <footer>${pair.map(p => `<button value="${escHtml(p.id)}" class="action-btn action-btn-secondary">${tp('turn_off', { name: escHtml(p.name) })}</button>`).join('')}</footer></form>`;
    box.addEventListener('close', () => {
        box.remove();
        if (!pair.some(p => p.id === box.returnValue)) return;
        PluginHost.setEnabled(installedPlugins, box.returnValue, false);
        syncPlugins();
        renderInstalledPlugins();
        compileGamePlugins();
    });
    document.body.appendChild(box);
    box.showModal();
}

// Said only when a compile really starts: most checks find nothing to do.
window.__TAURI__?.event?.listen('plugins-compiling', () => {
    showToast(COMPILING, 'info');
    pluginsCompiling = true;
    lockWhileCompiling(true);
    renderInstalledPlugins();
});

// One at a time: two compiles would share the same working folder.
function compileGamePlugins() {
    pluginsQueue = pluginsQueue.then(compileNow);
    return pluginsQueue;
}

async function compileNow() {
    const on = PluginHost.enabled();
    const ids = installedPlugins.filter(p => p.code && !p.error && on.has(p.id)).map(p => p.id);
    try {
        const config = await window.__TAURI__.core.invoke('get_config');
        if (!config?.game_dir) return;
        const options = Object.fromEntries(installedPlugins.filter(p => ids.includes(p.id)).map(p => [p.id, PluginHost.values(p)]));
        const done = await window.__TAURI__.core.invoke('plugins_apply', { gameDir: config.game_dir, ids, options });
        pluginsPending = false;
        if (done) showToast(done, 'success');
    } catch (e) {
        pluginsPending = true;
        // The compiler stops when two plugins change the same thing.
        const clash = /^([\w-]+): .+ is already (?:changed|replaced) by ([\w-]+)$/.exec(String(e));
        if (clash) showPluginClash(clash[2], clash[1]);
        else showToast(formatError(e), 'error');
    }
    pluginsCompiling = false;
    lockWhileCompiling(false);
    renderInstalledPlugins();
}

document.getElementById('plugins-installed-list')?.addEventListener('click', async event => {
    const button = event.target.closest('[data-plugin]');
    const plugin = button && installedPlugins[Number(button.dataset.plugin)];
    if (!plugin) return;
    if (button.dataset.info !== undefined) return showPluginInfo(plugin);
    if (button.dataset.uninstall !== undefined) return uninstallPlugin(plugin);
    if (button.dataset.button) return PluginHost.click(plugin.id, Number(button.dataset.button));
    const turnOn = !PluginHost.enabled().has(plugin.id);
    // Ask again: the game may have started since the list was drawn.
    if (await checkPluginsLock()) {
        renderInstalledPlugins();
        return showToast(tp('close_first'), 'error');
    }
    PluginHost.setEnabled(installedPlugins, plugin.id, turnOn);
    syncPlugins();
    renderInstalledPlugins();
    compileGamePlugins();
});
PluginHost.onChange(() => renderInstalledPlugins());

let publishedPlugins = [];

// What can be installed, with what this PC already has.
function renderPublished() {
    const box = document.getElementById('plugins-published-list');
    if (!box) return;
    box.innerHTML = publishedPlugins.length ? publishedPlugins.map(p => {
        const mine = installedPlugins.find(i => i.id === p.id), version = p.versions?.[0]?.version || '';
        const label = !mine ? tp('install') : mine.version === version ? tp('is_installed') : tp('update');
        return `<div class="backup-item published-row"><div class="published-text"><strong>${escHtml(p.name)}</strong> <small>${escHtml(version)}</small>
            <div class="section-desc">${escHtml(p.summary || '')}</div>${mine && mine.version !== version && p.versions?.[0]?.changelog ? `<div class="section-desc published-changes">${escHtml(tp('whats_new', { version, changes: p.versions[0].changelog }))}</div>` : ''}<code>${escHtml(p.id)}</code></div>
            <button type="button" class="action-btn" data-install="${escHtml(p.id)}" ${mine && mine.version === version ? 'disabled' : ''}>${label}</button></div>`;
    }).join('') : `<div class="backup-empty">${tp('none_published')}</div>`;
}

// After any install, from here or from the website.
async function showInstalled(done) {
    await loadPlugins();
    renderPublished();
    showToast(escHtml(tp('installed_one', { name: done.name })), 'success');
}

async function installPlugin(id, button) {
    if (!id) return;
    if (button) button.disabled = true;
    try { await showInstalled(await window.__TAURI__.core.invoke('plugins_install', { id })); }
    catch (e) { showToast(escHtml(formatError(e)), 'error'); if (button) button.disabled = false; }
}

document.getElementById('plugins-published-list')?.addEventListener('click', event => {
    const button = event.target.closest('[data-install]');
    if (button) installPlugin(button.dataset.install, button);
});
document.getElementById('plugin-install-form')?.addEventListener('submit', async event => {
    event.preventDefault();
    const input = document.getElementById('plugin-install-id');
    await installPlugin(input.value.trim().toLowerCase(), event.submitter);
    if (event.submitter) event.submitter.disabled = false;
});
window.__TAURI__?.event?.listen('plugin-installed', async event => {
    document.querySelector('.nav-item[data-tab="docs-tab"]')?.click();
    document.querySelector('[data-subtab="plugins-installed-pane"]')?.click();
    await showInstalled(event.payload);
});

async function initPluginsTab() {
    await loadPlugins();
    const box = document.getElementById('plugins-published-list');
    try {
        publishedPlugins = (await window.__TAURI__.core.invoke('plugins_published')).plugins;
        renderPublished();
    } catch (e) { box.innerHTML = `<div class="backup-empty">${escHtml(formatError(e))}</div>`; }
}

// Plugins that are turned on start with the app.
loadPlugins();
document.getElementById('plugins-folder-btn')?.addEventListener('click', async () => {
    try { await window.__TAURI__.core.invoke('plugins_open_folder'); } catch (e) { showToast(formatError(e), 'error'); }
});
document.querySelectorAll('[data-plugin-link]').forEach(b => b.addEventListener('click', () => window.__TAURI__.core.invoke('plugin:shell|open', { path: b.dataset.pluginLink })));

async function importPresetsFile() {
    const status = document.getElementById('presets-file-status');
    const say = text => { status.textContent = text; status.hidden = false; };
    try {
        const path = await openDialog({ multiple: false, filters: [{ name: 'Presets', extensions: ['data', 'txt'] }] });
        if (!path) return;
        const count = await invoke('presets_file_pick', { path });
        say(`Ready: ${count} preset${count === 1 ? '' : 's'}. In the game, open Garage, go to the presets tab, press Import preset and choose File.`);
    } catch (e) {
        say(String(e));
    }
}

async function copyText(text) {

    try { await navigator.clipboard.writeText(text); return true; } catch {}
    try { await invoke('copy_to_clipboard', { text }); return true; } catch {}
    try {
        const ta = document.createElement('textarea');
        ta.value = text;
        ta.style.cssText = 'position:fixed;opacity:0;';
        document.body.appendChild(ta);
        ta.select();
        document.execCommand('copy');
        ta.remove();
        return true;
    } catch { return false; }
}

function closeShareDropdown() {
    document.querySelectorAll('.share-dropdown').forEach(d => d.remove());
}

async function sharePreset(p, anchorEl) {
    try {
        closeShareDropdown();
        const code = await invoke('export_preset_code', { id: p.id });
        const copied = await copyText(code);

        const dd = document.createElement('div');
        dd.className = 'share-dropdown';
        dd.style.cssText = 'position:fixed;z-index:1000;background:var(--bg-secondary,#1a1a1a);border:1px solid var(--border,#333);border-radius:8px;padding:10px 12px;box-shadow:0 8px 24px rgba(0,0,0,.5);max-width:min(420px, calc(100vw - 24px));width:min(420px, calc(100vw - 24px));box-sizing:border-box;left:0;top:0;';
        dd.innerHTML = `
            <div style="font-size:12px;font-weight:600;margin-bottom:6px;">${escHtml(p.name)} — code ${copied ? 'copied to clipboard' : 'not copied'}</div>
            <div style="font-size:11px;color:var(--text-secondary);margin-bottom:8px;">Paste it anywhere to share. It contains the swaps only — no personal info.</div>
            <button class="action-btn action-btn-secondary" id="share-copy-again" type="button" style="width:100%;">${copied ? 'Copy again' : 'Copy code'}</button>`;
        dd.querySelector('#share-copy-again')?.addEventListener('click', async () => {
            const ok = await copyText(code);
            showToast(ok ? 'Code copied.' : 'Copy failed — select and copy manually.', ok ? 'success' : 'error');
        });

        document.body.appendChild(dd);
        const anchor = anchorEl || dd.previousElementSibling;
        const ar = anchor?.getBoundingClientRect?.() || { left: 24, bottom: 80, top: 40 };
        dd.style.position = 'fixed';
        let left = Math.min(ar.left, window.innerWidth - 440);
        left = Math.max(12, left);
        let top = ar.bottom + 6;
        const ddH = dd.offsetHeight || 120;
        if (top + ddH > window.innerHeight - 12) {
            top = Math.max(12, ar.top - ddH - 6);
        }
        dd.style.left = `${left}px`;
        dd.style.top = `${top}px`;

        setTimeout(() => {
            const onOutside = (ev) => {
                if (!dd.contains(ev.target)) { closeShareDropdown(); document.removeEventListener('mousedown', onOutside); window.removeEventListener('scroll', onScroll, true); }
            };
            const onScroll = () => closeShareDropdown();
            document.addEventListener('mousedown', onOutside);
            window.addEventListener('scroll', onScroll, true);
        }, 0);
    } catch (e) {
        showToast(String(e), 'error');
    }
}

function appDialog({ title = 'VelocityRL', message = '', input = null, okLabel = 'OK', cancelLabel = 'Cancel', okOnly = false } = {}) {
    return new Promise(resolve => {
        const overlay = document.getElementById('app-dialog-overlay');
        if (!overlay) { resolve(input !== null ? (window.prompt(message) || '') : window.confirm(message)); return; }
        const titleEl = document.getElementById('app-dialog-title');
        const msgEl = document.getElementById('app-dialog-message');
        const inputGroup = document.getElementById('app-dialog-input-group');
        const inputEl = document.getElementById('app-dialog-input');
        const okBtn = document.getElementById('app-dialog-ok');
        const cancelBtn = document.getElementById('app-dialog-cancel');
        const closeBtn = document.getElementById('app-dialog-close');
        titleEl.textContent = title;
        msgEl.textContent = message;
        if (input !== null) {
            inputGroup.style.display = 'block';
            inputEl.value = input;
        } else {
            inputGroup.style.display = 'none';
            inputEl.value = '';
        }
        okBtn.textContent = okLabel;
        cancelBtn.textContent = cancelLabel;
        cancelBtn.style.display = okOnly ? 'none' : '';
        overlay.classList.add('active');
        const closeDialogWithValue = (value) => {
            overlay.classList.remove('active');
            cancelBtn.style.display = '';
            okBtn.onclick = cancelBtn.onclick = closeBtn.onclick = null;
            inputEl.onkeydown = overlay.onkeydown = null;
            resolve(value);
        };
        okBtn.onclick = () => closeDialogWithValue(input !== null ? inputEl.value.trim() : true);
        cancelBtn.onclick = () => closeDialogWithValue(input !== null ? null : false);
        closeBtn.onclick = () => closeDialogWithValue(input !== null ? null : false);
        inputEl.onkeydown = (e) => {
            if (e.key === 'Enter') { e.preventDefault(); closeDialogWithValue(inputEl.value.trim()); }
            if (e.key === 'Escape') { e.preventDefault(); closeDialogWithValue(null); }
        };
        overlay.onkeydown = (e) => {
            if (e.key === 'Escape') { e.preventDefault(); closeDialogWithValue(input !== null ? null : false); }
        };
        if (input !== null) setTimeout(() => { inputEl.focus(); inputEl.select(); }, 50);
    });
}

function askConfirm(message, title) {
    return appDialog({ title: title || 'Confirm', message, okLabel: 'OK', cancelLabel: 'Cancel' });
}

function threeWayDialog({ title = 'VelocityRL', message = '', okLabel = 'OK', extraLabel = 'Option', cancelLabel = 'Cancel' } = {}) {
    return new Promise(resolve => {
        const overlay = document.getElementById('app-dialog-overlay');
        if (!overlay) { resolve(null); return; }
        const titleEl = document.getElementById('app-dialog-title');
        const msgEl = document.getElementById('app-dialog-message');
        const inputGroup = document.getElementById('app-dialog-input-group');
        const okBtn = document.getElementById('app-dialog-ok');
        const cancelBtn = document.getElementById('app-dialog-cancel');
        const closeBtn = document.getElementById('app-dialog-close');
        titleEl.textContent = title;
        msgEl.textContent = message;
        inputGroup.style.display = 'none';
        okBtn.textContent = okLabel;
        cancelBtn.textContent = cancelLabel;

        cancelBtn.style.display = 'none';
        const extraBtn = document.createElement('button');
        extraBtn.className = 'action-btn action-btn-secondary';
        extraBtn.type = 'button';
        extraBtn.textContent = extraLabel;
        extraBtn.style.marginRight = 'auto';
        const btnRow = okBtn.parentElement;
        btnRow.insertBefore(extraBtn, okBtn);
        overlay.classList.add('active');
        const closeDialogWithValue = (value) => {
            overlay.classList.remove('active');
            okBtn.onclick = cancelBtn.onclick = closeBtn.onclick = extraBtn.onclick = null;
            extraBtn.remove();
            cancelBtn.style.display = '';
            resolve(value);
        };
        okBtn.onclick = () => closeDialogWithValue('ok');
        extraBtn.onclick = () => closeDialogWithValue('extra');
        cancelBtn.onclick = () => closeDialogWithValue(null);
        closeBtn.onclick = () => closeDialogWithValue(null);
    });
}

async function refreshSwapHistory() {
    const list = document.getElementById('preset-history-list');
    if (!list) return;
    try {
        const history = await invoke('get_swap_history');
        if (!history.length) {
            list.innerHTML = '<div class="backup-empty">Nothing here yet. Swap something and it shows up.</div>';
            return;
        }
        const kindText = {
            swap: 'Swapped',
            restore: 'Restored',
            preset_apply: 'Used preset',
            preset_save: 'Saved preset',
            map_install: 'Loaded map',
            map_restore: 'Restored map',
            random: 'Random car',
            reswap: 'Re-applied all swaps',
        };
        const formatTimestamp = (iso) => {
            try {
                const d = new Date(iso);
                const today = new Date().toDateString() === d.toDateString();
                const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
                return today ? time : `${d.toLocaleDateString([], { month: 'short', day: 'numeric' })} ${time}`;
            } catch { return ''; }
        };
        list.innerHTML = history.slice().reverse().map(h => {
            const what = (h.swaps || []).map(s => (s.owned_id === s.wanted_id ? `Spawned ${s.wanted_name}` : `${s.owned_name} is now ${s.wanted_name}`)).join(', ');
            const line = what || h.note || '';
            const action = kindText[h.kind] || h.kind;
            return `<div class="backup-item" style="display:flex;align-items:baseline;gap:10px;padding:8px 12px;font-size:13px;">
                <span style="color:var(--accent-blue);font-weight:600;white-space:nowrap;">${escHtml(action)}</span>
                <span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(line)}</span>
                <span style="color:var(--muted);white-space:nowrap;font-size:12px;">${escHtml(formatTimestamp(h.at))}</span>
            </div>`;
        }).join('');
    } catch (e) {
        list.innerHTML = `<div class="backup-empty">History unavailable: ${escHtml(String(e))}</div>`;
    }
}

const selectedCatalogItems = new Map();
let catalogCategory = 'All';

// More than this many total spawns (items + titles already spawned, plus the
// new batch) is prone to crashes.
const MASS_SPAWN_WARN_THRESHOLD = 1250;

let catalogTitleCategory = 'All';
let catalogSearchQuery = '';
let catalogRarity = 'All';
let catalogPaintId = 0;
let currentCatalogPage = 1;
const CATALOG_PAGE_SIZE = 48;
let catalogInitialized = false;

// The game's own colors (ProductQuality.getColorByQuality).
const RARITY_COLORS = {
    'Common': '#999999',
    'Uncommon': '#85ddff',
    'Rare': '#779cff',
    'Very Rare': '#9c78ff',
    'Import': '#ff4040',
    'Exotic': '#ffe757',
    'Black Market': '#ff00bf',
    'Limited': '#ff7e45',
    'Premium': '#7fffbb',
    'Legacy': '#999999',
    'BlackMarket': '#ff00bf',
};

function getRarityColor(quality) {
    if (!quality) return '#999999';
    return RARITY_COLORS[quality] || '#999999';
}

function updateCatalogPaintPreview() {
    const preview = document.getElementById('catalog-paint-preview');
    if (!preview) return;
    if (catalogPaintId === 'all') {
        preview.style.background = 'conic-gradient(from 0deg, #ff0055, #ffaa00, #00ff66, #00bbff, #bb00ff, #ff0055)';
        preview.style.borderColor = 'rgba(255, 255, 255, 0.7)';
    } else {
        const bg = (typeof PAINT_SWATCH_COLORS !== 'undefined' && PAINT_SWATCH_COLORS[catalogPaintId]) ? PAINT_SWATCH_COLORS[catalogPaintId] : '#555';
        preview.style.background = bg;
        preview.style.borderColor = 'rgba(255, 255, 255, 0.4)';
    }
}

function updateCatalogSelectionUi() {
    document.dispatchEvent(new Event('catalog-selection'));
    const count = selectedCatalogItems.size;
    const countEl = document.getElementById('catalog-selection-count');
    const spawnBtn = document.getElementById('catalog-spawn-btn');
    const spawnText = document.getElementById('catalog-spawn-btn-text');
    const clearBtn = document.getElementById('catalog-clear-sel-btn');

    const spawnBaseLabel = typeof t === 'function' ? t('swapper.spawn_selected', 'Spawn Selected') : 'Spawn Selected';
    if (countEl) {
        if (count === 0) {
            countEl.textContent = '0 items selected';
        } else if (count === 1) {
            const onlyEntry = selectedCatalogItems.values().next().value;
            const pId = onlyEntry.paint_id;
            let paintSuffix = '';
            if (pId === 'all') {
                paintSuffix = ' (All Paints)';
            } else if (pId > 0) {
                const pLabel = typeof paintLabel === 'function' ? paintLabel(pId) : `Paint ${pId}`;
                paintSuffix = ` (${pLabel})`;
            }
            countEl.textContent = `1 item selected: ${onlyEntry.product || 'Item'}${paintSuffix} [Qty: 1]`;
        } else {
            // Check if all selected items are the same product (e.g. multiple paint variants or same item)
            const entries = Array.from(selectedCatalogItems.values());
            const firstNumericId = entries[0].numericId || entries[0].id;
            const sameProduct = entries.every(e => (e.numericId || e.id) === firstNumericId);

            if (sameProduct) {
                const prodName = entries[0].product || 'Item';
                const paintNames = entries.map(e => {
                    const p = e.paint_id;
                    if (p === 'all') return 'All Paints';
                    if (p > 0) return typeof paintLabel === 'function' ? paintLabel(p) : `Paint ${p}`;
                    return 'Default';
                });
                countEl.textContent = `${prodName} [Qty: ${entries.length}] - ${paintNames.join(', ')}`;
            } else {
                // Group by product name to show quantity and paints per distinct item
                const byProduct = new Map();
                for (const e of entries) {
                    const pName = e.product || 'Item';
                    if (!byProduct.has(pName)) {
                        byProduct.set(pName, []);
                    }
                    const p = e.paint_id;
                    const pStr = p === 'all' ? 'All Paints' : (p > 0 ? (typeof paintLabel === 'function' ? paintLabel(p) : `Paint ${p}`) : 'Default');
                    byProduct.get(pName).push(pStr);
                }

                if (byProduct.size <= 3) {
                    const parts = [];
                    for (const [pName, paints] of byProduct.entries()) {
                        parts.push(`${pName} [Qty: ${paints.length}] (${paints.join(', ')})`);
                    }
                    countEl.textContent = parts.join(' | ');
                } else {
                    countEl.textContent = `${count} items selected across ${byProduct.size} categories [Qty: ${count}]`;
                }
            }
        }
    }
    if (spawnText) spawnText.textContent = count > 0 ? `${spawnBaseLabel} (${count})` : spawnBaseLabel;
    if (spawnBtn) spawnBtn.disabled = (count === 0);
    if (clearBtn) clearBtn.style.display = count > 0 ? 'inline-block' : 'none';
}

function getFilteredCatalogItems() {
    if (!items || !items.length) return [];
    let list = items.filter(Boolean);

    // Filter by Category / Slot
    if (catalogCategory && catalogCategory !== 'All') {
        if (catalogCategory === 'Player Title') {
            const catalogTitles = (typeof titlesDb !== 'undefined' && titlesDb && Array.isArray(titlesDb.titles)) ? titlesDb.titles : [];
            let mappedTitles = catalogTitles.map(t => (typeof getTitleAsItem === 'function' ? getTitleAsItem(t) : t)).filter(Boolean);
            if (catalogTitleCategory && catalogTitleCategory !== 'All') {
                mappedTitles = mappedTitles.filter(t => {
                    const cat = (t.titleCategory || '').toLowerCase();
                    if (catalogTitleCategory === 'Champion') return cat.includes('champion') || cat.includes('rlcs') || cat.includes('toprank');
                    if (catalogTitleCategory === 'AutoTour') return cat.includes('autotour') || cat.includes('supersonic');
                    if (catalogTitleCategory === 'Developer') return cat.includes('developer') || cat.includes('helper') || cat.includes('mod');
                    if (catalogTitleCategory === 'Community') return cat.includes('community') || cat.includes('creator') || cat.includes('spotlight');
                    if (catalogTitleCategory === 'Special') return cat.includes('aura') || cat.includes('world_cup') || cat.includes('rivalry') || cat.includes('szn');
                    if (catalogTitleCategory === 'Standard') return !cat || cat.includes('standard') || cat.includes('threshold');
                    return cat.includes(catalogTitleCategory.toLowerCase());
                });
            }
            list = mappedTitles;
        } else {
            list = list.filter(i => {
                const s = (i?.slot || i?.Slot || '');
                return s.toLowerCase() === catalogCategory.toLowerCase();
            });
        }
    } else {
        const catalogTitles = (typeof titlesDb !== 'undefined' && titlesDb && Array.isArray(titlesDb.titles)) ? titlesDb.titles : [];
        if (catalogTitles.length > 0) {
            const mappedTitles = catalogTitles.map(t => (typeof getTitleAsItem === 'function' ? getTitleAsItem(t) : t)).filter(Boolean);
            const nameOf = (i) => String(i?.product || i?.Product || '').toLowerCase();
            list = [...list.filter(i => (i?.slot || i?.Slot) !== 'Player Title'), ...mappedTitles]
                .sort((a, b) => nameOf(a).localeCompare(nameOf(b)));
        }
    }

    // Filter by Rarity
    if (catalogRarity && catalogRarity !== 'All') {
        list = list.filter(i => {
            const q = (i?.quality || i?.Quality || 'Common');
            if (catalogRarity === 'Black Market') {
                return q === 'Black Market' || q === 'BlackMarket';
            }
            return q.toLowerCase() === catalogRarity.toLowerCase();
        });
    }

    // Filter by Search Query
    if (catalogSearchQuery) {
        const q = catalogSearchQuery.toLowerCase().trim();
        list = list.filter(i => {
            const name = (i?.product || i?.Product || '').toLowerCase();
            const slot = (i?.slot || i?.Slot || '').toLowerCase();
            const label = (i?.LongLabel || i?.long_label || '').toLowerCase();
            const pkg = (i?.asset_package || i?.AssetPackage || '').toLowerCase();
            const path = (i?.asset_path || i?.AssetPath || '').toLowerCase();
            const id = String(i?.id !== undefined ? i?.id : (i?.ID !== undefined ? i?.ID : ''));
            const isFDev = (id === '12968' || pkg === 'boost_alphadevreward');
            if (isFDev && (q.includes('fdev') || 'fdev'.includes(q) || q.includes('dev boost') || q.includes('alpha dev') || q.includes('the boost'))) {
                return true;
            }
            const tText = (i?.titleText || '').toLowerCase();
            const tId = (i?.titleId || '').toLowerCase();
            return name.includes(q) || slot.includes(q) || label.includes(q) || pkg.includes(q) || path.includes(q) || id === q || tText.includes(q) || tId.includes(q);
        });
    }

    return list;
}

// Session Image Cache: caches and pre-decodes images in memory so they never reload on tab swaps
const imageSessionCache = new Map();
const imagePreloadPromises = new Map();

function getCachedImageSrc(url) {
    if (!url) return '';
    return imageSessionCache.get(url) || url;
}

function preloadImage(url) {
    if (!url) return Promise.resolve('');
    if (imageSessionCache.has(url)) return Promise.resolve(imageSessionCache.get(url));
    if (imagePreloadPromises.has(url)) return imagePreloadPromises.get(url);

    const promise = new Promise((resolve) => {
        const img = new Image();
        img.onload = () => {
            imageSessionCache.set(url, url);
            if (img.decode) {
                img.decode().catch(() => {}).finally(() => resolve(url));
            } else {
                resolve(url);
            }
        };
        img.onerror = () => {
            const fallback = 'https://raw.githubusercontent.com/itemchanger/assets/main/assets/' + url.split('/').pop().replace('_t.png', '.png');
            const fallbackImg = new Image();
            fallbackImg.onload = () => {
                imageSessionCache.set(url, fallback);
                if (fallbackImg.decode) {
                    fallbackImg.decode().catch(() => {}).finally(() => resolve(fallback));
                } else {
                    resolve(fallback);
                }
            };
            fallbackImg.onerror = () => {
                imageSessionCache.set(url, url);
                resolve(url);
            };
            fallbackImg.src = fallback;
        };
        img.src = url;
    });

    imagePreloadPromises.set(url, promise);
    return promise;
}

async function preloadCatalogImages(itemsList, count = 120) {
    if (!Array.isArray(itemsList) || !itemsList.length) return;
    const urls = [];
    for (let i = 0; i < itemsList.length && urls.length < count; i++) {
        const u = itemsList[i]?.image_url || itemsList[i]?.src;
        if (u && !imageSessionCache.has(u)) {
            urls.push(u);
        }
    }
    const batchSize = 16;
    for (let i = 0; i < urls.length; i += batchSize) {
        const batch = urls.slice(i, i + batchSize);
        await Promise.allSettled(batch.map(preloadImage));
    }

    setTimeout(() => {
        const remainingUrls = [];
        for (let i = count; i < Math.min(itemsList.length, 600); i++) {
            const u = itemsList[i]?.image_url || itemsList[i]?.src;
            if (u && !imageSessionCache.has(u)) remainingUrls.push(u);
        }
        let rIdx = 0;
        function pumpBackground() {
            if (rIdx >= remainingUrls.length) return;
            const slice = remainingUrls.slice(rIdx, rIdx + 12);
            rIdx += 12;
            Promise.allSettled(slice.map(preloadImage)).then(() => {
                setTimeout(pumpBackground, 60);
            });
        }
        pumpBackground();
    }, 100);
}

function renderCatalogGridPage() {
    const grid = document.getElementById('catalog-grid');
    const countInfo = document.getElementById('catalog-count-info');
    const paginationControls = document.getElementById('catalog-pagination-controls');
    if (!grid) return;

    if (!items || !items.length) {
        grid.innerHTML = `
            <div class="catalog-loading">
                <div class="loading-spinner"></div>
                <span>Loading items database...</span>
            </div>`;
        return;
    }

    const filtered = getFilteredCatalogItems();
    const total = filtered.length;
    const totalPages = Math.max(1, Math.ceil(total / CATALOG_PAGE_SIZE));

    if (currentCatalogPage > totalPages) currentCatalogPage = totalPages;
    if (currentCatalogPage < 1) currentCatalogPage = 1;

    const startIdx = (currentCatalogPage - 1) * CATALOG_PAGE_SIZE;
    const endIdx = Math.min(startIdx + CATALOG_PAGE_SIZE, total);
    const pageItems = filtered.slice(startIdx, endIdx);

    if (countInfo) {
        countInfo.textContent = total > 0
            ? `${(startIdx + 1).toLocaleString()}–${endIdx.toLocaleString()} of ${total.toLocaleString()} items`
            : '0 items found';
    }

    if (pageItems.length === 0) {
        const noItemsText = typeof t === 'function' ? t('swapper.no_items_found', 'No items found matching your filters.') : 'No items found matching your filters.';
        grid.innerHTML = `
            <div class="catalog-empty">
                <p>${escHtml(noItemsText)}</p>
            </div>`;
        if (paginationControls) paginationControls.innerHTML = '';
        return;
    }

    grid.innerHTML = '';
    pageItems.forEach((item) => {
        if (!item) return;
        const rawId = item.titleId ? `title_${item.titleId}` : (item.id !== undefined ? item.id : item.ID);
        const name = item.product || item.Product || 'Item';
        const quality = item.quality || item.Quality || 'Common';
        const img = item.image_url || item.src || '';
        const isSelected = selectedCatalogItems.has(rawId);
        const entry = selectedCatalogItems.get(rawId);
        const cardPaint = entry ? entry.paint_id : 0;
        const rarityCol = item.titleColor ? `#${item.titleColor}` : getRarityColor(quality);

        const card = document.createElement('div');
        card.className = `catalog-card${isSelected ? ' is-selected' : ''}${item.isTitle ? ' is-title-card' : ''}`;
        card.dataset.id = String(rawId);
        card.dataset.quality = quality;
        card.tabIndex = 0;
        card.setAttribute('role', 'button');
        card.setAttribute('aria-label', name);
        card.setAttribute('aria-pressed', String(isSelected));
        card.addEventListener('keydown', event => {
            if (event.key === 'Enter' || event.key === ' ') {
                event.preventDefault();
                card.click();
            }
        });

        let paintBadgeHtml = '';
        if (isSelected && (cardPaint === 'all' || cardPaint > 0)) {
            if (cardPaint === 'all') {
                paintBadgeHtml = `<span class="catalog-card-paint-badge catalog-card-paint-all">All Paints</span>`;
            } else {
                const pColor = typeof getPaintTextColor === 'function' ? getPaintTextColor(cardPaint) : '#fff';
                const pName = typeof paintLabel === 'function' ? paintLabel(cardPaint) : `Paint ${cardPaint}`;
                paintBadgeHtml = `<span class="catalog-card-paint-badge" style="color:${pColor};">${escHtml(pName)}</span>`;
            }
        }

        const thumbHtml = item.isTitle
            ? `<div style="display:flex;flex-direction:column;align-items:center;justify-content:center;height:100%;padding:8px 6px;text-align:center;">
                 <span style="font-size:11px;font-weight:700;color:${item.titleColor ? '#' + item.titleColor : '#ffeb5c'};${item.titleGlow ? 'text-shadow:0 0 6px #' + item.titleGlow : ''};word-break:break-word;line-height:1.2;">
                   ${escHtml(item.titleText || name)}
                 </span>
                 ${item.titleCategory ? `<span style="font-size:9px;color:rgba(255,255,255,0.45);margin-top:4px;">${escHtml(item.titleCategory)}</span>` : ''}
               </div>`
            : (img
                ? `<img src="${escHtml(getCachedImageSrc(img))}" class="catalog-card-thumb" alt="${escHtml(name)}" loading="eager" onerror="if(this.dataset.fallback){this.style.opacity='0';}else{this.dataset.fallback='1';const fb='https://raw.githubusercontent.com/itemchanger/assets/main/assets/'+this.src.split('/').pop().replace('_t.png','.png');imageSessionCache.set('${escHtml(img)}',fb);this.src=fb;}" />`
                : `<div style="display:flex;align-items:center;justify-content:center;height:100%;"><svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#444" stroke-width="1.5"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"></rect><circle cx="8.5" cy="8.5" r="1.5"></circle><polyline points="21 15 16 10 5 21"></polyline></svg></div>`);

        card.innerHTML = `
            <div class="catalog-card-check"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"></polyline></svg></div>
            <div class="catalog-card-thumb-wrap">
                ${thumbHtml}
                ${paintBadgeHtml}
            </div>
            <div class="catalog-card-info">
                <div class="catalog-card-name" title="${escHtml(formatTitleText(name))}">${formatTitleHtml(name)}</div>
                <div class="catalog-card-meta">
                    <span class="catalog-rarity-dot" style="background:${rarityCol};"></span>
                    <span class="catalog-rarity-label">${escHtml(item.titleCategory || quality)}</span>
                </div>
            </div>
        `;

        card.addEventListener('click', () => {
            const isToggledOn = !selectedCatalogItems.has(rawId);
            card.setAttribute('aria-pressed', String(isToggledOn));
            if (!isToggledOn) {
                selectedCatalogItems.delete(rawId);
                card.classList.remove('is-selected');
                const badge = card.querySelector('.catalog-card-paint-badge');
                if (badge) badge.remove();
            } else {
                const pId = itemIsPaintable(item) ? catalogPaintId : 0;
                selectedCatalogItems.set(rawId, {
                    id: rawId,
                    numericId: Number(item.id !== undefined ? item.id : item.ID) || 3036,
                    product: name,
                    slot: item.slot || item.Slot || (item.isTitle ? 'Player Title' : 'Body'),
                    quality,
                    image_url: img,
                    paint_id: pId,
                    item,
                });
                card.classList.add('is-selected');
                if (pId === 'all' || pId > 0) {
                    const thumbWrap = card.querySelector('.catalog-card-thumb-wrap');
                    if (thumbWrap && !thumbWrap.querySelector('.catalog-card-paint-badge')) {
                        const badgeEl = document.createElement('span');
                        badgeEl.className = `catalog-card-paint-badge${pId === 'all' ? ' catalog-card-paint-all' : ''}`;
                        if (pId !== 'all') {
                            badgeEl.style.color = typeof getPaintTextColor === 'function' ? getPaintTextColor(pId) : '#fff';
                        }
                        badgeEl.textContent = typeof paintLabel === 'function' ? paintLabel(pId) : `Paint ${pId}`;
                        thumbWrap.appendChild(badgeEl);
                    }
                }
            }
            updateCatalogSelectionUi();
        });

        grid.appendChild(card);
    });

    renderCatalogPagination(paginationControls, currentCatalogPage, totalPages);
}

function renderCatalogPagination(container, current, total) {
    if (!container) return;
    if (total <= 1) {
        container.innerHTML = '';
        return;
    }

    let html = '';
    html += `<button type="button" class="catalog-page-btn" ${current === 1 ? 'disabled' : ''} data-page="${current - 1}" title="Previous page">‹</button>`;

    const maxVisible = 5;
    let start = Math.max(1, current - 2);
    let end = Math.min(total, start + maxVisible - 1);
    if (end - start < maxVisible - 1) {
        start = Math.max(1, end - maxVisible + 1);
    }

    if (start > 1) {
        html += `<button type="button" class="catalog-page-btn" data-page="1">1</button>`;
        if (start > 2) html += `<span class="catalog-page-ellipsis">…</span>`;
    }

    for (let p = start; p <= end; p++) {
        html += `<button type="button" class="catalog-page-btn${p === current ? ' is-active' : ''}" data-page="${p}">${p}</button>`;
    }

    if (end < total) {
        if (end < total - 1) html += `<span class="catalog-page-ellipsis">…</span>`;
        html += `<button type="button" class="catalog-page-btn" data-page="${total}">${total}</button>`;
    }

    html += `<button type="button" class="catalog-page-btn" ${current === total ? 'disabled' : ''} data-page="${current + 1}" title="Next page">›</button>`;

    container.innerHTML = html;
    container.querySelectorAll('.catalog-page-btn').forEach(btn => {
        btn.addEventListener('click', () => {
            const targetPage = Number(btn.dataset.page);
            if (!isNaN(targetPage) && targetPage >= 1 && targetPage <= total && targetPage !== current) {
                currentCatalogPage = targetPage;
                renderCatalogGridPage();
                document.getElementById('catalog-grid-wrap')?.scrollTo({ top: 0, behavior: 'smooth' });
            }
        });
    });
}

function initCatalogGrid() {
    if (catalogInitialized) {
        return;
    }
    catalogInitialized = true;

    if (typeof loadTitlesDatabase === 'function' && (!titlesDb || !titlesDb.titles || !titlesDb.titles.length)) {
        loadTitlesDatabase().then(() => {
            if (catalogCategory === 'All') {
                renderCatalogGridPage();
            }
        }).catch(() => {});
    }

    const catSelect = document.getElementById('catalog-category-select');
    const titleCatSelect = document.getElementById('catalog-title-category-select');
    const titleCatWrap = document.getElementById('catalog-title-category-wrap');
    const searchInput = document.getElementById('catalog-search-input');
    const searchClear = document.getElementById('catalog-search-clear');
    const raritySelect = document.getElementById('catalog-rarity-select');
    const paintSelect = document.getElementById('catalog-paint-select');
    const spawnBtn = document.getElementById('catalog-spawn-btn');
    const selectPageBtn = document.getElementById('catalog-select-page-btn');
    const selectCategoryBtn = document.getElementById('catalog-select-category-btn');
    const clearSelBtn = document.getElementById('catalog-clear-sel-btn');

    if (catSelect) {
        catSelect.addEventListener('change', async (e) => {
            catalogCategory = e.target.value;
            if (titleCatWrap) {
                titleCatWrap.style.display = catalogCategory === 'Player Title' ? 'inline-flex' : 'none';
            }
            if (catalogCategory === 'Player Title' || catalogCategory === 'All') {
                if (typeof loadTitlesDatabase === 'function' && (!titlesDb || !titlesDb.titles || !titlesDb.titles.length)) {
                    await loadTitlesDatabase();
                }
            }
            currentCatalogPage = 1;
            renderCatalogGridPage();
        });
    }

    if (titleCatSelect) {
        titleCatSelect.addEventListener('change', (e) => {
            catalogTitleCategory = e.target.value;
            currentCatalogPage = 1;
            renderCatalogGridPage();
        });
    }

    if (searchInput) {
        let debounceTimer;
        searchInput.addEventListener('input', (e) => {
            catalogSearchQuery = e.target.value || '';
            if (searchClear) searchClear.style.display = catalogSearchQuery ? 'inline-block' : 'none';
            clearTimeout(debounceTimer);
            debounceTimer = setTimeout(() => {
                currentCatalogPage = 1;
                renderCatalogGridPage();
            }, 180);
        });
    }

    if (searchClear) {
        searchClear.addEventListener('click', () => {
            if (searchInput) {
                searchInput.value = '';
                searchInput.focus();
            }
            catalogSearchQuery = '';
            searchClear.style.display = 'none';
            currentCatalogPage = 1;
            renderCatalogGridPage();
        });
    }

    if (raritySelect) {
        raritySelect.addEventListener('change', (e) => {
            catalogRarity = e.target.value;
            currentCatalogPage = 1;
            renderCatalogGridPage();
        });
    }

    if (paintSelect) {
        paintSelect.addEventListener('change', (e) => {
            catalogPaintId = e.target.value === 'all' ? 'all' : Number(e.target.value || 0);
            updateCatalogPaintPreview();
            for (const [id, entry] of selectedCatalogItems.entries()) {
                if (itemIsPaintable(entry.item)) {
                    entry.paint_id = catalogPaintId;
                }
            }
            renderCatalogGridPage();
        });
        updateCatalogPaintPreview();
        wireCatalogPaintPicker();
    }

    const selectCatalogItem = (item) => {
        if (!item) return;
        const id = item.titleId ? `title_${item.titleId}` : (item.id !== undefined ? item.id : item.ID);
        selectedCatalogItems.set(id, {
            id,
            product: item.product || item.Product || 'Item',
            slot: item.slot || item.Slot || 'Body',
            quality: item.quality || item.Quality || 'Common',
            image_url: item.image_url || item.src || '',
            paint_id: itemIsPaintable(item) ? catalogPaintId : 0,
            item,
        });
    };

    if (selectPageBtn) {
        selectPageBtn.addEventListener('click', () => {
            const filtered = getFilteredCatalogItems();
            const startIdx = (currentCatalogPage - 1) * CATALOG_PAGE_SIZE;
            const endIdx = Math.min(startIdx + CATALOG_PAGE_SIZE, filtered.length);
            filtered.slice(startIdx, endIdx).forEach(selectCatalogItem);
            updateCatalogSelectionUi();
            renderCatalogGridPage();
        });
    }

    // Select every item in the current category (with the rarity and search
    // filters applied), across all pages.
    if (selectCategoryBtn) {
        selectCategoryBtn.addEventListener('click', () => {
            const filtered = getFilteredCatalogItems();
            if (!filtered.length) {
                showToast(t('swapper.category_empty', 'No items in this category to select.'), 'warning');
                return;
            }
            filtered.forEach(selectCatalogItem);
            updateCatalogSelectionUi();
            renderCatalogGridPage();
            const label = catalogCategory && catalogCategory !== 'All'
                ? catalogCategory
                : t('swapper.all_categories', 'all categories');
            showToast(t('swapper.category_selected', 'Selected {count} items from {category}.')
                .replace('{count}', filtered.length.toLocaleString())
                .replace('{category}', escHtml(label)), 'success');
        });
    }

    if (clearSelBtn) {
        clearSelBtn.addEventListener('click', () => {
            selectedCatalogItems.clear();
            updateCatalogSelectionUi();
            renderCatalogGridPage();
        });
    }

    if (spawnBtn) {
        spawnBtn.addEventListener('click', async () => {
            if (selectedCatalogItems.size === 0 || isAppLoading()) return;

            const regularItemsToSpawn = [];
            const titleItemsToSpawn = [];

            for (const entry of selectedCatalogItems.values()) {
                if (entry.item?.isTitle || entry.slot === 'Player Title' || entry.item?.titleId) {
                    titleItemsToSpawn.push(entry);
                } else {
                    if (entry.paint_id === 'all' && itemIsPaintable(entry.item)) {
                        for (let p = 0; p <= 29; p++) {
                            regularItemsToSpawn.push({
                                wanted_id: String(entry.numericId || entry.id),
                                paint_id: p,
                            });
                        }
                    } else {
                        const pVal = Number(entry.paint_id || 0);
                        regularItemsToSpawn.push({
                            wanted_id: String(entry.numericId || entry.id),
                            paint_id: pVal > 0 ? pVal : null,
                        });
                    }
                }
            }

            const totalCount = regularItemsToSpawn.length + titleItemsToSpawn.length;
            const current = await invoke('get_spawn_total').then(r => Number(r?.total) || 0).catch(() => 0);
            const newTotal = current + totalCount;
            if (newTotal > MASS_SPAWN_WARN_THRESHOLD) {
                const fmt = (str) => str
                    .replace('{count}', totalCount.toLocaleString())
                    .replace('{current}', current.toLocaleString())
                    .replace('{total}', newTotal.toLocaleString())
                    .replace('{limit}', MASS_SPAWN_WARN_THRESHOLD.toLocaleString());
                const proceed = await appDialog({
                    title: t('spawn_warning.title', 'Large spawn warning'),
                    message: fmt(t('spawn_warning.message',
                        'You have {current} items spawned. Spawning {count} more brings your total to {total}.\n\n'
                        + 'Over {limit} total spawns is prone to crashes (the game or VelocityRL may freeze or close).\n\n'
                        + "If it crashes, please don't make a bug report for it.")),
                    okLabel: t('spawn_warning.ok', 'Spawn anyway'),
                    cancelLabel: t('spawn_warning.cancel', 'Cancel'),
                });
                if (!proceed) return;
            }
            updateStatus(`Spawning ${totalCount} items / titles...`, false);
            showProgress(true, 30);
            spawnBtn.disabled = true;

            try {
                await rlimForcePaintFor([...selectedCatalogItems.values()]);
                let spawnedCount = 0;
                if (regularItemsToSpawn.length > 0) {
                    spawnedCount += await invoke('spawn_items_batch', { items: regularItemsToSpawn });
                }

                if (titleItemsToSpawn.length > 0) {
                    const titleIds = titleItemsToSpawn.map((tEntry) => {
                        const tItem = tEntry.item || {};
                        return String(tItem.titleId || (tItem.id && String(tItem.id).startsWith('title_') ? String(tItem.id).slice(6) : '') || '');
                    }).filter(Boolean);
                    if (titleIds.length > 0) {
                        spawnedCount += await invoke('spawn_titles', { titleIds });
                    }
                }

                showProgress(true, 100);
                showToast(`Successfully spawned <strong>${spawnedCount}</strong> items / titles into your Rocket League profile!`, 'success');
                updateStatus('Spawned!', false);
                selectedCatalogItems.clear();
                updateCatalogSelectionUi();
                renderCatalogGridPage();
                await refreshBackups();
            } catch (err) {
                showToast(String(err), 'error');
                updateStatus('Error', true);
            } finally {
                showProgress(false);
                updateCatalogSelectionUi();
                setTimeout(() => {
                    updateStatus('bitsfdb', false);
                }, 3000);
            }
        });
    }
}

function wirePresetsUI() {
    const saveBtn = document.getElementById('preset-save-btn');
    if (saveBtn && saveBtn.dataset.wired !== '1') {
        saveBtn.dataset.wired = '1';
        saveBtn.onclick = async () => {
            const name = await appDialog({ title: 'Save preset', message: 'Preset name:', input: 'My preset', okLabel: 'Save' });
            if (!name || !name.trim()) return;
            try {
                let swapsToSend = null;
                const existingSwaps = await invoke('get_swaps').catch(() => []);
                if (ownedItem && wantedItem) {
                    const ownedId = Number(ownedItem.ID !== undefined ? ownedItem.ID : ownedItem.id);
                    const wantedId = Number(wantedItem.ID !== undefined ? wantedItem.ID : wantedItem.id);
                    let paintId = itemIsPaintable(wantedItem) ? Number(wantedPaintId || 0) : 0;
                    const customPaintHex = itemIsPaintable(wantedItem) ? (wantedCustomHex || null) : null;
                    const oName = ownedItem?.Product || ownedItem?.product || '';
                    const wName = wantedItem?.Product || wantedItem?.product || '';
                    const pkg = ownedItem?.AssetPackage || ownedItem?.asset_package || '';
                    const list = Array.isArray(existingSwaps) ? existingSwaps.filter(s => s.owned_id !== ownedId) : [];
                    list.push({
                        owned_id: ownedId,
                        wanted_id: wantedId,
                        owned_name: oName,
                        wanted_name: wName,
                        paint_id: paintId,
                        custom_paint_hex: customPaintHex || null,
                        asset_package: pkg,
                    });
                    swapsToSend = list;
                }
                const saved = await invoke('save_preset', { name: name.trim(), swaps: swapsToSend });
                showToast(`Preset <strong>${escHtml(saved?.name || name.trim())}</strong> saved`, 'success');
                await refreshPresets();
                await refreshSwapHistory();
            } catch (e) {
                showToast(String(e), 'error');
            }
        };
    }
    document.getElementById('preset-import-btn')?.addEventListener('click', async () => {
        const code = await appDialog({ title: 'Import preset', message: 'Paste a preset code:', input: '', okLabel: 'Next' });
        if (!code) return;
        let preview;
        try {
            preview = await invoke('peek_preset_code', { code: code.trim() });
        } catch (e) {
            showToast(String(e), 'error');
            return;
        }

        await openPresetPreviewModal(preview, { isImport: true, code: code.trim() });
    });
    document.getElementById('presets-file-btn')?.addEventListener('click', importPresetsFile);
    document.getElementById('preset-history-clear')?.addEventListener('click', async () => {
        try {
            await invoke('clear_swap_history');
            refreshSwapHistory();
        } catch (e) {
            showToast(String(e), 'error');
        }
    });
}

let refreshBackupsInFlight = false;
let refreshBackupsQueued = false;

// Hides the restore cards that don't match what was typed. It runs again each
// time the list is rebuilt.
function applyRestoreFilter() {
    if (!backupContainer) return;
    const query = (document.getElementById('restore-search')?.value || '').trim().toLowerCase();
    let shown = 0;
    const cards = backupContainer.querySelectorAll('.backup-item');
    cards.forEach(card => {
        const match = !query || card.textContent.toLowerCase().includes(query);
        card.style.display = match ? '' : 'none';
        if (match) shown++;
    });
    let note = document.getElementById('restore-search-empty');
    if (!note) {
        note = document.createElement('div');
        note.id = 'restore-search-empty';
        note.className = 'backup-empty';
        note.textContent = 'No items match your search.';
        backupContainer.insertAdjacentElement('afterend', note);
    }
    note.style.display = query && cards.length > 0 && shown === 0 ? '' : 'none';
}

function wireRestoreSearch() {
    const box = document.getElementById('restore-search');
    if (!box || box.dataset.wired === '1') return;
    box.dataset.wired = '1';
    box.addEventListener('input', applyRestoreFilter);
    new MutationObserver(applyRestoreFilter).observe(backupContainer, { childList: true });
}
async function refreshBackups() {
    if (!backupContainer) return;
    if (refreshBackupsInFlight) {
        refreshBackupsQueued = true;
        return;
    }
    refreshBackupsInFlight = true;
    wireReswapButton();
    const countLabel = document.getElementById('restore-count-label');
    const restoreAllBtn = document.getElementById('restore-btn');
    const reswapBtn = document.getElementById('reswap-btn');

    backupContainer.innerHTML = '<div class="backup-empty"><div class="loading-spinner" style="width:20px;height:20px;margin:0 auto 8px;"></div>Scanning active modifications…</div>';
    try {
        const backups = await invoke('get_backups');

        try {
            const swaps = await invoke('get_swaps');
            if (reswapBtn) reswapBtn.disabled = (!swaps || swaps.length === 0);
        } catch { }

        if (restoreAllBtn) restoreAllBtn.disabled = (!backups || backups.length === 0);
        if (countLabel) {
            countLabel.textContent = `${backups.length} Active Modification${backups.length === 1 ? '' : 's'}`;
        }

        if (backups.length === 0) {
            backupContainer.innerHTML = '<div class="backup-empty">No active modifications detected. Your files are clean.</div>';
            return;
        }

        backupContainer.innerHTML = '';
        backups.forEach((file, i) => {
            const div = document.createElement('div');
            div.className = 'backup-item';
            let pImg = file.image_url || '';
            const fileName = file.path.split(/[/\\]/).pop();
            const cleanName = fileName.toLowerCase().replace('.bak', '').replace('.upk', '');
            let matched = items && items.length > 0 ? items.find(it => {
                if (!it) return false;
                const dbPkg = (it.asset_package || '').toLowerCase().replace('.upk', '');
                if (!dbPkg || dbPkg === 'none') return false;
                return dbPkg === cleanName || (dbPkg.length > 4 && (cleanName.includes(dbPkg) || dbPkg.includes(cleanName)));
            }) : null;
            if (!matched && file.swap_from && items && items.length > 0) {
                matched = items.find(it => it && (it.product || it.Product || '') === file.swap_from);
            }
            if (matched && matched.image_url && !pImg) {
                pImg = matched.image_url;
            }

            const targetName = file.swap_to || file.name || cleanName;
            const fromName = file.swap_from || file.name || cleanName;
            const paintName = file.paint_name || '';
            const targetImg = file.swap_to_image || pImg;

            const renderThumb = (src, title) => src
                ? `<img src="${escHtml(src)}" class="backup-thumb" alt="${escHtml(title || '')}" onerror="this.style.display='none'" />`
                : `<div class="backup-thumb backup-thumb-placeholder"></div>`;

            const isSpawn = !file.swap_from || !file.swap_to || file.swap_from === file.swap_to;
            const flowHtml = isSpawn ? `
                <div class="backup-card-spawn">
                    <div class="backup-col-thumb-wrap">
                        ${renderThumb(targetImg, targetName)}
                    </div>
                    <div class="backup-spawn-info">
                        <div class="backup-spawn-title-row">
                            <span class="backup-col-name" style="text-align: left;" title="${escHtml(targetName)}">${escHtml(targetName)}</span>
                            <span class="backup-spawn-badge">SPAWNED</span>
                        </div>
                        <div class="backup-spawn-meta-row">
                            ${file.slot ? `<span class="backup-slot-badge">${escHtml(file.slot)}</span>` : ''}
                            ${renderPaintBadgeHtml(paintName || file.paint_id || 0)}
                        </div>
                    </div>
                </div>
            ` : `
                <div class="backup-card-flow">
                    <div class="backup-col">
                        <span class="backup-col-name" title="${escHtml(fromName)}">${escHtml(fromName)}</span>
                        <div class="backup-col-thumb-wrap">
                            ${renderThumb(pImg, fromName)}
                        </div>
                        ${renderPaintBadgeHtml(file.swap_from_paint || 0)}
                    </div>

                    <div class="backup-arrow-divider">
                        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                            <line x1="5" y1="12" x2="19" y2="12"></line>
                            <polyline points="12 5 19 12 12 19"></polyline>
                        </svg>
                    </div>

                    <div class="backup-col">
                        <span class="backup-col-name" title="${escHtml(targetName)}">${escHtml(targetName)}</span>
                        <div class="backup-col-thumb-wrap">
                            ${renderThumb(targetImg, targetName)}
                        </div>
                        ${renderPaintBadgeHtml(paintName || file.paint_id || 0)}
                    </div>
                </div>
            `;

            div.innerHTML = `
                ${flowHtml}
                <button type="button" class="restore-mini-btn" title="Despawn / restore this item">
                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
                        <polyline points="1 4 1 10 7 10"/>
                        <path d="M3.51 15a9 9 0 1 0 2.13-9.36L1 10"/>
                    </svg>
                    <span>${isSpawn ? 'Despawn' : 'Restore'}</span>
                </button>`;

            div.querySelector('.restore-mini-btn').onclick = (e) => {
                e.stopPropagation();
                restoreSingle(file.path);
            };
            backupContainer.appendChild(div);
        });
    } catch (err) {
        console.error(err);
        backupContainer.innerHTML = '<div class="backup-empty backup-empty-error">Failed to retrieve backup list.</div>';
        try { await invoke('append_launch_log', { message: `ui: get_backups failed: ${String(err)}` }); } catch {}
    } finally {
        refreshBackupsInFlight = false;
        if (refreshBackupsQueued) {
            refreshBackupsQueued = false;
            refreshBackups();
        }
    }
}

async function restoreSingle(path) {
    if (isAppLoading()) return;
    try {
        updateStatus('Restoring...', false);
        const result = await invoke('restore_single_backup', { path });
        updateStatus('Removed; game restart required', false);
        showToast(result, 'success', 9000);
        await refreshBackups();
        setTimeout(() => updateStatus('bitsfdb', false), 2000);
    } catch (err) {
        updateStatus('Error', true);
        showToast(String(err), 'error');
    }
}

function updateStatus(text, isError = false) {
    if (!statusText) return;
    statusText.textContent = text;
    statusText.style.color = isError ? 'var(--danger)' : 'var(--text-secondary)';
}

function showProgress(show, percent = 0) {
    if (!progressBarContainer) return;
    if (show) {
        progressBarContainer.classList.remove('hidden');
        progressFill.style.width = `${percent}%`;
    } else {
        progressBarContainer.classList.add('hidden');
    }
}

function setupSearch(input, resultsDiv, selectionHandler) {
    if (!input || !resultsDiv) return;
    let searchDebounceTimer = null;
    input.addEventListener('input', (e) => {
        if (searchDebounceTimer) clearTimeout(searchDebounceTimer);
        searchDebounceTimer = setTimeout(() => {
            const term = e.target.value.toLowerCase();

            let lockCategory = currentCategory;
            if (input.id === 'wanted-search' && ownedItem) {
                lockCategory = (ownedItem.Slot || ownedItem.slot || 'All');
            }

            if (term.length < 2 && lockCategory === 'All') {
                resultsDiv.style.display = 'none';
                return;
            }

            const matches = items.filter(item => {
                if (!item) return false;
                const pName = (item.Product || item.product || '').toLowerCase();
                const pAsset = (item.AssetPackage || item.asset_package || '').toLowerCase();
                const pSlot = item.Slot || item.slot || '';

                const invalidTypes = ['series', 'crate', 'currency', 'premium', 'unknown'];
                if (invalidTypes.includes(normSlot(pSlot))) return false;

                const pLong = (item.LongLabel || item.long_label || '').toLowerCase();
                const idStr = String(item.id !== undefined ? item.id : (item.ID !== undefined ? item.ID : ''));
                const isFDev = (idStr === '12968' || pAsset === 'boost_alphadevreward');
                const matchesFDev = isFDev && (term.includes('fdev') || 'fdev'.includes(term) || term.includes('dev boost') || term.includes('alpha dev') || term.includes('the boost'));
                const matchesTerm = term.length < 2 || matchesFDev || pName.includes(term) || pAsset.includes(term) || pLong.includes(term) || (term.trim() === 'ai' && (pName.includes('bot') || pAsset.includes('bot')));
                const matchesCat = lockCategory === 'All' || normSlot(pSlot) === normSlot(lockCategory);
                return matchesTerm && matchesCat;
            }).slice(0, 50);
            renderResults(matches, resultsDiv, selectionHandler);
        }, 120);
    });
    input.addEventListener('focus', () => {
        let lockCategory = currentCategory;
        if (input.id === 'wanted-search' && ownedItem) {
            lockCategory = (ownedItem.Slot || ownedItem.slot || 'All');
        }

        if (lockCategory !== 'All' && input.value === '') {
            const matches = items.filter(item => {
                if (!item) return false;
                return normSlot(item.Slot || item.slot) === normSlot(lockCategory);
            }).slice(0, 50);
            renderResults(matches, resultsDiv, selectionHandler);
        }
    });
    document.addEventListener('click', (e) => {
        if (!input.contains(e.target) && !resultsDiv.contains(e.target)) {
            resultsDiv.style.display = 'none';
        }
    });
}

function renderResults(matches, resultsDiv, selectionHandler) {
    resultsDiv.innerHTML = '';
    if (matches.length === 0) {
        resultsDiv.style.display = 'none';
        return;
    }
    matches.forEach(item => {
        if (!item) return;
        const div = document.createElement('div');
        div.className = 'flyout-row';
        const pName = item?.Product || item?.product || 'Unknown';
        const pSlot = item?.Slot || item?.slot || '';
        const pId = item?.ID ?? item?.id;
        const pImg = item?.image_url || item?.src || '';

        const decalBody = getItemDecalBody(item);
        const decalPill = decalBody ? ` <span style="font-size:10px;padding:1px 5px;background:rgba(91,140,255,0.15);color:#93c5fd;border-radius:3px;font-weight:600;">${escHtml(decalBody)}</span>` : '';

        div.innerHTML = `
            ${pImg ? `<img src="${escHtml(pImg)}" class="flyout-img" onerror="if(this.dataset.fallback){this.style.display='none';this.nextElementSibling.style.display='flex';}else{this.dataset.fallback='1';this.src='https://raw.githubusercontent.com/itemchanger/assets/main/assets/'+this.src.split('/').pop().replace('_t.png','.png');}" /><div class="flyout-img" style="display:none;align-items:center;justify-content:center;"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#6b7280" stroke-width="1.5"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg></div>` : '<div class="flyout-img" style="display:flex;align-items:center;justify-content:center;"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#6b7280" stroke-width="1.5"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg></div>'}
            <div class="flyout-info">
                <span class="item-name">${escHtml(pName)}${decalPill}</span>
                <span style="font-size: 10px; color: var(--text-secondary)">${escHtml(pSlot)}${decalBody ? ` (${escHtml(decalBody)})` : ''}</span>
            </div>
        `;
        div.onclick = () => {
            selectionHandler(item);
            resultsDiv.style.display = 'none';
        };
        resultsDiv.appendChild(div);
    });
    resultsDiv.style.display = 'block';
}

function normSlot(s) { return String(s || '').toLowerCase().replace(/[\s_-]+/g, ''); }

const UNPAINTABLE_SLOTS = new Set([
    'playeranthem', 'anthem',
    'playertitle', 'title',
    'crate', 'blueprint', 'currency', 'drop',
    'engineaudio',
]);

const PAINT_HINT_UNPAINTABLE = "Unavailable for this item type.";

function coercePaintableFlag(value) {
    if (value == null || value === '') return null;
    if (typeof value === 'boolean') return value;
    if (typeof value === 'number') return value !== 0;
    if (Array.isArray(value)) return value.length > 0;
    if (typeof value === 'object') {
        if ('paintable' in value) return coercePaintableFlag(value.paintable);
        if ('enabled' in value) return coercePaintableFlag(value.enabled);
        return null;
    }
    const s = String(value).trim().toLowerCase();
    if (['true', 'yes', '1', 'paintable'].includes(s)) return true;
    if (['false', 'no', '0', 'unpaintable', 'none'].includes(s)) return false;
    return null;
}

function itemAttrEntries(item) {
    const raw = item?.Attributes || item?.attributes;
    if (!raw) return [];
    if (Array.isArray(raw)) return raw;
    if (typeof raw === 'object') {
        return Object.entries(raw).map(([key, value]) => ({ key, value }));
    }
    return [];
}

function attrKey(entry) {
    return String(entry?.Key || entry?.key || entry?.Name || entry?.name || '').toLowerCase();
}

function attrValue(entry) {
    return entry?.Value ?? entry?.value;
}

function itemIsPaintable(item) {
    if (!item) return false;
    const itemId = Number(item.ID !== undefined ? item.ID : item.id);
    if (itemId === 12968) return false;
    const slot = normSlot(item.Slot || item.slot || item.Type || item.type);
    if (UNPAINTABLE_SLOTS.has(slot)) return false;

    // Check explicit Paintable boolean/flag on item
    if (item.Paintable !== undefined) {
        const flag = coercePaintableFlag(item.Paintable);
        if (flag !== null) return flag;
    }
    if (item.paintable !== undefined) {
        const flag = coercePaintableFlag(item.paintable);
        if (flag !== null) return flag;
    }

    // Check Paints array
    if (Array.isArray(item.Paints)) {
        return item.Paints.length > 0;
    }
    if (Array.isArray(item.paints)) {
        return item.paints.length > 0;
    }

    // Check Attributes list if present
    for (const entry of itemAttrEntries(item)) {
        const k = attrKey(entry);
        if (k === 'paintable' || k === 'ispaintable') {
            const flag = coercePaintableFlag(attrValue(entry));
            if (flag !== null) return flag;
        }
    }

    return false;
}

function findItemByProductId(productId) {
    const n = Number(productId);
    if (!n || !Array.isArray(items)) return null;
    return items.find((it) => it && Number(it.ID ?? it.id) === n) || null;
}

function resetPaintToNone(swatchId, selectId, selectedLabelId) {
    const wrap = document.getElementById(swatchId);
    const select = document.getElementById(selectId);
    const selectedEl = document.getElementById(selectedLabelId);
    if (select) select.value = '0';
    wrap?.querySelectorAll('.paint-swatch').forEach((btn) => {
        const on = btn.dataset.paint === '0';
        btn.classList.toggle('is-active', on);
        btn.setAttribute('aria-checked', on ? 'true' : 'false');
    });
    if (selectedEl) selectedEl.textContent = paintLabel(0);
}

function setPaintBlockEnabled(opts) {
    const {
        blockId, swatchId, selectId, selectedLabelId, hintId,
        enabled, defaultHint, hideHintWhenEnabled,
    } = opts;
    const block = document.getElementById(blockId);
    const wrap = document.getElementById(swatchId);
    const hint = hintId ? document.getElementById(hintId) : null;
    if (block) {
        block.classList.toggle('is-disabled', !enabled);
        block.setAttribute('aria-disabled', enabled ? 'false' : 'true');
    }
    if (wrap) {
        wrap.style.pointerEvents = enabled ? 'auto' : 'none';
        wrap.style.opacity = enabled ? '1' : '0.4';
    }
    wrap?.querySelectorAll('.paint-swatch').forEach((btn) => {
        btn.disabled = !enabled;
        btn.tabIndex = enabled ? 0 : -1;
    });
    if (!enabled) {
        resetPaintToNone(swatchId, selectId, selectedLabelId);
        if (hint) {
            hint.textContent = 'Select a target item to apply a paint color.';
            hint.hidden = false;
        }
        return;
    }
    if (hint) {
        if (hideHintWhenEnabled) {
            hint.hidden = true;
        } else if (defaultHint) {
            hint.textContent = defaultHint;
            hint.hidden = false;
        }
    }
}

function syncSwapPaintUi() {
    if (!document.getElementById('swap-paint-block')) return;
    const enabled = wantedItem ? itemIsPaintable(wantedItem) : false;
    setPaintBlockEnabled({
        blockId: 'swap-paint-block',
        swatchId: 'swap-paint-swatches',
        selectId: 'swap-paint',
        selectedLabelId: 'swap-paint-selected',
        hintId: 'swap-paint-hint',
        enabled,
        hideHintWhenEnabled: true,
    });
}

function validateSwapInputs() {
    syncSwapPaintUi();
    if (!applyBtn) return;
    const oSlot = ownedItem ? normSlot(ownedItem.Slot || ownedItem.slot) : '';
    const wSlot = wantedItem ? normSlot(wantedItem.Slot || wantedItem.slot) : '';
    const typesMatch = !ownedItem || !wantedItem || oSlot === wSlot;
    applyBtn.disabled = appLoading || swapBusy || !(ownedItem && wantedItem && typesMatch);
}

const validate = validateSwapInputs;

let currentRlRunningState = null;
function updateRocketLeagueHeroStatus(isRunning) {
    if (currentRlRunningState === isRunning) return;
    currentRlRunningState = isRunning;

    const heading = document.getElementById('studio-heading');
    const eyebrow = document.getElementById('studio-eyebrow');
    const desc = document.getElementById('studio-hero-desc');

    if (heading) {
        heading.innerHTML = isRunning ? 'Never <em class="is-game-active">blend in.</em>' : 'Never <em>blend in.</em>';
    }
    if (eyebrow) {
        if (isRunning) {
            eyebrow.classList.add('is-game-running');
            eyebrow.innerHTML = '<span class="studio-status-pulse"></span> THE GARAGE, REIMAGINED';
        } else {
            eyebrow.classList.remove('is-game-running');
            eyebrow.textContent = 'THE GARAGE, REIMAGINED';
        }
    }
    if (desc) {
        desc.textContent = 'Every detail. Every possibility. Your next signature look.';
    }
}

let lastRlHintCheck = 0;
async function refreshSwapRlHint(force = false) {
    const now = Date.now();
    if (!force && now - lastRlHintCheck < 3000) return;
    lastRlHintCheck = now;
    try {
        const isRunning = await invoke('is_rocket_league_running');
        updateRocketLeagueHeroStatus(!!isRunning);
        const hint = document.getElementById('swap-rl-hint');
        if (hint) hint.hidden = true;
    } catch {
        updateRocketLeagueHeroStatus(false);
    }
}

let rlPollInterval = null;
function startRlRunningPoll() {
    if (rlPollInterval) return;
    rlPollInterval = setInterval(() => {
        if (!document.hidden) {
            refreshSwapRlHint().catch(() => {});
        }
    }, 3500);
}
function showRlRunningToast() {}

async function openSettingsForPath() {
    const cfg = await invoke('get_config').catch(() => ({ game_dir: '' }));
    document.getElementById('game-dir').value = cfg.game_dir || '';
    document.getElementById('settings-modal').classList.add('active');
    const btn = document.getElementById('autodetect-dir');
    btn.classList.add('path-btn-highlight');
    setTimeout(() => btn.classList.remove('path-btn-highlight'), 2000);
    invoke('detect_game_dir').then(installs => {
        if (installs && installs.length > 1) showInstallChooser(installs);
    }).catch(() => {});
}

async function handleApply() {
    if (isAppLoading() || swapBusy || !applyBtn) return;
    swapBusy = true;
    applyBtn.disabled = true;
    let interval;
    try {
        await refreshSwapRlHint();
        const curOwned = ownedItem;
        const curWanted = wantedItem;
        if (!curOwned || !curWanted) {
            showToast('Select an owned item and a target asset first.', 'error');
            return;
        }
        updateStatus('Please Wait...', false);
        showProgress(true, 15);
        let p = 15;
        interval = setInterval(() => { if (p < 85) p += 5; showProgress(true, p); }, 400);
        const ownedId = (curOwned.ID !== undefined ? curOwned.ID : curOwned.id).toString();
        const wantedId = (curWanted.ID !== undefined ? curWanted.ID : curWanted.id).toString();
        let paintId = itemIsPaintable(curWanted) ? Number(wantedPaintId || 0) : 0;
        const customPaintHex = itemIsPaintable(curWanted) ? (wantedCustomHex || null) : null;
        const swapResult = await invoke('apply_swap', {
            ownedId,
            wantedId,
            ownedPaintId: null,
            ownedCustomHex: null,
            paintId,
            customPaintHex: customPaintHex || null,
        });
        clearInterval(interval);
        interval = null;
        showProgress(true, 100);
        updateStatus('Swap Complete', false);
        const ownedName = curOwned?.product || curOwned?.Product || ownedItem?.product || ownedItem?.Product || 'item';
        const wantedName = curWanted?.product || curWanted?.Product || wantedItem?.product || wantedItem?.Product || 'item';
        const paintBit = customPaintHex ? ` (${escHtml(customPaintHex.toUpperCase())})` : (paintId > 0 ? ` (${escHtml(paintLabel(paintId))})` : '');
        showToast(`Swapped <strong>${escHtml(ownedName)}</strong> → <strong>${escHtml(wantedName)}</strong>${paintBit}`, 'success');

        if (swapResult && swapResult.includes && swapResult.includes('Warnings:')) {
            const warningPart = swapResult.split('Warnings:\n')[1];
            if (warningPart) {
                showToast(`${escHtml(warningPart.trim())}`, 'warning');
            }
        }
        setTimeout(() => { showProgress(false); updateStatus('bitsfdb', false); }, 3000);
    } catch (err) {
        if (interval) clearInterval(interval);
        updateStatus('Swap Failed', true);
        showProgress(false);
        const msg = String(err);
        if (msg.includes('Game directory not set') || msg.includes('Game directory not configured') || msg.includes('Game directory not valid')) {
            showGameDirToast();
        } else {
            showToast(msg, 'error');
        }
        console.error(err);
        invoke('report_diagnostic', { payload: {
            event:     'swap_fail',
            context:   'handleApply',
            message:   String(err),
            backtrace: err?.stack ?? null,
            owned_id:  ownedItem ? String(ownedItem.id ?? ownedItem.ID ?? '') : null,
            wanted_id: wantedItem ? String(wantedItem.id ?? wantedItem.ID ?? '') : null,
        }}).catch(() => {});
    } finally {
        if (interval) clearInterval(interval);
        swapBusy = false;
        validateSwapInputs();
    }
}

async function handleRestore() {
    if (isAppLoading()) return;
    const restoreBtn = document.getElementById('restore-btn');
    if (restoreBtn?.dataset.busy === '1') return;
    if (restoreBtn) {
        restoreBtn.dataset.busy = '1';
        restoreBtn.disabled = true;
    }
    try {
        await refreshSwapRlHint();
        updateStatus('Running Restoration...', false);
        const result = await invoke('restore_backups');
        await rlimSave({ 'RLIM.ForcePaint.v1': '' }).catch(() => {});
        updateStatus(result, false);
        showToast(result, 'success', 9000);
        refreshBackups();
        setTimeout(() => updateStatus('bitsfdb', false), 3000);
    } catch (err) {
        updateStatus('Restore Failed', true);
        const msg = String(err);
        if (msg.includes('Game directory not set') || msg.includes('Game directory not configured') || msg.includes('game_dir')) {
            showGameDirToast();
        } else {
            showToast(`Restore Error: ${msg}`, 'error');
        }
        console.error(err);
    } finally {
        if (restoreBtn) {
            restoreBtn.disabled = false;
            delete restoreBtn.dataset.busy;
        }
    }
}

async function handleSaveSettings() {
    const dir = document.getElementById('game-dir').value.trim();
    const input = document.getElementById('game-dir');

    if (dir) {
        try {
            const resolved = await invoke('validate_game_dir', { path: dir });
            if (resolved && resolved !== dir) {
                input.value = resolved;
            }
        } catch (err) {
            input.classList.add('input-shake');
            setTimeout(() => input.classList.remove('input-shake'), 600);
            showToast(String(err), 'error');
            return;
        }
    }

    const existing = await invoke('get_config').catch(() => ({}));
    const langSelect = document.getElementById('app-language');
    const selectedLang = langSelect ? langSelect.value : (existing.language || currentLanguage || 'en');
    const minTrayToggle = document.getElementById('minimize-to-tray');
    const minimizeToTray = minTrayToggle ? minTrayToggle.checked : (existing.minimize_to_tray || false);
    const savedDir = await invoke('save_config', { config: { ...existing, game_dir: input.value.trim(), language: selectedLang, minimize_to_tray: minimizeToTray } })
        .catch(e => { console.warn('Save config failed:', e); return input.value.trim(); });
    if (savedDir) input.value = savedDir;
    await setAppLanguage(selectedLang);
    document.getElementById('settings-modal').classList.remove('active');
    document.getElementById('install-chooser').style.display = 'none';
    showToast(dir ? 'Settings saved' : 'Game path cleared', 'success');
    refreshPaletteStatus();
    if (dir && dir !== (existing.game_dir || '')) installApiFilesForNewGameDir();
}

async function handleCancelSettings() {
    const existing = await invoke('get_config').catch(() => ({ game_dir: '', language: 'en', minimize_to_tray: false }));
    document.getElementById('game-dir').value = existing.game_dir || '';
    const langSelect = document.getElementById('app-language');
    if (langSelect) langSelect.value = existing.language || currentLanguage || 'en';
    const minTrayToggle = document.getElementById('minimize-to-tray');
    if (minTrayToggle) {
        minTrayToggle.checked = !!existing.minimize_to_tray;
        syncNameSpoofSwitchAria(minTrayToggle);
    }
    document.getElementById('settings-modal').classList.remove('active');
    document.getElementById('install-chooser').style.display = 'none';
}

async function handleAutoDetect() {
    const installs = await invoke('detect_game_dir').catch(() => []);
    if (installs.length === 0) {
        showToast('Could not auto-detect Rocket League. Please browse manually.', 'error');
    } else if (installs.length === 1) {
        showInstallConfirm(installs[0], []);
    } else {
        showInstallChooser(installs);
    }
}

function installBuildText(install) {
    return install.version ? `Build ${install.version}` : 'Build unknown';
}

// A newly chosen game folder gets its API files right away (startup only does
// this when a folder was already saved), so the game accepts the local PsyNet URL.
async function installApiFilesForNewGameDir() {
    try {
        const res = await invoke('ensure_game_patches');
        if (!res) return;
        if (res.status === 'Success') {
            showToast('Pre-patched game files verified & updated.', 'success');
        } else if (res.status === 'Deferred') {
            showToast('Close Rocket League, then use Settings → Install API Files to verify this build.', 'warning', 6000);
        } else if (res.status === 'VersionMismatch') {
            const localV = res.details?.local_version || 'Unknown';
            const serverV = res.details?.server_version || 'Unknown';
            showToast(`RL Version Mismatch: Game ${localV} vs API ${serverV}. API installation blocked to prevent game instability.`, 'warning', 9000);
        } else if (res.status === 'Failed') {
            showToast(res.details?.error || 'API verification failed. No new files installed.', 'error', 9000);
        }
        refreshPaletteStatus();
        await updateGamePatchStatusUI();
    } catch (e) {
        console.warn('API install after game dir change:', e);
    }
}

async function saveDetectedInstall(install) {
    document.getElementById('game-dir').value = install.path;
    const existing = await invoke('get_config').catch(() => ({}));
    await invoke('save_config', { config: { ...existing, game_dir: install.path } }).catch(() => {});
    const container = document.getElementById('install-chooser');
    container.innerHTML = '';
    container.style.display = 'none';
    showToast(`${install.label} install saved`, 'success');
    refreshPaletteStatus();
    installApiFilesForNewGameDir();
}

// Ask before saving a detected install: detection can pick an outdated copy
// (e.g. an old Steam install next to the Epic one you actually play).
function showInstallConfirm(install, others) {
    const container = document.getElementById('install-chooser');
    container.innerHTML = '';
    const label = document.createElement('p');
    label.style.cssText = 'font-size:13px;color:var(--text-secondary);margin-bottom:8px;';
    label.textContent = `Found a ${install.label} install. Was this correct?`;
    container.appendChild(label);

    const info = document.createElement('div');
    info.className = 'chooser-btn';
    info.style.cursor = 'default';
    info.innerHTML = `<strong>${escHtml(install.label)} · ${escHtml(installBuildText(install))}</strong><span>${escHtml(install.path)}</span>`;
    container.appendChild(info);

    const row = document.createElement('div');
    row.style.cssText = 'display:flex;gap:8px;margin-top:8px;';
    const yes = document.createElement('button');
    yes.className = 'chooser-btn';
    yes.textContent = 'Yes, use this';
    yes.onclick = () => saveDetectedInstall(install);
    const no = document.createElement('button');
    no.className = 'chooser-btn';
    no.textContent = others.length ? 'No, show other installs' : 'No, browse manually';
    no.onclick = () => {
        container.innerHTML = '';
        container.style.display = 'none';
        if (others.length) showInstallChooser(others);
        else handleBrowse();
    };
    row.appendChild(yes);
    row.appendChild(no);
    container.appendChild(row);
    container.style.display = 'block';
}

function showInstallChooser(installs) {
    const container = document.getElementById('install-chooser');
    container.innerHTML = '';
    const label = document.createElement('p');
    label.style.cssText = 'font-size:13px;color:var(--text-secondary);margin-bottom:8px;';
    label.textContent = 'Multiple installs found - pick one:';
    container.appendChild(label);
    installs.forEach(install => {
        const btn = document.createElement('button');
        btn.className = 'chooser-btn';
        btn.innerHTML = `<strong>${escHtml(install.label)} · ${escHtml(installBuildText(install))}</strong><span>${escHtml(install.path)}</span>`;
        btn.onclick = () => saveDetectedInstall(install);
        container.appendChild(btn);
    });
    const browse = document.createElement('button');
    browse.className = 'chooser-btn';
    browse.textContent = 'None of these, browse manually';
    browse.onclick = () => {
        container.innerHTML = '';
        container.style.display = 'none';
        handleBrowse();
    };
    container.appendChild(browse);
    container.style.display = 'block';
}

async function handleBrowse() {
    const dir = await openDialog({ directory: true, multiple: false, title: 'Select Rocket League CookedPCConsole folder' });
    if (dir) {
        let finalDir = dir;
        try {
            const resolved = await invoke('validate_game_dir', { path: dir });
            if (resolved) finalDir = resolved;
        } catch (_) {}
        document.getElementById('game-dir').value = finalDir;
        const existing = await invoke('get_config').catch(() => ({}));
        await invoke('save_config', { config: { ...existing, game_dir: finalDir } }).catch(() => {});
        showToast('Game path selected and saved', 'success');
        refreshPaletteStatus();
        installApiFilesForNewGameDir();
    }
}

function showUpdateToast(version, action, onAction) {
    const toast = document.createElement('div');
    toast.className = 'toast warning';
    toast.innerHTML = `<div class="toast-content">Update v${escHtml(version)} available - <a href="#" class="toast-link" id="install-update-link">${action}</a> · <a href="#" class="toast-link" id="skip-update-link">Later</a></div>`;
    document.getElementById('toast-container')?.appendChild(toast);
    const wire = (id, run) => toast.querySelector(id)?.addEventListener('click', (e) => {
        e.preventDefault();
        toast.remove();
        run?.();
    });
    wire('#skip-update-link');
    wire('#install-update-link', onAction);
}

async function checkForUpdates() {
    const feat = await invoke('get_features').catch(() => null);
    if (feat?.build_outdated || feat?.flags?.auto_updater === false || feat?.auto_updater === false) return;

    try {
        const version = await invoke('check_for_updates');
        if (!version) {

            try {
                const current = await window.__TAURI__.app.getVersion();
                const res = await fetch('https://api.github.com/repos/bitsfdb/VelocityRL/releases/latest');
                if (!res.ok) return;
                const data = await res.json();
                const latest = (data.tag_name || '').replace(/^v/, '');
                if (!latest || semverGte(current, latest)) return;
                invoke('append_launch_log', { message: `updater: github fallback sees v${latest}` }).catch(() => {});
                const url = data.html_url || 'https://github.com/bitsfdb/VelocityRL/releases/latest';
                showUpdateToast(latest, 'Download', () => invoke('open_external_url', { url }).catch(() => {}));
            } catch (_) {}
            return;
        }
        showUpdateToast(version, 'Install Now', async () => {
            const progToast = document.createElement('div');
            progToast.className = 'toast warning';
            progToast.innerHTML = `<div class="toast-content">Downloading update v${escHtml(version)}... <span id="update-progress-pct">0%</span></div>
                <div style="height:4px;background:rgba(255,255,255,.15);border-radius:2px;margin-top:6px;overflow:hidden;">
                    <div id="update-progress-fill" style="height:100%;width:0%;background:currentColor;border-radius:2px;transition:width .3s;"></div>
                </div>`;
            document.getElementById('toast-container')?.appendChild(progToast);

            let failed = false;
            try {
                const { listen } = window.__TAURI__.event;
                const unProgress = await listen('updater://progress', (ev) => {
                    const { percent } = ev.payload || {};
                    const fill = document.getElementById('update-progress-fill');
                    const pct = document.getElementById('update-progress-pct');
                    if (fill && typeof percent === 'number') fill.style.width = `${percent}%`;
                    if (pct && typeof percent === 'number') pct.textContent = `${percent}%`;
                });
                const unFail = await listen('updater://failed', () => {
                    failed = true;
                    progToast.remove();
                });
                try {
                    await invoke('install_update');
                    unProgress();
                    unFail();
                    if (failed) return;
                    progToast.remove();
                    showToast('Update installed! Restarting...', 'success');
                    setTimeout(() => window.__TAURI__.process.relaunch(), 2000);
                } catch (err) {
                    unProgress();
                    unFail();
                    progToast.remove();
                    if (!failed) showToast(`Update failed: ${escHtml(String(err))}`, 'error');
                }
            } catch (_) {

                try {
                    await invoke('install_update');
                    showToast('Update installed! Restarting...', 'success');
                    setTimeout(() => window.__TAURI__.process.relaunch(), 2000);
                } catch (err) {
                    showToast(`Update failed: ${escHtml(String(err))}`, 'error');
                }
            }
        });
    } catch (err) {
        invoke('append_launch_log', { message: `updater: unexpected invoke error: ${err}` }).catch(() => {});
    }
}

async function refreshDevPanel() {
    try {
        const cfg = await invoke('get_config').catch(() => ({}));
        const gameDirInput = document.getElementById('dev-game-dir-input');
        if (gameDirInput && !gameDirInput.dataset.wired) {
            gameDirInput.value = cfg.game_dir || '';
            gameDirInput.dataset.wired = '1';
            gameDirInput.addEventListener('change', async () => {
                const c = await invoke('get_config').catch(() => ({}));
                await invoke('save_config', { config: { ...c, game_dir: gameDirInput.value.trim() } });
                showToast('Game dir saved.', 'success');
            });
        }

        const proxyDirInput = document.getElementById('dev-proxy-dir-input');
        if (proxyDirInput) {

            if (document.activeElement !== proxyDirInput) {
                const override = await invoke('get_proxy_dir_override').catch(() => null);
                const status = await invoke('get_psynet_status').catch(() => ({}));
                proxyDirInput.value = override || status.proxy_dir || '';
            }
            if (!proxyDirInput.dataset.wired) {
                proxyDirInput.dataset.wired = '1';
                proxyDirInput.addEventListener('change', async () => {
                    const msg = document.getElementById('dev-action-msg');
                    try {
                        const saved = await invoke('save_proxy_dir', { path: proxyDirInput.value.trim() });
                        if (msg) msg.textContent = saved ? `Saved: ${saved}` : 'Proxy dir reset to auto-detect.';
                    } catch (e) {
                        if (msg) msg.textContent = 'Save failed: ' + e;
                    }
                });
            }
        }

        const logDirEl = document.getElementById('dev-log-dir');
        try {
            const logDir = await invoke('get_logs_dir');
            if (logDirEl) logDirEl.textContent = `Log dir: ${logDir}`;
        } catch (e) {
            if (logDirEl) logDirEl.textContent = `Log dir: error - ${e}`;
        }

        const proxyEl = document.getElementById('dev-proxy-status');
        try {
            const status = await invoke('get_psynet_status');
            if (proxyEl) {
                let statusText = `Proxy: ${status.running ? 'running' : 'stopped'}`;
                if (status.config_health) {
                    const ch = status.config_health;
                    statusText += ` | config.psynet.gg: ${ch.ok ? 'OK' : 'FAIL'}`;
                }
                proxyEl.textContent = statusText;
            }
        } catch (e) {
            if (proxyEl) proxyEl.textContent = `Proxy: error - ${e}`;
        }

        const pidEl = document.getElementById('dev-replay-player-id');
        const rnEl = document.getElementById('dev-replay-real-name');
        if (pidEl && rnEl) {
            try {
                const id = await invoke('get_replay_identity');
                if (document.activeElement !== pidEl) pidEl.value = id.player_id || '';
                if (document.activeElement !== rnEl) rnEl.value = id.real_name || '';
            } catch {}
        }

        const logEl = document.getElementById('dev-log-output');
        if (logEl) {
            const tail = await invoke('get_log_tail', { lines: 100 });
            logEl.textContent = tail;
            logEl.scrollTop = logEl.scrollHeight;
        }

        const cfgEl = document.getElementById('dev-proxy-config');
        if (cfgEl) {
            try {
                const raw = await invoke('get_psynet_config_json');
                const parsed = JSON.parse(raw);
                cfgEl.value = JSON.stringify(parsed, null, 2);
            } catch (e) {
                cfgEl.value = '// Error loading config: ' + e;
            }
        }
    } catch (err) {
        console.warn('Dev panel refresh failed:', err);
    }
}

function showGameDirToast() {
    const container = document.getElementById('toast-container');
    if (!container) return;
    const toast = document.createElement('div');
    toast.className = 'toast error';
    toast.style.pointerEvents = 'auto';
    toast.innerHTML = `
        <div class="toast-content">
            <div style="margin-bottom:8px;font-weight:600;">Game path not set or incorrect</div>
            <div style="display:flex;gap:10px;align-items:center;flex-wrap:wrap;">
                <a href="#" id="gd-fix-btn" style="font-weight:700;color:#fff;text-decoration:underline;cursor:pointer;">Fix</a>
                <span style="color:var(--text-secondary);font-size:11px;">·</span>
                <a href="#" id="gd-auto-btn" style="font-size:12px;color:var(--accent-blue);text-decoration:underline;cursor:pointer;">Not sure what to pick? Click me!</a>
            </div>
        </div>
    `;
    container.appendChild(toast);
    toast.querySelector('#gd-fix-btn').addEventListener('click', (e) => {
        e.preventDefault();
        openSettingsForPath();
        toast.remove();
    });
    toast.querySelector('#gd-auto-btn').addEventListener('click', async (e) => {
        e.preventDefault();
        toast.remove();
        document.getElementById('settings-modal').classList.add('active');
        await handleAutoDetect();
    });
    setTimeout(() => {
        toast.style.animation = 'toastSlideOut 0.3s cubic-bezier(0.16, 1, 0.3, 1) forwards';
        setTimeout(() => toast.remove(), 300);
    }, 9000);
}

function semverGte(tag, min) {
    const parse = t => t.replace(/^v/, '').split('.').map(Number);
    const [a, b, c] = parse(tag);
    const [x, y, z] = parse(min);
    return a !== x ? a > x : b !== y ? b > y : c >= z;
}

function formatChangelogNotes(raw) {
    const match = (raw || '').match(/<!--\s*release notes\s*-->([\s\S]*?)<!--\s*\/release notes\s*-->/i);
    let text = match ? match[1].trim() : (raw || 'No notes.');

    text = text
        .split('\n')
        .filter(line => !/\b(MITM|PerCon|ws\.rlpp|api\.rlpp|openssl_trust|ClassPropertyConfig)\b/i.test(line))
        .join('\n')
        .trim() || 'No notes.';
    return text
        .split('\n')
        .map(line => {
            const escaped = escHtml(line).replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
            if (/^\+/.test(line)) return `<span class="cl-add">${escaped}</span>`;
            if (/^-/.test(line))  return `<span class="cl-remove">${escaped}</span>`;
            return escaped;
        })
        .join('\n');
}

function getTitleAsItem(t) {
    const text = t.text || t.Text || t.id || 'Title';
    const tId = t.id || t.Id || '';
    return {
        ID: 3036,
        id: tId ? `title_${tId}` : 3036,
        numericId: 3036,
        Product: text,
        product: text,
        Slot: 'Player Title',
        slot: 'Player Title',
        Quality: t.category ? 'Special' : 'Limited',
        quality: t.category ? 'Special' : 'Limited',
        AssetPackage: 'title_generic',
        asset_package: 'title_generic',
        isTitle: true,
        titleId: tId,
        titleText: text,
        titleCategory: t.category || t.Category || '',
        titleColor: t.color || t.Color || '',
        titleGlow: t.glow || t.GlowColor || t.glow_color || '',
        Paintable: false,
    };
}


const TITLE_SPOOF_KEY = 'velocityrl_title_spoof';
const LOGO_SPOOF_KEY = 'velocityrl_logo_spoof';
const BLOG_SPOOF_KEY = 'velocityrl_blog_spoof';
const FAKE_RANKS_KEY = 'velocityrl_fake_ranks';
const CAMERA_SPOOF_KEY = 'velocityrl_camera_spoof';
const NAME_SPOOF_KEY = 'velocityrl_name_spoof';
const CREDIT_SPOOF_KEY = 'velocityrl_credit_spoof';
const LEADERBOARD_SPOOF_KEY = 'velocityrl_leaderboard_spoof';
const MENU_BG_SPOOF_KEY = 'velocityrl_menu_bg_spoof';
const BOOST_METER_SPOOF_KEY = 'velocityrl_boost_meter_spoof';
const DEFAULT_SEASON23_LOGO_URL = 'assets/rl_japan.png';
const DEFAULT_BLOG_MOTD = 'Use VelocityRL';
const DEFAULT_CAMERA_LIMITS = {
    fov: { min: 60, max: 1000, interval: 1 },
    height: { min: 40, max: 1000, interval: 1 },
    distance: { min: 100, max: 1000, interval: 1 },
};
let titlesDb = { titles: [], categories: {} };
let titlesTabReady = false;
let namesTabReady = false;
let customizationTabReady = false;
let psynetProxyRunning = false;
let spoofSaveInFlight = false;
let proxyEnsurePromise = null;
let closeGuardAttached = false;
let closeModalOpen = false;
let closeInProgress = false;
let donorPick = null;
let displayPick = null;
let titleSwaps = [];
let titleSwapsLoaded = false;

let userEditedCustomText = false;

function debounce(fn, ms) {
    let t = null;
    return (...args) => {
        clearTimeout(t);
        t = setTimeout(() => fn(...args), ms);
    };
}

function flashButtonLabel(el, feedback, ms = 1500, onDone) {
    if (!el || el.dataset.labelFlashing === '1') return;
    const original = el.dataset.originalLabel || el.textContent;
    el.dataset.originalLabel = original;
    el.dataset.labelFlashing = '1';
    el.textContent = feedback;
    const canDisable = 'disabled' in el;
    const wasDisabled = canDisable ? el.disabled : false;
    if (canDisable) el.disabled = true;
    el.style.pointerEvents = 'none';
    clearTimeout(el._labelFlashTimer);
    el._labelFlashTimer = setTimeout(() => {
        el.textContent = original;
        if (canDisable) el.disabled = wasDisabled;
        el.style.pointerEvents = '';
        delete el.dataset.labelFlashing;
        if (typeof onDone === 'function') onDone();
    }, ms);
}

function loadSavedSpoof() {
    let titles = {};
    try { titles = JSON.parse(localStorage.getItem(TITLE_SPOOF_KEY) || '{}'); } catch {  }
    return { ...titles };
}

function normalizeHex6(raw) {
    if (!raw || typeof raw !== 'string') return '';
    let s = raw.trim().replace(/^#/, '').toUpperCase();
    if (!/^[0-9A-F]{6}$/.test(s)) return '';
    return s;
}

function normalizeTitleColor(tc) {
    if (!tc || typeof tc !== 'object') return null;
    const color = normalizeHex6(tc.color || tc.Color || '');
    if (!color) return null;
    const glow = normalizeHex6(tc.glow_color || tc.GlowColor || tc.glow || '');

    if (color === 'FFFFFF' && (!glow || glow === 'FFFFFF')) return null;
    const out = { color };
    if (glow) out.glow_color = glow;
    return out;
}

function readTitleColorFromForm() {
    const on = !!document.getElementById('title-color-custom')?.checked;
    if (!on) return null;
    return normalizeTitleColor({
        color: document.getElementById('title-color-hex')?.value || '',
        glow_color: document.getElementById('title-glow-hex')?.value || '',
    });
}

function setTitleColorForm(tc) {
    const enable = document.getElementById('title-color-custom');
    const colorHex = document.getElementById('title-color-hex');
    const glowHex = document.getElementById('title-glow-hex');
    const colorPick = document.getElementById('title-color-picker');
    const glowPick = document.getElementById('title-glow-picker');
    const colorRow = document.querySelector('.title-color-row');
    const n = normalizeTitleColor(tc);
    if (enable) {
        enable.checked = !!n;
        syncNameSpoofSwitchAria(enable);
        if (colorRow) colorRow.classList.toggle('custom-colors-disabled', !enable.checked);
        if (colorHex) colorHex.disabled = !enable.checked;
        if (glowHex) glowHex.disabled = !enable.checked;
        if (colorPick) colorPick.disabled = !enable.checked;
        if (glowPick) glowPick.disabled = !enable.checked;
    }
    if (n) {
        if (colorHex) colorHex.value = n.color;
        if (colorPick) colorPick.value = `#${n.color}`;
        const glow = n.glow_color || n.color;
        if (glowHex) glowHex.value = n.glow_color || '';
        if (glowPick) glowPick.value = `#${glow}`;
    }
}

function wireTitleColorInputs() {
    const enable = document.getElementById('title-color-custom');
    const colorHex = document.getElementById('title-color-hex');
    const glowHex = document.getElementById('title-glow-hex');
    const colorPick = document.getElementById('title-color-picker');
    const glowPick = document.getElementById('title-glow-picker');
    const colorRow = document.querySelector('.title-color-row');
    if (!enable || enable.dataset.wired === '1') return;
    enable.dataset.wired = '1';

    const syncDisabled = () => {
        const on = !!enable.checked;
        if (colorRow) colorRow.classList.toggle('custom-colors-disabled', !on);
        if (colorHex) colorHex.disabled = !on;
        if (glowHex) glowHex.disabled = !on;
        if (colorPick) colorPick.disabled = !on;
        if (glowPick) glowPick.disabled = !on;
    };

    syncDisabled();

    enable.addEventListener('change', () => {
        syncNameSpoofSwitchAria(enable);
        syncDisabled();
        updateTitlePreview();
    });
    const syncPickToHex = (pick, hexEl) => {
        pick?.addEventListener('input', () => {
            if (hexEl) hexEl.value = (pick.value || '').replace(/^#/, '').toUpperCase();
            if (enable && !enable.checked) {
                enable.checked = true;
                syncNameSpoofSwitchAria(enable);
                syncDisabled();
            }
            updateTitlePreview();
        });
    };
    const syncHexToPick = (hexEl, pick) => {
        hexEl?.addEventListener('input', () => {
            const n = normalizeHex6(hexEl.value);
            if (n && pick) pick.value = `#${n}`;
            if (n && enable && !enable.checked) {
                enable.checked = true;
                syncNameSpoofSwitchAria(enable);
                syncDisabled();
            }
            updateTitlePreview();
        });
    };
    syncPickToHex(colorPick, colorHex);
    syncPickToHex(glowPick, glowHex);
    syncHexToPick(colorHex, colorPick);
    syncHexToPick(glowHex, glowPick);
}

function normalizeSwapEntry(s) {
    if (!s || typeof s !== 'object') return null;
    const equip_title_id = String(s.equip_title_id || '').trim();
    if (!equip_title_id) return null;
    const entry = {
        equip_title_id,
        display_title_id: String(s.display_title_id || '').trim(),
        custom_text: String(s.custom_text || '').trim(),
        category: String(s.category || '').trim(),
    };
    const tc = normalizeTitleColor(s.title_color);
    if (tc) entry.title_color = tc;
    return entry;
}

function migrateTitleSwaps(saved) {
    if (!saved || typeof saved !== 'object') return [];
    if (Array.isArray(saved.swaps)) {
        return saved.swaps.map(normalizeSwapEntry).filter(Boolean);
    }
    return [normalizeSwapEntry(saved)].filter(Boolean);
}

function loadTitleSwapsFromStorage() {
    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(TITLE_SPOOF_KEY) || '{}'); } catch {  }
    titleSwaps = migrateTitleSwaps(saved);
    titleSwapsLoaded = true;
}

function ensureTitleSwapsLoaded() {
    if (!titleSwapsLoaded) loadTitleSwapsFromStorage();
}

/** Catalog Text for a title id (empty if unknown / custom). */
function catalogTitleText(id) {
    const tid = String(id || '').trim();
    if (!tid || tid === 'custom') return '';
    const t = findTitleById(tid);
    return String(t?.text || t?.Text || '').trim();
}

/** Typed custom text, else the look title's normal catalog text. */
function effectiveLookText(customText, displayId) {
    const typed = String(customText || '').trim();
    if (typed) return typed;
    return catalogTitleText(displayId);
}

function pickerSwapEntry() {
    const custom = document.getElementById('title-custom-text')?.value?.trim() || '';
    let displayId = document.getElementById('title-display-id')?.value?.trim() || '';

    if (!displayId && custom) displayId = 'custom';
    const entry = normalizeSwapEntry({
        equip_title_id: document.getElementById('title-equip-id')?.value?.trim() || '',
        display_title_id: displayId,
        // Persist empty custom_text when falling back to catalog look text so the
        // proxy copies the live config Text for display_title_id.
        custom_text: custom,
        category: lookCategory(),
        title_color: readTitleColorFromForm(),
    });
    return entry;
}

function lookCategory() {
    if (displayPick) {
        return String(displayPick.category || displayPick.Category || '').trim();
    }
    const displayId = document.getElementById('title-display-id')?.value?.trim() || '';
    if (displayId && displayId !== 'custom') {
        const t = findTitleById(displayId);
        return String(t?.category || t?.Category || '').trim();
    }
    return '';
}

function titleSpoofPayload() {
    ensureTitleSwapsLoaded();
    const first = titleSwaps[0] || {};

    return {
        enabled: titleSwaps.length > 0,
        method: 'raw',
        swaps: titleSwaps.map((s) => ({ ...s })),
        equip_title_id: first.equip_title_id || '',
        display_title_id: first.display_title_id || '',
        custom_text: first.custom_text || '',
        category: first.category || '',
    };
}

function readLocalJson(key) {
    try { return JSON.parse(localStorage.getItem(key) || '{}'); } catch { return {}; }
}

function toolSliceFromDiskOrLocal(disk, key, field) {
    if (disk && disk[field] != null && typeof disk[field] === 'object') {
        return disk[field];
    }
    const local = readLocalJson(key);
    return local[field] || local;
}

function persistTitleSpoofLocal() {
    const payload = titleSpoofPayload();
    localStorage.setItem(TITLE_SPOOF_KEY, JSON.stringify({
        enabled: payload.enabled,
        method: 'raw',
        swaps: payload.swaps,
        equip_title_id: payload.equip_title_id,
        display_title_id: payload.display_title_id,
        custom_text: payload.custom_text,
        category: payload.category,
    }));
}

async function writeTitleSpoofConfig() {
    persistTitleSpoofLocal();
    await invoke('save_psynet_spoof', { payload: titleSpoofPayload() });
}

async function hydrateSpoofToolsFromDisk() {
    let disk = {};
    try {
        disk = await invoke('get_psynet_spoof') || {};
    } catch (e) {
        invoke('append_launch_log', { message: `psynet: get_psynet_spoof failed: ${e}` }).catch(() => {});
        disk = {};
    }

    if (Array.isArray(disk.swaps) || disk.equip_title_id) {
        const titleSaved = {
            enabled: disk.enabled !== false && (Array.isArray(disk.swaps) ? disk.swaps.length > 0 : !!disk.equip_title_id),
            method: 'raw',
            swaps: Array.isArray(disk.swaps) ? disk.swaps : undefined,
            equip_title_id: disk.equip_title_id || '',
            display_title_id: disk.display_title_id || '',
            custom_text: disk.custom_text || '',
            category: disk.category || '',
        };
        localStorage.setItem(TITLE_SPOOF_KEY, JSON.stringify(titleSaved));
        titleSwaps = migrateTitleSwaps(titleSaved);
        titleSwapsLoaded = true;
    } else {
        loadTitleSwapsFromStorage();
    }

    {
        const fr = toolSliceFromDiskOrLocal(disk, FAKE_RANKS_KEY, 'fake_ranks');
        const fake_ranks = (fr && typeof fr === 'object' && ('enabled' in fr || fr.playlists || fr.reward_levels))
            ? clampFakeRanksRewardWins({ ...fr, reward_levels: fr.reward_levels ? { ...fr.reward_levels } : undefined })
            : { enabled: false, playlists: {} };
        localStorage.setItem(FAKE_RANKS_KEY, JSON.stringify({ fake_ranks }));
    }

    {
        const cam = toolSliceFromDiskOrLocal(disk, CAMERA_SPOOF_KEY, 'camera_spoof');
        const camera_spoof = (cam && typeof cam === 'object' && ('enabled' in cam || cam.fov))
            ? cam
            : {
                enabled: false,
                fov: { ...DEFAULT_CAMERA_LIMITS.fov },
                height: { ...DEFAULT_CAMERA_LIMITS.height },
                distance: { ...DEFAULT_CAMERA_LIMITS.distance },
            };
        localStorage.setItem(CAMERA_SPOOF_KEY, JSON.stringify({ camera_spoof }));
    }

    {
        const ls = toolSliceFromDiskOrLocal(disk, LOGO_SPOOF_KEY, 'logo_spoof');
        let logo_spoof;
        if (ls && typeof ls === 'object' && ('enabled' in ls || ls.logo_url != null)) {
            const enabled = !!ls.enabled;
            let logo_url = String(ls.logo_url || '').trim();

            if (enabled && !logo_url) logo_url = DEFAULT_SEASON23_LOGO_URL;
            logo_spoof = { enabled, logo_url };
        } else {
            logo_spoof = { enabled: true, logo_url: DEFAULT_SEASON23_LOGO_URL };
        }
        localStorage.setItem(LOGO_SPOOF_KEY, JSON.stringify({ logo_spoof }));
    }

    {
        const bs = toolSliceFromDiskOrLocal(disk, BLOG_SPOOF_KEY, 'blog_spoof');
        const blog_spoof = (bs && typeof bs === 'object' && ('enabled' in bs || bs.motd != null))
            ? { enabled: !!bs.enabled, motd: bs.motd || '' }
            : { enabled: true, motd: DEFAULT_BLOG_MOTD };
        localStorage.setItem(BLOG_SPOOF_KEY, JSON.stringify({ blog_spoof }));
    }

    {
        const ns = toolSliceFromDiskOrLocal(disk, NAME_SPOOF_KEY, 'name_spoof');
        const name_spoof = (ns && typeof ns === 'object' && ('enabled' in ns || ns.display_name != null))
            ? { enabled: !!ns.enabled, display_name: ns.display_name || '', real_name: ns.real_name || '', player_id: ns.player_id || '' }
            : { enabled: false, display_name: '', real_name: '', player_id: '' };
        localStorage.setItem(NAME_SPOOF_KEY, JSON.stringify({ name_spoof }));
    }

    {
        const cs = toolSliceFromDiskOrLocal(disk, CREDIT_SPOOF_KEY, 'credit_spoof');
        const credit_spoof = (cs && typeof cs === 'object' && ('enabled' in cs || cs.amount != null))
            ? { enabled: !!cs.enabled, amount: Number(cs.amount) || 100000 }
            : { enabled: false, amount: 100000 };
        localStorage.setItem(CREDIT_SPOOF_KEY, JSON.stringify({ credit_spoof }));
    }

    {
        const lbs = toolSliceFromDiskOrLocal(disk, LEADERBOARD_SPOOF_KEY, 'leaderboard_spoof');
        const leaderboard_spoof = (lbs && typeof lbs === 'object' && ('enabled' in lbs || lbs.sync_from_fake_ranks != null))
            ? { enabled: !!lbs.enabled, sync_from_fake_ranks: lbs.sync_from_fake_ranks !== false, custom_rank: lbs.custom_rank, custom_mmr: lbs.custom_mmr }
            : { enabled: false, sync_from_fake_ranks: true };
        localStorage.setItem(LEADERBOARD_SPOOF_KEY, JSON.stringify({ leaderboard_spoof }));
    }

    {
        const bg = toolSliceFromDiskOrLocal(disk, MENU_BG_SPOOF_KEY, 'menu_bg_spoof');
        const menu_bg_spoof = (bg && typeof bg === 'object' && ('enabled' in bg || bg.background != null))
            ? { enabled: !!bg.enabled, background: bg.background || 'MMBG_Default' }
            : { enabled: false, background: 'MMBG_Default' };
        localStorage.setItem(MENU_BG_SPOOF_KEY, JSON.stringify({ menu_bg_spoof }));
    }

    {
        const bm = toolSliceFromDiskOrLocal(disk, BOOST_METER_SPOOF_KEY, 'boost_meter_spoof');
        const boost_meter_spoof = (bm && typeof bm === 'object' && ('enabled' in bm || bm.style != null))
            ? { enabled: !!bm.enabled, style: bm.style || 'default' }
            : { enabled: false, style: 'default' };
        localStorage.setItem(BOOST_METER_SPOOF_KEY, JSON.stringify({ boost_meter_spoof }));
    }

    // One-time migration: enable the two requested defaults for existing installs too.
    // Subsequent user choices remain persistent.
    if (!localStorage.getItem('velocityrl_menu_defaults_v1')) {
        const logo = readLocalJson(LOGO_SPOOF_KEY).logo_spoof || {};
        const blog = readLocalJson(BLOG_SPOOF_KEY).blog_spoof || {};
        localStorage.setItem(LOGO_SPOOF_KEY, JSON.stringify({ logo_spoof: { ...logo, enabled: true, logo_url: logo.logo_url || DEFAULT_SEASON23_LOGO_URL } }));
        localStorage.setItem(BLOG_SPOOF_KEY, JSON.stringify({ blog_spoof: { ...blog, enabled: true, motd: blog.motd || DEFAULT_BLOG_MOTD } }));
        localStorage.setItem('velocityrl_menu_defaults_v1', '1');
    }
    applyHydratedToolsToUi();

    return payloadFromHydratedLocal();
}

function applyHydratedToolsToUi() {
    const fr = readLocalJson(FAKE_RANKS_KEY);
    if (document.getElementById('fake-ranks-enabled')) {
        loadFakeRanksFromSaved(fr);
    }
    const cam = readLocalJson(CAMERA_spoof_KEY || CAMERA_SPOOF_KEY);
    if (document.getElementById('camera-spoof-enabled')) {
        loadCameraFromSaved(cam);
    }
    const logo = readLocalJson(LOGO_SPOOF_KEY).logo_spoof || {};
    const logoEn = document.getElementById('logo-spoof-enabled');
    const logoUrl = document.getElementById('logo-spoof-url');
    if (logoEn) {
        logoEn.checked = !!logo.enabled;
        syncNameSpoofSwitchAria(logoEn);
    }
    if (logoUrl) logoUrl.value = logo.logo_url || DEFAULT_SEASON23_LOGO_URL;

    const blog = readLocalJson(BLOG_SPOOF_KEY).blog_spoof || {};
    const blogEn = document.getElementById('blog-spoof-enabled');
    const blogMotd = document.getElementById('blog-spoof-motd');
    if (blogEn) {
        blogEn.checked = !!blog.enabled;
        syncNameSpoofSwitchAria(blogEn);
    }
    if (blogMotd) blogMotd.value = blog.motd || DEFAULT_BLOG_MOTD;

    const nameData = readLocalJson(NAME_SPOOF_KEY).name_spoof || {};
    const nameEn = document.getElementById('name-spoof-enabled');
    const nameDisplay = document.getElementById('name-spoof-display');
    const namePlayerId = document.getElementById('name-spoof-player-id');
    if (nameEn) {
        nameEn.checked = !!nameData.enabled;
        syncNameSpoofSwitchAria(nameEn);
    }
    if (nameDisplay) nameDisplay.value = nameData.display_name || '';
    if (namePlayerId) namePlayerId.value = nameData.player_id || '';

    const creditData = readLocalJson(CREDIT_SPOOF_KEY).credit_spoof || {};
    const creditEn = document.getElementById('credit-spoof-enabled');
    const creditAmount = document.getElementById('credit-spoof-amount');
    const creditTourney = document.getElementById('credit-spoof-tournament-amount');
    const creditBadge = document.getElementById('credit-badge-preview');
    if (creditEn) {
        creditEn.checked = !!creditData.enabled;
        syncNameSpoofSwitchAria(creditEn);
    }
    const cVal = Number(creditData.amount) || 100000;
    const tVal = Number(creditData.tournament_amount) || 100000;
    if (creditAmount) creditAmount.value = String(cVal);
    if (creditTourney) creditTourney.value = String(tVal);
    if (creditBadge) creditBadge.textContent = `${cVal.toLocaleString()} Credits`;

    const lbData = readLocalJson(LEADERBOARD_SPOOF_KEY).leaderboard_spoof || {};
    const lbEn = document.getElementById('leaderboard-spoof-enabled');
    const lbSync = document.getElementById('leaderboard-spoof-sync');
    const lbRank = document.getElementById('leaderboard-spoof-rank');
    const lbMmr = document.getElementById('leaderboard-spoof-mmr');
    const lbCustomFields = document.getElementById('leaderboard-custom-fields');
    if (lbEn) {
        lbEn.checked = !!lbData.enabled;
        syncNameSpoofSwitchAria(lbEn);
    }
    if (lbSync) {
        lbSync.checked = lbData.sync_from_fake_ranks !== false;
        syncNameSpoofSwitchAria(lbSync);
        if (lbCustomFields) lbCustomFields.style.display = lbSync.checked ? 'none' : 'block';
    }
    if (lbRank) lbRank.value = lbData.custom_rank != null ? String(lbData.custom_rank) : '';
    if (lbMmr) lbMmr.value = lbData.custom_mmr != null ? String(lbData.custom_mmr) : '2150';

    const bgData = readLocalJson(MENU_BG_SPOOF_KEY).menu_bg_spoof || {};
    const bgEn = document.getElementById('menu-bg-spoof-enabled');
    const bgSelect = document.getElementById('menu-bg-select');
    if (bgEn) {
        bgEn.checked = !!bgData.enabled;
        syncNameSpoofSwitchAria(bgEn);
    }
    if (bgSelect) bgSelect.value = bgData.background || 'MMBG_Default';

    const bmData = readLocalJson(BOOST_METER_SPOOF_KEY).boost_meter_spoof || {};
    const bmEn = document.getElementById('boost-meter-enabled');
    const bmSelect = document.getElementById('boost-meter-style-select');
    if (bmEn) {
        bmEn.checked = !!bmData.enabled;
        syncNameSpoofSwitchAria(bmEn);
    }
    if (bmSelect && bmData.style) bmSelect.value = bmData.style;
}

function isSteamGameDir(gameDir) {
    if (!gameDir || typeof gameDir !== 'string') return false;
    const lower = gameDir.toLowerCase();
    return lower.includes('steamapps') || lower.includes('steamlibrary') || lower.includes('\\steam\\') || lower.includes('/steam/');
}

function payloadFromHydratedLocal() {
    ensureTitleSwapsLoaded();
    const titles = titleSpoofPayload();
    const frRaw = readLocalJson(FAKE_RANKS_KEY).fake_ranks || { enabled: false, playlists: {} };
    const fr = clampFakeRanksRewardWins(
        frRaw && typeof frRaw === 'object'
            ? { ...frRaw, reward_levels: frRaw.reward_levels ? { ...frRaw.reward_levels } : undefined }
            : frRaw
    );
    const camera_spoof = readLocalJson(CAMERA_SPOOF_KEY).camera_spoof || {
        enabled: false,
        fov: { ...DEFAULT_CAMERA_LIMITS.fov },
        height: { ...DEFAULT_CAMERA_LIMITS.height },
        distance: { ...DEFAULT_CAMERA_LIMITS.distance },
    };
    const logo_spoof = readLocalJson(LOGO_SPOOF_KEY).logo_spoof || { enabled: false, logo_url: '' };
    const blog_spoof = readLocalJson(BLOG_SPOOF_KEY).blog_spoof || { enabled: false, motd: '' };
    const name_spoof = readLocalJson(NAME_SPOOF_KEY).name_spoof || { enabled: false, display_name: '', player_id: '' };
    const credit_spoof = readLocalJson(CREDIT_SPOOF_KEY).credit_spoof || { enabled: false, amount: 100000, tournament_amount: 100000 };
    const leaderboard_spoof = readLocalJson(LEADERBOARD_SPOOF_KEY).leaderboard_spoof || { enabled: false, sync_from_fake_ranks: true };
    const menu_bg_spoof = readLocalJson(MENU_BG_SPOOF_KEY).menu_bg_spoof || { enabled: false, background: 'MMBG_Default' };
    const boost_meter_spoof = readLocalJson(BOOST_METER_SPOOF_KEY).boost_meter_spoof || { enabled: false, style: 'default' };
    const gameDirInput = document.getElementById('game-dir')?.value || '';
    const is_steam = isSteamGameDir(gameDirInput);

    return {
        ...titles,
        method: 'raw',
        is_steam,
        fake_ranks: fr,
        camera_spoof,
        logo_spoof,
        blog_spoof,
        name_spoof,
        credit_spoof,
        leaderboard_spoof,
        menu_bg_spoof,
        boost_meter_spoof,
    };
}

function preserveEnabledLogoBlogFromDisk(payload, disk) {
    const out = { ...payload };
    if (disk?.logo_spoof?.enabled) {
        const diskUrl = String(disk.logo_spoof.logo_url || '').trim();
        const outUrl = String(out.logo_spoof?.logo_url || '').trim();

        if (!out.logo_spoof?.enabled || !outUrl) {
            out.logo_spoof = {
                enabled: true,
                logo_url: diskUrl || outUrl || DEFAULT_SEASON23_LOGO_URL,
            };
            localStorage.setItem(LOGO_SPOOF_KEY, JSON.stringify({ logo_spoof: out.logo_spoof }));
        }
    }
    if (disk?.blog_spoof?.enabled && !out.blog_spoof?.enabled) {
        out.blog_spoof = {
            enabled: true,
            motd: disk.blog_spoof.motd || out.blog_spoof?.motd || '',
        };
        localStorage.setItem(BLOG_SPOOF_KEY, JSON.stringify({ blog_spoof: out.blog_spoof }));
    }
    return out;
}

async function anySpoofToolEnabled(payload) {
    const p = payload || payloadFromHydratedLocal();
    if (p.enabled && p.swaps?.length) return true;
    if (p.fake_ranks?.enabled) return true;
    if (p.camera_spoof?.enabled) return true;
    if (p.logo_spoof?.enabled) return true;
    if (p.blog_spoof?.enabled) return true;
    if (p.name_spoof?.enabled && p.name_spoof?.display_name?.trim()) return true;
    if (p.credit_spoof?.enabled) return true;
    if (p.leaderboard_spoof?.enabled) return true;
    if (p.menu_bg_spoof?.enabled) return true;
    if (p.boost_meter_spoof?.enabled) return true;
    if (p.sfx_spoof?.enabled) return true;
    if (PALETTE_UI_DISABLED) return false;
    try {
        const pal = await invoke('get_palette_status');
        if (pal?.applied) return true;
    } catch {   }
    return false;
}

function titleLabel(id, fallbackText) {
    const t = findTitleById(id);
    const raw = fallbackText || t?.text || t?.Text || (id ? String(id).replace(/_/g, ' ') : '-');
    return formatTitleText(raw);
}

function titleTextShadow(glow) {
    if (!glow) return 'none';
    return `0 0 5px ${glow}, 0 0 12px ${glow}b3`;
}

function titleColors(title) {
    const cat = titleCategoryId(title);
    let { color, glow } = cat ? categoryColors(cat) : { color: '#c8c8c8', glow: '' };
    if (title) {
        const pickColor = normalizeHexColor(title.color || title.Color || '');
        const pickGlow = normalizeHexColor(title.glow || title.GlowColor || title.glow_color || '');
        if (pickGlow && !glow) glow = pickGlow;
        if (pickColor && (!cat || color === '#c8c8c8')) color = pickColor;
    }
    return { color: color || '#c8c8c8', glow: glow || '', cat };
}

const titleStyleCache = new Map();
function titleInlineStyle(title) {
    const key = title ? (title.id || title.Id || title.text || title.category || '') : '';
    if (key && titleStyleCache.has(key)) return titleStyleCache.get(key);
    const { color, glow } = titleColors(title);
    const res = `color:${color};text-shadow:${titleTextShadow(glow)}`;
    if (key) titleStyleCache.set(key, res);
    return res;
}

function titleChipInlineStyle(catId) {
    return titleInlineStyle(catId ? { category: catId } : null);
}

function renderTitleSwapList() {
    ensureTitleSwapsLoaded();
    const list = document.getElementById('title-swap-list');
    const restoreAll = document.getElementById('title-restore-all-btn');
    if (!list) return;
    if (!titleSwaps.length) {
        list.innerHTML = '<div class="backup-empty">No title remaps yet. Pick a donor and a look (or custom text), then Add swap.</div>';
        if (restoreAll) restoreAll.hidden = true;
        return;
    }
    if (restoreAll) restoreAll.hidden = false;
    list.innerHTML = titleSwaps.map((s, i) => {
        const donor = titleLabel(s.equip_title_id);
        const look = s.custom_text || titleLabel(s.display_title_id);
        const donorTitle = findTitleById(s.equip_title_id);
        const donorStyle = titleInlineStyle(donorTitle);

        const lookTitle = (s.display_title_id && s.display_title_id !== 'custom')
            ? findTitleById(s.display_title_id)
            : null;

        let tc = s.title_color;
        if (tc && String(tc.color || '').toUpperCase() === 'FFFFFF'
            && String(tc.glow_color || tc.color || '').toUpperCase() === 'FFFFFF') {
            tc = null;
        }
        const lookStyle = titleInlineStyle(
            tc
                ? { Color: tc.color, GlowColor: tc.glow_color || '' }
                : (lookTitle
                    ? { ...lookTitle, category: s.category || lookTitle.category || lookTitle.Category || '' }
                    : (s.category ? { category: s.category } : null))
        );
        const metaIds = s.display_title_id && s.display_title_id !== 'custom'
            ? `${escHtml(s.equip_title_id)} → ${escHtml(s.display_title_id)}`
            : `${escHtml(s.equip_title_id)}${s.category ? ` · ${escHtml(s.category)}` : ''}`;
        return `<div class="backup-item" data-index="${i}">
            <div>
                <div class="backup-name title-swap-row-preview">
                    <span class="title-preview-chip title-preview-muted title-preview-chip-sm" style="${donorStyle}">${formatTitleHtml(donor)}</span>
                    <span class="title-swap-arrow">→</span>
                    <span class="title-preview-chip title-preview-chip-sm" style="${lookStyle}">${formatTitleHtml(look)}</span>
                </div>
                <div class="backup-date">${metaIds}</div>
            </div>
            <div class="restore-mini-btn" title="Restore this title" data-restore-index="${i}">Restore</div>
        </div>`;
    }).join('');
    list.querySelectorAll('[data-restore-index]').forEach((btn) => {
        btn.onclick = (e) => {
            e.stopPropagation();
            restoreTitleSwap(Number(btn.dataset.restoreIndex));
        };
    });
}

function setProxyUi(running) {
    psynetProxyRunning = !!running;
}

async function refreshProxyStatus() {
    try {
        const st = await invoke('get_psynet_status');
        setProxyUi(st.running);
    } catch {
        setProxyUi(false);
    }
}

async function autoStartPsyNetProxy() {
    let payload = payloadFromHydratedLocal();
    try {
        const disk = await invoke('get_psynet_spoof') || {};
        payload = preserveEnabledLogoBlogFromDisk(payload, disk);
        applyHydratedToolsToUi();
    } catch {   }
    try {

        await invoke('save_psynet_spoof', { payload });
    } catch (e) {
        invoke('append_launch_log', { message: `psynet: boot write spoof failed: ${e}` }).catch(() => {});
    }
    try {
        const st = await invoke('get_psynet_status');
        if (st.running) {
            setProxyUi(true);
            invoke('append_launch_log', { message: 'psynet: existing proxy healthy - boot config written, skip restart' }).catch(() => {});
            return;
        }
    } catch {   }
    try {
        showToast('Starting PsyNet proxy…', 'success');
        const st = await invoke('start_psynet_proxy', {});
        setProxyUi(st.running);
        if (st.running) {
            showToast('PsyNet proxy up. Launch Rocket League only after this toast.', 'success');
        }
    } catch (e) {
        setProxyUi(false);
        invoke('append_launch_log', { message: `psynet: auto-start failed: ${e}` }).catch(() => {});
        showToast(e, 'error');
    }
}

async function ensurePsyNetFromApp(reason) {
    if (proxyEnsurePromise) return proxyEnsurePromise;
    proxyEnsurePromise = (async () => {
        try {
            await refreshProxyStatus();
            if (!psynetProxyRunning) {
                try {
                    const st = await invoke('start_psynet_proxy', {});
                    setProxyUi(st.running);
                } catch (e) {
                    setProxyUi(false);
                    showToast('Proxy start: ' + e, 'error');
                    return false;
                }
            }
            if (psynetProxyRunning) {
                showToast(`${reason} saved — proxy running. Keep VelocityRL open.`, 'success');
                return true;
            }
            return false;
        } catch {
            setProxyUi(false);
            return false;
        } finally {
            proxyEnsurePromise = null;
        }
    })();
    return proxyEnsurePromise;
}

async function runToolSave(btn, reason, partialPayload, { enabled = true } = {}) {
    if (isAppLoading() || spoofSaveInFlight) return null;
    if (btn?.dataset.saving === '1' || btn?.dataset.labelFlashing === '1') return null;
    spoofSaveInFlight = true;
    if (btn) {
        btn.dataset.saving = '1';
        btn.disabled = true;
    }
    try {
        await invoke('save_psynet_spoof', {
            payload: { method: 'raw', ...partialPayload },
        });
        if (enabled) {
            await ensurePsyNetFromApp(reason);
        }
        return true;
    } finally {
        spoofSaveInFlight = false;
        if (btn) {
            btn.disabled = false;
            delete btn.dataset.saving;
        }
    }
}

function promptCloseModal() {
    const overlay = document.getElementById('close-psynet-modal');
    if (!overlay) return Promise.resolve('stay');
    return new Promise((resolve) => {
        let settled = false;
        const resolveModalChoice = (choice) => {
            if (settled) return;
            settled = true;
            document.removeEventListener('keydown', onKey);
            if (choice !== 'stay') {

                const choices = document.getElementById('close-psynet-choices');
                const shutting = document.getElementById('close-psynet-shutting-down');
                if (choices) choices.style.display = 'none';
                if (shutting) shutting.style.display = 'block';
                const title = document.getElementById('close-psynet-title');
                if (title) title.textContent = 'Shutting down…';

                overlay.onclick = null;
            } else {
                overlay.classList.remove('active');
            }
            resolve(choice);
        };
        const onKey = (e) => {
            if (e.key === 'Escape') resolveModalChoice('stay');
        };
        overlay.querySelectorAll('[data-close-choice]').forEach((btn) => {
            btn.onclick = () => resolveModalChoice(btn.dataset.closeChoice);
        });
        overlay.onclick = (e) => {
            if (e.target === overlay) resolveModalChoice('stay');
        };
        document.addEventListener('keydown', onKey);
        overlay.classList.add('active');
    });
}

async function stopProxyOnClose(revertHosts) {
    try {
        await Promise.race([
            invoke('stop_psynet_proxy', { revertHosts }),
            new Promise((_, reject) => setTimeout(() => reject(new Error('timeout')), 3000)),
        ]);
    } catch (e) {
        console.warn('stop_psynet_proxy on close:', e);
    }
}

function finishAppClose(appWindow, revertHosts) {
    closeInProgress = true;
    invoke('force_exit').catch(() => {
        try { appWindow.destroy(); } catch {}
    });
}

function attachCloseGuard() {
    if (closeGuardAttached) return;
    const winApi = window.__TAURI__?.window;
    if (!winApi?.getCurrentWindow) return;
    closeGuardAttached = true;
    const appWindow = winApi.getCurrentWindow();
    appWindow.onCloseRequested(async (event) => {
        event.preventDefault();
        // Alt+F4 or closing from the taskbar: honour "Close to system tray".
        const cfg = await invoke('get_config').catch(() => ({}));
        if (cfg.minimize_to_tray) {
            // The backend hides the window when the setting is on (no window ACL needed).
            invoke('app_window_close').catch(() => {});
            return;
        }
        finishAppClose(appWindow, true);
    });
}

function syncNameSpoofSwitchAria(el) {
    if (!el) return;
    el.setAttribute('aria-checked', el.checked ? 'true' : 'false');
}

const RANK_ICON_CDN = 'https://trackercdn.com/cdn/tracker.gg/rocket-league/ranks/';
const RANK_PLAYLISTS = [
    { id: '10', label: 'Ranked Duel 1v1' },
    { id: '11', label: 'Ranked Doubles 2v2' },
    { id: '13', label: 'Ranked Standard 3v3' },
    { id: '27', label: 'Hoops' },
    { id: '28', label: 'Rumble' },
    { id: '29', label: 'Dropshot' },
    { id: '30', label: 'Snow Day' },
    { id: '34', label: 'Tournaments' },
    { id: '61', label: 'Heatseeker' },
    { id: '63', label: 'Knockout' },
];

const SEASON_REWARD_LEVELS = [
    { level: 0, name: 'Unranked' },
    { level: 1, name: 'Bronze' },
    { level: 2, name: 'Silver' },
    { level: 3, name: 'Gold' },
    { level: 4, name: 'Platinum' },
    { level: 5, name: 'Diamond' },
    { level: 6, name: 'Champion' },
    { level: 7, name: 'Grand Champion' },
    { level: 8, name: 'Supersonic Legend' },
];

function seasonRewardMeta(level) {
    return SEASON_REWARD_LEVELS.find((r) => r.level === level) || null;
}

function clampSeasonLevelWins(n) {
    const v = Number(n);
    if (!Number.isFinite(v)) return null;
    return Math.max(0, Math.min(10, Math.round(v)));
}

function clampFakeRanksRewardWins(fake_ranks) {
    if (!fake_ranks || typeof fake_ranks !== 'object') return fake_ranks;
    if (fake_ranks.reward_levels) {
        const wins = fake_ranks.reward_levels.season_level_wins;
        if (Number.isFinite(wins)) {
            const clamped = clampSeasonLevelWins(wins);
            if (clamped !== null) fake_ranks.reward_levels.season_level_wins = clamped;
        }
        if (Number.isFinite(fake_ranks.reward_levels.season_level)) {
            fake_ranks.reward_levels.season_level = Math.max(0, Math.min(8, Math.round(fake_ranks.reward_levels.season_level)));
        }
    }
    if (fake_ranks.playlists && typeof fake_ranks.playlists === 'object') {
        Object.keys(fake_ranks.playlists).forEach((pid) => {
            const ov = fake_ranks.playlists[pid];
            if (ov && typeof ov === 'object') {
                if (Number.isFinite(ov.display_mmr)) {
                    ov.display_mmr = Math.max(0, Math.round(ov.display_mmr));
                    ov.mu = Number(((ov.display_mmr - 100) / 20).toFixed(4));
                }
                if (Number.isFinite(ov.tier)) {
                    ov.tier = Math.max(0, Math.min(22, Math.round(ov.tier)));
                }
            }
        });
    }
    return fake_ranks;
}

function buildSeasonRewardSelect() {
    const sel = document.getElementById('fake-ranks-season-level');
    if (!sel || sel.dataset.built === '1') return;
    sel.dataset.built = '1';
    const keep = sel.querySelector('option[value=""]');
    sel.innerHTML = '';
    if (keep) sel.appendChild(keep);
    else {
        const opt = document.createElement('option');
        opt.value = '';
        opt.textContent = 'Keep real';
        sel.appendChild(opt);
    }
    SEASON_REWARD_LEVELS.forEach(({ level, name }) => {
        const opt = document.createElement('option');
        opt.value = String(level);
        opt.textContent = name;
        sel.appendChild(opt);
    });
}

const RL_RANKS = [
    { tier: 0, name: 'Unranked', mmr: 0 },
    { tier: 1, name: 'Bronze I', mmr: 118 },
    { tier: 2, name: 'Bronze II', mmr: 218 },
    { tier: 3, name: 'Bronze III', mmr: 298 },
    { tier: 4, name: 'Silver I', mmr: 398 },
    { tier: 5, name: 'Silver II', mmr: 498 },
    { tier: 6, name: 'Silver III', mmr: 598 },
    { tier: 7, name: 'Gold I', mmr: 698 },
    { tier: 8, name: 'Gold II', mmr: 798 },
    { tier: 9, name: 'Gold III', mmr: 898 },
    { tier: 10, name: 'Platinum I', mmr: 998 },
    { tier: 11, name: 'Platinum II', mmr: 1098 },
    { tier: 12, name: 'Platinum III', mmr: 1198 },
    { tier: 13, name: 'Diamond I', mmr: 1298 },
    { tier: 14, name: 'Diamond II', mmr: 1398 },
    { tier: 15, name: 'Diamond III', mmr: 1498 },
    { tier: 16, name: 'Champion I', mmr: 1598 },
    { tier: 17, name: 'Champion II', mmr: 1698 },
    { tier: 18, name: 'Champion III', mmr: 1798 },
    { tier: 19, name: 'Grand Champion I', mmr: 1848 },
    { tier: 20, name: 'Grand Champion II', mmr: 1898 },
    { tier: 21, name: 'Grand Champion III', mmr: 1948 },
    { tier: 22, name: 'Supersonic Legend', mmr: 1916 },
];
let ranksTabReady = false;
let fakeRanksPickerTarget = null;

let fakeRanksQueueOrder = [];

let fakeRanksPlaylistState = {};

const MMR_MIN = 0;

function clampMmr(val, fallback = 0) {
    if (val === '' || val === null || val === undefined) {
        return fallback != null ? clampMmr(fallback, 0) : 0;
    }
    const n = Number(val);
    if (!Number.isFinite(n)) {
        return fallback != null ? clampMmr(fallback, 0) : 0;
    }
    return Math.max(MMR_MIN, Math.round(n));
}

let fakeRanksAddFormState = { tier: 19, mmr: clampMmr(rankMeta(19).mmr), division: 0 };

function playlistLabel(id) {
    return RANK_PLAYLISTS.find((p) => p.id === id)?.label || `Playlist ${id}`;
}

function rankMeta(tier) {
    return RL_RANKS.find((r) => r.tier === tier) || RL_RANKS[0];
}

function rankIconUrl(tier) {
    if (tier >= 19) return `${RANK_ICON_CDN}s15rank${tier}.png`;
    return `${RANK_ICON_CDN}s4-${tier}.png`;
}

function rankIconSrc(tier) {
    return `ranks/tier-${tier}.png`;
}

function rankDivisionForTier(tier) {
    if (tier <= 0) return 0;
    return (tier - 1) % 3;
}

function rankOverrideFromState(tier, displayMmr, division = 0) {
    const meta = rankMeta(tier);
    const mmr = clampMmr(displayMmr, meta.mmr);
    const mu = Number(((mmr - 100) / 20).toFixed(4));
    const div = (tier <= 0 || tier >= 22) ? 0 : Math.max(0, Math.min(3, Number(division) || 0));
    return {
        display_mmr: mmr,
        mu,
        tier: Math.max(0, Math.min(22, Number(tier) || 0)),
        division: div,
    };
}

function tierFromOverride(ov) {
    if (!ov || typeof ov !== 'object') return 19;
    if (Number.isFinite(ov.tier)) return Math.max(0, Math.min(22, Number(ov.tier)));
    return 19;
}

function mmrFromOverride(ov, tier) {
    if (ov && Number.isFinite(ov.display_mmr)) return clampMmr(ov.display_mmr);
    if (ov && Number.isFinite(ov.mu)) return clampMmr(ov.mu * 20 + 100);
    return clampMmr(rankMeta(tier).mmr);
}

function ensureFakeRanksEntry(id, fallbackTier = 19) {
    if (!fakeRanksPlaylistState[id]) {
        const tier = fallbackTier;
        fakeRanksPlaylistState[id] = { tier, mmr: clampMmr(rankMeta(tier).mmr), division: 0 };
    }
}

function syncFakeRanksAddFormUi() {
    const meta = rankMeta(fakeRanksAddFormState.tier);
    const icon = document.getElementById('fake-ranks-add-rank-icon');
    const name = document.getElementById('fake-ranks-add-rank-name');
    const mmrInput = document.getElementById('fake-ranks-add-mmr');
    const divSelect = document.getElementById('fake-ranks-add-division');
    if (icon) {
        icon.src = rankIconSrc(fakeRanksAddFormState.tier);
        icon.alt = meta.name;
        icon.onerror = () => { icon.onerror = null; icon.src = rankIconUrl(fakeRanksAddFormState.tier); };
    }
    if (name) name.textContent = meta.name;
    if (mmrInput && document.activeElement !== mmrInput) {
        mmrInput.value = String(clampMmr(fakeRanksAddFormState.mmr ?? meta.mmr));
    }
    if (divSelect) {
        divSelect.disabled = (fakeRanksAddFormState.tier <= 0 || fakeRanksAddFormState.tier >= 22);
        divSelect.value = String(fakeRanksAddFormState.division ?? 0);
    }
}

function buildFakeRanksPlaylistSelect() {
    const sel = document.getElementById('fake-ranks-playlist-add');
    const addBtn = document.getElementById('fake-ranks-add-btn');
    if (!sel) return;
    const configured = new Set(fakeRanksQueueOrder);
    const available = RANK_PLAYLISTS.filter((p) => !configured.has(p.id));
    const prev = sel.value;
    if (!available.length) {
        sel.innerHTML = '<option value="">All playlists configured</option>';
        sel.disabled = true;
        if (addBtn) addBtn.disabled = true;
        return;
    }
    sel.disabled = false;
    if (addBtn) addBtn.disabled = false;
    sel.innerHTML = available.map(({ id, label }) => (
        `<option value="${escHtml(id)}">${escHtml(label)}</option>`
    )).join('');
    if (available.some((p) => p.id === prev)) sel.value = prev;
    else sel.value = available[0].id;
}

function renderFakeRanksQueue() {
    const list = document.getElementById('fake-ranks-queue-list');
    const removeAll = document.getElementById('fake-ranks-remove-all-btn');
    if (!list) return;
    if (!fakeRanksQueueOrder.length) {
        list.innerHTML = '<div class="backup-empty">No playlist overrides yet. Pick a playlist and rank above, then Add playlist.</div>';
        if (removeAll) removeAll.hidden = true;
        buildFakeRanksPlaylistSelect();
        return;
    }
    if (removeAll) removeAll.hidden = false;
    list.innerHTML = fakeRanksQueueOrder.map((id, i) => {
        const st = fakeRanksPlaylistState[id] || { tier: 19, mmr: rankMeta(19).mmr, division: 0 };
        const meta = rankMeta(st.tier);
        const mmr = clampMmr(st.mmr ?? meta.mmr);
        const hasDiv = st.tier > 0 && st.tier < 22;
        const curDiv = hasDiv ? (st.division ?? 0) : 0;
        const divHtml = hasDiv ? `
            <select class="rank-queue-division-select" data-playlist="${escHtml(id)}" aria-label="${escHtml(playlistLabel(id))} Division" title="Change division">
                <option value="0"${curDiv === 0 ? ' selected' : ''}>Div I</option>
                <option value="1"${curDiv === 1 ? ' selected' : ''}>Div II</option>
                <option value="2"${curDiv === 2 ? ' selected' : ''}>Div III</option>
                <option value="3"${curDiv === 3 ? ' selected' : ''}>Div IV</option>
            </select>` : '';
        return `<div class="backup-item" data-playlist="${escHtml(id)}">
            <div>
                <div class="backup-name rank-queue-row-preview">
                    <span class="rank-queue-playlist">${escHtml(playlistLabel(id))}</span>
                    <span class="rank-queue-sep">·</span>
                    <span class="rank-queue-rank-wrap" data-edit-playlist="${escHtml(id)}" title="Click to edit rank & division">
                        <img class="rank-playlist-icon rank-queue-icon" src="${rankIconSrc(st.tier)}" width="22" height="22" alt="${escHtml(meta.name)}">
                        <span class="rank-queue-rank">${escHtml(meta.name)}</span>
                    </span>
                    ${divHtml}
                    <input type="number" class="rank-queue-mmr-input" data-playlist="${escHtml(id)}" min="0" step="1" inputmode="numeric" autocomplete="off" value="${mmr}" aria-label="${escHtml(playlistLabel(id))} MMR" title="Custom MMR">
                </div>
                <div class="backup-date">Playlist ${escHtml(id)}</div>
            </div>
            <div class="rank-queue-actions">
                <button type="button" class="rank-queue-edit-btn" data-edit-playlist="${escHtml(id)}" title="Change rank & division">Edit rank</button>
                <div class="restore-mini-btn" data-remove-index="${i}" title="Remove playlist">Remove</div>
            </div>
        </div>`;
    }).join('');
    list.querySelectorAll('.rank-queue-division-select').forEach((sel) => {
        sel.addEventListener('change', () => {
            const pid = sel.dataset.playlist;
            ensureFakeRanksEntry(pid);
            const val = Number(sel.value) || 0;
            fakeRanksPlaylistState[pid].division = val;
            if (fakeRanksPickerTarget === pid) {
                const pop = document.getElementById('fake-ranks-picker-popover');
                pop?.querySelectorAll('.rank-picker-div-btn').forEach((b) => {
                    b.classList.toggle('is-active', Number(b.dataset.division) === val);
                });
            }
        });
    });
    list.querySelectorAll('.rank-queue-mmr-input').forEach((input) => {
        input.addEventListener('input', () => {
            const pid = input.dataset.playlist;
            ensureFakeRanksEntry(pid);
            const val = input.value;
            if (val === '') {
                fakeRanksPlaylistState[pid].mmr = null;
                return;
            }
            let n = Number(val);
            if (Number.isFinite(n)) {
                if (n < MMR_MIN) {
                    n = MMR_MIN;
                    input.value = String(MMR_MIN);
                }
                fakeRanksPlaylistState[pid].mmr = n;
            }
        });
        input.addEventListener('blur', () => {
            const pid = input.dataset.playlist;
            ensureFakeRanksEntry(pid);
            const st = fakeRanksPlaylistState[pid];
            const meta = rankMeta(st.tier);
            const clamped = clampMmr(input.value, st.mmr ?? meta.mmr);
            input.value = String(clamped);
            st.mmr = clamped;
        });
    });
    list.querySelectorAll('[data-edit-playlist]').forEach((btn) => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            openFakeRanksPicker(btn.dataset.editPlaylist, btn);
        });
    });
    list.querySelectorAll('[data-remove-index]').forEach((btn) => {
        btn.onclick = (e) => {
            e.stopPropagation();
            removeFakeRanksPlaylist(Number(btn.dataset.removeIndex));
        };
    });
    buildFakeRanksPlaylistSelect();
}

function addFakeRanksPlaylistFromForm() {
    if (isAppLoading()) return;
    const sel = document.getElementById('fake-ranks-playlist-add');
    const mmrInput = document.getElementById('fake-ranks-add-mmr');
    const divSelect = document.getElementById('fake-ranks-add-division');
    const id = sel?.value?.trim();
    if (!id) {
        showToast('All playlists are already configured.', 'error');
        return;
    }
    const meta = rankMeta(fakeRanksAddFormState.tier);
    const rawVal = mmrInput?.value !== '' ? mmrInput.value : fakeRanksAddFormState.mmr;
    const mmrVal = clampMmr(rawVal, meta.mmr);
    const divVal = Number(divSelect?.value) ?? fakeRanksAddFormState.division ?? 0;
    const isNoDivTier = fakeRanksAddFormState.tier <= 0 || fakeRanksAddFormState.tier >= 22;
    fakeRanksPlaylistState[id] = {
        tier: fakeRanksAddFormState.tier,
        mmr: mmrVal,
        division: isNoDivTier ? 0 : divVal,
    };
    if (!fakeRanksQueueOrder.includes(id)) fakeRanksQueueOrder.push(id);
    renderFakeRanksQueue();
}

function removeFakeRanksPlaylist(index) {
    if (index < 0 || index >= fakeRanksQueueOrder.length) return;
    const id = fakeRanksQueueOrder[index];
    fakeRanksQueueOrder.splice(index, 1);
    delete fakeRanksPlaylistState[id];
    renderFakeRanksQueue();
}

function removeAllFakeRanksPlaylists() {
    if (isAppLoading()) return;
    fakeRanksQueueOrder = [];
    fakeRanksPlaylistState = {};
    renderFakeRanksQueue();
}

function openFakeRanksPicker(target, anchorEl) {
    fakeRanksPickerTarget = target;
    const pop = document.getElementById('fake-ranks-picker-popover');
    if (!pop || !anchorEl) return;
    let activeTier;
    let activeDiv;
    let titleText;
    if (target === '__add__') {
        activeTier = fakeRanksAddFormState.tier ?? 19;
        activeDiv = fakeRanksAddFormState.division ?? 0;
        titleText = 'Select Rank & Division';
    } else {
        const st = fakeRanksPlaylistState[target] || { tier: 19, mmr: rankMeta(19).mmr, division: 0 };
        activeTier = st.tier;
        activeDiv = st.division ?? 0;
        titleText = playlistLabel(target);
    }
    const hasDiv = activeTier > 0 && activeTier < 22;

    pop.innerHTML = `
        <div class="rank-picker-header">
            <span class="rank-picker-title">${escHtml(titleText)}</span>
            <button type="button" class="rank-picker-done-btn" title="Done">Done</button>
        </div>
        <div class="rank-picker-div-section">
            <div class="rank-picker-section-label">Division</div>
            <div class="rank-picker-div-bar" role="radiogroup" aria-label="Division">
                <button type="button" class="rank-picker-div-btn${hasDiv && activeDiv === 0 ? ' is-active' : ''}" data-division="0"${hasDiv ? '' : ' disabled'}>Div I</button>
                <button type="button" class="rank-picker-div-btn${hasDiv && activeDiv === 1 ? ' is-active' : ''}" data-division="1"${hasDiv ? '' : ' disabled'}>Div II</button>
                <button type="button" class="rank-picker-div-btn${hasDiv && activeDiv === 2 ? ' is-active' : ''}" data-division="2"${hasDiv ? '' : ' disabled'}>Div III</button>
                <button type="button" class="rank-picker-div-btn${hasDiv && activeDiv === 3 ? ' is-active' : ''}" data-division="3"${hasDiv ? '' : ' disabled'}>Div IV</button>
            </div>
            ${!hasDiv ? '<div class="rank-picker-div-note">No divisions for SSL / Unranked</div>' : ''}
        </div>
        <div class="rank-picker-section-label">Rank</div>
        <div class="rank-picker-tier-list" role="listbox">
            ${RL_RANKS.map((r) => (
                `<button type="button" class="rank-tier-btn rank-tier-btn-compact${Number(r.tier) === activeTier ? ' is-active' : ''}" data-tier="${r.tier}" role="option" title="${escHtml(r.name)}">`
                + `<img src="${rankIconSrc(r.tier)}" width="26" height="26" alt="">`
                + `<span>${escHtml(r.name)}</span>`
                + '</button>'
            )).join('')}
        </div>
    `;

    pop.querySelector('.rank-picker-done-btn')?.addEventListener('click', (e) => {
        e.stopPropagation();
        closeFakeRanksPicker();
    });

    pop.querySelectorAll('.rank-picker-div-btn').forEach((btn) => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            if (btn.disabled) return;
            const div = Number(btn.dataset.division) || 0;
            pop.querySelectorAll('.rank-picker-div-btn').forEach((b) => {
                b.classList.toggle('is-active', Number(b.dataset.division) === div);
            });
            if (target === '__add__') {
                fakeRanksAddFormState.division = div;
                syncFakeRanksAddFormUi();
            } else {
                ensureFakeRanksEntry(target);
                fakeRanksPlaylistState[target].division = div;
                renderFakeRanksQueue();
            }
        });
    });

    pop.querySelectorAll('.rank-tier-btn').forEach((btn) => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            const tier = Number(btn.dataset.tier);
            const meta = rankMeta(tier);
            const canHaveDiv = tier > 0 && tier < 22;

            pop.querySelectorAll('.rank-tier-btn').forEach((b) => {
                b.classList.toggle('is-active', Number(b.dataset.tier) === tier);
            });

            pop.querySelectorAll('.rank-picker-div-btn').forEach((b) => {
                b.disabled = !canHaveDiv;
                if (!canHaveDiv) {
                    b.classList.toggle('is-active', Number(b.dataset.division) === 0);
                }
            });

            let noteEl = pop.querySelector('.rank-picker-div-note');
            if (!canHaveDiv) {
                if (!noteEl) {
                    noteEl = document.createElement('div');
                    noteEl.className = 'rank-picker-div-note';
                    noteEl.textContent = 'No divisions for SSL / Unranked';
                    pop.querySelector('.rank-picker-div-section')?.appendChild(noteEl);
                }
            } else if (noteEl) {
                noteEl.remove();
            }

            if (target === '__add__') {
                fakeRanksAddFormState.tier = tier;
                fakeRanksAddFormState.mmr = clampMmr(meta.mmr);
                if (!canHaveDiv) fakeRanksAddFormState.division = 0;
                syncFakeRanksAddFormUi();
            } else {
                ensureFakeRanksEntry(target, tier);
                fakeRanksPlaylistState[target].tier = tier;
                fakeRanksPlaylistState[target].mmr = clampMmr(meta.mmr);
                if (!canHaveDiv) fakeRanksPlaylistState[target].division = 0;
                renderFakeRanksQueue();
            }
        });
    });

    const rect = anchorEl.getBoundingClientRect();
    const popWidth = 290;
    const popHeight = 380;
    const pad = 10;

    let top = rect.bottom + 6;
    if (top + popHeight > window.innerHeight && rect.top - popHeight - 6 >= 0) {
        top = rect.top - popHeight - 6;
    } else {
        top = Math.min(top, Math.max(pad, window.innerHeight - popHeight - pad));
    }

    let left = rect.left;
    if (left + popWidth > window.innerWidth - pad) {
        left = Math.max(pad, window.innerWidth - popWidth - pad);
    }

    pop.style.top = `${Math.max(pad, Math.round(top))}px`;
    pop.style.left = `${Math.max(pad, Math.round(left))}px`;
    pop.classList.remove('hidden');
}

function closeFakeRanksPicker() {
    document.getElementById('fake-ranks-picker-popover')?.classList.add('hidden');
    fakeRanksPickerTarget = null;
}

function fakeRanksPayloadFromUi() {
    const enabledEl = document.getElementById('fake-ranks-enabled');
    const seasonEl = document.getElementById('fake-ranks-season-level');
    const winsEl = document.getElementById('fake-ranks-season-wins');
    const enabled = !!enabledEl?.checked;
    const playlists = {};
    fakeRanksQueueOrder.forEach((id) => {
        const st = fakeRanksPlaylistState[id];
        if (!st) return;
        const mmrInput = document.querySelector(`.rank-queue-mmr-input[data-playlist="${id}"]`);
        const divSelect = document.querySelector(`.rank-queue-division-select[data-playlist="${id}"]`);
        const meta = rankMeta(st.tier);
        const rawMmr = mmrInput && mmrInput.value !== '' ? mmrInput.value : (st.mmr ?? meta.mmr);
        const mmrVal = clampMmr(rawMmr, meta.mmr);
        const divVal = divSelect ? (Number(divSelect.value) || 0) : (st.division ?? 0);
        st.division = divVal;
        playlists[id] = rankOverrideFromState(st.tier, mmrVal, divVal);
    });
    const fake_ranks = { enabled, playlists };
    const seasonRaw = seasonEl?.value?.trim() ?? '';
    const winsRaw = winsEl?.value?.trim() ?? '';
    if (seasonRaw !== '' || winsRaw !== '') {
        fake_ranks.reward_levels = {};
        if (seasonRaw !== '') {
            const level = Number(seasonRaw);
            if (Number.isFinite(level) && seasonRewardMeta(level)) {
                fake_ranks.reward_levels.season_level = level;
            }
        }
        if (winsRaw !== '') {
            const wins = clampSeasonLevelWins(winsRaw);
            if (wins !== null) fake_ranks.reward_levels.season_level_wins = wins;
        }
    }
    return fake_ranks;
}

function applyLegacyDefaultToPlaylists(fr) {
    const def = fr.default;
    if (!def) return;
    RANK_PLAYLISTS.forEach(({ id }) => {
        if (fr.playlists?.[id] || fakeRanksPlaylistState[id]) return;
        const tier = tierFromOverride(def);
        fakeRanksPlaylistState[id] = {
            tier,
            mmr: mmrFromOverride(def, tier),
            division: Number(def.division) || 0,
        };
        if (!fakeRanksQueueOrder.includes(id)) fakeRanksQueueOrder.push(id);
    });
}

function loadFakeRanksFromSaved(saved) {
    buildSeasonRewardSelect();
    const fr = saved?.fake_ranks || (saved && ('enabled' in saved || saved.playlists || saved.reward_levels) ? saved : {});
    const enabledEl = document.getElementById('fake-ranks-enabled');
    const seasonEl = document.getElementById('fake-ranks-season-level');
    const winsEl = document.getElementById('fake-ranks-season-wins');
    if (enabledEl) {
        enabledEl.checked = !!fr.enabled;
        syncNameSpoofSwitchAria(enabledEl);
    }
    fakeRanksPlaylistState = {};
    fakeRanksQueueOrder = [];
    if (fr.playlists && typeof fr.playlists === 'object') {
        Object.entries(fr.playlists).forEach(([id, ov]) => {
            const tier = tierFromOverride(ov);
            fakeRanksPlaylistState[id] = {
                tier,
                mmr: clampMmr(mmrFromOverride(ov, tier)),
                division: Number(ov.division) || 0,
            };
            fakeRanksQueueOrder.push(id);
        });
    }
    applyLegacyDefaultToPlaylists(fr);
    fakeRanksAddFormState = { tier: 19, mmr: clampMmr(rankMeta(19).mmr), division: 0 };
    if (seasonEl) seasonEl.value = '';
    if (winsEl) winsEl.value = '';
    if (fr.reward_levels) {
        if (Number.isFinite(fr.reward_levels.season_level) && seasonEl) {
            const level = Math.round(fr.reward_levels.season_level);
            if (seasonRewardMeta(level)) {
                seasonEl.value = String(level);
            }
        }
        if (Number.isFinite(fr.reward_levels.season_level_wins) && winsEl) {
            const wins = clampSeasonLevelWins(fr.reward_levels.season_level_wins);
            if (wins !== null) winsEl.value = String(wins);
        }
    }
    syncFakeRanksAddFormUi();
    renderFakeRanksQueue();
}

function initRanksTab() {
    if (ranksTabReady) return;
    ranksTabReady = true;

    const enabledEl = document.getElementById('fake-ranks-enabled');
    const saveBtn = document.getElementById('fake-ranks-save-btn');
    if (!enabledEl || !saveBtn) return;

    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(FAKE_RANKS_KEY) || '{}'); } catch {  }
    loadFakeRanksFromSaved(saved);

    enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));

    document.getElementById('fake-ranks-add-rank-pick')?.addEventListener('click', (e) => {
        e.stopPropagation();
        openFakeRanksPicker('__add__', e.currentTarget);
    });
    const addDivEl = document.getElementById('fake-ranks-add-division');
    addDivEl?.addEventListener('change', (e) => {
        fakeRanksAddFormState.division = Number(e.target.value) || 0;
    });
    const addMmrEl = document.getElementById('fake-ranks-add-mmr');
    addMmrEl?.addEventListener('input', (e) => {
        const val = e.target.value;
        if (val === '') {
            fakeRanksAddFormState.mmr = null;
            return;
        }
        let n = Number(val);
        if (Number.isFinite(n)) {
            if (n < MMR_MIN) {
                n = MMR_MIN;
                e.target.value = String(MMR_MIN);
            }
            fakeRanksAddFormState.mmr = n;
        }
    });
    addMmrEl?.addEventListener('blur', (e) => {
        const meta = rankMeta(fakeRanksAddFormState.tier);
        const clamped = clampMmr(e.target.value, meta.mmr);
        e.target.value = String(clamped);
        fakeRanksAddFormState.mmr = clamped;
    });
    document.getElementById('fake-ranks-add-btn')?.addEventListener('click', addFakeRanksPlaylistFromForm);
    document.getElementById('fake-ranks-remove-all-btn')?.addEventListener('click', removeAllFakeRanksPlaylists);

    document.addEventListener('click', (e) => {
        if (!e.target.closest('.rank-picker-popover')
            && !e.target.closest('.rank-playlist-pick')
            && !e.target.closest('.rank-queue-edit-btn')
            && !e.target.closest('.rank-queue-rank-wrap')) {
            closeFakeRanksPicker();
        }
    });

    saveBtn.addEventListener('click', async () => {
        if (isAppLoading() || spoofSaveInFlight) return;
        const enabled = !!enabledEl.checked;
        const fake_ranks = fakeRanksPayloadFromUi();
        const hasPlaylists = fake_ranks.playlists && Object.keys(fake_ranks.playlists).length > 0;
        const hasRewardLevels = fake_ranks.reward_levels && (
            Number.isFinite(fake_ranks.reward_levels.season_level)
            || Number.isFinite(fake_ranks.reward_levels.season_level_wins)
        );
        if (enabled && !hasPlaylists && !hasRewardLevels) {
            showToast('Add at least one playlist override, set season reward, or turn off fake ranks.', 'error');
            return;
        }
        try {

            localStorage.setItem(FAKE_RANKS_KEY, JSON.stringify({ fake_ranks }));
            await runToolSave(saveBtn, 'fake ranks', { fake_ranks }, { enabled });
            flashButtonLabel(saveBtn, enabled ? 'Saved' : 'Saved (off)');
            if (!enabled) {
                showToast('Fake ranks off.', 'success');
            } else if (!psynetProxyRunning) {
                showToast('Fake ranks saved.', 'success');
            }
        } catch (e) {
            showToast(String(e), 'error');
        }
    });
}

let cameraTabReady = false;

function cameraLimitFromUi(axis) {
    const minEl = document.getElementById(`camera-${axis}-min`);
    const maxEl = document.getElementById(`camera-${axis}-max`);
    const intEl = document.getElementById(`camera-${axis}-interval`);
    const def = DEFAULT_CAMERA_LIMITS[axis];
    let min = Number(minEl?.value);
    let max = Number(maxEl?.value);
    let interval = Number(intEl?.value);
    if (!Number.isFinite(min) || !Number.isFinite(max) || (min <= 0 && max <= 0)) {
        return { ...def };
    }
    if (!Number.isFinite(interval) || interval <= 0) interval = def.interval;
    if (max < min) max = min;
    return { min, max, interval };
}

function setCameraLimitUi(axis, lim) {
    const def = DEFAULT_CAMERA_LIMITS[axis];
    const l = lim && typeof lim === 'object' ? lim : def;
    const min = Number.isFinite(l.min) ? l.min : def.min;
    const max = Number.isFinite(l.max) && l.max > 0 ? l.max : def.max;
    const interval = Number.isFinite(l.interval) && l.interval > 0 ? l.interval : def.interval;
    const minEl = document.getElementById(`camera-${axis}-min`);
    const maxEl = document.getElementById(`camera-${axis}-max`);
    const intEl = document.getElementById(`camera-${axis}-interval`);
    if (minEl) minEl.value = String(min);
    if (maxEl) maxEl.value = String(max);
    if (intEl) intEl.value = String(interval);
}

function applyCameraDefaultsToUi() {
    setCameraLimitUi('fov', DEFAULT_CAMERA_LIMITS.fov);
    setCameraLimitUi('height', DEFAULT_CAMERA_LIMITS.height);
    setCameraLimitUi('distance', DEFAULT_CAMERA_LIMITS.distance);
}

function cameraSpoofPayloadFromUi() {
    return {
        enabled: !!document.getElementById('camera-spoof-enabled')?.checked,
        fov: cameraLimitFromUi('fov'),
        height: cameraLimitFromUi('height'),
        distance: cameraLimitFromUi('distance'),
    };
}

function loadCameraFromSaved(saved) {
    const cam = saved.camera_spoof || {};
    const enabledEl = document.getElementById('camera-spoof-enabled');
    if (enabledEl) {
        enabledEl.checked = !!cam.enabled;
        syncNameSpoofSwitchAria(enabledEl);
    }
    setCameraLimitUi('fov', cam.fov);
    setCameraLimitUi('height', cam.height);
    setCameraLimitUi('distance', cam.distance);
}

function initCameraTab() {
    const enabledEl = document.getElementById('camera-spoof-enabled');
    const saveBtn = document.getElementById('camera-save-btn');
    if (!enabledEl || !saveBtn) return;

    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(CAMERA_SPOOF_KEY) || '{}'); } catch {  }
    if (!saved.camera_spoof) {
        applyCameraDefaultsToUi();
        if (enabledEl) {
            enabledEl.checked = false;
            syncNameSpoofSwitchAria(enabledEl);
        }
    } else {
        loadCameraFromSaved(saved);
    }

    if (cameraTabReady) return;
    cameraTabReady = true;

    enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));
    document.getElementById('camera-reset-defaults-btn')?.addEventListener('click', () => {
        if (isAppLoading()) return;
        applyCameraDefaultsToUi();
        showToast('Restored defaults', 'success');
    });

    saveBtn.addEventListener('click', async () => {
        if (isAppLoading() || spoofSaveInFlight) return;
        const camera_spoof = cameraSpoofPayloadFromUi();
        try {
            localStorage.setItem(CAMERA_SPOOF_KEY, JSON.stringify({ camera_spoof }));
            await runToolSave(saveBtn, 'camera', { camera_spoof }, { enabled: camera_spoof.enabled });
            flashButtonLabel(saveBtn, camera_spoof.enabled ? 'Saved' : 'Saved (off)');
            if (camera_spoof.enabled) {
                showToast('Camera limits saved. Restart Rocket League.', 'success');
            } else {
                showToast('Camera limits off.', 'success');
            }
        } catch (e) {
            showToast(String(e), 'error');
        }
    });
}

function nameSpoofPayloadFromUi() {
    const enabled = !!document.getElementById('name-spoof-enabled')?.checked;
    const real_name = (document.getElementById('name-spoof-real')?.value || '').trim();
    const display_name = (document.getElementById('name-spoof-display')?.value || '').trim();
    const player_id = (document.getElementById('name-spoof-player-id')?.value || '').trim();
    return {
        enabled,
        real_name: real_name || undefined,
        display_name,
        player_id: player_id || undefined,
    };
}

function initNamesTab() {
    const enabledEl = document.getElementById('name-spoof-enabled');
    const realEl = document.getElementById('name-spoof-real');
    const displayEl = document.getElementById('name-spoof-display');
    const playerIdEl = document.getElementById('name-spoof-player-id');
    const saveBtn = document.getElementById('name-spoof-save-btn');
    if (!enabledEl || !saveBtn) return;

    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(NAME_SPOOF_KEY) || '{}'); } catch {}
    const ns = saved.name_spoof || {};
    enabledEl.checked = !!ns.enabled;
    syncNameSpoofSwitchAria(enabledEl);
    if (realEl) realEl.value = ns.real_name || '';
    if (displayEl) displayEl.value = ns.display_name || '';
    if (playerIdEl) playerIdEl.value = ns.player_id || '';

    const refreshLearnedIdentity = () => {
        try {
            invoke('get_learned_identity').then((ident) => {
                if (ident) {
                    if (ident.real_name && realEl && !realEl.value) {
                        realEl.value = ident.real_name;
                    }
                    if (ident.player_id && playerIdEl && playerIdEl.value !== ident.player_id) {
                        playerIdEl.value = ident.player_id;
                        try {
                            const cur = JSON.parse(localStorage.getItem(NAME_SPOOF_KEY) || '{}');
                            if (cur.name_spoof) {
                                cur.name_spoof.player_id = ident.player_id;
                                localStorage.setItem(NAME_SPOOF_KEY, JSON.stringify(cur));
                            }
                        } catch {}
                    }
                }
            }).catch(() => {});
        } catch {}
    };

    refreshLearnedIdentity();

    const updateSteamUiState = async () => {
        try {
            const cfg = await invoke('get_config').catch(() => ({}));
            const gDir = document.getElementById('game-dir')?.value || cfg.game_dir || '';
            const isSteam = isSteamGameDir(gDir);
            const steamBanner = document.getElementById('name-spoof-steam-banner');
            const nameCard = document.getElementById('name-spoof-card');
            if (steamBanner) steamBanner.style.display = isSteam ? 'flex' : 'none';
            if (enabledEl) {
                enabledEl.disabled = false;
                if (displayEl) displayEl.disabled = false;
                if (saveBtn) saveBtn.disabled = false;
                if (nameCard) nameCard.style.opacity = '1';
                syncNameSpoofSwitchAria(enabledEl);
            }
        } catch {}
    };

    updateSteamUiState();

    if (namesTabReady) return;
    namesTabReady = true;

    setInterval(refreshLearnedIdentity, 3000);
    setInterval(updateSteamUiState, 3000);

    enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));

    saveBtn.addEventListener('click', async () => {
        if (isAppLoading() || spoofSaveInFlight) return;
        const name_spoof = nameSpoofPayloadFromUi();
        if (name_spoof.enabled && !name_spoof.display_name) {
            showToast('Enter a display name before enabling name spoof.', 'error');
            return;
        }
        try {
            localStorage.setItem(NAME_SPOOF_KEY, JSON.stringify({ name_spoof }));
            await runToolSave(saveBtn, 'name', { name_spoof }, { enabled: name_spoof.enabled });
            flashButtonLabel(saveBtn, name_spoof.enabled ? 'Saved' : 'Saved (off)');
            if (name_spoof.enabled) {
                showToast(`Name spoof active: ${name_spoof.display_name}.`, 'success');
            } else {
                showToast('Name spoof disabled.', 'success');
            }
        } catch (e) {
            showToast(String(e), 'error');
        }
    });
}

let creditsTabReady = false;
function initCreditsTab() {
    const enabledEl = document.getElementById('credit-spoof-enabled');
    const amountEl = document.getElementById('credit-spoof-amount');
    const tourneyEl = document.getElementById('credit-spoof-tournament-amount');
    const badgeEl = document.getElementById('credit-badge-preview');
    const saveBtn = document.getElementById('credit-spoof-save-btn');
    if (!enabledEl || !saveBtn) return;

    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(CREDIT_SPOOF_KEY) || '{}'); } catch {}
    const cs = saved.credit_spoof || {};
    enabledEl.checked = !!cs.enabled;
    syncNameSpoofSwitchAria(enabledEl);
    const cVal = Number(cs.amount) || 100000;
    const tVal = Number(cs.tournament_amount) || 100000;
    if (amountEl) amountEl.value = String(cVal);
    if (tourneyEl) tourneyEl.value = String(tVal);
    if (badgeEl) badgeEl.textContent = `${cVal.toLocaleString()} Credits`;

    const updateBadge = () => {
        const val = Math.max(0, Math.min(999999999, Number(amountEl?.value) || 0));
        if (badgeEl) badgeEl.textContent = `${val.toLocaleString()} Credits`;
    };

    if (creditsTabReady) return;
    creditsTabReady = true;

    amountEl?.addEventListener('input', updateBadge);

    document.querySelectorAll('.preset-pill-btn[data-credit-val]').forEach((btn) => {
        btn.onclick = () => {
            if (amountEl) {
                amountEl.value = btn.dataset.creditVal;
                updateBadge();
            }
        };
    });

    enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));

    saveBtn.onclick = async () => {
        if (isAppLoading() || spoofSaveInFlight) return;
        const enabled = !!enabledEl.checked;
        const amount = Math.max(0, Math.min(999999999, Number(amountEl?.value) || 100000));
        const tournament_amount = Math.max(0, Math.min(999999999, Number(tourneyEl?.value) || 100000));
        const credit_spoof = { enabled, amount, tournament_amount };
        try {
            localStorage.setItem(CREDIT_SPOOF_KEY, JSON.stringify({ credit_spoof }));
            await runToolSave(saveBtn, 'credit', { credit_spoof }, { enabled });
            flashButtonLabel(saveBtn, enabled ? 'Saved' : 'Saved (off)');
            if (enabled) {
                showToast(`Credits spoofed: ${amount.toLocaleString()} Item Shop / ${tournament_amount.toLocaleString()} Tournament.`, 'success');
            } else {
                showToast('Credit spoof disabled.', 'success');
            }
        } catch (e) {
            showToast(String(e), 'error');
        }
    };
}

let leaderboardTabReady = false;
function initLeaderboardTab() {
    const enabledEl = document.getElementById('leaderboard-spoof-enabled');
    const syncEl = document.getElementById('leaderboard-spoof-sync');
    const rankEl = document.getElementById('leaderboard-spoof-rank');
    const mmrEl = document.getElementById('leaderboard-spoof-mmr');
    const customFields = document.getElementById('leaderboard-custom-fields');
    const saveBtn = document.getElementById('leaderboard-spoof-save-btn');
    if (!enabledEl || !saveBtn) return;

    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(LEADERBOARD_SPOOF_KEY) || '{}'); } catch {}
    const lb = saved.leaderboard_spoof || {};
    enabledEl.checked = !!lb.enabled;
    syncNameSpoofSwitchAria(enabledEl);
    if (syncEl) {
        syncEl.checked = lb.sync_from_fake_ranks !== false;
        syncNameSpoofSwitchAria(syncEl);
        if (customFields) customFields.style.display = syncEl.checked ? 'none' : 'block';
    }
    if (rankEl) rankEl.value = lb.custom_rank != null ? String(lb.custom_rank) : '';
    if (mmrEl) mmrEl.value = lb.custom_mmr != null ? String(lb.custom_mmr) : '2150';

    if (leaderboardTabReady) return;
    leaderboardTabReady = true;

    enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));
    syncEl?.addEventListener('change', () => {
        syncNameSpoofSwitchAria(syncEl);
        if (customFields) customFields.style.display = syncEl.checked ? 'none' : 'block';
    });

    saveBtn.onclick = async () => {
        if (isAppLoading() || spoofSaveInFlight) return;
        const enabled = !!enabledEl.checked;
        const sync_from_fake_ranks = syncEl ? !!syncEl.checked : true;
        const rankNum = rankEl ? Math.floor(Number(rankEl.value)) : 0;
        const custom_rank = rankNum >= 1 ? Math.min(100, rankNum) : undefined;
        const custom_mmr = mmrEl ? Math.max(0, Number(mmrEl.value) || 2150) : 2150;
        const leaderboard_spoof = {
            enabled,
            sync_from_fake_ranks,
            custom_rank: !sync_from_fake_ranks ? custom_rank : undefined,
            custom_mmr: !sync_from_fake_ranks ? custom_mmr : undefined,
        };
        try {
            localStorage.setItem(LEADERBOARD_SPOOF_KEY, JSON.stringify({ leaderboard_spoof }));
            await runToolSave(saveBtn, 'leaderboard', { leaderboard_spoof }, { enabled });
            flashButtonLabel(saveBtn, enabled ? 'Saved' : 'Saved (off)');
            if (enabled) {
                showToast(
                    sync_from_fake_ranks
                        ? 'Leaderboard spoof active (synced with Fake Ranks).'
                        : custom_rank
                            ? `Leaderboard spoof active: Rank #${custom_rank}.`
                            : `Leaderboard spoof active: ${custom_mmr} MMR.`,
                    'success'
                );
            } else {
                showToast('Leaderboard spoof disabled.', 'success');
            }
        } catch (e) {
            showToast(String(e), 'error');
        }
    };
}

const COMMUNITY_ALPHACONSOLE_DECALS = [
    {
        id: '3994',
        name: 'NRG Esports (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'RLCS Esports Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_nrg_tc_t.png',
        previewColor: 'linear-gradient(135deg, #0a0a0a, #e60000)',
        description: 'Official NRG RLCS competition decal with matte black finish and red accents.',
        wanted_id: '3994'
    },
    {
        id: '3883',
        name: 'Cloud9 (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'RLCS Legacy Champions',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_cloud9_esports_t.png',
        previewColor: 'linear-gradient(135deg, #001f3f, #0074d9)',
        description: 'Legendary Cloud9 World Championship sky blue & white team livery.',
        wanted_id: '3883'
    },
    {
        id: '3842',
        name: 'G2 Esports (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'RLCS Esports Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/grain_g2esports_home_t.png',
        previewColor: 'linear-gradient(135deg, #1a1a1a, #ff1a1a)',
        description: 'Iconic samurai crest in high-contrast carbon black and scarlet red.',
        wanted_id: '3842'
    },
    {
        id: '4051',
        name: 'Team Vitality (Dominus)',
        car: 'Dominus',
        carId: 403,
        author: 'RLCS World Champions',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/grain_teamvitality_home_t.png',
        previewColor: 'linear-gradient(135deg, #111111, #ffcc00)',
        description: 'V-Hive bumblebee gold and matte obsidian championship styling.',
        wanted_id: '4051'
    },
    {
        id: '5473',
        name: 'Team BDS (Dominus)',
        car: 'Dominus',
        carId: 403,
        author: 'RLCS Esports Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_musclecar_teambds_esports_t.png',
        previewColor: 'linear-gradient(135deg, #001829, #00a8ff)',
        description: 'Team BDS official competition dynamic wave pattern in electric cyan.',
        wanted_id: '5473'
    },
    {
        id: '4989',
        name: 'Interstellar',
        car: 'Universal',
        carId: 23,
        author: 'Black Market Universal',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/interstellar_t.png',
        previewColor: 'linear-gradient(135deg, #0b001a, #6a0dad)',
        description: 'Cosmic nebula with animated drifting star clusters and space clouds.',
        wanted_id: '4989'
    },
    {
        id: '1435',
        name: 'Heatwave',
        car: 'Universal',
        carId: 23,
        author: 'Black Market Universal',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_heatwave_psp_t.png',
        previewColor: 'linear-gradient(135deg, #330000, #ff4500)',
        description: 'Animated rising thermal heat lines crawling across car chassis.',
        wanted_id: '1435'
    },
    {
        id: '2854',
        name: 'Dissolver',
        car: 'Universal',
        carId: 23,
        author: 'Black Market Universal',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_gusher_t.png',
        previewColor: 'linear-gradient(135deg, #002233, #00d4ff)',
        description: 'Hypnotic liquid energy waves disintegrating from front to rear bumper.',
        wanted_id: '2854'
    },
    {
        id: '2966',
        name: 'Fire God',
        car: 'Universal',
        carId: 23,
        author: 'Black Market Universal',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_charred_t.png',
        previewColor: 'linear-gradient(135deg, #2b0c00, #ff6600)',
        description: 'Raging animated wildfire inferno engulfing vehicle panels.',
        wanted_id: '2966'
    },
    {
        id: '302',
        name: 'Flames (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'Stock Octane Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_flames_t.png',
        previewColor: 'linear-gradient(135deg, #300, #f80)',
        description: 'Classic hot-rod flame licks racing down hood and fenders.',
        wanted_id: '302'
    },
    {
        id: '303',
        name: 'Lightning (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'Stock Octane Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_lightning_t.png',
        previewColor: 'linear-gradient(135deg, #001f3f, #00f2fe)',
        description: 'High-voltage electric lightning strikes radiating across the roof.',
        wanted_id: '303'
    },
    {
        id: '306',
        name: 'Stripes (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'Stock Octane Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_stripes_t.png',
        previewColor: 'linear-gradient(135deg, #1c1c1c, #eee)',
        description: 'Twin rally racing stripes running center-line over hood and spoiler.',
        wanted_id: '306'
    },
    {
        id: '307',
        name: 'Tech (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'Stock Octane Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_tech_t.png',
        previewColor: 'linear-gradient(135deg, #002b36, #268bd2)',
        description: 'Geometric digital cyber pattern with sharp circuit lines.',
        wanted_id: '307'
    },
    {
        id: '304',
        name: 'Skulls (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'Stock Octane Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_skulls_t.png',
        previewColor: 'linear-gradient(135deg, #111, #555)',
        description: 'Aggressive street graffiti skull graphics with splatter detailing.',
        wanted_id: '304'
    },
    {
        id: '305',
        name: 'Stars (Octane)',
        car: 'Octane',
        carId: 23,
        author: 'Stock Octane Series',
        thumbnail: 'https://api.velocityrl.tech/thumbnails/skin_octane_stars_t.png',
        previewColor: 'linear-gradient(135deg, #1a0033, #e056fd)',
        description: 'Starlight galaxy constellations over dark metallic paintwork.',
        wanted_id: '305'
    }
];

const COMMUNITY_BOOST_METERS = [
    {
        id: 'circular_neon',
        name: 'Circular Neon Ring',
        author: 'AlphaConsole Team',
        type: 'Circular HUD',
        gradient: 'linear-gradient(90deg, #00f2fe, #4facfe)',
        accent: '#00f2fe',
        description: 'Futuristic glowing neon cyan ring wrapping around the boost count.'
    },
    {
        id: 'cyberpunk_blue',
        name: 'Cyberpunk Hex Mesh',
        author: 'NexusStudio',
        type: 'Digital HUD',
        gradient: 'linear-gradient(90deg, #00e5ff, #7c4dff)',
        accent: '#00e5ff',
        description: 'High-tech electric blue and violet hex readout with boost warning.'
    },
    {
        id: 'digital_crimson',
        name: 'Digital Crimson Gauge',
        author: 'Pulse Modding',
        type: 'Racing Gauge',
        gradient: 'linear-gradient(90deg, #ff1744, #d50000)',
        accent: '#ff1744',
        description: 'Aggressive race-car red cluster with bold high-contrast numbers.'
    },
    {
        id: 'minimal_clean',
        name: 'Minimal Clean Bar',
        author: 'MinimalistRL',
        type: 'Competitive Flat',
        gradient: 'linear-gradient(90deg, #00e676, #1de9b6)',
        accent: '#00e676',
        description: 'Ultra-thin, zero-distraction emerald gradient bar for competitive focus.'
    },
    {
        id: 'retro_synthwave',
        name: 'Retro Synthwave 84',
        author: 'VaporModz',
        type: 'Stylized HUD',
        gradient: 'linear-gradient(90deg, #f50057, #ff9100)',
        accent: '#f50057',
        description: 'Sunset magenta into golden amber with retro 80s arcade glow.'
    },
    {
        id: 'golden_hex',
        name: 'Golden Champion RPM',
        author: 'CrownRL',
        type: 'Tachometer',
        gradient: 'linear-gradient(90deg, #ffd700, #ff8c00)',
        accent: '#ffd700',
        description: 'Prestigious metallic gold sweep meter inspired by luxury hypercars.'
    },
    {
        id: 'void_pulse',
        name: 'Void Nebula Arc',
        author: 'CosmicMods',
        type: 'Radial Arc',
        gradient: 'linear-gradient(90deg, #9c27b0, #673ab7)',
        accent: '#9c27b0',
        description: 'Deep cosmic purple arc with ambient energy shimmer.'
    }
];

let decalsTabReady = false;

function initDecalsTab() {
    const enabledEl = document.getElementById('custom-decal-enabled');
    const carBadge = document.getElementById('decal-detected-car-badge');
    const carSelect = document.getElementById('decal-target-car-select');
    const nameInput = document.getElementById('decal-name-input');
    const donorSearchInput = document.getElementById('decal-donor-search');
    const donorSelect = document.getElementById('decal-donor-item-select');
    const dropzone = document.getElementById('decal-dropzone');
    const jsonInput = document.getElementById('decal-json-file');
    const swapBtn = document.getElementById('decal-swap-btn');
    const urlInput = document.getElementById('decal-url-input');
    const urlDownloadBtn = document.getElementById('decal-url-download-btn');

    const tabLibraryBtn = document.getElementById('decal-tab-library-btn');
    const tabImportBtn = document.getElementById('decal-tab-import-btn');
    const libraryView = document.getElementById('decal-library-view');
    const importView = document.getElementById('decal-import-view');
    const libraryGrid = document.getElementById('decal-library-grid');

    if (!enabledEl) return;

    let catalogItems = [];
    let currentCarDecals = [];

    const switchSubTab = (tab) => {
        if (tab === 'library') {
            tabLibraryBtn?.classList.add('active');
            tabImportBtn?.classList.remove('active');
            if (libraryView) libraryView.style.display = 'block';
            if (importView) importView.style.display = 'none';
            renderDecalLibrary();
        } else {
            tabImportBtn?.classList.add('active');
            tabLibraryBtn?.classList.remove('active');
            if (libraryView) libraryView.style.display = 'none';
            if (importView) importView.style.display = 'block';
        }
    };

    if (tabLibraryBtn) tabLibraryBtn.onclick = () => switchSubTab('library');
    if (tabImportBtn) tabImportBtn.onclick = () => switchSubTab('import');

    const renderDecalLibrary = () => {
        if (!libraryGrid) return;
        libraryGrid.innerHTML = `
            <div style="grid-column: 1 / -1; text-align: center; padding: 48px 20px; color: var(--muted); background: rgba(255,255,255,0.015); border: 1px dashed var(--border); border-radius: 8px;">
                <div style="font-size: 15px; font-weight: 600; color: var(--text); margin-bottom: 6px;">No custom Decals installed</div>
                <div style="font-size: 12.5px; color: var(--text-secondary);">Go to the Import tab to install a custom decal. Compatible with AlphaConsole (.zip, .json, or .png).</div>
            </div>
        `;
    };

    const renderDonorOptions = (filterQuery = '') => {
        const q = filterQuery.toLowerCase().trim();
        const filtered = q
            ? currentCarDecals.filter(d => {
                if (!d) return false;
                const name = (d.LongLabel || d.long_label || d.Product || d.product || '').toLowerCase();
                return name.includes(q);
            })
            : currentCarDecals;

        const optionsHtml = filtered.length === 0
            ? '<option value="">No matching decals found</option>'
            : filtered.map(d => {
                if (!d) return '';
                const name = d.LongLabel || d.long_label || `${d.Product || d.product || 'Decal'} (${d.Slot || d.slot || ''})`;
                return `<option value="${d.ID || d.id}">${escHtml(name)}</option>`;
            }).join('');

        if (donorSelect) donorSelect.innerHTML = optionsHtml;
    };

    const loadDonorDecals = async (carId) => {
        try {
            if (!catalogItems || catalogItems.length === 0) {
                const raw = await invoke('get_items');
                catalogItems = (Array.isArray(raw) ? raw : (raw?.items || raw?.Items || [])).filter(Boolean);
            }
            const carName = (carId === 4284 ? 'fennec' : carId === 403 ? 'dominus' : carId === 1624 ? 'breakout' : carId === 1151 ? 'skyline' : 'octane');
            
            currentCarDecals = catalogItems.filter(item => {
                if (!item) return false;
                const s = (item.Slot || item.slot || '').toLowerCase();
                if (s !== 'decal') return false;
                const p = (item.Product || item.product || '').toLowerCase();
                const l = (item.LongLabel || item.long_label || '').toLowerCase();
                const pkg = (item.AssetPackage || item.asset_package || '').toLowerCase();
                return p.includes(carName) || l.includes(carName) || pkg.includes(carName) || (carName === 'fennec' && pkg.includes('grain')) || (carName === 'dominus' && pkg.includes('musclecar')) || (carName === 'octane' && (pkg.includes('octane') || !pkg.includes('_')));
            });

            renderDonorOptions(donorSearchInput?.value || '');
        } catch (err) {
            console.error('Failed to load donor decals:', err);
        }
    };

    const refreshDetectedCar = async () => {
        try {
            const car = await invoke('get_detected_car_body');
            if (car && carBadge) {
                carBadge.textContent = car.car_name;
            }
            const activeCarId = car ? car.car_id : 23;
            loadDonorDecals(activeCarId);
        } catch {}
    };

    const loadDecalConfig = async () => {
        try {
            const cfg = await invoke('get_custom_decal_config');
            if (cfg) {
                enabledEl.checked = !!cfg.enabled;
                syncNameSpoofSwitchAria(enabledEl);
                if (cfg.decal_name && nameInput) nameInput.value = cfg.decal_name;
                if (cfg.car_id && carSelect) {
                    carSelect.value = String(cfg.car_id);
                    loadDonorDecals(cfg.car_id);
                }
            }
        } catch {}
    };

    if (decalsTabReady) return;
    decalsTabReady = true;

    refreshDetectedCar();
    loadDecalConfig();
    renderDecalLibrary();

    enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));
    donorSearchInput?.addEventListener('input', (e) => renderDonorOptions(e.target.value));
    carSelect?.addEventListener('change', (e) => {
        const val = e.target.value;
        const carId = val === 'auto' ? 23 : parseInt(val, 10);
        loadDonorDecals(carId);
    });

    if (urlDownloadBtn && urlInput) {
        urlDownloadBtn.addEventListener('click', async () => {
            const url = urlInput.value.trim();
            if (!url) {
                showToast('Please enter an AlphaConsole package URL (.zip or .json)', 'error');
                return;
            }
            urlDownloadBtn.disabled = true;
            urlDownloadBtn.textContent = 'Fetching…';
            showToast('Downloading and parsing AlphaConsole package…', 'success');
            try {
                const parsed = await invoke('download_decal_from_url', { url });
                if (nameInput && parsed.decal_name) nameInput.value = parsed.decal_name;
                if (carBadge && parsed.car_name) carBadge.textContent = parsed.car_name;
                if (carSelect && parsed.car_id) {
                    carSelect.value = String(parsed.car_id);
                    loadDonorDecals(parsed.car_id);
                }
                enabledEl.checked = true;
                syncNameSpoofSwitchAria(enabledEl);
                showToast(`Loaded AlphaConsole decal: ${parsed.decal_name || 'Custom Decal'}`, 'success');
            } catch (err) {
                showToast(`URL Import Failed: ${err}`, 'error');
            } finally {
                urlDownloadBtn.disabled = false;
                urlDownloadBtn.textContent = 'Fetch & Apply';
            }
        });
    }

    if (dropzone && jsonInput) {
        dropzone.addEventListener('click', () => jsonInput.click());
        jsonInput.addEventListener('change', async (e) => {
            const file = e.target.files?.[0];
            if (file) {
                if (nameInput) nameInput.value = file.name.replace(/\.[^/.]+$/, '');
                showToast(`Selected "${file.name}"`, 'success');
            }
        });
        dropzone.addEventListener('dragover', (e) => { e.preventDefault(); dropzone.classList.add('drag-over'); });
        dropzone.addEventListener('dragleave', () => { dropzone.classList.remove('drag-over'); });
        dropzone.addEventListener('drop', (e) => {
            e.preventDefault();
            dropzone.classList.remove('drag-over');
            const file = e.dataTransfer?.files?.[0];
            if (file) {
                if (nameInput) nameInput.value = file.name.replace(/\.[^/.]+$/, '');
                showToast(`Dropped "${file.name}"`, 'success');
            }
        });
    }

    if (swapBtn) {
        swapBtn.addEventListener('click', async () => {
            const donorId = parseInt(donorSelect?.value || '0', 10);
            if (!donorId) {
                showToast('Please select a donor decal from the list.', 'error');
                return;
            }
            swapBtn.disabled = true;
            swapBtn.textContent = 'Swapping Decal…';
            try {
                await invoke('swap_custom_decal_to_donor', {
                    donorItemId: donorId,
                    decalName: nameInput?.value?.trim() || 'Custom Decal',
                    diffuseBase64: null,
                    skinBase64: null,
                    roughnessBase64: null,
                    metallicBase64: null,
                    normalBase64: null,
                });
                showToast('Custom decal swapped successfully!', 'success');
            } catch (err) {
                showToast(`Swap failed: ${err}`, 'error');
            } finally {
                swapBtn.disabled = false;
                swapBtn.textContent = 'Swap Custom Decal';
            }
        });
    }
}

const BALL_SPOOF_KEY = 'velocityrl_ball_spoof';
let ballsTabReady = false;

function initBallsTab() {
    const enabledEl = document.getElementById('custom-ball-enabled');
    const tabLibraryBtn = document.getElementById('ball-tab-library-btn');
    const tabCustomBtn = document.getElementById('ball-tab-custom-btn');
    const libraryView = document.getElementById('ball-library-view');
    const customView = document.getElementById('ball-custom-view');
    const libraryGrid = document.getElementById('ball-library-grid');
    const dropzone = document.getElementById('ball-dropzone');
    const fileInput = document.getElementById('ball-file-input');
    const dropLabel = document.getElementById('ball-dropzone-label');
    const applyBtn = document.getElementById('ball-apply-btn');
    const resetBtn = document.getElementById('ball-reset-btn');
    const ballNameInput = document.getElementById('ball-name-input');
    const urlInput = document.getElementById('ball-url-input');
    const urlDlBtn = document.getElementById('ball-url-download-btn');

    if (!enabledEl) return;

    let customBallFile = null;

    const switchSubTab = (tab) => {
        if (tab === 'library') {
            tabLibraryBtn?.classList.add('active');
            tabCustomBtn?.classList.remove('active');
            if (libraryView) libraryView.style.display = 'block';
            if (customView) customView.style.display = 'none';
            renderBallLibrary();
        } else {
            tabCustomBtn?.classList.add('active');
            tabLibraryBtn?.classList.remove('active');
            if (libraryView) libraryView.style.display = 'none';
            if (customView) customView.style.display = 'block';
        }
    };

    if (tabLibraryBtn) tabLibraryBtn.onclick = () => switchSubTab('library');
    if (tabCustomBtn) tabCustomBtn.onclick = () => switchSubTab('custom');

    const renderBallLibrary = () => {
        if (!libraryGrid) return;
        libraryGrid.innerHTML = `
            <div style="grid-column: 1 / -1; text-align: center; padding: 48px 20px; color: var(--muted); background: rgba(255,255,255,0.015); border: 1px dashed var(--border); border-radius: 8px;">
                <div style="font-size: 15px; font-weight: 600; color: var(--text); margin-bottom: 6px;">No custom Balls installed</div>
                <div style="font-size: 12.5px; color: var(--text-secondary);">Go to the Import tab to install a custom ball skin. Compatible with AlphaConsole (.zip, .json, or .png).</div>
            </div>
        `;
    };

    if (dropzone && fileInput) {
        dropzone.onclick = () => fileInput.click();
        dropzone.ondragover = (e) => { e.preventDefault(); dropzone.style.borderColor = 'var(--accent)'; };
        dropzone.ondragleave = () => { dropzone.style.borderColor = 'var(--accent)'; };
        dropzone.ondrop = (e) => {
            e.preventDefault();
            dropzone.style.borderColor = 'var(--accent)';
            if (e.dataTransfer?.files?.[0]) {
                customBallFile = e.dataTransfer.files[0];
                if (dropLabel) dropLabel.textContent = `Selected: ${customBallFile.name}`;
                if (ballNameInput && !ballNameInput.value) {
                    ballNameInput.value = customBallFile.name.replace(/\.[^/.]+$/, '');
                }
            }
        };
        fileInput.onchange = () => {
            if (fileInput.files?.[0]) {
                customBallFile = fileInput.files[0];
                if (dropLabel) dropLabel.textContent = `Selected: ${customBallFile.name}`;
                if (ballNameInput && !ballNameInput.value) {
                    ballNameInput.value = customBallFile.name.replace(/\.[^/.]+$/, '');
                }
            }
        };
    }

    if (urlDlBtn && urlInput) {
        urlDlBtn.onclick = async () => {
            const url = urlInput.value.trim();
            if (!url) {
                showToast('Please enter an AlphaConsole ball texture package URL', 'error');
                return;
            }
            urlDlBtn.disabled = true;
            urlDlBtn.textContent = 'Downloading...';
            try {
                const pkg = await invoke('download_decal_from_url', { url });
                showToast(`Downloaded ball package "${pkg.name || 'custom_ball'}"!`, 'success');
                if (enabledEl) enabledEl.checked = true;
                const payload = { enabled: true, selected_id: 'custom_pkg', name: pkg.name };
                localStorage.setItem(BALL_SPOOF_KEY, JSON.stringify({ ball_spoof: payload }));
                await runToolSave(urlDlBtn, 'Ball skin URL', { ball_spoof: payload }, { enabled: true });
                urlDlBtn.textContent = 'Applied!';
            } catch (err) {
                showToast(formatError(err), 'error');
                urlDlBtn.textContent = 'Fetch & Apply';
            } finally {
                urlDlBtn.disabled = false;
            }
        };
    }

    if (applyBtn) {
        applyBtn.onclick = async () => {
            if (!customBallFile) {
                showToast('Please select or drop an AlphaConsole ball texture package (.zip, .json, or .png).', 'error');
                return;
            }
            const rename = ballNameInput?.value?.trim() || customBallFile.name.replace(/\.[^/.]+$/, '');
            try {
                applyBtn.disabled = true;
                applyBtn.textContent = 'Applying Ball...';
                const payload = {
                    enabled: true,
                    selected_id: 'custom_file',
                    name: rename,
                    filename: customBallFile.name
                };
                localStorage.setItem(BALL_SPOOF_KEY, JSON.stringify({ ball_spoof: payload }));
                await runToolSave(applyBtn, 'Custom ball file', { ball_spoof: payload }, { enabled: true });
                showToast(`Custom ball "${rename}" applied successfully!`, 'success');
                applyBtn.disabled = false;
                applyBtn.textContent = 'Apply Custom Ball';
            } catch (err) {
                showToast(`Failed to apply custom ball: ${err}`, 'error');
                applyBtn.disabled = false;
                applyBtn.textContent = 'Apply Custom Ball';
            }
        };
    }

    if (resetBtn) {
        resetBtn.onclick = async () => {
            customBallFile = null;
            if (enabledEl) enabledEl.checked = false;
            if (dropLabel) dropLabel.textContent = 'Drag and drop ball texture (.png / .dds) here';
            const payload = { enabled: false, selected_id: 'default' };
            localStorage.setItem(BALL_SPOOF_KEY, JSON.stringify({ ball_spoof: payload }));
            await runToolSave(resetBtn, 'Ball skin reset', { ball_spoof: payload }, { enabled: false });
            renderBallLibrary();
            showToast('Restored default Soccar ball.', 'success');
        };
    }

    if (ballsTabReady) return;
    ballsTabReady = true;

    renderBallLibrary();
}

function initCustomizationTab() {
    if (customizationTabReady) return;
    customizationTabReady = true;
    initNamesTab();
    initCreditsTab();
    initAvatarTab();
    initMiscTab();
    initDecalsTab();
    initTitleScreenPane();
    initLeaderboardTab();
    initDropsTab();
}

let avatarTabWired = false;
let currentAvatarSource = '';

const DEFAULT_AVATAR_SVG = `<svg class="avatar-default-svg" width="52" height="52" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 15C3 17.8284 3 19.2426 3.87868 20.1213C4.75736 21 6.17157 21 9 21H15C17.8284 21 19.2426 21 20.1213 20.1213C21 19.2426 21 17.8284 21 15"/><path d="M12 16V3M12 3L16 7.375M12 3L8 7.375"/></svg>`;

function initAvatarTab() {
    const urlInput = document.getElementById('avatar-url-input');
    const browseBtn = document.getElementById('avatar-file-browse-btn');
    const applyBtn = document.getElementById('avatar-apply-btn');
    const restoreBtn = document.getElementById('avatar-restore-btn');
    const previewDisplay = document.getElementById('avatar-preview-display');
    const uploadLabel = document.getElementById('avatar-upload-label');
    const statusText = document.getElementById('avatar-status-text');
    const dropzone = document.getElementById('avatar-dropzone');

    if (!applyBtn || !previewDisplay) return;

    function renderEmpty() {
        previewDisplay.innerHTML = DEFAULT_AVATAR_SVG;
        if (uploadLabel) uploadLabel.textContent = 'Upload a custom avatar';
        if (statusText) statusText.textContent = 'Click or drag & drop (PNG, JPG, WebP)';
    }

    function renderAvatar(src, label, status) {
        previewDisplay.innerHTML = '';
        const img = document.createElement('img');
        img.src = src;
        img.alt = 'Avatar';
        img.onerror = () => {
            renderEmpty();
        };
        previewDisplay.appendChild(img);
        if (uploadLabel && label) uploadLabel.textContent = label;
        if (statusText && status) statusText.textContent = status;
    }

    // Load saved avatar preview from localStorage if available
    const saved = localStorage.getItem('velocityrl_avatar_preview');
    if (saved && !currentAvatarSource) {
        currentAvatarSource = saved;
        if (saved.startsWith('data:image/')) {
            renderAvatar(saved, 'Active custom avatar', 'Cached in game files');
        } else {
            if (urlInput) urlInput.value = saved;
            renderAvatar(saved, 'Active custom avatar', 'Loaded from image URL');
        }
    } else if (!currentAvatarSource) {
        renderEmpty();
    }

    if (avatarTabWired) return;

    const loadOtherPfpsToggle = document.getElementById('load-other-pfps-toggle');

    async function checkSteamAuth() {
        try {
            const user = await invoke('get_authenticated_steam_user');
            const loginBtn = document.getElementById('steam-login-btn');
            const unlinkBtn = document.getElementById('steam-unlink-btn');
            const statusEl = document.getElementById('steam-auth-status');
            const otherPfpsEnabled = await invoke('get_load_other_pfps').catch(() => false);

            if (user && user.steam_id) {
                if (loginBtn) loginBtn.style.display = 'none';
                if (unlinkBtn) unlinkBtn.style.display = 'inline-block';
                if (statusEl) {
                    statusEl.innerHTML = `Linked: <strong style="color:var(--accent);">${escHtml(user.persona_name)}</strong>`;
                }
                if (loadOtherPfpsToggle) {
                    loadOtherPfpsToggle.checked = !!otherPfpsEnabled;
                }
                if (user.avatar_url && !currentAvatarSource) {
                    currentAvatarSource = user.avatar_url;
                    renderAvatar(user.avatar_url, `Steam: ${user.persona_name}`, 'Authenticated via Steam');
                    if (urlInput) urlInput.value = user.avatar_url;
                }
            } else {
                if (loginBtn) loginBtn.style.display = 'inline-block';
                if (unlinkBtn) unlinkBtn.style.display = 'none';
                if (statusEl) statusEl.textContent = 'Not linked';
                if (loadOtherPfpsToggle) {
                    loadOtherPfpsToggle.checked = false;
                }
            }
        } catch (e) {
            console.warn('Failed to query steam auth status:', e);
        }
    }

    checkSteamAuth();

    loadOtherPfpsToggle?.addEventListener('change', async (e) => {
        const user = await invoke('get_authenticated_steam_user').catch(() => null);
        if (loadOtherPfpsToggle.checked && (!user || !user.steam_id)) {
            loadOtherPfpsToggle.checked = false;
            showToast('Sign in with Steam first to enable loading other players\' profile pictures.', 'warning');
            const loginBtn = document.getElementById('steam-login-btn');
            loginBtn?.click();
            return;
        }
        try {
            await invoke('set_load_other_pfps_enabled', { enabled: loadOtherPfpsToggle.checked });
            showToast(loadOtherPfpsToggle.checked ? 'Load other pfps enabled.' : 'Load other pfps disabled.', 'info');
        } catch (err) {
            loadOtherPfpsToggle.checked = !loadOtherPfpsToggle.checked;
            showToast(String(err), 'error');
        }
    });

    const steamLoginBtn = document.getElementById('steam-login-btn');
    steamLoginBtn?.addEventListener('click', async () => {
        try {
            const url = await invoke('get_steam_login_url');
            if (window.__TAURI__?.shell?.open) {
                await window.__TAURI__.shell.open(url);
            } else {
                window.open(url, '_blank');
            }
            showToast('Steam login opened in your browser. Complete authentication to link.', 'info');
            let pollCount = 0;
            const pollInterval = setInterval(async () => {
                pollCount++;
                const user = await invoke('get_authenticated_steam_user');
                if (user && user.steam_id) {
                    clearInterval(pollInterval);
                    checkSteamAuth();
                    if (user.avatar_url) {
                        currentAvatarSource = user.avatar_url;
                        renderAvatar(user.avatar_url, `Steam: ${user.persona_name}`, 'Authenticated via Steam');
                        if (urlInput) urlInput.value = user.avatar_url;
                    }
                    showToast(`Linked Steam account: ${user.persona_name}`, 'success');
                } else if (pollCount > 60) {
                    clearInterval(pollInterval);
                }
            }, 2000);
        } catch (err) {
            showToast(`Failed to launch Steam login: ${err}`, 'error');
        }
    });

    const steamUnlinkBtn = document.getElementById('steam-unlink-btn');
    steamUnlinkBtn?.addEventListener('click', async () => {
        try {
            await invoke('clear_authenticated_steam_user');
            if (loadOtherPfpsToggle) {
                loadOtherPfpsToggle.checked = false;
            }
            showToast('Unlinked Steam account.', 'info');
            checkSteamAuth();
        } catch (err) {
            showToast(String(err), 'error');
        }
    });

    const steamInfoBtn = document.getElementById('steam-info-modal-btn');
    const steamInfoModal = document.getElementById('steam-info-modal');
    const steamInfoClose = document.getElementById('steam-info-close');
    const steamInfoGotIt = document.getElementById('steam-info-got-it-btn');

    steamInfoBtn?.addEventListener('click', () => {
        if (steamInfoModal) steamInfoModal.style.display = 'flex';
    });
    steamInfoClose?.addEventListener('click', () => {
        if (steamInfoModal) steamInfoModal.style.display = 'none';
    });
    steamInfoGotIt?.addEventListener('click', () => {
        if (steamInfoModal) steamInfoModal.style.display = 'none';
    });
    steamInfoModal?.addEventListener('click', (e) => {
        if (e.target === steamInfoModal) steamInfoModal.style.display = 'none';
    });

    // Clicks on the icon and label bubble up to the dropzone.
    let picking = false;
    const pickFile = async () => {
        if (picking) return;
        picking = true;
        try {
            const path = await openDialog({ multiple: false, title: 'Choose a profile picture', filters: [{ name: 'Image', extensions: ['png', 'jpg', 'jpeg', 'webp'] }] });
            if (!path) return;
            const dataUrl = await invoke('load_avatar_file', { path });
            currentAvatarSource = dataUrl;
            const name = String(path).split(/[\\/]/).pop();
            if (urlInput) urlInput.value = name;
            renderAvatar(dataUrl, 'Avatar ready to apply', name);
        } catch (err) {
            showToast(formatError(err), 'error');
        } finally {
            picking = false;
        }
    };
    dropzone?.addEventListener('click', pickFile);

    // Drag & drop support
    if (dropzone) {
        ['dragenter', 'dragover'].forEach(eventName => {
            dropzone.addEventListener(eventName, (e) => {
                e.preventDefault();
                e.stopPropagation();
                dropzone.classList.add('dragover');
            });
        });

        ['dragleave', 'drop'].forEach(eventName => {
            dropzone.addEventListener(eventName, (e) => {
                e.preventDefault();
                e.stopPropagation();
                dropzone.classList.remove('dragover');
            });
        });

        dropzone.addEventListener('drop', (e) => {
            const files = e.dataTransfer && e.dataTransfer.files;
            if (files && files.length > 0) {
                const file = files[0];
                const reader = new FileReader();
                reader.onload = (event) => {
                    const dataUrl = event.target.result;
                    currentAvatarSource = dataUrl;
                    if (urlInput) urlInput.value = file.name;
                    renderAvatar(dataUrl, 'Avatar ready to apply', `${file.name} (${Math.round(file.size / 1024)} KB)`);
                };
                reader.readAsDataURL(file);
            }
        });
    }

    let pathCheck = 0;
    urlInput?.addEventListener('input', async () => {
        const check = ++pathCheck;
        // "Copy as path" in Explorer puts quotes around the path.
        const val = urlInput.value.trim().replace(/^["']+|["']+$/g, '');
        if (val.startsWith('http://') || val.startsWith('https://') || val.startsWith('data:image/')) {
            currentAvatarSource = val;
            renderAvatar(val, 'Avatar URL ready', 'Click Apply to inject into game');
        } else if (/^(file:|[a-z]:[\\/]|[\\/])/i.test(val)) {
            currentAvatarSource = val;
            try {
                const dataUrl = await invoke('load_avatar_file', { path: val });
                if (check !== pathCheck || currentAvatarSource !== val) return;
                currentAvatarSource = dataUrl;
                renderAvatar(dataUrl, 'Avatar ready to apply', val.split(/[\\/]/).pop());
            } catch (err) {
                if (check !== pathCheck || currentAvatarSource !== val) return;
                renderEmpty();
                if (statusText) statusText.textContent = formatError(err);
            }
        } else if (!val) {
            currentAvatarSource = '';
            renderEmpty();
        }
    });

    browseBtn?.addEventListener('click', pickFile);

    applyBtn.addEventListener('click', async () => {
        const source = currentAvatarSource || urlInput?.value.trim();
        if (!source) {
            showToast('Please select an image file or enter an image URL first.', 'error');
            return;
        }

        applyBtn.disabled = true;
        if (statusText) statusText.textContent = 'Activating custom profile picture in broker...';
        let applied = false;
        try {
            await invoke('apply_custom_avatar_upk', { avatarSource: source });
            localStorage.setItem('velocityrl_avatar_preview', source);
            renderAvatar(source, 'Active custom avatar', 'Active in Rocket League');
            showToast('Custom profile picture successfully activated!', 'success');
            applied = true;
        } catch (err) {
            if (statusText) statusText.textContent = 'Failed to activate profile picture';
            showToast(formatError(err), 'error');
        } finally {
            applyBtn.disabled = false;
        }
        // Flash only once enabled: flashButtonLabel restores the state it saw,
        // so flashing while disabled left Apply disabled for good.
        if (applied) flashButtonLabel(applyBtn, 'Activated!');
    });

    restoreBtn.addEventListener('click', async () => {
        restoreBtn.disabled = true;
        if (statusText) statusText.textContent = 'Restoring default profile picture...';
        let restored = false;
        try {
            await invoke('restore_custom_avatar_upk');
            localStorage.removeItem('velocityrl_avatar_preview');
            currentAvatarSource = '';
            if (urlInput) urlInput.value = '';
            renderEmpty();
            showToast('Vanilla profile picture restored.', 'success');
            restored = true;
        } catch (err) {
            if (statusText) statusText.textContent = 'Failed to restore';
            showToast(formatError(err), 'error');
        } finally {
            restoreBtn.disabled = false;
        }
        if (restored) flashButtonLabel(restoreBtn, 'Restored');
    });

    avatarTabWired = true;
}

let titleScreenPaneWired = false;
function initTitleScreenPane() {
    const enabledEl = document.getElementById('titlescreen-enabled');
    const urlEl = document.getElementById('titlescreen-url');
    const saveBtn = document.getElementById('titlescreen-save-btn');
    const defaultLink = document.getElementById('titlescreen-default-link');
    const previewImg = document.getElementById('titlescreen-preview-img');

    if (!enabledEl || !urlEl || !saveBtn) return;

    if (!titleScreenPaneWired) {
        titleScreenPaneWired = true;

        let saved = {};
        try { saved = JSON.parse(localStorage.getItem(LOGO_SPOOF_KEY) || '{}'); } catch { }
        const ls = saved.logo_spoof || {};
        enabledEl.checked = !!ls.enabled;
        syncNameSpoofSwitchAria(enabledEl);
        urlEl.value = ls.logo_url || saved.logo_url || DEFAULT_SEASON23_LOGO_URL;
        if (previewImg) previewImg.src = urlEl.value;

        urlEl.addEventListener('input', () => {
            if (previewImg && urlEl.value.trim()) {
                previewImg.src = urlEl.value.trim();
            }
        });

        enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));

        defaultLink?.addEventListener('click', (e) => {
            e.preventDefault();
            urlEl.value = DEFAULT_SEASON23_LOGO_URL;
            if (previewImg) previewImg.src = DEFAULT_SEASON23_LOGO_URL;
            showToast('Reset to default logo (rl_japan.png)', 'success');
        });

        saveBtn.addEventListener('click', async () => {
            if (isAppLoading() || spoofSaveInFlight) return;
            const logo_url = urlEl.value.trim();
            const enabled = !!enabledEl.checked;
            if (enabled && !logo_url) {
                showToast('Enter a logo URL or turn off.', 'error');
                return;
            }
            const logo_spoof = { enabled, logo_url };
            try {
                localStorage.setItem(LOGO_SPOOF_KEY, JSON.stringify({ logo_spoof }));
                invoke('append_launch_log', {
                    message: `psynet: custom title screen save enabled=${enabled} url_len=${logo_url.length}`,
                }).catch(() => {});
                await runToolSave(saveBtn, 'title screen', { logo_spoof }, { enabled });
                flashButtonLabel(saveBtn, enabled ? 'Saved' : 'Saved (off)');
                showToast(enabled ? 'Custom title screen saved! Restart Rocket League to view.' : 'Custom title screen disabled.', 'success');
            } catch (e) {
                showToast(String(e), 'error');
            }
        });
    }
}

let dropsTabWired = false;
let loadedDropsCatalog = [];
let loadedContainerDropsMap = new Map();
let currentModalCrateId = null;

function getDropThumbnail(item) {
    if (item?.icon) {
        return item.icon;
    }

    const id = item?.id || 0;
    const name = (item?.name || '').toLowerCase();

    // 2. Giftboxes by rarity
    if (name.includes('black market') || name.includes('blackmarket')) {
        return 'assets/drops/giftbox_blackmarket.png';
    }
    if (name.includes('exotic')) {
        return 'assets/drops/giftbox_exotic.png';
    }
    if (name.includes('import')) {
        return 'assets/drops/giftbox_import.png';
    }
    if (name.includes('very rare') || name.includes('veryrare')) {
        return 'assets/drops/giftbox_veryrare.png';
    }
    if (name.includes('rare')) {
        return 'assets/drops/giftbox_rare.png';
    }
    if (name.includes('uncommon')) {
        return 'assets/drops/giftbox_uncommon.png';
    }

    // 3. Loot crate flag / crate
    if (id === 1847 || name === 'loot crate') {
        return 'assets/drops/flag_lootcrate.png';
    }

    // 4. Default high-res official crate & drop container thumbnail
    return 'assets/drops/itemcontainer.png';
}

// Same numbers as quality_weight() and roll_container_drop() in proxy.rs.
const DROP_WEIGHTS = { Uncommon: 110, Rare: 55, VeryRare: 28, Import: 12, Exotic: 4, BlackMarket: 1 };
const DROP_MAX = 100;
const DROP_SPAWN_MAX = 500;
const dropAmounts = new Map();

function dropOddsHtml(crateId, entry, colors) {
    const found = new Set((entry?.Drops || []).map(d => d.Quality));
    if (crateId >= 5301 && crateId <= 5303) ['Import', 'Exotic', 'BlackMarket'].forEach(q => found.add(q));
    const list = Object.keys(DROP_WEIGHTS).filter(q => found.has(q));
    const total = list.reduce((sum, q) => sum + DROP_WEIGHTS[q], 0);
    if (!total) return '';
    return `<div class="drop-odds">${list.map(q => {
        const share = 100 * DROP_WEIGHTS[q] / total;
        return `<div style="--rarity:${colors[q].border}"><span>${colors[q].label}</span><strong>${share < 10 ? share.toFixed(1) : Math.round(share)}%</strong></div>`;
    }).join('')}</div>`;
}

function initDropsTab() {
    if (dropsTabWired) return;
    dropsTabWired = true;

    const grid = document.getElementById('drops-grid-container');
    const searchInput = document.getElementById('drop-search-input');
    const spawnBtn = document.getElementById('spawn-selected-drops-btn');
    const deselectAllBtn = document.getElementById('deselect-all-drops-btn');

    if (!grid || !spawnBtn) return;
    let spawning = false;

    document.getElementById('drop-clear-spawned-btn')?.addEventListener('click', async () => {
        try {
            await invoke('clear_spawned_drops');
            showToast('Cleared spawned drops', 'success');
        } catch (e) { showToast(formatError(e), 'error'); }
    });

    async function loadDropsData() {
        try {
            const res = await fetch('drops.json');
            // The normal drops first, from Sport to Black Market.
            const first = [5302, 5301, 5303, 5300, 5299, 5298];
            const rank = (d) => (first.indexOf(d.id) + 1) || first.length + 1;
            loadedDropsCatalog = (await res.json()).sort((a, b) => rank(a) - rank(b));
            try {
                const cRes = await fetch('container_drops.json');
                if (cRes.ok) {
                    const cList = await cRes.json();
                    for (const c of cList) {
                        loadedContainerDropsMap.set(c.ProductID, c);
                    }
                }
            } catch (e) {
                console.warn('Failed to load container_drops.json locally:', e);
            }
            renderDropsGrid();
        } catch (e) {
            console.error('Failed to load drops.json:', e);
            if (grid) grid.innerHTML = '<div style="color: #ff5555; padding: 20px;">Failed to load drops list.</div>';
        }
    }

    function renderDropsGrid() {
        if (!grid) return;
        const query = (searchInput?.value || '').trim().toLowerCase();
        const filtered = loadedDropsCatalog.filter(d => {
            if (!query) return true;
            return d.name.toLowerCase().includes(query) || String(d.id).includes(query);
        });

        if (filtered.length === 0) {
            grid.innerHTML = '<div class="drops-empty">Nothing matches your search.</div>';
            return;
        }

        grid.innerHTML = filtered.map(d => {
            const name = escHtml(d.name);
            const isKey = String(d.name || '').trim().toLowerCase() === 'key';
            return `
                <div class="drop-card" data-drop-id="${d.id}">
                    <img src="${escHtml(getDropThumbnail(d))}" alt="" loading="lazy">
                    <div class="drop-card-main">
                        <span class="drop-card-name" title="${name}">${name}</span>
                        ${isKey ? '' : '<button type="button" class="drop-card-contents">Contents and odds</button>'}
                    </div>
                    <div class="drop-stepper">
                        <button type="button" data-step="-1" aria-label="One less ${name}">&minus;</button>
                        <input type="text" inputmode="numeric" maxlength="3" aria-label="How many ${name}">
                        <button type="button" data-step="1" aria-label="One more ${name}">+</button>
                    </div>
                </div>`;
        }).join('');
        grid.querySelectorAll('.drop-card img').forEach(img => {
            img.addEventListener('error', () => { img.src = 'assets/drops/itemcontainer.png'; }, { once: true });
        });
        updateDropsUi();
    }

    function setDropAmount(id, value) {
        const amount = Math.min(DROP_MAX, Math.max(0, parseInt(value, 10) || 0));
        if (amount) dropAmounts.set(id, amount);
        else dropAmounts.delete(id);
        updateDropsUi();
    }
    const dropIdOf = (el) => parseInt(el.closest('.drop-card')?.dataset.dropId, 10);

    grid.addEventListener('click', (e) => {
        const id = dropIdOf(e.target);
        if (!id) return;
        const step = e.target.closest('[data-step]');
        if (step) setDropAmount(id, (dropAmounts.get(id) || 0) + Number(step.dataset.step) * (e.shiftKey ? 10 : 1));
        else if (e.target.closest('.drop-card-contents')) openDropContentsModal(id);
    });
    grid.addEventListener('focusin', (e) => { if (e.target.matches('.drop-stepper input')) e.target.select(); });
    grid.addEventListener('change', (e) => {
        if (e.target.matches('.drop-stepper input')) setDropAmount(dropIdOf(e.target), e.target.value);
    });

    function openDropContentsModal(crateId) {
        const modal = document.getElementById('drop-contents-modal');
        if (!modal) return;

        currentModalCrateId = crateId;
        const crateItem = loadedDropsCatalog.find(d => d.id === crateId) || { id: crateId, name: `Crate #${crateId}` };
        const containerEntry = loadedContainerDropsMap.get(crateId);

        const iconEl = document.getElementById('drop-modal-icon');
        const titleEl = document.getElementById('drop-contents-title');
        const subEl = document.getElementById('drop-modal-subtitle');
        const bodyEl = document.getElementById('drop-modal-body');
        const infoEl = document.getElementById('drop-modal-info');

        if (iconEl) iconEl.src = getDropThumbnail(crateItem);
        if (titleEl) titleEl.textContent = crateItem.name || `Crate #${crateId}`;
        const isTierPlaceholder = (pid) => pid >= 5364 && pid <= 5369;
        const specificDrops = (containerEntry?.Drops || []).filter(d => !isTierPlaceholder(d.ProductID));

        const qualityColors = {
            'BlackMarket': { label: 'Black Market', bg: 'rgba(255, 0, 191, 0.15)', border: '#ff00bf', text: '#ff00bf' },
            'Exotic': { label: 'Exotic', bg: 'rgba(255, 231, 87, 0.15)', border: '#ffe757', text: '#ffe757' },
            'Import': { label: 'Import', bg: 'rgba(255, 64, 64, 0.15)', border: '#ff4040', text: '#ff4040' },
            'VeryRare': { label: 'Very Rare', bg: 'rgba(156, 120, 255, 0.15)', border: '#9c78ff', text: '#9c78ff' },
            'Rare': { label: 'Rare', bg: 'rgba(119, 156, 255, 0.15)', border: '#779cff', text: '#779cff' },
            'Uncommon': { label: 'Uncommon', bg: 'rgba(133, 221, 255, 0.15)', border: '#85ddff', text: '#85ddff' },
            'Limited': { label: 'Limited', bg: 'rgba(255, 126, 69, 0.15)', border: '#ff7e45', text: '#ff7e45' },
        };

        if (specificDrops.length > 0) {
            const order = ['BlackMarket', 'Exotic', 'Import', 'VeryRare', 'Rare', 'Uncommon', 'Limited'];
            const groups = {};
            for (const d of specificDrops) {
                const q = d.Quality || 'Rare';
                if (!groups[q]) groups[q] = [];
                groups[q].push(d);
            }

            let html = dropOddsHtml(crateId, containerEntry, qualityColors);

            const fallbackBoxSvg = `<div style="display: flex; width: 100%; height: 100%; align-items: center; justify-content: center; color: var(--muted);"><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"></path></svg></div>`;
            for (const q of order) {
                const itemsInGroup = groups[q];
                if (!itemsInGroup || itemsInGroup.length === 0) continue;
                const style = qualityColors[q] || qualityColors['Rare'];

                html += `
                    <div style="margin-bottom: 16px;">
                        <div style="display: flex; align-items: center; gap: 8px; margin-bottom: 8px;">
                            <span style="background: ${style.bg}; border: 1px solid ${style.border}; color: ${style.text}; font-size: 11px; font-weight: 700; padding: 2px 8px; border-radius: 4px; text-transform: uppercase; letter-spacing: 0.5px;">${escHtml(style.label)}</span>
                            <span style="font-size: 12px; color: #888;">${itemsInGroup.length} ${itemsInGroup.length === 1 ? 'item' : 'items'}</span>
                        </div>
                        <div style="display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px;">
                `;

                for (const drop of itemsInGroup) {
                    const globalItem = (typeof items !== 'undefined' && Array.isArray(items) ? items : []).find(x => x.id === drop.ProductID);
                    const thumb = globalItem?.image_url || '';
                    const paintableBadge = drop.Paintable ? `<span style="font-size: 10px; color: #93c5fd; background: rgba(59, 130, 246, 0.2); padding: 1px 5px; border-radius: 3px; font-weight: 600;">Paintable</span>` : '';

                    html += `
                        <div style="
                            background: rgba(255, 255, 255, 0.03);
                            border: 1px solid rgba(255, 255, 255, 0.08);
                            border-radius: 8px;
                            padding: 10px;
                            display: flex;
                            align-items: center;
                            gap: 10px;
                        ">
                            <div style="width: 44px; height: 44px; flex-shrink: 0; background: rgba(0, 0, 0, 0.4); border-radius: 6px; display: flex; align-items: center; justify-content: center; overflow: hidden; border: 1px solid rgba(255, 255, 255, 0.05);">
                                ${thumb ? `<img data-drop-thumb="1" src="${escHtml(thumb)}" style="width: 100%; height: 100%; object-fit: contain;">` : fallbackBoxSvg}
                            </div>
                            <div style="flex: 1; min-width: 0;">
                                <div style="font-size: 13px; font-weight: 600; color: #fff; line-height: 1.3; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;" title="${escHtml(drop.Name)}">${escHtml(drop.Name)}</div>
                                <div style="display: flex; align-items: center; gap: 6px; margin-top: 3px; font-size: 11px; color: #888;">
                                    <span>${escHtml(drop.Slot || 'Item')}</span>
                                    ${paintableBadge}
                                </div>
                            </div>
                        </div>
                    `;
                }

                html += `
                        </div>
                    </div>
                `;
            }

            bodyEl.innerHTML = html;
            bodyEl.querySelectorAll('img[data-drop-thumb]').forEach((img) => {
                img.addEventListener('error', () => {
                    img.outerHTML = fallbackBoxSvg;
                }, { once: true });
            });
            if (infoEl) infoEl.textContent = `Total Items: ${specificDrops.length}`;
        } else {
            bodyEl.innerHTML = dropOddsHtml(crateId, containerEntry, qualityColors)
                + '<p class="drop-odds-note">Gives any item of the rarity it rolls.</p>';
            if (infoEl) infoEl.textContent = '';
        }

        modal.style.display = 'flex';
        modal.classList.add('active');
    }

    document.getElementById('drop-contents-close')?.addEventListener('click', () => {
        const modal = document.getElementById('drop-contents-modal');
        if (modal) {
            modal.style.display = 'none';
            modal.classList.remove('active');
        }
    });
    document.getElementById('drop-modal-close-btn')?.addEventListener('click', () => {
        const modal = document.getElementById('drop-contents-modal');
        if (modal) {
            modal.style.display = 'none';
            modal.classList.remove('active');
        }
    });
    document.getElementById('drop-contents-modal')?.addEventListener('click', (e) => {
        if (e.target.id === 'drop-contents-modal') {
            e.target.style.display = 'none';
            e.target.classList.remove('active');
        }
    });
    document.getElementById('drop-modal-spawn-btn')?.addEventListener('click', () => {
        if (!currentModalCrateId) return;
        setDropAmount(currentModalCrateId, (dropAmounts.get(currentModalCrateId) || 0) + 1);
        document.getElementById('drop-modal-close-btn')?.click();
    });

    function updateDropsUi() {
        const total = [...dropAmounts.values()].reduce((a, b) => a + b, 0);
        const tooMany = total > DROP_SPAWN_MAX;
        spawnBtn.disabled = spawning || !total || tooMany;
        spawnBtn.textContent = spawning ? 'Spawning...' : total ? `Spawn ${total}` : 'Spawn';
        deselectAllBtn.disabled = spawning || !total;
        const note = document.getElementById('drops-total');
        if (note) note.textContent = tooMany ? `${DROP_SPAWN_MAX} at once is the most` : '';
        grid.querySelectorAll('.drop-card').forEach(card => {
            const amount = dropAmounts.get(dropIdOf(card)) || 0;
            card.classList.toggle('is-picked', amount > 0);
            card.querySelector('.drop-stepper input').value = amount;
            card.querySelector('[data-step="-1"]').disabled = !amount;
            card.querySelector('[data-step="1"]').disabled = amount >= DROP_MAX;
        });
    }

    searchInput?.addEventListener('input', renderDropsGrid);

    deselectAllBtn?.addEventListener('click', () => {
        dropAmounts.clear();
        updateDropsUi();
    });

    spawnBtn.addEventListener('click', async () => {
        if (spawning || !dropAmounts.size) return;
        spawning = true;
        updateDropsUi();
        try {
            const drops = [...dropAmounts].map(([id, amount]) => ({ id, amount }));
            showToast(await invoke('spawn_drops', { drops }), 'success');
            dropAmounts.clear();
        } catch (e) {
            showToast(formatError(e), 'error');
        } finally {
            spawning = false;
            updateDropsUi();
        }
    });

    loadDropsData();
}

function wireReswapButton() {
    const reswapBtn = document.getElementById('reswap-btn');
    if (!reswapBtn || reswapBtn.dataset.wired === '1') return;
    reswapBtn.dataset.wired = '1';

    reswapBtn.addEventListener('click', async (e) => {
        if (isAppLoading()) return;
        const confirmed = await askConfirm(
            'This restores all your items, then spawns them again.\n\nRespawn all items?',
            'Respawn All Items'
        );
        if (!confirmed) return;

        const btn = e.currentTarget;
        if (btn?.dataset.busy === '1') return;
        if (btn) {
            btn.dataset.busy = '1';
            btn.disabled = true;
        }
        try {
            updateStatus('Respawning...', false);
            const result = await invoke('reswap_all');
            showToast(result || 'Items respawned.', 'success');
            refreshBackups();
            setTimeout(() => updateStatus('bitsfdb', false), 2000);
        } catch (err) {
            showToast(String(err), 'error');
            updateStatus('Error', true);
            setTimeout(() => updateStatus('bitsfdb', false), 2000);
        } finally {
            if (btn) {
                btn.disabled = false;
                delete btn.dataset.busy;
            }
        }
    });
}
let paletteBusy = false;

const PALETTE_UI_DISABLED = false;

function setPaletteUnavailable() {
    const block = document.getElementById('palette-disabled-block');
    block?.classList.add('is-disabled');
    block?.setAttribute('aria-disabled', 'true');
    const toggle = document.getElementById('rich-palette-enabled');
    if (toggle) {
        toggle.disabled = true;
        toggle.checked = false;
        syncNameSpoofSwitchAria(toggle);
    }
    document.getElementById('palette-switch-row')?.classList.remove('is-applied');
    invoke('sync_palette_psynet_config', { forceEnabled: false }).catch(() => {});
}

function setPaletteBusy(busy) {
    paletteBusy = !!busy;
    const toggle = document.getElementById('rich-palette-enabled');
    if (toggle) toggle.disabled = paletteBusy;
}

function syncPaletteUi(applied, status) {
    if (PALETTE_UI_DISABLED) {
        setPaletteUnavailable();
        return;
    }

    const block = document.getElementById('palette-disabled-block');
    block?.classList.remove('is-disabled');
    block?.removeAttribute('aria-disabled');
    const toggle = document.getElementById('rich-palette-enabled');
    const row = document.getElementById('palette-switch-row');
    const on = !!applied;
    if (toggle) {
        toggle.checked = on;
        toggle.disabled = paletteBusy;
        syncNameSpoofSwitchAria(toggle);
    }
    if (row) {
        row.classList.toggle('is-applied', on);
    }
}

async function refreshPaletteStatus() {
    if (PALETTE_UI_DISABLED) {
        setPaletteUnavailable();
        return;
    }
    try {
        const st = await invoke('get_palette_status');
        syncPaletteUi(!!st.applied, st);
        await invoke('sync_palette_psynet_config').catch(() => {});
    } catch {
        syncPaletteUi(false);
    }
}

async function runPaletteAction(btn, command, doneLabel, fallbackMsg) {
    if (PALETTE_UI_DISABLED) return;
    if (isAppLoading() || paletteBusy) return;
    setPaletteBusy(true);
    let result = null;
    try {
        result = await invoke(command);
        showToast(result?.message || fallbackMsg, 'success');
    } catch (e) {
        showToast(String(e), 'error');
    } finally {
        setPaletteBusy(false);
        if (result) {
            syncPaletteUi(!!result.applied, result);
            if (btn) flashButtonLabel(btn, doneLabel);
        } else {
            await refreshPaletteStatus();
        }
    }
}

async function wireLaunchOnStartup() {
    const toggle = document.getElementById('launch-on-startup');
    if (!toggle || toggle.dataset.wired === '1') return;
    toggle.dataset.wired = '1';
    toggle.checked = await invoke('get_launch_on_startup').catch(() => false);
    syncNameSpoofSwitchAria(toggle);
    toggle.addEventListener('change', async () => {
        try {
            await invoke('set_launch_on_startup', { enable: toggle.checked });
            showToast(toggle.checked ? 'VelocityRL will start when you log in.' : 'VelocityRL will no longer start on login.', 'success');
        } catch (e) {
            toggle.checked = await invoke('get_launch_on_startup').catch(() => false);
            syncNameSpoofSwitchAria(toggle);
            showToast(String(e), 'error');
        }
    });
}

async function wireReplayOptIn() {
    const toggle = document.getElementById('replay-opt-in');
    const hint = document.getElementById('replay-status-hint');
    if (!toggle || toggle.dataset.wired === '1') return;
    toggle.dataset.wired = '1';
    const cfg = await invoke('get_config').catch(() => ({}));
    toggle.checked = !!cfg.replay_opt_in;
    syncNameSpoofSwitchAria(toggle);
    toggle.addEventListener('change', async () => {
        const c = await invoke('get_config').catch(() => ({ game_dir: '' }));
        await invoke('save_config', { config: { ...c, replay_opt_in: toggle.checked } }).catch(() => {});
        if (hint) {
            hint.style.display = 'block';
            hint.textContent = toggle.checked
                ? 'Replay archiving is on. Your replays will be saved securely after each match.'
                : 'Replay archiving is off.';
            setTimeout(() => { hint.style.display = 'none'; }, 4000);
        }

        if (toggle.checked) {
            const status = await invoke('replay_token_status').catch(() => null);
            if (status && !status.registered) {
                await invoke('register_replay_token').catch(() => {});
            }
        }
        updateReplayVaultVisibility(toggle.checked);
        invoke('append_launch_log', { message: `replays: opt-in ${toggle.checked ? 'enabled' : 'disabled'}` }).catch(() => {});
    });

    wireReplayVault();
    updateReplayVaultVisibility(toggle.checked);
}

function updateReplayVaultVisibility(enabled) {
    const vault = document.getElementById('replay-vault');
    if (vault) vault.style.display = enabled ? 'block' : 'none';
}

function wireReplayVault() {
    const refreshBtn = document.getElementById('replay-vault-refresh');
    if (!refreshBtn || refreshBtn.dataset.wired === '1') return;
    refreshBtn.dataset.wired = '1';
    refreshBtn.addEventListener('click', async () => {
        refreshBtn.disabled = true;
        const oldLabel = refreshBtn.textContent;
        refreshBtn.textContent = 'Loading…';
        try {
            let data = await invoke('get_my_replays');
            if (!data.registered) {

                await invoke('register_replay_token').catch(() => {});
                data = await invoke('get_my_replays').catch(() => ({ registered: false, total: 0, replays: [] }));
            }
            renderReplayVault(data);
        } catch (e) {
            renderReplayVaultError(String(e));
        } finally {
            refreshBtn.disabled = false;
            refreshBtn.textContent = oldLabel;
        }
    });
}

function renderReplayVault(data) {
    const list = document.getElementById('replay-vault-list');
    const count = document.getElementById('replay-vault-count');
    if (!list) return;
    list.style.display = 'block';
    list.innerHTML = '';
    if (count) {
        count.style.display = 'inline';
        count.textContent = `${data.total} saved`;
    }
    if (!data.replays || data.replays.length === 0) {
        list.innerHTML = '<p class="field-hint">No replays saved yet. Play a match with archiving on and it will show up here.</p>';
        return;
    }
    for (const r of data.replays) {
        const row = document.createElement('div');
        row.style.cssText = 'display:flex; align-items:center; justify-content:space-between; gap:10px; padding:7px 10px; border:1px solid var(--border-color, #333); border-radius:8px; margin-bottom:6px;';
        const label = document.createElement('span');
        label.style.cssText = 'min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;';
        const when = r.uploaded_at ? new Date(r.uploaded_at).toLocaleString() : '';
        label.textContent = [r.map || r.filename, r.match_type, when].filter(Boolean).join(' — ');
        const link = document.createElement('a');
        link.href = '#';
        link.textContent = 'Download';
        link.style.cssText = 'flex:none; color:var(--accent-blue, #4af);';
        link.addEventListener('click', (ev) => {
            ev.preventDefault();
            const url = r.download_url;
            if (url) window.__TAURI__?.core?.invoke('plugin:shell|open', { path: url });
        });
        row.appendChild(label);
        row.appendChild(link);
        list.appendChild(row);
    }
}

function renderReplayVaultError(msg) {
    const list = document.getElementById('replay-vault-list');
    if (!list) return;
    list.style.display = 'block';
    list.innerHTML = `<p class="field-hint">Could not load replays: ${escHtml(msg)}</p>`;
    const count = document.getElementById('replay-vault-count');
    if (count) count.style.display = 'none';
}

function initMiscTab() {
    refreshPaletteStatus();

    const paletteToggle = document.getElementById('rich-palette-enabled');

    if (initMiscTab._wired) return;
    initMiscTab._wired = true;

    paletteToggle?.addEventListener('change', () => {
        if (paletteToggle.checked) {
            runPaletteAction(null, 'apply_rich_palette', 'Applied', 'Color palette enabled.');
        } else {
            runPaletteAction(null, 'restore_rich_palette', 'Restored', 'Color palette disabled.');
        }
    });

    const enabledEl = document.getElementById('logo-spoof-enabled');
    const urlEl = document.getElementById('logo-spoof-url');
    const saveBtn = document.getElementById('logo-spoof-save-btn');
    const defaultLink = document.getElementById('logo-spoof-default');
    const blogEnabledEl = document.getElementById('blog-spoof-enabled');
    const blogMotdEl = document.getElementById('blog-spoof-motd');
    const blogSaveBtn = document.getElementById('blog-spoof-save-btn');

    if (enabledEl && urlEl && saveBtn) {
        let saved = {};
        try { saved = JSON.parse(localStorage.getItem(LOGO_SPOOF_KEY) || '{}'); } catch { }
        const ls = saved.logo_spoof || {};
        enabledEl.checked = !!ls.enabled;
        syncNameSpoofSwitchAria(enabledEl);
        urlEl.value = ls.logo_url || saved.logo_url || DEFAULT_SEASON23_LOGO_URL;

        enabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(enabledEl));
        defaultLink?.addEventListener('click', (e) => {
            e.preventDefault();
            urlEl.value = DEFAULT_SEASON23_LOGO_URL;
            showToast('Default logo set.', 'success');
        });

        saveBtn.addEventListener('click', async () => {
            if (isAppLoading() || spoofSaveInFlight) return;
            const logo_url = urlEl.value.trim();
            const enabled = !!enabledEl.checked;
            if (enabled && !logo_url) {
                showToast('Enter a logo URL or turn off.', 'error');
                return;
            }
            const logo_spoof = { enabled, logo_url };
            try {
                localStorage.setItem(LOGO_SPOOF_KEY, JSON.stringify({ logo_spoof }));
                invoke('append_launch_log', {
                    message: `psynet: season logo save enabled=${enabled} url_len=${logo_url.length}`,
                }).catch(() => {});
                await runToolSave(saveBtn, 'season logo', { logo_spoof }, { enabled });
                flashButtonLabel(saveBtn, enabled ? 'Saved' : 'Saved (off)');
                if (!enabled) showToast('Season logo off.', 'success');
            } catch (e) {
                showToast(String(e), 'error');
            }
        });
    }

    if (blogEnabledEl || blogMotdEl || blogSaveBtn) {
        let blogSaved = {};
        try { blogSaved = JSON.parse(localStorage.getItem(BLOG_SPOOF_KEY) || '{}'); } catch { }
        const bs = blogSaved.blog_spoof || {};
        if (blogEnabledEl) {
            blogEnabledEl.checked = !!bs.enabled;
            syncNameSpoofSwitchAria(blogEnabledEl);
            blogEnabledEl.addEventListener('change', () => syncNameSpoofSwitchAria(blogEnabledEl));
        }
        if (blogMotdEl) blogMotdEl.value = bs.motd || blogSaved.motd || DEFAULT_BLOG_MOTD;

        blogSaveBtn?.addEventListener('click', async () => {
            if (isAppLoading() || spoofSaveInFlight) return;
            const motd = (blogMotdEl?.value || '').trim();
            const enabled = !!(blogEnabledEl && blogEnabledEl.checked);
            if (enabled && !motd) {
                showToast('Enter text or turn off.', 'error');
                return;
            }
            const blog_spoof = { enabled, motd };
            try {
                localStorage.setItem(BLOG_SPOOF_KEY, JSON.stringify({ blog_spoof }));
                await runToolSave(blogSaveBtn, 'MotD', { blog_spoof }, { enabled });
                flashButtonLabel(blogSaveBtn, enabled ? 'Saved' : 'Saved (off)');
                if (!enabled) showToast('Main-menu MotD off.', 'success');
            } catch (e) {
                showToast(String(e), 'error');
            }
        });
    }
}

let setGlobalPaint = (id) => {};

function wirePaintSwatches(swatchId, selectId, selectedLabelId) {
    const wrap = document.getElementById(swatchId);
    const select = document.getElementById(selectId);
    const selectedEl = document.getElementById(selectedLabelId);
    if (!wrap || wrap.dataset.wired === '1') return;
    wrap.dataset.wired = '1';

    if (!wrap.querySelector('.paint-swatch')) {
        wrap.innerHTML = Object.entries(PAINT_NAMES).map(([id, name]) => (
            `<button type="button" class="paint-swatch${id === '0' ? ' is-active' : ''}" data-paint="${id}" aria-label="${escHtml(name)}" aria-checked="${id === '0' ? 'true' : 'false'}"></button>`
        )).join('');
    }

    setGlobalPaint = (id) => {
        const sid = String(id);
        wrap.querySelectorAll('.paint-swatch').forEach((btn) => {
            const on = btn.dataset.paint === sid;
            btn.classList.toggle('is-active', on);
            btn.setAttribute('aria-checked', on ? 'true' : 'false');
        });
        if (select) select.value = sid;
        if (selectedEl) selectedEl.textContent = paintLabel(sid);

        const wantedContainer = document.getElementById('wanted-selected');
        if (wantedContainer) {
            wantedPaintId = sid;
            wantedContainer.querySelectorAll('.paint-chip-pill').forEach(b => {
                b.classList.toggle('is-active', b.dataset.paint === sid);
            });
            const badgeWrap = wantedContainer.querySelector('.selected-paint-badge-wrap');
            if (badgeWrap) {
                badgeWrap.innerHTML = renderPaintBadgeHtml(Number(sid));
            }
            validateSwapInputs();
        }
    };

    wrap.querySelectorAll('.paint-swatch').forEach((btn) => {
        btn.addEventListener('click', () => {
            if (btn.disabled || wrap.closest('.spawn-paint-block')?.classList.contains('is-disabled')) return;
            setGlobalPaint(btn.dataset.paint);
        });
    });
    select?.addEventListener('change', () => {
        if (wrap.closest('.spawn-paint-block')?.classList.contains('is-disabled')) {
            select.value = '0';
            return;
        }
        setGlobalPaint(select.value);
    });
    setGlobalPaint(select?.value || '0');
}

async function initTitlesTab() {
    if (titlesTabReady) {
        refreshProxyStatus().catch(() => {});
        return;
    }
    titlesTabReady = true;
    wireTitleSpoofControls();
    await loadTitlesDatabase();
    if (catalogCategory === 'All') {
        renderCatalogGridPage();
    }
    loadTitleSpoofForm();
    updateTitlePreview();
    attachCloseGuard();
    refreshProxyStatus().catch(() => {});
}

function findTitleById(id) {
    if (!id || !titlesDb.titles?.length) return null;
    const raw = String(id).trim();
    if (!raw) return null;
    const exact = titlesDb.titles.find(x => (x.id || x.Id) === raw);
    if (exact) return exact;
    const lower = raw.toLowerCase();
    return titlesDb.titles.find(x => (x.id || x.Id || '').toLowerCase() === lower) || null;
}

function loadTitleSpoofForm() {
    ensureTitleSwapsLoaded();
    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(TITLE_SPOOF_KEY) || '{}'); } catch {  }
    const last = titleSwaps[titleSwaps.length - 1];
    const equipId = last?.equip_title_id || saved.equip_title_id || 'Team_Iraq_World_Cup_2026';
    const displayId = last?.display_title_id || saved.display_title_id || '';
    const donor = findTitleById(equipId) || {
        id: equipId,
        text: equipId.replace(/_/g, ' '),
        category: '',
    };
    selectDonor(donor, false);

    const customText = last?.custom_text || saved.custom_text || '';
    const category = last?.category || saved.category || '';
    const catalogDisplay = displayId && displayId !== 'custom' ? findTitleById(displayId) : null;
    const catalogText = catalogDisplay
        ? (catalogDisplay.text || catalogDisplay.Text || '')
        : '';
    if (catalogDisplay) {

        userEditedCustomText = false;
        selectDisplay({
            ...catalogDisplay,
            text: customText || catalogText,

            category: catalogDisplay.category || catalogDisplay.Category || category,
        }, false);
        userEditedCustomText = !!(customText && customText !== catalogText);
    } else {
        userEditedCustomText = !!customText;
        const setInputValue = (eid, v) => { const el = document.getElementById(eid); if (el) el.value = v; };
        setInputValue('title-display-id', displayId === 'custom' ? 'custom' : '');
        setInputValue('title-custom-text', customText);

        displayPick = (customText || category) ? {
            id: displayId || 'custom',
            text: customText,
            category: category || '',
        } : null;
        setSelectedSlot('display-selected', displayPick, 'Search below - or type custom text');
        renderDisplayList(document.getElementById('display-search')?.value || '');
    }
    setTitleColorForm(last?.title_color || null);
    renderTitleSwapList();
    updateTitlePreview();
}

function trySelectTitleByTypedId(raw, side) {
    const t = findTitleById(raw);
    if (!t) return;
    if (side === 'donor') selectDonor(t, false);
    else selectDisplay(t, false);
}

function wireTitleSpoofControls() {
    document.getElementById('title-apply-btn')?.addEventListener('click', saveTitleSpoof);
    document.getElementById('title-restore-all-btn')?.addEventListener('click', restoreAllTitleSwaps);
    wireTitleColorInputs();

    const onDonorSearchId = debounce((q) => trySelectTitleByTypedId(q, 'donor'), 175);
    const onDisplaySearchId = debounce((q) => trySelectTitleByTypedId(q, 'display'), 175);

    document.getElementById('donor-search')?.addEventListener('input', (e) => {
        const q = e.target.value || '';
        renderDonorList(q);
        onDonorSearchId(q);
    });
    document.getElementById('display-search')?.addEventListener('input', (e) => {
        const q = e.target.value || '';
        renderDisplayList(q);
        onDisplaySearchId(q);
    });
    document.getElementById('title-custom-text')?.addEventListener('input', () => {
        const input = document.getElementById('title-custom-text');

        userEditedCustomText = !!(input && input.value.trim());

        updateTitlePreview();
    });
}

window.insertTitleTag = function(tag) {
    const input = document.getElementById('title-custom-text');
    if (!input) return;
    const start = input.selectionStart ?? input.value.length;
    const end = input.selectionEnd ?? input.value.length;
    const val = input.value;
    input.value = val.substring(0, start) + tag + val.substring(end);
    input.selectionStart = input.selectionEnd = start + tag.length;
    input.focus();
    input.dispatchEvent(new Event('input', { bubbles: true }));
};

function flagEmoji(cc) {
    const code = String(cc || '').toLowerCase();
    if (!/^[a-z]{2}$/.test(code)) return '';
    const A = 0x1f1e6;
    return String.fromCodePoint(A + code.charCodeAt(0) - 97, A + code.charCodeAt(1) - 97);
}

function regionalIndicatorsToCc(ch0, ch1) {
    if (!ch0 || !ch1) return '';
    const a = ch0.codePointAt(0);
    const b = ch1.codePointAt(0);
    if (a < 0x1f1e6 || a > 0x1f1ff || b < 0x1f1e6 || b > 0x1f1ff) return '';
    return String.fromCharCode(97 + (a - 0x1f1e6), 97 + (b - 0x1f1e6));
}

const APPLE_FLAG_PNG = new Set([
    'ar', 'at', 'au', 'ba', 'be', 'br', 'ca', 'cd', 'ch', 'ci', 'co', 'cv', 'cw', 'cz',
    'de', 'dz', 'ec', 'eg', 'es', 'fr', 'gh', 'hr', 'ht', 'iq', 'ir', 'jo', 'jp', 'kr',
    'ma', 'mx', 'nl', 'no', 'nz', 'pa', 'pt', 'py', 'qa', 'sa', 'sc', 'se', 'sn', 'tn',
    'tr', 'us', 'uy', 'uz', 'za',
]);

function flagImgHtml(cc) {
    const code = String(cc || '').toLowerCase();
    if (!APPLE_FLAG_PNG.has(code)) return '';
    const alt = flagEmoji(code);
    const src = `flags/flag_${code}.png`;
    return `<img class="title-flag" src="${src}" alt="${alt}" title="${code.toUpperCase()}" width="18" height="18" draggable="false" loading="lazy">`;
}

function rankImgHtml(tier, label) {
    const src = `ranks/tier-${tier}.png`;
    return `<img class="title-rank-icon" src="${src}" alt="${label}" title="${label}" width="20" height="20" style="vertical-align: middle; margin: 0 3px; display: inline-block;" draggable="false" loading="lazy" onerror="this.onerror=null;this.src='${rankIconUrl(tier)}';">`;
}

function formatTitleText(text) {
    return String(text || '')
        .replace(/\{(?:super\s*sonic\s*)?legend\}/gi, 'Supersonic Legend')
        .replace(/\{grand\s*champion\}/gi, 'Grand Champion')
        .replace(/\{champion\}/gi, 'Champion')
        .replace(/\{diamond\}/gi, 'Diamond')
        .replace(/\{platinum\}/gi, 'Platinum')
        .replace(/\{gold\}/gi, 'Gold')
        .replace(/\{silver\}/gi, 'Silver')
        .replace(/\{bronze\}/gi, 'Bronze')
        .replace(/\{flag_([a-z]{2})\}/gi, (m, cc) => (APPLE_FLAG_PNG.has(String(cc).toLowerCase()) ? flagEmoji(cc) : m))
        .replace(/\bFLAG_([A-Z]{2})\b/gi, (m, cc) => (APPLE_FLAG_PNG.has(String(cc).toLowerCase()) ? flagEmoji(cc) : m));
}

const titleHtmlCache = new Map();
function formatTitleHtml(text) {
    const key = String(text || '');
    const cached = titleHtmlCache.get(key);
    if (cached !== undefined) return cached;
    let raw = key
        .replace(/\{flag_([a-z]{2})\}/gi, (m, cc) => (APPLE_FLAG_PNG.has(String(cc).toLowerCase()) ? flagEmoji(cc) : m))
        .replace(/\bFLAG_([A-Z]{2})\b/gi, (m, cc) => (APPLE_FLAG_PNG.has(String(cc).toLowerCase()) ? flagEmoji(cc) : m));

    // Tokenize rank placeholders before char-by-char loop
    const rankTokens = [
        { regex: /\{(?:super\s*sonic\s*)?legend\}/gi, token: '___RANK_22___', tier: 22, label: 'Supersonic Legend' },
        { regex: /\{grand\s*champion\}/gi, token: '___RANK_19___', tier: 19, label: 'Grand Champion' },
        { regex: /\{champion\}/gi, token: '___RANK_16___', tier: 16, label: 'Champion' },
        { regex: /\{diamond\}/gi, token: '___RANK_13___', tier: 13, label: 'Diamond' },
        { regex: /\{platinum\}/gi, token: '___RANK_10___', tier: 10, label: 'Platinum' },
        { regex: /\{gold\}/gi, token: '___RANK_7___', tier: 7, label: 'Gold' },
        { regex: /\{silver\}/gi, token: '___RANK_4___', tier: 4, label: 'Silver' },
        { regex: /\{bronze\}/gi, token: '___RANK_1___', tier: 1, label: 'Bronze' }
    ];

    for (const rt of rankTokens) {
        raw = raw.replace(rt.regex, rt.token);
    }

    const chars = [...raw];
    let out = '';
    for (let i = 0; i < chars.length; i++) {
        const cc = i + 1 < chars.length ? regionalIndicatorsToCc(chars[i], chars[i + 1]) : '';
        if (cc) {
            out += flagImgHtml(cc) || escHtml(chars[i] + chars[i + 1]);
            i++;
            continue;
        }
        out += escHtml(chars[i]);
    }

    for (const rt of rankTokens) {
        const safeToken = escHtml(rt.token);
        while (out.includes(safeToken)) {
            out = out.replace(safeToken, rankImgHtml(rt.tier, rt.label));
        }
    }

    titleHtmlCache.set(key, out);
    return out;
}

function normalizeHexColor(raw) {
    if (!raw || typeof raw !== 'string') return '';
    const s = raw.trim();
    if (!s || s.toLowerCase() === 'transparent') return '';
    return s.startsWith('#') ? s : `#${s}`;
}

function findCategoryEntry(catId) {
    if (!catId) return null;
    const cats = titlesDb.categories || {};
    if (cats[catId]) return cats[catId];
    const lower = catId.toLowerCase();
    const key = Object.keys(cats).find((k) => k.toLowerCase() === lower);
    return key ? cats[key] : null;
}

function categoryColorsFromTitles(catId) {
    if (!catId) return null;
    const lower = catId.toLowerCase();
    const t = (titlesDb.titles || []).find((x) => {
        const cid = x.category || x.Category || '';
        return cid && cid.toLowerCase() === lower;
    });
    if (!t) return null;
    return {
        Color: t.color || t.Color || '',
        GlowColor: t.glow || t.GlowColor || t.glow_color || '',
    };
}

function categoryColors(catId) {
    if (!catId) return { color: '#c8c8c8', glow: '' };
    const c = findCategoryEntry(catId) || categoryColorsFromTitles(catId);
    if (!c) return { color: '#c8c8c8', glow: '' };
    const color = normalizeHexColor(c.Color || c.color || '') || '#c8c8c8';
    const glow = normalizeHexColor(c.GlowColor || c.glow_color || c.glow || '');
    return { color, glow };
}

function titleCategoryId(title) {
    return String(title?.category || title?.Category || '').trim();
}

function titleGlowHex(title) {
    return titleColors(title).glow || '';
}

function titleGlowLabel(title) {
    return titleGlowHex(title) ? 'glow' : 'no glow';
}

function formatTitlePickMeta(title) {
    const cat = titleCategoryId(title) || '-';
    return `${cat} · ${titleGlowLabel(title)}`;
}

function setSelectedSlot(elId, title, emptyHint) {
    const el = document.getElementById(elId);
    if (!el) return;
    if (!title) {
        el.classList.add('is-empty');
        el.innerHTML = `<span class="title-selected-label">Not picked</span><span class="title-selected-meta">${escHtml(emptyHint)}</span>`;
        return;
    }
    el.classList.remove('is-empty');
    const text = title.text || title.Text || title.id || '';
    const style = titleInlineStyle(title);
    el.innerHTML = `<span class="title-selected-label" style="${style}">${formatTitleHtml(text)}</span><span class="title-selected-meta">${escHtml(formatTitlePickMeta(title))}</span>`;
}

function selectDonor(title, toast) {
    donorPick = title;
    const id = title?.id || title?.Id || '';
    const equip = document.getElementById('title-equip-id');
    if (equip) equip.value = id;
    setSelectedSlot('donor-selected', title, 'Search below');
    renderDonorList(document.getElementById('donor-search')?.value || '');
    updateTitlePreview();
    if (toast && id) showToast(`Donor set: ${id}`, 'success');
}

function getTitleDefaultTag(title) {
    if (!title) return '';
    const rawText = String(title.text || title.Text || '').trim();
    if (/\{(?:super\s*sonic\s*)?legend\}|\{grand\s*champion\}|\{champion\}|\{diamond\}|\{platinum\}|\{gold\}|\{silver\}|\{bronze\}/i.test(rawText)) {
        return '';
    }
    const cat = String(title.category || title.Category || '').toLowerCase();
    const id = String(title.id || title.Id || '').toLowerCase();
    const lowerText = rawText.toLowerCase();

    if (cat.includes('supersoniclegend') || cat.includes('ssl') || id.includes('supersoniclegend') || lowerText.startsWith('supersonic legend')) {
        return '{legend} ';
    }
    if (cat.includes('grandchampion') || cat.includes('gc') || id.includes('grandchampion') || lowerText.startsWith('grand champion')) {
        return '{grandchampion} ';
    }
    if (cat.includes('champion') || id.includes('champion') || lowerText.startsWith('champion')) {
        return '{champion} ';
    }
    if (cat.includes('diamond') || id.includes('diamond') || lowerText.startsWith('diamond')) {
        return '{diamond} ';
    }
    if (cat.includes('platinum') || id.includes('platinum') || lowerText.startsWith('platinum')) {
        return '{platinum} ';
    }
    if (cat.includes('gold') || id.includes('gold') || lowerText.startsWith('gold')) {
        return '{gold} ';
    }
    if (cat.includes('silver') || id.includes('silver') || lowerText.startsWith('silver')) {
        return '{silver} ';
    }
    if (cat.includes('bronze') || id.includes('bronze') || lowerText.startsWith('bronze')) {
        return '{bronze} ';
    }
    return '';
}

function selectDisplay(title, toast) {
    displayPick = title;
    const id = title?.id || title?.Id || '';
    const rawText = String(title?.text || title?.Text || '');
    const defaultTag = getTitleDefaultTag(title);
    const textWithTag = defaultTag + rawText;
    const setInputValue = (eid, v) => { const el = document.getElementById(eid); if (el) el.value = v; };
    const customEl = document.getElementById('title-custom-text');
    const hasCustom = !!(customEl?.value?.trim());
    setInputValue('title-display-id', id);

    if (!hasCustom) setInputValue('title-custom-text', textWithTag);
    setSelectedSlot('display-selected', { ...title, text: textWithTag }, 'Search below - or type custom text');
    renderDisplayList(document.getElementById('display-search')?.value || '');
    updateTitlePreview();
    if (toast && id) {
        const shown = (customEl?.value?.trim()) || textWithTag || id;
        showToast(`Look set: ${formatTitleText(shown)}`, 'success');
    }
}

async function loadBundledCategories() {
    try {
        const res = await fetch('categories.json');
        if (!res.ok) return {};
        return categoriesMapFromPayload(await res.json());
    } catch {
        return {};
    }
}

function categoriesMapFromPayload(data) {
    if (!data) return {};
    let categories = data.categories || data.Categories || data;
    if (Array.isArray(categories)) {
        const map = {};
        for (const c of categories) {
            const id = c.ID || c.Id || c.id;
            if (id) map[id] = c;
        }
        return map;
    }
    if (categories && typeof categories === 'object') return { ...categories };
    return {};
}

// Debug panel: download the item and title lists again, right now.
async function forceFetchCatalog() {
    const btn = document.getElementById('dev-fetch-catalog-btn');
    const msg = document.getElementById('dev-action-msg');
    const say = (text) => { if (msg) msg.textContent = text; };
    if (btn) btn.disabled = true;
    say('Downloading items and titles...');
    let itemsLine;
    try {
        itemsLine = await invoke('force_refresh_catalog');
        const fetched = await invoke('get_items');
        items = normalizeItems(Array.isArray(fetched) ? fetched : (fetched.items || fetched.Items || []));
    } catch (e) {
        itemsLine = `Items failed: ${e}`;
    }
    let titlesLine;
    const before = titlesDb;
    try {
        titlesDb = { titles: [], categories: {} };
        await loadTitlesDatabase();
        titlesLine = `${titlesDb.titles.length} titles loaded.`;
    } catch (e) {
        titlesDb = before;
        titlesLine = `Titles failed: ${e}`;
    }
    renderCatalogGridPage();
    updateCatalogSelectionUi();
    say(`${itemsLine} ${titlesLine}`);
    if (btn) btn.disabled = false;
}

async function loadTitlesDatabase() {
    if (titlesDb && titlesDb.titles && titlesDb.titles.length) return;
    const lists = [document.getElementById('donor-list'), document.getElementById('display-list')];
    const onTitlesLoadFailed = (msg) => lists.forEach(list => { if (list) list.innerHTML = `<div class="backup-empty">${escHtml(msg)}</div>`; });
    const bundledCats = await loadBundledCategories();
    const applyLoadedTitles = (raw) => {
        titlesDb = normalizeTitlesPayload(raw);
        titlesDb.categories = { ...titlesDb.categories, ...bundledCats };
        if (typeof renderCatalogGridPage === 'function') {
            renderCatalogGridPage();
            updateCatalogSelectionUi();
        }
    };
    try {
        const res = await fetch(`https://api.velocityrl.tech/titles.json?t=${Date.now()}`);
        if (res.ok) {
            applyLoadedTitles(await res.json());
            return;
        }
    } catch { }
    try {
        const res = await fetch(`${API_BASE}/v2/rl/titles?t=${Date.now()}`);
        if (res.ok) {
            applyLoadedTitles(await res.json());
            return;
        }
    } catch { }
    try {
        const res = await fetch(`https://raw.githubusercontent.com/bitsfdb/VelocityRL/main/tools/psynet_proxy/titles.json?t=${Date.now()}`);
        if (res.ok) {
            applyLoadedTitles(await res.json());
            return;
        }
    } catch { }
    // The copy shipped with the app is only for offline use: it has no new titles.
    try {
        const res = await fetch('titles.json');
        if (res.ok) {
            applyLoadedTitles(await res.json());
            return;
        }
    } catch { }
    onTitlesLoadFailed('Could not load titles database.');
}

function categoriesFromTitles(titles) {
    const map = {};
    for (const t of titles || []) {
        const id = t.category || t.Category;
        if (!id || map[id]) continue;
        const color = t.color || t.Color || '';
        const glow = t.glow || t.GlowColor || t.glow_color || '';
        if (!color && !glow) continue;
        map[id] = { ID: id, Color: color, GlowColor: glow };
    }
    return map;
}

function normalizeTitlesPayload(data) {
    if (!data) return { titles: [], categories: {} };
    if (Array.isArray(data)) {
        const titles = data;
        return { titles, categories: categoriesFromTitles(titles) };
    }
    const titles = data.titles || data.Titles || [];
    let categories = categoriesMapFromPayload(data);

    if (!categories || !Object.keys(categories).length) {
        categories = categoriesFromTitles(titles);
    }
    return { titles, categories };
}

function updateTitlePreview() {
    const donorChip = document.getElementById('donor-preview');
    const chip = document.getElementById('title-preview');
    if (donorChip) {
        donorChip.innerHTML = formatTitleHtml(donorPick?.text || donorPick?.Text || '-');

        if (donorPick) {
            const { color, glow } = titleColors(donorPick);
            donorChip.style.color = color || '#c8c8c8';
            donorChip.style.textShadow = titleTextShadow(glow);
        } else {

            donorChip.style.color = '';
            donorChip.style.textShadow = '';
        }
    }
    if (!chip) return;
    const custom = document.getElementById('title-custom-text')?.value?.trim() || '';
    const displayId = document.getElementById('title-display-id')?.value?.trim() || '';
    const text = effectiveLookText(custom, displayId)
        || (displayPick?.text || displayPick?.Text || '')
        || '-';
    chip.innerHTML = formatTitleHtml(text);

    let color = '#c8c8c8';
    let glow = '';
    const customTc = readTitleColorFromForm();
    if (customTc) {
        color = `#${customTc.color}`;
        glow = customTc.glow_color ? `#${customTc.glow_color}` : '';
    } else if (displayPick) {
        ({ color, glow } = titleColors(displayPick));
    } else if (donorPick) {
        ({ color, glow } = titleColors(donorPick));
    } else {
        ({ color, glow } = categoryColors(lookCategory()));
    }

    chip.style.color = color || '#c8c8c8';
    chip.style.textShadow = titleTextShadow(glow);
}

function filterTitles(q) {
    const query = (q || '').toLowerCase().trim();
    return (titlesDb.titles || []).filter(t => {
        const id = (t.id || t.Id || '').toLowerCase();
        const text = (t.text || t.Text || '').toLowerCase();
        const cat = (t.category || t.Category || '').toLowerCase();
        const pretty = formatTitleText(t.text || t.Text || '').toLowerCase();
        if (!query) return true;
        return id.includes(query) || text.includes(query) || cat.includes(query) || pretty.includes(query);
    }).slice(0, 60);
}

function renderTitleRows(listEl, rows, activeId, onPick) {
    if (!listEl) return;
    if (!rows.length) {
        listEl.innerHTML = '<div class="backup-empty">No titles match.</div>';
        return;
    }
    listEl.innerHTML = rows.map(t => {
        const id = t.id || t.Id || '';
        const text = t.text || t.Text || id;
        const meta = formatTitlePickMeta(t);
        const active = id && id === activeId ? ' is-active' : '';
        const hasGlow = !!titleGlowHex(t);
        const style = `flex:1;${titleInlineStyle(t)}`;
        return `<div class="title-row${active}${hasGlow ? ' has-glow' : ''}" data-id="${escHtml(id)}">
            <span class="title-row-text" style="${style}">${formatTitleHtml(text)}</span>
            <span class="title-row-meta">${escHtml(meta)}</span>
        </div>`;
    }).join('');

    if (!listEl.dataset.delegated) {
        listEl.dataset.delegated = 'true';
        listEl.addEventListener('click', (e) => {
            const row = e.target.closest('.title-row');
            if (row) {
                const t = findTitleById(row.dataset.id);
                if (t) onPick(t, true);
            }
        });
    }
}

function renderDonorList(q) {
    const active = document.getElementById('title-equip-id')?.value || '';
    renderTitleRows(document.getElementById('donor-list'), filterTitles(q), active, selectDonor);
}

function renderDisplayList(q) {
    const active = document.getElementById('title-display-id')?.value || '';
    renderTitleRows(document.getElementById('display-list'), filterTitles(q), active, selectDisplay);
}

async function saveTitleSpoof() {
    if (isAppLoading() || spoofSaveInFlight) return;
    const applyBtn = document.getElementById('title-apply-btn');
    if (applyBtn?.dataset.labelFlashing === '1' || applyBtn?.dataset.saving === '1') return;
    const entry = pickerSwapEntry();
    if (!entry?.equip_title_id) {
        showToast('Pick a donor title first.', 'error');
        return;
    }
    // Empty custom text → use the look title's normal catalog text (proxy also
    // copies Text from display_title_id in BattleCars config when custom is blank).
    if (!entry.custom_text) {
        const lookText = effectiveLookText('', entry.display_title_id);
        if (lookText) {
            entry.custom_text = lookText;
        } else if (!entry.display_title_id || entry.display_title_id === 'custom') {
            showToast('Pick a catalog look, or enter custom text.', 'error');
            return;
        }
    }
    if (entry.custom_text && /[\x00-\x1f]/.test(entry.custom_text)) {
        showToast('Custom text cannot include control characters.', 'error');
        return;
    }
    if (entry.category && /["\\\x00-\x1f]/.test(entry.category)) {
        showToast('Category has illegal characters.', 'error');
        return;
    }
    if (document.getElementById('title-color-custom')?.checked && !entry.title_color) {
        showToast('Custom colors need valid 6-digit hex (e.g. AEF7FF).', 'error');
        return;
    }
    ensureTitleSwapsLoaded();
    titleSwaps = titleSwaps.filter((s) => s.equip_title_id !== entry.equip_title_id);
    titleSwaps.unshift(entry);
    try {
        persistTitleSpoofLocal();
        await runToolSave(applyBtn, 'titles', titleSpoofPayload(), { enabled: true });
        renderTitleSwapList();
        flashButtonLabel(applyBtn, 'Saved!');
        showToast('Title remap saved. Restart RL if already in-menu.', 'success');
    } catch (e) {
        showToast(String(e), 'error');
    }
}

async function restoreTitleSwap(index) {
    if (isAppLoading()) return;
    ensureTitleSwapsLoaded();
    if (index < 0 || index >= titleSwaps.length) return;
    const list = document.getElementById('title-swap-list');
    const btn = list?.querySelector(`[data-restore-index="${index}"]`);
    if (btn?.dataset.labelFlashing === '1') return;
    titleSwaps.splice(index, 1);
    try {
        await writeTitleSpoofConfig();

        if (btn) {
            list?.querySelectorAll('[data-restore-index]').forEach((b) => {
                b.style.pointerEvents = 'none';
            });
            const allBtn = document.getElementById('title-restore-all-btn');
            if (allBtn) allBtn.style.pointerEvents = 'none';
            flashButtonLabel(btn, 'Restored!', 1500, () => {
                if (allBtn) allBtn.style.pointerEvents = '';
                renderTitleSwapList();
            });
        } else {
            renderTitleSwapList();
        }
        showToast('Title remap restored.', 'success');
    } catch (e) {
        showToast(String(e), 'error');
    }
}

async function restoreAllTitleSwaps() {
    if (isAppLoading()) return;
    const btn = document.getElementById('title-restore-all-btn');
    if (btn?.dataset.labelFlashing === '1') return;
    titleSwapsLoaded = true;
    titleSwaps = [];
    try {
        await writeTitleSpoofConfig();
        const list = document.getElementById('title-swap-list');
        if (list) {
            list.innerHTML = '<div class="backup-empty">No title remaps yet. Pick a donor and a look (or custom text), then Add swap.</div>';
        }

        if (btn) {
            btn.hidden = false;
            flashButtonLabel(btn, 'Restored!', 1500, () => renderTitleSwapList());
        } else {
            renderTitleSwapList();
        }
        showToast('All title remaps restored.', 'success');
    } catch (e) {
        showToast(String(e), 'error');
    }
}

const CHANGELOG_CACHE_KEY = 'velocityrl_changelog_cache';
const CHANGELOG_CACHE_TTL = 30 * 60 * 1000;

function renderChangelog(releases) {
    const body = document.getElementById('changelog-body');
    const list = Array.isArray(releases) ? releases : (releases?.releases || []);
    if (!list.length) { body.innerHTML = '<div style="color:var(--text-secondary);padding:20px;">No releases found.</div>'; return; }
    body.innerHTML = list.map(r => {
        const tag = r.tag_name || r.name || 'Release';
        const date = r.published_at ? new Date(r.published_at).toLocaleDateString('en-US', { year:'numeric', month:'long', day:'numeric' }) : '';
        return `
            <div class="changelog-release" style="margin-bottom:20px;padding-bottom:16px;border-bottom:1px solid rgba(255,255,255,0.08);">
                <div style="display:flex;align-items:baseline;justify-content:space-between;margin-bottom:6px;">
                    <div class="changelog-release-tag" style="font-size:15px;font-weight:700;color:var(--accent);">${escHtml(tag)}</div>
                    <div class="changelog-release-date" style="font-size:12px;color:var(--muted);">${escHtml(date)}</div>
                </div>
                <div class="changelog-release-body" style="font-size:13px;line-height:1.5;">${formatChangelogNotes(r.body || '')}</div>
            </div>`;
    }).join('');
}

async function openChangelog(forceRefresh = false) {
    document.getElementById('changelog-modal').classList.add('active');
    invoke('get_config').catch(() => ({})).then(cfg => {
        const btn = document.getElementById('toggle-changelog-startup');
        if (btn) btn.textContent = cfg.changelog_on_startup === false ? 'Show on startup' : "Don't show on startup";
    });
    const body = document.getElementById('changelog-body');

    if (!forceRefresh) {
        try {
            const cached = JSON.parse(localStorage.getItem(CHANGELOG_CACHE_KEY) || 'null');
            if (cached && cached.releases && (Date.now() - cached.ts) < CHANGELOG_CACHE_TTL) {
                renderChangelog(cached.releases);
                return;
            }
        } catch {}
    }

    try {
        let releases = null;
        try {
            const ctrl = new AbortController();
            const tid = setTimeout(() => ctrl.abort(), 2500);
            const res = await fetch('https://api.velocityrl.tech/v2/changelog', { signal: ctrl.signal });
            clearTimeout(tid);
            if (res.ok) {
                const data = await res.json();
                if (Array.isArray(data)) releases = data;
                else if (Array.isArray(data?.releases)) releases = data.releases;
            }
        } catch (_) {}

        if (!releases) {
            try {
                const ctrl = new AbortController();
                const tid = setTimeout(() => ctrl.abort(), 2500);
                const ghRes = await fetch('https://api.github.com/repos/bitsfdb/VelocityRL/releases?per_page=50', { signal: ctrl.signal });
                clearTimeout(tid);
                if (ghRes.ok) releases = await ghRes.json();
            } catch (_) {}
        }

        if (releases && Array.isArray(releases) && releases.length) {
            try {
                localStorage.setItem(CHANGELOG_CACHE_KEY, JSON.stringify({ ts: Date.now(), releases }));
            } catch {}
            renderChangelog(releases);
            return;
        }
        throw new Error('No release data found');
    } catch (err) {
        try {
            const cached = JSON.parse(localStorage.getItem(CHANGELOG_CACHE_KEY) || 'null');
            if (cached && cached.releases) {
                renderChangelog(cached.releases);
                return;
            }
        } catch {}

        body.innerHTML = `
            <div class="changelog-release">
                <div class="changelog-release-tag">v2.0.0-alpha.1</div>
                <div class="changelog-release-date">${new Date().toLocaleDateString('en-US', { year:'numeric', month:'long', day:'numeric' })}</div>
                <div class="changelog-release-body">Item swapping, palette support, titles, fake ranks, camera limits, season logo, and PsyNet proxy.</div>
            </div>
            <div style="color:var(--text-secondary);padding:12px 0;font-size:12px;">Could not load changelog. <a href="#" onclick="window.__TAURI__.core.invoke('plugin:shell|open', { path: 'https://api.velocityrl.tech/v2/changelog' }); return false;" style="color:var(--accent-blue);">View on website</a>.</div>`;
    }
}

async function initWorkshopTab() {
    if (!initWorkshopTab._wired) {
        initWorkshopTab._wired = true;

        const progressWrap = document.getElementById('workshop-url-progress');
        const progressFill = document.getElementById('workshop-url-progress-fill');
        const progressText = document.getElementById('workshop-url-progress-text');

        window.__TAURI__?.event?.listen('map-download-progress', (evt) => {
            const p = evt?.payload || {};
            if (!progressWrap) return;
            progressWrap.style.display = 'flex';
            const indeterminate = !(typeof p.percent === 'number' && p.percent >= 0);
            if (progressFill) {
                progressFill.classList.toggle('indeterminate', indeterminate);
                progressFill.style.width = indeterminate ? '100%' : `${p.percent}%`;
            }
            const pctEl = document.getElementById('workshop-url-progress-pct');
            if (progressText) {
                if (p.phase === 'install') {
                    progressText.textContent = 'Installing map…';
                    if (pctEl) pctEl.textContent = '';
                    return;
                }
                const mb = (p.downloaded / (1024 * 1024)).toFixed(1);
                progressText.textContent = indeterminate
                    ? `Downloading map… ${mb} MB`
                    : p.total > 0
                        ? `Downloading map… ${p.percent}% — ${(p.downloaded / (1024 * 1024)).toFixed(1)} / ${(p.total / (1024 * 1024)).toFixed(1)} MB`
                        : `Downloading map… ${mb} MB`;
            }
            if (pctEl) pctEl.textContent = indeterminate ? '' : `${p.percent}%`;
        });

        const urlInstall = async () => {
            const inp = document.getElementById('workshop-url-input');
            const url = (inp?.value || '').trim();
            if (!url) { showToast('Paste a direct .upk or .zip URL first.', 'error'); return; }
            const btn = document.getElementById('workshop-url-btn');
            if (btn) { btn.disabled = true; btn.textContent = 'Downloading…'; }
            if (progressWrap) {
                progressWrap.style.display = 'flex';
                if (progressFill) progressFill.style.width = '0%';
                if (progressText) progressText.textContent = 'Starting…';
            }
            try {
                if (url.toLowerCase().endsWith('.zip')) {
                    const imported = await invoke('workshop_import_bakkes_zip', { zipUrl: url });
                    await invoke('workshop_install_custom_map', {
                        sourcePath: imported.path,
                        name: null,
                    });
                } else {
                    await invoke('workshop_install_map_from_url', { url, name: null });
                }
                showToast('Map loaded! Join Underpass in Rocket League (Free Play or Exhibition) to play.', 'success');
                if (inp) inp.value = '';
                await refreshWorkshopInstalled();
                await refreshWorkshopLibrary();
            } catch (e) {
                showToast(String(e), 'error');
            } finally {
                if (btn) { btn.disabled = false; btn.textContent = 'Install from URL'; }
                setTimeout(() => { if (progressWrap) progressWrap.style.display = 'none'; }, 1500);
            }
        };

        document.getElementById('workshop-url-btn')?.addEventListener('click', urlInstall);
        document.getElementById('workshop-url-input')?.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') urlInstall();
        });

        document.getElementById('workshop-restore-btn')?.addEventListener('click', async () => {
            try {
                await invoke('workshop_restore_original_map');
                showToast('Original Underpass map restored.', 'success');
                await refreshWorkshopInstalled();
            } catch (e) {
                showToast(String(e), 'error');
            }
        });

        const dropArea = document.getElementById('workshop-drop-area');
        const pickAndInstall = async () => {
            const picked = await openDialog({
                multiple: false,
                directory: false,
                title: 'Pick a map (.zip, .upk or .udk)',
                filters: [{ name: 'Map', extensions: ['zip', 'upk', 'udk'] }],
            });
            if (!picked) return;
            const pickedPath = Array.isArray(picked) ? picked[0] : picked;
            try {
                let sourcePath = pickedPath;
                let suggested = pickedPath.split(/[\/]/).pop().replace(/\.(zip|upk|udk)$/i, '');
                if (/\.zip$/i.test(pickedPath)) {
                    const imported = await invoke('workshop_import_local_zip', { path: pickedPath });
                    sourcePath = imported.path;
                    suggested = imported.name || suggested;
                }
                const name = await appDialog({
                    title: 'Name this map',
                    message: 'What should this map show as in VelocityRL?',
                    input: suggested,
                    okLabel: 'Install',
                });
                if (name === null) { await refreshWorkshopLibrary(); return; }
                const inst = await invoke('workshop_install_custom_map', {
                    sourcePath,
                    name: (name || '').trim() || null,
                });
                showToast(`"${escHtml(inst.map_name)}" loaded! Join Underpass in Rocket League (Free Play or Exhibition) to play.`, 'success');
                await refreshWorkshopInstalled();
                await refreshWorkshopLibrary();
            } catch (e) {
                showToast(String(e), 'error');
            }
        };
        dropArea?.addEventListener('click', pickAndInstall);

        document.getElementById('workshop-add-map-btn')?.addEventListener('click', pickAndInstall);

        document.getElementById('workshop-preset-save-btn')?.addEventListener('click', async () => {
            const name = await appDialog({ title: 'Save map preset', message: 'Map preset name:', input: 'My map', okLabel: 'Save' });
            if (!name || !name.trim()) return;
            try {
                const preset = await invoke('workshop_save_map_preset', { name: name.trim() });
                showToast(`Map preset <strong>${escHtml(preset.name)}</strong> saved.`, 'success');
                refreshWorkshopPresets();
            } catch (e) {
                showToast(String(e), 'error');
            }
        });

        window.__TAURI__?.event?.listen('bakkes-map-imported', async (evt) => {
            const p = evt?.payload || {};
            const progressWrap = document.getElementById('workshop-url-progress');
            const progressFill = document.getElementById('workshop-url-progress-fill');
            if (progressWrap) {
                if (progressFill) progressFill.classList.remove('indeterminate');
                setTimeout(() => { progressWrap.style.display = 'none'; }, 1200);
            }
            if (p.error) showToast(`Map import failed: ${p.error}`, 'error');
            else showToast(`Map "${p.name}" added to your custom maps.`, 'success');
            await refreshWorkshopLibrary();
        });

        window.__TAURI__?.event?.listen('workshop-map-restored', async () => {
            showToast('Game closed — original Underpass restored automatically.', 'info');
            await refreshWorkshopInstalled();
        });
    }

    if (!initWorkshopTab._loaded) {
        initWorkshopTab._loaded = true;
        await refreshWorkshopLibrary();
        await refreshWorkshopInstalled();
        await refreshWorkshopPresets();
    }
}

function resolveThumbnailSrc(src) {
    if (!src) return '';
    if (src.startsWith('http://') || src.startsWith('https://') || src.startsWith('data:')) return src;
    if (window.__TAURI__?.core?.convertFileSrc) {
        return window.__TAURI__.core.convertFileSrc(src);
    }
    return src;
}

function getMapThumbnailUrl(name, path, explicitThumb) {
    if (explicitThumb) return explicitThumb;
    if (path) {
        const pThumb = localStorage.getItem('vrl_map_thumb_path_' + path);
        if (pThumb) return pThumb;
    }
    if (name) {
        const cleanName = name.toLowerCase().trim();
        const nThumb = localStorage.getItem('vrl_map_thumb_' + cleanName);
        if (nThumb) return nThumb;
        for (let i = 0; i < localStorage.length; i++) {
            const k = localStorage.key(i);
            if (k && k.startsWith('vrl_map_thumb_')) {
                const sub = k.replace('vrl_map_thumb_', '');
                if (sub && (cleanName.includes(sub) || sub.includes(cleanName.slice(0, 10)))) {
                    return localStorage.getItem(k);
                }
            }
        }
    }
    return '';
}

async function autoFetchMissingThumbnail(mapName) {
    if (!mapName) return null;
    return localStorage.getItem('vrl_map_thumb_' + mapName.toLowerCase().trim());
}

async function refreshWorkshopLibrary() {
    const list = document.getElementById('workshop-library-list');
    if (!list) return;
    list.innerHTML = '';

    const guideBanner = document.createElement('div');
    guideBanner.className = 'map-how-to-play-banner';
    guideBanner.innerHTML = `
        <div class="map-how-to-play-icon">ℹ️</div>
        <div class="map-how-to-play-text">
            <strong>How to play your custom map in Rocket League:</strong><br>
            Custom maps replace the <em>Underpass</em> arena. After loading a map below, start Rocket League and join:
            <span style="display:block;margin-top:2px;">• <strong>Play → Training → Free Play → Underpass</strong></span>
            <span style="display:block;">• Or <strong>Play → Custom Games → Exhibition Match → Arena: Underpass</strong></span>
        </div>
    `;
    list.appendChild(guideBanner);

    let installed = null;
    try { installed = await invoke('workshop_get_installed'); } catch {}

    const replacedWrap = document.createElement('div');
    replacedWrap.style.cssText = 'margin-bottom:14px;';
    const replacedTitle = document.createElement('p');
    replacedTitle.className = 'switch-title';
    replacedTitle.style.cssText = 'margin:0 0 6px 0;font-weight:600;font-size:12px;';
    replacedTitle.textContent = 'Replaced in-game';
    replacedWrap.appendChild(replacedTitle);

    if (installed) {
        const row = document.createElement('div');
        row.className = 'backup-item';
        row.style.cssText = 'display:flex;align-items:center;gap:12px;border:1px solid var(--accent-blue);padding:8px 12px;border-radius:6px;background:#181818;';

        const thumbWrap = document.createElement('div');
        thumbWrap.className = 'map-item-thumb-wrap';
        let thumbUrl = getMapThumbnailUrl(installed.map_name, installed.source_path, installed.thumbnail_url);
        if (thumbUrl) {
            const img = document.createElement('img');
            img.src = resolveThumbnailSrc(thumbUrl);
            img.className = 'map-item-thumb';
            img.alt = installed.map_name;
            img.onerror = () => { img.style.display = 'none'; fallback.style.display = 'flex'; };
            thumbWrap.appendChild(img);
        }
        const fallback = document.createElement('div');
        fallback.className = 'map-item-thumb-fallback';
        fallback.textContent = 'MAP';
        if (thumbUrl) fallback.style.display = 'none';
        thumbWrap.appendChild(fallback);
        row.appendChild(thumbWrap);

        if (!thumbUrl && installed.map_name) {
            autoFetchMissingThumbnail(installed.map_name).then(fetched => {
                if (fetched) {
                    fallback.style.display = 'none';
                    let img = thumbWrap.querySelector('img');
                    if (!img) {
                        img = document.createElement('img');
                        img.className = 'map-item-thumb';
                        img.alt = installed.map_name;
                        thumbWrap.appendChild(img);
                    }
                    img.src = resolveThumbnailSrc(fetched);
                    img.style.display = 'block';
                }
            });
        }

        const info = document.createElement('div');
        info.style.cssText = 'flex:1;min-width:0;';
        const nm = document.createElement('p');
        nm.className = 'switch-title';
        nm.style.cssText = 'margin:0;font-weight:700;font-size:13px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;display:flex;align-items:center;';
        nm.textContent = installed.map_name;

        const activeBadge = document.createElement('span');
        activeBadge.className = 'map-active-pill';
        activeBadge.textContent = 'ACTIVE';
        nm.appendChild(activeBadge);

        const sub = document.createElement('p');
        sub.className = 'field-hint';
        sub.style.cssText = 'margin:2px 0 0 0;font-size:11px;color:var(--text-secondary);';
        sub.innerHTML = '<span style="color:var(--accent-blue);font-weight:600;">Active in-game:</span> Join <strong style="color:#fff;">Underpass</strong> in Free Play or Exhibition to play.';
        info.appendChild(nm);
        info.appendChild(sub);

        const restoreBtn = document.createElement('button');
        restoreBtn.className = 'action-btn action-btn-secondary';
        restoreBtn.type = 'button';
        restoreBtn.textContent = 'Restore Original';
        restoreBtn.addEventListener('click', async () => {
            restoreBtn.disabled = true;
            try {
                await invoke('workshop_restore');
                showToast('Original Underpass restored.', 'success');
                await refreshWorkshopLibrary();
                await refreshWorkshopInstalled();
            } catch (e) {
                showToast(String(e), 'error');
                restoreBtn.disabled = false;
            }
        });
        row.appendChild(info);
        row.appendChild(restoreBtn);
        replacedWrap.appendChild(row);
    } else {
        const empty = document.createElement('div');
        empty.className = 'backup-empty';
        empty.textContent = 'Nothing replaced — the game is using the original Underpass.';
        replacedWrap.appendChild(empty);
    }
    list.appendChild(replacedWrap);

    const dlTitle = document.createElement('p');
    dlTitle.className = 'switch-title';
    dlTitle.style.cssText = 'margin:0 0 6px 0;font-weight:600;font-size:12px;';
    dlTitle.textContent = 'Downloaded maps';
    list.appendChild(dlTitle);

    let lib = [];
    try { lib = await invoke('workshop_get_map_library'); } catch (e) {
        const err = document.createElement('div');
        err.className = 'backup-empty';
        err.textContent = `Could not load library: ${String(e)}`;
        list.appendChild(err);
        return;
    }
    if (!lib.length) {
        const empty = document.createElement('div');
        empty.className = 'backup-empty';
        empty.textContent = 'No custom maps yet. Grab one from the Maps catalog or click "Add map file".';
        list.appendChild(empty);
        return;
    }
    for (const entry of lib) {
        const row = document.createElement('div');
        row.className = 'backup-item';
        row.style.cssText = 'display:flex;align-items:center;gap:12px;padding:8px 12px;border-radius:6px;border:1px solid var(--border);background:#181818;margin-bottom:6px;';

        const thumbWrap = document.createElement('div');
        thumbWrap.className = 'map-item-thumb-wrap';
        let thumbUrl = getMapThumbnailUrl(entry.name, entry.path, entry.thumbnail_url);
        if (thumbUrl) {
            const img = document.createElement('img');
            img.src = resolveThumbnailSrc(thumbUrl);
            img.className = 'map-item-thumb';
            img.alt = entry.name;
            img.onerror = () => { img.style.display = 'none'; fallback.style.display = 'flex'; };
            thumbWrap.appendChild(img);
        }
        const fallback = document.createElement('div');
        fallback.className = 'map-item-thumb-fallback';
        fallback.textContent = 'MAP';
        if (thumbUrl) fallback.style.display = 'none';
        thumbWrap.appendChild(fallback);
        row.appendChild(thumbWrap);

        if (!thumbUrl && entry.name) {
            autoFetchMissingThumbnail(entry.name).then(fetched => {
                if (fetched) {
                    fallback.style.display = 'none';
                    let img = thumbWrap.querySelector('img');
                    if (!img) {
                        img = document.createElement('img');
                        img.className = 'map-item-thumb';
                        img.alt = entry.name;
                        thumbWrap.appendChild(img);
                    }
                    img.src = resolveThumbnailSrc(fetched);
                    img.style.display = 'block';
                }
            });
        }

        const info = document.createElement('div');
        info.style.cssText = 'flex:1;min-width:0;';
        const nm = document.createElement('p');
        nm.className = 'switch-title';
        nm.style.cssText = 'margin:0;font-weight:600;font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;display:flex;align-items:center;';
        nm.textContent = entry.name;
        nm.title = entry.path;

        const active = installed && installed.source_path &&
            installed.source_path.toLowerCase() === String(entry.path).toLowerCase();
        if (active) {
            const badge = document.createElement('span');
            badge.className = 'map-active-pill';
            badge.textContent = 'LOADED (UNDERPASS)';
            nm.appendChild(badge);
        }
        info.appendChild(nm);
        const loadBtn = document.createElement('button');
        loadBtn.className = 'action-btn';
        loadBtn.type = 'button';
        loadBtn.textContent = active ? 'Reload' : 'Load';
        loadBtn.addEventListener('click', async () => {
            loadBtn.disabled = true;
            try {
                const inst = await invoke('workshop_install_from_library', { path: entry.path });
                showToast(`"${inst.map_name}" loaded! Join Underpass in Rocket League (Free Play or Exhibition) to play.`, 'success');
                await refreshWorkshopLibrary();
                await refreshWorkshopInstalled();
            } catch (e) {
                showToast(String(e), 'error');
            } finally {
                loadBtn.disabled = false;
            }
        });
        const delBtn = document.createElement('button');
        delBtn.className = 'action-btn action-btn-secondary';
        delBtn.type = 'button';
        delBtn.textContent = 'Remove';
        delBtn.addEventListener('click', async () => {
            try {
                await invoke('workshop_remove_from_library', { path: entry.path });
                refreshWorkshopLibrary();
            } catch (e) {
                showToast(String(e), 'error');
            }
        });
        row.appendChild(info);
        row.appendChild(loadBtn);
        row.appendChild(delBtn);
        list.appendChild(row);
    }
}

async function refreshWorkshopPresets() {
    const list = document.getElementById('workshop-preset-list');
    if (!list) return;
    try {
        const presets = await invoke('workshop_get_map_presets');
        if (!presets.length) {
            list.innerHTML = '<div class="backup-empty">No map presets yet. Install a map, then click "Save loaded map as preset".</div>';
            return;
        }
        list.innerHTML = '';
        for (const p of presets) {
            const row = document.createElement('div');
            row.className = 'backup-item';
            row.style.cssText = 'display:flex;align-items:center;gap:10px;';
            const info = document.createElement('div');
            info.style.cssText = 'flex:1;min-width:0;';
            const nm = document.createElement('p');
            nm.className = 'switch-title';
            nm.style.cssText = 'margin:0;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
            nm.textContent = p.name;
            nm.title = p.name;
            const sub = document.createElement('p');
            sub.className = 'field-hint';
            sub.style.cssText = 'margin:0;font-size:11px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
            sub.textContent = p.map_name;
            sub.title = p.map_name;
            info.appendChild(nm);
            info.appendChild(sub);
            const applyBtn = document.createElement('button');
            applyBtn.className = 'action-btn';
            applyBtn.type = 'button';
            applyBtn.textContent = 'Load';
            applyBtn.addEventListener('click', async () => {
                applyBtn.disabled = true;
                try {
                    const msg = await invoke('workshop_apply_map_preset', { id: p.id });
                    showToast(msg, 'success');
                    await refreshWorkshopInstalled();
                } catch (e) {
                    showToast(String(e), 'error');
                } finally {
                    applyBtn.disabled = false;
                }
            });
            const delBtn = document.createElement('button');
            delBtn.className = 'action-btn action-btn-secondary';
            delBtn.type = 'button';
            delBtn.textContent = 'Delete';
            delBtn.addEventListener('click', async () => {
                try {
                    await invoke('workshop_delete_map_preset', { id: p.id });
                    refreshWorkshopPresets();
                } catch (e) {
                    showToast(String(e), 'error');
                }
            });
            row.appendChild(info);
            row.appendChild(applyBtn);
            row.appendChild(delBtn);
            list.appendChild(row);
        }
    } catch (e) {
        list.innerHTML = `<div class="backup-empty">Failed to load map presets: ${escHtml(String(e))}</div>`;
    }
}

async function refreshWorkshopInstalled() {
    const status = document.getElementById('workshop-installed-status');
    if (!status) return;
    let inst = null;
    try { inst = await invoke('workshop_get_installed'); } catch {}
    if (inst) {
        status.style.display = 'block';
        status.textContent = `Loaded map: ${inst.map_name}`;
    } else {
        status.style.display = 'none';
    }
}


// The app is not a web page: no developer tools, print, save, view source,
// find, reload, back/forward or zoom from the keyboard or mouse wheel.
(() => {
    const blockedWithCtrl = new Set(['p', 's', 'u', 'r', 'f', 'g', 'o', 'j', 'k', 'l', 'h', 'd', 'n', 't', 'w', '+', '-', '=', '0']);
    const blockedWithCtrlShift = new Set(['i', 'j', 'c', 'r', 'p', 'n', 't', 'k', 'e', 'delete']);
    document.addEventListener('keydown', (e) => {
        const key = String(e.key || '').toLowerCase();
        const ctrl = e.ctrlKey || e.metaKey;
        const bad =
            key === 'f12' || key === 'f5' || key === 'f3' || key === 'f7' || key === 'f11' ||
            (ctrl && !e.shiftKey && !e.altKey && blockedWithCtrl.has(key)) ||
            (ctrl && e.shiftKey && blockedWithCtrlShift.has(key)) ||
            (e.altKey && (key === 'arrowleft' || key === 'arrowright'));
        if (bad) {
            e.preventDefault();
            e.stopPropagation();
        }
    }, true);
    document.addEventListener('wheel', (e) => { if (e.ctrlKey) e.preventDefault(); }, { passive: false, capture: true });
    window.print = () => {};
})();

// No page menu, but text boxes keep theirs for Cut, Copy and Paste.
document.addEventListener('contextmenu', (e) => { if (!e.target.closest?.('input, textarea')) e.preventDefault(); });

function installUiDiagnostics() {
    let lastTick = performance.now();
    let heartbeatBusy = false;
    let previousCallMs = 0;
    const log = message => invoke('append_launch_log', { message }).catch(() => {});
    setInterval(() => {
        const now = performance.now();
        const elapsed = Math.round(now - lastTick);
        lastTick = now;
        if (heartbeatBusy) return;
        heartbeatBusy = true;
        log(`ui heartbeat: elapsed=${elapsed}ms previousCall=${previousCallMs}ms hidden=${document.hidden} focused=${document.hasFocus()}`)
            .finally(() => {
                previousCallMs = Math.round(performance.now() - now);
                heartbeatBusy = false;
            });
    }, 5000);
    window.addEventListener('error', event => log(`ui error: ${event.message} at ${event.filename}:${event.lineno}`));
    window.addEventListener('unhandledrejection', event => log(`ui rejection: ${String(event.reason?.stack || event.reason).slice(0, 2000)}`));
}

async function renderWeather() {
    const host = document.getElementById('weather-list');
    if (!host) return;
    let arenas;
    try {
        arenas = await invoke('weather_list');
    } catch (err) {
        host.innerHTML = `<p class="field-hint">${escHtml(String(err))}</p>`;
        return;
    }
    const thumb = (stem) => `https://api.velocityrl.tech/thumbnails/maps/${stem.toLowerCase()}.png`;
    const card = (a, stem, label, installed) => {
        const on = (a.chosen || '') === stem;
        return `<button type="button" class="weather-card${on ? ' active' : ''}" data-variant="${escHtml(stem)}" ${!installed ? 'disabled title="Not in your game files"' : (stem && a.supported === false) ? 'disabled title="Weather is not supported for this arena yet"' : ''}
            style="position:relative;width:168px;height:96px;border-radius:10px;overflow:hidden;padding:0;border:2px solid ${on ? 'var(--accent-blue, #4f8cff)' : 'transparent'};background:#15171c;cursor:${installed ? 'pointer' : 'not-allowed'};opacity:${installed ? 1 : 0.4};">
            ${stem ? `<img src="${thumb(stem)}" alt="" loading="lazy" onerror="this.remove()" style="position:absolute;inset:0;width:100%;height:100%;object-fit:cover;">` : ''}
            <span style="position:absolute;left:0;right:0;bottom:0;padding:6px 8px;font-size:12px;font-weight:600;color:#fff;text-align:left;background:linear-gradient(transparent,rgba(0,0,0,0.85));">${escHtml(label)}</span>
        </button>`;
    };
    host.innerHTML = arenas.map(a => `
        <div class="weather-row" data-arena="${escHtml(a.id)}" style="display:flex;flex-direction:column;gap:8px;">
            <span class="switch-title">${escHtml(a.name)}</span>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
                ${card(a, '', "Game's choice", true)}
                ${a.variants.map(v => card(a, v.stem, v.label, v.installed)).join('')}
            </div>
        </div>`).join('');
}

function initWeather() {
    const host = document.getElementById('weather-list');
    if (!host || host.dataset.wired) return;
    host.dataset.wired = '1';
    host.addEventListener('click', async (e) => {
        const btn = e.target.closest('button[data-variant]');
        if (!btn || btn.disabled) return;
        const arena = btn.closest('.weather-row').dataset.arena;
        try {
            const overlay = document.createElement('span');
            overlay.style.cssText = 'position:absolute;inset:0;display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,0.6);color:#fff;font-size:12px;font-weight:600;';
            overlay.innerHTML = BUSY_SPINNER + 'Applying…';
            btn.appendChild(overlay);
            host.style.pointerEvents = 'none';
            let errors;
            try {
                errors = await invoke('weather_set', { arena, variant: btn.dataset.variant || null });
            } finally {
                host.style.pointerEvents = '';
                overlay.remove();
            }
            if (errors?.length) showToast(errors.join('\n'), 'error');
            await renderWeather();
        } catch (err) {
            showToast(String(err), 'error');
        }
    });
}

function renderAds(state) {
    const pane = document.getElementById('custom-ads-pane');
    if (!pane || !state) return;
    pane.querySelectorAll('[data-ads-mode]').forEach(b => {
        b.classList.toggle('action-btn-secondary', b.dataset.adsMode !== state.mode);
    });
    const shapes = document.getElementById('ads-shapes');
    if (shapes) shapes.style.display = state.mode === 'custom' ? 'flex' : 'none';
    pane.querySelectorAll('.ads-shape').forEach(row => {
        const shape = row.dataset.shape;
        const img = row.querySelector('img');
        if (img && state.images?.[shape]) img.src = state.images[shape];
        const reset = row.querySelector('[data-ads-act="clear"]');
        if (reset) reset.disabled = !(state.custom || []).includes(shape);
    });
}

async function initAds() {
    const pane = document.getElementById('custom-ads-pane');
    if (!pane) return;
    if (!pane.dataset.wired) {
        pane.dataset.wired = '1';
        pane.addEventListener('click', async (e) => {
            try {
                const modeBtn = e.target.closest('[data-ads-mode]');
                if (modeBtn) {
                    renderAds(await invoke('ads_set_mode', { mode: modeBtn.dataset.adsMode }));
                    return;
                }
                const act = e.target.closest('[data-ads-act]');
                if (!act) return;
                const shape = act.closest('.ads-shape').dataset.shape;
                if (act.dataset.adsAct === 'pick') {
                    const path = await openDialog({ multiple: false, title: 'Choose a banner image', filters: [{ name: 'Image', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }] });
                    if (!path) return;
                    renderAds(await invoke('ads_set_image', { shape, path: Array.isArray(path) ? path[0] : path }));
                } else {
                    renderAds(await invoke('ads_clear_image', { shape }));
                }
            } catch (err) {
                showToast(String(err), 'error');
            }
        });
    }
    renderAds(await invoke('ads_get').catch(() => null));
}

const BUSY_SPINNER = '<span style="display:inline-block;width:14px;height:14px;border:2px solid rgba(255,255,255,0.25);border-top-color:#fff;border-radius:50%;animation:spin 0.8s linear infinite;vertical-align:-2px;margin-right:8px;"></span>';

// Runs `work` while `btn` shows a spinner and `label`; `lock` (optional) is
// dimmed and made unclickable until it finishes.
async function withBusy(btn, label, lock, work) {
    const oldHtml = btn?.innerHTML;
    const oldDisabled = btn?.disabled;
    if (btn) { btn.disabled = true; btn.innerHTML = BUSY_SPINNER + escHtml(label); }
    if (lock) { lock.style.pointerEvents = 'none'; lock.style.opacity = '0.6'; }
    try {
        return await work();
    } finally {
        if (btn && btn.isConnected) { btn.innerHTML = oldHtml; btn.disabled = oldDisabled; }
        if (lock) { lock.style.pointerEvents = ''; lock.style.opacity = ''; }
    }
}

const mergeState = { arenas: [], merges: [], pick: { core: null, scenery: null }, slot: 'core' };
const mapThumb = (stem) => `https://api.velocityrl.tech/thumbnails/maps/${stem.toLowerCase()}.png`;
// In-game arena names by file (ui/maps.json); unknown files fall back to the file name.
let ARENA_NAMES = {};
fetch('maps.json').then(r => r.json()).then(n => { ARENA_NAMES = n || {}; }).catch(() => {});
const arenaLabel = (stem) => ARENA_NAMES[String(stem).toLowerCase()] || stem.replace(/_P$/i, '').replace(/_/g, ' ');

function renderMerge() {
    const pane = document.getElementById('merge-pane');
    if (!pane) return;
    for (const key of ['core', 'scenery']) {
        const el = pane.querySelector(`[data-merge-slot="${key}"]`);
        const stem = mergeState.pick[key];
        el.style.borderColor = mergeState.slot === key ? 'var(--accent-blue, #4f8cff)' : 'var(--border)';
        el.querySelector('.merge-slot-name').textContent = stem ? arenaLabel(stem) : '—';
        el.querySelector('.merge-slot-thumb').style.backgroundImage = stem ? `url("${mapThumb(stem)}")` : 'none';
    }
    const ready = mergeState.pick.core && mergeState.pick.scenery && mergeState.pick.core !== mergeState.pick.scenery;
    document.getElementById('merge-add').disabled = !ready;
    document.getElementById('merge-grid-title').textContent = mergeState.slot === 'core' ? '1 · Field' : '2 · Scenery';
    document.getElementById('merge-list').innerHTML = mergeState.merges.length
        ? mergeState.merges.map((m, i) => `
            <div style="display:flex;align-items:center;gap:12px;padding:8px 10px;border:1px solid var(--border);border-radius:10px;">
                <span style="width:72px;height:40px;border-radius:6px;background:#15171c url('${mapThumb(m.core)}') center/cover;"></span>
                <span class="switch-title">${escHtml(arenaLabel(m.core))}</span>
                <span style="color:var(--muted);">with scenery of</span>
                <span style="width:72px;height:40px;border-radius:6px;background:#15171c url('${mapThumb(m.scenery)}') center/cover;"></span>
                <span class="switch-title" style="flex:1;">${escHtml(arenaLabel(m.scenery))}</span>
                <button type="button" class="action-btn action-btn-secondary" data-merge-remove="${i}">Remove</button>
            </div>`).join('')
        : '<p class="field-hint" style="margin:0;">No merges yet.</p>';
    const q = (document.getElementById('merge-search')?.value || '').trim().toLowerCase();
    document.getElementById('merge-grid').innerHTML = mergeState.arenas
        .filter(s => !q || arenaLabel(s).toLowerCase().includes(q) || s.toLowerCase().includes(q))
        .sort((x, y) => arenaLabel(x).localeCompare(arenaLabel(y)))
        .map(s => `<button type="button" data-merge-arena="${escHtml(s)}" style="position:relative;height:112px;border-radius:10px;overflow:hidden;padding:0;border:2px solid ${Object.values(mergeState.pick).includes(s) ? 'var(--accent-blue, #4f8cff)' : 'transparent'};background:#15171c;cursor:pointer;">
                <img src="${mapThumb(s)}" alt="" loading="lazy" onerror="this.remove()" style="position:absolute;inset:0;width:100%;height:100%;object-fit:cover;">
                <span style="position:absolute;left:0;right:0;bottom:0;padding:6px 8px;font-size:12px;font-weight:600;color:#fff;text-align:left;background:linear-gradient(transparent,rgba(0,0,0,0.85));">${escHtml(arenaLabel(s))}</span>
            </button>`).join('');
}

async function saveMerges(merges) {
    const errors = await invoke('merge_set', { merges });
    mergeState.merges = merges;
    if (errors?.length) showToast(errors.join('\n'), 'error');
    renderMerge();
}

async function initMerge() {
    const pane = document.getElementById('merge-pane');
    if (!pane) return;
    try {
        if (!Object.keys(ARENA_NAMES).length) ARENA_NAMES = await fetch('maps.json').then(r => r.json()).catch(() => ({}));
        const st = await invoke('merge_list');
        // Only the arenas the API has (ui/maps.json), and only if installed.
        mergeState.arenas = (st.arenas || []).filter(stem => ARENA_NAMES[stem.toLowerCase()]);
        mergeState.merges = st.merges || [];
    } catch (err) {
        document.getElementById('merge-grid').innerHTML = `<p class="field-hint">${escHtml(String(err))}</p>`;
        return;
    }
    if (!pane.dataset.wired) {
        pane.dataset.wired = '1';
        document.getElementById('merge-search')?.addEventListener('input', renderMerge);
        pane.addEventListener('click', async (e) => {
            const slot = e.target.closest('[data-merge-slot]');
            if (slot) { mergeState.slot = slot.dataset.mergeSlot; renderMerge(); return; }
            const arena = e.target.closest('[data-merge-arena]');
            if (arena) {
                mergeState.pick[mergeState.slot] = arena.dataset.mergeArena;
                if (mergeState.slot === 'core' && !mergeState.pick.scenery) mergeState.slot = 'scenery';
                renderMerge();
                return;
            }
            const remove = e.target.closest('[data-merge-remove]');
            try {
                const card = remove?.closest('.card') || e.target.closest('.card');
                if (remove) {
                    const next = mergeState.merges.filter((_, i) => i !== Number(remove.dataset.mergeRemove));
                    await withBusy(remove, 'Removing…', card, () => saveMerges(next));
                    return;
                }
                const addBtn = e.target.closest('#merge-add');
                if (addBtn) {
                    const add = { core: mergeState.pick.core, scenery: mergeState.pick.scenery };
                    const hint = document.getElementById('merge-hint');
                    if (hint) hint.textContent = `Merging ${arenaLabel(add.scenery)} scenery around ${arenaLabel(add.core)}… this takes a few seconds.`;
                    try {
                        await withBusy(addBtn, 'Merging…', card, () => saveMerges([...mergeState.merges.filter(m => m.core !== add.core), add]));
                        if (hint) hint.textContent = 'Merged. Load the field arena in game to see it.';
                    } catch (err) {
                        if (hint) hint.textContent = String(err);
                        throw err;
                    }
                    mergeState.pick = { core: null, scenery: null };
                    mergeState.slot = 'core';
                    renderMerge();
                }
            } catch (err) {
                showToast(String(err), 'error');
            }
        });
    }
    renderMerge();
}

function renderFakeFriends(list) {
    const host = document.getElementById('friends-list');
    if (!host) return;
    const STATUSES = [['online', 'Online'], ['away', 'Away'], ['dnd', 'Do not disturb'], ['offline', 'Offline']];
    host.innerHTML = (list || []).length
        ? list.map(f => `<div class="fake-friend card" data-friend="${escHtml(f.account_id)}" style="display:flex;flex-direction:column;gap:10px;padding:12px 14px;">
            <div style="display:flex;align-items:center;gap:10px;">
                <span class="switch-title" style="flex:1;min-width:0;font-family:monospace;font-size:12px;">${escHtml(f.account_id)}</span>
                <span class="field-hint ff-saved" style="opacity:0;transition:opacity .2s;">Saved</span>
                <button type="button" class="action-btn action-btn-secondary" data-friend-remove="${escHtml(f.account_id)}">Remove</button>
            </div>
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                ${STATUSES.map(([v, label]) => `<button type="button" class="action-btn ${f.status === v ? '' : 'action-btn-secondary'}" data-ff-status="${v}">${label}</button>`).join('')}
                <label class="switch-row" style="margin:0 0 0 10px;">
                    <input type="checkbox" class="switch-input" role="switch" data-ff="in_game" ${f.in_game ? 'checked' : ''}>
                    <span class="switch-ui" aria-hidden="true"><span class="switch-track"><span class="switch-thumb"></span></span></span>
                    <span class="switch-copy"><span class="switch-title">In a match</span></span>
                </label>
            </div>
            <input type="text" data-ff="activity" value="${escHtml(f.activity || '')}" placeholder="Activity, e.g. Ranked Doubles · 2-1" maxlength="80" style="background:var(--input-bg);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:8px 12px;font-size:12px;">
        </div>`).join('')
        : '<p class="field-hint" style="margin:0;">No fake friends yet.</p>';
}

async function saveFakeFriend(row) {
    const status = row.querySelector('[data-ff-status]:not(.action-btn-secondary)')?.dataset.ffStatus || 'online';
    try {
        await invoke('fake_friends_update', {
            accountId: row.dataset.friend,
            status,
            inGame: row.querySelector('[data-ff="in_game"]').checked,
            activity: row.querySelector('[data-ff="activity"]').value,
        });
        const saved = row.querySelector('.ff-saved');
        if (saved) { saved.style.opacity = '1'; clearTimeout(saved._t); saved._t = setTimeout(() => { saved.style.opacity = '0'; }, 1200); }
    } catch (err) {
        showToast(String(err), 'error');
    }
}

async function initFakeFriends() {
    const pane = document.getElementById('custom-friends-pane');
    if (!pane) return;
    if (!pane.dataset.wired) {
        pane.dataset.wired = '1';
        const add = async () => {
            const idEl = document.getElementById('friends-id');
            try {
                renderFakeFriends(await invoke('fake_friends_add', { accountId: idEl.value, note: '' }));
                flashButtonLabel(document.getElementById('friends-add'), 'Added');
                idEl.value = '';
            } catch (err) {
                showToast(String(err), 'error');
            }
        };
        document.getElementById('friends-add')?.addEventListener('click', add);
        document.getElementById('friends-id')?.addEventListener('keydown', e => { if (e.key === 'Enter') add(); });
        document.getElementById('friends-discord-link')?.addEventListener('click', e => {
            e.preventDefault();
            invoke('open_external_url', { url: 'https://discord.gg/2HhBNbrGMj' });
        });
        pane.addEventListener('change', e => {
            const row = e.target.closest('.fake-friend');
            if (row && e.target.matches('[data-ff]')) saveFakeFriend(row);
        });
        pane.addEventListener('click', async e => {
            const st = e.target.closest('[data-ff-status]');
            if (st) {
                const row = st.closest('.fake-friend');
                row.querySelectorAll('[data-ff-status]').forEach(b => b.classList.toggle('action-btn-secondary', b !== st));
                saveFakeFriend(row);
                return;
            }
            const rm = e.target.closest('[data-friend-remove]');
            if (!rm) return;
            try {
                renderFakeFriends(await invoke('fake_friends_remove', { accountId: rm.dataset.friendRemove }));
            } catch (err) {
                showToast(String(err), 'error');
            }
        });
    }
    renderFakeFriends(await invoke('fake_friends_list').catch(() => []));
}

async function initPresence() {
    const on = document.getElementById('presence-enabled');
    const text = document.getElementById('presence-text');
    const btn = document.getElementById('presence-save-btn');
    const offline = document.getElementById('presence-offline');
    if (!on || !text || !btn) return;
    const cfg = await invoke('get_presence_config');
    on.checked = !!cfg?.enabled;
    if (offline) offline.checked = !!cfg?.hide_game;
    text.value = cfg?.text || '';
    const save = async (announce) => {
        try {
            const saved = await invoke('set_presence_config', { config: { enabled: on.checked, text: text.value, hide_game: !!offline?.checked } });
            text.value = saved.text;
            if (announce) flashButtonLabel(btn, saved.enabled && saved.text ? 'Saved' : 'Saved (off)');
        } catch (err) {
            showToast(String(err), 'error');
        }
    };
    on.addEventListener('change', () => save(true));
    offline?.addEventListener('change', () => save(true));
    btn.addEventListener('click', () => save(true));
    text.addEventListener('keydown', (e) => { if (e.key === 'Enter') save(true); });
}

async function initSpotify() {
    document.getElementById('spotify-player-btn')?.addEventListener('click', () =>
        invoke('spotify_open_window')
            .then(() => showToast('The player shows over Rocket League', 'success'))
            .catch(e => showToast(String(e), 'error')));
    const line = document.getElementById('spotify-now-line');
    if (!line) return;
    const pane = document.getElementById('custom-status-pane');
    const tick = async () => {
        // Don't start the media-session helper until the Status tab is visible.
        if (!pane || pane.offsetParent === null) return;
        try {
            const np = await invoke('spotify_now_playing');
            line.textContent = np && np.title
                ? `${np.title} — ${np.artist || 'Unknown artist'}`
                : 'Not playing.';
        } catch (_) {}
    };
    document.querySelector('[data-subtab="custom-status-pane"]')?.addEventListener('click', tick);
    setInterval(tick, 3000);
}

async function startApp() {
    // Explicit, read-only browser preview; never intercept a native Tauri session.
    if (!window.__TAURI__ && new URLSearchParams(location.search).has('preview')) {
        const { startPreview } = await import('./preview.js');
        await startPreview();
        return;
    }
    installUiDiagnostics();
    initRlimCfg().catch(() => {});
    initPresence().catch(() => {});
    initSpotify().catch(() => {});
    setTimeout(() => {
        if (appLoading) {
            console.warn('App loading safety watchdog triggered — releasing overlay');
            releaseAppLoading();
        }
    }, 2000);

    document.getElementById('privacy-link')?.addEventListener('click', (e) => {
        e.preventDefault();
        window.__TAURI__?.core?.invoke('open_external_url', { url: PRIVACY_POLICY_URL });
    });

    document.getElementById('settings-discord-link')?.addEventListener('click', (e) => {
        e.preventDefault();
        window.__TAURI__?.core?.invoke('open_external_url', { url: 'https://discord.gg/2HhBNbrGMj' });
    });

    try {
        await init();
    } catch (err) {
        console.error('Fatal error during init():', err);
        releaseAppLoading();
    }

    initVersionBadge();

    try {
        await initFeatures();
    } catch (err) {
        console.warn('initFeatures non-fatal error:', err);
    }
}

if (document.readyState === 'loading') {
    window.addEventListener('DOMContentLoaded', startApp);
} else {
    startApp();
}

async function initFeatures() {
    try {
        const feat = await invoke('get_features');
        if (!feat) return;

        if (feat.build_outdated) {
            showOutdatedBuildModal(feat);
            return;
        }

        const mainWrap = document.querySelector('.main-wrap');

        // Cleanup any legacy banners erroneously attached directly to body
        document.body.querySelectorAll(':scope > #maintenance-banner, :scope > #announcement-banner').forEach(el => el.remove());

        const existingMBanner = document.getElementById('maintenance-banner');
        if (feat.maintenance?.enabled) {
            let mBanner = existingMBanner;
            if (!mBanner) {
                mBanner = document.createElement('div');
                mBanner.id = 'maintenance-banner';
                mBanner.style.cssText = 'background: rgba(220, 38, 38, 0.95); color: #fff; text-align: center; padding: 10px 16px; font-weight: 600; font-size: 13px; z-index: 9999; display: flex; align-items: center; justify-content: center; gap: 8px; width: 100%; border-bottom: 1px solid rgba(255,255,255,0.15);';
                if (mainWrap) mainWrap.prepend(mBanner);
            }
            mBanner.textContent = feat.maintenance.message || 'VelocityRL servers undergoing routine maintenance.';
        } else if (existingMBanner) {
            existingMBanner.remove();
        }

        const existingABanner = document.getElementById('announcement-banner');
        if (feat.announcement?.active && feat.announcement?.text) {
            let aBanner = existingABanner;
            if (!aBanner) {
                aBanner = document.createElement('div');
                aBanner.id = 'announcement-banner';
                aBanner.style.cssText = 'background: rgba(37, 99, 235, 0.9); color: #fff; text-align: center; padding: 8px 16px; font-weight: 500; font-size: 12px; z-index: 9998; display: flex; align-items: center; justify-content: center; gap: 8px; width: 100%; border-bottom: 1px solid rgba(255,255,255,0.1);';
                if (mainWrap) mainWrap.prepend(aBanner);
            }
            aBanner.textContent = feat.announcement.text;
        } else if (existingABanner) {
            existingABanner.remove();
        }

        if (feat.flags) {
            // Fake Ranks
            const ranksNav = document.querySelector('.nav-item[data-tab="ranks-tab"]');
            if (ranksNav) {
                ranksNav.style.display = feat.flags.fake_ranks === false ? 'none' : '';
            }
            if (feat.flags.fake_ranks === false) {
                const ranksTab = document.getElementById('ranks-tab');
                if (ranksTab && ranksTab.classList.contains('active')) {
                    document.querySelector('.nav-item[data-tab="spawner-tab"]')?.click();
                }
            }

            // Custom Titles
            const titlesNav = document.querySelector('.nav-item[data-tab="titles-tab"]');
            if (titlesNav) {
                titlesNav.style.display = feat.flags.custom_titles === false ? 'none' : '';
            }

            // Camera Spoof
            const cameraNav = document.querySelector('.nav-item[data-tab="camera-tab"]');
            if (cameraNav) {
                cameraNav.style.display = feat.flags.camera_spoof === false ? 'none' : '';
            }

            // Item Spawner
            const spawnerNav = document.querySelector('.nav-item[data-tab="spawner-tab"]');
            if (spawnerNav) {
                spawnerNav.style.display = '';
            }

            // Workshop upload
            if (feat.flags.workshop_upload_enabled === false) {
                const uploadTab = document.getElementById('workshop-upload-tab');
                if (uploadTab) uploadTab.style.display = 'none';
            }
        }
    } catch (e) {
        console.warn('initFeatures non-fatal error:', e);
    }
}

function showOutdatedBuildModal(feat) {
    const modal = document.getElementById('outdated-build-modal');
    if (!modal) return;

    const clientBuildEl = document.getElementById('outdated-client-build');
    const updateBtn = document.getElementById('outdated-update-btn');
    const websiteBtn = document.getElementById('outdated-website-btn');
    const exitBtn = document.getElementById('outdated-exit-btn');
    const updateStatus = document.getElementById('outdated-update-status');

    if (clientBuildEl) clientBuildEl.textContent = String(feat.client_build_num || 'Unknown');

    modal.classList.add('active');

    const sidebar = document.querySelector('.sidebar');
    const mainEl = document.querySelector('main');
    if (sidebar) sidebar.setAttribute('inert', '');
    if (mainEl) mainEl.setAttribute('inert', '');

    if (updateBtn) {
        updateBtn.onclick = async () => {
            updateBtn.disabled = true;
            updateBtn.textContent = 'Checking for updates...';
            if (updateStatus) updateStatus.textContent = 'Contacting update server...';
            try {
                const version = await invoke('check_for_updates');
                if (version) {
                    if (updateStatus) updateStatus.textContent = `Update available: v${version}. Downloading & installing...`;
                    await invoke('install_update');
                    if (updateStatus) updateStatus.textContent = `Update v${version} installed! Restart VelocityRL to apply.`;
                    updateBtn.textContent = 'Restart Now';
                    updateBtn.disabled = false;
                    updateBtn.onclick = () => window.__TAURI__?.core?.invoke('plugin:process|restart');
                } else {
                    if (updateStatus) updateStatus.textContent = 'No automatic update package found. Please download from the website.';
                    updateBtn.disabled = false;
                    updateBtn.textContent = 'Check Again';
                }
            } catch (err) {
                if (updateStatus) updateStatus.textContent = 'Update error: ' + err;
                updateBtn.disabled = false;
                updateBtn.textContent = 'Retry Update';
            }
        };
    }

    if (websiteBtn) {
        websiteBtn.onclick = () => {
            invoke('open_external_url', { url: 'https://velocityrl.tech' }).catch(() => {});
        };
    }

    if (exitBtn) {
        exitBtn.onclick = () => {
            invoke('force_exit').catch(() => {});
        };
    }
}

// ---------------------------------------------------------------------------
// Network & UDP Packet Inspector
// ---------------------------------------------------------------------------
let netEvents = [];
let netCurrentFilter = 'all';
let netSelectedEventId = null;
let netPollInterval = null;
let netInspectorInitialized = false;
let netPollBusy = false;
let netLastSnapshot = null;

function initNetworkTab() {
    if (!netInspectorInitialized) {
        netInspectorInitialized = true;
        setupNetworkInspectorListeners();
    }
    refreshNetworkStatus();
    pollNetworkEvents();
    if (netPollInterval) clearInterval(netPollInterval);
    netPollInterval = setInterval(pollNetworkEvents, 1200);
}

function setupNetworkInspectorListeners() {
    const clearBtn = document.getElementById('net-clear-btn');
    if (clearBtn) {
        clearBtn.onclick = async () => {
            try {
                await invoke('clear_network_events');
            } catch (e) {
                try {
                    await fetch('http://127.0.0.1:15759/network/clear', { method: 'POST' });
                } catch (_) {}
            }
            netEvents = [];
            netSelectedEventId = null;
            renderNetworkEventsTable();
            resetNetworkDetailPane();
        };
    }

    const bunchesBtn = document.getElementById('net-bunches-btn');
    if (bunchesBtn) {
        bunchesBtn.onclick = async () => {
            bunchesBtn.disabled = true;
            bunchesBtn.textContent = 'Capturing';
            try {
                const result = await invoke('capture_bunches');
                showToast(result, 'success');
            } catch (e) {
                showToast(`Bunch capture failed: ${e}`, 'error');
            } finally {
                bunchesBtn.disabled = false;
                bunchesBtn.textContent = 'Capture Bunches';
            }
        };
    }

    const dumpBtn = document.getElementById('net-dump-btn');
    if (dumpBtn) {
        dumpBtn.onclick = async () => {
            const original = dumpBtn.textContent;
            dumpBtn.disabled = true;
            dumpBtn.textContent = 'Dumping';
            try {
                const path = await invoke('dump_network_capture');
                showToast(`Network dump saved to ${path}`, 'success');
            } catch (e) {
                showToast(`Network dump failed: ${e}`, 'error');
            } finally {
                dumpBtn.disabled = false;
                dumpBtn.textContent = original;
            }
        };
    }

    const searchInput = document.getElementById('net-search-input');
    if (searchInput) {
        searchInput.oninput = () => renderNetworkEventsTable();
    }

    document.querySelectorAll('.net-filter-btn').forEach(btn => {
        btn.onclick = () => {
            document.querySelectorAll('.net-filter-btn').forEach(b => b.classList.remove('active'));
            btn.classList.add('active');
            netCurrentFilter = btn.dataset.filter || 'all';
            renderNetworkEventsTable();
        };
    });
}

async function refreshNetworkStatus() {
    try {
        let status = null;
        try {
            status = await invoke('get_network_status');
        } catch (e) {
            const resp = await fetch('http://127.0.0.1:15759/network/status');
            status = await resp.json();
        }
        if (status) {
            const brokerEl = document.getElementById('net-stat-broker');
            const udpEl = document.getElementById('net-stat-udp');
            const pillEl = document.getElementById('net-status-text');

            if (brokerEl) {
                brokerEl.textContent = status.broker_port ? `127.0.0.1:${status.broker_port}` : '127.0.0.1:443';
            }
            if (udpEl) {
                udpEl.textContent = status.udp_match_proxy_port ? `Port ${status.udp_match_proxy_port}` : 'Auto';
            }
            if (pillEl) {
                pillEl.textContent = status.proxy_running ? 'Proxy Running' : 'Proxy Ready';
            }
        }

        // Query game patch status
        await updateGamePatchStatusUI();
    } catch (_) {}
}

async function updateGamePatchStatusUI() {
    try {
        const patchStatus = await invoke("get_game_patch_status");
        const patchEl = document.getElementById("net-stat-patch");
        const tagameEl = document.getElementById("net-stat-tagame");
        const btnText = document.getElementById("settings-patch-btn-text");

        if (patchEl && patchStatus) {
            patchEl.onclick = null;
            if (patchStatus.version_mismatch) {
                patchEl.className = "net-summary-value net-warning";
                patchEl.textContent = "Mismatch";
                patchEl.title = patchStatus.mismatch_warning || "Rocket League version mismatch";
            } else if (patchStatus.projectx_patched) {
                patchEl.className = "net-summary-value net-ok";
                patchEl.textContent = "Pre-patched";
            } else if (patchStatus.projectx_exists) {
                patchEl.className = "net-summary-value net-error";
                patchEl.textContent = "Not Patched";
                patchEl.onclick = async () => {
                    patchEl.textContent = "Updating..";
                    await invoke("ensure_game_patches");
                    await updateGamePatchStatusUI();
                };
            } else {
                patchEl.className = "net-summary-value net-muted";
                patchEl.textContent = "Not Found";
            }
        }

        if (tagameEl && patchStatus) {
            tagameEl.onclick = null;
            if (patchStatus.version_mismatch) {
                tagameEl.className = "net-summary-value net-warning";
                tagameEl.textContent = "Mismatch";
                tagameEl.title = patchStatus.mismatch_warning || "Rocket League version mismatch";
            } else if (patchStatus.tagame_crash_fixed) {
                tagameEl.className = "net-summary-value net-ok";
                tagameEl.textContent = "Pre-patched";
            } else if (patchStatus.tagame_valid) {
                tagameEl.className = "net-summary-value net-error";
                tagameEl.textContent = "Not Patched";
                tagameEl.onclick = async () => {
                    tagameEl.textContent = "Updating..";
                    await invoke("ensure_game_patches");
                    await updateGamePatchStatusUI();
                };
            } else if (patchStatus.tagame_exists) {
                const mb = (patchStatus.tagame_size / (1024 * 1024)).toFixed(1);
                tagameEl.className = "net-summary-value net-muted";
                tagameEl.textContent = `${mb} MB`;
            } else {
                tagameEl.className = "net-summary-value net-muted";
                tagameEl.textContent = "Not Found";
            }
        }

        if (btnText && patchStatus) {
            btnText.textContent = patchStatus.version_mismatch
                ? "Version Mismatched (Paused)"
                : (patchStatus.projectx_patched ? "Pre-patched: Active" : "Install API Files");
        }
    } catch (_) {}
}

async function pollNetworkEvents() {
    const tab = document.getElementById('network-tab');
    if (netPollBusy || document.hidden || !tab?.classList.contains('active')) return;
    netPollBusy = true;
    try {
        const events = await invoke('get_network_events');
        if (!Array.isArray(events)) return;
        const last = events.at(-1);
        const snapshot = `${events.length}:${last?.id}:${last?.timestamp}`;
        if (snapshot === netLastSnapshot) return;
        netLastSnapshot = snapshot;
        netEvents = events;
        const countEl = document.getElementById('net-stat-count');
        if (countEl) countEl.textContent = events.length;
        renderNetworkEventsTable();
    } catch (error) {
        console.warn('Network monitor refresh failed:', error);
    } finally {
        netPollBusy = false;
    }
}

function renderNetworkEventsTable() {
    const tbody = document.getElementById('net-events-tbody');
    if (!tbody) return;

    const search = (document.getElementById('net-search-input')?.value || '').toLowerCase().trim();

    const filtered = netEvents.filter(ev => {
        if (netCurrentFilter === 'intercepted' && !ev.intercepted) return false;
        if (netCurrentFilter === 'HTTP' && ev.protocol !== 'HTTP') return false;
        if (netCurrentFilter === 'WS' && !ev.protocol.startsWith('WS')) return false;
        if (netCurrentFilter === 'UDP' && ev.protocol !== 'UDP') return false;

        if (search) {
            const text = (ev.protocol + ' ' + ev.service_or_url + ' ' + ev.summary + ' ' + ev.payload_snippet).toLowerCase();
            if (!text.includes(search)) return false;
        }
        return true;
    });

    if (filtered.length === 0) {
        tbody.innerHTML = '<tr><td colspan="5" class="net-empty">No matching entries.</td></tr>';
        return;
    }

    tbody.innerHTML = filtered.slice().reverse().map(ev => {
        const isSel = ev.id === netSelectedEventId;
        const timeStr = ev.timestamp ? (ev.timestamp.includes('T') ? ev.timestamp.split('T')[1].split('.')[0] : ev.timestamp) : '';
        const protoLabel = ev.protocol === 'UDP' ? 'UDP'
            : ev.protocol === 'HTTP' ? 'HTTP'
            : ev.protocol.includes('C2S') ? 'WS Out'
            : ev.protocol.includes('S2C') ? 'WS In'
            : ev.protocol;

        const statusClass = ev.status_or_type.startsWith('4') || ev.status_or_type.startsWith('5') ? 'net-error' : 'net-muted';

        return `
            <tr class="${isSel ? 'selected' : ''}" onclick="selectNetworkEvent(${ev.id})">
                <td style="white-space:nowrap;"><span class="net-tag">${escapeHtmlStr(protoLabel)}</span>${ev.intercepted ? '<span class="net-tag mod">Modified</span>' : ''}</td>
                <td class="net-muted net-mono" style="white-space:nowrap;">${escapeHtmlStr(timeStr)}</td>
                <td style="font-weight:600; max-width:200px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;" title="${escapeHtmlStr(ev.service_or_url)}">${escapeHtmlStr(ev.service_or_url)}</td>
                <td class="net-muted" style="max-width:180px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;" title="${escapeHtmlStr(ev.summary)}">${escapeHtmlStr(ev.summary)}</td>
                <td class="${statusClass}" style="white-space:nowrap;">${escapeHtmlStr(ev.status_or_type)}</td>
            </tr>
        `;
    }).join('');
}

window.selectNetworkEvent = async function(id) {
    netSelectedEventId = id;
    renderNetworkEventsTable();
    let ev;
    try { ev = await invoke('get_network_event', { id }); } catch (_) {}
    if (netSelectedEventId !== id) return;
    ev ||= netEvents.find(e => e.id === id);
    if (!ev) return;

    const titleEl = document.getElementById('net-detail-title');
    const protoEl = document.getElementById('net-detail-proto');
    const bodyEl = document.getElementById('net-detail-body');

    if (titleEl) titleEl.textContent = ev.service_or_url || `Entry ${ev.id}`;
    if (protoEl) protoEl.textContent = `${ev.protocol}  |  ${ev.direction}  |  ${ev.status_or_type}`;

    const fullPayload = ev.payload_snippet || '';
    // Very large captures stay on disk; rendering megabytes in a <pre> blocks WebView input.
    let formatted = fullPayload.slice(0, 128 * 1024);
    const payloadTruncated = formatted.length < fullPayload.length;
    if (!payloadTruncated && (formatted.trim().startsWith('{') || formatted.trim().startsWith('['))) {
        try {
            const parsed = JSON.parse(formatted);
            formatted = JSON.stringify(parsed, null, 2);
        } catch (_) {}
    }

    if (payloadTruncated) formatted += '\n\n[Display limited to 128 KiB. Export the capture for the complete payload.]';
    if (bodyEl) {
        bodyEl.innerHTML = `
            <div class="net-field-grid">
                <div class="net-field-row"><span class="net-field-label">Time</span><span class="net-field-value net-mono">${escapeHtmlStr(ev.timestamp)}</span></div>
                <div class="net-field-row"><span class="net-field-label">Direction</span><span class="net-field-value">${escapeHtmlStr(ev.direction)}</span></div>
                <div class="net-field-row"><span class="net-field-label">Endpoint</span><span class="net-field-value net-mono">${escapeHtmlStr(ev.service_or_url)}</span></div>
                <div class="net-field-row"><span class="net-field-label">Size</span><span class="net-field-value">${ev.payload_len} bytes</span></div>
                ${ev.protocol === 'UDP' ? `<div class="net-field-row"><span class="net-field-label">Payload</span><span class="net-field-value">${ev.status_or_type.includes('DECRYPTED') || ev.status_or_type.includes('PATCHED') ? 'Decrypted' : ev.status_or_type.includes('ENCRYPTED') ? 'Encrypted' : 'Plaintext'}</span></div>` : ''}
                <div class="net-field-row"><span class="net-field-label">Status</span><span class="net-field-value">${ev.intercepted ? 'Modified' : 'Passed through'}</span></div>
            </div>
            <div class="net-section-label">Payload</div>
            <pre class="net-payload">${escapeHtmlStr(formatted)}</pre>
        `;
    }
};

function resetNetworkDetailPane() {
    const titleEl = document.getElementById('net-detail-title');
    const protoEl = document.getElementById('net-detail-proto');
    const bodyEl = document.getElementById('net-detail-body');
    if (titleEl) titleEl.textContent = 'Select an entry';
    if (protoEl) protoEl.textContent = 'No selection';
    if (bodyEl) bodyEl.innerHTML = '<p class="net-muted" style="font-size:12px;">Select an entry to view its metadata and payload.</p>';
}

function escapeHtmlStr(str) {
    if (!str) return '';
    return String(str)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#039;');
}

// Dedicated capture handlers for version-btn so click and shift-click always work
document.addEventListener('click', (e) => {
    const btn = e.target?.closest?.('#version-btn');
    if (!btn) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.shiftKey) {
        document.getElementById('dev-modal')?.classList.add('active');
        refreshDevPanel().catch(() => {});
        return;
    }
    openChangelog().catch(() => {});
}, true);

document.addEventListener('keydown', (e) => {
    if (e.target?.id === 'version-btn' && (e.key === 'Enter' || e.key === ' ')) {
        e.preventDefault();
        e.stopPropagation();
        if (e.shiftKey) {
            document.getElementById('dev-modal')?.classList.add('active');
            refreshDevPanel().catch(() => {});
            return;
        }
        openChangelog().catch(() => {});
    }
}, true);



// ---------------------------------------------------------------------------
// MMR and Anonymize subtabs: settings the TAGame hooks read through /rlim/cfg.
// ---------------------------------------------------------------------------
const RLIM_LOOK_SLOTS = [
    { index: 0, slot: 'Body', label: 'Car', noun: 'car' },
    { index: 1, slot: 'Decal', label: 'Decal', noun: 'decal' },
    { index: 2, slot: 'Wheels', label: 'Wheels', noun: 'wheels' },
    { index: 3, slot: 'Rocket Boost', label: 'Boost', noun: 'boost' },
    { index: 4, slot: 'Antenna', label: 'Antenna', noun: 'antenna' },
    { index: 5, slot: 'Topper', label: 'Topper', noun: 'topper' },
    { index: 7, slot: 'Paint Finish', label: 'Paint finish', noun: 'paint finish' },
    { index: 13, slot: 'Engine Audio', label: 'Engine sound', noun: 'engine sound' },
    { index: 14, slot: 'Trail', label: 'Trail', noun: 'trail' },
    { index: 15, slot: 'Goal Explosion', label: 'Goal explosion', noun: 'goal explosion' },
];
// The game's own default loadout (GameData_TA.DefaultLoadouts), by product-slot
// index; anonymized cars use these where no item is picked.
const RLIM_LOOK_DEFAULTS = { 0: 23, 2: 376, 3: 63, 7: 270, 14: 1948, 15: 1903 };
const RLIM_LOOK_DEFAULT_LABELS = { 1: 'No decal', 4: 'No antenna', 5: 'No topper', 13: "Car's default sound" };
const RLIM_DEFAULT_BODY = 23; // Octane, the game's default car
const RLIM_TEAM = '#3ccf6e', RLIM_OPPONENT = '#ff4d4d', RLIM_PLAIN = '#6f747d';
const RLIM_CAR_SVG = color => `<svg width="38" height="22" viewBox="0 0 34 20" aria-hidden="true"><path d="M3 14 L6 8 Q8 5 12 5 L21 5 Q25 5 28 9 L31 12 Q32 14 30 15 L4 15 Q2 15 3 14 Z" fill="${color}"/><circle cx="9" cy="15.5" r="3" fill="#1c1c1f" stroke="${color}" stroke-width="1.5"/><circle cx="25" cy="15.5" r="3" fill="#1c1c1f" stroke="${color}" stroke-width="1.5"/></svg>`;
const RLIM_CARS = (team, opp) => {
    const car = (color, who) => `<div class="rlim-car">${RLIM_CAR_SVG(color)}<span>${color === RLIM_PLAIN ? 'Anonymized' : who}</span></div>`;
    return `<div class="rlim-preview rlim-preview-cars">${car(team, 'Team')}${car(opp, 'Opponent')}</div>`;
};
const RLIM_CHOICES = {
    'rlim-post-leave-grid': {
        key: 'RLIM.PostLeave.v1', fallback: '0',
        options: [
            { value: '0', name: 'Stay', meta: 'Stay on the end screen', thumb: `<div class="rlim-preview"><div class="rlim-preview-row"><b>Stay</b></div></div>` },
            { value: '1', name: 'Main menu', meta: 'Leave to the main menu', thumb: `<div class="rlim-preview"><div class="rlim-preview-row"><b>Main menu</b></div></div>` },
            { value: '2', name: 'Free play', meta: 'Leave to free play', thumb: `<div class="rlim-preview"><div class="rlim-preview-row"><b>Free play</b></div></div>` },
        ],
    },
    'rlim-clock-format-grid': {
        key: 'RLIM.ClockFormat.v1', fallback: '12',
        options: [
            { value: '12', name: '12 hour', meta: 'e.g. 11:37 PM', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>11:37 PM</b></div></div>` },
            { value: '24', name: '24 hour', meta: 'e.g. 23:37', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>23:37</b></div></div>` },
        ],
    },
    'rlim-hud-unit-grid': {
        key: 'RLIM.HudBallUnit.v1', fallback: '0',
        options: [
            { value: '0', name: 'km/h', meta: 'Kilometres per hour', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>87.35 km/h</b></div></div>` },
            { value: '1', name: 'mph', meta: 'Miles per hour', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>54.27 mph</b></div></div>` },
        ],
    },
    'rlim-mmr-who-grid': {
        key: 'RLIM.MMRWho.v1', fallback: '3',
        options: [
            { value: '3', name: 'Everyone', meta: 'You and all players', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>[1254]</b> You</div><div class="rlim-preview-row"><b>[1130]</b> Player 2</div></div>` },
            { value: '1', name: 'Only me', meta: 'Your own row', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>[1254]</b> You</div><div class="rlim-preview-row">Player 2</div></div>` },
            { value: '2', name: 'Only others', meta: 'Everyone but you', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row">You</div><div class="rlim-preview-row"><b>[1130]</b> Player 2</div></div>` },
        ],
    },
    'rlim-mmr-source-grid': {
        key: 'RLIM.MMRSource.v1', fallback: '1',
        options: [
            { value: '0', name: 'Real MMR', meta: 'From Psyonix', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b>[999]</b> You</div><span class="rlim-preview-cap">Your actual rating</span></div>` },
            { value: '1', name: 'Fake Ranks MMR', meta: 'From Fake Ranks', thumb:
                `<div class="rlim-preview"><div class="rlim-preview-row"><b class="rlim-gold">[1898]</b> You</div><span class="rlim-preview-cap">What you set in Fake Ranks</span></div>` },
        ],
    },
    'rlim-anon-target-grid': {
        key: 'RLIM.AnonCars.v1', fallback: '3',
        options: [
            { value: '3', name: 'Everyone', meta: 'Teammates and opponents', thumb: RLIM_CARS(RLIM_PLAIN, RLIM_PLAIN) },
            { value: '1', name: 'Teammates', meta: 'Only your team', thumb: RLIM_CARS(RLIM_PLAIN, RLIM_OPPONENT) },
            { value: '2', name: 'Opponents', meta: 'Only the other team', thumb: RLIM_CARS(RLIM_TEAM, RLIM_PLAIN) },
        ],
    },
};
let rlimCfg = {};
let rlimAnonTarget = '3';
let rlimFallbackItems = null;
let rlimLookSlot = 0;
let rlimLookPage = 1;
let rlimLookQuery = '';
let rlimLookRarity = 'All';

async function rlimSave(changes) {
    try {
        rlimCfg = await invoke('set_rlim_cfg', { changes });
    } catch (e) {
        showToast(`Could not save: ${e}`, 'error');
    }
}

// The spawner's item list already has working thumbnail URLs; use it. Before it
// has loaded, fall back to the bundled list and build the thumbnail URLs here.
async function rlimItems() {
    if (Array.isArray(items) && items.length) return items;
    if (!rlimFallbackItems) {
        const raw = await invoke('get_items').catch(() => []);
        rlimFallbackItems = (raw || []).map(it => {
            const src = it.image_url || '';
            const url = !src || /^https?:/.test(src) ? src : `${API_BASE}/thumbnails/${src.split('/').pop()}`;
            return { ...it, image_url: url };
        });
    }
    return rlimFallbackItems;
}

const rlimLookKey = index => `RLIM.AnonLook.v1.${index}`;
const rlimLookValue = index => rlimCfg[rlimLookKey(index)] || '';
const rlimSlotDef = () => RLIM_LOOK_SLOTS.find(d => d.index === rlimLookSlot) || RLIM_LOOK_SLOTS[0];

function rlimDefaultItem(index, byId) {
    const id = RLIM_LOOK_DEFAULTS[index];
    return id ? byId.get(String(id)) || null : null;
}

function rlimDefaultName(index, byId) {
    return rlimDefaultItem(index, byId)?.product || RLIM_LOOK_DEFAULT_LABELS[index] || 'Game default';
}

function rlimItemThumb(item) {
    const img = item?.image_url || item?.src || '';
    if (!img) {
        return '<div class="rlim-thumb-empty"><svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#555" stroke-width="1.5"><rect x="3" y="3" width="18" height="18" rx="2"></rect><circle cx="8.5" cy="8.5" r="1.5"></circle><polyline points="21 15 16 10 5 21"></polyline></svg></div>';
    }
    const fb = 'https://raw.githubusercontent.com/itemchanger/assets/main/assets/' + img.split('/').pop().replace('_t.png', '.png');
    return `<img src="${escHtml(getCachedImageSrc(img))}" class="catalog-card-thumb" alt="" loading="lazy" onerror="if(this.dataset.fallback){this.style.opacity='0';}else{this.dataset.fallback='1';this.src='${escHtml(fb)}';}">`;
}

function rlimMakeCard({ id, name, meta, color, thumbHtml, selected, onPick, role = 'button' }) {
    const card = document.createElement('div');
    card.className = `catalog-card${selected ? ' is-selected' : ''}`;
    card.dataset.id = id;
    card.tabIndex = 0;
    card.setAttribute('role', role);
    card.setAttribute(role === 'radio' ? 'aria-checked' : 'aria-pressed', String(selected));
    card.setAttribute('aria-label', name);
    card.innerHTML = `
        <div class="catalog-card-check"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"></polyline></svg></div>
        <div class="catalog-card-thumb-wrap">${thumbHtml}</div>
        <div class="catalog-card-info">
            <div class="catalog-card-name" title="${escHtml(name)}">${escHtml(name)}</div>
            <div class="catalog-card-meta">
                <span class="catalog-rarity-dot" style="background:${color};"></span>
                <span class="catalog-rarity-label">${escHtml(meta)}</span>
            </div>
        </div>`;
    card.addEventListener('click', onPick);
    card.addEventListener('keydown', e => {
        if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onPick(); }
    });
    return card;
}

// --- Choice cards (MMR style, which cars) ---------------------------------
function rlimChoiceValue(gridId) {
    if (gridId === 'rlim-anon-target-grid') return rlimAnonTarget;
    const def = RLIM_CHOICES[gridId];
    return rlimCfg[def.key] || def.fallback;
}

function rlimRenderChoices(gridId) {
    const grid = document.getElementById(gridId);
    const def = RLIM_CHOICES[gridId];
    if (!grid || !def) return;
    const current = rlimChoiceValue(gridId);
    grid.innerHTML = '';
    for (const opt of def.options) {
        grid.append(rlimMakeCard({
            id: opt.value, name: opt.name, meta: opt.meta, color: 'var(--muted)', role: 'radio',
            thumbHtml: opt.thumb, selected: opt.value === current,
            onPick: async () => {
                if (gridId === 'rlim-anon-target-grid') {
                    rlimAnonTarget = opt.value;
                    if ((rlimCfg[def.key] || '0') !== '0') await rlimSave({ [def.key]: opt.value });
                } else {
                    await rlimSave({ [def.key]: opt.value });
                }
                rlimSyncControls();
            },
        }));
    }
}

// --- Anonymized look: slot tiles and the per-slot item page ----------------
async function rlimRenderSlots() {
    const host = document.getElementById('rlim-look-slots');
    if (!host) return;
    const list = await rlimItems();
    const byId = new Map(list.map(it => [String(it.id), it]));
    host.innerHTML = '';
    for (const def of RLIM_LOOK_SLOTS) {
        const picked = byId.get(rlimLookValue(def.index));
        const fallback = rlimDefaultItem(def.index, byId);
        host.append(rlimMakeCard({
            id: `slot-${def.index}`, name: def.label,
            meta: picked ? picked.product : `Default · ${rlimDefaultName(def.index, byId)}`,
            color: picked ? getRarityColor(picked.quality || 'Common') : 'var(--muted)',
            thumbHtml: picked ? rlimItemThumb(picked)
                : fallback ? rlimItemThumb(fallback)
                : `<div class="rlim-thumb-default">${escHtml(rlimDefaultName(def.index, byId).toUpperCase())}</div>`,
            selected: !!picked,
            onPick: () => rlimOpenLookPage(def.index),
        }));
    }
}

function rlimShowLookPage(show) {
    const main = document.getElementById('rlim-anon-main');
    const page = document.getElementById('rlim-look-page');
    if (main) main.hidden = show;
    if (page) page.hidden = !show;
    document.querySelector('main')?.scrollTo?.({ top: 0 });
}

function rlimOpenLookPage(index) {
    rlimLookSlot = index;
    rlimLookPage = 1;
    rlimLookQuery = '';
    rlimLookRarity = 'All';
    const def = rlimSlotDef();
    const search = document.getElementById('rlim-look-search');
    const rarity = document.getElementById('rlim-look-rarity');
    if (search) search.value = '';
    if (rarity) rarity.value = 'All';
    const title = document.getElementById('rlim-look-page-title');
    const desc = document.getElementById('rlim-look-page-desc');
    if (title) title.textContent = `Choose a ${def.noun}`;
    if (desc) desc.textContent = `Anonymized cars use this ${def.noun}. "Default" keeps the game's default.`;
    rlimShowLookPage(true);
    rlimRenderLookGrid();
}

async function rlimLookOptions(def) {
    let options = (await rlimItems()).filter(it => (it.slot || it.Slot) === def.slot);
    if (def.slot === 'Decal') {
        // Decals only fit one car: show the chosen car's decals plus universal ones.
        const bodyId = Number(rlimLookValue(0)) || RLIM_DEFAULT_BODY;
        options = options.filter(it => !it.compatible_body_id || Number(it.compatible_body_id) === bodyId);
    }
    if (rlimLookRarity !== 'All') options = options.filter(it => (it.quality || 'Common') === rlimLookRarity);
    const q = rlimLookQuery.trim().toLowerCase();
    if (q) options = options.filter(it => String(it.product).toLowerCase().includes(q));
    return options.sort((a, b) => String(a.product).localeCompare(String(b.product)));
}

function rlimRenderPagination(totalPages) {
    const host = document.getElementById('rlim-look-pagination');
    if (!host) return;
    if (totalPages <= 1) { host.innerHTML = ''; return; }
    const cur = rlimLookPage;
    const btn = (page, label, extra = '') =>
        `<button type="button" class="catalog-page-btn${extra}" data-page="${page}" ${page < 1 || page > totalPages ? 'disabled' : ''}>${label}</button>`;
    let html = btn(cur - 1, '‹');
    let prev = 0;
    for (const p of [...new Set([1, totalPages, cur - 1, cur, cur + 1])].filter(p => p >= 1 && p <= totalPages).sort((a, b) => a - b)) {
        if (p - prev > 1) html += '<span class="catalog-page-ellipsis">…</span>';
        html += btn(p, String(p), p === cur ? ' is-active' : '');
        prev = p;
    }
    host.innerHTML = html + btn(cur + 1, '›');
    host.querySelectorAll('.catalog-page-btn[data-page]').forEach(b => b.addEventListener('click', () => {
        rlimLookPage = Number(b.dataset.page);
        rlimRenderLookGrid();
        document.getElementById('rlim-look-page')?.scrollIntoView({ block: 'start' });
    }));
}

async function rlimRenderLookGrid() {
    const grid = document.getElementById('rlim-look-grid');
    const count = document.getElementById('rlim-look-count');
    if (!grid) return;
    const def = rlimSlotDef();
    const options = await rlimLookOptions(def);
    const totalPages = Math.max(1, Math.ceil(options.length / CATALOG_PAGE_SIZE));
    rlimLookPage = Math.min(Math.max(1, rlimLookPage), totalPages);
    const start = (rlimLookPage - 1) * CATALOG_PAGE_SIZE;
    const page = options.slice(start, start + CATALOG_PAGE_SIZE);
    const current = rlimLookValue(def.index);
    if (count) {
        count.textContent = options.length
            ? `${(start + 1).toLocaleString()}–${(start + page.length).toLocaleString()} of ${options.length.toLocaleString()} items`
            : '0 items found';
    }
    const pick = async value => {
        const changes = { [rlimLookKey(def.index)]: value };
        // A decal from the previous car would not fit the new one.
        if (def.index === 0 && value !== current) changes[rlimLookKey(1)] = '';
        await rlimSave(changes);
        rlimRenderLookGrid();
    };
    grid.innerHTML = '';
    const filtered = rlimLookQuery.trim() || rlimLookRarity !== 'All';
    if (rlimLookPage === 1 && !filtered) {
        const byId = new Map((await rlimItems()).map(it => [String(it.id), it]));
        const fallback = rlimDefaultItem(def.index, byId);
        grid.append(rlimMakeCard({
            id: 'default', name: `Default · ${rlimDefaultName(def.index, byId)}`, meta: 'Game default',
            color: 'var(--muted)', selected: !current,
            thumbHtml: fallback ? rlimItemThumb(fallback) : `<div class="rlim-thumb-default">${escHtml(rlimDefaultName(def.index, byId).toUpperCase())}</div>`,
            onPick: () => pick(''),
        }));
    }
    for (const it of page) {
        const quality = it.quality || 'Common';
        grid.append(rlimMakeCard({
            id: String(it.id), name: it.product, meta: quality,
            color: getRarityColor(quality), thumbHtml: rlimItemThumb(it),
            selected: String(it.id) === current,
            onPick: () => pick(String(it.id)),
        }));
    }
    if (!page.length) grid.insertAdjacentHTML('beforeend', '<div class="catalog-empty"><p>No items found matching your filters.</p></div>');
    rlimRenderPagination(totalPages);
}

// Position across, position down, size.
const HUD_MOVED = { clock: ['RLIM.ClockX.v1', 'RLIM.ClockY.v1', 'RLIM.ClockS.v1'], speed: ['RLIM.SpeedX.v1', 'RLIM.SpeedY.v1', 'RLIM.SpeedS.v1'] };
// The boxes plugins add: every `position` setting of a switched-on plugin, and of `also`.
function pluginSpots(also) {
    const on = PluginHost.enabled();
    return installedPlugins.filter(p => on.has(p.id) || p.id === also).flatMap(p => (p.options || []).filter(o => o.type === 'position').map(o => {
        const at = PluginHost.values(p)[o.id] || {};
        const size = (v, fallback) => Math.min(1920, Math.max(20, Number(v) || fallback));
        const share = v => Math.min(1, Math.max(0, Number.isFinite(v) ? v : 0.4));
        return { id: `${p.id}/${o.id}`, label: `${p.name}: ${o.label || o.id}`, w: size(o.w, 200), h: size(o.h, 100), x: share(at.x), y: share(at.y), s: Number(at.s) || 1 };
    }));
}

async function openMoveHud(also) {
    try {
        const cfg = await invoke('get_rlim_cfg');
        const places = Object.fromEntries(Object.entries(HUD_MOVED).map(([id, [x, y, size]]) => [id, { x: cfg[x] || '', y: cfg[y] || '', s: cfg[size] || '' }]));
        await invoke('hud_move', { places: { ...places, plugins: pluginSpots(also) } });
    } catch (e) {
        showToast(escHtml(String(e)), 'error');
    }
}
document.getElementById('rlim-hud-move')?.addEventListener('click', () => openMoveHud());
document.getElementById('rlim-hud-move-reset')?.addEventListener('click', async () => {
    await rlimSave(Object.fromEntries(Object.values(HUD_MOVED).flat().map(key => [key, ''])));
    showToast('Clock and ball speed are back to normal', 'success');
});
window.__TAURI__?.event?.listen('hud-placed', async e => {
    const changes = {};
    for (const [id, [x, y, size]] of Object.entries(HUD_MOVED)) if (e.payload[id]) Object.assign(changes, { [x]: e.payload[id].x, [y]: e.payload[id].y, [size]: e.payload[id].s });
    const moved = new Map();
    for (const [key, at] of Object.entries(e.payload)) {
        const [id, option] = key.split('/');
        if (option && at) moved.set(id, { ...moved.get(id), [option]: at });
    }
    for (const [id, next] of moved) {
        const plugin = installedPlugins.find(p => p.id === id);
        if (plugin) savePluginValues(plugin, { ...PluginHost.values(plugin), ...next });
    }
    if (moved.size) renderPluginPage(true);
    if (Object.keys(changes).length) await rlimSave(changes);
    else if (!moved.size) return;
    showToast('Saved. The game updates within a few seconds', 'success');
});

const RLIM_SWITCHES = [
    ['rlim-hud-fps', 'RLIM.HudFps.v1'], ['rlim-hud-ball', 'RLIM.HudBall.v1'], ['rlim-hud-clock', 'RLIM.Clock.v1'],
    ['rlim-autogg', 'RLIM.AutoGG.v1'], ['rlim-post-queue', 'RLIM.PostQueue.v1'], ['rlim-goal-speed', 'RLIM.GoalSpeed.v1'],
];

async function rlimRenderSfx() {
    const chosen = (await invoke('get_sfx_status')) || {};
    for (const row of document.querySelectorAll('.rlim-sfx-row')) {
        const name = chosen[row.dataset.sfx];
        row.querySelector('.rlim-sfx-file').textContent = name || 'No sound';
        for (const act of ['test', 'clear']) row.querySelector(`[data-sfx-act="${act}"]`).disabled = !name;
    }
}

async function rlimSfxAction(event, act) {
    try {
        if (act === 'test') return await invoke('test_sfx', { event });
        if (act === 'clear') {
            await invoke('clear_sfx', { event });
        } else {
            const path = await openDialog({ multiple: false, filters: [{ name: 'Audio', extensions: ['wav', 'mp3', 'ogg', 'flac'] }] });
            if (!path) return;
            await invoke('set_sfx', { event, path });
        }
        // The command changed a setting; reload so the next save keeps it.
        rlimCfg = await invoke('get_rlim_cfg');
        await rlimRenderSfx();
    } catch (e) {
        showToast(`Could not set the sound: ${e}`, 'error');
    }
}

// Custom colours (and paints on items the game can't paint) for body, wheels and
// boost, applied by the game to the spawned item only. RLIM.ForcePaint.v1 is
// three "PPRRRGGGBBBIIIII" groups: PP 00 = off, 01-29 = a game paint, 99 =
// custom colour; IIIII = the item's ID. Everything else uses the game's paints.
const RLIM_FORCE_SLOTS = { 'body': 0, 'wheels': 1, 'rocket boost': 2 };

function rlimForceSlot(entry) {
    return RLIM_FORCE_SLOTS[String(entry?.item?.slot || entry?.item?.Slot || entry?.slot || '').toLowerCase()];
}

// The game's paint colours are linear, so the picked colour is converted.
function rlimPaintLinear(hex) {
    return [1, 3, 5].map((i) => {
        const v = parseInt(hex.slice(i, i + 2), 16) / 255;
        return String(Math.round(Math.pow(v, 2.2) * 255)).padStart(3, '0');
    }).join('');
}

// The new setting after spawning these entries.
function rlimForcedValue(current, entries, paintId, customHex) {
    const off = '0'.repeat(16);
    const groups = [0, 1, 2].map((i) => (current.length === 48 ? current.slice(i * 16, i * 16 + 16) : off));
    for (const entry of entries) {
        const slot = rlimForceSlot(entry);
        const id = Number(entry.numericId ?? entry.id ?? entry.item?.ID);
        if (slot === undefined || !(id > 0 && id < 100000)) continue;
        const paint = Number(paintId);
        let head = null;
        if (customHex) head = '99' + rlimPaintLinear(customHex);
        else if (paint >= 1 && paint <= 29 && !itemIsPaintable(entry.item)) head = String(paint).padStart(2, '0') + '000000000';
        if (head) groups[slot] = head + String(id).padStart(5, '0');
        // the same item spawned again with a normal paint drops its forced one
        else if (Number(groups[slot].slice(11)) === id) groups[slot] = off;
    }
    return groups.every((g) => g.startsWith('00')) ? '' : groups.join('');
}

async function rlimForcePaintFor(entries) {
    if (!entries.some((e) => rlimForceSlot(e) !== undefined)) return;
    try {
        const cfg = await invoke('get_rlim_cfg');
        const next = rlimForcedValue(cfg['RLIM.ForcePaint.v1'] || '', entries, catalogPaintId, catalogCustomHex);
        await rlimSave({ 'RLIM.ForcePaint.v1': next, 'RLIM.AnimPaint.v1': catalogCustomHex ? catalogAnimStrip() : '' });
        const what = entries.map((e) => `${e.numericId ?? e.id}:${rlimForceSlot(e) ?? '-'}`).join(',');
        invoke('append_launch_log', { message: `forced paint: custom=${catalogCustomHex || 'none'} paint=${catalogPaintId} items=${what} saved=${next || '(empty)'}` }).catch(() => {});
    } catch (e) {
        console.warn('forced paint not saved', e);
    }
}

// The toolbar's paint picker: swatches plus a custom colour. The hidden select
// stays the source of truth, so the spawner's own handling is unchanged.
let catalogCustomHex = null;

// The colour steps for an animated paint: each pair of neighbouring colours is
// blended in `perColor` steps and the list wraps round to the start.
function rlimAnimStrip(colors, perColor) {
    const channels = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    const hex = (rgb) => '#' + rgb.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
    let strip = '';
    colors.forEach((from, i) => {
        const a = channels(from);
        const b = channels(colors[(i + 1) % colors.length]);
        for (let step = 0; step < perColor; step++) {
            strip += rlimPaintLinear(hex(a.map((v, c) => v + (b[c] - v) * step / perColor)));
        }
    });
    return strip;
}

const RLIM_RAINBOW = ['#ff0000', '#ffff00', '#00ff00', '#00ffff', '#0000ff', '#ff00ff'];

// What the picker's animation controls ask for; '' when not animating.
function catalogAnimStrip() {
    const box = document.querySelector('#catalog-paint-picker .cpp-anim');
    if (!box || !box.querySelector('.cpp-anim-on').checked) return '';
    if (box.querySelector('.cpp-anim-rainbow').checked) return rlimAnimStrip(RLIM_RAINBOW, 12);
    const own = [...box.querySelectorAll('.cpp-anim-swatch:not([hidden]) input')].map((i) => i.value);
    return rlimAnimStrip(own.slice(0, 6), 12);
}

function wireCatalogAnimation(root) {
    const box = root.querySelector('.cpp-anim');
    if (!box) return;
    const on = box.querySelector('.cpp-anim-on');
    const rainbow = box.querySelector('.cpp-anim-rainbow');
    const colors = box.querySelector('.cpp-anim-colors');
    const add = box.querySelector('.cpp-anim-add');
    // Rainbow only means something while the paint is animated.
    const sync = () => {
        rainbow.disabled = !on.checked;
        if (!on.checked) rainbow.checked = false;
        rainbow.closest('.cpp-tick').classList.toggle('is-off', !on.checked);
        colors.hidden = !on.checked || rainbow.checked;
    };
    on.addEventListener('change', sync);
    rainbow.addEventListener('change', sync);
    add.addEventListener('click', () => {
        const next = colors.querySelector('.cpp-anim-swatch[hidden]');
        if (next) next.hidden = false;
        add.hidden = !colors.querySelector('.cpp-anim-swatch[hidden]');
    });
    sync();
}

function wireCatalogPaintPicker() {
    const root = document.getElementById('catalog-paint-picker');
    const select = document.getElementById('catalog-paint-select');
    if (!root || !select) return;
    const btn = root.querySelector('.cpp-btn');
    const pop = root.querySelector('.cpp-pop');
    const grid = root.querySelector('.cpp-grid');
    const color = root.querySelector('.cpp-color');
    const setOpen = (open) => { pop.hidden = !open; btn.setAttribute('aria-expanded', String(open)); };
    const show = () => {
        const value = catalogCustomHex ? 'custom' : String(select.value);
        const name = catalogCustomHex ? catalogCustomHex.toUpperCase()
            : (select.selectedOptions[0]?.textContent || 'None').replace(/^Paint: /, '');
        root.querySelector('.cpp-label').textContent = `Paint: ${name}`;
        root.querySelector('.cpp-dot').style.background = catalogCustomHex
            || root.querySelector(`.cpp-swatch[data-value="${value}"]`)?.style.background || '';
        grid.querySelectorAll('.cpp-swatch').forEach((w) => w.setAttribute('aria-pressed', String(w.dataset.value === value)));
    };
    for (const option of select.options) {
        const swatch = document.createElement('button');
        swatch.type = 'button';
        swatch.className = 'cpp-swatch';
        swatch.dataset.value = option.value;
        swatch.title = option.textContent.replace(/^Paint: /, '');
        swatch.setAttribute('aria-label', swatch.title);
        swatch.style.background = option.value === 'all'
            ? 'conic-gradient(#ff0055, #ffaa00, #00ff66, #00bbff, #bb00ff, #ff0055)'
            : (PAINT_SWATCH_COLORS[Number(option.value)] || '#555');
        swatch.addEventListener('click', () => {
            catalogCustomHex = null;
            select.value = option.value;
            select.dispatchEvent(new Event('change'));
            show();
            setOpen(false);
        });
        grid.appendChild(swatch);
    }
    const custom = root.querySelector('.cpp-custom');
    const category = document.getElementById('catalog-category-select');
    const offerCustom = () => {
        // what is selected decides; with nothing selected, the category does
        const picked = typeof selectedCatalogItems === 'undefined' ? [] : [...selectedCatalogItems.values()];
        const kind = String(category?.value || 'All').toLowerCase();
        custom.hidden = picked.length
            ? picked.some((e) => rlimForceSlot(e) === undefined)
            : !(kind === 'all' || kind in RLIM_FORCE_SLOTS);
        if (custom.hidden && catalogCustomHex) { catalogCustomHex = null; show(); }
    };
    category?.addEventListener('change', offerCustom);
    document.addEventListener('catalog-selection', offerCustom);
    offerCustom();
    // Opening the custom colour already chooses it: the box starts on a colour,
    // and keeping that one fires no change.
    const choose = () => {
        if (catalogCustomHex !== color.value) {
            select.value = '0';
            select.dispatchEvent(new Event('change'));
            catalogCustomHex = color.value;
        }
        show();
    };
    custom.addEventListener('click', choose);
    // animation is a property of the custom colour
    custom.addEventListener('click', () => { root.querySelector('.cpp-anim').hidden = false; });
    grid.addEventListener('click', () => { root.querySelector('.cpp-anim').hidden = true; });
    wireCatalogAnimation(root);
    color.addEventListener('input', choose);
    color.addEventListener('change', choose);
    btn.addEventListener('click', () => setOpen(pop.hidden));
    // the colour picker's popover lives on <body>; using it keeps this one open
    document.addEventListener('click', (e) => { if (!root.contains(e.target) && !e.target.closest?.('.cp-pop')) setOpen(false); });
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape') setOpen(false); });
    show();
}

// Ping shown to you: "25" or "40-60" in the box, stored as two 3-digit numbers.
function rlimPingValue(text) {
    const m = String(text).trim().match(/^(\d{1,3})(?:\s*-\s*(\d{1,3}))?$/);
    if (!m) return String(text).trim() ? null : '';
    const a = Number(m[1]);
    const b = m[2] === undefined ? a : Number(m[2]);
    return [Math.min(a, b), Math.max(a, b)].map((n) => String(n).padStart(3, '0')).join('');
}

function rlimSyncPing() {
    const input = document.getElementById('rlim-ping');
    const value = rlimCfg['RLIM.Ping.v1'] || '';
    if (!input) return;
    const [lo, hi] = [value.slice(0, 3), value.slice(3)].map(Number);
    input.value = value.length === 6 ? (lo === hi ? String(lo) : `${lo}-${hi}`) : '';
}

function rlimBindPing() {
    document.getElementById('rlim-ping')?.addEventListener('change', (e) => {
        const value = rlimPingValue(e.target.value);
        if (value === null) {
            showToast('Use a number like 25, or a range like 40-60.', 'error');
            rlimSyncPing();
            return;
        }
        rlimSave({ 'RLIM.Ping.v1': value });
    });
}

function rlimSyncControls() {
    rlimSyncPing();
    const menuBg = document.getElementById('rlim-menu-bg');
    if (menuBg) menuBg.value = rlimCfg['RLIM.MenuBG.v1'] || '';
    const mmrOn = document.getElementById('rlim-mmr-enabled');
    const anonOn = document.getElementById('rlim-anon-enabled');
    if (mmrOn) mmrOn.checked = rlimCfg['RLIM.MMR.v1'] === '1';
    for (const [id, key] of RLIM_SWITCHES) {
        const el = document.getElementById(id);
        if (el) el.checked = rlimCfg[key] === '1';
    }
    const ggText = document.getElementById('rlim-autogg-text');
    if (ggText && document.activeElement !== ggText) ggText.value = rlimCfg['RLIM.AutoGGText.v1'] || 'gg';
    rlimRenderChoices('rlim-post-leave-grid');
    const anon = rlimCfg['RLIM.AnonCars.v1'] || '0';
    if (anonOn) anonOn.checked = anon !== '0';
    if (anon !== '0') rlimAnonTarget = anon;
    rlimRenderChoices('rlim-clock-format-grid');
    rlimRenderChoices('rlim-hud-unit-grid');
    const hex = '#' + ['RLIM.HudR.v1', 'RLIM.HudG.v1', 'RLIM.HudB.v1']
        .map(k => Number(rlimCfg[k] ?? 255).toString(16).padStart(2, '0')).join('');
    const alphaEl = document.getElementById('rlim-hud-alpha');
    const pct = Math.round(Number(rlimCfg['RLIM.HudA.v1'] ?? 92) / 2.55);
    if (alphaEl && document.activeElement !== alphaEl) alphaEl.value = pct;
    const alphaTxt = document.getElementById('rlim-hud-alpha-value');
    if (alphaTxt) alphaTxt.textContent = pct + '%';
    const flip = document.getElementById('rlim-flip-color');
    const rgb = (rlimCfg['RLIM.FlipColor.v1'] || '').match(/^(\d{3})(\d{3})(\d{3})$/);
    // #9298fe is the game's own flip reset colour.
    if (flip) flip.value = rgb ? '#' + rgb.slice(1).map(n => Number(n).toString(16).padStart(2, '0')).join('') : '#9298fe';
    const sfxVolume = document.getElementById('rlim-sfx-volume');
    if (sfxVolume) {
        sfxVolume.value = rlimCfg['RLIM.SfxVolume.v1'] || '80';
        const t = document.getElementById('rlim-sfx-volume-value');
        if (t) t.textContent = sfxVolume.value + '%';
    }
    rlimRenderSfx();
    const picker = document.getElementById('rlim-hud-color-picker');
    const hexBox = document.getElementById('rlim-hud-color-hex');
    if (picker) picker.value = hex;
    if (hexBox && document.activeElement !== hexBox) hexBox.value = hex.slice(1).toUpperCase();
    rlimRenderChoices('rlim-mmr-who-grid');
    rlimRenderChoices('rlim-mmr-source-grid');
    rlimRenderChoices('rlim-anon-target-grid');
}

let rlimActiveDecal = null;

const RLIM_SLOT_NAMES = {
    BD: 'Body colors', BS: 'Body mask', CD: 'Chassis colors', CM: 'Chassis mask',
    D: 'Colors', N: 'Bump', M: 'Mask',
    BG: 'Background', FL: 'Fill', TP: 'Team-tinted fill', GL: 'Glow',
};

// The car's name for a body product ID, or '' when it isn't in the item list.
function rlimCarName(bodyId) {
    if (!bodyId || !Array.isArray(items)) return '';
    const car = items.find(it => it && Number(it.ID ?? it.id) === Number(bodyId));
    return car ? String(car.Product || car.product || '') : '';
}

function rlimPackLine(p) {
    const car = p.kind === 'decal' ? rlimCarName(p.body) : '';
    const label = { ball: 'Ball', boost: 'Boost meter' }[p.kind] || 'Decal';
    const parts = [p.kind === 'decal' ? (car ? `Decal for ${escHtml(car)}` : 'Decal') : label];
    parts.push(p.slots.map(c => RLIM_SLOT_NAMES[c] || c).join(', '));
    return parts.join(' &middot; ');
}

async function rlimRefreshImages() {
    const lib = await invoke('list_custom_library').catch(() => []);
    rlimActiveDecal = lib.find(p => p.kind === 'decal' && p.active) || null;
    for (const kind of ['decal', 'ball']) {
        const cur = lib.find(p => p.kind === kind && p.active);
        const box = document.getElementById(`rlim-${kind}-preview`);
        if (box) box.innerHTML = cur?.thumb ? `<img src="${cur.thumb}" alt="">` : '<span>None</span>';
        const info = document.getElementById(`rlim-${kind}-info`);
        if (info) info.innerHTML = cur ? `<b>${escHtml(cur.name)}</b><br>${rlimPackLine(cur)}` : 'Nothing applied';
        const clear = document.getElementById(`rlim-${kind}-clear`);
        if (clear) clear.disabled = !cur;
    }
    const grid = document.getElementById('rlim-library');
    if (!grid) return;
    const shown = lib.filter(p => p.kind !== 'boost');
    if (!shown.length) {
        grid.innerHTML = '<p class="rlim-cfg-note">No packs yet. Import one above.</p>';
        return;
    }
    grid.innerHTML = shown.map(p => `
        <div class="rlim-lib-card${p.active ? ' active' : ''}" data-id="${escHtml(p.id)}">
            <div class="rlim-lib-thumb">${p.thumb ? `<img src="${p.thumb}" alt="">` : ''}</div>
            <div class="rlim-lib-name" title="${escHtml(p.name)}">${escHtml(p.name)}</div>
            <div class="rlim-lib-meta">${rlimPackLine(p)}</div>
            <div class="rlim-lib-actions">
                <button type="button" class="action-btn" data-act="apply" ${p.active ? 'disabled' : ''}>${p.active ? 'Active' : 'Apply'}</button>
                <button type="button" class="action-btn action-btn-secondary" data-act="delete">Delete</button>
            </div>
        </div>`).join('');
}

function rlimWireImagePickers() {
    document.getElementById('rlim-pack-import')?.addEventListener('click', async () => {
        try {
            const path = await openDialog({ multiple: false, title: 'Choose a pack (.zip)', filters: [{ name: 'Pack', extensions: ['zip'] }] });
            if (!path) return;
            const res = await invoke('import_custom_packs', { path: Array.isArray(path) ? path[0] : path });
            if (res.skipped?.length) showToast(`Imported ${res.imported.length}, skipped ${res.skipped.length}: ${res.skipped.join('; ')}`, 'error', 12000);
            await rlimRefreshImages();
        } catch (e) {
            showToast(`Could not import that: ${e}`, 'error');
        }
    });
    for (const kind of ['decal', 'ball']) {
        document.getElementById(`rlim-${kind}-clear`)?.addEventListener('click', async () => {
            try {
                rlimCfg = await invoke('clear_custom_image', { kind });
                await rlimRefreshImages();
            } catch (e) {
                showToast(`Could not remove it: ${e}`, 'error');
            }
        });
    }
    document.getElementById('rlim-library')?.addEventListener('click', async e => {
        const btn = e.target.closest('button[data-act]');
        const card = e.target.closest('.rlim-lib-card');
        if (!btn || !card) return;
        try {
            rlimCfg = await invoke(btn.dataset.act === 'apply' ? 'apply_custom_pack' : 'delete_custom_pack', { id: card.dataset.id });
            await rlimRefreshImages();
        } catch (err) {
            showToast(`Could not ${btn.dataset.act} that pack: ${err}`, 'error');
        }
    });
}

function rlimAnonAliasList() {
    return (document.getElementById('rlim-anon-aliases')?.value || '')
        .split(',').map(s => s.trim()).filter(Boolean);
}

async function rlimWireAnonNames() {
    const box = document.getElementById('rlim-anon-names-enabled');
    if (!box) return;
    const cfg = await invoke('get_name_anonymizer').catch(() => ({}));
    box.checked = !!cfg.enabled;
    const perAlias = cfg.per_alias || {};
    const aliases = document.getElementById('rlim-anon-aliases');
    if (aliases) aliases.value = (cfg.aliases || []).join(', ');
    const save = async () => {
        try {
            await invoke('set_name_anonymizer', {
                payload: { enabled: box.checked, aliases: rlimAnonAliasList(), per_alias: perAlias },
            });
            showToast('Name anonymizer saved', 'success');
            flashButtonLabel(document.getElementById('rlim-anon-names-save'), 'Saved!');
        } catch (e) {
            showToast(`Could not save names: ${e}`, 'error');
        }
    };
    box.addEventListener('change', save);
    document.getElementById('rlim-anon-names-save')?.addEventListener('click', save);
}

async function initRlimCfg() {
    if (!document.getElementById('custom-mmr-pane')) return;
    rlimCfg = await invoke('get_rlim_cfg').catch(() => ({}));
    rlimWireAnonNames();
    const serverLoadout = document.getElementById('rlim-server-loadout');
    if (serverLoadout) {
        serverLoadout.checked = rlimCfg['RLIM.ServerLoadout.v1'] === '1';
        serverLoadout.addEventListener('change', async () => {
            await rlimSave({ 'RLIM.ServerLoadout.v1': serverLoadout.checked ? '1' : '0' });
            showToast(serverLoadout.checked ? 'Server loadout on. Restart Rocket League to apply it.' : 'Server loadout off.', 'success');
        });
    }
    // Earlier test builds stored these slots under the wrong product-slot index
    // (6/8/9/10 are the game's Front, Bot, Logo and Underglow slots): move them.
    const moved = {};
    for (const [from, to] of [[6, 7], [8, 13], [9, 14], [10, 15]]) {
        const v = rlimCfg[rlimLookKey(from)];
        if (!v) continue;
        if (!rlimCfg[rlimLookKey(to)]) moved[rlimLookKey(to)] = v;
        moved[rlimLookKey(from)] = '';
    }
    if (Object.keys(moved).length) await rlimSave(moved);
    rlimSyncControls();
    rlimWireImagePickers();
    await rlimRefreshImages();
    // Packs applied before RLIM.CDecal.Name existed have no label in game.
    // Re-apply the active one so the garage shows the pack name.
    if (rlimActiveDecal && !rlimCfg?.['RLIM.CDecal.Name.v1']) {
        try {
            rlimCfg = await invoke('apply_custom_pack', { id: rlimActiveDecal.id });
            await rlimRefreshImages();
        } catch (_) {}
    }
    document.getElementById('rlim-mmr-enabled')?.addEventListener('change', e =>
        rlimSave({ 'RLIM.MMR.v1': e.target.checked ? '1' : '0' }));
    const saveHudColor = async raw => {
        const m = /^#?([0-9a-f]{6})$/i.exec(String(raw).trim());
        if (!m) return;
        const v = parseInt(m[1], 16);
        await rlimSave({ 'RLIM.HudR.v1': String(v >> 16 & 255), 'RLIM.HudG.v1': String(v >> 8 & 255), 'RLIM.HudB.v1': String(v & 255) });
        rlimSyncControls();
    };
    document.getElementById('rlim-hud-color-picker')?.addEventListener('change', e => saveHudColor(e.target.value));
    for (const row of document.querySelectorAll('.rlim-sfx-row')) {
        for (const btn of row.querySelectorAll('[data-sfx-act]')) {
            btn.addEventListener('click', () => rlimSfxAction(row.dataset.sfx, btn.dataset.sfxAct));
        }
    }
    const sfxVol = document.getElementById('rlim-sfx-volume');
    sfxVol?.addEventListener('input', () => {
        const t = document.getElementById('rlim-sfx-volume-value');
        if (t) t.textContent = sfxVol.value + '%';
    });
    sfxVol?.addEventListener('change', () => rlimSave({ 'RLIM.SfxVolume.v1': String(Math.round(Number(sfxVol.value))) }));
    rlimBindPing();
    document.getElementById('rlim-menu-bg')?.addEventListener('change', e => rlimSave({ 'RLIM.MenuBG.v1': e.target.value }));
    document.getElementById('rlim-flip-color')?.addEventListener('change', e => {
        const v = parseInt(e.target.value.slice(1), 16);
        rlimSave({ 'RLIM.FlipColor.v1': [v >> 16 & 255, v >> 8 & 255, v & 255].map(n => String(n).padStart(3, '0')).join('') });
    });
    document.getElementById('rlim-flip-color-reset')?.addEventListener('click', async () => {
        await rlimSave({ 'RLIM.FlipColor.v1': '' });
        rlimSyncControls();
    });
    const alphaEl = document.getElementById('rlim-hud-alpha');
    alphaEl?.addEventListener('input', () => {
        const t = document.getElementById('rlim-hud-alpha-value');
        if (t) t.textContent = alphaEl.value + '%';
    });
    alphaEl?.addEventListener('change', () =>
        rlimSave({ 'RLIM.HudA.v1': String(Math.round(Number(alphaEl.value) * 2.55)) }));
    document.getElementById('rlim-hud-color-hex')?.addEventListener('change', e => saveHudColor(e.target.value));
    for (const [id, key] of RLIM_SWITCHES) {
        document.getElementById(id)?.addEventListener('change', e => rlimSave({ [key]: e.target.checked ? '1' : '0' }));
    }
    document.getElementById('rlim-autogg-text')?.addEventListener('change', e => {
        const text = e.target.value.replace(/[^ -~]/g, '').trim().slice(0, 60) || 'gg';
        e.target.value = text;
        rlimSave({ 'RLIM.AutoGGText.v1': text });
    });
    const anonOn = document.getElementById('rlim-anon-enabled');
    anonOn?.addEventListener('change', async () => {
        await rlimSave({ 'RLIM.AnonCars.v1': anonOn.checked ? rlimAnonTarget : '0' });
        rlimSyncControls();
    });
    document.getElementById('rlim-anon-reset')?.addEventListener('click', async () => {
        const changes = {};
        for (const def of RLIM_LOOK_SLOTS) changes[rlimLookKey(def.index)] = '';
        await rlimSave(changes);
        rlimRenderSlots();
    });
    document.getElementById('rlim-look-back')?.addEventListener('click', () => {
        rlimShowLookPage(false);
        rlimRenderSlots();
    });
    let searchTimer;
    document.getElementById('rlim-look-search')?.addEventListener('input', e => {
        clearTimeout(searchTimer);
        searchTimer = setTimeout(() => {
            rlimLookQuery = e.target.value;
            rlimLookPage = 1;
            rlimRenderLookGrid();
        }, 150);
    });
    document.getElementById('rlim-look-rarity')?.addEventListener('change', e => {
        rlimLookRarity = e.target.value;
        rlimLookPage = 1;
        rlimRenderLookGrid();
    });
    // Opening the subtab always starts on its settings view.
    document.querySelector('.subtab-btn[data-subtab="custom-anon-pane"]')
        ?.addEventListener('click', () => { rlimShowLookPage(false); rlimRenderSlots(); });
}

// ── Bot Detector Tab ────────────────────────────────────────────────────────
// Lookup + scoring run in Rust (bot_check_player): the webview can't reach Tracker (CORS).

let _botTabInited = false;

function botTone(score) {
    if (score >= 7) return { cls: 'tone-high', label: 'High bot probability' };
    if (score >= 4) return { cls: 'tone-mid', label: 'Suspicious' };
    return { cls: 'tone-low', label: 'Likely human' };
}

function botPlatformName(p) {
    return ({ steam: 'Steam', epic: 'Epic', psn: 'PlayStation', xbl: 'Xbox', switch: 'Switch' })[String(p || '').toLowerCase()] || 'Epic';
}

const BOT_TIER_NAMES = ['Unranked', 'Bronze I', 'Bronze II', 'Bronze III', 'Silver I', 'Silver II', 'Silver III',
    'Gold I', 'Gold II', 'Gold III', 'Platinum I', 'Platinum II', 'Platinum III', 'Diamond I', 'Diamond II', 'Diamond III',
    'Champion I', 'Champion II', 'Champion III', 'Grand Champion I', 'Grand Champion II', 'Grand Champion III', 'Supersonic Legend'];
const BOT_PLAYLIST_NAMES = { 10: '1v1', 11: '2v2', 13: '3v3' };

function renderBotAutoStatus(st) {
    const toggle = document.getElementById('bot-auto-enabled');
    const hint = document.getElementById('bot-auto-hint');
    if (!toggle || !hint || !st) return;
    const tier = Number.isFinite(st.bestTier) ? st.bestTier : null;
    const rank = tier !== null ? `${BOT_TIER_NAMES[tier] || 'Tier ' + tier} (${BOT_PLAYLIST_NAMES[st.bestPlaylist] || 'ranked'})` : null;
    toggle.disabled = !st.eligible;
    toggle.checked = !!(st.enabled && st.eligible);
    if (!rank) {
        hint.textContent = 'Your rank is not known yet. Open Rocket League with VelocityRL running, then come back.';
    } else if (!st.eligible) {
        hint.textContent = `Needs Grand Champion I or higher in 1v1, 2v2 or 3v3. Your best is ${rank}.`;
    } else {
        hint.textContent = `Available at your rank: ${rank}. You get a warning when a likely bot (7+/10) is in your match.`;
    }
}

async function refreshBotAutoStatus() {
    try { renderBotAutoStatus(await invoke('get_bot_detect_status')); } catch (_) { /* keep last state */ }
}

function renderBotTest(t) {
    const btn = document.getElementById('bot-test-btn');
    const status = document.getElementById('bot-test-status');
    const list = document.getElementById('bot-test-list');
    if (!btn || !status || !list || !t) return;
    btn.textContent = t.armed ? 'Cancel' : 'Test next match';
    btn.dataset.armed = t.armed ? '1' : '';
    const players = (t.last && Array.isArray(t.last.players)) ? t.last.players : [];
    if (t.armed) {
        status.textContent = 'Waiting for your next match… queue up in Rocket League.';
    } else if (t.last) {
        const when = Number(t.last.at) > 0 ? new Date(Number(t.last.at) * 1000).toLocaleTimeString() : '';
        status.textContent = `Last test${when ? ' at ' + when : ''}: ${players.length} players checked.`;
    } else {
        status.textContent = 'Checks every player in your next match, at any rank.';
    }
    if (!players.length) { list.hidden = true; list.innerHTML = ''; return; }
    const num = (v, d) => (Number.isFinite(Number(v)) ? Number(v) : 0).toFixed(d);
    const sorted = players.slice().sort((a, b) => (Number(b.check?.rawScore) || -1) - (Number(a.check?.rawScore) || -1));
    list.innerHTML = sorted.map(p => {
        if (!p.ok || !p.check) {
            return `<div class="backup-item bot-log-item"><div style="min-width:0;"><div class="bot-log-name">${escHtml(String(p.playerId || '?'))}</div>
                <div class="bot-log-meta">${escHtml(String(p.error || 'Lookup failed'))}</div></div><div class="bot-log-score">?</div></div>`;
        }
        const c = p.check;
        if (c.belowGc) {
            return `<div class="backup-item bot-log-item"><div style="min-width:0;"><div class="bot-log-name">${escHtml(c.handle || p.playerId)}</div>
                <div class="bot-log-meta">${escHtml(c.rank || 'Unranked')} (${escHtml(String(c.mmr || 0))}) · below GC1, not analysed</div></div><div class="bot-log-score">–</div></div>`;
        }
        const raw = Number(c.rawScore) || 0;
        const tone = raw >= 7 ? 'var(--danger)' : raw >= 4 ? '#f0a030' : '#3fb950';
        const wr = c.recentWinRate === null || c.recentWinRate === undefined ? '?' : `${Math.round(Number(c.recentWinRate) * 100)}%`;
        return `<div class="backup-item bot-log-item">
                <div style="min-width:0;">
                    <div class="bot-log-name">${escHtml(c.handle || p.playerId)}</div>
                    <div class="bot-log-meta">${escHtml(c.rank || 'Unranked')} (${escHtml(String(c.mmr || 0))}) · ${escHtml(String(Math.round(Number(c.wins) || 0)))} wins · ${escHtml(String(Math.round(Number(c.seasonsOld) || 0)))} seasons · ${num(c.shotAccuracy, 1)}% shots · ${wr} recent wins</div>
                </div>
                <button class="action-btn action-btn-secondary bot-report-btn" type="button" data-pid="${escHtml(String(p.playerId))}">Report</button>
                <div class="bot-log-score" style="color:${tone}">${num(raw, 2)}</div>
            </div>`;
    }).join('');
    list.hidden = false;
}

async function refreshBotTest() {
    try { renderBotTest(await invoke('get_bot_test')); } catch (_) { /* keep last state */ }
}

// Report buttons use the game's own player id ("Epic|<32 hex>|0"), never Tracker's.
const BOT_GAME_ID = /^(Epic\|[0-9a-f]{32}|Steam\|\d+|PS4\|[^|]+|XboxOne\|[^|]+|Switch\|[^|]+)\|\d+$/;

async function reportBotFromRow(ev) {
    const b = ev.target?.closest?.('.bot-report-btn');
    if (!b || b.disabled) return;
    b.disabled = true;
    b.textContent = 'Sending…';
    const name = b.closest('.bot-log-item')?.querySelector('.bot-log-name')?.textContent?.trim() || '';
    try {
        await invoke('report_bot', { playerId: b.dataset.pid, name });
        b.textContent = 'Reported';
    } catch (e) {
        // Success shows as a pop-up in game; a failure also shows here, in case the game is closed.
        b.disabled = false;
        b.textContent = 'Report';
        const message = `❌ ${typeof e === 'string' ? e : (e?.message || String(e))}`;
        await appDialog({ title: 'VelocityRL', message, okOnly: true });
    }
}

function initBotDetectorTab() {
    refreshBotLog();
    refreshBotAutoStatus();
    refreshBotTest();
    if (_botTabInited) return;
    _botTabInited = true;

    const testBtn = document.getElementById('bot-test-btn');
    testBtn?.addEventListener('click', async () => {
        testBtn.disabled = true;
        try { renderBotTest(await invoke('arm_bot_test', { armed: testBtn.dataset.armed !== '1' })); }
        catch (e) { const st = document.getElementById('bot-test-status'); if (st) st.textContent = typeof e === 'string' ? e : (e?.message || String(e)); }
        finally { testBtn.disabled = false; }
    });
    for (const id of ['bot-test-list', 'bot-log-list']) {
        document.getElementById(id)?.addEventListener('click', reportBotFromRow);
    }
    window.__TAURI__?.event?.listen('bot-test-result', () => { refreshBotTest(); refreshBotLog(); });

    const autoToggle = document.getElementById('bot-auto-enabled');
    autoToggle?.addEventListener('change', async () => {
        const want = autoToggle.checked;
        autoToggle.disabled = true;
        try {
            renderBotAutoStatus(await invoke('set_bot_detect_enabled', { enabled: want }));
        } catch (e) {
            autoToggle.checked = false;
            const hint = document.getElementById('bot-auto-hint');
            if (hint) hint.textContent = typeof e === 'string' ? e : (e?.message || String(e));
            refreshBotAutoStatus();
        }
    });

    const btn = document.getElementById('bot-check-btn');
    const input = document.getElementById('bot-username-input');
    const platformSel = document.getElementById('bot-platform-select');
    const result = document.getElementById('bot-result');
    if (!btn || !input || !platformSel || !result) return;

    const showError = (msg) => {
        result.className = 'bot-result is-error';
        result.textContent = msg;
        result.hidden = false;
    };

    async function runCheck() {
        const platform = platformSel.value;
        const username = input.value.trim();
        if (!username) { input.focus(); return; }
        if (btn.disabled) return;

        btn.disabled = true;
        btn.textContent = 'Checking…';
        result.hidden = true;

        try {
            const r = await invoke('bot_check_player', { platform, id: username });
            if (!r) throw new Error('No response from the app backend.');
            const score = Number(r.score) || 0;
            const num = (v, d) => (Number.isFinite(Number(v)) ? Number(v) : 0).toFixed(d);
            const tone = r.belowGc ? { cls: 'tone-low', label: 'Below Grand Champion: not scored' } : botTone(score);
            const winRate = r.recentWinRate === null || r.recentWinRate === undefined ? '?' : `${Math.round(Number(r.recentWinRate) * 100)}%`;
            const gain = Number(r.mmrGainPerGame) || 0;

            if (r.belowGc) {
                result.className = 'bot-result tone-low';
                result.innerHTML = `<div class="bot-verdict">Below Grand Champion I: not analysed</div>
                    <div class="bot-sub">${escHtml(r.handle || username)} · ${botPlatformName(r.platform)} · ${escHtml(r.rank || 'Unranked')} (${escHtml(String(r.mmr || 0))})</div>`;
                result.hidden = false;
                return;
            }
            result.className = `bot-result ${tone.cls}`;
            result.innerHTML = `
                <div class="bot-result-head">
                    <div class="bot-score">${r.belowGc ? '–' : num(score, 1)}<small>/10</small></div>
                    <div>
                        <div class="bot-verdict">${tone.label}</div>
                        <div class="bot-sub">${escHtml(r.handle || username)} · ${botPlatformName(r.platform)} · ${escHtml(r.rank || 'Unranked')} (${escHtml(String(r.mmr || 0))})</div>
                    </div>
                </div>
                <div class="bot-meter"><span style="width:${r.belowGc ? 0 : Math.min(100, Math.max(0, score * 10))}%"></span></div>
                <div class="bot-stats">
                    <span>Lifetime wins <b>${escHtml(String(Math.round(Number(r.wins) || 0)))}</b></span>
                    <span>Seasons old <b>${escHtml(String(Math.round(Number(r.seasonsOld) || 0)))}</b></span>
                    <span>Shot accuracy <b>${num(r.shotAccuracy, 1)}%</b></span>
                    <span>Recent win rate <b>${winRate}</b></span>
                    <span>MVPs / game <b>${num(r.mvpsPerGame, 2)}</b></span>
                    <span>Saves / game <b>${num(r.savesPerGame, 2)}</b></span>
                    <span>MMR / recent game <b>${gain > 0 ? '+' : ''}${num(gain, 1)}</b></span>
                    <span>Tracker views <b>${escHtml(String(Math.round(Number(r.pageviews) || 0)))}</b></span>
                </div>`;
            result.hidden = false;

            if (score >= 7) {
                try {
                    await invoke('log_bot_player', {
                        playerId: `${r.platform || platform}|${r.userId || username}|0`,
                        score, platform: r.platform || platform, username: r.handle || username
                    });
                } catch (_) { /* logging is best effort */ }
                refreshBotLog();
            }
        } catch (e) {
            showError(typeof e === 'string' ? e : (e?.message || String(e)));
        } finally {
            btn.disabled = false;
            btn.textContent = 'Check';
        }
    }

    btn.addEventListener('click', runCheck);
    input.addEventListener('keydown', e => { if (e.key === 'Enter') runCheck(); });
    document.getElementById('bot-log-refresh')?.addEventListener('click', refreshBotLog);
}

async function refreshBotLog() {
    const logList = document.getElementById('bot-log-list');
    if (!logList) return;
    let entries = [];
    try {
        entries = (await invoke('get_bot_log', { limit: 50 })) || [];
    } catch (_) { entries = []; }

    if (!entries.length) {
        logList.innerHTML = '<div class="backup-empty">No bots detected yet.</div>';
        return;
    }
    logList.innerHTML = entries.map(e => {
        const idParts = String(e.player_id || '').split('|');
        const name = e.username || idParts[1] || 'Unknown';
        const plat = e.platform || idParts[0] || '';
        const when = Number(e.ts) > 0 ? new Date(Number(e.ts) * 1000).toLocaleString() : '';
        const score = Number(e.score);
        return `<div class="backup-item bot-log-item">
                <div style="min-width:0;">
                    <div class="bot-log-name">${escHtml(name)}</div>
                    <div class="bot-log-meta">${escHtml(plat ? botPlatformName(plat) : '')}${when ? ' · ' + escHtml(when) : ''}</div>
                </div>
                ${BOT_GAME_ID.test(String(e.player_id || '')) ? `<button class="action-btn action-btn-secondary bot-report-btn" type="button" data-pid="${escHtml(String(e.player_id))}">Report</button>` : ''}
                <div class="bot-log-score">${Number.isFinite(score) ? score.toFixed(2) : '?'}</div>
            </div>`;
    }).join('');
}
