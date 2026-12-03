// Render a small Markdown subset. Only text can participate in a highlight.

function escapeHtml(text) {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function normalize(text) {
  return text.trim().replace(/\s+/g, ' ');
}

function inlineParts(text) {
  const parts = [];
  let start = 0;
  for (const match of text.matchAll(/`([^`]+)`|\*\*([^*]+)\*\*|\*([^*]+)\*/g)) {
    const end = match.index;
    if (end > start) parts.push({ text: text.slice(start, end) });
    const [, code, strong, emphasis] = match;
    parts.push({
      text: code ?? strong ?? emphasis,
      tag: code ? 'code' : strong ? 'strong' : 'em',
    });
    start = end + match[0].length;
  }
  if (start < text.length) parts.push({ text: text.slice(start) });
  return parts;
}

function blockLine(line) {
  const title = /^(#{1,3}) (.+)$/.exec(line);
  if (title) return { tag: `h${title[1].length}`, text: title[2] };
  const list = /^(\d+\.|[-*]) (.+)$/.exec(line);
  if (list) return { tag: list[1].length === 1 ? 'ul' : 'ol', text: list[2] };
  if (line.startsWith('> ')) return { tag: 'blockquote', text: line.slice(2) };
  return { tag: 'p', text: line };
}

function markdownBlocks(markdown) {
  const blocks = [];
  let block;
  for (const raw of markdown.split(/\r?\n/)) {
    const line = normalize(raw);
    if (!line) {
      block = undefined;
      continue;
    }
    const { tag, text } = blockLine(line);
    if (!block || tag !== block.tag || tag.startsWith('h')) {
      block = { tag, rows: [] };
      blocks.push(block);
    }
    block.rows.push(inlineParts(text));
  }
  return blocks;
}

/** @typedef {{ id: string, quote: string }} Excerpt */

function markTag(id, active) {
  const classes = active ? 'excerpt-mark is-active' : 'excerpt-mark';
  const attr = `data-woof-excerpt-anchor="${escapeHtml(id)}"`;
  return `<mark class="${classes}" ${attr} tabindex="0" role="button">`;
}

function highlightRanges(text, excerpts, activeId) {
  const ranges = [];
  for (const { id, quote } of excerpts) {
    const search = normalize(quote);
    if (!search) continue;
    for (
      let start = text.indexOf(search);
      start >= 0;
      start = text.indexOf(search, start + search.length)
    ) {
      ranges.push({ start, end: start + search.length, id });
    }
  }
  ranges.sort((a, b) => Number(b.id === activeId) - Number(a.id === activeId));
  return ranges;
}

function renderRow(row, offset, ranges, activeId) {
  let html = '';
  let markId;
  for (const { text, tag } of row) {
    const end = offset + text.length;
    const cuts = new Set([offset, end]);
    for (const range of ranges) {
      if (range.start > offset && range.start < end) cuts.add(range.start);
      if (range.end > offset && range.end < end) cuts.add(range.end);
    }
    const boundaries = [...cuts].sort((a, b) => a - b);
    for (let i = 0; i < boundaries.length - 1; i++) {
      const start = boundaries[i];
      const nextId = ranges.find((r) => r.start <= start && start < r.end)?.id;
      if (markId !== nextId) {
        if (markId !== undefined) html += '</mark>';
        if (nextId !== undefined) html += markTag(nextId, nextId === activeId);
        markId = nextId;
      }
      const fragment = escapeHtml(
        text.slice(start - offset, boundaries[i + 1] - offset),
      );
      html += tag ? `<${tag}>${fragment}</${tag}>` : fragment;
    }
    offset = end;
  }
  return markId === undefined ? html : `${html}</mark>`;
}

/**
 * @param {string} markdown
 * @param {Excerpt[]} excerpts
 * @param {string | null} activeId
 */
export function renderMarkdownWithExcerpts(
  markdown,
  excerpts = [],
  activeId = null,
) {
  if (!markdown) return '';
  const blocks = markdownBlocks(markdown);
  const textOf = (row) => row.map((part) => part.text).join('');
  const text = blocks.flatMap((block) => block.rows.map(textOf)).join(' ');
  const ranges = highlightRanges(text, excerpts, activeId);
  let offset = 0;
  return blocks
    .map(({ tag, rows }) => {
      const list = tag === 'ol' || tag === 'ul';
      const rendered = rows.map((row) => {
        const end = offset + textOf(row).length;
        const matching = ranges.filter((r) => r.start < end && r.end > offset);
        const html = renderRow(row, offset, matching, activeId);
        offset = end + 1;
        return list ? `<li>${html}</li>` : html;
      });
      const joiner = list ? '' : tag === 'blockquote' ? '<br>' : ' ';
      return `<${tag}>${rendered.join(joiner)}</${tag}>`;
    })
    .join('\n');
}
