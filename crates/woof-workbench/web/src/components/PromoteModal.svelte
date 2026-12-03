<script>
  import { shortActor } from '../lib/format.js';

  let {
    message,
    currentActor,
    onClose = () => {},
    onSubmit = async () => {},
  } = $props();

  let title = $state('');
  // Mounted inside `{#key activeModal.message.id}`, so initial draft reads `message.body` once.
  // svelte-ignore state_referenced_locally
  let rationale = $state(message.body || '');
  let submitting = $state(false);
  let error = $state('');

  async function handleSubmit(e) {
    e.preventDefault();
    error = '';
    submitting = true;
    try {
      await onSubmit({
        message_id: message.id,
        title: title.trim() || null,
        rationale: rationale.trim(),
      });
      onClose();
    } catch (err) {
      error = err.message || String(err);
    } finally {
      submitting = false;
    }
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="modal-card" role="dialog" aria-modal="true" aria-label="Save shoutbox message to notes">
    <div class="modal-header">
      <h3>Save Shoutbox Message to Notes</h3>
      <button class="btn-quiet" type="button" onclick={onClose}>Close</button>
    </div>
    <p class="epistemic-note">
      Posts a standalone note by <strong>{shortActor(currentActor)}</strong> linked back to
      <code>{message.id}</code>. Write it so it still makes sense if the shoutbox clears.
    </p>
    <form class="modal-form" onsubmit={handleSubmit}>
      <div class="form-field">
        <label for="promo-title">Heading</label>
        <input
          id="promo-title"
          class="field-input"
          bind:value={title}
          placeholder="e.g., Main cue bus is analog pass-through"
        />
      </div>
      <div class="form-field">
        <label for="promo-body">Standalone note</label>
        <textarea id="promo-body" class="field-textarea" bind:value={rationale} required></textarea>
      </div>
      {#if error}
        <div class="toast error toast-inline">{error}</div>
      {/if}
      <div class="modal-footer">
        <button class="btn" type="button" onclick={onClose}>Cancel</button>
        <button class="btn btn-primary" type="submit" disabled={submitting}>
          {submitting ? 'Saving…' : 'Save to Notes'}
        </button>
      </div>
    </form>
  </div>
</div>
