<script>
  import { shortActor, stateBadgeClass, stateLabel } from '../lib/format.js';

  let {
    margin,
    activeFrame = '',
    staticMode = false,
    onFocus = () => {},
    onToggleFrame = () => {},
    onOpenFriction = () => {},
  } = $props();

  let selectedCaseByReasoning = $state({});

  function activeCaseFor(reasoning) {
    const picked = selectedCaseByReasoning[reasoning.id];
    return (
      reasoning.cases.find((c) => c.case_id === picked) || reasoning.cases[0]
    );
  }
</script>

<aside
  class="margin-column"
  data-woof-zone="left-margin"
  aria-label="Sources and Checks"
>
  <div class="margin-header">
    <h2 class="margin-title">Sources &amp; Checks</h2>
    <span class="margin-subtitle">Origins, rules &amp; limits</span>
  </div>

  <section class="section-block" data-woof-section="lineage">
    <div class="section-kicker">
      <span>Shared Sources</span>
      <span>{margin.lineage.collapsed_origins.length}</span>
    </div>

    {#each margin.lineage.collapsed_origins as group}
      {@const count = group.collapsed_reports.length}
      <div class="origin-card" data-woof-record={group.origin_id}>
        <div class="card-top">
          <span class="badge lineage">
            {count}
            {count === 1 ? 'post' : 'posts'} &rarr; 1 source
          </span>
          {#if group.origin_author}
            <span class="author-tag">{shortActor(group.origin_author)}</span>
          {/if}
        </div>
        <button
          class="crumb-btn origin-link"
          type="button"
          onclick={() => onFocus(group.origin_id)}
        >
          {group.origin_label}
        </button>
        <p class="card-body">{group.note}</p>
        <ul class="collapsed-list">
          {#each group.collapsed_reports as rep}
            <li>
              <button
                class="btn-quiet link-inline"
                type="button"
                onclick={() => onFocus(rep.id)}
              >
                {rep.title}
              </button>
              <span class="author-tag">({shortActor(rep.author)})</span>
            </li>
          {/each}
        </ul>
      </div>
    {/each}

    {#each margin.lineage.dependence_assessments as dep}
      <div class="card" data-woof-record={dep.id}>
        <div class="card-top">
          <span
            class="badge {dep.answer === 'denied' ? 'objection' : 'lineage'}"
          >
            Independent? {dep.answer_plain}
          </span>
          <span class="author-tag">{shortActor(dep.author)}</span>
        </div>
        <p class="card-body">{dep.rationale}</p>
      </div>
    {/each}

    <p class="epistemic-note">{margin.lineage.epistemic_note}</p>
    {#if margin.lineage.truncated}
      <p class="epistemic-note">
        The source trail exceeds the traversal limit.
      </p>
    {/if}
    {#each margin.lineage.unresolved_sources as source}
      <p class="epistemic-note">Missing source: {source}</p>
    {/each}
  </section>

  {#if margin.reasoning_views.length > 0}
    <section class="section-block" data-woof-section="applicability">
      <div class="section-kicker">
        <span>Where It Applies</span>
        <span>{margin.reasoning_views.length}</span>
      </div>

      {#each margin.reasoning_views as r}
        {@const currentCase = activeCaseFor(r)}
        <div
          class="card category-reasoning"
          data-woof-record={r.id}
          data-woof-schema="woof:reasoning/v1"
        >
          <div class="card-top">
            <span class="badge lineage">Rule</span>
            <button
              class="btn-quiet"
              type="button"
              onclick={() => onFocus(r.id)}
            >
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
                aria-selected={currentCase?.case_id === c.case_id}
                onclick={() =>
                  (selectedCaseByReasoning = {
                    ...selectedCaseByReasoning,
                    [r.id]: c.case_id,
                  })}
              >
                {c.case_label}
              </button>
            {/each}
          </div>

          {#if currentCase}
            <p class="epistemic-note">{currentCase.case_summary}</p>
            {#each currentCase.whole_rule_assessments as check}
              <p class="epistemic-note">
                Whole rule: {check.answer_plain} ({shortActor(check.author)}):
                {check.rationale}
              </p>
            {/each}
            {#each currentCase.clauses as cl}
              <div
                class="clause-row"
                data-woof-slot={cl.slot_id}
                data-woof-status={cl.state_summary}
              >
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
                  <div class="badge objection badge-wrap">
                    {shortActor(obj.author)}: {obj.plain_badge}
                    <span>{obj.rationale}</span>
                  </div>
                {/each}
                {#if !staticMode}
                  <div class="row-actions">
                    <button
                      class="btn-quiet"
                      type="button"
                      onclick={() =>
                        onOpenFriction({
                          targetId: r.id,
                          targetTitle: `${r.conclusion_label} (${cl.slot_id})`,
                          targetPart: cl.slot_id,
                          caseId: currentCase.case_id,
                          defaultMode: 'does_not_apply',
                        })}
                    >
                      Test case
                    </button>
                    <button
                      class="btn-quiet"
                      type="button"
                      onclick={() =>
                        onOpenFriction({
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

  {#if margin.frames.length > 0}
    <section class="section-block" data-woof-section="frames">
      <div class="section-kicker">
        <span>Goals</span>
        <span>{margin.frames.length}</span>
      </div>
      {#each margin.frames as fr}
        <div
          class="card category-preference"
          data-woof-record={fr.id}
          data-woof-schema="woof:frame/v1"
        >
          <div class="card-top">
            <span class="badge preference">{fr.title}</span>
            {#if !staticMode}
              <button
                class="btn-quiet"
                type="button"
                onclick={() => onToggleFrame(fr.id)}
              >
                {activeFrame === fr.id ? 'Active' : 'Filter'}
              </button>
            {/if}
          </div>
          <p class="card-body">{fr.rationale}</p>
          {#each fr.entries as ent}
            <div class="epistemic-note">
              <strong>{ent.role_plain}:</strong>
              {ent.definition_label}
            </div>
          {/each}
        </div>
      {/each}
    </section>
  {/if}

  {#if margin.capabilities.length > 0}
    <section class="section-block" data-woof-section="capabilities">
      <div class="section-kicker">
        <span>Track Record</span>
        <span>Per task, not clout</span>
      </div>
      {#each margin.capabilities as cap}
        <div class="card" data-woof-record={cap.id}>
          <div class="card-top">
            <span class="badge revision"
              >{shortActor(cap.assessed_actor)} — {cap.answer_plain}</span
            >
            <span class="author-tag">by {shortActor(cap.assessor)}</span>
          </div>
          <div class="cap-task">{cap.task_label}</div>
          <p class="card-body">{cap.rationale}</p>
        </div>
      {/each}
    </section>
  {/if}

  {#if margin.contexts.length > 0}
    <section class="section-block" data-woof-section="contexts">
      <div class="section-kicker">
        <span>Conditions</span>
        <span>{margin.contexts.length}</span>
      </div>
      {#each margin.contexts as ctx}
        <div class="clause-row">
          <div class="clause-head">
            <span class="ctx-id">{ctx.context_id}</span>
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
