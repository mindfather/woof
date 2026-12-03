function staticBundle() {
  return typeof window === 'undefined'
    ? undefined
    : window.__WOOF_STATIC_BUNDLE__;
}

export function isStaticBundle() {
  return Boolean(staticBundle());
}

export async function fetchPartition() {
  const bundle = staticBundle();
  if (bundle) {
    return bundle;
  }
  const res = await fetch('/api/v1/partition.json');
  if (!res.ok) throw new Error(await readError(res));
  return res.json();
}

export async function fetchFocus(id, frame = '') {
  const bundle = staticBundle();
  if (bundle) {
    return staticFocus(bundle, id);
  }
  const params = new URLSearchParams({ id });
  if (frame) params.set('frame', frame);
  const res = await fetch(`/api/v1/focus.json?${params.toString()}`);
  if (!res.ok) throw new Error(await readError(res));
  return res.json();
}

export async function fetchFocusMarkdown(id, frame = '') {
  const bundle = staticBundle();
  if (bundle) {
    return staticFocus(bundle, id).markdown;
  }
  const params = new URLSearchParams({ id });
  if (frame) params.set('frame', frame);
  const res = await fetch(`/api/v1/focus.md?${params.toString()}`);
  if (!res.ok) throw new Error(await readError(res));
  return res.text();
}

export async function postJson(endpoint, payload) {
  if (isStaticBundle()) {
    throw new Error(
      'The offline export is read-only. Start the workbench to add notes.',
    );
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

function staticFocus(bundle, id) {
  if (!Object.hasOwn(bundle.focus_views, id)) {
    throw new Error(`Record '${id}' is not present in this static export.`);
  }
  return bundle.focus_views[id];
}
