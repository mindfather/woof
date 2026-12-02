// Minimal, XSS-safe Markdown renderer with exact excerpt highlight injection.

function escapeHtml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function renderInline(text) {
  let out = escapeHtml(text);
  out = out.replace(/`([^`]+)`/g, '<code>$1</code>');
  out = out.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  out = out.replace(/\*([^*]+)\*/g, '<em>$1</em>');
  return out;
}

export function renderMarkdownWithExcerpts(markdown, excerpts = [], activeExcerptId = null) {
  if (!markdown) return '';
  const lines = markdown.split(/\r?\n/);
  const blocks = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i].trim();
    if (!line) {
      i++;
      continue;
    }
    if (line.startsWith('### ')) {
      blocks.push(`<h3>${renderInline(line.slice(4))}</h3>`);
      i++;
    } else if (line.startsWith('## ')) {
      blocks.push(`<h2>${renderInline(line.slice(3))}</h2>`);
      i++;
    } else if (line.startsWith('# ')) {
      blocks.push(`<h1>${renderInline(line.slice(2))}</h1>`);
      i++;
    } else if (/^\d+\.\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(`<li>${renderInline(lines[i].trim().replace(/^\d+\.\s+/, ''))}</li>`);
        i++;
      }
      blocks.push(`<ol>${items.join('')}</ol>`);
    } else if (/^[-*]\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
        items.push(`<li>${renderInline(lines[i].trim().replace(/^[-*]\s+/, ''))}</li>`);
        i++;
      }
      blocks.push(`<ul>${items.join('')}</ul>`);
    } else if (line.startsWith('> ')) {
      const quoteLines = [];
      while (i < lines.length && lines[i].trim().startsWith('> ')) {
        quoteLines.push(renderInline(lines[i].trim().slice(2)));
        i++;
      }
      blocks.push(`<blockquote>${quoteLines.join('<br>')}</blockquote>`);
    } else {
      const para = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !lines[i].trim().startsWith('#') &&
        !lines[i].trim().startsWith('> ') &&
        !/^([-*]|\d+\.)\s+/.test(lines[i].trim())
      ) {
        para.push(renderInline(lines[i].trim()));
        i++;
      }
      blocks.push(`<p>${para.join(' ')}</p>`);
    }
  }

  let html = blocks.join('\n');

  // Inject clickable highlight marks for pinned excerpts, matching text even across <strong>/<em>.
  for (const ex of excerpts) {
    if (!ex.quote || ex.quote.length < 4) continue;
    const escapedQuote = escapeHtml(ex.quote);
    const activeCls = activeExcerptId === ex.id ? ' is-active' : '';
    const markOpen = `<mark class="excerpt-mark${activeCls}" data-woof-excerpt-anchor="${escapeHtml(ex.id)}" tabindex="0" role="button">`;
    const markClose = '</mark>';

    if (html.includes(escapedQuote)) {
      html = html.replace(escapedQuote, `${markOpen}${escapedQuote}${markClose}`);
      continue;
    }
    // Fallback: match across inline formatting tags like <strong>, <em>, <code> even before punctuation.
    const tokens = escapedQuote.match(/[A-Za-z0-9]+|[^\sA-Za-z0-9]+/g);
    if (tokens && tokens.length >= 2) {
      const tagOrSpace = '(?:\\s|<\\/?(?:strong|em|code)>)*';
      const pattern = tokens
        .map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
        .join(tagOrSpace);
      try {
        const re = new RegExp(pattern);
        html = html.replace(re, (m) => `${markOpen}${m}${markClose}`);
      } catch {
        // Ignore regex edge cases
      }
    }
  }

  return html;
}
