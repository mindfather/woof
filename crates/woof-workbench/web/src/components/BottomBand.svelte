<script>
  import { shortActor } from '../lib/format.js';

  let {
    band,
    staticMode = false,
    currentActor = '',
    onSendMessage = async () => {},
    onEditMessage = async () => false,
    onRemoveMessage = async () => {},
    onOpenPromote = () => {},
  } = $props();

  let showChatDrawer = $state(true);
  let chatInput = $state('');
  let chatReplyTo = $state(null);
  let editing = $state(null);
  let savingEdit = $state(false);

  function editMessage(message) {
    editing = message;
    chatInput = message.body;
    chatReplyTo = null;
  }

  function clearComposer() {
    editing = null;
    chatInput = '';
    chatReplyTo = null;
  }

  async function handleSubmit(e) {
    e.preventDefault();
    if (!chatInput.trim()) return;
    if (editing) {
      if (savingEdit) return;
      savingEdit = true;
      try {
        const saved = await onEditMessage(
          band.conversation.conversation_id,
          editing,
          chatInput.trim(),
        );
        if (saved) clearComposer();
      } finally {
        savingEdit = false;
      }
      return;
    }
    await onSendMessage({
      conversation_id: band.conversation.conversation_id,
      body: chatInput.trim(),
      reply_to: chatReplyTo,
    });
    clearComposer();
  }
</script>

<section class="bottom-band" data-woof-zone="bottom-band">
  <div class="decisions-panel" data-woof-section="adoptions">
    <div class="margin-header">
      <h2 class="margin-title">Decisions &amp; Dissent</h2>
      <span class="margin-subtitle">Calls made + objections kept on record</span
      >
    </div>

    {#if band.adoptions.length > 0}
      {#each band.adoptions as ad}
        <article
          class="card"
          data-woof-record={ad.id}
          data-woof-schema="woof:adoption/v1"
        >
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
          {#each ad.dissent as dis}
            <div class="dissent-box" data-woof-record={dis.id}>
              <strong>Dissent ({shortActor(dis.author)}): {dis.title}</strong>
              <div>{dis.summary}</div>
            </div>
          {/each}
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
        <span class="margin-subtitle"
          >Disposable chatter — promote anything worth keeping</span
        >
      </div>
      <button
        class="btn-quiet"
        type="button"
        onclick={() => (showChatDrawer = !showChatDrawer)}
      >
        {showChatDrawer
          ? 'Hide'
          : `Open (${band.conversation.messages.length})`}
      </button>
    </div>

    {#if showChatDrawer}
      <div class="chat-list">
        {#each band.conversation.messages as msg (msg.id)}
          <div
            class="chat-msg"
            class:tombstone={msg.body === null}
            data-woof-message={msg.id}
          >
            <div class="card-top">
              <strong class="chat-author">{shortActor(msg.author)}</strong>
              <div class="badge-row">
                {#if msg.reply_to}
                  <span class="author-tag">&rsaquo; {msg.reply_to}</span>
                {/if}
                {#if msg.promoted_to.length > 0}
                  <span class="badge revision">Saved to notes</span>
                {/if}
              </div>
            </div>

            {#if msg.body !== null}
              <p class="card-body chat-body">{msg.body}</p>
              {#if !staticMode}
                <div class="card-actions chat-actions">
                  <button
                    class="btn-quiet"
                    type="button"
                    onclick={() => onOpenPromote(msg)}
                  >
                    &uarr; Save to notes
                  </button>
                  <button
                    class="btn-quiet"
                    type="button"
                    disabled={savingEdit}
                    onclick={() => {
                      if (editing) clearComposer();
                      chatReplyTo = msg.id;
                    }}
                  >
                    Reply
                  </button>
                  {#if currentActor === msg.author}
                    <button
                      class="btn-quiet"
                      type="button"
                      disabled={savingEdit}
                      onclick={() => editMessage(msg)}
                    >
                      Edit
                    </button>
                    <button
                      class="btn-quiet"
                      type="button"
                      onclick={() =>
                        onRemoveMessage(band.conversation.conversation_id, msg)}
                    >
                      Delete
                    </button>
                  {/if}
                </div>
              {/if}
            {:else}
              <p class="chat-body">[Deleted by author]</p>
            {/if}
          </div>
        {/each}
        {#if band.conversation.messages.length === 0}
          <p class="epistemic-note">
            Shoutbox is quiet. Drop quick questions here before turning anything
            into a note.
          </p>
        {/if}
      </div>

      {#if !staticMode}
        <form class="chat-composer" onsubmit={handleSubmit}>
          <input
            type="text"
            bind:value={chatInput}
            aria-label={editing ? 'Edit message' : 'Chat message'}
            disabled={savingEdit}
            placeholder={editing
              ? 'Edit your message…'
              : chatReplyTo
                ? `Reply to ${chatReplyTo} as ${shortActor(currentActor)}…`
                : `Chat as ${shortActor(currentActor)}…`}
          />
          {#if chatReplyTo || editing}
            <button
              class="btn"
              type="button"
              disabled={savingEdit}
              onclick={clearComposer}>Cancel</button
            >
          {/if}
          <button class="btn btn-primary" type="submit" disabled={savingEdit}>
            {editing ? 'Save edit' : 'Send'}
          </button>
        </form>
      {/if}
    {/if}
  </div>
</section>
