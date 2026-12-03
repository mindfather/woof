<script>
  import { onMount } from 'svelte';
  import {
    fetchFocus,
    fetchFocusMarkdown,
    fetchPartition,
    isStaticBundle,
    postJson,
  } from './lib/api.js';
  import { shortActor } from './lib/format.js';
  import { renderMarkdownWithExcerpts } from './lib/markdown.js';
  import LeftMargin from './components/LeftMargin.svelte';
  import RightMargin from './components/RightMargin.svelte';
  import BottomBand from './components/BottomBand.svelte';
  import FrictionModal from './components/FrictionModal.svelte';
  import NewOpModal from './components/NewOpModal.svelte';
  import PromoteModal from './components/PromoteModal.svelte';

  const staticMode = isStaticBundle();

  let partition = $state(null);
  let focus = $state(null);
  let focusId = $state('');
  let activeFrame = $state('');
  let currentActor = $state('actor:you');
  let hoveredExcerptId = $state(null);
  let pendingSelection = $state(null);

  let activeModal = $state(null);

  let showInspector = $state(false);
  let inspectorMarkdown = $state('');
  let toast = $state(null);

  function showToast(kind, text) {
    toast = { kind, text };
    if (kind === 'ok') {
      setTimeout(() => {
        if (toast?.text === text) toast = null;
      }, 4200);
    }
  }

  async function loadAll(nextFocusId = null) {
    try {
      const p = await fetchPartition();
      partition = p;
      const defaultArt = [...(p.artifacts || [])].sort(
        (a, b) => b.commentary_count - a.commentary_count,
      )[0]?.id;
      const chosen =
        nextFocusId || focusId || defaultArt || p.records?.[0]?.id || '';
      if (chosen) {
        await loadFocus(chosen, activeFrame);
      }
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function loadFocus(id, frame = activeFrame) {
    try {
      const f = await fetchFocus(id, frame);
      focus = f;
      focusId = id;
      pendingSelection = null;
      if (showInspector) {
        inspectorMarkdown = await fetchFocusMarkdown(id, frame);
      }
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function toggleInspector() {
    showInspector = !showInspector;
    if (showInspector && focusId) {
      try {
        inspectorMarkdown = await fetchFocusMarkdown(focusId, activeFrame);
      } catch (err) {
        inspectorMarkdown = `Failed to load Markdown brief: ${err.message}`;
      }
    }
  }

  function handleProseMouseUp() {
    if (staticMode || focus?.center?.record_type !== 'artifact') return;
    const sel = window.getSelection();
    const text = sel ? sel.toString().trim() : '';
    if (text.length >= 8 && text.length <= 800) {
      pendingSelection = {
        quote: text,
        targetId: focus.center.id,
        targetTitle: focus.center.title,
      };
    } else {
      pendingSelection = null;
    }
  }

  function handleProseClick(e) {
    const mark = e.target?.closest?.('[data-woof-excerpt-anchor]');
    if (!mark) return;
    const exId = mark.getAttribute('data-woof-excerpt-anchor');
    hoveredExcerptId = hoveredExcerptId === exId ? null : exId;
    const card = document.querySelector(
      `[data-woof-excerpt-card="${CSS.escape(exId)}"]`,
    );
    if (card) card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  }

  function handleProseKeyDown(e) {
    if (e.key === 'Enter' || e.key === ' ') {
      handleProseClick(e);
    }
  }

  async function submitNewArtifact(payload) {
    const res = await postJson('/api/v1/artifacts', payload);
    showToast('ok', `Added OP (${res.record_id}).`);
    await loadAll(res.record_id);
  }

  async function submitNote(payload) {
    const res = await postJson('/api/v1/notes', payload);
    pendingSelection = null;
    showToast('ok', `Posted note (${res.record_id}).`);
    await loadAll(focusId);
  }

  async function submitFriction(payload) {
    const res = await postJson('/api/v1/friction', payload);
    showToast('ok', `Posted reply (${res.record_id}).`);
    await loadAll(focusId);
  }

  async function sendChatMessage({ conversation_id, body, reply_to }) {
    try {
      await postJson('/api/v1/messages', {
        actor: currentActor,
        conversation_id,
        body,
        reply_to,
      });
      await loadAll(focusId);
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function editChatMessage(conversation_id, msg, body) {
    try {
      await postJson('/api/v1/messages/edit', {
        actor: currentActor,
        conversation_id,
        id: msg.id,
        expected_revision: msg.revision,
        body,
      });
      await loadAll(focusId);
      return true;
    } catch (err) {
      showToast('error', err.message || String(err));
      return false;
    }
  }

  async function removeChatMessage(conversation_id, msg) {
    try {
      await postJson('/api/v1/messages/remove', {
        actor: currentActor,
        conversation_id,
        id: msg.id,
        expected_revision: msg.revision,
      });
      showToast('ok', `Removed body of ${msg.id}.`);
      await loadAll(focusId);
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function submitPromote({ message_id, title, rationale }) {
    if (!focus) return;
    const rootArt = focus.breadcrumbs?.[0]?.id || focus.center.id;
    const res = await postJson('/api/v1/messages/promote', {
      actor: currentActor,
      conversation_id: focus.bottom_band.conversation.conversation_id,
      message_id,
      target_id: rootArt,
      title,
      rationale,
    });
    showToast('ok', `Saved shoutbox message as note (${res.record_id}).`);
    await loadAll(focusId);
  }

  async function copyMarkdownBrief() {
    try {
      const md = await fetchFocusMarkdown(focusId, activeFrame);
      await navigator.clipboard.writeText(md);
      showToast('ok', 'Copied Markdown brief to clipboard.');
    } catch (err) {
      showToast('error', err.message || 'Could not copy brief.');
    }
  }

  async function resetSeed() {
    if (!confirm('Reset the local JSONL log back to the sample posts?')) return;
    try {
      await postJson('/api/v1/reset-seed', {});
      activeFrame = '';
      focusId = '';
      showToast('ok', 'Partition reset to sample posts.');
      await loadAll();
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  onMount(() => {
    loadAll();
  });

  let renderedCenterHtml = $derived(
    focus?.center?.body_markdown
      ? renderMarkdownWithExcerpts(
          focus.center.body_markdown,
          focus.right_margin.excerpts,
          hoveredExcerptId,
        )
      : '',
  );

  const hasRevisions = $derived(
    focus?.center.superseded_by.length ||
      focus?.center.supersedes.length ||
      focus?.center.withdrawals.length,
  );
  const focusQuery = $derived(
    new URLSearchParams(
      activeFrame ? { id: focusId, frame: activeFrame } : { id: focusId },
    ).toString(),
  );
</script>

<header class="folio-bar" data-woof-zone="top-bar">
  <div class="folio-bar-group">
    <div class="brand">
      <span>woof</span>
      <span class="brand-sub">workbench</span>
    </div>

    {#if partition}
      <label>
        <span class="control-label">OP</span>
        <select
          class="folio-select"
          value={focus?.breadcrumbs?.[0]?.id || focusId}
          onchange={(e) => loadFocus(e.currentTarget.value, activeFrame)}
          aria-label="Select OP"
        >
          {#each partition.artifacts as art}
            <option value={art.id}>{art.title}</option>
          {/each}
        </select>
      </label>

      {#if !staticMode}
        <label>
          <span class="control-label">Goal</span>
          <select
            class="folio-select"
            value={activeFrame}
            onchange={(e) => {
              activeFrame = e.currentTarget.value;
              loadFocus(focusId, activeFrame);
            }}
            aria-label="Filter by goal"
          >
            <option value="">All goals</option>
            {#each partition.frames as fr}
              <option value={fr.id}>{fr.title}</option>
            {/each}
          </select>
        </label>
      {/if}
    {/if}

    {#if !staticMode}
      <button
        class="btn"
        type="button"
        onclick={() => (activeModal = { kind: 'new_op' })}
      >
        + New OP
      </button>
    {/if}
  </div>

  <div class="folio-bar-group">
    {#if staticMode}
      <span class="static-pill">Offline Snapshot</span>
    {:else if partition}
      <label title="Switch local authors to try editing or replying">
        <span class="control-label">As</span>
        <select
          class="folio-select"
          bind:value={currentActor}
          aria-label="Switch local test persona"
        >
          {#each partition.personas as p}
            <option value={p.id}>{p.label}</option>
          {/each}
        </select>
      </label>
    {/if}

    <button class="btn" type="button" onclick={toggleInspector}>
      {showInspector ? 'Hide Inspect' : 'Inspect'}
    </button>

    <button class="btn" type="button" onclick={copyMarkdownBrief}
      >Copy MD</button
    >

    {#if !staticMode}
      <a class="btn btn-link" href="/api/v1/export.html">Save HTML</a>
      <button
        class="btn-quiet"
        type="button"
        onclick={resetSeed}
        title="Reset local log to sample posts"
      >
        Reset
      </button>
    {/if}
  </div>
</header>

{#if toast}
  <div class="toast {toast.kind}" role="status">
    <span>{toast.text}</span>
    <button class="btn-quiet" type="button" onclick={() => (toast = null)}
      >Dismiss</button
    >
  </div>
{/if}

{#if showInspector && focus}
  <section class="inspector-panel" data-woof-zone="ai-inspector">
    <div class="inspector-box">
      <div>
        <div class="inspector-head">
          <strong>Markdown Brief</strong>
          {#if !staticMode}
            <span class="inspector-links">
              <a href={`/api/v1/focus.json?${focusQuery}`} target="_blank">
                focus.json
              </a>
              <a href={`/api/v1/focus.md?${focusQuery}`} target="_blank">
                focus.md
              </a>
              <a href="/api/v1/partition.json" target="_blank">partition.json</a
              >
              <a href="/api/v1/log.jsonl" target="_blank">log.jsonl</a>
            </span>
          {/if}
        </div>
        <pre>{inspectorMarkdown}</pre>
      </div>
      <div>
        <strong>Raw woof Record ({focus.raw_kernel.record_id})</strong>
        <pre>{JSON.stringify(focus.raw_kernel, null, 2)}</pre>
      </div>
    </div>
  </section>
{/if}

{#if focus}
  <main
    class="reading-page"
    data-woof-record={focus.center.id}
    data-woof-view="reading-page"
    data-woof-active-frame={activeFrame}
  >
    <LeftMargin
      margin={focus.left_margin}
      {activeFrame}
      {staticMode}
      onFocus={(id) => loadFocus(id)}
      onToggleFrame={(fid) => {
        activeFrame = activeFrame === fid ? '' : fid;
        loadFocus(focusId, activeFrame);
      }}
      onOpenFriction={(ctx) => (activeModal = { kind: 'friction', ...ctx })}
    />

    <section class="center-text" data-woof-zone="center-text" aria-label="OP">
      {#if focus.breadcrumbs.length > 1}
        <nav class="breadcrumbs" aria-label="Path">
          {#each focus.breadcrumbs as crumb, idx}
            {#if idx < focus.breadcrumbs.length - 1}
              <button
                class="crumb-btn"
                type="button"
                onclick={() => loadFocus(crumb.id)}
              >
                {crumb.label}
              </button>
              <span>&rsaquo;</span>
            {:else}
              <span class="crumb-current">{crumb.label}</span>
            {/if}
          {/each}
          <button
            class="btn-quiet push-right"
            type="button"
            onclick={() => loadFocus(focus.breadcrumbs[0].id)}
          >
            &larr; Back to OP
          </button>
        </nav>
      {/if}

      <div class="center-meta">
        <span class="role-chip">{focus.center.plain_role}</span>
        <span>by <strong>{shortActor(focus.center.author)}</strong></span>
        {#if focus.center.revision}
          <span>&middot; rev {focus.center.revision}</span>
        {/if}
        {#if focus.center.location}
          <span>&middot; {focus.center.location}</span>
        {/if}
        {#if focus.center.status}
          <span
            class="badge {focus.center.status === 'active'
              ? 'revision'
              : 'warn'}"
          >
            {focus.center.status}
          </span>
        {/if}
      </div>

      <h1 class="center-title">{focus.center.title}</h1>

      {#if focus.center.source_note}
        <p class="epistemic-note source-note">{focus.center.source_note}</p>
      {/if}

      {#if focus.center.body_markdown}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="center-prose"
          onmouseup={handleProseMouseUp}
          onclick={handleProseClick}
          onkeydown={handleProseKeyDown}
        >
          {@html renderedCenterHtml}
        </div>
      {/if}

      {#if focus.center.quote}
        <blockquote class="quote-snippet quote-featured">
          “{focus.center.quote}”
        </blockquote>
      {/if}

      {#if focus.center.rationale}
        <div class="center-prose">
          <p>{focus.center.rationale}</p>
        </div>
      {/if}

      {#if focus.center.diagnostics.length}
        <section class="section-block">
          <h2 class="section-kicker">Unresolved or invalid references</h2>
          <ul class="epistemic-note">
            {#each focus.center.diagnostics as diagnostic}
              <li>
                {diagnostic.field}: {diagnostic.target_record}
                {diagnostic.target_part ? `#${diagnostic.target_part}` : ''}
                ({diagnostic.resolution.replaceAll('_', ' ')})
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if hasRevisions}
        <div class="section-block revision-trail">
          <div class="section-kicker"><span>Revisions</span></div>
          {#each focus.center.supersedes as prev}
            <div class="badge revision badge-spread">
              <span>Updates earlier take: {prev.reason}</span>
              {#if prev.related_id}
                <button
                  class="btn-quiet"
                  type="button"
                  onclick={() => loadFocus(prev.related_id)}
                >
                  Older &rarr;
                </button>
              {/if}
            </div>
          {/each}
          {#each focus.center.superseded_by as next}
            <div class="badge warn badge-spread">
              <span>Updated later: {next.reason}</span>
              {#if next.related_id}
                <button
                  class="btn-quiet"
                  type="button"
                  onclick={() => loadFocus(next.related_id)}
                >
                  Newer &rarr;
                </button>
              {/if}
            </div>
          {/each}
          {#each focus.center.withdrawals as w}
            <div class="badge warn">Withdrawn: {w.reason}</div>
          {/each}
        </div>
      {/if}

      {#if pendingSelection}
        <div
          class="selection-bar"
          role="region"
          aria-label="Selected passage action"
        >
          <span class="selection-quote">“{pendingSelection.quote}”</span>
          <div class="row-actions">
            <button
              class="btn btn-light"
              type="button"
              onclick={() =>
                (activeModal = {
                  kind: 'friction',
                  targetId: pendingSelection.targetId,
                  targetTitle: pendingSelection.targetTitle,
                  quote: pendingSelection.quote,
                  defaultMode: 'note',
                })}
            >
              Quote &amp; reply
            </button>
            <button
              class="btn-quiet btn-dismiss-dark"
              type="button"
              onclick={() => (pendingSelection = null)}
            >
              &times;
            </button>
          </div>
        </div>
      {/if}

      <div class="center-footer">
        <span class="epistemic-note">
          {#if focus.center.record_type === 'artifact' && !staticMode}
            Highlight any text to quote it, or reply to the OP.
          {:else}
            Focused on a reply — its own sources, objections, and edits wrap
            around it.
          {/if}
        </span>
        {#if !staticMode}
          <button
            class="btn btn-primary"
            type="button"
            onclick={() =>
              (activeModal = {
                kind: 'friction',
                targetId: focus.center.id,
                targetTitle: focus.center.title,
                targetAuthor: focus.center.author,
                defaultMode: 'note',
              })}
          >
            + Add Note
          </button>
        {/if}
      </div>
    </section>

    <RightMargin
      margin={focus.right_margin}
      {staticMode}
      {currentActor}
      {hoveredExcerptId}
      onHoverExcerpt={(id) => (hoveredExcerptId = id)}
      onFocus={(id) => loadFocus(id)}
      onOpenFriction={(ctx) => (activeModal = { kind: 'friction', ...ctx })}
    />
  </main>

  {#key focus.bottom_band.conversation.conversation_id}
    <BottomBand
      band={focus.bottom_band}
      {staticMode}
      {currentActor}
      onSendMessage={sendChatMessage}
      onEditMessage={editChatMessage}
      onRemoveMessage={removeChatMessage}
      onOpenPromote={(message) => (activeModal = { kind: 'promote', message })}
    />
  {/key}
{:else}
  <div class="loading-shell">Loading…</div>
{/if}

{#if activeModal?.kind === 'friction' && partition}
  {#key activeModal}
    <FrictionModal
      context={activeModal}
      isReasoning={partition.records.find((r) => r.id === activeModal.targetId)
        ?.is_reasoning ?? false}
      {currentActor}
      records={partition.records}
      frames={partition.frames}
      {activeFrame}
      onClose={() => (activeModal = null)}
      onSubmitNote={submitNote}
      onSubmitFriction={submitFriction}
    />
  {/key}
{:else if activeModal?.kind === 'new_op'}
  <NewOpModal
    {currentActor}
    onClose={() => (activeModal = null)}
    onSubmit={submitNewArtifact}
  />
{:else if activeModal?.kind === 'promote'}
  {#key activeModal.message.id}
    <PromoteModal
      message={activeModal.message}
      {currentActor}
      onClose={() => (activeModal = null)}
      onSubmit={submitPromote}
    />
  {/key}
{/if}
