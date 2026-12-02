<script>
  import MarginCard from './MarginCard.svelte';

  let {
    item,
    isStatic = false,
    currentActor = '',
    highlighted = false,
    onCenter = () => {},
    onOpenFriction = () => {},
    onHover = () => {},
  } = $props();

  let expanded = $state(false);

  function badgeClass(cat) {
    if (cat === 'objection') return 'objection';
    if (cat === 'preference') return 'preference';
    if (cat === 'reasoning') return 'lineage';
    return '';
  }

  function shortActor(id) {
    return id?.includes(':') ? id.split(':')[1] : id;
  }
</script>

<article
  class="card category-{item.category} status-{item.status}"
  class:is-highlighted={highlighted}
  data-woof-record={item.id}
  data-woof-kind={item.kind}
  data-woof-schema={item.schema}
  data-woof-anchor={item.target_id}
  data-woof-slot={item.target_part || ''}
  data-woof-status={item.status}
  onmouseenter={() => onHover(item.id)}
  onmouseleave={() => onHover(null)}
>
  <div class="card-top">
    <div style="display:flex; gap:0.3rem; flex-wrap:wrap; align-items:center;">
      <span class="badge {badgeClass(item.category)}">{item.plain_badge}</span>
      {#if item.target_part}
        <span class="badge warn">slot: {item.target_part}</span>
      {/if}
      {#if item.status === 'superseded'}
        <span class="badge revision">Updated</span>
      {:else if item.status === 'withdrawn'}
        <span class="badge warn">Withdrawn</span>
      {:else if item.status === 'withdrawn_and_superseded'}
        <span class="badge warn">Withdrawn &amp; Updated</span>
      {/if}
      {#if item.frame_label}
        <span class="badge preference">Goal: {item.frame_label}</span>
      {/if}
      {#if item.lineage_root_count > 0}
        <span class="badge lineage">Sourced</span>
      {/if}
    </div>
    <span class="author-tag" title={item.author}>{shortActor(item.author)}</span>
  </div>

  <h4 class="card-title">{item.title}</h4>
  <p class="card-body">{item.rationale}</p>

  {#if item.goal_label}
    <div class="epistemic-note">Goal: {item.goal_label}</div>
  {/if}

  {#if item.discussion_ref}
    <div class="epistemic-note">Saved from shoutbox ({item.discussion_ref})</div>
  {/if}

  {#if item.superseded_by?.length > 0}
    {#each item.superseded_by as rev}
      <div class="badge revision" style="justify-content:space-between; width:100%;">
        <span>Updated: {rev.reason}</span>
        {#if rev.related_id}
          <button
            class="btn-quiet"
            type="button"
            onclick={() => onCenter(rev.related_id)}
          >
            Newer &rarr;
          </button>
        {/if}
      </div>
    {/each}
  {/if}

  {#if item.withdrawals?.length > 0}
    {#each item.withdrawals as w}
      <div class="badge warn">Withdrawn: {w.reason}</div>
    {/each}
  {/if}

  <div class="card-actions">
    <button
      class="btn-quiet"
      type="button"
      title="Put this note in the center so its own sources, objections, and edits wrap around it"
      onclick={() => onCenter(item.id)}
    >
      &#8982; Focus
    </button>

    {#if !isStatic}
      <button
        class="btn-quiet"
        type="button"
        onclick={() => onOpenFriction({ targetId: item.id, targetTitle: item.title, targetAuthor: item.author, defaultMode: 'note' })}
      >
        + Reply
      </button>
      {#if currentActor === item.author && item.status === 'active'}
        <button
          class="btn-quiet"
          type="button"
          onclick={() => onOpenFriction({ targetId: item.id, targetTitle: item.title, targetAuthor: item.author, defaultMode: 'update_earlier_take', existingRationale: item.rationale })}
        >
          Update take
        </button>
      {/if}
    {/if}

    {#if item.nested_items?.length > 0}
      <button
        class="btn-quiet"
        type="button"
        style="margin-left:auto;"
        onclick={() => (expanded = !expanded)}
      >
        {expanded ? 'Hide' : 'Show'} {item.nested_items.length} {item.nested_items.length === 1 ? 'reply' : 'replies'}
      </button>
    {:else if item.deeper_count > 0}
      <button
        class="btn-quiet"
        type="button"
        style="margin-left:auto;"
        onclick={() => onCenter(item.id)}
      >
        {item.deeper_count} more &rarr;
      </button>
    {/if}
  </div>

  {#if expanded && item.nested_items?.length > 0}
    <div class="nested-thread">
      {#each item.nested_items as child (child.id)}
        <MarginCard
          item={child}
          {isStatic}
          {currentActor}
          {onCenter}
          {onOpenFriction}
          {onHover}
        />
      {/each}
    </div>
  {/if}
</article>
