<script>
  /**
   * @type {{
   *   title: string,
   *   submitLabel: string,
   *   pendingLabel: string,
   *   onClose: () => void,
   *   onSubmit: (event: SubmitEvent) => void,
   *   submitting?: boolean,
   *   error?: string,
   *   intro?: import('svelte').Snippet,
   *   children: import('svelte').Snippet,
   * }}
   */
  let {
    title,
    submitLabel,
    pendingLabel,
    onClose,
    onSubmit,
    submitting = false,
    error = '',
    intro,
    children,
  } = $props();
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(e) => e.target === e.currentTarget && onClose()}
>
  <div class="modal-card" role="dialog" aria-modal="true" aria-label={title}>
    <div class="modal-header">
      <h3>{title}</h3>
      <button class="btn-quiet" type="button" onclick={() => onClose()}>
        Close
      </button>
    </div>
    {@render intro?.()}
    <form class="modal-form" onsubmit={onSubmit}>
      {@render children()}
      {#if error}
        <div class="toast error toast-inline" role="alert">{error}</div>
      {/if}
      <div class="modal-footer">
        <button class="btn" type="button" onclick={() => onClose()}>
          Cancel
        </button>
        <button class="btn btn-primary" type="submit" disabled={submitting}>
          {submitting ? pendingLabel : submitLabel}
        </button>
      </div>
    </form>
  </div>
</div>
