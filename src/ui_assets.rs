//! Self-contained HTML/CSS/SVG/JS UI builder for MarkOne.
//! Embeds all 24 SVG assets from `../assets/`, stylesheets, and client script at compile time.

const UI_CSS: &str = include_str!("ui_styles.css");
const UI_JS: &str = include_str!("ui_script.js");

const SVG_LOGO: &str = include_str!("../assets/MarkOne_logo_wht.svg");
const SVG_HEADING: &str = include_str!("../assets/heading.svg");
const SVG_BOLD: &str = include_str!("../assets/Bold_icon.svg");
const SVG_ITALICS: &str = include_str!("../assets/Italics_icon.svg");
const SVG_STRIKE: &str = include_str!("../assets/Strikethrough_icon.svg");
const SVG_ORDERED: &str = include_str!("../assets/ordered-list_icon.svg");
const SVG_UNORDERED: &str = include_str!("../assets/unordered-list_icon.svg");
const SVG_CHECKLIST: &str = include_str!("../assets/checklist_icon.svg");
const SVG_QUOTE: &str = include_str!("../assets/quote_icon.svg");
const SVG_CODEBLOCK: &str = include_str!("../assets/codeblock_icon.svg");
const SVG_INLINE_CODE: &str = include_str!("../assets/inline-code_icon.svg");
const SVG_LINK: &str = include_str!("../assets/add-link_icon.svg");
const SVG_IMAGE: &str = include_str!("../assets/add-image_icon.svg");
const SVG_TEXT_COLOR: &str = include_str!("../assets/text-color_icon.svg");
const SVG_HIGHLIGHT: &str = include_str!("../assets/Highlight-color_icon.svg");
const SVG_BG_COLOR: &str = include_str!("../assets/Background-color_icon.svg");
const SVG_UNDO: &str = include_str!("../assets/undo_icon.svg");
const SVG_REDO: &str = include_str!("../assets/redo_icon.svg");
const SVG_CENTER: &str = include_str!("../assets/split-panels_icon.svg");
const SVG_SCROLL_SYNCED: &str = include_str!("../assets/Scrolling_synced.svg");
const SVG_SCROLL_NOT_SYNCED: &str = include_str!("../assets/Scrolling_Not_synced.svg");
const SVG_VIEW_CODE: &str = include_str!("../assets/view-code_icon.svg");
const SVG_COPY: &str = include_str!("../assets/copy_icon.svg");
const SVG_CHEATSHEET: &str = include_str!("../assets/markdown-cheat-sheet_icon.svg");
const SVG_THEME: &str = include_str!("../assets/theme_icon.svg");
const SVG_SETTINGS: &str = include_str!("../assets/settings_icon.svg");

const SVG_TABLE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 24"><rect x="2" y="2" width="24" height="20" rx="2.5" ry="2.5" fill="none" stroke="currentColor" stroke-width="2.4"/><line x1="2" y1="8.5" x2="26" y2="8.5" stroke="currentColor" stroke-width="2.2"/><line x1="2" y1="15" x2="26" y2="15" stroke="currentColor" stroke-width="1.8"/><line x1="10.5" y1="8.5" x2="10.5" y2="22" stroke="currentColor" stroke-width="1.8"/><line x1="18.5" y1="8.5" x2="18.5" y2="22" stroke="currentColor" stroke-width="1.8"/></svg>"#;

fn strip_xml_header(svg: &str) -> String {
    let trimmed = svg.trim();
    if let Some(rest) = trimmed.strip_prefix("<?xml") {
        if let Some(end) = rest.find("?>") {
            return rest[end + 2..].trim().to_string();
        }
    }
    trimmed.to_string()
}

fn prepare_icon(svg: &str) -> String {
    strip_xml_header(svg)
        .replace(r#"id="Layer_2" data-name="Layer 2" "#, "")
        .replace("fill: #fff", "fill: currentColor")
        .replace("stroke: #fff", "stroke: currentColor")
}

fn prepare_logo(svg: &str) -> String {
    strip_xml_header(svg).replace(r#"id="Layer_2" data-name="Layer 2" "#, "")
}

fn prepare_gradient_icon(svg: &str, prefix: &str) -> String {
    strip_xml_header(svg)
        .replace(r#"id="Layer_3" data-name="Layer 3" "#, "")
        .replace(r#"id="linear-gradient"#, &format!(r#"id="{prefix}-lg"#))
        .replace("#linear-gradient", &format!("#{prefix}-lg"))
}

fn prepare_color_icon(svg: &str, bar_fill_needle: &str, bar_id: &str) -> String {
    let mut s = prepare_icon(svg);
    if let Some(idx) = s.find(bar_fill_needle) {
        if let Some(path_start) = s[..idx].rfind("<path ") {
            s.insert_str(path_start + 6, &format!("id=\"{bar_id}\" "));
        }
    }
    s
}

pub fn build_ui_html() -> String {
    let logo = prepare_logo(SVG_LOGO);
    let heading = prepare_icon(SVG_HEADING);
    let bold = prepare_icon(SVG_BOLD);
    let italics = prepare_icon(SVG_ITALICS);
    let strike = prepare_icon(SVG_STRIKE);
    let ordered = prepare_icon(SVG_ORDERED);
    let unordered = prepare_icon(SVG_UNORDERED);
    let checklist = prepare_icon(SVG_CHECKLIST);
    let quote = prepare_icon(SVG_QUOTE);
    let codeblock = prepare_icon(SVG_CODEBLOCK);
    let inline_code = prepare_icon(SVG_INLINE_CODE);
    let link = prepare_icon(SVG_LINK);
    let image = prepare_icon(SVG_IMAGE);
    let text_color = prepare_color_icon(SVG_TEXT_COLOR, "#c1272d", "textColorBar");
    let highlight_color = prepare_color_icon(SVG_HIGHLIGHT, "#fbb03b", "highlightColorBar");
    let bg_color = prepare_color_icon(SVG_BG_COLOR, "fill: blue", "bgColorBar");
    let undo = prepare_icon(SVG_UNDO);
    let redo = prepare_icon(SVG_REDO);
    let center = prepare_icon(SVG_CENTER);
    let scroll_synced = prepare_gradient_icon(SVG_SCROLL_SYNCED, "ss");
    let scroll_not_synced = prepare_gradient_icon(SVG_SCROLL_NOT_SYNCED, "sns");
    let view_code = prepare_icon(SVG_VIEW_CODE);
    let copy = prepare_icon(SVG_COPY);
    let cheatsheet = prepare_icon(SVG_CHEATSHEET);
    let theme = prepare_icon(SVG_THEME);
    let settings = prepare_icon(SVG_SETTINGS);

    format!(
        r###"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>MarkOne</title>
<style>{UI_CSS}</style>
</head>
<body class="dark">
<div class="app-shell">
  <div class="toolbar">
    <!-- MarkOne Logo (File Menu Trigger) -->
    <div class="dropdown-wrap">
      <button id="logoMenuBtn" type="button" class="logo-btn" title="File Menu" aria-haspopup="menu" aria-expanded="false" aria-controls="fileDropdown">{logo}</button>
      <div id="fileDropdown" class="dropdown-menu hidden" role="menu" aria-labelledby="logoMenuBtn">
        <div class="dropdown-header">File</div>
        <button id="menuNewBtn" type="button" class="dropdown-item" role="menuitem">New <span class="shortcut" aria-hidden="true">Ctrl+N</span></button>
        <button id="menuOpenBtn" type="button" class="dropdown-item" role="menuitem">Open <span class="shortcut" aria-hidden="true">Ctrl+O</span></button>
        <div id="recentSubmenuWrap" class="submenu-wrap">
          <button id="menuRecentBtn" type="button" class="dropdown-item submenu-trigger" role="menuitem" aria-haspopup="menu" aria-expanded="false" aria-controls="recentFilesSubmenu">
            <span>Recent Files</span>
            <span class="submenu-arrow" aria-hidden="true">&#8250;</span>
          </button>
          <div id="recentFilesSubmenu" class="dropdown-menu submenu-panel hidden" role="menu" aria-labelledby="menuRecentBtn">
            <div id="recentFilesList" class="recent-list"></div>
          </div>
        </div>
        <div class="dropdown-divider" role="separator" aria-hidden="true"></div>
        <button id="menuSaveBtn" type="button" class="dropdown-item" role="menuitem">Save <span class="shortcut" aria-hidden="true">Ctrl+S</span></button>
        <button id="menuSaveAsBtn" type="button" class="dropdown-item" role="menuitem">Save As... <span class="shortcut" aria-hidden="true">Ctrl+Shift+S</span></button>
        <div class="dropdown-divider" role="separator" aria-hidden="true"></div>
        <button id="menuExportPdfBtn" type="button" class="dropdown-item" role="menuitem">Export PDF</button>
        <button id="menuExportTxtBtn" type="button" class="dropdown-item" role="menuitem">Export Text</button>
        <button id="menuExportHtmlBtn" type="button" class="dropdown-item" role="menuitem">Export HTML</button>
        <div class="dropdown-divider" role="separator" aria-hidden="true"></div>
        <button id="menuNewWindowBtn" type="button" class="dropdown-item" role="menuitem">New Window</button>
        <div class="dropdown-divider" role="separator" aria-hidden="true"></div>
        <div class="dropdown-header">Credits &amp; License</div>
        <div class="credits-box">Copyright &copy; Josh McCann.<br>Free for open source and non-commercial use.</div>
      </div>
    </div>

    <div id="currentFileName" class="file-name-badge">Untitled.md</div>

    <!-- Headings Dropdown -->
    <div class="dropdown-wrap">
      <button id="headingBtn" class="tool-btn" title="Headings">{heading}</button>
      <div id="headingDropdown" class="dropdown-menu heading-menu hidden">
        <button class="dropdown-item h1-opt" data-heading="1">Heading 1</button>
        <button class="dropdown-item h2-opt" data-heading="2">Heading 2</button>
        <button class="dropdown-item h3-opt" data-heading="3">Heading 3</button>
        <button class="dropdown-item h4-opt" data-heading="4">Heading 4</button>
        <button class="dropdown-item h5-opt" data-heading="5">Heading 5</button>
        <button class="dropdown-item h6-opt" data-heading="6">Heading 6</button>
      </div>
    </div>

    <div class="separator"></div>

    <button id="boldBtn" class="tool-btn" title="Bold (Ctrl+B)">{bold}</button>
    <button id="italicBtn" class="tool-btn" title="Italic (Ctrl+I)">{italics}</button>
    <button id="strikeBtn" class="tool-btn" title="Strikethrough">{strike}</button>

    <div class="separator"></div>

    <button id="olBtn" class="tool-btn" title="Ordered List">{ordered}</button>
    <button id="ulBtn" class="tool-btn" title="Unordered List">{unordered}</button>
    <button id="checkBtn" class="tool-btn" title="Checklist">{checklist}</button>

    <div class="separator"></div>

    <button id="quoteBtn" class="tool-btn" title="Quote">{quote}</button>
    <button id="codeBlockBtn" class="tool-btn" title="Code Block">{codeblock}</button>
    <button id="inlineCodeBtn" class="tool-btn" title="Inline Code">{inline_code}</button>

    <div class="separator"></div>

    <button id="linkBtn" class="tool-btn" title="Add Link">{link}</button>
    <button id="imageBtn" class="tool-btn" title="Add Image">{image}</button>
    <button id="tableBtn" class="tool-btn" title="Add Table">{SVG_TABLE}</button>

    <div class="separator"></div>

    <!-- Text Color -->
    <div class="dropdown-wrap">
      <button id="textColorBtn" class="tool-btn tool-btn-tall" title="Text Color">{text_color}</button>
      <div id="textColorDropdown" class="color-picker-dropdown hidden">
        <div class="color-grid">
          <button class="color-swatch" data-text-color="#ef4444" style="background:#ef4444"></button>
          <button class="color-swatch" data-text-color="#f97316" style="background:#f97316"></button>
          <button class="color-swatch" data-text-color="#eab308" style="background:#eab308"></button>
          <button class="color-swatch" data-text-color="#22c55e" style="background:#22c55e"></button>
          <button class="color-swatch" data-text-color="#3b82f6" style="background:#3b82f6"></button>
          <button class="color-swatch" data-text-color="#8b5cf6" style="background:#8b5cf6"></button>
          <button class="color-swatch" data-text-color="#ec4899" style="background:#ec4899"></button>
          <button class="color-swatch" data-text-color="#6b7280" style="background:#6b7280"></button>
          <button class="color-swatch" data-text-color="#000000" style="background:#000000"></button>
          <button class="color-swatch" data-text-color="#ffffff" style="background:#ffffff"></button>
          <button class="color-swatch" data-text-color="#06b6d4" style="background:#06b6d4"></button>
          <button class="color-swatch" data-text-color="#84cc16" style="background:#84cc16"></button>
        </div>
        <div class="custom-color-row"><span>Custom:</span><input id="customTextColor" type="color" value="#ef4444"></div>
      </div>
    </div>

    <!-- Highlight Color -->
    <div class="dropdown-wrap">
      <button id="highlightColorBtn" class="tool-btn tool-btn-tall" title="Highlight Color">{highlight_color}</button>
      <div id="highlightColorDropdown" class="color-picker-dropdown hidden">
        <div class="color-grid">
          <button class="color-swatch" data-highlight-color="#fef08a" style="background:#fef08a"></button>
          <button class="color-swatch" data-highlight-color="#bbf7d0" style="background:#bbf7d0"></button>
          <button class="color-swatch" data-highlight-color="#bfdbfe" style="background:#bfdbfe"></button>
          <button class="color-swatch" data-highlight-color="#fecaca" style="background:#fecaca"></button>
          <button class="color-swatch" data-highlight-color="#e9d5ff" style="background:#e9d5ff"></button>
          <button class="color-swatch" data-highlight-color="#fed7aa" style="background:#fed7aa"></button>
          <button class="color-swatch" data-highlight-color="#fbcfe8" style="background:#fbcfe8"></button>
          <button class="color-swatch" data-highlight-color="#a5f3fc" style="background:#a5f3fc"></button>
          <button class="color-swatch" data-highlight-color="#d1d5db" style="background:#d1d5db"></button>
          <button class="color-swatch" data-highlight-color="#fcd34d" style="background:#fcd34d"></button>
          <button class="color-swatch" data-highlight-color="#c4b5fd" style="background:#c4b5fd"></button>
          <button class="color-swatch" data-highlight-color="#99f6e4" style="background:#99f6e4"></button>
        </div>
        <div class="custom-color-row"><span>Custom:</span><input id="customHighlightColor" type="color" value="#fef08a"></div>
      </div>
    </div>

    <!-- Background Color -->
    <div class="dropdown-wrap">
      <button id="bgColorBtn" class="tool-btn tool-btn-tall" title="Background Color">{bg_color}</button>
      <div id="bgColorDropdown" class="color-picker-dropdown hidden">
        <div class="color-grid">
          <button class="color-swatch" data-bg-color="#fee2e2" style="background:#fee2e2"></button>
          <button class="color-swatch" data-bg-color="#ffedd5" style="background:#ffedd5"></button>
          <button class="color-swatch" data-bg-color="#fef9c3" style="background:#fef9c3"></button>
          <button class="color-swatch" data-bg-color="#dcfce7" style="background:#dcfce7"></button>
          <button class="color-swatch" data-bg-color="#dbeafe" style="background:#dbeafe"></button>
          <button class="color-swatch" data-bg-color="#ede9fe" style="background:#ede9fe"></button>
          <button class="color-swatch" data-bg-color="#fce7f3" style="background:#fce7f3"></button>
          <button class="color-swatch" data-bg-color="#f3f4f6" style="background:#f3f4f6"></button>
          <button class="color-swatch" data-bg-color="#e5e7eb" style="background:#e5e7eb"></button>
          <button class="color-swatch" data-bg-color="#cffafe" style="background:#cffafe"></button>
          <button class="color-swatch" data-bg-color="#ecfccb" style="background:#ecfccb"></button>
          <button class="color-swatch" data-bg-color="#ffffff" style="background:#ffffff"></button>
        </div>
        <div class="custom-color-row"><span>Custom:</span><input id="customBgColor" type="color" value="#dbeafe"></div>
      </div>
    </div>

    <div class="separator"></div>

    <button id="undoBtn" class="tool-btn" title="Undo (Ctrl+Z)">{undo}</button>
    <button id="redoBtn" class="tool-btn" title="Redo (Ctrl+Y)">{redo}</button>

    <div class="spacer"></div>

    <div class="right-group">
      <button id="scrollSyncBtn" class="tool-btn" title="Synced Scrolling: ON (Click to unsync)">
        <span id="scrollSyncedIcon">{scroll_synced}</span>
        <span id="scrollNotSyncedIcon" class="hidden">{scroll_not_synced}</span>
      </button>
      <button id="centerDividerBtn" class="tool-btn" title="Center Divider">{center}</button>
      <div class="separator"></div>
      <button id="sourceViewBtn" class="tool-btn tool-btn-wide" title="View Source HTML">{view_code}</button>
      <button id="copyBtn" class="tool-btn tool-btn-wide" title="Copy HTML">{copy}</button>
      <div class="separator"></div>
      <button id="cheatsheetBtn" class="tool-btn" title="Markdown Cheatsheet">{cheatsheet}</button>
      <button id="themeBtn" class="tool-btn" title="Toggle Theme">{theme}</button>
      <button id="settingsBtn" class="tool-btn" title="Settings">{settings}</button>
    </div>
  </div>

  <!-- Dual Panes -->
  <div id="mainContainer" class="main-container">
    <div id="editorContainer" class="pane-container" style="flex: 0 1 50%;">
      <div class="pane-header">MarkOne Markdown</div>
      <textarea id="editor" class="editor-textarea" spellcheck="true" placeholder="Start writing your markdown here..."></textarea>
    </div>

    <div id="resizer" class="resizer" title="Drag to resize panels">
      <div class="resizer-bar"></div>
    </div>

    <div id="previewContainer" class="pane-container" style="flex: 0 1 50%;">
      <div class="pane-header"><span>MarkOne Preview</span></div>
      <div id="preview" class="preview-pane" contenteditable="true" spellcheck="true"></div>
      <pre id="sourceView" class="source-code-view hidden"></pre>
    </div>
  </div>

  <!-- Footer Stats -->
  <div class="footer-stats">
    <span><strong>Paragraphs:</strong> <span id="paragraphCount">0</span></span>
    <span><strong>Sentences:</strong> <span id="sentenceCount">0</span></span>
    <span><strong>Words:</strong> <span id="wordCount">0</span></span>
    <span><strong>Characters (with spaces):</strong> <span id="charCountSpaces">0</span></span>
    <span><strong>Characters (no spaces):</strong> <span id="charCountNoSpaces">0</span></span>
    <span id="selectionStats" class="selection-stats"></span>
  </div>
</div>

<!-- Settings Modal -->
<div id="settingsModal" class="modal-bg hidden">
  <div class="modal-content modal-sm">
    <div class="modal-header">
      <h2>Settings</h2>
      <button id="closeSettingsBtn" class="modal-close" title="Close">&times;</button>
    </div>
    <div class="modal-body">
      <div class="setting-row">
        <label class="setting-label" for="settingRecentLimit">
          <span>Open Recent Files Shown (0&ndash;15)</span>
          <span id="settingRecentLimitVal">5</span>
        </label>
        <input id="settingRecentLimit" type="range" min="0" max="15" value="5">
      </div>

      <div class="setting-row">
        <label class="setting-label" for="settingSplitRatio">
          <span>Editor / Preview Split Proportion</span>
          <span id="settingSplitRatioVal">50%</span>
        </label>
        <input id="settingSplitRatio" type="range" min="20" max="80" value="50">
      </div>

      <div class="setting-row-inline">
        <div>
          <div class="setting-label">Undo History Limit</div>
          <div class="setting-desc">Number of undo states to record (10&ndash;1000)</div>
        </div>
        <input id="settingUndoLimit" class="setting-input-num" type="number" min="10" max="1000" value="100">
      </div>

      <div class="setting-row">
        <label class="setting-label" for="settingZoom">
          <span>Zoom Level (50%&ndash;300%)</span>
          <span id="settingZoomVal">100%</span>
        </label>
        <input id="settingZoom" type="range" min="50" max="300" step="10" value="100">
      </div>

      <div class="setting-row-inline">
        <div>
          <div class="setting-label">Autosave</div>
          <div class="setting-desc">Automatically save changes to open files</div>
        </div>
        <input id="settingAutosave" type="checkbox">
      </div>

      <div class="setting-row-inline">
        <div>
          <div class="setting-label">Spellcheck</div>
          <div class="setting-desc">Highlight spelling errors in editor &amp; preview</div>
        </div>
        <input id="settingSpellcheck" type="checkbox" checked>
      </div>

      <div class="setting-row" style="border-bottom:none;padding-bottom:0;">
        <div class="setting-label">Default App</div>
        <div class="setting-desc">Set MarkOne as the default editor for .md files.</div>
        <button id="setDefaultAppBtn" class="primary-btn">Set as Default Markdown App</button>
      </div>
    </div>
  </div>
</div>

<!-- Cheatsheet Modal -->
<div id="cheatsheetModal" class="modal-bg hidden">
  <div class="modal-content modal-lg">
    <div class="modal-header">
      <h2>Markdown Cheatsheet</h2>
      <button id="closeCheatsheetBtn" class="modal-close" title="Close">&times;</button>
    </div>
    <div class="modal-body">
      <div class="cheatsheet-item"><code># Heading 1</code><span>Heading 1</span></div>
      <div class="cheatsheet-item"><code>## Heading 2</code><span>Heading 2</span></div>
      <div class="cheatsheet-item"><code>**bold**</code><strong>bold</strong></div>
      <div class="cheatsheet-item"><code>*italic*</code><em>italic</em></div>
      <div class="cheatsheet-item"><code>~~strikethrough~~</code><del>strikethrough</del></div>
      <div class="cheatsheet-item"><code>`inline code`</code><code>inline code</code></div>
      <div class="cheatsheet-item"><code>```code block```</code><span>Code block</span></div>
      <div class="cheatsheet-item"><code>[link](url)</code><span style="text-decoration:underline;">link</span></div>
      <div class="cheatsheet-item"><code>![alt](image-url)</code><span>Image</span></div>
      <div class="cheatsheet-item"><code>&gt; quote</code><span>Blockquote</span></div>
      <div class="cheatsheet-item"><code>- item</code><span>Unordered list</span></div>
      <div class="cheatsheet-item"><code>1. item</code><span>Ordered list</span></div>
      <div class="cheatsheet-item"><code>- [ ] task</code><span>Checklist</span></div>
      <div class="cheatsheet-item"><code>| Col | Col |</code><span>Table</span></div>
      <div class="cheatsheet-item"><code>---</code><span>Horizontal rule</span></div>
      <div class="cheatsheet-item"><code>&lt;span style="color:red"&gt;text&lt;/span&gt;</code><span style="color:red;">Colored text</span></div>
      <div class="cheatsheet-item"><code>&lt;mark style="background:yellow"&gt;text&lt;/mark&gt;</code><mark style="background:yellow;">Highlighted</mark></div>
    </div>
  </div>
</div>

<!-- Right-Click Context Menu -->
<div id="contextMenu" class="context-menu hidden">
  <button id="ctxCut" class="dropdown-item">Cut <span class="shortcut">Ctrl+X</span></button>
  <button id="ctxCopy" class="dropdown-item">Copy <span class="shortcut">Ctrl+C</span></button>
  <button id="ctxPaste" class="dropdown-item">Paste <span class="shortcut">Ctrl+V</span></button>
  <div class="dropdown-divider"></div>
  <button id="ctxSelectAll" class="dropdown-item">Select All <span class="shortcut">Ctrl+A</span></button>
</div>

<div id="save-toast" class="toast"></div>

<script>{UI_JS}</script>
</body>
</html>
"###
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_self_contained_html_with_all_icons_and_no_external_scripts() {
        let html = build_ui_html();
        assert!(!html.contains("tailwind.min.js"));
        assert!(!html.contains("marked.min.js"));
        assert!(!html.contains("html2pdf.bundle.min.js"));
        assert!(!html.contains("fontawesome"));
        assert!(!html.contains("Layer_2"));
        assert!(!html.contains("Layer_3"));
        assert!(html.contains(r#"id="scrollSyncBtn""#));
        assert!(html.contains(r#"id="scrollSyncedIcon""#));
        assert!(html.contains(r#"id="scrollNotSyncedIcon""#));
        assert!(html.contains("ss-lg"));
        assert!(html.contains("sns-lg"));
        assert!(html.contains(r#"id="textColorBar""#));
        assert!(html.contains(r#"id="highlightColorBar""#));
        assert!(html.contains(r#"id="bgColorBar""#));
        assert!(html.contains(r#"id="editor""#));
        assert!(html.contains(r#"id="preview""#));
        assert!(html.contains(r#"id="settingsModal""#));
        assert!(html.contains(r#"id="cheatsheetModal""#));
        assert!(html.contains(r#"id="contextMenu""#));
        assert!(html.contains(r#"id="selectionStats""#));
        assert!(!html.contains("Unsaved changes will be lost"));
        assert!(!html.contains("Discard unsaved changes"));
    }

    #[test]
    fn file_menu_uses_recent_files_hover_submenu() {
        let html = build_ui_html();
        assert!(html.contains(r#"id="recentSubmenuWrap""#));
        assert!(html.contains(r#"id="menuRecentBtn""#));
        assert!(html.contains("Recent Files"));
        assert!(html.contains(r#"id="recentFilesSubmenu""#));
        assert!(html.contains(r#"id="recentFilesList""#));
        assert!(!html.contains(r#"<div class="dropdown-header">Open Recent</div>"#));
    }
}
