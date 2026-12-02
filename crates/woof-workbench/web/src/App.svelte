<script>
  import { onMount } from 'svelte';
  import {
    fetchFocus,
    fetchFocusMarkdown,
    fetchPartition,
    isStaticBundle,
    postJson,
  } from './lib/api.js';
  import { renderMarkdownWithExcerpts } from './lib/markdown.js';
  import MarginCard from './components/MarginCard.svelte';
  import FrictionModal from './components/FrictionModal.svelte';

  const staticMode = isStaticBundle();

  let partition = $state(null);
  let focus = $state(null);
  let focusId = $state('');
  let activeFrame = $state('');
  let currentActor = $state('actor:you');
  let selectedCaseByReasoning = $state({});
  let hoveredExcerptId = $state(null);
  let hoveredRecordId = $state(null);

  // Selection-based excerpt anchoring
  let pendingSelection = $state(null);

  // Modals & drawers
  let frictionContext = $state(null);
  let showAddArtifact = $state(false);
  let showInspector = $state(false);
  let inspectorMarkdown = $state('');
  let showChatDrawer = $state(true);

  // Add-artifact form state
  let artTitle = $state('');
  let artBody = $state('');
  let artRevision = $state('local-v1');
  let artLocation = $state('');
  let artSourceNote = $state('');

  // Ephemeral chat state
  let chatInput = $state('');
  let chatReplyTo = $state(null);
  let promoteMsg = $state(null);
  let promoteTitle = $state('');
  let promoteRationale = $state('');

  // Feedback banner
  let toast = $state(null);

  function showToast(kind, text) {
    toast = { kind, text };
    if (kind === 'ok') {
      setTimeout(() => {
        if (toast?.text === text) toast = null;
      }, 4200);
    }
  }

  function shortActor(id) {
    return id?.includes(':') ? id.split(':')[1] : id;
  }

  async function loadAll(nextFocusId = null) {
    try {
      const p = await fetchPartition();
      partition = p;
      const defaultArt = [...(p.artifacts || [])]
        .sort((a, b) => b.commentary_count - a.commentary_count)[0]?.id;
      const chosen =
        nextFocusId ||
        focusId ||
        defaultArt ||
        p.records?.[0]?.id ||
        '';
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

  function handleProseKeyDown(e) {
    if (e.key === 'Enter' || e.key === ' ') {
      handleProseClick(e);
    }
  }

  function handleProseClick(e) {
    const mark = e.target?.closest?.('[data-woof-excerpt-anchor]');
    if (!mark) return;
    const exId = mark.getAttribute('data-woof-excerpt-anchor');
    hoveredExcerptId = hoveredExcerptId === exId ? null : exId;
    const card = document.querySelector(`[data-woof-excerpt-card="${exId}"]`);
    if (card) {
      card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
  }

  async function handleFileImport(e) {
    const file = e.target.files?.[0];
    if (!file) return;
    const content = await file.text();
    artBody = content;
    if (!artTitle.trim()) {
      const firstH1 = content.split(/\r?\n/).find((l) => l.trim().startsWith('#'));
      artTitle = firstH1
        ? firstH1.replace(/^#+\s*/, '').trim()
        : file.name.replace(/\.(md|markdown|txt)$/i, '');
    }
    if (!artLocation.trim()) {
      artLocation = `local://${file.name}`;
    }
    artSourceNote = `Imported locally from ${file.name}`;
  }

  async function submitNewArtifact(e) {
    e.preventDefault();
    try {
      const res = await postJson('/api/v1/artifacts', {
        actor: currentActor,
        title: artTitle,
        body_markdown: artBody,
        revision: artRevision,
        location: artLocation || null,
        source_note: artSourceNote || null,
      });
      showAddArtifact = false;
      artTitle = '';
      artBody = '';
      artLocation = '';
      artSourceNote = '';
      showToast('ok', `Added artifact (${res.record_id}) to the local partition.`);
      await loadAll(res.record_id);
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function submitNote(payload) {
    const res = await postJson('/api/v1/notes', payload);
    pendingSelection = null;
    showToast('ok', `Recorded note (${res.record_id}).`);
    await loadAll(focusId);
  }

  async function submitFriction(payload) {
    const res = await postJson('/api/v1/friction', payload);
    showToast('ok', `Recorded structured move (${res.record_id}).`);
    await loadAll(focusId);
  }

  async function sendChatMessage(e) {
    e.preventDefault();
    if (!chatInput.trim() || !focus) return;
    try {
      await postJson('/api/v1/messages', {
        actor: currentActor,
        conversation_id: focus.bottom_band.conversation.conversation_id,
        body: chatInput.trim(),
        reply_to: chatReplyTo,
      });
      chatInput = '';
      chatReplyTo = null;
      await loadAll(focusId);
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function removeChatMessage(msg) {
    try {
      await postJson('/api/v1/messages/remove', {
        actor: currentActor,
        conversation_id: focus.bottom_band.conversation.conversation_id,
        id: msg.id,
        expected_revision: msg.revision,
      });
      showToast('ok', `Removed body of ${msg.id} (terminal tombstone preserved).`);
      await loadAll(focusId);
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function submitPromote(e) {
    e.preventDefault();
    if (!promoteMsg || !focus) return;
    try {
      const rootArt = focus.breadcrumbs?.[0]?.id || focus.center.id;
      const res = await postJson('/api/v1/messages/promote', {
        actor: currentActor,
        conversation_id: focus.bottom_band.conversation.conversation_id,
        message_id: promoteMsg.id,
        target_id: rootArt,
        title: promoteTitle.trim() || null,
        rationale: promoteRationale.trim(),
      });
      promoteMsg = null;
      promoteTitle = '';
      promoteRationale = '';
      showToast('ok', `Promoted chat remark into durable graph note (${res.record_id}).`);
      await loadAll(focusId);
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  async function copyMarkdownBrief() {
    try {
      const md = await fetchFocusMarkdown(focusId, activeFrame);
      await navigator.clipboard.writeText(md);
      showToast('ok', 'Copied plain-English Markdown epistemic brief to clipboard.');
    } catch (err) {
      showToast('error', err.message || 'Could not copy brief.');
    }
  }

  async function resetSeed() {
    if (!confirm('Reset the local JSONL partition back to the pre-seeded R&D sample corpus?')) return;
    try {
      await postJson('/api/v1/reset-seed', {});
      activeFrame = '';
      focusId = '';
      showToast('ok', 'Partition reset to pre-seeded workshop corpus.');
      await loadAll();
    } catch (err) {
      showToast('error', err.message || String(err));
    }
  }

  function activeCaseFor(reasoning) {
    const picked = selectedCaseByReasoning[reasoning.id];
    return reasoning.cases.find((c) => c.case_id === picked) || reasoning.cases[0];
  }

  function stateBadgeClass(summary) {
    if (summary === 'affirmed') return 'revision';
    if (summary === 'denied' || summary === 'conflicting') return 'objection';
    if (summary === 'undetermined') return 'warn';
    return '';
  }

  function stateLabel(summary) {
    const labels = {
      affirmed: 'Holds',
      denied: 'Fails',
      undetermined: 'Unknown',
      outside_scope: 'Out of scope',
      conflicting: 'Disputed',
      unassessed: 'Unchecked',
    };
    return labels[summary] || summary;
  }

  onMount(() => {
    loadAll();
  });

  let renderedCenterHtml = $derived(
    focus?.center?.body_markdown
      ? renderMarkdownWithExcerpts(
          focus.center.body_markdown,
          focus.right_margin.excerpts,
          hoveredExcerptId
        )
      : ''
  );
</script>

<!-- Top Bar -->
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

    {#if !staticMode}
      <button class="btn" type="button" onclick={() => (showAddArtifact = true)}>
        + New OP
      </button>
    {/if}
  </div>

  <div class="folio-bar-group">
    {#if staticMode}
      <span class="static-pill">Offline Snapshot</span>
    {:else if partition}
      <label title="Local test handle — switch personas to try cross-author pushback and author-only edits">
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

    <button class="btn" type="button" onclick={copyMarkdownBrief}>
      Copy MD
    </button>

    {#if !staticMode}
      <a class="btn" href="/api/v1/export.html" style="text-decoration:none;">
        Save HTML
      </a>
      <button class="btn-quiet" type="button" onclick={resetSeed} title="Reset local log to sample posts">
        Reset
      </button>
    {/if}
  </div>
</header>

{#if toast}
  <div class="toast {toast.kind}" role="status">
    <span>{toast.text}</span>
    <button class="btn-quiet" type="button" onclick={() => (toast = null)}>Dismiss</button>
  </div>
{/if}

<!-- Collapsible AI / Raw Kernel Inspector -->
{#if showInspector && focus}
  <section class="inspector-panel" data-woof-zone="ai-inspector">
    <div class="inspector-box">
      <div>
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <strong>AI-Interpretable Markdown Brief</strong>
          {#if !staticMode}
            <span style="display:flex; gap:0.65rem;">
              <a href={`/api/v1/focus.json?id=${encodeURIComponent(focus.focus_id)}`} target="_blank">focus.json</a>
              <a href={`/api/v1/focus.md?id=${encodeURIComponent(focus.focus_id)}`} target="_blank">focus.md</a>
              <a href="/api/v1/partition.json" target="_blank">partition.json</a>
              <a href="/api/v1/log.jsonl" target="_blank">log.jsonl</a>
            </span>
          {/if}
        </div>
        <pre>{inspectorMarkdown}</pre>
      </div>
      <div>
        <strong>Raw woof Kernel Record ({focus.raw_kernel.record_id})</strong>
        <pre>{JSON.stringify(focus.raw_kernel, null, 2)}</pre>
      </div>
    </div>
  </section>
{/if}

<!-- Main reading page -->
{#if focus}
  <main
    class="reading-page"
    data-woof-record={focus.center.id}
    data-woof-view="reading-page"
    data-woof-active-frame={activeFrame}
  >
    <!-- LEFT MARGIN: Sources, Where It Applies, Goals & Track Record -->
    <aside class="margin-column" data-woof-zone="left-margin" aria-label="Sources and Checks">
      <div class="margin-header">
        <h2 class="margin-title">Sources &amp; Checks</h2>
        <span class="margin-subtitle">Origins, rules &amp; limits</span>
      </div>

      <!-- Shared Upstream Sources -->
      <section class="section-block" data-woof-section="lineage">
        <div class="section-kicker">
          <span>Shared Sources</span>
          <span>{focus.left_margin.lineage.collapsed_origins.length}</span>
        </div>

        {#if focus.left_margin.lineage.collapsed_origins.length > 0}
          {#each focus.left_margin.lineage.collapsed_origins as group}
            <div class="origin-card" data-woof-record={group.origin_id}>
              <div class="card-top">
                <span class="badge lineage">
                  {group.collapsed_reports.length} {group.collapsed_reports.length === 1 ? 'post' : 'posts'} &rarr; 1 source
                </span>
                {#if group.origin_author}
                  <span class="author-tag">{shortActor(group.origin_author)}</span>
                {/if}
              </div>
              <button
                class="crumb-btn"
                type="button"
                style="text-align:left; font-family:var(--font-serif); font-weight:700; font-size:0.9rem; padding:0;"
                onclick={() => loadFocus(group.origin_id)}
              >
                {group.origin_label}
              </button>
              <p class="card-body">{group.note}</p>
              <ul class="collapsed-list">
                {#each group.collapsed_reports as rep}
                  <li>
                    <button
                      class="btn-quiet"
                      type="button"
                      style="padding:0; text-align:left;"
                      onclick={() => loadFocus(rep.id)}
                    >
                      {rep.title}
                    </button>
                    <span class="author-tag">({shortActor(rep.author)})</span>
                  </li>
                {/each}
              </ul>
            </div>
          {/each}
        {/if}

        {#if focus.left_margin.lineage.dependence_assessments.length > 0}
          {#each focus.left_margin.lineage.dependence_assessments as dep}
            <div class="card" data-woof-record={dep.id}>
              <div class="card-top">
                <span class="badge {dep.answer === 'denied' ? 'objection' : 'lineage'}">
                  Independent? {dep.answer_plain}
                </span>
                <span class="author-tag">{shortActor(dep.author)}</span>
              </div>
              <p class="card-body">{dep.rationale}</p>
            </div>
          {/each}
        {/if}

        <p class="epistemic-note">{focus.left_margin.lineage.epistemic_note}</p>
      </section>

      <!-- Where It Applies (Case Checks) -->
      {#if focus.left_margin.reasoning_views.length > 0}
        <section class="section-block" data-woof-section="applicability">
          <div class="section-kicker">
            <span>Where It Applies</span>
            <span>{focus.left_margin.reasoning_views.length}</span>
          </div>

          {#each focus.left_margin.reasoning_views as r}
            {@const currentCase = activeCaseFor(r)}
            <div class="card category-reasoning" data-woof-record={r.id} data-woof-schema="woof:reasoning/v1">
              <div class="card-top">
                <span class="badge lineage">Rule</span>
                <button class="btn-quiet" type="button" onclick={() => loadFocus(r.id)}>
                  &#8982; Focus
                </button>
              </div>
              <h4 class="card-title">{r.conclusion_label}</h4>
              <p class="card-body">{r.rationale}</p>

              <div class="case-tabs" role="tablist" aria-label="Select case">
                {#each r.cases as c}
                  <button
                    type="button"
                    role="tab"
                    class="case-tab"
                    class:active={currentCase?.case_id === c.case_id}
                    onclick={() => (selectedCaseByReasoning = { ...selectedCaseByReasoning, [r.id]: c.case_id })}
                  >
                    {c.case_label}
                  </button>
                {/each}
              </div>

              {#if currentCase}
                <p class="epistemic-note">{currentCase.case_summary}</p>
                {#each currentCase.clauses as cl}
                  <div class="clause-row" data-woof-slot={cl.slot_id} data-woof-status={cl.state_summary}>
                    <div class="clause-head">
                      <strong>{cl.role_plain}</strong>
                      <span class="badge {stateBadgeClass(cl.state_summary)}">
                        {stateLabel(cl.state_summary)}
                      </span>
                    </div>
                    <div>{cl.claim_label}</div>
                    {#each cl.assessments as a}
                      <div class="epistemic-note">
                        {shortActor(a.author)}: {a.rationale}
                      </div>
                    {/each}
                    {#each cl.objections as obj}
                      <div class="badge objection" style="white-space:normal;">
                        {obj.plain_badge} ({shortActor(obj.author)}): {obj.rationale}
                      </div>
                    {/each}
                    {#if !staticMode}
                      <div style="display:flex; gap:0.35rem; margin-top:0.15rem;">
                        <button
                          class="btn-quiet"
                          type="button"
                          onclick={() =>
                            (frictionContext = {
                              targetId: r.id,
                              targetTitle: `${r.conclusion_label} (${cl.slot_id})`,
                              targetPart: cl.slot_id,
                              defaultMode: 'does_not_apply',
                            })}
                        >
                          Test case
                        </button>
                        <button
                          class="btn-quiet"
                          type="button"
                          onclick={() =>
                            (frictionContext = {
                              targetId: r.id,
                              targetTitle: `${r.conclusion_label} — ${cl.slot_id}`,
                              targetPart: cl.slot_id,
                              defaultMode: 'challenge_point',
                            })}
                        >
                          Push back
                        </button>
                      </div>
                    {/if}
                  </div>
                {/each}
              {/if}
            </div>
          {/each}
        </section>
      {/if}

      <!-- Goals / Standards -->
      {#if focus.left_margin.frames.length > 0}
        <section class="section-block" data-woof-section="frames">
          <div class="section-kicker">
            <span>Goals</span>
            <span>{focus.left_margin.frames.length}</span>
          </div>
          {#each focus.left_margin.frames as fr}
            <div class="card category-preference" data-woof-record={fr.id} data-woof-schema="woof:frame/v1">
              <div class="card-top">
                <span class="badge preference">{fr.title}</span>
                <button
                  class="btn-quiet"
                  type="button"
                  onclick={() => {
                    activeFrame = activeFrame === fr.id ? '' : fr.id;
                    loadFocus(focusId, activeFrame);
                  }}
                >
                  {activeFrame === fr.id ? 'Active ✓' : 'Filter'}
                </button>
              </div>
              <p class="card-body">{fr.rationale}</p>
              {#each fr.entries as ent}
                <div class="epistemic-note">
                  <strong>{ent.role_plain}:</strong> {ent.definition_label}
                </div>
              {/each}
            </div>
          {/each}
        </section>
      {/if}

      <!-- Track Record (per-task, never a global clout score) -->
      {#if focus.left_margin.capabilities.length > 0}
        <section class="section-block" data-woof-section="capabilities">
          <div class="section-kicker">
            <span>Track Record</span>
            <span>Per task, not clout</span>
          </div>
          {#each focus.left_margin.capabilities as cap}
            <div class="card" data-woof-record={cap.id}>
              <div class="card-top">
                <span class="badge revision">{shortActor(cap.assessed_actor)} — {cap.answer_plain}</span>
                <span class="author-tag">by {shortActor(cap.assessor)}</span>
              </div>
              <div style="font-size:0.8rem; font-weight:600;">{cap.task_label}</div>
              <p class="card-body">{cap.rationale}</p>
            </div>
          {/each}
        </section>
      {/if}

      <!-- Setup / Conditions -->
      {#if focus.left_margin.contexts.length > 0}
        <section class="section-block" data-woof-section="contexts">
          <div class="section-kicker">
            <span>Conditions</span>
            <span>{focus.left_margin.contexts.length}</span>
          </div>
          {#each focus.left_margin.contexts.slice(0, 4) as ctx}
            <div class="clause-row">
              <div class="clause-head">
                <span style="font-weight:600;">{ctx.context_id}</span>
                {#if ctx.shares_id_with_different_conditions}
                  <span class="badge warn">Differs under same ID</span>
                {/if}
              </div>
              <div class="epistemic-note">
                {Object.entries(ctx.conditions)
                  .map(([k, v]) => `${k}: ${v}`)
                  .join(' · ')}
              </div>
            </div>
          {/each}
        </section>
      {/if}
    </aside>

    <!-- CENTER COLUMN: OP (or Focused Reply) -->
    <section class="center-text" data-woof-zone="center-text" aria-label="OP">
      {#if focus.breadcrumbs.length > 1}
        <nav class="breadcrumbs" aria-label="Path">
          {#each focus.breadcrumbs as crumb, idx}
            {#if idx < focus.breadcrumbs.length - 1}
              <button class="crumb-btn" type="button" onclick={() => loadFocus(crumb.id)}>
                {crumb.label}
              </button>
              <span>&rsaquo;</span>
            {:else}
              <span class="crumb-current">{crumb.label}</span>
            {/if}
          {/each}
          <button
            class="btn-quiet"
            type="button"
            style="margin-left:auto;"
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
          <span class="badge {focus.center.status === 'active' ? 'revision' : 'warn'}">
            {focus.center.status}
          </span>
        {/if}
      </div>

      <h1 class="center-title">{focus.center.title}</h1>

      {#if focus.center.source_note}
        <p class="epistemic-note" style="margin-bottom:1rem;">{focus.center.source_note}</p>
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
        <blockquote class="quote-snippet" style="font-size:1.05rem; padding:0.75rem 1rem; margin:0.75rem 0;">
          “{focus.center.quote}”
        </blockquote>
      {/if}

      {#if focus.center.rationale}
        <div class="center-prose">
          <p>{focus.center.rationale}</p>
        </div>
      {/if}

      {#if focus.center.superseded_by.length > 0 || focus.center.supersedes.length > 0 || focus.center.withdrawals.length > 0}
        <div class="section-block" style="margin-top:1rem; padding-top:0.8rem; border-top:1px solid var(--rule);">
          <div class="section-kicker"><span>Revisions</span></div>
          {#each focus.center.supersedes as prev}
            <div class="badge revision" style="justify-content:space-between;">
              <span>Updates earlier take: {prev.reason}</span>
              {#if prev.related_id}
                <button class="btn-quiet" type="button" onclick={() => loadFocus(prev.related_id)}>
                  Older &rarr;
                </button>
              {/if}
            </div>
          {/each}
          {#each focus.center.superseded_by as next}
            <div class="badge warn" style="justify-content:space-between;">
              <span>Updated later: {next.reason}</span>
              {#if next.related_id}
                <button class="btn-quiet" type="button" onclick={() => loadFocus(next.related_id)}>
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
        <div class="selection-bar" role="region" aria-label="Selected passage action">
          <span class="selection-quote">“{pendingSelection.quote}”</span>
          <div style="display:flex; gap:0.4rem;">
            <button
              class="btn"
              style="background:#f9f6ef; color:#1f1c18;"
              type="button"
              onclick={() => {
                frictionContext = {
                  targetId: pendingSelection.targetId,
                  targetTitle: pendingSelection.targetTitle,
                  quote: pendingSelection.quote,
                  defaultMode: 'note',
                };
              }}
            >
              Quote &amp; reply
            </button>
            <button class="btn-quiet" style="color:#d6cec0;" type="button" onclick={() => (pendingSelection = null)}>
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
            Focused on a reply — its own sources, objections, and edits wrap around it.
          {/if}
        </span>
        {#if !staticMode}
          <div style="display:flex; gap:0.4rem;">
            <button
              class="btn btn-primary"
              type="button"
              onclick={() =>
                (frictionContext = {
                  targetId: focus.center.id,
                  targetTitle: focus.center.title,
                  targetAuthor: focus.center.author,
                  defaultMode: 'note',
                })}
            >
              + Add Note
            </button>
          </div>
        {/if}
      </div>
    </section>

    <!-- RIGHT MARGIN: Commentary -->
    <aside class="margin-column" data-woof-zone="right-margin" aria-label="Commentary">
      <div class="margin-header">
        <h2 class="margin-title">Commentary</h2>
        <span class="margin-subtitle">Notes, pushback &amp; takes</span>
      </div>

      <!-- Quotes & Their Notes -->
      {#if focus.right_margin.excerpts.length > 0}
        <section class="section-block" data-woof-section="excerpts">
          <div class="section-kicker">
            <span>Quotes</span>
            <span>{focus.right_margin.excerpts.length}</span>
          </div>
          {#each focus.right_margin.excerpts as ex (ex.id)}
            <article
              class="card"
              class:is-highlighted={hoveredExcerptId === ex.id}
              data-woof-record={ex.id}
              data-woof-excerpt-card={ex.id}
              onmouseenter={() => (hoveredExcerptId = ex.id)}
              onmouseleave={() => (hoveredExcerptId = null)}
            >
              <div class="card-top">
                <span class="badge warn">{ex.section || 'Quote'}</span>
                <span class="author-tag">{shortActor(ex.author)}</span>
              </div>
              <blockquote class="quote-snippet">“{ex.quote}”</blockquote>
              <div class="card-actions">
                <button class="btn-quiet" type="button" onclick={() => loadFocus(ex.id)}>
                  &#8982; Focus
                </button>
                {#if !staticMode}
                  <button
                    class="btn-quiet"
                    type="button"
                    onclick={() =>
                      (frictionContext = {
                        targetId: ex.id,
                        targetTitle: `“${ex.quote.slice(0, 42)}…”`,
                        targetAuthor: ex.author,
                        defaultMode: 'note',
                      })}
                  >
                    + Reply
                  </button>
                {/if}
              </div>

              {#if ex.notes.length > 0 || ex.objections.length > 0}
                <div class="nested-thread">
                  {#each [...ex.notes, ...ex.objections] as child (child.id)}
                    <MarginCard
                      item={child}
                      isStatic={staticMode}
                      {currentActor}
                      highlighted={hoveredRecordId === child.id}
                      onCenter={(id) => loadFocus(id)}
                      onOpenFriction={(ctx) => (frictionContext = ctx)}
                      onHover={(id) => (hoveredRecordId = id)}
                    />
                  {/each}
                </div>
              {/if}
            </article>
          {/each}
        </section>
      {/if}

      <!-- Objections -->
      {#if focus.right_margin.objections.length > 0}
        <section class="section-block" data-woof-section="objections">
          <div class="section-kicker">
            <span>Objections</span>
            <span>{focus.right_margin.objections.length}</span>
          </div>
          {#each focus.right_margin.objections as item (item.id)}
            <MarginCard
              {item}
              isStatic={staticMode}
              {currentActor}
              highlighted={hoveredRecordId === item.id}
              onCenter={(id) => loadFocus(id)}
              onOpenFriction={(ctx) => (frictionContext = ctx)}
              onHover={(id) => (hoveredRecordId = id)}
            />
          {/each}
        </section>
      {/if}

      <!-- Notes -->
      {#if focus.right_margin.commentary.length > 0}
        <section class="section-block" data-woof-section="commentary">
          <div class="section-kicker">
            <span>Notes</span>
            <span>{focus.right_margin.commentary.length}</span>
          </div>
          {#each focus.right_margin.commentary as item (item.id)}
            <MarginCard
              {item}
              isStatic={staticMode}
              {currentActor}
              highlighted={hoveredRecordId === item.id}
              onCenter={(id) => loadFocus(id)}
              onOpenFriction={(ctx) => (frictionContext = ctx)}
              onHover={(id) => (hoveredRecordId = id)}
            />
          {/each}
        </section>
      {/if}

      <!-- Different Goals (separate from factual error) -->
      {#if focus.right_margin.preferences.length > 0}
        <section class="section-block" data-woof-section="preferences">
          <div class="section-kicker">
            <span>Different Goals</span>
            <span>Taste, not error</span>
          </div>
          {#each focus.right_margin.preferences as item (item.id)}
            <MarginCard
              {item}
              isStatic={staticMode}
              {currentActor}
              highlighted={hoveredRecordId === item.id}
              onCenter={(id) => loadFocus(id)}
              onOpenFriction={(ctx) => (frictionContext = ctx)}
              onHover={(id) => (hoveredRecordId = id)}
            />
          {/each}
        </section>
      {/if}

      {#if focus.right_margin.excerpts.length === 0 && focus.right_margin.commentary.length === 0 && focus.right_margin.objections.length === 0 && focus.right_margin.preferences.length === 0}
        <p class="epistemic-note">No commentary yet.</p>
      {/if}
    </aside>
  </main>

  <!-- BOTTOM BAND: Decisions & Dissent + Shoutbox -->
  <section class="bottom-band" data-woof-zone="bottom-band">
    <div class="decisions-panel" data-woof-section="adoptions">
      <div class="margin-header">
        <h2 class="margin-title">Decisions &amp; Dissent</h2>
        <span class="margin-subtitle">Calls made + objections kept on record</span>
      </div>

      {#if focus.bottom_band.adoptions.length > 0}
        {#each focus.bottom_band.adoptions as ad}
          <article class="card" data-woof-record={ad.id} data-woof-schema="woof:adoption/v1">
            <div class="card-top">
              <span class="badge lineage">Picked: {ad.selected.title}</span>
              <span class="author-tag">by {shortActor(ad.author)}</span>
            </div>
            <p class="card-body">{ad.rationale}</p>
            {#if ad.considered.length > 0}
              <div class="epistemic-note">
                <strong>Also weighed:</strong>
                {ad.considered.map((c) => c.title).join('; ')}
              </div>
            {/if}
            {#if ad.dissent.length > 0}
              {#each ad.dissent as dis}
                <div class="dissent-box" data-woof-record={dis.id}>
                  <strong>Dissent ({shortActor(dis.author)}): {dis.title}</strong>
                  <div>{dis.summary}</div>
                </div>
              {/each}
            {/if}
            {#if ad.review_when.length > 0}
              <div class="epistemic-note">
                <strong>Revisit if:</strong>
                {ad.review_when.map((r) => r.title).join('; ')}
              </div>
            {/if}
          </article>
        {/each}
      {:else}
        <p class="epistemic-note">No decision logged yet.</p>
      {/if}
    </div>

    <div class="ephemeral-room" data-woof-section="ephemeral-conversation">
      <div class="margin-header">
        <div>
          <h2 class="margin-title">Shoutbox</h2>
          <span class="margin-subtitle">
            Disposable chatter — promote anything worth keeping
          </span>
        </div>
        <button class="btn-quiet" type="button" onclick={() => (showChatDrawer = !showChatDrawer)}>
          {showChatDrawer ? 'Hide' : `Open (${focus.bottom_band.conversation.messages.length})`}
        </button>
      </div>

      {#if showChatDrawer}
        <div class="chat-list">
          {#each focus.bottom_band.conversation.messages as msg (msg.id)}
            <div
              class="chat-msg"
              class:tombstone={msg.body === null}
              data-woof-message={msg.id}
            >
              <div class="card-top">
                <strong style="font-size:0.78rem;">{shortActor(msg.author)}</strong>
                <div style="display:flex; gap:0.3rem; align-items:center;">
                  {#if msg.reply_to}
                    <span class="author-tag">&rsaquo; {msg.reply_to}</span>
                  {/if}
                  {#if msg.promoted_to.length > 0}
                    <span class="badge revision">Saved to notes</span>
                  {/if}
                </div>
              </div>

              {#if msg.body !== null}
                <p class="card-body" style="margin-top:0.2rem;">{msg.body}</p>
                {#if !staticMode}
                  <div class="card-actions" style="margin-top:0.3rem;">
                    <button
                      class="btn-quiet"
                      type="button"
                      onclick={() => {
                        promoteMsg = msg;
                        promoteTitle = '';
                        promoteRationale = msg.body || '';
                      }}
                    >
                      &uarr; Save to notes
                    </button>
                    <button
                      class="btn-quiet"
                      type="button"
                      onclick={() => (chatReplyTo = msg.id)}
                    >
                      Reply
                    </button>
                    {#if currentActor === msg.author}
                      <button
                        class="btn-quiet"
                        type="button"
                        onclick={() => removeChatMessage(msg)}
                      >
                        Delete
                      </button>
                    {/if}
                  </div>
                {/if}
              {:else}
                <p style="margin:0.2rem 0 0;">[Deleted by author]</p>
              {/if}
            </div>
          {/each}
          {#if focus.bottom_band.conversation.messages.length === 0}
            <p class="epistemic-note">Shoutbox is quiet. Drop quick questions here before turning anything into a note.</p>
          {/if}
        </div>

        {#if !staticMode}
          <form class="chat-composer" onsubmit={sendChatMessage}>
            <input
              type="text"
              bind:value={chatInput}
              placeholder={chatReplyTo
                ? `Reply to ${chatReplyTo} as ${shortActor(currentActor)}…`
                : `Say something in shoutbox as ${shortActor(currentActor)}…`}
            />
            {#if chatReplyTo}
              <button class="btn" type="button" onclick={() => (chatReplyTo = null)}>Clear</button>
            {/if}
            <button class="btn btn-primary" type="submit">Send</button>
          </form>
        {/if}
      {/if}
    </div>
  </section>
{:else}
  <div style="padding:3rem; text-align:center; font-family:var(--font-serif);">
    Loading…
  </div>
{/if}

<!-- Friction / Note Modal -->
{#if frictionContext && partition}
  <FrictionModal
    context={frictionContext}
    {currentActor}
    records={partition.records}
    frames={partition.frames}
    {activeFrame}
    onClose={() => (frictionContext = null)}
    onSubmitNote={submitNote}
    onSubmitFriction={submitFriction}
  />
{/if}

<!-- Add Local OP Modal -->
{#if showAddArtifact}
  <div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && (showAddArtifact = false)}>
    <div class="modal-card" role="dialog" aria-modal="true" aria-label="New OP">
      <div class="modal-header">
        <h3>New OP (Local Text or Markdown)</h3>
        <button class="btn-quiet" type="button" onclick={() => (showAddArtifact = false)}>Close</button>
      </div>
      <p class="epistemic-note">
        Local-only: paste text or pick a `.md`/`.txt` file from disk. Nothing is fetched over the web.
      </p>
      <form onsubmit={submitNewArtifact} style="display:flex; flex-direction:column; gap:0.7rem;">
        <div class="form-field">
          <label for="file-pick">Load local file (optional)</label>
          <input id="file-pick" type="file" accept=".md,.markdown,.txt" onchange={handleFileImport} />
        </div>
        <div class="form-field">
          <label for="art-title">Title</label>
          <input id="art-title" class="field-input" bind:value={artTitle} required placeholder="e.g., Notes on Transformer Saturation" />
        </div>
        <div style="display:grid; grid-template-columns:1fr 1fr; gap:0.5rem;">
          <div class="form-field">
            <label for="art-rev">Version</label>
            <input id="art-rev" class="field-input" bind:value={artRevision} />
          </div>
          <div class="form-field">
            <label for="art-loc">Link or file path (optional)</label>
            <input id="art-loc" class="field-input" bind:value={artLocation} placeholder="https://… or local://…" />
          </div>
        </div>
        <div class="form-field">
          <label for="art-body">Text / Markdown</label>
          <textarea
            id="art-body"
            class="field-textarea"
            style="min-height:160px;"
            bind:value={artBody}
            required
            placeholder="Paste an article, excerpt, or notes…"
          ></textarea>
        </div>
        <div class="modal-footer">
          <button class="btn" type="button" onclick={() => (showAddArtifact = false)}>Cancel</button>
          <button class="btn btn-primary" type="submit">Add OP</button>
        </div>
      </form>
    </div>
  </div>
{/if}

<!-- Save Shoutbox Message to Notes Modal -->
{#if promoteMsg}
  <div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && (promoteMsg = null)}>
    <div class="modal-card" role="dialog" aria-modal="true" aria-label="Save shoutbox message to notes">
      <div class="modal-header">
        <h3>Save Shoutbox Message to Notes</h3>
        <button class="btn-quiet" type="button" onclick={() => (promoteMsg = null)}>Close</button>
      </div>
      <p class="epistemic-note">
        Posts a standalone note by <strong>{shortActor(currentActor)}</strong> linked back to <code>{promoteMsg.id}</code>. Write it so it still makes sense if the shoutbox clears.
      </p>
      <form onsubmit={submitPromote} style="display:flex; flex-direction:column; gap:0.7rem;">
        <div class="form-field">
          <label for="promo-title">Heading</label>
          <input id="promo-title" class="field-input" bind:value={promoteTitle} placeholder="e.g., Main cue bus is analog pass-through" />
        </div>
        <div class="form-field">
          <label for="promo-body">Standalone note</label>
          <textarea id="promo-body" class="field-textarea" bind:value={promoteRationale} required></textarea>
        </div>
        <div class="modal-footer">
          <button class="btn" type="button" onclick={() => (promoteMsg = null)}>Cancel</button>
          <button class="btn btn-primary" type="submit">Save to Notes</button>
        </div>
      </form>
    </div>
  </div>
{/if}
