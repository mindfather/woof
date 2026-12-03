<script>
  let {
    context,
    currentActor,
    records = [],
    frames = [],
    activeFrame = '',
    onClose = () => {},
    onSubmitNote = async () => {},
    onSubmitFriction = async () => {},
  } = $props();

  // Mounted inside `{#key activeModal}`, so initial state is read once without an `$effect` sync loop.
  // svelte-ignore state_referenced_locally
  let mode = $state(context.defaultMode || 'note');
  let title = $state('');
  // svelte-ignore state_referenced_locally
  let rationale = $state(context.existingRationale || '');
  let reason = $state('');
  let issue = $state('premise_not_established');
  // svelte-ignore state_referenced_locally
  let sourceId = $state(records.find((r) => r.id !== context.targetId)?.id || '');
  let sourceRole = $state('reported_from');
  // svelte-ignore state_referenced_locally
  let frameId = $state(activeFrame || frames[0]?.id || '');
  let goalLabel = $state('');
  // svelte-ignore state_referenced_locally
  let targetPart = $state(context.targetPart || '');
  let caseId = $state('');
  let answer = $state('denied');
  let submitting = $state(false);
  let localError = $state('');

  const MOVES = [
    { id: 'note', title: 'Plain Note', desc: 'Regular reply, no structure needed' },
    { id: 'challenge_point', title: 'Push Back', desc: 'Point out a gap, flaw, or counter-evidence' },
    { id: 'same_source', title: 'Same Source', desc: 'Show this just repeats an earlier source' },
    { id: 'does_not_apply', title: "Doesn't Apply", desc: 'Check or rule out a specific case' },
    { id: 'different_goal', title: 'Different Goal', desc: 'Different taste or priority, not an error' },
    { id: 'update_earlier_take', title: 'Update Take', desc: 'Revise your own note cleanly (author only)' },
    { id: 'withdraw', title: 'Withdraw', desc: 'Retract your note without erasing history' },
  ];

  async function handleSubmit(e) {
    e.preventDefault();
    localError = '';
    if (!rationale.trim() && mode !== 'withdraw') {
      localError = 'Please write a brief explanation in plain English.';
      return;
    }
    submitting = true;
    try {
      if (mode === 'note') {
        await onSubmitNote({
          actor: currentActor,
          target_id: context.targetId,
          title: title.trim() || null,
          rationale: rationale.trim(),
          active_frame: activeFrame || null,
          quote: context.quote || null,
          section: context.section || null,
        });
      } else if (mode === 'same_source') {
        await onSubmitFriction({
          move: 'same_source',
          actor: currentActor,
          target_id: context.targetId,
          source_id: sourceId,
          role: sourceRole,
          rationale: rationale.trim(),
        });
      } else if (mode === 'challenge_point') {
        await onSubmitFriction({
          move: 'challenge_point',
          actor: currentActor,
          target_id: context.targetId,
          target_part: targetPart.trim() || null,
          issue,
          counter_id: null,
          rationale: rationale.trim(),
        });
      } else if (mode === 'does_not_apply') {
        await onSubmitFriction({
          move: 'does_not_apply',
          actor: currentActor,
          target_id: context.targetId,
          case_id: caseId.trim() || null,
          clause: targetPart.trim() || null,
          answer,
          rationale: rationale.trim(),
        });
      } else if (mode === 'different_goal') {
        await onSubmitFriction({
          move: 'different_goal',
          actor: currentActor,
          target_id: context.targetId,
          frame_id: frameId || null,
          goal_label: goalLabel.trim() || null,
          rationale: rationale.trim(),
        });
      } else if (mode === 'update_earlier_take') {
        await onSubmitFriction({
          move: 'update_earlier_take',
          actor: currentActor,
          target_id: context.targetId,
          new_rationale: rationale.trim(),
          reason: reason.trim() || 'Updated after further review.',
        });
      } else if (mode === 'withdraw') {
        await onSubmitFriction({
          move: 'withdraw',
          actor: currentActor,
          target_id: context.targetId,
          reason: reason.trim() || rationale.trim() || 'Withdrawn by author.',
        });
      }
      onClose();
    } catch (err) {
      localError = err.message || String(err);
    } finally {
      submitting = false;
    }
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="modal-card" role="dialog" aria-modal="true" aria-label="Reply">
    <div class="modal-header">
      <h3>{context.quote ? 'Quote & Reply' : `Reply to: ${context.targetTitle}`}</h3>
      <button class="btn-quiet" type="button" onclick={onClose}>Close</button>
    </div>

    {#if context.quote}
      <blockquote class="quote-snippet">“{context.quote}”</blockquote>
    {/if}

    {#if !context.quote}
      <div class="form-field">
        <span class="control-label label-tight">Kind of reply</span>
        <div class="move-grid" role="group" aria-label="Choose reply kind">
          {#each MOVES as m}
            <button
              type="button"
              class="move-btn"
              class:selected={mode === m.id}
              onclick={() => (mode = m.id)}
            >
              <strong>{m.title}</strong>
              <span>{m.desc}</span>
            </button>
          {/each}
        </div>
      </div>
    {/if}

    <form class="modal-form" onsubmit={handleSubmit}>
      {#if mode === 'note'}
        <div class="form-field">
          <label for="note-title">Short heading (optional)</label>
          <input
            id="note-title"
            class="field-input"
            bind:value={title}
            placeholder="e.g., Check headphone amp stage"
          />
        </div>
      {/if}

      {#if mode === 'same_source'}
        <div class="form-field">
          <label for="source-id">Upstream source record it traces back to</label>
          <select id="source-id" class="field-input" bind:value={sourceId}>
            {#each records.filter((r) => r.id !== context.targetId) as rec}
              <option value={rec.id}>{rec.title} ({rec.id})</option>
            {/each}
          </select>
        </div>
        <div class="form-field">
          <label for="source-role">Relationship</label>
          <select id="source-role" class="field-input" bind:value={sourceRole}>
            <option value="reported_from">Repeats / summarizes</option>
            <option value="transformed_from">Derived / adapted from</option>
            <option value="observed_from">Directly measured from</option>
          </select>
        </div>
      {/if}

      {#if mode === 'challenge_point'}
        <div class="form-field">
          <label for="issue-kind">What's the issue?</label>
          <select id="issue-kind" class="field-input" bind:value={issue}>
            <option value="premise_not_established">Unproven (needs a source)</option>
            <option value="inference_unsupported">Doesn't follow (leap in logic)</option>
            <option value="inapplicable">Doesn't apply here</option>
            <option value="misattributed">Wrong source</option>
            <option value="counter_evidence">Counter-evidence contradicts it</option>
          </select>
        </div>
        {#if targetPart}
          <div class="epistemic-note">Targeting: <strong>{targetPart}</strong></div>
        {/if}
      {/if}

      {#if mode === 'does_not_apply'}
        <div class="form-field">
          <label for="case-select">Case (leave blank to add a new one)</label>
          <select id="case-select" class="field-input" bind:value={caseId}>
            <option value="">New case</option>
            {#each records.filter((r) => r.id.startsWith('case:')) as c}
              <option value={c.id}>{c.title} ({c.id})</option>
            {/each}
          </select>
        </div>
        <div class="form-field">
          <label for="case-answer">Result</label>
          <select id="case-answer" class="field-input" bind:value={answer}>
            <option value="denied">Fails in this case</option>
            <option value="undetermined">Unknown (not checked yet)</option>
            <option value="outside_scope">Out of scope</option>
            <option value="affirmed">Holds in this case</option>
          </select>
        </div>
      {/if}

      {#if mode === 'different_goal'}
        <div class="form-field">
          <label for="frame-select">Under which goal?</label>
          <select id="frame-select" class="field-input" bind:value={frameId}>
            <option value="">None / personal taste</option>
            {#each frames as f}
              <option value={f.id}>{f.title}</option>
            {/each}
          </select>
        </div>
        <div class="form-field">
          <label for="goal-input">What are you optimizing for?</label>
          <input
            id="goal-input"
            class="field-input"
            bind:value={goalLabel}
            placeholder="e.g., Warm playback tone over sub-9 ms latency"
          />
        </div>
      {/if}

      {#if mode === 'update_earlier_take' || mode === 'withdraw'}
        <div class="form-field">
          <label for="rev-reason">Why?</label>
          <input
            id="rev-reason"
            class="field-input"
            bind:value={reason}
            placeholder="e.g., Tested it directly and found a simpler cause"
          />
        </div>
      {/if}

      {#if mode !== 'withdraw'}
        <div class="form-field">
          <label for="rationale-box">
            {mode === 'update_earlier_take' ? 'Updated note' : 'Note'}
          </label>
          <textarea
            id="rationale-box"
            class="field-textarea"
            bind:value={rationale}
            placeholder="Write something that makes sense on its own…"
          ></textarea>
        </div>
      {/if}

      {#if localError}
        <div class="toast error toast-inline">{localError}</div>
      {/if}

      <div class="modal-footer">
        <button class="btn" type="button" onclick={onClose}>Cancel</button>
        <button class="btn btn-primary" type="submit" disabled={submitting}>
          {submitting ? 'Posting…' : 'Post'}
        </button>
      </div>
    </form>
  </div>
</div>
