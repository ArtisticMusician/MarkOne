(function () {
    const editor = document.getElementById('editor');
    const preview = document.getElementById('preview');
    const sourceView = document.getElementById('sourceView');
    const mainContainer = document.getElementById('mainContainer');
    const editorContainer = document.getElementById('editorContainer');
    const previewContainer = document.getElementById('previewContainer');
    const resizer = document.getElementById('resizer');
    const fileNameEl = document.getElementById('currentFileName');
    const selectionStatsEl = document.getElementById('selectionStats');
    const fileDropdownEl = document.getElementById('fileDropdown');
    const logoMenuBtnEl = document.getElementById('logoMenuBtn');
    const recentSubmenuWrapEl = document.getElementById('recentSubmenuWrap');
    const menuRecentBtnEl = document.getElementById('menuRecentBtn');
    const recentFilesSubmenuEl = document.getElementById('recentFilesSubmenu');
    const recentFilesListEl = document.getElementById('recentFilesList');
    const contextMenuEl = document.getElementById('contextMenu');

    let isSourceView = false;
    let isSyncing = false;
    let currentFileName = 'Untitled.md';
    let hasFilePath = false;
    let isDirty = false;
    let lastSavedText = '';
    let contextTarget = null;
    let autosaveTimer = null;
    let historyTimer = null;

    let settings = {
        themeDark: true,
        recentLimit: 5,
        splitRatio: 50,
        undoLimit: 100,
        zoomPct: 100,
        autosave: false,
        spellcheck: true,
        scrollSynced: true,
        recentFiles: []
    };

    // Undo/Redo history stack
    const history = {
        stack: [''],
        index: 0,
        reset(val) {
            this.stack = [val];
            this.index = 0;
        },
        push(val) {
            if (this.stack[this.index] === val) return;
            this.stack = this.stack.slice(0, this.index + 1);
            this.stack.push(val);
            const limit = Math.max(10, Math.min(1000, Number(settings.undoLimit) || 100));
            if (this.stack.length > limit) {
                const trim = this.stack.length - limit;
                this.stack.splice(0, trim);
            }
            this.index = this.stack.length - 1;
        },
        undo() {
            if (this.index > 0) {
                this.index--;
                return this.stack[this.index];
            }
            return null;
        },
        redo() {
            if (this.index < this.stack.length - 1) {
                this.index++;
                return this.stack[this.index];
            }
            return null;
        }
    };

    // IPC bridge
    function postToHost(msg) {
        if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {
            window.chrome.webview.postMessage(msg);
        }
    }

    if (window.chrome && window.chrome.webview && window.chrome.webview.addEventListener) {
        window.chrome.webview.addEventListener('message', (ev) => {
            const msg = typeof ev.data === 'string' ? JSON.parse(ev.data) : ev.data;
            handleHostMessage(msg);
        });
    }

    function handleHostMessage(msg) {
        if (!msg || typeof msg !== 'object') return;
        switch (msg.type) {
            case 'init':
                if (msg.config) applyConfig(msg.config, msg.recent || []);
                if (typeof msg.content === 'string') {
                    loadDocument(msg.fileName || 'Untitled.md', msg.content, !!msg.hasPath);
                } else {
                    loadDocument('Untitled.md', '', false);
                }
                break;
            case 'document_loaded':
                loadDocument(msg.fileName || 'Untitled.md', msg.content || '', !!msg.hasPath);
                if (msg.recent) renderRecentFiles(msg.recent);
                break;
            case 'file_saved':
                currentFileName = msg.fileName || currentFileName;
                hasFilePath = !!msg.hasPath;
                lastSavedText = editor.value;
                setDirty(false);
                if (msg.recent) renderRecentFiles(msg.recent);
                if (!msg.silent) showToast('File saved successfully!');
                break;
            case 'recent_updated':
                if (msg.recent) renderRecentFiles(msg.recent);
                break;
            case 'paste_result':
                if (typeof msg.text === 'string' && msg.text.length > 0) {
                    insertTextAtActiveTarget(msg.text);
                }
                break;
            case 'toast':
                showToast(msg.message || 'Done', false);
                break;
            case 'error':
                showToast(msg.message || 'Operation failed', true);
                break;
        }
    }

    function applyConfig(cfg, recent) {
        settings = Object.assign({}, settings, cfg);
        document.body.classList.toggle('dark', !!settings.themeDark);
        setSplitRatio(settings.splitRatio);
        applyZoom(settings.zoomPct);
        applySpellcheck(settings.spellcheck);
        updateScrollSyncUI();
        renderRecentFiles(recent || []);
        syncSettingsModalUI();
    }

    function loadDocument(name, content, withPath) {
        currentFileName = name;
        hasFilePath = withPath;
        editor.value = content;
        lastSavedText = content;
        history.reset(content);
        setDirty(false);
        updatePreview();
        updateStats();
        updateActiveFormatting();
    }

    function setDirty(dirty) {
        isDirty = dirty;
        const label = isDirty ? `${currentFileName}*` : currentFileName;
        fileNameEl.textContent = label;
        postToHost({ type: 'update_title', title: `MarkOne - ${label}` });
    }

    function scheduleAutosave() {
        clearTimeout(autosaveTimer);
        if (!settings.autosave || !hasFilePath || !isDirty) return;
        autosaveTimer = setTimeout(() => {
            if (settings.autosave && hasFilePath && isDirty) {
                postToHost({ type: 'autosave', content: editor.value });
            }
        }, 1200);
    }

    // Pure-JS Offline GFM Markdown -> HTML renderer
    function escapeHtml(s) {
        return s
            .replace(/&/g, '&amp;')
            .replace(/</g, '&lt;')
            .replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;');
    }

    function isSafeInlineHtml(tag) {
        const lower = tag.toLowerCase();
        if (/^<(br\s*\/?|\/span|\/mark|\/div)>$/.test(lower)) return true;
        if (/^<(span|mark|div)\s+[^>]*>$/.test(lower)) {
            return !/\bon\w+\s*=|javascript:/i.test(lower);
        }
        return false;
    }

    function renderInline(text) {
        let out = '';
        let i = 0;
        while (i < text.length) {
            const rest = text.slice(i);
            if (rest[0] === '<') {
                const end = rest.indexOf('>');
                if (end !== -1) {
                    const tag = rest.slice(0, end + 1);
                    if (isSafeInlineHtml(tag)) {
                        out += tag;
                        i += tag.length;
                        continue;
                    }
                }
            }
            if (rest[0] === '`') {
                const end = rest.indexOf('`', 1);
                if (end !== -1) {
                    out += `<code>${escapeHtml(rest.slice(1, end))}</code>`;
                    i += end + 1;
                    continue;
                }
            }
            if (rest.startsWith('![')) {
                const m = rest.match(/^!\[([^\]]*)\]\(([^)]+)\)/);
                if (m) {
                    out += `<img src="${escapeHtml(m[2].trim())}" alt="${escapeHtml(m[1])}">`;
                    i += m[0].length;
                    continue;
                }
            }
            if (rest[0] === '[') {
                const m = rest.match(/^\[([^\]]+)\]\(([^)]+)\)/);
                if (m) {
                    out += `<a href="${escapeHtml(m[2].trim())}">${renderInline(m[1])}</a>`;
                    i += m[0].length;
                    continue;
                }
            }
            if (rest.startsWith('**') || rest.startsWith('__')) {
                const marker = rest.slice(0, 2);
                const end = rest.indexOf(marker, 2);
                if (end > 2) {
                    out += `<strong>${renderInline(rest.slice(2, end))}</strong>`;
                    i += end + 2;
                    continue;
                }
            }
            if (rest.startsWith('~~')) {
                const end = rest.indexOf('~~', 2);
                if (end > 2) {
                    out += `<del>${renderInline(rest.slice(2, end))}</del>`;
                    i += end + 2;
                    continue;
                }
            }
            if (rest[0] === '*' || rest[0] === '_') {
                const marker = rest[0];
                if (rest[1] && rest[1] !== ' ') {
                    const end = rest.indexOf(marker, 1);
                    if (end > 1) {
                        out += `<em>${renderInline(rest.slice(1, end))}</em>`;
                        i += end + 1;
                        continue;
                    }
                }
            }
            out += escapeHtml(rest[0]);
            i += 1;
        }
        return out;
    }

    function splitTableRow(line) {
        let s = line.trim();
        if (s.startsWith('|')) s = s.slice(1);
        if (s.endsWith('|')) s = s.slice(0, -1);
        return s.split('|').map((c) => c.trim());
    }

    function parseTableSeparator(line) {
        if (!line.includes('-') && !line.includes('|')) return null;
        const cells = splitTableRow(line);
        if (!cells.length) return null;
        const aligns = [];
        for (const c of cells) {
            if (!c) return null;
            const left = c.startsWith(':');
            const right = c.endsWith(':');
            const core = c.replace(/^:+|:+$/g, '');
            if (!core || !/^-+$/.test(core)) return null;
            aligns.push(left && right ? 'center' : left ? 'left' : right ? 'right' : '');
        }
        return aligns;
    }

    function isHr(line) {
        const compact = line.replace(/\s+/g, '');
        return compact.length >= 3 && /^(-{3,}|\*{3,}|_{3,})$/.test(compact);
    }

    function markdownToHtml(md) {
        const lines = md.replace(/\r\n?/g, '\n').split('\n');
        let out = '';
        let i = 0;

        while (i < lines.length) {
            const line = lines[i];
            const trimmed = line.trim();
            if (!trimmed) {
                i++;
                continue;
            }
            if (trimmed.startsWith('```')) {
                const lang = trimmed.slice(3).trim();
                i++;
                const codeLines = [];
                while (i < lines.length && !lines[i].trim().startsWith('```')) {
                    codeLines.push(lines[i]);
                    i++;
                }
                if (i < lines.length) i++;
                const cls = lang ? ` class="language-${escapeHtml(lang)}"` : '';
                out += `<pre><code${cls}>${escapeHtml(codeLines.join('\n'))}</code></pre>\n`;
                continue;
            }
            if (isHr(line)) {
                out += '<hr>\n';
                i++;
                continue;
            }
            const hMatch = line.match(/^\s*(#{1,6})(?:\s+(.*))?$/);
            if (hMatch) {
                const lvl = hMatch[1].length;
                out += `<h${lvl}>${renderInline((hMatch[2] || '').trim())}</h${lvl}>\n`;
                i++;
                continue;
            }
            if (/^<div\s+[^>]*>.*<\/div>$/i.test(trimmed) && isSafeInlineHtml(trimmed.slice(0, trimmed.indexOf('>') + 1))) {
                out += trimmed + '\n';
                i++;
                continue;
            }
            if (trimmed.startsWith('>')) {
                const qLines = [];
                while (i < lines.length && lines[i].trimStart().startsWith('>')) {
                    qLines.push(lines[i].trimStart().slice(1).replace(/^\s/, ''));
                    i++;
                }
                out += `<blockquote>${markdownToHtml(qLines.join('\n'))}</blockquote>\n`;
                continue;
            }
            if (i + 1 < lines.length && line.includes('|')) {
                const aligns = parseTableSeparator(lines[i + 1]);
                const headers = aligns ? splitTableRow(line) : null;
                if (aligns && headers && headers.length === aligns.length) {
                    out += '<table><thead><tr>';
                    headers.forEach((h, idx) => {
                        const st = aligns[idx] ? ` style="text-align:${aligns[idx]}"` : '';
                        out += `<th${st}>${renderInline(h)}</th>`;
                    });
                    out += '</tr></thead><tbody>';
                    i += 2;
                    while (i < lines.length && lines[i].includes('|') && lines[i].trim() !== '') {
                        const row = splitTableRow(lines[i]);
                        out += '<tr>';
                        aligns.forEach((al, idx) => {
                            const st = al ? ` style="text-align:${al}"` : '';
                            out += `<td${st}>${renderInline(row[idx] || '')}</td>`;
                        });
                        out += '</tr>';
                        i++;
                    }
                    out += '</tbody></table>\n';
                    continue;
                }
            }
            if (/^\s*[-*+]\s+/.test(line)) {
                out += '<ul>\n';
                while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
                    const item = lines[i].replace(/^\s*[-*+]\s+/, '');
                    if (item.startsWith('[ ] ')) {
                        out += `<li class="task-list-item"><input type="checkbox"> ${renderInline(item.slice(4))}</li>\n`;
                    } else if (/^\[[xX]\]\s/.test(item)) {
                        out += `<li class="task-list-item"><input type="checkbox" checked> ${renderInline(item.slice(4))}</li>\n`;
                    } else {
                        out += `<li>${renderInline(item)}</li>\n`;
                    }
                    i++;
                }
                out += '</ul>\n';
                continue;
            }
            if (/^\s*\d+[.)]\s+/.test(line)) {
                out += '<ol>\n';
                while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i])) {
                    const item = lines[i].replace(/^\s*\d+[.)]\s+/, '');
                    out += `<li>${renderInline(item)}</li>\n`;
                    i++;
                }
                out += '</ol>\n';
                continue;
            }
            const pLines = [];
            while (i < lines.length) {
                const cur = lines[i];
                if (
                    !cur.trim() ||
                    cur.trim().startsWith('```') ||
                    isHr(cur) ||
                    /^\s*(#{1,6})(?:\s+|$)/.test(cur) ||
                    cur.trimStart().startsWith('>') ||
                    /^\s*[-*+]\s+/.test(cur) ||
                    /^\s*\d+[.)]\s+/.test(cur)
                ) {
                    break;
                }
                pLines.push(renderInline(cur));
                i++;
            }
            if (pLines.length) {
                out += `<p>${pLines.join('<br>')}</p>\n`;
            }
        }
        return out;
    }

    // Bidirectional HTML DOM -> Markdown walker for editable preview
    function inlineDomToMd(node) {
        if (node.nodeType === Node.TEXT_NODE) {
            return node.nodeValue.replace(/\u00a0/g, ' ');
        }
        if (node.nodeType !== Node.ELEMENT_NODE) return '';
        const tag = node.tagName;
        if (tag === 'BR') return '\n';
        if (tag === 'INPUT' && node.type === 'checkbox') return '';
        if (tag === 'IMG') {
            return `![${node.getAttribute('alt') || ''}](${node.getAttribute('src') || ''})`;
        }
        const inner = Array.from(node.childNodes).map(inlineDomToMd).join('');
        switch (tag) {
            case 'STRONG':
            case 'B':
                return `**${inner}**`;
            case 'EM':
            case 'I':
                return `*${inner}*`;
            case 'DEL':
            case 'S':
                return `~~${inner}~~`;
            case 'CODE':
                return `\`${inner}\``;
            case 'A':
                return `[${inner}](${node.getAttribute('href') || 'url'})`;
            case 'SPAN':
                if (node.getAttribute('style')) {
                    return `<span style="${node.getAttribute('style')}">${inner}</span>`;
                }
                return inner;
            case 'MARK':
                if (node.getAttribute('style')) {
                    return `<mark style="${node.getAttribute('style')}">${inner}</mark>`;
                }
                return `<mark>${inner}</mark>`;
            default:
                return inner;
        }
    }

    function domToMarkdown(root) {
        const blocks = [];
        for (const node of root.childNodes) {
            if (node.nodeType === Node.TEXT_NODE) {
                const txt = node.nodeValue.replace(/\u00a0/g, ' ').trim();
                if (txt) blocks.push(txt);
                continue;
            }
            if (node.nodeType !== Node.ELEMENT_NODE) continue;
            const tag = node.tagName;
            if (/^H[1-6]$/.test(tag)) {
                const lvl = Number(tag[1]);
                const content = Array.from(node.childNodes).map(inlineDomToMd).join('').trim();
                blocks.push(`${'#'.repeat(lvl)} ${content}`);
            } else if (tag === 'HR') {
                blocks.push('---');
            } else if (tag === 'PRE') {
                const codeEl = node.querySelector('code');
                const cls = codeEl ? codeEl.className : '';
                const langMatch = cls.match(/language-(\S+)/);
                const lang = langMatch ? langMatch[1] : '';
                const code = (codeEl ? codeEl.textContent : node.textContent).replace(/\n$/, '');
                blocks.push(`\`\`\`${lang}\n${code}\n\`\`\``);
            } else if (tag === 'BLOCKQUOTE') {
                const innerMd = domToMarkdown(node);
                const q = innerMd.split('\n').map((l) => `> ${l}`).join('\n');
                blocks.push(q);
            } else if (tag === 'UL') {
                const items = Array.from(node.children).map((li) => {
                    const cb = li.querySelector('input[type="checkbox"]');
                    const text = Array.from(li.childNodes).map(inlineDomToMd).join('').trim();
                    if (cb) {
                        return `- [${cb.checked ? 'x' : ' '}] ${text}`;
                    }
                    return `- ${text}`;
                });
                blocks.push(items.join('\n'));
            } else if (tag === 'OL') {
                const items = Array.from(node.children).map((li, idx) => {
                    const text = Array.from(li.childNodes).map(inlineDomToMd).join('').trim();
                    return `${idx + 1}. ${text}`;
                });
                blocks.push(items.join('\n'));
            } else if (tag === 'TABLE') {
                const headCells = Array.from(node.querySelectorAll('thead th')).map((th) =>
                    Array.from(th.childNodes).map(inlineDomToMd).join('').trim()
                );
                const bodyRows = Array.from(node.querySelectorAll('tbody tr')).map((tr) =>
                    Array.from(tr.children).map((td) =>
                        Array.from(td.childNodes).map(inlineDomToMd).join('').trim()
                    )
                );
                if (headCells.length) {
                    const lines = [];
                    lines.push(`| ${headCells.join(' | ')} |`);
                    lines.push(`| ${headCells.map(() => '---').join(' | ')} |`);
                    for (const row of bodyRows) {
                        lines.push(`| ${headCells.map((_, idx) => row[idx] || '').join(' | ')} |`);
                    }
                    blocks.push(lines.join('\n'));
                }
            } else if (tag === 'DIV' && node.getAttribute('style')) {
                const inner = Array.from(node.childNodes).map(inlineDomToMd).join('').trim();
                blocks.push(`<div style="${node.getAttribute('style')}">${inner}</div>`);
            } else {
                const content = Array.from(node.childNodes).map(inlineDomToMd).join('').replace(/\n+$/, '');
                if (content) blocks.push(content);
            }
        }
        return blocks.join('\n\n');
    }

    function updatePreview() {
        if (isSyncing) return;
        const html = markdownToHtml(editor.value);
        preview.innerHTML = html;
        sourceView.textContent = html;
    }

    function updateStats() {
        const text = editor.value;
        const paragraphs = text.split(/\n\s*\n/).filter((p) => p.trim().length > 0).length;
        const sentences = text.split(/[.!?]+/).filter((s) => s.trim().length > 0).length;
        const words = text.trim() === '' ? 0 : text.trim().split(/\s+/).length;
        document.getElementById('paragraphCount').textContent = String(paragraphs);
        document.getElementById('sentenceCount').textContent = String(sentences);
        document.getElementById('wordCount').textContent = String(words);
        document.getElementById('charCountSpaces').textContent = String(text.length);
        document.getElementById('charCountNoSpaces').textContent = String(text.replace(/\s/g, '').length);
        checkSelection();
    }

    function checkSelection() {
        let selectedText = '';
        if (document.activeElement === editor) {
            selectedText = editor.value.substring(editor.selectionStart, editor.selectionEnd).trim();
        } else {
            const sel = window.getSelection();
            if (sel && sel.rangeCount > 0 && preview.contains(sel.anchorNode)) {
                selectedText = sel.toString().trim();
            } else {
                selectedText = editor.value.substring(editor.selectionStart, editor.selectionEnd).trim();
            }
        }

        if (!selectedText) {
            selectionStatsEl.textContent = '';
            return;
        }
        const text = editor.value;
        const allWords = text.trim() ? text.trim().split(/\s+/) : [];
        const totalWords = allWords.length;
        const lowerText = text.toLowerCase();
        const lowerSel = selectedText.toLowerCase();

        let count = 0;
        let idx = lowerText.indexOf(lowerSel);
        while (idx !== -1) {
            count++;
            idx = lowerText.indexOf(lowerSel, idx + 1);
        }
        const selWords = Math.max(1, selectedText.split(/\s+/).filter((w) => w.length > 0).length);
        const pct = totalWords > 0 ? ((selWords * count / totalWords) * 100).toFixed(1) : '0.0';
        const snippet = selectedText.length > 20 ? `${selectedText.slice(0, 20)}...` : selectedText;
        selectionStatsEl.innerHTML = `<strong>(${escapeHtml(snippet)})</strong>: ${count} occurrence(s) | ${pct}% of document`;
    }

    function updateActiveFormatting() {
        const text = editor.value;
        const pos = editor.selectionStart || 0;
        const lineStart = text.lastIndexOf('\n', pos - 1) + 1;
        let lineEnd = text.indexOf('\n', pos);
        if (lineEnd === -1) lineEnd = text.length;
        const line = text.slice(lineStart, lineEnd);

        const setActive = (id, active) => {
            const el = document.getElementById(id);
            if (el) el.classList.toggle('is-active', !!active);
        };

        setActive('headingBtn', /^\s*#{1,6}\s/.test(line));
        setActive('olBtn', /^\s*\d+[.)]\s/.test(line));
        setActive('ulBtn', /^\s*[-*+]\s+(?!\[[ xX]\])/.test(line));
        setActive('checkBtn', /^\s*[-*+]\s+\[[ xX]\]\s/.test(line));
        setActive('quoteBtn', /^\s*>/.test(line));

        const before = text.slice(Math.max(0, pos - 60), pos);
        const after = text.slice(pos, Math.min(text.length, pos + 60));
        setActive('boldBtn', /\*\*[^*]*$/.test(before) && /^[^*]*\*\*/.test(after));
        setActive('italicBtn', /(?:^|[^*])\*[^*]*$/.test(before) && /^[^*]*\*(?:[^*]|$)/.test(after));
        setActive('strikeBtn', /~~[^~]*$/.test(before) && /^[^~]*~~/.test(after));
        setActive('inlineCodeBtn', /`[^`]*$/.test(before) && /^[^`]*`/.test(after));
    }

    function onEditorModified(pushHistoryNow) {
        if (pushHistoryNow) {
            history.push(editor.value);
        } else {
            clearTimeout(historyTimer);
            historyTimer = setTimeout(() => history.push(editor.value), 250);
        }
        setDirty(editor.value !== lastSavedText || hasFilePath === false && editor.value.length > 0);
        updatePreview();
        updateStats();
        updateActiveFormatting();
        scheduleAutosave();
    }

    editor.addEventListener('input', () => onEditorModified(false));
    editor.addEventListener('keyup', () => { checkSelection(); updateActiveFormatting(); });
    editor.addEventListener('mouseup', () => { checkSelection(); updateActiveFormatting(); });
    document.addEventListener('selectionchange', () => {
        if (document.activeElement === preview) checkSelection();
    });

    // Live editable preview sync
    preview.addEventListener('input', () => {
        if (isSyncing) return;
        isSyncing = true;
        const md = domToMarkdown(preview);
        editor.value = md;
        history.push(md);
        setDirty(md !== lastSavedText);
        sourceView.textContent = preview.innerHTML;
        updateStats();
        scheduleAutosave();
        setTimeout(() => { isSyncing = false; }, 10);
    });

    preview.addEventListener('change', (e) => {
        if (e.target && e.target.type === 'checkbox') {
            isSyncing = true;
            const md = domToMarkdown(preview);
            editor.value = md;
            history.push(md);
            setDirty(md !== lastSavedText);
            sourceView.textContent = preview.innerHTML;
            updateStats();
            scheduleAutosave();
            setTimeout(() => { isSyncing = false; }, 10);
        }
    });

    preview.addEventListener('click', (e) => {
        const a = e.target.closest('a');
        if (a) {
            e.preventDefault();
            if (e.ctrlKey || e.metaKey) {
                const href = a.getAttribute('href');
                if (href) postToHost({ type: 'open_external_url', url: href });
            }
        }
    });

    // Editor formatting helpers
    function insertFormat(before, after) {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const sel = text.slice(start, end);
        editor.value = text.slice(0, start) + before + sel + after + text.slice(end);
        editor.focus();
        editor.setSelectionRange(start + before.length, end + before.length);
        onEditorModified(true);
    }

    function insertHeading(level) {
        history.push(editor.value);
        const hashes = '#'.repeat(level) + ' ';
        const pos = editor.selectionStart;
        const text = editor.value;
        let lineStart = text.lastIndexOf('\n', pos - 1) + 1;
        const rest = text.slice(lineStart).replace(/^#{1,6}\s+/, '');
        editor.value = text.slice(0, lineStart) + hashes + rest;
        editor.focus();
        editor.setSelectionRange(lineStart + hashes.length, lineStart + hashes.length);
        closeAllDropdowns();
        onEditorModified(true);
    }

    function insertList(type) {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const rangeStart = text.lastIndexOf('\n', start - 1) + 1;
        let rangeEnd = text.indexOf('\n', end);
        if (rangeEnd === -1) rangeEnd = text.length;
        const lines = text.slice(rangeStart, rangeEnd).split('\n');
        const out = lines.map((line, idx) => {
            if (line.trim() === '' && lines.length > 1) return line;
            if (type === 'ordered') return `${idx + 1}. ${line}`;
            if (type === 'unordered') return `- ${line}`;
            return `- [ ] ${line}`;
        }).join('\n');
        editor.value = text.slice(0, rangeStart) + out + text.slice(rangeEnd);
        editor.focus();
        editor.setSelectionRange(rangeStart, rangeStart + out.length);
        onEditorModified(true);
    }

    function insertQuote() {
        history.push(editor.value);
        const pos = editor.selectionStart;
        const text = editor.value;
        const lineStart = text.lastIndexOf('\n', pos - 1) + 1;
        editor.value = text.slice(0, lineStart) + '> ' + text.slice(lineStart);
        editor.focus();
        editor.setSelectionRange(lineStart + 2, lineStart + 2);
        onEditorModified(true);
    }

    function insertCodeBlock() {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const sel = text.slice(start, end);
        const block = `\n\`\`\`\n${sel}\n\`\`\`\n`;
        editor.value = text.slice(0, start) + block + text.slice(end);
        editor.focus();
        const cursor = start + 5 + sel.length;
        editor.setSelectionRange(cursor, cursor);
        onEditorModified(true);
    }

    function insertLink() {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const sel = text.slice(start, end) || 'link text';
        const snippet = `[${sel}](url)`;
        editor.value = text.slice(0, start) + snippet + text.slice(end);
        editor.focus();
        editor.setSelectionRange(start + sel.length + 3, start + sel.length + 6);
        onEditorModified(true);
    }

    function insertImage() {
        history.push(editor.value);
        const pos = editor.selectionStart;
        const text = editor.value;
        const snippet = '![alt text](image-url)';
        editor.value = text.slice(0, pos) + snippet + text.slice(pos);
        editor.focus();
        editor.setSelectionRange(pos + 2, pos + 10);
        onEditorModified(true);
    }

    function insertTable() {
        history.push(editor.value);
        const pos = editor.selectionStart;
        const text = editor.value;
        const snippet = '\n| Column 1 | Column 2 |\n| :--- | :--- |\n| Cell 1 | Cell 2 |\n';
        editor.value = text.slice(0, pos) + snippet + text.slice(pos);
        editor.focus();
        onEditorModified(true);
    }

    function applyTextColor(color) {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const sel = text.slice(start, end) || 'text';
        const snippet = `<span style="color:${color}">${sel}</span>`;
        editor.value = text.slice(0, start) + snippet + text.slice(end);
        const bar = document.getElementById('textColorBar');
        if (bar) bar.style.fill = color;
        closeAllDropdowns();
        editor.focus();
        onEditorModified(true);
    }

    function applyHighlightColor(color) {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const sel = text.slice(start, end) || 'text';
        const snippet = `<mark style="background:${color}">${sel}</mark>`;
        editor.value = text.slice(0, start) + snippet + text.slice(end);
        const bar = document.getElementById('highlightColorBar');
        if (bar) bar.style.fill = color;
        closeAllDropdowns();
        editor.focus();
        onEditorModified(true);
    }

    function applyBgColor(color) {
        history.push(editor.value);
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const text = editor.value;
        const sel = text.slice(start, end) || 'text';
        const snippet = `<div style="background:${color};padding:8px;border-radius:4px">${sel}</div>`;
        editor.value = text.slice(0, start) + snippet + text.slice(end);
        const bar = document.getElementById('bgColorBar');
        if (bar) bar.style.fill = color;
        closeAllDropdowns();
        editor.focus();
        onEditorModified(true);
    }

    function performUndo() {
        const prev = history.undo();
        if (prev !== null) {
            editor.value = prev;
            onEditorModified(false);
        }
    }

    function performRedo() {
        const next = history.redo();
        if (next !== null) {
            editor.value = next;
            onEditorModified(false);
        }
    }

    function setSplitRatio(pct) {
        const clamped = Math.max(20, Math.min(80, Number(pct) || 50));
        settings.splitRatio = clamped;
        editorContainer.style.flex = `0 1 ${clamped}%`;
        previewContainer.style.flex = `0 1 ${100 - clamped}%`;
        const splitInput = document.getElementById('settingSplitRatio');
        const splitVal = document.getElementById('settingSplitRatioVal');
        if (splitInput) splitInput.value = String(Math.round(clamped));
        if (splitVal) splitVal.textContent = `${Math.round(clamped)}%`;
    }

    function applyZoom(pct) {
        const z = Math.max(50, Math.min(300, Number(pct) || 100));
        settings.zoomPct = z;
        const factor = z / 100;
        editor.style.fontSize = `${(14 * factor).toFixed(1)}px`;
        preview.style.fontSize = `${(15 * factor).toFixed(1)}px`;
        sourceView.style.fontSize = `${(13 * factor).toFixed(1)}px`;
        const zoomInput = document.getElementById('settingZoom');
        const zoomVal = document.getElementById('settingZoomVal');
        if (zoomInput) zoomInput.value = String(z);
        if (zoomVal) zoomVal.textContent = `${z}%`;
    }

    function applySpellcheck(enabled) {
        settings.spellcheck = !!enabled;
        editor.spellcheck = settings.spellcheck;
        preview.spellcheck = settings.spellcheck;
    }

    function updateScrollSyncUI() {
        const syncedEl = document.getElementById('scrollSyncedIcon');
        const unsyncedEl = document.getElementById('scrollNotSyncedIcon');
        const btn = document.getElementById('scrollSyncBtn');
        const synced = settings.scrollSynced !== false;
        if (syncedEl) syncedEl.classList.toggle('hidden', !synced);
        if (unsyncedEl) unsyncedEl.classList.toggle('hidden', synced);
        if (btn) {
            btn.title = synced
                ? 'Synced Scrolling: ON (Click to unsync)'
                : 'Synced Scrolling: OFF (Click to sync)';
        }
    }

    let scrollSource = null;
    let scrollClearTimer = null;
    function syncScroll(fromEl, toEl) {
        if (settings.scrollSynced === false) return;
        if (scrollSource && scrollSource !== fromEl) return;
        scrollSource = fromEl;
        clearTimeout(scrollClearTimer);
        scrollClearTimer = setTimeout(() => { scrollSource = null; }, 80);
        const fromMax = fromEl.scrollHeight - fromEl.clientHeight;
        const toMax = toEl.scrollHeight - toEl.clientHeight;
        if (fromMax > 0 && toMax > 0) {
            toEl.scrollTop = (fromEl.scrollTop / fromMax) * toMax;
        }
    }

    editor.addEventListener('scroll', () => {
        syncScroll(editor, isSourceView ? sourceView : preview);
    });
    preview.addEventListener('scroll', () => {
        syncScroll(preview, editor);
    });
    sourceView.addEventListener('scroll', () => {
        syncScroll(sourceView, editor);
    });

    function toggleSourceView() {
        isSourceView = !isSourceView;
        const btn = document.getElementById('sourceViewBtn');
        if (isSourceView) {
            preview.classList.add('hidden');
            sourceView.classList.remove('hidden');
            btn.classList.add('is-active');
            btn.title = 'Show Rendered Preview';
        } else {
            preview.classList.remove('hidden');
            sourceView.classList.add('hidden');
            btn.classList.remove('is-active');
            btn.title = 'View Source HTML';
        }
    }

    function copyCode() {
        const html = markdownToHtml(editor.value);
        postToHost({ type: 'copy_text', text: html });
        showToast('HTML copied to clipboard!');
    }

    function toggleTheme() {
        settings.themeDark = !settings.themeDark;
        document.body.classList.toggle('dark', settings.themeDark);
        saveSettingsPatch({ themeDark: settings.themeDark });
    }

    function saveSettingsPatch(patch) {
        Object.assign(settings, patch);
        postToHost(Object.assign({ type: 'update_settings' }, patch));
    }

    function syncSettingsModalUI() {
        const recentInput = document.getElementById('settingRecentLimit');
        const recentVal = document.getElementById('settingRecentLimitVal');
        if (recentInput) recentInput.value = String(settings.recentLimit);
        if (recentVal) recentVal.textContent = String(settings.recentLimit);

        const splitInput = document.getElementById('settingSplitRatio');
        const splitVal = document.getElementById('settingSplitRatioVal');
        if (splitInput) splitInput.value = String(Math.round(settings.splitRatio));
        if (splitVal) splitVal.textContent = `${Math.round(settings.splitRatio)}%`;

        const undoInput = document.getElementById('settingUndoLimit');
        if (undoInput) undoInput.value = String(settings.undoLimit);

        const zoomInput = document.getElementById('settingZoom');
        const zoomVal = document.getElementById('settingZoomVal');
        if (zoomInput) zoomInput.value = String(settings.zoomPct);
        if (zoomVal) zoomVal.textContent = `${settings.zoomPct}%`;

        const autoEl = document.getElementById('settingAutosave');
        if (autoEl) autoEl.checked = !!settings.autosave;

        const spellEl = document.getElementById('settingSpellcheck');
        if (spellEl) spellEl.checked = !!settings.spellcheck;
    }

    function renderRecentFiles(list) {
        recentFilesListEl.innerHTML = '';
        if (!list || list.length === 0 || settings.recentLimit === 0) {
            const empty = document.createElement('div');
            empty.className = 'recent-empty';
            empty.textContent = settings.recentLimit === 0 ? 'Disabled in settings' : 'No recent files';
            recentFilesListEl.appendChild(empty);
            return;
        }
        list.forEach((item) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'dropdown-item';
            btn.setAttribute('role', 'menuitem');
            btn.textContent = item.name || item.path;
            btn.title = item.path;
            btn.addEventListener('click', () => {
                closeAllDropdowns();
                if (hasOpenDoc()) {
                    postToHost({ type: 'open_path_new_instance', path: item.path });
                } else {
                    postToHost({ type: 'file_open_path', path: item.path });
                }
            });
            recentFilesListEl.appendChild(btn);
        });
    }

    // Recent files hover submenu & safe-triangle bridge
    const canHover = window.matchMedia ? window.matchMedia('(hover: hover)') : { matches: true };
    let recentOpenTimer = null;
    let recentCloseTimer = null;
    let bridgeCleanup = null;

    function stopRecentBridge() {
        if (bridgeCleanup) {
            bridgeCleanup();
            bridgeCleanup = null;
        }
    }

    function positionRecentSubmenu() {
        recentFilesSubmenuEl.classList.remove('submenu-below');
        recentFilesSubmenuEl.style.top = '';
        const wrapRect = recentSubmenuWrapEl.getBoundingClientRect();
        const subRect = recentFilesSubmenuEl.getBoundingClientRect();
        if (wrapRect.right + 4 + subRect.width > window.innerWidth - 8 && window.innerWidth - wrapRect.right < 200) {
            recentFilesSubmenuEl.classList.add('submenu-below');
            return;
        }
        if (subRect.bottom > window.innerHeight - 8) {
            const overflow = subRect.bottom - (window.innerHeight - 8);
            const nextTop = Math.max(-wrapRect.top + 8, -5 - overflow);
            recentFilesSubmenuEl.style.top = `${nextTop}px`;
        }
    }

    function openRecentSubmenu(focusFirst) {
        clearTimeout(recentOpenTimer);
        clearTimeout(recentCloseTimer);
        stopRecentBridge();
        recentFilesSubmenuEl.classList.remove('hidden');
        recentSubmenuWrapEl.classList.add('is-open');
        menuRecentBtnEl.setAttribute('aria-expanded', 'true');
        positionRecentSubmenu();
        if (focusFirst) {
            const firstItem = recentFilesListEl.querySelector('.dropdown-item');
            if (firstItem) firstItem.focus({ preventScroll: true });
        }
    }

    function closeRecentSubmenu() {
        clearTimeout(recentOpenTimer);
        clearTimeout(recentCloseTimer);
        stopRecentBridge();
        recentFilesSubmenuEl.classList.add('hidden');
        recentFilesSubmenuEl.classList.remove('submenu-below');
        recentFilesSubmenuEl.style.top = '';
        recentSubmenuWrapEl.classList.remove('is-open');
        menuRecentBtnEl.setAttribute('aria-expanded', 'false');
    }

    function startRecentBridge(event) {
        if (!canHover.matches || recentFilesSubmenuEl.classList.contains('hidden')) return;
        if (recentFilesSubmenuEl.classList.contains('submenu-below')) return;
        const rect = recentFilesSubmenuEl.getBoundingClientRect();
        const left = event.clientX < rect.left;
        if (!left && event.clientX <= rect.right) return;
        stopRecentBridge();
        recentFilesSubmenuEl.style.setProperty('--pointer-x', `${event.clientX - rect.left}px`);
        recentFilesSubmenuEl.style.setProperty('--pointer-y', `${event.clientY - rect.top}px`);
        recentFilesSubmenuEl.dataset.bridge = '';

        let bridgeTimer = null;
        let lastX = event.clientX;
        const stop = (fromTimeout) => {
            clearTimeout(bridgeTimer);
            recentFilesSubmenuEl.removeEventListener('pointermove', extend);
            recentFilesSubmenuEl.removeAttribute('data-bridge');
            bridgeCleanup = null;
            if (fromTimeout === true && !recentSubmenuWrapEl.matches(':hover') && !recentFilesSubmenuEl.matches(':hover')) {
                closeRecentSubmenu();
            }
        };
        const extend = (ev) => {
            if (ev.target !== recentFilesSubmenuEl || (left ? ev.clientX < lastX : ev.clientX > lastX)) {
                stop(false);
                return;
            }
            lastX = ev.clientX;
            clearTimeout(bridgeTimer);
            bridgeTimer = setTimeout(() => stop(true), 300);
        };
        bridgeTimer = setTimeout(() => stop(true), 300);
        recentFilesSubmenuEl.addEventListener('pointermove', extend);
        bridgeCleanup = () => stop(false);
    }

    menuRecentBtnEl.addEventListener('pointerenter', () => {
        clearTimeout(recentCloseTimer);
        if (!recentFilesSubmenuEl.classList.contains('hidden')) {
            stopRecentBridge();
            return;
        }
        clearTimeout(recentOpenTimer);
        recentOpenTimer = setTimeout(() => openRecentSubmenu(false), 40);
    });

    recentFilesSubmenuEl.addEventListener('pointerenter', () => {
        clearTimeout(recentCloseTimer);
        stopRecentBridge();
    });

    menuRecentBtnEl.addEventListener('pointerleave', (e) => {
        clearTimeout(recentOpenTimer);
        if (!recentFilesSubmenuEl.classList.contains('hidden')) {
            startRecentBridge(e);
        }
    });

    recentSubmenuWrapEl.addEventListener('pointerleave', () => {
        clearTimeout(recentOpenTimer);
        clearTimeout(recentCloseTimer);
        recentCloseTimer = setTimeout(() => {
            if (!recentSubmenuWrapEl.matches(':hover') && !recentFilesSubmenuEl.matches(':hover')) {
                closeRecentSubmenu();
            }
        }, 160);
    });

    fileDropdownEl.addEventListener('pointerover', (e) => {
        const item = e.target.closest('.dropdown-item');
        if (!item || recentSubmenuWrapEl.contains(item)) return;
        if (!recentFilesSubmenuEl.hasAttribute('data-bridge')) {
            closeRecentSubmenu();
        }
    });

    menuRecentBtnEl.addEventListener('click', (e) => {
        e.stopPropagation();
        openRecentSubmenu(false);
    });

    menuRecentBtnEl.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            e.stopPropagation();
            openRecentSubmenu(true);
        } else if (e.key === 'ArrowLeft') {
            e.preventDefault();
            e.stopPropagation();
            closeRecentSubmenu();
        }
    });

    recentFilesSubmenuEl.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowLeft' || e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            closeRecentSubmenu();
            menuRecentBtnEl.focus();
            return;
        }
        if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return;
        const items = [...recentFilesListEl.querySelectorAll('.dropdown-item')];
        if (!items.length) return;
        e.preventDefault();
        e.stopPropagation();
        const cur = items.indexOf(document.activeElement);
        let next = 0;
        if (e.key === 'Home') next = 0;
        else if (e.key === 'End') next = items.length - 1;
        else if (cur < 0) next = e.key === 'ArrowUp' ? items.length - 1 : 0;
        else next = (cur + (e.key === 'ArrowUp' ? -1 : 1) + items.length) % items.length;
        items[next].focus({ preventScroll: true });
    });

    fileDropdownEl.addEventListener('keydown', (e) => {
        if (recentFilesSubmenuEl.contains(e.target)) return;
        if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return;
        const items = [...fileDropdownEl.querySelectorAll('.dropdown-item')]
            .filter((el) => !recentFilesSubmenuEl.contains(el));
        if (!items.length) return;
        e.preventDefault();
        e.stopPropagation();
        const cur = items.indexOf(document.activeElement);
        let next = 0;
        if (e.key === 'Home') next = 0;
        else if (e.key === 'End') next = items.length - 1;
        else if (cur < 0) next = e.key === 'ArrowUp' ? items.length - 1 : 0;
        else next = (cur + (e.key === 'ArrowUp' ? -1 : 1) + items.length) % items.length;
        if (items[next] !== menuRecentBtnEl) closeRecentSubmenu();
        items[next].focus({ preventScroll: true });
    });

    // Toast
    let toastTimer = null;
    function showToast(message, isError) {
        const toast = document.getElementById('save-toast');
        toast.textContent = message;
        toast.classList.toggle('is-error', !!isError);
        toast.classList.add('is-visible');
        clearTimeout(toastTimer);
        toastTimer = setTimeout(() => toast.classList.remove('is-visible'), 2400);
    }

    // Dropdown management
    const dropdownIds = [
        'fileDropdown',
        'headingDropdown',
        'textColorDropdown',
        'highlightColorDropdown',
        'bgColorDropdown'
    ];

    function closeAllDropdowns() {
        closeRecentSubmenu();
        dropdownIds.forEach((id) => {
            const el = document.getElementById(id);
            if (el) el.classList.add('hidden');
        });
        logoMenuBtnEl.setAttribute('aria-expanded', 'false');
        contextMenuEl.classList.add('hidden');
    }

    function toggleDropdown(id) {
        const target = document.getElementById(id);
        const wasHidden = target.classList.contains('hidden');
        closeAllDropdowns();
        if (wasHidden) {
            target.classList.remove('hidden');
            if (id === 'fileDropdown') {
                logoMenuBtnEl.setAttribute('aria-expanded', 'true');
            }
        }
    }

    document.getElementById('logoMenuBtn').addEventListener('click', (e) => {
        e.stopPropagation();
        toggleDropdown('fileDropdown');
    });
    document.getElementById('headingBtn').addEventListener('click', (e) => {
        e.stopPropagation();
        toggleDropdown('headingDropdown');
    });
    document.getElementById('textColorBtn').addEventListener('click', (e) => {
        e.stopPropagation();
        toggleDropdown('textColorDropdown');
    });
    document.getElementById('highlightColorBtn').addEventListener('click', (e) => {
        e.stopPropagation();
        toggleDropdown('highlightColorDropdown');
    });
    document.getElementById('bgColorBtn').addEventListener('click', (e) => {
        e.stopPropagation();
        toggleDropdown('bgColorDropdown');
    });

    dropdownIds.forEach((id) => {
        const el = document.getElementById(id);
        if (el) el.addEventListener('click', (e) => e.stopPropagation());
    });

    document.addEventListener('click', () => closeAllDropdowns());

    function hasOpenDoc() {
        return hasFilePath || editor.value.length > 0;
    }

    // File menu actions
    function fileNew() {
        closeAllDropdowns();
        if (hasOpenDoc()) {
            postToHost({ type: 'new_instance' });
        } else {
            editor.focus();
        }
    }
    function fileOpen() {
        closeAllDropdowns();
        postToHost({ type: 'file_open', openInNewWindow: hasOpenDoc() });
    }
    function fileSave() {
        closeAllDropdowns();
        postToHost({ type: 'file_save', content: editor.value });
    }
    function fileSaveAs() {
        closeAllDropdowns();
        postToHost({ type: 'file_save_as', content: editor.value });
    }

    document.getElementById('menuNewBtn').addEventListener('click', fileNew);
    document.getElementById('menuOpenBtn').addEventListener('click', fileOpen);
    document.getElementById('menuSaveBtn').addEventListener('click', fileSave);
    document.getElementById('menuSaveAsBtn').addEventListener('click', fileSaveAs);
    document.getElementById('menuExportPdfBtn').addEventListener('click', () => {
        closeAllDropdowns();
        window.print();
    });
    document.getElementById('menuExportTxtBtn').addEventListener('click', () => {
        closeAllDropdowns();
        postToHost({ type: 'export_txt', content: editor.value });
    });
    document.getElementById('menuExportHtmlBtn').addEventListener('click', () => {
        closeAllDropdowns();
        postToHost({ type: 'export_html', content: editor.value });
    });
    document.getElementById('menuNewWindowBtn').addEventListener('click', () => {
        closeAllDropdowns();
        postToHost({ type: 'new_instance' });
    });

    // Toolbar buttons
    document.querySelectorAll('[data-heading]').forEach((btn) => {
        btn.addEventListener('click', () => insertHeading(Number(btn.dataset.heading)));
    });
    document.getElementById('boldBtn').addEventListener('click', () => insertFormat('**', '**'));
    document.getElementById('italicBtn').addEventListener('click', () => insertFormat('*', '*'));
    document.getElementById('strikeBtn').addEventListener('click', () => insertFormat('~~', '~~'));
    document.getElementById('olBtn').addEventListener('click', () => insertList('ordered'));
    document.getElementById('ulBtn').addEventListener('click', () => insertList('unordered'));
    document.getElementById('checkBtn').addEventListener('click', () => insertList('checklist'));
    document.getElementById('quoteBtn').addEventListener('click', insertQuote);
    document.getElementById('codeBlockBtn').addEventListener('click', insertCodeBlock);
    document.getElementById('inlineCodeBtn').addEventListener('click', () => insertFormat('`', '`'));
    document.getElementById('linkBtn').addEventListener('click', insertLink);
    document.getElementById('imageBtn').addEventListener('click', insertImage);
    document.getElementById('tableBtn').addEventListener('click', insertTable);
    document.getElementById('undoBtn').addEventListener('click', performUndo);
    document.getElementById('redoBtn').addEventListener('click', performRedo);
    document.getElementById('scrollSyncBtn').addEventListener('click', () => {
        settings.scrollSynced = settings.scrollSynced === false;
        updateScrollSyncUI();
        if (settings.scrollSynced) {
            syncScroll(editor, isSourceView ? sourceView : preview);
        }
        saveSettingsPatch({ scrollSynced: settings.scrollSynced });
    });
    document.getElementById('centerDividerBtn').addEventListener('click', () => {
        setSplitRatio(50);
        saveSettingsPatch({ splitRatio: 50 });
    });
    document.getElementById('sourceViewBtn').addEventListener('click', toggleSourceView);
    document.getElementById('copyBtn').addEventListener('click', copyCode);
    document.getElementById('cheatsheetBtn').addEventListener('click', () => {
        document.getElementById('cheatsheetModal').classList.remove('hidden');
    });
    document.getElementById('themeBtn').addEventListener('click', toggleTheme);
    document.getElementById('settingsBtn').addEventListener('click', () => {
        syncSettingsModalUI();
        document.getElementById('settingsModal').classList.remove('hidden');
    });

    document.querySelectorAll('[data-text-color]').forEach((btn) => {
        btn.addEventListener('click', () => applyTextColor(btn.dataset.textColor));
    });
    document.getElementById('customTextColor').addEventListener('change', (e) => applyTextColor(e.target.value));

    document.querySelectorAll('[data-highlight-color]').forEach((btn) => {
        btn.addEventListener('click', () => applyHighlightColor(btn.dataset.highlightColor));
    });
    document.getElementById('customHighlightColor').addEventListener('change', (e) => applyHighlightColor(e.target.value));

    document.querySelectorAll('[data-bg-color]').forEach((btn) => {
        btn.addEventListener('click', () => applyBgColor(btn.dataset.bgColor));
    });
    document.getElementById('customBgColor').addEventListener('change', (e) => applyBgColor(e.target.value));

    // Modals
    function hideModals() {
        document.getElementById('cheatsheetModal').classList.add('hidden');
        document.getElementById('settingsModal').classList.add('hidden');
    }
    document.getElementById('closeCheatsheetBtn').addEventListener('click', hideModals);
    document.getElementById('closeSettingsBtn').addEventListener('click', hideModals);
    document.getElementById('cheatsheetModal').addEventListener('click', (e) => {
        if (e.target === e.currentTarget) hideModals();
    });
    document.getElementById('settingsModal').addEventListener('click', (e) => {
        if (e.target === e.currentTarget) hideModals();
    });

    // Settings controls
    document.getElementById('settingRecentLimit').addEventListener('input', (e) => {
        const v = Number(e.target.value);
        document.getElementById('settingRecentLimitVal').textContent = String(v);
        saveSettingsPatch({ recentLimit: v });
    });
    document.getElementById('settingSplitRatio').addEventListener('input', (e) => {
        const v = Number(e.target.value);
        setSplitRatio(v);
        saveSettingsPatch({ splitRatio: v });
    });
    document.getElementById('settingUndoLimit').addEventListener('change', (e) => {
        const v = Math.max(10, Math.min(1000, Number(e.target.value) || 100));
        e.target.value = String(v);
        saveSettingsPatch({ undoLimit: v });
    });
    document.getElementById('settingZoom').addEventListener('input', (e) => {
        const v = Number(e.target.value);
        applyZoom(v);
        saveSettingsPatch({ zoomPct: v });
    });
    document.getElementById('settingAutosave').addEventListener('change', (e) => {
        saveSettingsPatch({ autosave: !!e.target.checked });
    });
    document.getElementById('settingSpellcheck').addEventListener('change', (e) => {
        applySpellcheck(!!e.target.checked);
        saveSettingsPatch({ spellcheck: !!e.target.checked });
    });
    document.getElementById('setDefaultAppBtn').addEventListener('click', () => {
        postToHost({ type: 'set_default_app' });
    });

    // Right-click Context Menu (Cut, Copy, Paste, Select All; Shift+Right-Click opens native menu for spellcheck)
    function showContextMenu(e, target) {
        if (e.shiftKey) return;
        e.preventDefault();
        closeAllDropdowns();
        contextTarget = target;
        const menuW = 175;
        const menuH = 140;
        const x = Math.min(e.clientX, window.innerWidth - menuW - 8);
        const y = Math.min(e.clientY, window.innerHeight - menuH - 8);
        contextMenuEl.style.left = `${x}px`;
        contextMenuEl.style.top = `${y}px`;
        contextMenuEl.classList.remove('hidden');
    }

    editor.addEventListener('contextmenu', (e) => showContextMenu(e, editor));
    preview.addEventListener('contextmenu', (e) => showContextMenu(e, preview));

    function insertTextAtActiveTarget(str) {
        if (contextTarget === preview) {
            preview.focus();
            document.execCommand('insertText', false, str);
            return;
        }
        editor.focus();
        const start = editor.selectionStart;
        const end = editor.selectionEnd;
        const val = editor.value;
        editor.value = val.slice(0, start) + str + val.slice(end);
        editor.setSelectionRange(start + str.length, start + str.length);
        onEditorModified(true);
    }

    document.getElementById('ctxCut').addEventListener('click', () => {
        closeAllDropdowns();
        if (contextTarget === editor) {
            const start = editor.selectionStart;
            const end = editor.selectionEnd;
            const sel = editor.value.slice(start, end);
            if (sel) {
                postToHost({ type: 'copy_text', text: sel });
                editor.value = editor.value.slice(0, start) + editor.value.slice(end);
                editor.setSelectionRange(start, start);
                onEditorModified(true);
            }
        } else {
            const sel = window.getSelection().toString();
            if (sel) {
                postToHost({ type: 'copy_text', text: sel });
                document.execCommand('delete');
            }
        }
    });

    document.getElementById('ctxCopy').addEventListener('click', () => {
        closeAllDropdowns();
        if (contextTarget === editor) {
            const sel = editor.value.slice(editor.selectionStart, editor.selectionEnd);
            if (sel) postToHost({ type: 'copy_text', text: sel });
        } else {
            const sel = window.getSelection().toString();
            if (sel) postToHost({ type: 'copy_text', text: sel });
        }
    });

    document.getElementById('ctxPaste').addEventListener('click', () => {
        closeAllDropdowns();
        postToHost({ type: 'paste_text' });
    });

    document.getElementById('ctxSelectAll').addEventListener('click', () => {
        closeAllDropdowns();
        if (contextTarget === editor) {
            editor.focus();
            editor.select();
            checkSelection();
        } else {
            preview.focus();
            const range = document.createRange();
            range.selectNodeContents(preview);
            const sel = window.getSelection();
            sel.removeAllRanges();
            sel.addRange(range);
            checkSelection();
        }
    });

    // Global keyboard shortcuts
    window.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') {
            if (!recentFilesSubmenuEl.classList.contains('hidden')) {
                closeRecentSubmenu();
                menuRecentBtnEl.focus();
                return;
            }
            const fileWasOpen = !fileDropdownEl.classList.contains('hidden');
            closeAllDropdowns();
            hideModals();
            if (fileWasOpen) logoMenuBtnEl.focus();
            return;
        }
        if (e.ctrlKey || e.metaKey) {
            const k = e.key.toLowerCase();
            if (k === 's' && e.shiftKey) {
                e.preventDefault();
                fileSaveAs();
            } else if (k === 's') {
                e.preventDefault();
                fileSave();
            } else if (k === 'o') {
                e.preventDefault();
                fileOpen();
            } else if (k === 'n') {
                e.preventDefault();
                fileNew();
            } else if (document.activeElement === editor) {
                if (k === 'b') {
                    e.preventDefault();
                    insertFormat('**', '**');
                } else if (k === 'i') {
                    e.preventDefault();
                    insertFormat('*', '*');
                } else if (k === 'z' && e.shiftKey) {
                    e.preventDefault();
                    performRedo();
                } else if (k === 'z') {
                    e.preventDefault();
                    performUndo();
                } else if (k === 'y') {
                    e.preventDefault();
                    performRedo();
                }
            }
        }
    });

    // Resizer drag logic
    let isResizing = false;
    resizer.addEventListener('mousedown', (e) => {
        e.preventDefault();
        isResizing = true;
        resizer.classList.add('is-dragging');
        document.body.style.cursor = 'col-resize';
    });

    document.addEventListener('mousemove', (e) => {
        if (!isResizing) return;
        const rect = mainContainer.getBoundingClientRect();
        const total = rect.width - resizer.offsetWidth;
        if (total <= 0) return;
        let leftW = e.clientX - rect.left - resizer.offsetWidth / 2;
        leftW = Math.max(120, Math.min(total - 120, leftW));
        setSplitRatio((leftW / total) * 100);
    });

    document.addEventListener('mouseup', () => {
        if (isResizing) {
            isResizing = false;
            resizer.classList.remove('is-dragging');
            document.body.style.cursor = '';
            saveSettingsPatch({ splitRatio: settings.splitRatio });
        }
    });

    // Drag and Drop Markdown files
    document.addEventListener('dragover', (e) => {
        e.preventDefault();
        e.stopPropagation();
        e.dataTransfer.dropEffect = 'copy';
        document.body.classList.add('drag-over');
    });

    document.addEventListener('dragleave', (e) => {
        e.preventDefault();
        if (!e.relatedTarget || !document.body.contains(e.relatedTarget)) {
            document.body.classList.remove('drag-over');
        }
    });

    document.addEventListener('drop', (e) => {
        e.preventDefault();
        e.stopPropagation();
        document.body.classList.remove('drag-over');
        const files = e.dataTransfer.files;
        if (!files || !files.length) return;
        const file = files[0];
        if (!/\.(md|txt|markdown)$/i.test(file.name)) {
            showToast('Please drop a Markdown (.md, .txt) file.', true);
            return;
        }
        const reader = new FileReader();
        reader.onload = (ev) => {
            loadDocument(file.name, String(ev.target.result || ''), false);
            setDirty(true);
        };
        reader.readAsText(file);
    });

    // Initial render & notify Rust backend
    updateScrollSyncUI();
    updateStats();
    updatePreview();
    postToHost({ type: 'ready' });
})();
