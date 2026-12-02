// Unified client for live localhost API and offline single-file static HTML bundles.

export function isStaticBundle() {
  return typeof window !== 'undefined' && Boolean(window.__WOOF_STATIC_BUNDLE__);
}

export async function fetchPartition() {
  if (isStaticBundle()) {
    return window.__WOOF_STATIC_BUNDLE__;
  }
  const res = await fetch('/api/v1/partition.json');
  if (!res.ok) throw new Error(await readError(res));
  return res.json();
}

export async function fetchFocus(id, frame = '') {
  if (isStaticBundle()) {
    const bundle = window.__WOOF_STATIC_BUNDLE__;
    const view = bundle.focus_views?.[id];
    if (!view) throw new Error(`Record '${id}' is not present in this static export.`);
    return view;
  }
  const params = new URLSearchParams({ id });
  if (frame) params.set('frame', frame);
  const res = await fetch(`/api/v1/focus.json?${params.toString()}`);
  if (!res.ok) throw new Error(await readError(res));
  return res.json();
}

export async function fetchFocusMarkdown(id, frame = '') {
  if (isStaticBundle()) {
    const view = await fetchFocus(id, frame);
    return synthesizeClientMarkdown(view);
  }
  const params = new URLSearchParams({ id });
  if (frame) params.set('frame', frame);
  const res = await fetch(`/api/v1/focus.md?${params.toString()}`);
  if (!res.ok) throw new Error(await readError(res));
  return res.text();
}

export async function postJson(endpoint, payload) {
  if (isStaticBundle()) {
    throw new Error('This is a read-only offline HTML export. Run woof-workbench locally to write new notes.');
  }
  const res = await fetch(endpoint, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) throw new Error(await readError(res));
  return res.json();
}

async function readError(res) {
  try {
    const data = await res.json();
    if (data?.error) return data.error;
  } catch {
    // ignore
  }
  return `Request failed (${res.status})`;
}

function synthesizeClientMarkdown(focus) {
  const lines = [
    `# ${focus.center.title} (\`${focus.center.id}\`)`,
    '',
    `- Role: ${focus.center.plain_role}`,
    `- Author/Submitter: \`${focus.center.author}\``,
    '',
  ];
  if (focus.center.body_markdown) {
    lines.push('## Center Text', '', focus.center.body_markdown, '');
  }
  if (focus.center.rationale) {
    lines.push('## Rationale', '', focus.center.rationale, '');
  }
  if (focus.left_margin.lineage.collapsed_origins.length) {
    lines.push('## Collapsed Upstream Origins', '');
    for (const g of focus.left_margin.lineage.collapsed_origins) {
      lines.push(`- **${g.origin_label}** (\`${g.origin_id}\`): ${g.note}`);
    }
    lines.push('');
  }
  if (focus.right_margin.objections.length) {
    lines.push('## Open Objections', '');
    for (const o of focus.right_margin.objections) {
      lines.push(`- [${o.plain_badge}] **${o.title}** (\`${o.author}\`): ${o.rationale}`);
    }
    lines.push('');
  }
  return lines.join('\n');
}
