<script>
  let { currentActor, onClose = () => {}, onSubmit = async () => {} } = $props();

  let title = $state('');
  let body = $state('');
  let revision = $state('local-v1');
  let location = $state('');
  let sourceNote = $state('');
  let submitting = $state(false);
  let error = $state('');

  async function handleFileImport(e) {
    const file = e.target.files?.[0];
    if (!file) return;
    const content = await file.text();
    body = content;
    if (!title.trim()) {
      const firstH1 = content.split(/\r?\n/).find((l) => l.trim().startsWith('#'));
      title = firstH1
        ? firstH1.replace(/^#+\s*/, '').trim()
        : file.name.replace(/\.(md|markdown|txt)$/i, '');
    }
    if (!location.trim()) location = `local://${file.name}`;
    sourceNote = `Imported locally from ${file.name}`;
  }

  async function handleSubmit(e) {
    e.preventDefault();
    error = '';
    submitting = true;
    try {
      await onSubmit({
        actor: currentActor,
        title,
        body_markdown: body,
        revision,
        location: location || null,
        source_note: sourceNote || null,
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
  <div class="modal-card" role="dialog" aria-modal="true" aria-label="New OP">
    <div class="modal-header">
      <h3>New OP (Local Text or Markdown)</h3>
      <button class="btn-quiet" type="button" onclick={onClose}>Close</button>
    </div>
    <p class="epistemic-note">
      Local-only: paste text or pick a `.md`/`.txt` file from disk. Nothing is fetched over the web.
    </p>
    <form class="modal-form" onsubmit={handleSubmit}>
      <div class="form-field">
        <label for="file-pick">Load local file (optional)</label>
        <input id="file-pick" type="file" accept=".md,.markdown,.txt" onchange={handleFileImport} />
      </div>
      <div class="form-field">
        <label for="art-title">Title</label>
        <input
          id="art-title"
          class="field-input"
          bind:value={title}
          required
          placeholder="e.g., Notes on Transformer Saturation"
        />
      </div>
      <div class="form-grid-2">
        <div class="form-field">
          <label for="art-rev">Version</label>
          <input id="art-rev" class="field-input" bind:value={revision} />
        </div>
        <div class="form-field">
          <label for="art-loc">Link or file path (optional)</label>
          <input id="art-loc" class="field-input" bind:value={location} placeholder="https://… or local://…" />
        </div>
      </div>
      <div class="form-field">
        <label for="art-body">Text / Markdown</label>
        <textarea
          id="art-body"
          class="field-textarea field-textarea-tall"
          bind:value={body}
          required
          placeholder="Paste an article, excerpt, or notes…"
        ></textarea>
      </div>
      {#if error}
        <div class="toast error toast-inline">{error}</div>
      {/if}
      <div class="modal-footer">
        <button class="btn" type="button" onclick={onClose}>Cancel</button>
        <button class="btn btn-primary" type="submit" disabled={submitting}>
          {submitting ? 'Adding…' : 'Add OP'}
        </button>
      </div>
    </form>
  </div>
</div>
