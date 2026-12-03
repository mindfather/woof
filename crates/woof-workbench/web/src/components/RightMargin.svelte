<script>
  import { shortActor } from '../lib/format.js';
  import MarginCard from './MarginCard.svelte';

  let {
    margin,
    staticMode = false,
    currentActor = '',
    hoveredExcerptId = null,
    hoveredRecordId = null,
    onHoverExcerpt = () => {},
    onHoverRecord = () => {},
    onFocus = () => {},
    onOpenFriction = () => {},
  } = $props();
</script>

<aside class="margin-column" data-woof-zone="right-margin" aria-label="Commentary">
  <div class="margin-header">
    <h2 class="margin-title">Commentary</h2>
    <span class="margin-subtitle">Notes, pushback &amp; takes</span>
  </div>

  {#if margin.excerpts.length > 0}
    <section class="section-block" data-woof-section="excerpts">
      <div class="section-kicker">
        <span>Quotes</span>
        <span>{margin.excerpts.length}</span>
      </div>
      {#each margin.excerpts as ex (ex.id)}
        <article
          class="card"
          class:is-highlighted={hoveredExcerptId === ex.id}
          data-woof-record={ex.id}
          data-woof-excerpt-card={ex.id}
          onmouseenter={() => onHoverExcerpt(ex.id)}
          onmouseleave={() => onHoverExcerpt(null)}
        >
          <div class="card-top">
            <span class="badge warn">{ex.section || 'Quote'}</span>
            <span class="author-tag">{shortActor(ex.author)}</span>
          </div>
          <blockquote class="quote-snippet">“{ex.quote}”</blockquote>
          <div class="card-actions">
            <button class="btn-quiet" type="button" onclick={() => onFocus(ex.id)}>
              &#8982; Focus
            </button>
            {#if !staticMode}
              <button
                class="btn-quiet"
                type="button"
                onclick={() =>
                  onOpenFriction({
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
                  onCenter={onFocus}
                  {onOpenFriction}
                  onHover={onHoverRecord}
                />
              {/each}
            </div>
          {/if}
        </article>
      {/each}
    </section>
  {/if}

  {#if margin.objections.length > 0}
    <section class="section-block" data-woof-section="objections">
      <div class="section-kicker">
        <span>Objections</span>
        <span>{margin.objections.length}</span>
      </div>
      {#each margin.objections as item (item.id)}
        <MarginCard
          {item}
          isStatic={staticMode}
          {currentActor}
          highlighted={hoveredRecordId === item.id}
          onCenter={onFocus}
          {onOpenFriction}
          onHover={onHoverRecord}
        />
      {/each}
    </section>
  {/if}

  {#if margin.commentary.length > 0}
    <section class="section-block" data-woof-section="commentary">
      <div class="section-kicker">
        <span>Notes</span>
        <span>{margin.commentary.length}</span>
      </div>
      {#each margin.commentary as item (item.id)}
        <MarginCard
          {item}
          isStatic={staticMode}
          {currentActor}
          highlighted={hoveredRecordId === item.id}
          onCenter={onFocus}
          {onOpenFriction}
          onHover={onHoverRecord}
        />
      {/each}
    </section>
  {/if}

  {#if margin.preferences.length > 0}
    <section class="section-block" data-woof-section="preferences">
      <div class="section-kicker">
        <span>Different Goals</span>
        <span>Taste, not error</span>
      </div>
      {#each margin.preferences as item (item.id)}
        <MarginCard
          {item}
          isStatic={staticMode}
          {currentActor}
          highlighted={hoveredRecordId === item.id}
          onCenter={onFocus}
          {onOpenFriction}
          onHover={onHoverRecord}
        />
      {/each}
    </section>
  {/if}

  {#if margin.excerpts.length === 0 && margin.commentary.length === 0 && margin.objections.length === 0 && margin.preferences.length === 0}
    <p class="epistemic-note">No commentary yet.</p>
  {/if}
</aside>
