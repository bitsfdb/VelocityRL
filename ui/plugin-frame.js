/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
// Puts a plugin's own HTML in a sealed frame: scripts run, but it has no
// access to the app's page, storage or commands. It talks through `velocity`.
const PluginFrame = (() => {
    const helper = (options, elements) => `<script>
const velocity = (() => {
    const watchers = [];
    addEventListener('message', event => { if (event.source === parent) watchers.forEach(watch => watch(event.data)); });
    const tell = message => parent.postMessage(message, '*');
    addEventListener('DOMContentLoaded', () => new ResizeObserver(() => tell({ height: document.documentElement.scrollHeight })).observe(document.body));
    return Object.freeze({
        options: Object.freeze(${JSON.stringify(options || {}).replace(/</g, '\\u003c')}),
        elements: Object.freeze(${JSON.stringify(elements || {}).replace(/</g, '\\u003c')}),
        on: watch => { watchers.push(watch); },
        send: data => tell({ data })
    });
})();
<\/script>`;
    /** A frame for `html`; `heard` gets what it sends. */
    function make(html, options, heard, elements) {
        const frame = document.createElement('iframe');
        frame.setAttribute('sandbox', 'allow-scripts');
        // A frame whose color scheme differs from its own page's gets a solid
        // background, a black box over the game. Keep both dark.
        frame.style.colorScheme = 'dark';
        frame.srcdoc = `<!DOCTYPE html><meta charset="UTF-8"><style>:root{color-scheme:dark!important}html,body{margin:0;background:transparent;color:#eee;font:14px "Segoe UI",sans-serif}button,select,input,textarea{font:inherit;color:#eee;background:#000;border:1px solid #2a2a2a;border-radius:9px;padding:8px 12px}button{cursor:pointer;background:#161616}button:hover{border-color:#555}input[type=checkbox],input[type=radio],input[type=range]{accent-color:#d4d4d4;padding:0}a{color:#fff}</style>${helper(options, elements)}${html}`;
        addEventListener('message', event => { if (event.source === frame.contentWindow && event.data) heard(event.data); });
        return frame;
    }
    return { make };
})();
