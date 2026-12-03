<script>
  import { shortActor } from '../lib/format.js';
  import ModalForm from './ModalForm.svelte';

  let {
    message,
    currentActor,
    onClose = () => {},
    onSubmit = async () => {},
  } = $props();

  let title = $state('');
  // The chat body is the starting point for a new note.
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

<ModalForm
  title="Save Shoutbox Message to Notes"
  submitLabel="Save to Notes"
  pendingLabel="Saving…"
  onClose={() => onClose()}
  onSubmit={handleSubmit}
  {submitting}
  {error}
>
  {#snippet intro()}
    <p class="epistemic-note">
      Posts a standalone note by <strong>{shortActor(currentActor)}</strong>
      linked back to <code>{message.id}</code>. Write it so it still makes sense
      without the chat message.
    </p>
  {/snippet}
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
    <textarea
      id="promo-body"
      class="field-textarea"
      bind:value={rationale}
      required
    ></textarea>
  </div>
</ModalForm>
