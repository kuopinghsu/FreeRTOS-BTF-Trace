<template>
  <div
    class="stats-panel"
  >
    <!-- Cursor range scope -->
    <div class="stats-scope-row">
      <div class="stats-scope-top">
        <label
          class="stats-scope-check"
          title="Limit statistics to the time window from C1 through the last cursor"
        >
          <input
            v-model="scopeToCursorsModel"
            type="checkbox"
            :disabled="placedCursorCount < 2"
          >
          Limit to C1–Cn
        </label>
        <div class="stats-scope-actions">
          <button
            type="button"
            class="stats-guide-btn"
            :class="{ open: symptomGuideOpen }"
            title="Open a symptom shortcut to the first Statistics section"
            :aria-expanded="symptomGuideOpen"
            @click="symptomGuideOpen = !symptomGuideOpen"
          >
            Where should I start?
            <span
              class="stats-guide-caret"
              aria-hidden="true"
            >{{ symptomGuideOpen ? '▴' : '▾' }}</span>
          </button>
          <button
            type="button"
            class="stats-icon-btn"
            title="Expand all statistics sections"
            aria-label="Expand all statistics sections"
            @click="expandAllSections"
          >
            <svg
              viewBox="0 0 16 16"
              width="14"
              height="14"
              fill="currentColor"
              aria-hidden="true"
            >
              <path d="M8 2v5H3v1h5v5h1V8h5V7H9V2H8z" />
            </svg>
          </button>
          <button
            type="button"
            class="stats-icon-btn"
            title="Collapse all statistics sections"
            aria-label="Collapse all statistics sections"
            @click="collapseAllSections"
          >
            <svg
              viewBox="0 0 16 16"
              width="14"
              height="14"
              fill="currentColor"
              aria-hidden="true"
            >
              <path d="M2 7h12v2H2z" />
            </svg>
          </button>
          <button
            type="button"
            class="stats-icon-btn"
            :disabled="!sectionOrderIsCustom"
            :title="sectionOrderIsCustom ? 'Reset statistics section order to default' : 'Section order is already the default'"
            aria-label="Reset statistics section order to default"
            @click="resetSectionOrder"
          >
            <svg
              viewBox="0 0 16 16"
              width="14"
              height="14"
              fill="currentColor"
              aria-hidden="true"
            >
              <path d="M8 1.25A6.75 6.75 0 1 0 14.75 8h-1.5A5.25 5.25 0 1 1 8 2.75V5.5L12 3 8 .5v.75z" />
            </svg>
          </button>
        </div>
      </div>
      <span
        class="stats-scope-label"
        :title="showCursorsNotLimitingNote ? 'Cursors are placed, but Limit to C1–Cn is off — Statistics still use the full trace' : ''"
      >{{ scopeRangeDetail }}</span>
      <span
        v-if="activeFilterLabel"
        class="stats-scope-filtered"
        :title="`Statistics reflect the active Filter: ${activeFilterLabel}`"
      >Filtered: {{ activeFilterLabel }}</span>
    </div>

    <!-- Investigation-category filter -->
    <div
      v-if="trace"
      class="stats-cat-filter"
      role="group"
      aria-label="Filter statistics by investigation category"
    >
      <button
        v-for="pill in categoryPills"
        :key="pill.cat"
        type="button"
        class="stats-cat-pill"
        :class="[pill.cls, { on: pill.on }]"
        :aria-pressed="pill.on"
        :title="pill.on ? `Hide ${pill.label} sections` : `Show ${pill.label} sections`"
        @click="toggleStatsCategory(pill.cat)"
      >
        {{ pill.label }}
        <span class="stats-cat-count">{{ pill.count }}</span>
      </button>
      <div class="stats-section-find">
        <input
          ref="sectionFindInputRef"
          v-model="sectionFindQuery"
          type="search"
          class="stats-section-find-input"
          placeholder="Find section…"
          aria-label="Find statistics section"
          autocomplete="off"
          data-demo-target="stats_find"
          @keydown="onSectionFindKeydown"
        >
        <ul
          v-if="sectionFindMatches.length"
          class="stats-section-find-menu"
          role="listbox"
        >
          <li
            v-for="(hit, idx) in sectionFindMatches"
            :key="hit.id"
            role="option"
            class="stats-section-find-item"
            :class="{ active: idx === sectionFindActive, 'is-category': hit.id.startsWith('cat:') }"
            :aria-selected="idx === sectionFindActive"
            @mousedown.prevent="goToStatsSection(hit.id)"
            @mouseenter="sectionFindActive = idx"
          >
            {{ hit.title }}
          </li>
        </ul>
      </div>
      <button
        v-if="categoryFilterActive"
        type="button"
        class="stats-cat-clear"
        title="Show every category"
        @click="showAllStatsCategories"
      >
        Show all
      </button>
    </div>

    <div
      v-if="trace && symptomGuideOpen"
      class="stats-symptom-dropdown"
      role="region"
      aria-label="Where should I start"
    >
      <p
        v-if="recommendedSymptomId"
        class="stats-symptom-rec"
      >
        Recommended from Findings: {{ symptomCard(recommendedSymptomId)?.title }}
      </p>
      <div class="stats-symptom-grid">
        <button
          v-for="card in symptomCards"
          :key="card.id"
          type="button"
          class="stats-symptom-card"
          :disabled="card.disabled"
          :title="card.disabled_reason || (card.path || []).join(' → ')"
          @click="openSymptom(card)"
        >
          <strong>{{ card.title }}</strong>
          <span>{{ (card.path || []).slice(0, 2).join(' → ') }}</span>
        </button>
      </div>
    </div>

    <div
      ref="statsBodyRef"
      class="stats-body"
      @scroll.passive="onStatsBodyScroll"
    >
      <!-- Summary and sections (require loaded trace) -->
      <template v-if="trace">
        <div
          class="stats-summary"
          data-demo-target="stats_summary"
        >
          <div class="summary-line">
            Span: {{ spanStr }}{{ scopeSuffixStr }} | Tasks: {{ summaryTaskCount.toLocaleString('en-US') }}
          </div>
          <div class="summary-line">
            Segments: {{ summarySegCount.toLocaleString('en-US') }} | STI events: {{ summaryStiCount.toLocaleString('en-US') }}
          </div>
          <template v-if="schedulingSummary">
            <div class="stats-sep summary-sep" />
            <div class="summary-line">
              Context switches: {{ schedulingSummary.contextSwitches.toLocaleString('en-US') }}{{ scopeSuffixStr }}
              <template v-if="schedulingSummary.hasGaps">
                | Core gap avg: {{ schedulingSummary.gapAvg }} | max: {{ schedulingSummary.gapMax }}
              </template>
            </div>
          </template>
        </div>
        <div class="stats-sep" />

        <div class="stats-sections-stack">
          <StatsSectionBlock
            v-if="trace?.coreNames?.length > 0"
            :section-id="'cores'"
            :order="sectionOrderIndex('cores')"
            @reorder="onSectionReorder"
          >
            <!-- Core utilization -->
            <StatsSectionHeader
              :section-id="'cores'"
              :collapsed="coresCollapsed"
              :pinned="isSectionPinned('cores')"
              @toggle="toggleSectionCollapse('cores')"
              @toggle-pin="toggleSectionPin('cores')"
              @open-reference="onOpenReference"
            >
              Core Utilization (excl. IDLE/TICK){{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!coresCollapsed">
              <div
                class="stats-util-scroll"
                :style="utilScrollStyle(coreStats.length, 'cores')"
              >
                <LoadBalanceGauge
                  v-if="loadBalanceScore"
                  :score="loadBalanceScore.score"
                  :gini="loadBalanceScore.gini"
                  :stddev="loadBalanceScore.stddev"
                  :amber="loadBalanceScore.amber"
                  :zone="loadBalanceScore.zone"
                />
                <div
                  v-for="cs in coreStats"
                  :key="cs.core"
                  class="core-stat-row"
                >
                  <span class="core-name">{{ cs.core }}</span>
                  <div class="prog-bar">
                    <div
                      class="prog-fill"
                      :style="{ width: clampPct(cs.pct) + '%' }"
                    />
                  </div>
                  <span class="core-pct">{{ cs.pct.toFixed(1) }}%</span>
                </div>
              </div>
              <div
                class="stats-section-resizer"
                role="separator"
                aria-label="Resize core utilization"
                @mousedown="onTableResizeStart('cores', $event, coreStats.length)"
              />
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'core_breakdown'"
            :order="sectionOrderIndex('core_breakdown')"
            @reorder="onSectionReorder"
          >
            <!-- Core time breakdown -->
            <StatsSectionHeader
              :section-id="'core_breakdown'"
              :collapsed="coreBreakdownCollapsed"
              :pinned="isSectionPinned('core_breakdown')"
              @toggle="toggleSectionCollapse('core_breakdown')"
              @toggle-pin="toggleSectionPin('core_breakdown')"
              @open-reference="onOpenReference"
            >
              Core Time Breakdown{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!coreBreakdownCollapsed">
              <div
                v-if="coreTimeBreakdown.length === 0"
                class="range-hint"
              >
                No core segments
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('core_breakdown') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('core_breakdown', 'core')"
                          @click="toggleTableSort('core_breakdown', 'core')"
                        >
                          Core
                        </th>
                        <th
                          :class="thSortClass('core_breakdown', 'active')"
                          @click="toggleTableSort('core_breakdown', 'active')"
                        >
                          Active %
                        </th>
                        <th
                          :class="thSortClass('core_breakdown', 'idle')"
                          @click="toggleTableSort('core_breakdown', 'idle')"
                        >
                          Idle %
                        </th>
                        <th
                          :class="thSortClass('core_breakdown', 'tick')"
                          @click="toggleTableSort('core_breakdown', 'tick')"
                        >
                          Tick %
                        </th>
                        <th
                          :class="thSortClass('core_breakdown', 'gap')"
                          @click="toggleTableSort('core_breakdown', 'gap')"
                        >
                          Gap %
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedCoreTimeBreakdown"
                        :key="row.core"
                        class="stats-table-row clickable"
                        :title="`Switch to Core View and expand ${row.core}`"
                        tabindex="0"
                        @click="emit('coreClick', row.core)"
                        @keydown.enter.prevent="emit('coreClick', row.core)"
                        @keydown.space.prevent="emit('coreClick', row.core)"
                      >
                        <td class="task-col" :title="String(row.core ?? '')">
                          {{ row.core }}
                        </td>
                        <td>{{ (100 * row.activeNs / row.spanNs).toFixed(1) }}%</td>
                        <td>{{ (100 * row.idleNs / row.spanNs).toFixed(1) }}%</td>
                        <td>{{ (100 * row.tickNs / row.spanNs).toFixed(1) }}%</td>
                        <td>{{ (100 * row.gapNs / row.spanNs).toFixed(1) }}%</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize core time breakdown table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('core_breakdown', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            v-if="(trace?.coreNames?.length > 0) || concurrentCoreStats.length"
            :section-id="'concurrency'"
            :order="sectionOrderIndex('concurrency')"
            @reorder="onSectionReorder"
          >
            <!-- Concurrent core active distribution -->
            <StatsSectionHeader
              :section-id="'concurrency'"
              :collapsed="concurrencyCollapsed"
              :pinned="isSectionPinned('concurrency')"
              @toggle="toggleSectionCollapse('concurrency')"
              @toggle-pin="toggleSectionPin('concurrency')"
              @open-reference="onOpenReference"
            >
              Concurrent Core Active Distribution{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!concurrencyCollapsed">
              <div
                v-if="concurrentCoreStats.length === 0"
                class="range-hint"
              >
                No active core intervals
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('concurrency') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('concurrency', 'activeCores')"
                          @click="toggleTableSort('concurrency', 'activeCores')"
                        >
                          Active Cores
                        </th>
                        <th
                          :class="thSortClass('concurrency', 'duration')"
                          @click="toggleTableSort('concurrency', 'duration')"
                        >
                          Duration
                        </th>
                        <th
                          :class="thSortClass('concurrency', 'pct')"
                          @click="toggleTableSort('concurrency', 'pct')"
                        >
                          % of Span
                        </th>
                        <th />
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedConcurrentCoreStats"
                        :key="row.activeCores"
                        class="stats-table-row clickable"
                        :title="`Open interval-duration plot for ${row.activeCores} active core(s)`"
                        tabindex="0"
                        @click="openConcurrencyPlot(row.activeCores)"
                        @keydown.enter.prevent="openConcurrencyPlot(row.activeCores)"
                        @keydown.space.prevent="openConcurrencyPlot(row.activeCores)"
                      >
                        <td class="task-col" :title="String(row.activeCores ?? '')">
                          {{ row.activeCores }}
                        </td>
                        <td>{{ row.duration }}</td>
                        <td>{{ row.pctOfSpan.toFixed(1) }}%</td>
                        <td>
                          <div class="prog-bar">
                            <div
                              class="prog-fill"
                              :style="{ width: clampPct(row.pctOfSpan) + '%' }"
                            />
                          </div>
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize concurrent core active table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('concurrency', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'switch_reason'"
            :order="sectionOrderIndex('switch_reason')"
            @reorder="onSectionReorder"
          >
            <!-- Switch Reason Breakdown (A1) -->
            <StatsSectionHeader
              :section-id="'switch_reason'"
              :collapsed="switchReasonCollapsed"
              :pinned="isSectionPinned('switch_reason')"
              @toggle="toggleSectionCollapse('switch_reason')"
              @toggle-pin="toggleSectionPin('switch_reason')"
              @open-reference="onOpenReference"
            >
              Switch Reason Breakdown{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!switchReasonCollapsed">
              <div
                v-if="switchReasonStats.length === 0"
                class="range-hint"
              >
                No off-CPU switches in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <p class="detail-note">
                  Heuristic: Preempted = another task ran on the core; Blocked = STI take/recv;
                  Suspended = STI suspend; Period = only IDLE ran; Other = no signal.
                </p>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('switch_reason') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('switch_reason', 'name')"
                          @click="toggleTableSort('switch_reason', 'name')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'preempted')"
                          @click="toggleTableSort('switch_reason', 'preempted')"
                        >
                          Preempted
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'blocked')"
                          @click="toggleTableSort('switch_reason', 'blocked')"
                        >
                          Blocked
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'suspended')"
                          @click="toggleTableSort('switch_reason', 'suspended')"
                        >
                          Suspended
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'periodWait')"
                          @click="toggleTableSort('switch_reason', 'periodWait')"
                        >
                          Period
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'unknown')"
                          @click="toggleTableSort('switch_reason', 'unknown')"
                        >
                          Other
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'total')"
                          @click="toggleTableSort('switch_reason', 'total')"
                        >
                          Total
                        </th>
                        <th
                          :class="thSortClass('switch_reason', 'preemptRate')"
                          @click="toggleTableSort('switch_reason', 'preemptRate')"
                        >
                          Preempt/s
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedSwitchReasonStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Highlight ${row.name} on the timeline`"
                        tabindex="0"
                        @click="emit('highlightTask', row.mk)"
                        @keydown.enter.prevent="emit('highlightTask', row.mk)"
                        @keydown.space.prevent="emit('highlightTask', row.mk)"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.preempted }}</td>
                        <td>{{ row.blocked }}</td>
                        <td>{{ row.suspended }}</td>
                        <td>{{ row.periodWait }}</td>
                        <td>{{ row.unknown }}</td>
                        <td>{{ row.total }}</td>
                        <td>{{ fmtRatePerS(row.preemptRate) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize switch reason table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('switch_reason', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'sched_load'"
            :order="sectionOrderIndex('sched_load')"
            @reorder="onSectionReorder"
          >
            <!-- Scheduling Load Over Time (A2 + A9) -->
            <StatsSectionHeader
              :section-id="'sched_load'"
              :collapsed="schedLoadCollapsed"
              :pinned="isSectionPinned('sched_load')"
              @toggle="toggleSectionCollapse('sched_load')"
              @toggle-pin="toggleSectionPin('sched_load')"
              @open-reference="onOpenReference"
            >
              Scheduling Load Over Time{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!schedLoadCollapsed">
              <div
                v-if="schedLoadStats.length === 0"
                class="range-hint"
              >
                No on-CPU slices in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('sched_load') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('sched_load', 'start')"
                          @click="toggleTableSort('sched_load', 'start')"
                        >
                          Time
                        </th>
                        <th
                          :class="thSortClass('sched_load', 'ctx')"
                          @click="toggleTableSort('sched_load', 'ctx')"
                        >
                          Ctx sw
                        </th>
                        <th
                          :class="thSortClass('sched_load', 'ctxPerS')"
                          @click="toggleTableSort('sched_load', 'ctxPerS')"
                        >
                          Ctx sw/s
                        </th>
                        <th
                          :class="thSortClass('sched_load', 'busiestCore')"
                          @click="toggleTableSort('sched_load', 'busiestCore')"
                        >
                          Busiest core
                        </th>
                        <th
                          :class="thSortClass('sched_load', 'sigmaPct')"
                          @click="toggleTableSort('sched_load', 'sigmaPct')"
                        >
                          Util σ
                        </th>
                        <th
                          :class="thSortClass('sched_load', 'lbScore')"
                          @click="toggleTableSort('sched_load', 'lbScore')"
                        >
                          LB score
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedSchedLoadStats"
                        :key="row.start"
                        class="stats-table-row clickable"
                        :title="`Select this time bin on the timeline`"
                        tabindex="0"
                        @click="onSchedLoadRowClick(row)"
                        @keydown.enter.prevent="onSchedLoadRowClick(row)"
                        @keydown.space.prevent="onSchedLoadRowClick(row)"
                      >
                        <td class="task-col" :title="String(fmtTime(row.start) ?? '')">
                          {{ fmtTime(row.start) }}
                        </td>
                        <td>{{ row.ctx }}</td>
                        <td>{{ roundHalfEven(row.ctxPerS).toLocaleString('en-US') }}</td>
                        <td>{{ row.busiestCore || '—' }}</td>
                        <td>{{ toFixedEven(row.sigmaPct, 1) }}%</td>
                        <td>{{ row.lbScore == null ? '—' : roundHalfEven(row.lbScore) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize scheduling load table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('sched_load', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'activation'"
            :order="sectionOrderIndex('activation')"
            @reorder="onSectionReorder"
          >
            <!-- Fitted Periodic Deviation (A3) -->
            <StatsSectionHeader
              :section-id="'activation'"
              :collapsed="activationCollapsed"
              :pinned="isSectionPinned('activation')"
              @toggle="toggleSectionCollapse('activation')"
              @toggle-pin="toggleSectionPin('activation')"
              @open-reference="onOpenReference"
            >
              Fitted Periodic Deviation{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!activationCollapsed">
              <div
                v-if="activationStats.length === 0"
                class="range-hint"
              >
                Need at least 3 activations per periodic task
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <p class="detail-note">
                  Error = distance from a fitted periodic grid (φ + k·T, T = p50 inter-arrival),
                  anchored at the first activation in scope.
                </p>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('activation') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('activation', 'task')"
                          @click="toggleTableSort('activation', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('activation', 'count')"
                          @click="toggleTableSort('activation', 'count')"
                        >
                          Activations
                        </th>
                        <th
                          :class="thSortClass('activation', 'min')"
                          @click="toggleTableSort('activation', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('activation', 'avg')"
                          @click="toggleTableSort('activation', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('activation', 'max')"
                          @click="toggleTableSort('activation', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('activation', 'jitter')"
                          @click="toggleTableSort('activation', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('activation', 'sigma')"
                          @click="toggleTableSort('activation', 'sigma')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('activation', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('activation', 'p50')"
                        >
                          P50
                        </th>
                        <th
                          :class="thSortClass('activation', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('activation', 'p95')"
                        >
                          P95
                        </th>
                        <th
                          :class="thSortClass('activation', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('activation', 'p99')"
                        >
                          P99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedActivationStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Click to view activation-latency distribution for ${row.name}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'activation')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'activation')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'activation')"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.count }}</td>
                        <td>{{ fmtTime(row.minNs) }}</td>
                        <td>{{ fmtTime(row.avgNs) }}</td>
                        <td>{{ fmtTime(row.maxNs) }}</td>
                        <td>{{ fmtTime(row.jitterNs) }}</td>
                        <td>{{ fmtTime(row.sigmaNs) }}</td>
                        <td>{{ fmtTime(row.p50Ns) }}</td>
                        <td>{{ fmtTime(row.p95Ns) }}</td>
                        <td>{{ fmtTime(row.p99Ns) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize activation latency table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('activation', $event)"
                />
                <div
                  v-if="percentileNotes.activation"
                  class="range-hint"
                  data-testid="percentile-note-activation"
                >
                  {{ percentileNotes.activation }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'ready_gap'"
            :order="sectionOrderIndex('ready_gap')"
            @reorder="onSectionReorder"
          >
            <!-- Ready-Gap (Starvation) (A4) -->
            <StatsSectionHeader
              :section-id="'ready_gap'"
              :collapsed="readyGapCollapsed"
              :pinned="isSectionPinned('ready_gap')"
              @toggle="toggleSectionCollapse('ready_gap')"
              @toggle-pin="toggleSectionPin('ready_gap')"
              @open-reference="onOpenReference"
            >
              Ready-Gap (Starvation){{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!readyGapCollapsed">
              <StatsEmptyHint
                v-if="readyGapStats.length === 0"
                v-bind="readyGapEmpty"
                @clear-scope="emit('clear-scope')"
                @clear-filter="emit('clear-filter')"
              />
              <div
                v-else
                class="stats-table-block"
              >
                <p class="detail-note">
                  Off-CPU gaps where the task was arguably runnable: preempted, blocked on a lock,
                  or unattributed. Sleep and period-wait excluded. % preempt is the preempted share.
                </p>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('ready_gap') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('ready_gap', 'task')"
                          @click="toggleTableSort('ready_gap', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('ready_gap', 'count')"
                          @click="toggleTableSort('ready_gap', 'count')"
                        >
                          Gaps
                        </th>
                        <th
                          :class="thSortClass('ready_gap', 'longest')"
                          @click="toggleTableSort('ready_gap', 'longest')"
                        >
                          Longest
                        </th>
                        <th
                          :class="thSortClass('ready_gap', 'total')"
                          @click="toggleTableSort('ready_gap', 'total')"
                        >
                          Total
                        </th>
                        <th
                          :class="thSortClass('ready_gap', 'avg')"
                          @click="toggleTableSort('ready_gap', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('ready_gap', 'p95')"
                          @click="toggleTableSort('ready_gap', 'p95')"
                        >
                          P95
                        </th>
                        <th
                          :class="thSortClass('ready_gap', 'preemptPct')"
                          @click="toggleTableSort('ready_gap', 'preemptPct')"
                        >
                          % preempt
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedReadyGapStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Click to view ready-gap distribution for ${row.name}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'ready_gap')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'ready_gap')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'ready_gap')"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.count }}</td>
                        <td>{{ fmtTime(row.longestNs) }}</td>
                        <td>{{ fmtTime(row.totalNs) }}</td>
                        <td>{{ fmtTime(row.avgNs) }}</td>
                        <td>{{ fmtTime(row.p95Ns) }}</td>
                        <td>{{ roundHalfEven(row.preemptPct) }}%</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize ready-gap table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('ready_gap', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'idle'"
            :order="sectionOrderIndex('idle')"
            @reorder="onSectionReorder"
          >
            <!-- Idle Analysis (A5) -->
            <StatsSectionHeader
              :section-id="'idle'"
              :collapsed="idleCollapsed"
              :pinned="isSectionPinned('idle')"
              @toggle="toggleSectionCollapse('idle')"
              @toggle-pin="toggleSectionPin('idle')"
              @open-reference="onOpenReference"
            >
              Idle Analysis{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!idleCollapsed">
              <div
                v-if="sortedIdleStats.length === 0"
                class="range-hint"
              >
                No idle time in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <p
                  v-if="idleModel.allIdleSpanNs > 0"
                  class="detail-note"
                >
                  Longest all-cores-idle window: {{ fmtTime(idleModel.allIdleSpanNs) }}
                  at {{ fmtTime(idleModel.allIdleStartNs) }}.
                </p>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('idle') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('idle', 'core')"
                          @click="toggleTableSort('idle', 'core')"
                        >
                          Core
                        </th>
                        <th
                          :class="thSortClass('idle', 'total')"
                          @click="toggleTableSort('idle', 'total')"
                        >
                          Idle total
                        </th>
                        <th
                          :class="thSortClass('idle', 'longest')"
                          @click="toggleTableSort('idle', 'longest')"
                        >
                          Longest
                        </th>
                        <th
                          :class="thSortClass('idle', 'fragments')"
                          @click="toggleTableSort('idle', 'fragments')"
                        >
                          Frags
                        </th>
                        <th
                          :class="thSortClass('idle', 'p95')"
                          @click="toggleTableSort('idle', 'p95')"
                        >
                          P95
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedIdleStats"
                        :key="row.core"
                        class="stats-table-row clickable"
                        :title="`Click to view idle-fragment distribution for ${row.core}`"
                        tabindex="0"
                        @click="openIdlePlot(row.core)"
                        @keydown.enter.prevent="openIdlePlot(row.core)"
                        @keydown.space.prevent="openIdlePlot(row.core)"
                      >
                        <td class="task-col" :title="String(row.core ?? '')">
                          {{ row.core }}
                        </td>
                        <td>{{ fmtTime(row.totalNs) }}</td>
                        <td>{{ fmtTime(row.longestNs) }}</td>
                        <td>{{ row.fragments }}</td>
                        <td>{{ fmtTime(row.p95Ns) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize idle analysis table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('idle', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            v-if="trace?.hasSyncObjectInstrumentation"
            :section-id="'sync_level'"
            :order="sectionOrderIndex('sync_level')"
            @reorder="onSectionReorder"
          >
            <!-- Queue Backlog / Semaphore Level (A8) -->
            <StatsSectionHeader
              :section-id="'sync_level'"
              :collapsed="syncLevelCollapsed"
              :pinned="isSectionPinned('sync_level')"
              @toggle="toggleSectionCollapse('sync_level')"
              @toggle-pin="toggleSectionPin('sync_level')"
              @open-reference="onOpenReference"
            >
              Queue Backlog / Semaphore Level{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!syncLevelCollapsed">
              <StatsEmptyHint
                v-if="sortedSyncLevelStats.length === 0"
                v-bind="syncLevelEmpty"
                @clear-scope="emit('clear-scope')"
                @clear-filter="emit('clear-filter')"
              />
              <div
                v-else
                class="stats-table-block"
              >
                <p class="detail-note">
                  Level = give/send minus take/recv, floored at 0. Starved = take/recv attempted on an empty object.
                </p>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('sync_level') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('sync_level', 'label')"
                          @click="toggleTableSort('sync_level', 'label')"
                        >
                          Object
                        </th>
                        <th
                          :class="thSortClass('sync_level', 'kind')"
                          @click="toggleTableSort('sync_level', 'kind')"
                        >
                          Kind
                        </th>
                        <th
                          :class="thSortClass('sync_level', 'maxLevel')"
                          @click="toggleTableSort('sync_level', 'maxLevel')"
                        >
                          Peak
                        </th>
                        <th
                          :class="thSortClass('sync_level', 'timeAtMax')"
                          @click="toggleTableSort('sync_level', 'timeAtMax')"
                        >
                          Time at peak
                        </th>
                        <th
                          :class="thSortClass('sync_level', 'endLevel')"
                          @click="toggleTableSort('sync_level', 'endLevel')"
                        >
                          End level
                        </th>
                        <th
                          :class="thSortClass('sync_level', 'starved')"
                          @click="toggleTableSort('sync_level', 'starved')"
                        >
                          Starved
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedSyncLevelStats"
                        :key="row.key"
                        class="stats-table-row clickable"
                        :title="syncLevelRowTip(row)"
                        tabindex="0"
                        @click="onSyncLevelRowClick(row)"
                        @keydown.enter.prevent="onSyncLevelRowClick(row)"
                        @keydown.space.prevent="onSyncLevelRowClick(row)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ row.kind }}</td>
                        <td>{{ row.maxLevel }}</td>
                        <td>{{ fmtTime(row.timeAtMaxNs) }}</td>
                        <td>{{ row.endLevel }}</td>
                        <td>{{ row.starved }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize sync level table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('sync_level', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            v-if="(trace?.coreNames?.length > 0) || switchOverheadStats.length"
            :section-id="'switch_overhead'"
            :order="sectionOrderIndex('switch_overhead')"
            @reorder="onSectionReorder"
          >
            <!-- Kernel switch overhead -->
            <StatsSectionHeader
              :section-id="'switch_overhead'"
              :collapsed="switchOverheadCollapsed"
              :pinned="isSectionPinned('switch_overhead')"
              @toggle="toggleSectionCollapse('switch_overhead')"
              @toggle-pin="toggleSectionPin('switch_overhead')"
              @open-reference="onOpenReference"
            >
              Kernel Switch Overhead{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!switchOverheadCollapsed">
              <div
                v-if="switchOverheadStats.length === 0"
                class="range-hint"
              >
                No context switches
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('switch_overhead') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('switch_overhead', 'core')"
                          @click="toggleTableSort('switch_overhead', 'core')"
                        >
                          Core
                        </th>
                        <th
                          :class="thSortClass('switch_overhead', 'switches')"
                          @click="toggleTableSort('switch_overhead', 'switches')"
                        >
                          Switches
                        </th>
                        <th
                          :class="thSortClass('switch_overhead', 'min')"
                          @click="toggleTableSort('switch_overhead', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('switch_overhead', 'avg')"
                          @click="toggleTableSort('switch_overhead', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('switch_overhead', 'max')"
                          @click="toggleTableSort('switch_overhead', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('switch_overhead', 'total')"
                          @click="toggleTableSort('switch_overhead', 'total')"
                        >
                          Total Overhead
                        </th>
                        <th
                          :class="thSortClass('switch_overhead', 'pct')"
                          @click="toggleTableSort('switch_overhead', 'pct')"
                        >
                          % of Core
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedSwitchOverheadStats"
                        :key="row.core"
                        class="stats-table-row clickable"
                        :title="`Open switch-overhead plot for ${row.core}`"
                        tabindex="0"
                        @click="openSwitchOverheadPlot(row.core)"
                        @keydown.enter.prevent="openSwitchOverheadPlot(row.core)"
                        @keydown.space.prevent="openSwitchOverheadPlot(row.core)"
                      >
                        <td class="task-col" :title="String(row.core ?? '')">
                          {{ row.core }}
                        </td>
                        <td>{{ row.switches }}</td>
                        <td>{{ row.min }}</td>
                        <td>{{ row.avg }}</td>
                        <td>{{ row.max }}</td>
                        <td>{{ row.total }}</td>
                        <td>{{ row.pctOfCore.toFixed(2) }}%</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize kernel switch overhead table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('switch_overhead', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'tasks'"
            :order="sectionOrderIndex('tasks')"
            @reorder="onSectionReorder"
          >
            <!-- Top tasks -->
            <StatsSectionHeader
              :section-id="'tasks'"
              :collapsed="tasksCollapsed"
              :pinned="isSectionPinned('tasks')"
              @toggle="toggleSectionCollapse('tasks')"
              @toggle-pin="toggleSectionPin('tasks')"
              @open-reference="onOpenReference"
            >
              Top Tasks by CPU (excl. IDLE/TICK){{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!tasksCollapsed">
              <div
                v-if="topTasks.length === 0"
                class="range-hint"
              >
                No user tasks found
              </div>
              <div
                v-else
                class="stats-util-scroll"
                :style="utilScrollStyle(topTasks.length, 'tasks')"
              >
                <div
                  v-for="t in topTasks"
                  :key="t.mk"
                  class="task-stat-row"
                >
                  <button
                    class="task-stat-name task-link"
                    type="button"
                    :title="`Highlight ${t.name} in the timeline`"
                    @click="emit('highlightTask', t.mk)"
                  >
                    {{ t.name }}
                  </button>
                  <div class="prog-bar">
                    <div
                      class="prog-fill task-fill"
                      :style="{ width: clampPct(t.pct) + '%' }"
                    />
                  </div>
                  <span class="task-stat-pct">{{ t.pct.toFixed(1) }}%</span>
                </div>
              </div>
              <div
                v-if="topTasks.length > 0"
                class="stats-section-resizer"
                role="separator"
                aria-label="Resize top tasks"
                @mousedown="onTableResizeStart('tasks', $event, topTasks.length)"
              />
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'health'"
            :order="sectionOrderIndex('health')"
            @reorder="onSectionReorder"
          >
            <!-- Trace health (TICK) -->
            <StatsSectionHeader
              :section-id="'health'"
              demo-target="stats_health"
              :collapsed="healthCollapsed"
              :pinned="isSectionPinned('health')"
              @toggle="toggleSectionCollapse('health')"
              @toggle-pin="toggleSectionPin('health')"
              @open-reference="onOpenReference"
            >
              Trace Health (TICK){{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!healthCollapsed">
              <div
                v-if="!tickHealth.tickCount"
                class="range-hint"
              >
                No STI TICK events
              </div>
              <template v-else>
                <div class="health-banner-row">
                  <div
                    class="health-banner"
                    :class="'health-' + (tickHealthSeverity(tickHealth) === 'warning' ? 'warning' : tickHealth.health)"
                  >
                    {{ tickHealth.health.toUpperCase() }}
                    · <span
                      class="tick-mode-badge"
                      :class="tickHealth.isTickless ? 'tick-mode-tickless' : 'tick-mode-tick'"
                      :title="tickHealth.isTickless
                        ? `Tickless mode detected (interval CV=${(tickHealth.tickCv * 100).toFixed(1)}%): tick intervals vary because the scheduler suppresses ticks during idle periods.`
                        : `Tick mode detected (interval CV=${(tickHealth.tickCv * 100).toFixed(1)}%): tick intervals are constant.`"
                    >{{ tickHealth.isTickless ? 'TICKLESS' : 'TICK' }} · CV {{ (tickHealth.tickCv * 100).toFixed(1) }}%</span>
                    · {{ tickHealth.tickCount.toLocaleString('en-US') }} ticks
                    · avg {{ fmtTime(tickHealth.avgPeriod) }}
                    · max gap {{ fmtTime(tickHealth.maxGap) }}
                  </div>
                  <button
                    v-if="tickHealth.tickCount >= 2"
                    type="button"
                    class="tick-dist-btn"
                    data-demo-target="stats_tick_dist"
                    title="Open tick interval distribution chart"
                    @click="openTickDistPlot"
                  >
                    <svg
                      class="tick-dist-icon"
                      viewBox="0 0 16 16"
                      width="14"
                      height="14"
                      aria-hidden="true"
                    >
                      <path
                        fill="currentColor"
                        d="M1.5 12.5h2.5V8H1.5v4.5zm3.5 0H7.5V5H5v7.5zm3.5 0h2.5V2H8.5v10.5zm3.5 0H14v-5h-2.5v5.5z"
                      />
                    </svg>
                    <span>Tick Distribution…</span>
                  </button>
                </div>
                <div
                  v-if="tickHealth.isTickless"
                  class="range-hint"
                >
                  Tickless mode: tick intervals vary.
                </div>
                <div
                  v-if="tickHealth.largeGaps.length"
                  class="range-hint"
                >
                  {{ tickHealth.largeGaps.length }} large gap(s)
                  · ~{{ tickHealth.missedTicksEstimate }} missed ticks
                </div>
                <div
                  v-if="tickHealth.largeGaps.length"
                  class="stats-table-block"
                >
                  <div
                    class="stats-table-wrap"
                    :style="{ maxHeight: tableHeight('health') + 'px' }"
                  >
                    <table class="stats-table compact">
                      <thead>
                        <tr>
                          <th
                            :class="thSortClass('health', 'start')"
                            @click="toggleTableSort('health', 'start')"
                          >
                            Start
                          </th>
                          <th
                            :class="thSortClass('health', 'end')"
                            @click="toggleTableSort('health', 'end')"
                          >
                            End
                          </th>
                          <th
                            :class="thSortClass('health', 'gap')"
                            @click="toggleTableSort('health', 'gap')"
                          >
                            Gap
                          </th>
                          <th
                            :class="thSortClass('health', 'missed')"
                            @click="toggleTableSort('health', 'missed')"
                          >
                            Missed
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr
                          v-for="(g, i) in sortedTickHealthGaps"
                          :key="i"
                          class="stats-table-row clickable"
                          title="Click to jump to this gap in the timeline"
                          tabindex="0"
                          @keydown.enter.prevent="emit('segmentJump', g.start)"
                          @keydown.space.prevent="emit('segmentJump', g.start)"
                          @click="emit('segmentJump', g.start)"
                        >
                          <td>{{ fmtTime(g.start) }}</td>
                          <td>{{ fmtTime(g.end) }}</td>
                          <td>{{ fmtTime(g.duration) }}</td>
                          <td>{{ g.missedTicks }}</td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                  <div
                    class="stats-section-resizer"
                    role="separator"
                    aria-label="Resize trace health gap table"
                    aria-orientation="horizontal"
                    @mousedown.prevent="onTableResizeStart('health', $event)"
                  />
                </div>
              </template>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'migrations'"
            :order="sectionOrderIndex('migrations')"
            @reorder="onSectionReorder"
          >
            <!-- Core migrations -->
            <StatsSectionHeader
              :section-id="'migrations'"
              :collapsed="migrationCollapsed"
              :pinned="isSectionPinned('migrations')"
              @toggle="toggleSectionCollapse('migrations')"
              @toggle-pin="toggleSectionPin('migrations')"
              @open-reference="onOpenReference"
            >
              Core Migrations{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!migrationCollapsed">
              <StatsEmptyHint
                v-if="migrationStats.length === 0"
                v-bind="migrationEmpty"
                @clear-scope="emit('clear-scope')"
                @clear-filter="emit('clear-filter')"
              />
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  v-if="migrationSummary.hasData"
                  class="migration-summary-strip"
                >
                  <span class="migration-summary-text">{{ migrationSummaryText }}</span>
                  <button
                    v-if="migrationSummary.topTask"
                    type="button"
                    class="migration-summary-btn"
                    title="Open Task × Core for the most migrated task"
                    @click="onMigrationSummaryTask"
                  >
                    Task × Core
                  </button>
                  <button
                    v-if="migrationSummary.topPair"
                    type="button"
                    class="migration-summary-btn"
                    title="Open Core-Pair heatmap"
                    @click="onMigrationSummaryPair"
                  >
                    Core pair
                  </button>
                </div>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('migrations') + 'px' }"
                >
                  <table class="stats-table stats-table-migration">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('migrations', 'task')"
                          @click="toggleTableSort('migrations', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('migrations', 'migr')"
                          @click="toggleTableSort('migrations', 'migr')"
                        >
                          Migr
                        </th>
                        <th
                          :class="thSortClass('migrations', 'rate')"
                          title="Migrations per second of on-CPU time (and per on-CPU tick when TICK events exist)"
                          @click="toggleTableSort('migrations', 'rate')"
                        >
                          Rate
                        </th>
                        <th
                          :class="thSortClass('migrations', 'dwell')"
                          title="Average on-core run time before block, yield, or migration"
                          @click="toggleTableSort('migrations', 'dwell')"
                        >
                          Dwell
                        </th>
                        <th
                          :class="thSortClass('migrations', 'cores')"
                          @click="toggleTableSort('migrations', 'cores')"
                        >
                          Cores
                        </th>
                        <th
                          :class="thSortClass('migrations', 'primary')"
                          @click="toggleTableSort('migrations', 'primary')"
                        >
                          Primary
                        </th>
                        <th
                          :class="thSortClass('migrations', 'ping')"
                          @click="toggleTableSort('migrations', 'ping')"
                        >
                          Ping
                        </th>
                        <th
                          :class="thSortClass('migrations', 'sti')"
                          @click="toggleTableSort('migrations', 'sti')"
                        >
                          STI±
                        </th>
                        <th
                          :class="thSortClass('migrations', 'gapAfter')"
                          title="Average gap between leaving one core and running on the next (zero gaps excluded)"
                          @click="toggleTableSort('migrations', 'gapAfter')"
                        >
                          Gap after
                        </th>
                        <th
                          :class="thSortClass('migrations', 'gapOther')"
                          title="Average off-CPU gap across all of this task's slices, migrations included"
                          @click="toggleTableSort('migrations', 'gapOther')"
                        >
                          Gap (all)
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedMigrationStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Click to view migration dwell/rate/gap distribution for ${row.name}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'mig_dwell')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'mig_dwell')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'mig_dwell')"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.migrations }}</td>
                        <td>{{ row.migrRate }}</td>
                        <td>{{ row.avgDwell }}</td>
                        <td>{{ row.coreCount }}</td>
                        <td>{{ row.primary }} ({{ toFixedEven(row.primaryPct, 0) }}%)</td>
                        <td>{{ row.pingPong }}</td>
                        <td>{{ row.stiNear }}</td>
                        <td>{{ row.gapAfter }}</td>
                        <td>{{ row.gapOther }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize core migrations table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('migrations', $event)"
                />
                <div
                  v-if="migrationBaselineNoteText"
                  class="range-hint"
                  data-testid="migration-baseline-note"
                >
                  {{ migrationBaselineNoteText }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'core_pairs'"
            :order="sectionOrderIndex('core_pairs')"
            @reorder="onSectionReorder"
          >
            <!-- Core-pair migration summary -->
            <StatsSectionHeader
              :section-id="'core_pairs'"
              :collapsed="corePairsCollapsed"
              :pinned="isSectionPinned('core_pairs')"
              @toggle="toggleSectionCollapse('core_pairs')"
              @toggle-pin="toggleSectionPin('core_pairs')"
              @open-reference="onOpenReference"
            >
              Core-Pair Migration Summary{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!corePairsCollapsed">
              <div
                v-if="corePairRows.length === 0"
                class="range-hint"
              >
                No migrations in scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div class="task-core-actions">
                  <span class="task-core-sel">{{ corePairSelectionLabel }}</span>
                  <button
                    type="button"
                    class="migration-summary-btn"
                    :disabled="!corePairSelection"
                    title="Jump to the first migration on this corridor"
                    @click="onCorePairShowEvents"
                  >
                    Show Events
                  </button>
                  <button
                    type="button"
                    class="migration-summary-btn"
                    :disabled="!corePairSelection"
                    title="Filter Timeline to tasks that migrate on this corridor"
                    @click="onCorePairFilterTimeline"
                  >
                    Filter Timeline
                  </button>
                  <button
                    type="button"
                    class="migration-summary-btn"
                    :disabled="!corePairSelection"
                    title="Expand this section and open the Gap/Rate distribution"
                    @click="onCorePairOpenStatistics"
                  >
                    Open Statistics
                  </button>
                </div>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('core_pairs') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('core_pairs', 'from')"
                          @click="toggleTableSort('core_pairs', 'from')"
                        >
                          From
                        </th>
                        <th
                          :class="thSortClass('core_pairs', 'to')"
                          @click="toggleTableSort('core_pairs', 'to')"
                        >
                          To
                        </th>
                        <th
                          :class="thSortClass('core_pairs', 'count')"
                          @click="toggleTableSort('core_pairs', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('core_pairs', 'bounces')"
                          @click="toggleTableSort('core_pairs', 'bounces')"
                        >
                          Bounces
                        </th>
                        <th
                          :class="thSortClass('core_pairs', 'bouncePct')"
                          @click="toggleTableSort('core_pairs', 'bouncePct')"
                        >
                          Bounce %
                        </th>
                        <th
                          :class="thSortClass('core_pairs', 'avgGap')"
                          @click="toggleTableSort('core_pairs', 'avgGap')"
                        >
                          Avg Gap
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedCorePairRows"
                        :key="`${row.fromCore}-${row.toCore}`"
                        class="stats-table-row clickable"
                        :class="{ selected: corePairSelection?.fromCore === row.fromCore && corePairSelection?.toCore === row.toCore }"
                        :title="`Click to inspect ${row.fromCore} → ${row.toCore}`"
                        tabindex="0"
                        @click="selectCorePair(row)"
                        @keydown.enter.prevent="selectCorePair(row)"
                        @keydown.space.prevent="selectCorePair(row)"
                      >
                        <td class="task-col" :title="String(row.fromCore ?? '')">
                          {{ row.fromCore }}
                        </td>
                        <td class="task-col" :title="String(row.toCore ?? '')">
                          {{ row.toCore }}
                        </td>
                        <td>{{ row.count }}</td>
                        <td>{{ row.bounces }}</td>
                        <td>{{ toFixedEven(row.bouncePct, 1) }}%</td>
                        <td>{{ formatMigGapNs(row.avgGapNs) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize core-pair migration table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('core_pairs', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'anomalies'"
            :order="sectionOrderIndex('anomalies')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'anomalies'"
              :collapsed="anomaliesCollapsed"
              :pinned="isSectionPinned('anomalies')"
              @toggle="toggleSectionCollapse('anomalies')"
              @toggle-pin="toggleSectionPin('anomalies')"
              @open-reference="onOpenReference"
            >
              Timeline Anomalies{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!anomaliesCollapsed">
              <div class="stats-tool-row">
                <button
                  type="button"
                  class="stats-tool-btn"
                  :disabled="!aiFeatureEnabled || !anomalyRows.length"
                  :title="!aiFeatureEnabled
                    ? 'Enable AI Assistant in Settings → AI'
                    : !anomalyRows.length
                      ? 'No timeline anomalies in this scope'
                      : 'Open the AI Assistant and investigate the selected or top anomaly'"
                  @click="onInvestigateAnomaly"
                >
                  Investigate…
                </button>
              </div>
              <div
                v-if="anomalyRows.length === 0"
                class="range-hint"
              >
                No timeline anomalies in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('anomalies') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('anomalies', 'time')"
                          @click="toggleTableSort('anomalies', 'time')"
                        >
                          Time
                        </th>
                        <th
                          :class="thSortClass('anomalies', 'kind')"
                          @click="toggleTableSort('anomalies', 'kind')"
                        >
                          Kind
                        </th>
                        <th
                          :class="thSortClass('anomalies', 'task')"
                          @click="toggleTableSort('anomalies', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('anomalies', 'duration')"
                          @click="toggleTableSort('anomalies', 'duration')"
                        >
                          Duration
                        </th>
                        <th
                          :class="thSortClass('anomalies', 'why')"
                          @click="toggleTableSort('anomalies', 'why')"
                        >
                          Why
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(row, i) in sortedAnomalyRows"
                        :key="'an-' + i + row.start"
                        class="stats-table-row clickable"
                        :title="'Zoom and place C1–C2 on this episode'"
                        tabindex="0"
                        @keydown.enter.prevent="onAnomalyRowClick(row)"
                        @keydown.space.prevent="onAnomalyRowClick(row)"
                        @click="onAnomalyRowClick(row)"
                      >
                        <td class="extreme-col">
                          {{ formatTime(row.start, timeScale) }}
                        </td>
                        <td>{{ uxKindLabel(row.kind) }}</td>
                        <td class="task-col" :title="String(row.task ?? '')">
                          {{ row.task }}
                        </td>
                        <td>{{ formatTime(row.duration, timeScale) }}</td>
                        <td>{{ row.reason }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize anomalies table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('anomalies', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'worst'"
            :order="sectionOrderIndex('worst')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'worst'"
              :collapsed="worstCollapsed"
              :pinned="isSectionPinned('worst')"
              @toggle="toggleSectionCollapse('worst')"
              @toggle-pin="toggleSectionPin('worst')"
              @open-reference="onOpenReference"
            >
              Worst Events{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!worstCollapsed">
              <div
                v-if="worstRows.length === 0"
                class="range-hint"
              >
                No episodes in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('worst') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('worst', 'time')"
                          @click="toggleTableSort('worst', 'time')"
                        >
                          Time
                        </th>
                        <th
                          :class="thSortClass('worst', 'kind')"
                          @click="toggleTableSort('worst', 'kind')"
                        >
                          Kind
                        </th>
                        <th
                          :class="thSortClass('worst', 'task')"
                          @click="toggleTableSort('worst', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('worst', 'duration')"
                          @click="toggleTableSort('worst', 'duration')"
                        >
                          Duration
                        </th>
                        <th
                          :class="thSortClass('worst', 'why')"
                          @click="toggleTableSort('worst', 'why')"
                        >
                          Why
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(row, i) in sortedWorstRows"
                        :key="'w-' + i + row.start"
                        class="stats-table-row clickable"
                        :title="'Zoom and place C1–C2 on this episode'"
                        tabindex="0"
                        @keydown.enter.prevent="onUxEventClick(row)"
                        @keydown.space.prevent="onUxEventClick(row)"
                        @click="onUxEventClick(row)"
                      >
                        <td class="extreme-col">
                          {{ formatTime(row.start, timeScale) }}
                        </td>
                        <td>{{ uxKindLabel(row.kind) }}</td>
                        <td class="task-col" :title="String(row.task ?? '')">
                          {{ row.task }}
                        </td>
                        <td>{{ formatTime(row.duration, timeScale) }}</td>
                        <td>{{ row.reason || uxKindLabel(row.kind) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize worst-events table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('worst', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'crit_path'"
            :order="sectionOrderIndex('crit_path')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'crit_path'"
              :collapsed="critPathCollapsed"
              :pinned="isSectionPinned('crit_path')"
              @toggle="toggleSectionCollapse('crit_path')"
              @toggle-pin="toggleSectionPin('crit_path')"
              @open-reference="onOpenReference"
            >
              Critical Path{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!critPathCollapsed">
              <div
                v-if="critPathRows.length === 0"
                class="range-hint"
              >
                Need at least one on-CPU slice
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('crit_path') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('crit_path', 'task')"
                          @click="toggleTableSort('crit_path', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('crit_path', 'duration')"
                          @click="toggleTableSort('crit_path', 'duration')"
                        >
                          Duration
                        </th>
                        <th
                          :class="thSortClass('crit_path', 'exec')"
                          @click="toggleTableSort('crit_path', 'exec')"
                        >
                          Exec
                        </th>
                        <th
                          :class="thSortClass('crit_path', 'preempt')"
                          @click="toggleTableSort('crit_path', 'preempt')"
                        >
                          Preempt
                        </th>
                        <th
                          :class="thSortClass('crit_path', 'wait')"
                          @click="toggleTableSort('crit_path', 'wait')"
                        >
                          Wait
                        </th>
                        <th
                          :class="thSortClass('crit_path', 'mig')"
                          @click="toggleTableSort('crit_path', 'mig')"
                        >
                          Mig
                        </th>
                        <th
                          :class="thSortClass('crit_path', 'other')"
                          @click="toggleTableSort('crit_path', 'other')"
                        >
                          Other
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(row, i) in sortedCritPathRows"
                        :key="'cp-' + i + row.start"
                        class="stats-table-row clickable"
                        tabindex="0"
                        title="Enter: zoom ready→completion window"
                        @keydown.enter.prevent="onCritPathCellClick(row)"
                        @keydown.space.prevent="onCritPathCellClick(row)"
                      >
                        <td
                          class="task-col extreme-col"
                          :title="'Zoom this ready→completion window'"
                          @click="onCritPathCellClick(row)"
                        >
                          {{ row.task }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onCritPathCellClick(row)"
                        >
                          {{ formatTime(row.duration, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onCritPathCellClick(row, 'exec_ev')"
                        >
                          {{ formatTime(row.exec_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onCritPathCellClick(row, 'preempt_ev')"
                        >
                          {{ formatTime(row.preempt_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onCritPathCellClick(row, 'wait_ev')"
                        >
                          {{ formatTime(row.wait_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onCritPathCellClick(row, 'mig_ev')"
                        >
                          {{ formatTime(row.migration_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onCritPathCellClick(row, 'other_ev')"
                        >
                          {{ formatTime(row.other_ns, timeScale) }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize critical-path table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('crit_path', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'patterns'"
            :order="sectionOrderIndex('patterns')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'patterns'"
              :collapsed="patternsCollapsed"
              :pinned="isSectionPinned('patterns')"
              @toggle="toggleSectionCollapse('patterns')"
              @toggle-pin="toggleSectionPin('patterns')"
              @open-reference="onOpenReference"
            >
              Recurring Patterns{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!patternsCollapsed">
              <div
                v-if="patternRows.length === 0"
                class="range-hint"
              >
                No repeating anomaly kinds in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('patterns') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('patterns', 'task')"
                          @click="toggleTableSort('patterns', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('patterns', 'kind')"
                          @click="toggleTableSort('patterns', 'kind')"
                        >
                          Kind
                        </th>
                        <th
                          :class="thSortClass('patterns', 'count')"
                          @click="toggleTableSort('patterns', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('patterns', 'duration')"
                          @click="toggleTableSort('patterns', 'duration')"
                        >
                          Worst
                        </th>
                        <th
                          :class="thSortClass('patterns', 'why')"
                          @click="toggleTableSort('patterns', 'why')"
                        >
                          Why
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(row, i) in sortedPatternRows"
                        :key="'pat-' + i + row.kind"
                        class="stats-table-row clickable"
                        :title="'Jump to the worst instance'"
                        tabindex="0"
                        @keydown.enter.prevent="onUxEventClick(row)"
                        @keydown.space.prevent="onUxEventClick(row)"
                        @click="onUxEventClick(row)"
                      >
                        <td class="task-col" :title="String(row.task ?? '')">
                          {{ row.task }}
                        </td>
                        <td>{{ uxKindLabel(row.kind) }}</td>
                        <td>{{ row.count }}</td>
                        <td>{{ formatTime(row.duration, timeScale) }}</td>
                        <td>{{ row.reason }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize recurring-patterns table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('patterns', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'exec'"
            :order="sectionOrderIndex('exec')"
            @reorder="onSectionReorder"
          >
            <!-- Execution time per slice -->
            <StatsSectionHeader
              :section-id="'exec'"
              :collapsed="execSliceCollapsed"
              :pinned="isSectionPinned('exec')"
              @toggle="toggleSectionCollapse('exec')"
              @toggle-pin="toggleSectionPin('exec')"
              @open-reference="onOpenReference"
            >
              Execution Time Per Slice{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!execSliceCollapsed">
              <div
                v-if="execSliceStats.length === 0 && statsTablesComputing"
                class="range-hint"
              >
                Computing execution times…
              </div>
              <StatsEmptyHint
                v-else-if="execSliceStats.length === 0"
                v-bind="execEmpty"
                @clear-scope="emit('clear-scope')"
                @clear-filter="emit('clear-filter')"
              />
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('exec') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('exec', 'task')"
                          @click="toggleTableSort('exec', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('exec', 'runs')"
                          @click="toggleTableSort('exec', 'runs')"
                        >
                          Runs
                        </th>
                        <th
                          :class="thSortClass('exec', 'cpu')"
                          @click="toggleTableSort('exec', 'cpu')"
                        >
                          CPU%
                        </th>
                        <th
                          :class="thSortClass('exec', 'min')"
                          @click="toggleTableSort('exec', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('exec', 'avg')"
                          @click="toggleTableSort('exec', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('exec', 'max')"
                          @click="toggleTableSort('exec', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('exec', 'jitter')"
                          title="Observed range: maximum minus minimum slice duration"
                          @click="toggleTableSort('exec', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('exec', 'stddev')"
                          title="Population standard deviation of slice durations"
                          @click="toggleTableSort('exec', 'stddev')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('exec', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('exec', 'p50')"
                        >
                          p50
                        </th>
                        <th
                          :class="thSortClass('exec', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('exec', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('exec', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('exec', 'p99')"
                        >
                          p99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedExecSliceStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Open execution-time plot for ${row.name}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'exec')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'exec')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'exec')"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.runs }}</td>
                        <td>{{ toFixedEven(row.cpuPct, 1) }}%</td>
                        <td
                          class="extreme-col"
                          :title="`Jump to shortest slice for ${row.name}`"
                          @click.stop="jumpToSegment(row.mk, 'exec', false)"
                        >
                          {{ row.min }}
                        </td>
                        <td>{{ row.avg }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToSegment(row.mk, 'exec', true)"
                        >
                          {{ row.max }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td>{{ row.jitter }}</td>
                        <td>{{ row.stddev }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'exec', 0.50)"
                        >
                          {{ row.p50 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'exec', 0.95)"
                        >
                          {{ row.p95 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'exec', 0.99)"
                        >
                          {{ row.p99 }} {{ EVIDENCE_GLYPH }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <p
                  v-if="execResolutionNote"
                  class="detail-note"
                >
                  {{ execResolutionNote }}
                </p>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize execution time table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('exec', $event)"
                />
                <div
                  v-if="percentileNotes.exec"
                  class="range-hint"
                  data-testid="percentile-note-exec"
                >
                  {{ percentileNotes.exec }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'block'"
            :order="sectionOrderIndex('block')"
            @reorder="onSectionReorder"
          >
            <!-- Blocking time -->
            <StatsSectionHeader
              :section-id="'block'"
              :collapsed="blockingCollapsed"
              :pinned="isSectionPinned('block')"
              @toggle="toggleSectionCollapse('block')"
              @toggle-pin="toggleSectionPin('block')"
              @open-reference="onOpenReference"
            >
              Off-CPU Gap{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!blockingCollapsed">
              <div
                v-if="blockingStats.length === 0"
                class="range-hint"
              >
                {{ statsTablesComputing ? 'Computing off-CPU gaps…'
                  : statsRange ? 'No off-CPU gaps fully inside cursor range' : 'Need at least 2 activations per task' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('block') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('block', 'task')"
                          @click="toggleTableSort('block', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('block', 'gaps')"
                          @click="toggleTableSort('block', 'gaps')"
                        >
                          Gaps
                        </th>
                        <th
                          :class="thSortClass('block', 'min')"
                          @click="toggleTableSort('block', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('block', 'avg')"
                          @click="toggleTableSort('block', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('block', 'max')"
                          @click="toggleTableSort('block', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('block', 'jitter')"
                          title="Observed range: maximum minus minimum off-CPU gap"
                          @click="toggleTableSort('block', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('block', 'stddev')"
                          title="Population standard deviation of off-CPU gaps"
                          @click="toggleTableSort('block', 'stddev')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('block', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('block', 'p50')"
                        >
                          p50
                        </th>
                        <th
                          :class="thSortClass('block', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('block', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('block', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('block', 'p99')"
                        >
                          p99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedBlockingStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Open blocking-time plot for ${row.name}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'block')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'block')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'block')"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.gaps }}</td>
                        <td
                          class="extreme-col"
                          :title="`Jump to shortest off-CPU gap for ${row.name}`"
                          @click.stop="jumpToSegment(row.mk, 'block', false)"
                        >
                          {{ row.min }}
                        </td>
                        <td>{{ row.avg }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToSegment(row.mk, 'block', true)"
                        >
                          {{ row.max }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td>{{ row.jitter }}</td>
                        <td>{{ row.stddev }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'block', 0.50)"
                        >
                          {{ row.p50 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'block', 0.95)"
                        >
                          {{ row.p95 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'block', 0.99)"
                        >
                          {{ row.p99 }} {{ EVIDENCE_GLYPH }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <p
                  v-if="blockResolutionNote"
                  class="detail-note"
                >
                  {{ blockResolutionNote }}
                </p>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize blocking time table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('block', $event)"
                />
                <div
                  v-if="percentileNotes.block"
                  class="range-hint"
                  data-testid="percentile-note-block"
                >
                  {{ percentileNotes.block }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'dispatch'"
            :order="sectionOrderIndex('dispatch')"
            @reorder="onSectionReorder"
          >
            <!-- Dispatch / scheduling latency -->
            <StatsSectionHeader
              :section-id="'dispatch'"
              :collapsed="dispatchCollapsed"
              :pinned="isSectionPinned('dispatch')"
              @toggle="toggleSectionCollapse('dispatch')"
              @toggle-pin="toggleSectionPin('dispatch')"
              @open-reference="onOpenReference"
            >
              Dispatch / Scheduling Latency{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!dispatchCollapsed">
              <StatsEmptyHint
                v-if="dispatchLatencyStats.length === 0"
                v-bind="dispatchEmpty"
                @clear-scope="emit('clear-scope')"
                @clear-filter="emit('clear-filter')"
              />
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('dispatch') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('dispatch', 'task')"
                          @click="toggleTableSort('dispatch', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'activations')"
                          @click="toggleTableSort('dispatch', 'activations')"
                        >
                          Activations
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'min')"
                          @click="toggleTableSort('dispatch', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'avg')"
                          @click="toggleTableSort('dispatch', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'max')"
                          @click="toggleTableSort('dispatch', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'jitter')"
                          title="Observed range: maximum minus minimum dispatch latency"
                          @click="toggleTableSort('dispatch', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'stddev')"
                          title="Population standard deviation of dispatch latency"
                          @click="toggleTableSort('dispatch', 'stddev')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('dispatch', 'p50')"
                        >
                          p50
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('dispatch', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('dispatch', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('dispatch', 'p99')"
                        >
                          p99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedDispatchLatencyStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Open dispatch-latency plot for ${row.label}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'dispatch')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'dispatch')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'dispatch')"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ row.activations }}</td>
                        <td
                          class="extreme-col"
                          :title="`Jump to shortest dispatch latency for ${row.label}`"
                          @click.stop="jumpToDispatchExtreme(row, false)"
                        >
                          {{ row.min }}
                        </td>
                        <td>{{ row.avg }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToDispatchExtreme(row, true)"
                        >
                          {{ row.max }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td>{{ row.jitter }}</td>
                        <td>{{ row.stddev }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'dispatch', 0.50)"
                        >
                          {{ row.p50 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'dispatch', 0.95)"
                        >
                          {{ row.p95 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'dispatch', 0.99)"
                        >
                          {{ row.p99 }} {{ EVIDENCE_GLYPH }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize dispatch latency table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('dispatch', $event)"
                />
                <div
                  v-if="percentileNotes.dispatch"
                  class="range-hint"
                  data-testid="percentile-note-dispatch"
                >
                  {{ percentileNotes.dispatch }}
                </div>
                <div
                  v-if="dispatchSourceNoteText"
                  class="range-hint"
                  data-testid="dispatch-source-note"
                >
                  {{ dispatchSourceNoteText }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'irq_latency'"
            :order="sectionOrderIndex('irq_latency')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'irq_latency'"
              :collapsed="irqLatencyCollapsed"
              :pinned="isSectionPinned('irq_latency')"
              @toggle="toggleSectionCollapse('irq_latency')"
              @toggle-pin="toggleSectionPin('irq_latency')"
              @open-reference="onOpenReference"
            >
              Interrupt Latency{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!irqLatencyCollapsed">
              <template v-if="irqLatencyStats.length === 0">
                <StatsEmptyHint
                  v-bind="irqLatencyEmpty"
                  @clear-scope="emit('clear-scope')"
                  @clear-filter="emit('clear-filter')"
                />
                <div
                  v-if="irqLatencyRejectedNote"
                  class="range-hint irq-latency-rejected"
                  data-testid="irq-latency-rejected"
                >
                  {{ irqLatencyRejectedNote }}
                </div>
              </template>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('irq_latency') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('irq_latency', 'core')"
                          @click="toggleTableSort('irq_latency', 'core')"
                        >
                          Core
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'irq')"
                          @click="toggleTableSort('irq_latency', 'irq')"
                        >
                          IRQ
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'count')"
                          @click="toggleTableSort('irq_latency', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'min')"
                          @click="toggleTableSort('irq_latency', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'avg')"
                          @click="toggleTableSort('irq_latency', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'p50')"
                          @click="toggleTableSort('irq_latency', 'p50')"
                        >
                          p50
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'p95')"
                          @click="toggleTableSort('irq_latency', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'p99')"
                          @click="toggleTableSort('irq_latency', 'p99')"
                        >
                          p99
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'max')"
                          @click="toggleTableSort('irq_latency', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('irq_latency', 'jitter')"
                          @click="toggleTableSort('irq_latency', 'jitter')"
                        >
                          Jitter
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedIrqLatencyStats"
                        :key="`${row.core}-${row.irq}`"
                        class="stats-table-row clickable"
                        :title="`Open interrupt-latency histogram for ${row.core} IRQ ${row.irq}`"
                        tabindex="0"
                        @click="openIrqLatencyPlot(row)"
                        @keydown.enter.prevent="openIrqLatencyPlot(row)"
                        @keydown.space.prevent="openIrqLatencyPlot(row)"
                      >
                        <td>{{ row.core }}</td>
                        <td>{{ row.irq }}</td>
                        <td>{{ row.count }}</td>
                        <td>{{ formatInterruptLatencyNs(row.minNs) }}</td>
                        <td>{{ formatInterruptLatencyNs(row.avgNs) }}</td>
                        <td>{{ formatInterruptLatencyNs(row.p50Ns) }}</td>
                        <td>{{ formatInterruptLatencyNs(row.p95Ns) }}</td>
                        <td>{{ formatInterruptLatencyNs(row.p99Ns) }}</td>
                        <td>{{ formatInterruptLatencyNs(row.maxNs) }}</td>
                        <td>{{ formatInterruptLatencyNs(row.jitterNs) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize interrupt latency table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('irq_latency', $event)"
                />
                <div
                  class="range-hint"
                  data-testid="irq-latency-note"
                >
                  Duration is ticks × 1e9 / Hz from the STI note. Jitter is Max − Min. Scope uses the trace-write marker time. Click a row to open the histogram.
                </div>
                <div
                  v-if="irqLatencyRejectedNote"
                  class="range-hint irq-latency-rejected"
                  data-testid="irq-latency-rejected"
                >
                  {{ irqLatencyRejectedNote }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'inter'"
            :order="sectionOrderIndex('inter')"
            @reorder="onSectionReorder"
          >
            <!-- Inter-arrival time -->
            <StatsSectionHeader
              :section-id="'inter'"
              :collapsed="interArrivalCollapsed"
              :pinned="isSectionPinned('inter')"
              @toggle="toggleSectionCollapse('inter')"
              @toggle-pin="toggleSectionPin('inter')"
              @open-reference="onOpenReference"
            >
              Inter-Arrival Time{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!interArrivalCollapsed">
              <div
                v-if="interArrivalStats.length === 0"
                class="range-hint"
              >
                {{ statsTablesComputing ? 'Computing inter-arrival times…' : 'Need at least 2 activations per task' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('inter') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('inter', 'task')"
                          @click="toggleTableSort('inter', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('inter', 'runs')"
                          @click="toggleTableSort('inter', 'runs')"
                        >
                          Runs
                        </th>
                        <th
                          :class="thSortClass('inter', 'min')"
                          @click="toggleTableSort('inter', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('inter', 'avg')"
                          @click="toggleTableSort('inter', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('inter', 'max')"
                          @click="toggleTableSort('inter', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('inter', 'jitter')"
                          title="Observed range: maximum minus minimum inter-arrival time"
                          @click="toggleTableSort('inter', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('inter', 'stddev')"
                          title="Population standard deviation of inter-arrival times"
                          @click="toggleTableSort('inter', 'stddev')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('inter', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('inter', 'p50')"
                        >
                          p50
                        </th>
                        <th
                          :class="thSortClass('inter', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('inter', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('inter', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('inter', 'p99')"
                        >
                          p99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedInterArrivalStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Open inter-arrival plot for ${row.name}`"
                        tabindex="0"
                        @click="openTaskPlot(row.mk, 'inter')"
                        @keydown.enter.prevent="openTaskPlot(row.mk, 'inter')"
                        @keydown.space.prevent="openTaskPlot(row.mk, 'inter')"
                      >
                        <td class="task-col" :title="String(row.name ?? '')">
                          {{ row.name }}
                        </td>
                        <td>{{ row.runs }}</td>
                        <td
                          class="extreme-col"
                          :title="`Jump to shortest inter-arrival for ${row.name}`"
                          @click.stop="jumpToSegment(row.mk, 'inter', false)"
                        >
                          {{ row.min }}
                        </td>
                        <td>{{ row.avg }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToSegment(row.mk, 'inter', true)"
                        >
                          {{ row.max }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td>{{ row.jitter }}</td>
                        <td>{{ row.stddev }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'inter', 0.50)"
                        >
                          {{ row.p50 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'inter', 0.95)"
                        >
                          {{ row.p95 }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click.stop="jumpToPercentile(row.mk, 'inter', 0.99)"
                        >
                          {{ row.p99 }} {{ EVIDENCE_GLYPH }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize inter-arrival table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('inter', $event)"
                />
                <div
                  v-if="percentileNotes.inter"
                  class="range-hint"
                  data-testid="percentile-note-inter"
                >
                  {{ percentileNotes.inter }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'period'"
            :order="sectionOrderIndex('period')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'period'"
              :collapsed="periodCollapsed"
              :pinned="isSectionPinned('period')"
              @toggle="toggleSectionCollapse('period')"
              @toggle-pin="toggleSectionPin('period')"
              @open-reference="onOpenReference"
            >
              Period / Jitter{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!periodCollapsed">
              <div
                v-if="periodRows.length === 0"
                class="range-hint"
              >
                Need at least 3 inter-arrival gaps per task
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('period') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('period', 'task')"
                          @click="toggleTableSort('period', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('period', 'n')"
                          @click="toggleTableSort('period', 'n')"
                        >
                          N
                        </th>
                        <th
                          :class="thSortClass('period', 'expected')"
                          @click="toggleTableSort('period', 'expected')"
                        >
                          Expected
                        </th>
                        <th
                          :class="thSortClass('period', 'min')"
                          @click="toggleTableSort('period', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('period', 'avg')"
                          @click="toggleTableSort('period', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('period', 'max')"
                          @click="toggleTableSort('period', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('period', 'p95')"
                          @click="toggleTableSort('period', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('period', 'p99')"
                          @click="toggleTableSort('period', 'p99')"
                        >
                          p99
                        </th>
                        <th
                          :class="thSortClass('period', 'rms')"
                          @click="toggleTableSort('period', 'rms')"
                        >
                          RMS
                        </th>
                        <th
                          :class="thSortClass('period', 'cv')"
                          @click="toggleTableSort('period', 'cv')"
                        >
                          CV
                        </th>
                        <th
                          :class="thSortClass('period', 'missed')"
                          @click="toggleTableSort('period', 'missed')"
                        >
                          Missed
                        </th>
                        <th
                          :class="thSortClass('period', 'extra')"
                          @click="toggleTableSort('period', 'extra')"
                        >
                          Extra
                        </th>
                        <th
                          :class="thSortClass('period', 'burst')"
                          @click="toggleTableSort('period', 'burst')"
                        >
                          Burst
                        </th>
                        <th
                          :class="thSortClass('period', 'spark')"
                          title="Inter-arrival over time"
                          @click="toggleTableSort('period', 'spark')"
                        >
                          Spark
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedPeriodRows"
                        :key="'per-' + row.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        title="Enter: open inter-arrival plot"
                        @keydown.enter.prevent="onPeriodCellClick(row, 'plot')"
                        @keydown.space.prevent="onPeriodCellClick(row, 'plot')"
                      >
                        <td
                          class="task-col extreme-col"
                          :title="'Open inter-arrival plot for ' + row.task"
                          @click="onPeriodCellClick(row, 'plot')"
                        >
                          {{ row.task }}
                        </td>
                        <td>{{ row.n }}</td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'p50_ev')"
                        >
                          {{ formatTime(row.expected_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'min_ev')"
                        >
                          {{ formatTime(row.min_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'p50_ev')"
                        >
                          {{ formatTime(row.avg_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'max_ev')"
                        >
                          {{ formatTime(row.max_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'p95_ev')"
                        >
                          {{ formatTime(row.p95_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'p99_ev')"
                        >
                          {{ formatTime(row.p99_ns, timeScale) }}
                        </td>
                        <td>{{ formatTime(row.rms_ns, timeScale) }}</td>
                        <td>{{ toFixedEven(row.cv * 100, 1) }}%</td>
                        <td
                          class="extreme-col"
                          @click="onPeriodCellClick(row, 'miss_ev')"
                        >
                          {{ row.missed }}
                        </td>
                        <td>{{ row.extra }}</td>
                        <td>{{ row.burst || 0 }}</td>
                        <td class="spark-col">
                          {{ row.spark || '' }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize period table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('period', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'response'"
            :order="sectionOrderIndex('response')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'response'"
              :collapsed="responseCollapsed"
              :pinned="isSectionPinned('response')"
              @toggle="toggleSectionCollapse('response')"
              @toggle-pin="toggleSectionPin('response')"
              @open-reference="onOpenReference"
            >
              Response Time{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!responseCollapsed">
              <div
                v-if="responseRows.length === 0"
                class="range-hint"
              >
                Need at least one on-CPU slice
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('response') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('response', 'task')"
                          @click="toggleTableSort('response', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('response', 'n')"
                          @click="toggleTableSort('response', 'n')"
                        >
                          N
                        </th>
                        <th
                          :class="thSortClass('response', 'min')"
                          @click="toggleTableSort('response', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('response', 'avg')"
                          @click="toggleTableSort('response', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('response', 'max')"
                          @click="toggleTableSort('response', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('response', 'p50')"
                          @click="toggleTableSort('response', 'p50')"
                        >
                          p50
                        </th>
                        <th
                          :class="thSortClass('response', 'p90')"
                          @click="toggleTableSort('response', 'p90')"
                        >
                          p90
                        </th>
                        <th
                          :class="thSortClass('response', 'p95')"
                          @click="toggleTableSort('response', 'p95')"
                        >
                          p95
                        </th>
                        <th
                          :class="thSortClass('response', 'p99')"
                          @click="toggleTableSort('response', 'p99')"
                        >
                          p99
                        </th>
                        <th
                          :class="thSortClass('response', 'p999')"
                          @click="toggleTableSort('response', 'p999')"
                        >
                          p99.9
                        </th>
                        <th
                          :class="thSortClass('response', 'jitter')"
                          @click="toggleTableSort('response', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('response', 'cv')"
                          @click="toggleTableSort('response', 'cv')"
                        >
                          CV
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedResponseRows"
                        :key="'rt-' + row.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        title="Enter: open response plot"
                        @keydown.enter.prevent="onResponseCellClick(row, 'plot')"
                        @keydown.space.prevent="onResponseCellClick(row, 'plot')"
                      >
                        <td
                          class="task-col extreme-col"
                          :title="'Open response plot for ' + row.task"
                          @click="onResponseCellClick(row, 'plot')"
                        >
                          {{ row.task }}
                        </td>
                        <td>{{ row.n }}</td>
                        <td
                          class="extreme-col"
                          @click="onResponseCellClick(row, 'min_ev')"
                        >
                          {{ formatTime(row.min_ns, timeScale) }}
                        </td>
                        <td>{{ formatTime(row.avg_ns, timeScale) }}</td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click="onResponseCellClick(row, 'max_ev')"
                        >
                          {{ formatTime(row.max_ns, timeScale) }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click="onResponseCellClick(row, 'p50_ev')"
                        >
                          {{ formatTime(row.p50_ns, timeScale) }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onResponseCellClick(row, 'p90_ev')"
                        >
                          {{ formatTime(row.p90_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click="onResponseCellClick(row, 'p95_ev')"
                        >
                          {{ formatTime(row.p95_ns, timeScale) }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          :title="EVIDENCE_TOOLTIP"
                          @click="onResponseCellClick(row, 'p99_ev')"
                        >
                          {{ formatTime(row.p99_ns, timeScale) }} {{ EVIDENCE_GLYPH }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onResponseCellClick(row, 'p999_ev')"
                        >
                          {{ formatTime(row.p999_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onResponseCellClick(row, 'worst_ev')"
                        >
                          {{ formatTime(row.jitter_ns, timeScale) }}
                        </td>
                        <td>{{ toFixedEven((row.cv || 0) * 100, 1) }}%</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize response-time table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('response', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'jitter'"
            :order="sectionOrderIndex('jitter')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'jitter'"
              :collapsed="jitterCollapsed"
              :pinned="isSectionPinned('jitter')"
              @toggle="toggleSectionCollapse('jitter')"
              @toggle-pin="toggleSectionPin('jitter')"
              @open-reference="onOpenReference"
            >
              Unified Jitter{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!jitterCollapsed">
              <div
                v-if="jitterRows.length === 0"
                class="range-hint"
              >
                No timing samples in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('jitter') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('jitter', 'task')"
                          @click="toggleTableSort('jitter', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('jitter', 'exec')"
                          @click="toggleTableSort('jitter', 'exec')"
                        >
                          Exec
                        </th>
                        <th
                          :class="thSortClass('jitter', 'execCv')"
                          @click="toggleTableSort('jitter', 'execCv')"
                        >
                          Exec CV
                        </th>
                        <th
                          :class="thSortClass('jitter', 'block')"
                          @click="toggleTableSort('jitter', 'block')"
                        >
                          Block
                        </th>
                        <th
                          :class="thSortClass('jitter', 'blockCv')"
                          @click="toggleTableSort('jitter', 'blockCv')"
                        >
                          Block CV
                        </th>
                        <th
                          :class="thSortClass('jitter', 'inter')"
                          @click="toggleTableSort('jitter', 'inter')"
                        >
                          Inter
                        </th>
                        <th
                          :class="thSortClass('jitter', 'interCv')"
                          @click="toggleTableSort('jitter', 'interCv')"
                        >
                          Inter CV
                        </th>
                        <th
                          :class="thSortClass('jitter', 'response')"
                          @click="toggleTableSort('jitter', 'response')"
                        >
                          Response
                        </th>
                        <th
                          :class="thSortClass('jitter', 'responseCv')"
                          @click="toggleTableSort('jitter', 'responseCv')"
                        >
                          Resp CV
                        </th>
                        <th
                          :class="thSortClass('jitter', 'dispatch')"
                          @click="toggleTableSort('jitter', 'dispatch')"
                        >
                          Dispatch
                        </th>
                        <th
                          :class="thSortClass('jitter', 'dispatchCv')"
                          @click="toggleTableSort('jitter', 'dispatchCv')"
                        >
                          Disp CV
                        </th>
                        <th
                          :class="thSortClass('jitter', 'wakeup')"
                          @click="toggleTableSort('jitter', 'wakeup')"
                        >
                          Wake
                        </th>
                        <th
                          :class="thSortClass('jitter', 'wakeupCv')"
                          @click="toggleTableSort('jitter', 'wakeupCv')"
                        >
                          Wake CV
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedJitterRows"
                        :key="'jit-' + row.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        title="Enter: open execution plot"
                        @keydown.enter.prevent="onJitterCellClick(row, 'exec')"
                        @keydown.space.prevent="onJitterCellClick(row, 'exec')"
                      >
                        <td
                          class="task-col extreme-col"
                          :title="'Open execution plot for ' + row.task"
                          @click="onJitterCellClick(row, 'exec')"
                        >
                          {{ row.task }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'exec')"
                        >
                          {{ formatTime(row.exec_jitter_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'exec')"
                        >
                          {{ toFixedEven((row.exec_cv || 0) * 100, 1) }}%
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'block')"
                        >
                          {{ formatTime(row.block_jitter_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'block')"
                        >
                          {{ toFixedEven((row.block_cv || 0) * 100, 1) }}%
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'inter')"
                        >
                          {{ formatTime(row.inter_jitter_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'inter')"
                        >
                          {{ toFixedEven((row.inter_cv || 0) * 100, 1) }}%
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'response')"
                        >
                          {{ formatTime(row.response_jitter_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'response')"
                        >
                          {{ toFixedEven((row.response_cv || 0) * 100, 1) }}%
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'dispatch')"
                        >
                          {{ formatTime(row.dispatch_jitter_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'dispatch')"
                        >
                          {{ toFixedEven((row.dispatch_cv || 0) * 100, 1) }}%
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'block')"
                        >
                          {{ formatTime(row.wakeup_jitter_ns, timeScale) }}
                        </td>
                        <td
                          class="extreme-col"
                          @click="onJitterCellClick(row, 'block')"
                        >
                          {{ toFixedEven((row.wakeup_cv || 0) * 100, 1) }}%
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize unified-jitter table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('jitter', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'distrib'"
            :order="sectionOrderIndex('distrib')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'distrib'"
              :collapsed="distribCollapsed"
              :pinned="isSectionPinned('distrib')"
              @toggle="toggleSectionCollapse('distrib')"
              @toggle-pin="toggleSectionPin('distrib')"
              @open-reference="onOpenReference"
            >
              Distribution Explorer{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!distribCollapsed">
              <div class="distrib-toolbar">
                <div class="distrib-selectors">
                  <label>
                    Metric
                    <DomSelect
                      v-model="distribKind"
                      :options="distribKindSelectOptions"
                    />
                  </label>
                  <label>
                    Task
                    <DomSelect
                      v-model="distribMk"
                      :options="distribTaskOptions"
                    />
                  </label>
                </div>
                <div class="distrib-actions">
                  <button
                    type="button"
                    class="stats-tool-btn"
                    :disabled="!distribMk"
                    @click="onOpenDistributionPlot"
                  >
                    Open histogram
                  </button>
                  <button
                    type="button"
                    class="stats-tool-btn"
                    :disabled="!aiFeatureEnabled || !distribMk"
                    :title="aiFeatureEnabled
                      ? 'Open the AI Assistant and explain this distribution'
                      : 'Enable AI Assistant in Settings → AI'"
                    @click="queryDistributionWithAi('explorer')"
                  >
                    Query with AI…
                  </button>
                </div>
              </div>
              <div class="range-hint">
                {{ distribSummary }}
              </div>
              <div
                v-if="distribHistogramModel"
                class="distrib-hist plot-card plot-card-histogram"
              >
                <div class="plot-histogram-toolbar">
                  <label class="plot-scale-label">
                    Scale
                    <DomSelect
                      v-model="distribScaleMode"
                      class="plot-scale-select"
                      :options="plotScaleOptions"
                    />
                  </label>
                  <PlotZoomButtons
                    :zoom="distribZoom"
                    name="histogram"
                  />
                  <span
                    class="plot-histogram-caption"
                    :title="distribHistogramModel.caption"
                  >{{ distribHistogramModel.caption }}</span>
                </div>
                <svg
                  :ref="el => { distribSvgEl = el }"
                  class="plot-svg distrib-hist-svg"
                  :class="{ 'is-zoomed': distribZoom.view.value, 'is-dragging': distribZoom.dragging.value }"
                  :viewBox="`0 0 ${distribHistogramModel.width} ${distribHistogramModel.height}`"
                  v-on="distribZoom.listeners"
                >
                  <rect
                    x="0"
                    y="0"
                    :width="distribHistogramModel.width"
                    :height="distribHistogramModel.height"
                    fill="var(--bg)"
                  />
                  <rect
                    v-if="distribHistogramModel.sigmaBand"
                    :x="distribHistogramModel.sigmaBand.x"
                    :y="distribHistogramModel.margin.top"
                    :width="distribHistogramModel.sigmaBand.width"
                    :height="distribHistogramModel.height - distribHistogramModel.margin.top - distribHistogramModel.margin.bottom"
                    fill="#CE93D8"
                    fill-opacity="0.14"
                  />
                  <rect
                    v-for="bar in distribHistogramModel.bars"
                    :key="`dx-bar-${bar.index}-${bar.kind || 'regular'}`"
                    :x="bar.x"
                    :y="bar.y"
                    :width="bar.width"
                    :height="bar.height"
                    :fill="distribHistogramModel.color"
                    :fill-opacity="bar.kind === 'overflow' || bar.kind === 'underflow' ? 0.55 : 0.82"
                  />
                  <polyline
                    v-if="distribHistogramModel.cdfPoints.length > 1"
                    :points="distribHistogramModel.cdfPoints.map(p => `${p.x},${p.y}`).join(' ')"
                    fill="none"
                    stroke="#90CAF9"
                    stroke-width="1.5"
                    stroke-linejoin="round"
                  />
                  <g
                    v-for="refLine in distribHistogramModel.referenceLines"
                    :key="`dx-ref-${refLine.label}`"
                  >
                    <line
                      :x1="refLine.x"
                      :x2="refLine.x"
                      :y1="distribHistogramModel.margin.top"
                      :y2="distribHistogramModel.height - distribHistogramModel.margin.bottom"
                      :stroke="refLine.color"
                      stroke-dasharray="5 5"
                    />
                    <text
                      :x="refLine.nameX"
                      :y="refLine.nameY"
                      fill="var(--fg)"
                      class="plot-ref-text"
                    >
                      {{ refLine.label }}
                    </text>
                  </g>
                  <g
                    v-for="tick in distribHistogramModel.xTicks"
                    :key="`dx-x-${tick.index}`"
                  >
                    <text
                      :x="tick.x"
                      :y="distribHistogramModel.height - 10"
                      text-anchor="middle"
                      fill="var(--fg-dim)"
                      class="plot-axis-text"
                    >
                      {{ tick.label }}
                    </text>
                  </g>
                </svg>
              </div>
              <div
                v-else
                class="range-hint"
              >
                No histogram samples for this metric × task.
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'preemption'"
            :order="sectionOrderIndex('preemption')"
            @reorder="onSectionReorder"
          >
            <!-- Preemption Chain Analysis -->
            <StatsSectionHeader
              :section-id="'preemption'"
              :collapsed="preemptionCollapsed"
              :pinned="isSectionPinned('preemption')"
              @toggle="toggleSectionCollapse('preemption')"
              @toggle-pin="toggleSectionPin('preemption')"
              @open-reference="onOpenReference"
            >
              Preemption Chain Analysis{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!preemptionCollapsed">
              <div
                v-if="preemptionComputing"
                class="range-hint"
              >
                Computing preemption chain…
              </div>
              <div
                v-else-if="preemptionRows.length === 0"
                class="range-hint"
              >
                {{ statsRange ? 'No preemption events in cursor range' : 'No preemption events found (single-task or idle-only trace)' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  v-if="preemptionTruncated"
                  class="range-hint"
                >
                  Showing top {{ PREEMPTION_CHAIN_MAX_ROWS.toLocaleString('en-US') }} pairs by total preemption time.
                </div>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('preemption') + 'px' }"
                >
                  <table class="stats-table stats-table-preemption">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('preemption', 'victim')"
                          @click="toggleTableSort('preemption', 'victim')"
                        >
                          Victim
                        </th>
                        <th
                          :class="thSortClass('preemption', 'preemptor')"
                          @click="toggleTableSort('preemption', 'preemptor')"
                        >
                          Preemptor
                        </th>
                        <th
                          :class="thSortClass('preemption', 'count')"
                          @click="toggleTableSort('preemption', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('preemption', 'total')"
                          @click="toggleTableSort('preemption', 'total')"
                        >
                          Total
                        </th>
                        <th
                          :class="thSortClass('preemption', 'avg')"
                          @click="toggleTableSort('preemption', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('preemption', 'max')"
                          @click="toggleTableSort('preemption', 'max')"
                        >
                          Max
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedPreemptionStats"
                        :key="`${row.mk}-${row.preemptor}`"
                        class="stats-table-row clickable"
                        :title="`Open preemption plot for ${row.victim} ← ${row.preemptor}`"
                        tabindex="0"
                        @click="openPreemptPlot(row.mk, row.preemptor)"
                        @keydown.enter.prevent="openPreemptPlot(row.mk, row.preemptor)"
                        @keydown.space.prevent="openPreemptPlot(row.mk, row.preemptor)"
                      >
                        <td class="task-col" :title="String(row.victim ?? '')">
                          {{ row.victim }}
                        </td>
                        <td class="task-col" :title="String(row.preemptor ?? '')">
                          {{ row.preemptor }}
                        </td>
                        <td>{{ row.count }}</td>
                        <td>{{ row.total }}</td>
                        <td>{{ row.avg }}</td>
                        <td>{{ row.max }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize preemption chain table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('preemption', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'preempt_matrix'"
            :order="sectionOrderIndex('preempt_matrix')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'preempt_matrix'"
              :collapsed="preemptMatrixCollapsed"
              :pinned="isSectionPinned('preempt_matrix')"
              @toggle="toggleSectionCollapse('preempt_matrix')"
              @toggle-pin="toggleSectionPin('preempt_matrix')"
              @open-reference="onOpenReference"
            >
              Preemption Matrix{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!preemptMatrixCollapsed">
              <div
                v-if="!preemptRankRows.length"
                class="range-hint"
              >
                No preemption overlaps in this scope
              </div>
              <template v-else>
                <div class="stats-table-block">
                  <div class="stats-section-subtitle">
                    Preemptor ranking
                  </div>
                  <div
                    class="stats-table-wrap"
                    :style="{ maxHeight: tableHeight('preempt_matrix') + 'px' }"
                  >
                    <table class="stats-table">
                      <thead>
                        <tr>
                          <th
                            :class="thSortClass('preempt_rank', 'task')"
                            @click="toggleTableSort('preempt_rank', 'task')"
                          >
                            Victim
                          </th>
                          <th
                            :class="thSortClass('preempt_rank', 'count')"
                            @click="toggleTableSort('preempt_rank', 'count')"
                          >
                            Count
                          </th>
                          <th
                            :class="thSortClass('preempt_rank', 'total')"
                            @click="toggleTableSort('preempt_rank', 'total')"
                          >
                            Total
                          </th>
                          <th
                            :class="thSortClass('preempt_rank', 'max')"
                            @click="toggleTableSort('preempt_rank', 'max')"
                          >
                            Max
                          </th>
                          <th
                            :class="thSortClass('preempt_rank', 'top')"
                            @click="toggleTableSort('preempt_rank', 'top')"
                          >
                            Top preemptors
                          </th>
                          <th
                            :class="thSortClass('preempt_rank', 'story')"
                            @click="toggleTableSort('preempt_rank', 'story')"
                          >
                            Story
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr
                          v-for="row in sortedPreemptRankRows"
                          :key="'pr-' + row.mk"
                          class="stats-table-row clickable"
                          :title="'Jump to the longest preemption of ' + row.task"
                          tabindex="0"
                          @keydown.enter.prevent="onUxEventClick({ ...row.worst, mk: row.mk, task: row.task })"
                          @keydown.space.prevent="onUxEventClick({ ...row.worst, mk: row.mk, task: row.task })"
                          @click="onUxEventClick({ ...row.worst, mk: row.mk, task: row.task })"
                        >
                          <td class="task-col" :title="String(row.task ?? '')">
                            {{ row.task }}
                          </td>
                          <td>{{ row.count }}</td>
                          <td>{{ formatTime(row.total_ns, timeScale) }}</td>
                          <td>{{ formatTime(row.max_ns, timeScale) }}</td>
                          <td>{{ row.top_label }}</td>
                          <td>{{ row.story }}</td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                </div>
                <div
                  v-if="preemptMatrixModel.tasks.length"
                  class="stats-table-block"
                >
                  <div class="stats-section-subtitle">
                    Victim \ Preemptor
                  </div>
                  <div
                    class="stats-table-wrap"
                    :style="{ maxHeight: tableHeight('preempt_matrix') + 'px' }"
                  >
                    <table class="stats-table">
                      <thead>
                        <tr>
                          <th
                            :class="thSortClass('preempt_matrix', 'victim')"
                            @click="toggleTableSort('preempt_matrix', 'victim')"
                          >
                            Victim \ Preemptor
                          </th>
                          <th
                            v-for="col in preemptMatrixModel.tasks"
                            :key="'pm-h-' + col.mk"
                            :class="thSortClass('preempt_matrix', col.mk)"
                            @click="toggleTableSort('preempt_matrix', col.mk)"
                          >
                            {{ col.task }}
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr
                          v-for="victim in sortedPreemptMatrixTasks"
                          :key="'pm-' + victim.mk"
                          class="stats-table-row clickable"
                          tabindex="0"
                          :title="'Enter: highlight ' + victim.task"
                          @keydown.enter.prevent="emit('highlightTask', victim.mk)"
                          @keydown.space.prevent="emit('highlightTask', victim.mk)"
                        >
                          <td class="task-col" :title="String(victim.task ?? '')">
                            {{ victim.task }}
                          </td>
                          <td
                            v-for="col in preemptMatrixModel.tasks"
                            :key="'pm-' + victim.mk + col.mk"
                            :class="preemptMatrixModel.cells[victim.mk + '|' + col.mk]?.ns ? 'extreme-col' : ''"
                            @click="onPreemptMatrixCellClick(preemptMatrixModel.cells[victim.mk + '|' + col.mk])"
                          >
                            {{
                              victim.mk === col.mk
                                ? '—'
                                : (preemptMatrixModel.cells[victim.mk + '|' + col.mk]?.ns
                                  ? formatTime(preemptMatrixModel.cells[victim.mk + '|' + col.mk].ns, timeScale)
                                  : '—')
                            }}
                          </td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                  <div
                    class="stats-section-resizer"
                    role="separator"
                    aria-label="Resize preemption-matrix table"
                    aria-orientation="horizontal"
                    @mousedown.prevent="onTableResizeStart('preempt_matrix', $event)"
                  />
                </div>
              </template>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            v-if="trace?.hasPriorityInstrumentation"
            :section-id="'priority'"
            :order="sectionOrderIndex('priority')"
            @reorder="onSectionReorder"
          >
            <!-- Priority inheritance -->
            <StatsSectionHeader
              :section-id="'priority'"
              :collapsed="priorityCollapsed"
              :pinned="isSectionPinned('priority')"
              @toggle="toggleSectionCollapse('priority')"
              @toggle-pin="toggleSectionPin('priority')"
              @open-reference="onOpenReference"
            >
              Priority Inheritance{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!priorityCollapsed">
              <div
                v-if="priorityStats.length === 0"
                class="range-hint"
              >
                {{ statsRange ? 'No priority boosts in cursor range' : 'No priority boosts in trace' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('priority') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('priority', 'task')"
                          @click="toggleTableSort('priority', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('priority', 'base')"
                          @click="toggleTableSort('priority', 'base')"
                        >
                          Base
                        </th>
                        <th
                          :class="thSortClass('priority', 'peak')"
                          @click="toggleTableSort('priority', 'peak')"
                        >
                          Peak
                        </th>
                        <th
                          :class="thSortClass('priority', 'boosts')"
                          @click="toggleTableSort('priority', 'boosts')"
                        >
                          Boosts
                        </th>
                        <th
                          :class="thSortClass('priority', 'total')"
                          @click="toggleTableSort('priority', 'total')"
                        >
                          Boosted
                        </th>
                        <th
                          :class="thSortClass('priority', 'invertWorst')"
                          @click="toggleTableSort('priority', 'invertWorst')"
                        >
                          Invert (worst)
                        </th>
                        <th
                          :class="thSortClass('priority', 'invertTotal')"
                          @click="toggleTableSort('priority', 'invertTotal')"
                        >
                          Invert (total)
                        </th>
                        <th
                          :class="thSortClass('priority', 'pattern')"
                          @click="toggleTableSort('priority', 'pattern')"
                        >
                          Pattern
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedPriorityStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :class="{ 'priority-inversion-row': row.inversionCount > 0 }"
                        :title="priorityRowTitle(row)"
                        tabindex="0"
                        @click="onPriorityRowClick(row)"
                        @keydown.enter.prevent="onPriorityRowClick(row)"
                        @keydown.space.prevent="onPriorityRowClick(row)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ row.basePri }}</td>
                        <td>{{ row.peakPri }}</td>
                        <td
                          class="extreme-col"
                          :title="`Click to view boost duration distribution for ${row.label}`"
                          @click.stop="onPriorityBoostsClick(row)"
                        >
                          {{ row.episodeCount }}
                        </td>
                        <td>{{ row.total }}</td>
                        <td>{{ row.invertWorst }}</td>
                        <td>{{ row.invertTotal }}</td>
                        <td>
                          <span
                            class="priority-pattern"
                            :class="{ inversion: row.inversionCount > 0 }"
                          >{{ row.pattern }}</span>
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize priority inheritance table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('priority', $event)"
                />
                <div
                  v-if="priorityHolderNoteText"
                  class="range-hint"
                  data-testid="priority-holder-note"
                >
                  {{ priorityHolderNoteText }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            v-if="trace?.hasSyncObjectInstrumentation"
            :section-id="'sync'"
            :order="sectionOrderIndex('sync')"
            @reorder="onSectionReorder"
          >
            <!-- Mutex / Semaphore pairing -->
            <StatsSectionHeader
              :section-id="'sync'"
              :collapsed="syncCollapsed"
              :pinned="isSectionPinned('sync')"
              @toggle="toggleSectionCollapse('sync')"
              @toggle-pin="toggleSectionPin('sync')"
              @open-reference="onOpenReference"
            >
              Mutex / Semaphore{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!syncCollapsed">
              <div
                v-if="syncStats.length === 0"
                class="range-hint"
              >
                {{ statsRange ? 'No mutex/sem activity in cursor range' : 'No mutex/sem STI events in trace' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('sync') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('sync', 'object')"
                          @click="toggleTableSort('sync', 'object')"
                        >
                          Object
                        </th>
                        <th
                          :class="thSortClass('sync', 'kind')"
                          @click="toggleTableSort('sync', 'kind')"
                        >
                          Kind
                        </th>
                        <th
                          :class="thSortClass('sync', 'holds')"
                          @click="toggleTableSort('sync', 'holds')"
                        >
                          Holds
                        </th>
                        <th
                          :class="thSortClass('sync', 'issues')"
                          @click="toggleTableSort('sync', 'issues')"
                        >
                          Issues
                        </th>
                        <th
                          :class="thSortClass('sync', 'bounces')"
                          title="Number of holds where the mutex lock crossed core boundaries (cache-line bounce)"
                          @click="toggleTableSort('sync', 'bounces')"
                        >
                          Bounces
                        </th>
                        <th
                          :class="thSortClass('sync', 'bouncePct')"
                          title="Share of holds that crossed a core boundary"
                          @click="toggleTableSort('sync', 'bouncePct')"
                        >
                          Bounce %
                        </th>
                        <th
                          :class="thSortClass('sync', 'avg')"
                          @click="toggleTableSort('sync', 'avg')"
                        >
                          Avg hold
                        </th>
                        <th
                          :class="thSortClass('sync', 'p95Hold')"
                          @click="toggleTableSort('sync', 'p95Hold')"
                        >
                          p95 hold
                        </th>
                        <th
                          :class="thSortClass('sync', 'p99Hold')"
                          @click="toggleTableSort('sync', 'p99Hold')"
                        >
                          p99 hold
                        </th>
                        <th
                          :class="thSortClass('sync', 'waiters')"
                          title="Distinct tasks that took the object while an earlier take was still open — recursion or a missing give (whole trace). STI takes mark acquisition, not waiting."
                          @click="toggleTableSort('sync', 'waiters')"
                        >
                          Overlap
                        </th>
                        <th
                          :class="thSortClass('sync', 'maxNest')"
                          title="Deepest simultaneously-open takes (whole trace)"
                          @click="toggleTableSort('sync', 'maxNest')"
                        >
                          MaxNest
                        </th>
                        <th
                          :class="thSortClass('sync', 'status')"
                          @click="toggleTableSort('sync', 'status')"
                        >
                          Status
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedSyncStats"
                        :key="row.key"
                        class="stats-table-row clickable"
                        :class="{ 'sync-issue-row': row.status !== 'ok' }"
                        :title="`Click to view hold-duration distribution for ${row.label}`"
                        tabindex="0"
                        @click="openSyncHoldPlot(row.key)"
                        @keydown.enter.prevent="openSyncHoldPlot(row.key)"
                        @keydown.space.prevent="openSyncHoldPlot(row.key)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ syncKindDisplay(row) }}</td>
                        <td>{{ row.holdCount }}</td>
                        <td>{{ row.issueCount }}</td>
                        <td :class="row.bounceCount > 0 ? 'sev-warning' : ''">
                          {{ row.bounceCount }}
                        </td>
                        <td :class="row.holdCount && row.bouncePct >= 25 ? 'sev-warning' : ''">
                          {{ row.holdCount ? row.bouncePct.toFixed(1) + '%' : '—' }}
                        </td>
                        <td>{{ row.avgHold }}</td>
                        <td>{{ row.p95Hold }}</td>
                        <td>{{ row.p99Hold }}</td>
                        <td>{{ row.waiters }}</td>
                        <td>{{ row.maxNest }}</td>
                        <td :class="syncStatusClass(row.status)">
                          {{ row.statusLabel }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize mutex/semaphore summary table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('sync', $event)"
                />
                <div
                  v-if="syncExclusionNoteText"
                  class="range-hint"
                  data-testid="sync-exclusion-note"
                >
                  {{ syncExclusionNoteText }}
                </div>
                <div
                  v-if="syncIssueDisplay.note"
                  class="range-hint"
                >
                  {{ syncIssueDisplay.note }}
                </div>
                <div
                  v-if="syncIssueList.length"
                  class="stats-table-wrap sync-issues-wrap"
                  :style="{ maxHeight: tableHeight('sync_issues') + 'px' }"
                >
                  <table class="stats-table sync-issues-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('sync_issues', 'object')"
                          @click="toggleTableSort('sync_issues', 'object')"
                        >
                          Object
                        </th>
                        <th
                          :class="thSortClass('sync_issues', 'time')"
                          @click="toggleTableSort('sync_issues', 'time')"
                        >
                          Time
                        </th>
                        <th
                          :class="thSortClass('sync_issues', 'detail')"
                          @click="toggleTableSort('sync_issues', 'detail')"
                        >
                          Detail
                        </th>
                        <th
                          :class="thSortClass('sync_issues', 'issue')"
                          @click="toggleTableSort('sync_issues', 'issue')"
                        >
                          Issue
                        </th>
                        <th
                          :class="thSortClass('sync_issues', 'task')"
                          @click="toggleTableSort('sync_issues', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('sync_issues', 'core')"
                          @click="toggleTableSort('sync_issues', 'core')"
                        >
                          Core
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(iss, idx) in sortedSyncIssueList"
                        :key="`${iss.objKey}-${iss.kind}-${iss.timeNs}-${idx}`"
                        class="clickable-row"
                        tabindex="0"
                        role="button"
                        :title="`Jump, zoom, and annotate at ${fmtTime(iss.timeNs)}`"
                        @click="onSyncIssueClick(iss)"
                        @keydown.enter.prevent="onSyncIssueClick(iss)"
                        @keydown.space.prevent="onSyncIssueClick(iss)"
                      >
                        <td>{{ iss.objKey || '—' }}</td>
                        <td>{{ fmtTime(iss.timeNs) }}</td>
                        <td>{{ iss.detail }}</td>
                        <td :class="syncIssueSeverityClass(iss.severity)">
                          {{ iss.kind }}
                        </td>
                        <td>{{ iss.taskLabel || '—' }}</td>
                        <td>{{ iss.core || '' }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  v-if="syncIssueList.length"
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize mutex/semaphore issues table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('sync_issues', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'wait_owner'"
            :order="sectionOrderIndex('wait_owner')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'wait_owner'"
              :collapsed="waitOwnerCollapsed"
              :pinned="isSectionPinned('wait_owner')"
              @toggle="toggleSectionCollapse('wait_owner')"
              @toggle-pin="toggleSectionPin('wait_owner')"
              @open-reference="onOpenReference"
            >
              Waiter × Owner{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!waitOwnerCollapsed">
              <div
                v-if="!waitOwnerModel.tasks.length"
                class="range-hint"
              >
                No mutex handoffs in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('wait_owner') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('wait_owner', 'waiter')"
                          @click="toggleTableSort('wait_owner', 'waiter')"
                        >
                          Waiter \ Owner
                        </th>
                        <th
                          v-for="owner in waitOwnerModel.tasks"
                          :key="'wo-h-' + owner.mk"
                          :class="thSortClass('wait_owner', owner.mk)"
                          @click="toggleTableSort('wait_owner', owner.mk)"
                        >
                          {{ owner.task }}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="waiter in sortedWaitOwnerTasks"
                        :key="'wo-' + waiter.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        :title="'Enter: highlight ' + waiter.task"
                        @keydown.enter.prevent="emit('highlightTask', waiter.mk)"
                        @keydown.space.prevent="emit('highlightTask', waiter.mk)"
                      >
                        <td class="task-col" :title="String(waiter.task ?? '')">
                          {{ waiter.task }}
                        </td>
                        <td
                          v-for="owner in waitOwnerModel.tasks"
                          :key="'wo-' + waiter.mk + owner.mk"
                          :class="waitOwnerModel.cells[waiter.mk + '|' + owner.mk]?.ns ? 'extreme-col' : ''"
                          @click="onWaitOwnerCellClick(waitOwnerModel.cells[waiter.mk + '|' + owner.mk])"
                        >
                          {{
                            waiter.mk === owner.mk
                              ? '—'
                              : (waitOwnerModel.cells[waiter.mk + '|' + owner.mk]?.ns
                                ? formatTime(waitOwnerModel.cells[waiter.mk + '|' + owner.mk].ns, timeScale)
                                : '—')
                          }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize waiter-owner table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('wait_owner', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'mutex_block'"
            :order="sectionOrderIndex('mutex_block')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'mutex_block'"
              :collapsed="mutexBlockCollapsed"
              :pinned="isSectionPinned('mutex_block')"
              @toggle="toggleSectionCollapse('mutex_block')"
              @toggle-pin="toggleSectionPin('mutex_block')"
              @open-reference="onOpenReference"
            >
              Mutex Blocking{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!mutexBlockCollapsed">
              <div
                v-if="mutexBlockRows.length === 0"
                class="range-hint"
              >
                No mutex waits in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  v-if="allMutexBlockRows.length > mutexBlockRows.length"
                  class="range-hint"
                >
                  Showing top {{ mutexBlockRows.length }} of {{ allMutexBlockRows.length.toLocaleString('en-US') }} pairs by total wait. The exports list all.
                </div>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('mutex_block') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('mutex_block', 'task')"
                          @click="toggleTableSort('mutex_block', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('mutex_block', 'object')"
                          @click="toggleTableSort('mutex_block', 'object')"
                        >
                          Object
                        </th>
                        <th
                          :class="thSortClass('mutex_block', 'owner')"
                          @click="toggleTableSort('mutex_block', 'owner')"
                        >
                          Owner
                        </th>
                        <th
                          :class="thSortClass('mutex_block', 'count')"
                          @click="toggleTableSort('mutex_block', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('mutex_block', 'total')"
                          @click="toggleTableSort('mutex_block', 'total')"
                        >
                          Total
                        </th>
                        <th
                          :class="thSortClass('mutex_block', 'max')"
                          @click="toggleTableSort('mutex_block', 'max')"
                        >
                          Max
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(row, i) in sortedMutexBlockRows"
                        :key="'mb-' + i + row.mk"
                        class="stats-table-row clickable"
                        :title="'Click to view mutex-wait distribution chart'"
                        tabindex="0"
                        @keydown.enter.prevent="onMutexBlockClick(row)"
                        @keydown.space.prevent="onMutexBlockClick(row)"
                        @click="onMutexBlockClick(row)"
                      >
                        <td class="task-col" :title="String(row.task ?? '')">
                          {{ row.task }}
                        </td>
                        <td>{{ row.object }}</td>
                        <td>{{ row.owner }}</td>
                        <td>{{ row.count }}</td>
                        <td>{{ formatTime(row.total_ns, timeScale) }}</td>
                        <td>{{ formatTime(row.max_ns, timeScale) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize mutex-blocking table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('mutex_block', $event)"
                />
              </div>
              <div
                v-if="blockerRows.length"
                class="stats-table-block"
              >
                <div class="stats-section-subtitle">
                  Top blocking contributors
                </div>
                <div class="range-hint">
                  Mutex waits, preemption overlap, and leftover idle gaps.
                </div>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('mutex_block') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('mutex_blockers', 'task')"
                          @click="toggleTableSort('mutex_blockers', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('mutex_blockers', 'mutex')"
                          @click="toggleTableSort('mutex_blockers', 'mutex')"
                        >
                          Mutex
                        </th>
                        <th
                          :class="thSortClass('mutex_blockers', 'preempt')"
                          @click="toggleTableSort('mutex_blockers', 'preempt')"
                        >
                          Preempt
                        </th>
                        <th
                          :class="thSortClass('mutex_blockers', 'idle')"
                          @click="toggleTableSort('mutex_blockers', 'idle')"
                        >
                          Idle
                        </th>
                        <th
                          :class="thSortClass('mutex_blockers', 'total')"
                          @click="toggleTableSort('mutex_blockers', 'total')"
                        >
                          Total
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedBlockerRows"
                        :key="'tb-' + row.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        @keydown.enter.prevent="onUxEventClick({ ...(row.worst || row), mk: row.mk, task: row.task, section: 'mutex_block' })"
                        @keydown.space.prevent="onUxEventClick({ ...(row.worst || row), mk: row.mk, task: row.task, section: 'mutex_block' })"
                        @click="onUxEventClick({ ...(row.worst || row), mk: row.mk, task: row.task, section: 'mutex_block' })"
                      >
                        <td class="task-col" :title="String(row.task ?? '')">
                          {{ row.task }}
                        </td>
                        <td>{{ formatTime(row.mutex_ns, timeScale) }}</td>
                        <td>{{ formatTime(row.preempt_ns, timeScale) }}</td>
                        <td>{{ formatTime(row.idle_ns, timeScale) }}</td>
                        <td>{{ formatTime(row.total_ns, timeScale) }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            v-if="trace?.hasSyncObjectInstrumentation"
            :section-id="'queue'"
            :order="sectionOrderIndex('queue')"
            @reorder="onSectionReorder"
          >
            <!-- Queue pairing -->
            <StatsSectionHeader
              :section-id="'queue'"
              :collapsed="queueCollapsed"
              :pinned="isSectionPinned('queue')"
              @toggle="toggleSectionCollapse('queue')"
              @toggle-pin="toggleSectionPin('queue')"
              @open-reference="onOpenReference"
            >
              Queue{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!queueCollapsed">
              <div
                v-if="queueStats.length === 0"
                class="range-hint"
              >
                {{ statsRange ? 'No queue activity in cursor range' : 'No queue send/recv STI events in trace' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('queue') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('queue', 'object')"
                          @click="toggleTableSort('queue', 'object')"
                        >
                          Object
                        </th>
                        <th
                          :class="thSortClass('queue', 'kind')"
                          @click="toggleTableSort('queue', 'kind')"
                        >
                          Kind
                        </th>
                        <th
                          :class="thSortClass('queue', 'holds')"
                          @click="toggleTableSort('queue', 'holds')"
                        >
                          Holds
                        </th>
                        <th
                          :class="thSortClass('queue', 'issues')"
                          @click="toggleTableSort('queue', 'issues')"
                        >
                          Issues
                        </th>
                        <th
                          :class="thSortClass('queue', 'bounces')"
                          @click="toggleTableSort('queue', 'bounces')"
                        >
                          Bounces
                        </th>
                        <th
                          :class="thSortClass('queue', 'bouncePct')"
                          title="Share of holds that crossed a core boundary"
                          @click="toggleTableSort('queue', 'bouncePct')"
                        >
                          Bounce %
                        </th>
                        <th
                          :class="thSortClass('queue', 'avg')"
                          @click="toggleTableSort('queue', 'avg')"
                        >
                          Avg hold
                        </th>
                        <th
                          :class="thSortClass('queue', 'p95Hold')"
                          @click="toggleTableSort('queue', 'p95Hold')"
                        >
                          p95 hold
                        </th>
                        <th
                          :class="thSortClass('queue', 'p99Hold')"
                          @click="toggleTableSort('queue', 'p99Hold')"
                        >
                          p99 hold
                        </th>
                        <th
                          :class="thSortClass('queue', 'waiters')"
                          title="Distinct tasks that took the object while an earlier take was still open — recursion or a missing give (whole trace). STI takes mark acquisition, not waiting."
                          @click="toggleTableSort('queue', 'waiters')"
                        >
                          Overlap
                        </th>
                        <th
                          :class="thSortClass('queue', 'maxNest')"
                          title="Deepest simultaneously-open takes (whole trace)"
                          @click="toggleTableSort('queue', 'maxNest')"
                        >
                          MaxNest
                        </th>
                        <th
                          :class="thSortClass('queue', 'status')"
                          @click="toggleTableSort('queue', 'status')"
                        >
                          Status
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedQueueStats"
                        :key="row.key"
                        class="stats-table-row clickable"
                        :title="`Click to view hold-duration distribution for ${row.label}`"
                        tabindex="0"
                        @click="openSyncHoldPlot(row.key)"
                        @keydown.enter.prevent="openSyncHoldPlot(row.key)"
                        @keydown.space.prevent="openSyncHoldPlot(row.key)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ syncKindDisplay(row) }}</td>
                        <td>{{ row.holdCount }}</td>
                        <td>{{ row.issueCount }}</td>
                        <td :class="row.bounceCount > 0 ? 'sev-warning' : ''">
                          {{ row.bounceCount ?? 0 }}
                        </td>
                        <td :class="row.holdCount && row.bouncePct >= 25 ? 'sev-warning' : ''">
                          {{ row.holdCount ? row.bouncePct.toFixed(1) + '%' : '—' }}
                        </td>
                        <td>{{ row.avgHold }}</td>
                        <td>{{ row.p95Hold }}</td>
                        <td>{{ row.p99Hold }}</td>
                        <td>{{ row.waiters }}</td>
                        <td>{{ row.maxNest }}</td>
                        <td :class="syncStatusClass(row.status)">
                          {{ row.statusLabel }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize queue table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('queue', $event)"
                />
                <div class="range-hint" data-testid="queue-pairing-note">
                  {{ QUEUE_PAIRING_NOTE }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'lifecycle'"
            :order="sectionOrderIndex('lifecycle')"
            @reorder="onSectionReorder"
          >
            <!-- Task lifecycle -->
            <StatsSectionHeader
              :section-id="'lifecycle'"
              :collapsed="lifecycleCollapsed"
              :pinned="isSectionPinned('lifecycle')"
              @toggle="toggleSectionCollapse('lifecycle')"
              @toggle-pin="toggleSectionPin('lifecycle')"
              @open-reference="onOpenReference"
            >
              Task Lifecycle{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!lifecycleCollapsed">
              <div
                v-if="lifecycleStats.length === 0"
                class="range-hint"
              >
                {{ statsRange
                  ? 'No task lifecycle events in cursor range'
                  : 'No task create/delete/suspend/resume STI events in trace' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('lifecycle') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('lifecycle', 'task')"
                          @click="toggleTableSort('lifecycle', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('lifecycle', 'created')"
                          @click="toggleTableSort('lifecycle', 'created')"
                        >
                          Created
                        </th>
                        <th
                          :class="thSortClass('lifecycle', 'deleted')"
                          @click="toggleTableSort('lifecycle', 'deleted')"
                        >
                          Deleted
                        </th>
                        <th
                          :class="thSortClass('lifecycle', 'suspRes')"
                          @click="toggleTableSort('lifecycle', 'suspRes')"
                        >
                          Susp/Res
                        </th>
                        <th
                          :class="thSortClass('lifecycle', 'alive')"
                          @click="toggleTableSort('lifecycle', 'alive')"
                        >
                          Alive
                        </th>
                        <th
                          :class="thSortClass('lifecycle', 'events')"
                          @click="toggleTableSort('lifecycle', 'events')"
                        >
                          Events
                        </th>
                        <th
                          :class="thSortClass('lifecycle', 'runs')"
                          @click="toggleTableSort('lifecycle', 'runs')"
                        >
                          Runs
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedLifecycleStats"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Click to highlight '${row.label}' in the timeline`"
                        tabindex="0"
                        @click="onLifecycleRowClick(row)"
                        @keydown.enter.prevent="onLifecycleRowClick(row)"
                        @keydown.space.prevent="onLifecycleRowClick(row)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ row.createNs != null ? formatTime(row.createNs, trace.timeScale) : '—' }}</td>
                        <td>{{ row.deleteNs != null ? formatTime(row.deleteNs, trace.timeScale) : '—' }}</td>
                        <td>{{ row.suspendCount }}/{{ row.resumeCount }}</td>
                        <td>{{ formatLifecycleSpan(row.aliveSpanNs, trace.timeScale) }}</td>
                        <td>{{ row.eventCount }}</td>
                        <td>{{ row.runCount }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize task lifecycle table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('lifecycle', $event)"
                />
                <div
                  v-if="suspendedNoteText"
                  class="range-hint"
                  data-testid="suspended-duration-note"
                >
                  {{ suspendedNoteText }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'affinity'"
            :order="sectionOrderIndex('affinity')"
            @reorder="onSectionReorder"
          >
            <!-- Core affinity -->
            <StatsSectionHeader
              :section-id="'affinity'"
              :collapsed="affinityCollapsed"
              :pinned="isSectionPinned('affinity')"
              @toggle="toggleSectionCollapse('affinity')"
              @toggle-pin="toggleSectionPin('affinity')"
              @open-reference="onOpenReference"
            >
              Core Affinity{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!affinityCollapsed">
              <div
                v-if="coreAffinityRows.length === 0"
                class="range-hint"
              >
                No affinity_set events found
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('affinity') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('affinity', 'task')"
                          @click="toggleTableSort('affinity', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('affinity', 'mask')"
                          @click="toggleTableSort('affinity', 'mask')"
                        >
                          Mask
                        </th>
                        <th
                          :class="thSortClass('affinity', 'observed')"
                          @click="toggleTableSort('affinity', 'observed')"
                        >
                          Observed Cores
                        </th>
                        <th
                          :class="thSortClass('affinity', 'violations')"
                          @click="toggleTableSort('affinity', 'violations')"
                        >
                          Violations
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedAffinityRows"
                        :key="row.mk"
                        class="stats-table-row clickable"
                        :title="`Click to highlight '${row.label}' in the timeline`"
                        tabindex="0"
                        @click="emit('highlightTask', row.mk)"
                        @keydown.enter.prevent="emit('highlightTask', row.mk)"
                        @keydown.space.prevent="emit('highlightTask', row.mk)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ row.maskHex }}</td>
                        <td>{{ row.observedCores }}</td>
                        <td :class="row.violations !== '—' ? 'sev-error' : ''">
                          {{ row.violations }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize core affinity table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('affinity', $event)"
                />
                <div
                  v-if="affinityChangeNoteText"
                  class="range-hint"
                  data-testid="affinity-change-note"
                >
                  {{ affinityChangeNoteText }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'task_core'"
            :order="sectionOrderIndex('task_core')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'task_core'"
              :collapsed="taskCoreCollapsed"
              :pinned="isSectionPinned('task_core')"
              @toggle="toggleSectionCollapse('task_core')"
              @toggle-pin="toggleSectionPin('task_core')"
              @open-reference="onOpenReference"
            >
              Task × Core{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!taskCoreCollapsed">
              <div
                v-if="!taskCoreModel.rows.length"
                class="range-hint"
              >
                No on-CPU slices in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div class="task-core-actions">
                  <span class="task-core-sel">{{ taskCoreSelectionLabel }}</span>
                  <button
                    type="button"
                    class="migration-summary-btn"
                    :disabled="!taskCoreSelection?.mk"
                    @click="onTaskCoreHighlight"
                  >
                    Highlight Task
                  </button>
                  <button
                    type="button"
                    class="migration-summary-btn"
                    :disabled="!taskCoreSelection?.mk"
                    @click="onTaskCoreFilter"
                  >
                    Filter Timeline
                  </button>
                  <button
                    type="button"
                    class="migration-summary-btn"
                    :disabled="!taskCoreSelection?.mk"
                    @click="onTaskCoreShowMigrations"
                  >
                    Show Migrations
                  </button>
                </div>
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('task_core') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('task_core', 'task')"
                          @click="toggleTableSort('task_core', 'task')"
                        >
                          Task
                        </th>
                        <th
                          v-for="core in taskCoreModel.cores"
                          :key="'tc-h-' + core"
                          :class="thSortClass('task_core', core)"
                          @click="toggleTableSort('task_core', core)"
                        >
                          {{ core }}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedTaskCoreRows"
                        :key="'tc-' + row.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        title="Enter: jump to first matching slice"
                        @keydown.enter.prevent="onTaskCoreCellClick(row, null)"
                        @keydown.space.prevent="onTaskCoreCellClick(row, null)"
                      >
                        <td
                          class="task-col extreme-col"
                          @click="onTaskCoreCellClick(row, null)"
                        >
                          {{ row.task }}
                        </td>
                        <td
                          v-for="core in taskCoreModel.cores"
                          :key="'tc-' + row.mk + core"
                          :class="row.cells[core]?.ns ? 'extreme-col' : ''"
                          :title="row.cells[core]?.ns
                            ? (formatTime(row.cells[core].ns, timeScale) + ' on ' + core)
                            : ''"
                          @click="onTaskCoreCellClick(row, core)"
                        >
                          {{ row.cells[core]?.ns ? row.cells[core].pct_span.toFixed(1) + '%' : '—' }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize task-core table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('task_core', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'core_time'"
            :order="sectionOrderIndex('core_time')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'core_time'"
              :collapsed="coreTimeCollapsed"
              :pinned="isSectionPinned('core_time')"
              @toggle="toggleSectionCollapse('core_time')"
              @toggle-pin="toggleSectionPin('core_time')"
              @open-reference="onOpenReference"
            >
              Core Utilization Over Time{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!coreTimeCollapsed">
              <div
                v-if="!coreTimeModel.bins.length"
                class="range-hint"
              >
                No on-CPU slices in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('core_time') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('core_time', 'time')"
                          @click="toggleTableSort('core_time', 'time')"
                        >
                          Time
                        </th>
                        <th
                          v-for="core in coreTimeModel.cores"
                          :key="'ct-h-' + core"
                          :class="thSortClass('core_time', core)"
                          @click="toggleTableSort('core_time', core)"
                        >
                          {{ core }}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedCoreTimeBins"
                        :key="'ct-' + row.index"
                        class="stats-table-row clickable"
                        :title="'Zoom this time bin'"
                        tabindex="0"
                        @keydown.enter.prevent="onCoreTimeClick(row)"
                        @keydown.space.prevent="onCoreTimeClick(row)"
                        @click="onCoreTimeClick(row)"
                      >
                        <td class="extreme-col">
                          {{ formatTime(row.start, timeScale) }}
                        </td>
                        <td
                          v-for="core in coreTimeModel.cores"
                          :key="'ct-' + row.index + core"
                        >
                          {{ row.cells[core] ? row.cells[core].pct.toFixed(1) + '%' : '—' }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize core-utilization table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('core_time', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'deadline'"
            :order="sectionOrderIndex('deadline')"
            @reorder="onSectionReorder"
          >
            <!-- Deadlines / CPU budget -->
            <StatsSectionHeader
              :section-id="'deadline'"
              :collapsed="deadlineCollapsed"
              :pinned="isSectionPinned('deadline')"
              @toggle="toggleSectionCollapse('deadline')"
              @toggle-pin="toggleSectionPin('deadline')"
              @open-reference="onOpenReference"
            >
              Deadlines / CPU budget{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!deadlineCollapsed">
              <div class="deadline-settings-hint">
                <template v-if="!hasDeadlineConfig">
                  Configure deadline / CPU budget thresholds in
                </template>
                <template v-else>
                  Edit thresholds in
                </template>
                <button
                  type="button"
                  class="stats-settings-link"
                  title="Open Settings → Display → Analysis thresholds"
                  @click="emit('openSettings', 'display')"
                >
                  Settings → Display
                </button>
                <span> (Analysis thresholds)</span>
              </div>
              <template v-if="hasDeadlineConfig">
                <div
                  v-if="!deadlineViolations.sliceViolations.length && !deadlineViolations.cpuViolations.length"
                  class="range-hint"
                >
                  No violations in scope
                </div>
                <div
                  v-if="deadlineViolations.sliceViolations.length"
                  class="stats-table-block"
                >
                  <div class="stats-section-subtitle">
                    Slice over deadline
                  </div>
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('deadline_slice', 'task')"
                          @click="toggleTableSort('deadline_slice', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('deadline_slice', 'duration')"
                          @click="toggleTableSort('deadline_slice', 'duration')"
                        >
                          Duration
                        </th>
                        <th
                          :class="thSortClass('deadline_slice', 'limit')"
                          @click="toggleTableSort('deadline_slice', 'limit')"
                        >
                          Limit
                        </th>
                        <th
                          :class="thSortClass('deadline_slice', 'over')"
                          @click="toggleTableSort('deadline_slice', 'over')"
                        >
                          Over by
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(v, i) in sortedDeadlineSliceRows"
                        :key="'d'+i"
                        class="stats-table-row clickable"
                        :title="deadlineSliceRowTitle(v)"
                        tabindex="0"
                        @click="onDeadlineSliceClick(v)"
                        @keydown.enter.prevent="onDeadlineSliceClick(v)"
                        @keydown.space.prevent="onDeadlineSliceClick(v)"
                      >
                        <td class="task-col" :title="String(v.label ?? '')">
                          {{ v.label }}
                        </td>
                        <td>{{ v.duration }}</td>
                        <td>{{ v.limit }}</td>
                        <td class="sev-error">
                          {{ v.overBy }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  v-if="deadlineViolations.cpuViolations.length"
                  class="stats-table-block"
                >
                  <div class="stats-section-subtitle">
                    CPU budget exceeded
                  </div>
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('deadline_cpu', 'task')"
                          @click="toggleTableSort('deadline_cpu', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('deadline_cpu', 'cpu')"
                          @click="toggleTableSort('deadline_cpu', 'cpu')"
                        >
                          CPU %
                        </th>
                        <th
                          :class="thSortClass('deadline_cpu', 'budget')"
                          @click="toggleTableSort('deadline_cpu', 'budget')"
                        >
                          Budget
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="(v, i) in sortedDeadlineCpuRows"
                        :key="'c'+i"
                        class="stats-table-row clickable"
                        :title="`Click to highlight '${v.label}' in the timeline`"
                        tabindex="0"
                        @click="emit('highlightTask', v.mk)"
                        @keydown.enter.prevent="emit('highlightTask', v.mk)"
                        @keydown.space.prevent="emit('highlightTask', v.mk)"
                      >
                        <td class="task-col" :title="String(v.label ?? '')">
                          {{ v.label }}
                        </td>
                        <td class="sev-error">
                          {{ v.pct }}%
                        </td>
                        <td>{{ v.budgetPct }}%</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </template>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'task_health'"
            :order="sectionOrderIndex('task_health')"
            @reorder="onSectionReorder"
          >
            <StatsSectionHeader
              :section-id="'task_health'"
              :collapsed="taskHealthCollapsed"
              :pinned="isSectionPinned('task_health')"
              @toggle="toggleSectionCollapse('task_health')"
              @toggle-pin="toggleSectionPin('task_health')"
              @open-reference="onOpenReference"
            >
              Task Health{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!taskHealthCollapsed">
              <div
                v-if="taskHealthRows.length === 0"
                class="range-hint"
              >
                No task slices in this scope
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('task_health') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('task_health', 'task')"
                          @click="toggleTableSort('task_health', 'task')"
                        >
                          Task
                        </th>
                        <th
                          :class="thSortClass('task_health', 'score')"
                          @click="toggleTableSort('task_health', 'score')"
                        >
                          Score
                        </th>
                        <th
                          :class="thSortClass('task_health', 'execution')"
                          @click="toggleTableSort('task_health', 'execution')"
                        >
                          Exec
                        </th>
                        <th
                          :class="thSortClass('task_health', 'blocking')"
                          @click="toggleTableSort('task_health', 'blocking')"
                        >
                          Block
                        </th>
                        <th
                          :class="thSortClass('task_health', 'period')"
                          @click="toggleTableSort('task_health', 'period')"
                        >
                          Period
                        </th>
                        <th
                          :class="thSortClass('task_health', 'migration')"
                          @click="toggleTableSort('task_health', 'migration')"
                        >
                          Mig
                        </th>
                        <th
                          :class="thSortClass('task_health', 'deadline')"
                          @click="toggleTableSort('task_health', 'deadline')"
                        >
                          Deadline
                        </th>
                        <th
                          :class="thSortClass('task_health', 'cpu')"
                          @click="toggleTableSort('task_health', 'cpu')"
                        >
                          CPU
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedTaskHealthRows"
                        :key="'th-' + row.mk"
                        class="stats-table-row clickable"
                        tabindex="0"
                        title="Enter: open related Statistics section"
                        @keydown.enter.prevent="onTaskHealthClick(row, null)"
                        @keydown.space.prevent="onTaskHealthClick(row, null)"
                      >
                        <td
                          class="task-col extreme-col"
                          @click="onTaskHealthClick(row, null)"
                        >
                          {{ row.task }}
                        </td>
                        <td
                          :class="'health-' + healthTone(row.score)"
                          @click="onTaskHealthClick(row, null)"
                        >
                          {{ row.score }}
                        </td>
                        <td
                          v-for="band in ['execution', 'blocking', 'period', 'migration', 'deadline', 'cpu']"
                          :key="'th-' + row.mk + band"
                          :class="'health-' + (row.bands[band] || 'ok')"
                          class="health-mark"
                          @click="onTaskHealthClick(row, band)"
                        >
                          {{ row.marks[band] }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize task-health table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('task_health', $event)"
                />
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'intervals'"
            :order="sectionOrderIndex('intervals')"
            @reorder="onSectionReorder"
          >
            <!-- Interval Analysis -->
            <StatsSectionHeader
              :section-id="'intervals'"
              :collapsed="intervalsCollapsed"
              :pinned="isSectionPinned('intervals')"
              @toggle="toggleSectionCollapse('intervals')"
              @toggle-pin="toggleSectionPin('intervals')"
              @open-reference="onOpenReference"
            >
              Interval Analysis{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!intervalsCollapsed">
              <div
                v-if="intervalStats.length === 0"
                class="range-hint"
              >
                {{ statsRange ? 'No interval data in cursor range' : 'No paired interval_start / interval_stop events in trace' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('intervals') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('intervals', 'id')"
                          @click="toggleTableSort('intervals', 'id')"
                        >
                          ID
                        </th>
                        <th
                          :class="thSortClass('intervals', 'count')"
                          @click="toggleTableSort('intervals', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('intervals', 'min')"
                          @click="toggleTableSort('intervals', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('intervals', 'avg')"
                          @click="toggleTableSort('intervals', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('intervals', 'max')"
                          @click="toggleTableSort('intervals', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('intervals', 'jitter')"
                          @click="toggleTableSort('intervals', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('intervals', 'sigma')"
                          @click="toggleTableSort('intervals', 'sigma')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('intervals', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('intervals', 'p50')"
                        >
                          P50
                        </th>
                        <th
                          :class="thSortClass('intervals', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('intervals', 'p95')"
                        >
                          P95
                        </th>
                        <th
                          :class="thSortClass('intervals', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('intervals', 'p99')"
                        >
                          P99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedIntervalStats"
                        :key="row.id"
                        class="stats-table-row clickable"
                        :title="`Open interval duration plot for ID ${row.id}`"
                        tabindex="0"
                        @click="openIntervalPlot(row.id)"
                        @keydown.enter.prevent="openIntervalPlot(row.id)"
                        @keydown.space.prevent="openIntervalPlot(row.id)"
                      >
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td>{{ row.count }}</td>
                        <td>{{ row.min }}</td>
                        <td>{{ row.avg }}</td>
                        <td>{{ row.max }}</td>
                        <td>{{ row.jitter }}</td>
                        <td>{{ row.sigma }}</td>
                        <td>{{ row.p50 }}</td>
                        <td>{{ row.p95 }}</td>
                        <td>{{ row.p99 }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize interval analysis table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('intervals', $event)"
                />
                <div
                  v-if="percentileNotes.intervals"
                  class="range-hint"
                  data-testid="percentile-note-intervals"
                >
                  {{ percentileNotes.intervals }}
                </div>
                <div
                  v-if="intervalBoundaryNoteText"
                  class="range-hint"
                  data-testid="interval-boundary-note"
                >
                  {{ intervalBoundaryNoteText }}
                </div>
                <div
                  v-if="intervalExecNoteText"
                  class="range-hint"
                  data-testid="interval-exec-note"
                >
                  {{ intervalExecNoteText }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
          <StatsSectionBlock
            :section-id="'tags'"
            :order="sectionOrderIndex('tags')"
            @reorder="onSectionReorder"
          >
            <!-- Tag Analysis -->
            <StatsSectionHeader
              :section-id="'tags'"
              :collapsed="tagsCollapsed"
              :pinned="isSectionPinned('tags')"
              @toggle="toggleSectionCollapse('tags')"
              @toggle-pin="toggleSectionPin('tags')"
              @open-reference="onOpenReference"
            >
              Tag Analysis{{ scopeSuffixStr }}
            </StatsSectionHeader>
            <template v-if="!tagsCollapsed">
              <div
                v-if="tagStats.length === 0"
                class="range-hint"
              >
                {{ statsRange ? 'No tag samples in cursor range' : 'No tag0_event … tag7_event STI samples in trace' }}
              </div>
              <div
                v-else
                class="stats-table-block"
              >
                <div
                  class="stats-table-wrap"
                  :style="{ maxHeight: tableHeight('tags') + 'px' }"
                >
                  <table class="stats-table">
                    <thead>
                      <tr>
                        <th
                          :class="thSortClass('tags', 'tag')"
                          @click="toggleTableSort('tags', 'tag')"
                        >
                          Channel
                        </th>
                        <th>Label</th>
                        <th>Representation</th>
                        <th
                          :class="thSortClass('tags', 'count')"
                          @click="toggleTableSort('tags', 'count')"
                        >
                          Count
                        </th>
                        <th
                          :class="thSortClass('tags', 'min')"
                          @click="toggleTableSort('tags', 'min')"
                        >
                          Min
                        </th>
                        <th
                          :class="thSortClass('tags', 'avg')"
                          @click="toggleTableSort('tags', 'avg')"
                        >
                          Avg
                        </th>
                        <th
                          :class="thSortClass('tags', 'max')"
                          @click="toggleTableSort('tags', 'max')"
                        >
                          Max
                        </th>
                        <th
                          :class="thSortClass('tags', 'jitter')"
                          @click="toggleTableSort('tags', 'jitter')"
                        >
                          Jitter
                        </th>
                        <th
                          :class="thSortClass('tags', 'sigma')"
                          @click="toggleTableSort('tags', 'sigma')"
                        >
                          σ
                        </th>
                        <th
                          :class="thSortClass('tags', 'p50')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('tags', 'p50')"
                        >
                          P50
                        </th>
                        <th
                          :class="thSortClass('tags', 'p95')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('tags', 'p95')"
                        >
                          P95
                        </th>
                        <th
                          :class="thSortClass('tags', 'p99')"
                          :title="PERCENTILE_METHOD_NOTE"
                          @click="toggleTableSort('tags', 'p99')"
                        >
                          P99
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="row in sortedTagStats"
                        :key="row.channel"
                        class="stats-table-row clickable"
                        :title="`Open tag value plot for ${row.label}`"
                        tabindex="0"
                        @click="openTagPlot(row.channel)"
                        @keydown.enter.prevent="openTagPlot(row.channel)"
                        @keydown.space.prevent="openTagPlot(row.channel)"
                      >
                        <td>{{ row.channel }}</td>
                        <td class="task-col" :title="String(row.label ?? '')">
                          {{ row.label }}
                        </td>
                        <td
                          @click.stop
                          @keydown.stop
                        >
                          <TagFormatControl
                            :channel="row.channel"
                            :trace="trace"
                            :value="tagRepresentations[row.channel]"
                            class="tag-representation-select"

                            @change="setTagRepresentation(row.channel, $event)"
                          />
                        </td>
                        <td>{{ row.count }}</td>
                        <td>{{ row.min }}</td>
                        <td>{{ row.avg }}</td>
                        <td>{{ row.max }}</td>
                        <td>{{ row.jitter }}</td>
                        <td>{{ row.sigma }}</td>
                        <td>{{ row.p50 }}</td>
                        <td>{{ row.p95 }}</td>
                        <td>{{ row.p99 }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div
                  class="stats-section-resizer"
                  role="separator"
                  aria-label="Resize tag analysis table"
                  aria-orientation="horizontal"
                  @mousedown.prevent="onTableResizeStart('tags', $event)"
                />
                <div
                  v-if="percentileNotes.tags"
                  class="range-hint"
                  data-testid="percentile-note-tags"
                >
                  {{ percentileNotes.tags }}
                </div>
              </div>
            </template>
          </StatsSectionBlock>
        </div>
      </template>
      <div
        v-else
        class="range-hint stats-empty-hint"
        data-demo-target="stats_summary"
      >
        {{ emptyStateMessage('noStats') }}
      </div>
      <div
        ref="statsTailRef"
        class="stats-scroll-tail"
        aria-hidden="true"
      />
    </div>

    <!-- Export (pinned footer, matches desktop stats panel) -->
    <div class="stats-export-row">
      <label
        class="stats-export-anon"
        title="Replace task names with stable Task-N aliases in the exported report"
      >
        <input
          type="checkbox"
          :checked="exportAnon"
          :disabled="!trace"
          @change="exportAnon = $event.target.checked"
        >
        Anonymize
      </label>
      <button
        class="action-btn"
        data-demo-target="stats_export_html"
        :disabled="!trace"
        title="Export statistics as an HTML report (each table has Search / Show all and a CSV download)"
        @click="exportHtml"
      >
        <svg
          class="export-icon"
          viewBox="0 0 16 16"
          width="14"
          height="14"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <rect
            x="2.5"
            y="2"
            width="11"
            height="12"
            rx="1"
          />
          <path
            d="M5.5 6.5 3.5 8.5l2 2M10.5 6.5l2 2-2 2"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        Export HTML
      </button>
    </div>
  </div>

  <Teleport :to="plotTarget || 'body'" :disabled="!plotTarget">
  <div
    v-if="openPlotRef"
    v-backdrop-close="closePlot"
    class="plot-dialog-overlay"
    @keydown.esc.stop.prevent="closePlot"
  >
    <div
      ref="plotDialogEl"
      class="plot-dialog"
      :style="{ transform: `translate(${plotOffset.x}px, ${plotOffset.y}px)` }"
      role="dialog"
      tabindex="-1"
      aria-modal="true"
      :aria-label="plotData?.title || 'Metrics plot'"
    >
      <div
        class="plot-dialog-header"
        :class="{ 'is-dragging': plotDragging }"
        @pointerdown="startPlotDrag"
        @pointermove="movePlotDrag"
        @lostpointercapture="endPlotDrag"
      >
        <div
          class="plot-dialog-title"
          tabindex="0"
          role="group"
          aria-label="Move plot window with arrow keys"
          @keydown.left.stop.prevent="setPlotOffset(plotOffset.x - 16, plotOffset.y)"
          @keydown.right.stop.prevent="setPlotOffset(plotOffset.x + 16, plotOffset.y)"
          @keydown.up.stop.prevent="setPlotOffset(plotOffset.x, plotOffset.y - 16)"
          @keydown.down.stop.prevent="setPlotOffset(plotOffset.x, plotOffset.y + 16)"
        >
          {{ plotData?.title }}
        </div>
        <label
          v-if="openPlotRef?.kind === 'tag'"
          class="plot-scale-label"
        >
          Representation
          <TagFormatControl
            :channel="openPlotRef.tagChannel"
            :trace="trace"
            :value="tagRepresentations[openPlotRef.tagChannel]"
            class="plot-scale-select"

            @change="setTagRepresentation(openPlotRef.tagChannel, $event)"
          />
        </label>
        <button
          type="button"
          class="plot-close-btn"
          @click="closePlot"
        >
          Close
        </button>
      </div>

      <div
        v-if="activePlotTabs"
        class="plot-tab-row"
        role="tablist"
        aria-label="Distribution metric"
      >
        <button
          v-for="tab in activePlotTabs"
          :key="tab.kind"
          type="button"
          class="plot-tab-btn"
          role="tab"
          :class="{ active: openPlotRef.kind === tab.kind }"
          :aria-selected="openPlotRef.kind === tab.kind"
          :title="`Show the ${tab.label} distribution`"
          @click="switchPlotTab(tab.kind)"
        >
          {{ tab.label }}
        </button>
      </div>

      <div
        v-if="plotScopeInfo"
        class="plot-scope-banner"
        :class="plotScopeInfo.scoped ? 'plot-scope-cursor' : 'plot-scope-full'"
      >
        <span class="plot-scope-badge">{{ plotScopeInfo.badge }}</span>
        <span class="plot-scope-detail">{{ plotScopeInfo.detail }}</span>
      </div>

      <div
        ref="plotContentRef"
        class="plot-dialog-body"
      >
        <div class="plot-card plot-card-scatter">
          <div
            v-if="!plotData || plotData.points.length === 0"
            class="plot-empty"
          >
            No data in selected range
          </div>
          <template v-else-if="scatterModel">
            <div class="plot-histogram-toolbar">
              <PlotZoomButtons
                :zoom="scatterZoom"
                name="samples over time"
              />
              <span
                class="plot-histogram-caption"
                :title="scatterModel.caption"
              >{{ scatterModel.caption }}</span>
            </div>
            <svg
              ref="scatterSvgEl"
              class="plot-svg"
              :class="{ 'is-zoomed': scatterZoom.view.value, 'is-dragging': scatterZoom.dragging.value }"
              :viewBox="`0 0 ${scatterModel.width} ${scatterModel.height}`"
              v-on="scatterZoom.listeners"
              @mousemove="onScatterMouseMove"
              @mouseleave="onScatterMouseLeave"
            >
              <defs>
                <linearGradient
                  id="plot-cross-v"
                  gradientUnits="userSpaceOnUse"
                  :x1="scatterCrosshair?.x ?? 0"
                  :y1="scatterModel.margin.top"
                  :x2="scatterCrosshair?.x ?? 0"
                  :y2="scatterModel.height - scatterModel.margin.bottom"
                >
                  <stop
                    offset="0%"
                    stop-color="var(--plot-cross)"
                    stop-opacity="0"
                  />
                  <stop
                    offset="50%"
                    stop-color="var(--plot-cross)"
                    stop-opacity="0.85"
                  />
                  <stop
                    offset="100%"
                    stop-color="var(--plot-cross)"
                    stop-opacity="0"
                  />
                </linearGradient>
                <linearGradient
                  id="plot-cross-h"
                  gradientUnits="userSpaceOnUse"
                  :x1="scatterModel.margin.left"
                  :y1="scatterCrosshair?.y ?? 0"
                  :x2="scatterModel.width - scatterModel.margin.right"
                  :y2="scatterCrosshair?.y ?? 0"
                >
                  <stop
                    offset="0%"
                    stop-color="var(--plot-cross)"
                    stop-opacity="0"
                  />
                  <stop
                    offset="50%"
                    stop-color="var(--plot-cross)"
                    stop-opacity="0.85"
                  />
                  <stop
                    offset="100%"
                    stop-color="var(--plot-cross)"
                    stop-opacity="0"
                  />
                </linearGradient>
              </defs>
              <rect
                x="0"
                y="0"
                :width="scatterModel.width"
                :height="scatterModel.height"
                fill="var(--bg)"
              />
              <rect
                v-if="scatterModel.sigmaBand"
                :x="scatterModel.margin.left"
                :y="scatterModel.sigmaBand.y"
                :width="scatterModel.width - scatterModel.margin.left - scatterModel.margin.right"
                :height="scatterModel.sigmaBand.height"
                fill="#CE93D8"
                fill-opacity="0.14"
              >
                <title>Average ± one population standard deviation</title>
              </rect>

              <line
                v-for="grid in scatterModel.yTicks"
                :key="`scatter-grid-${grid.index}`"
                :x1="scatterModel.margin.left"
                :x2="scatterModel.width - scatterModel.margin.right"
                :y1="grid.y"
                :y2="grid.y"
                stroke="var(--border)"
                stroke-dasharray="3 4"
              />

              <line
                :x1="scatterModel.margin.left"
                :x2="scatterModel.margin.left"
                :y1="scatterModel.margin.top"
                :y2="scatterModel.height - scatterModel.margin.bottom"
                stroke="var(--fg-dim)"
              />
              <line
                :x1="scatterModel.margin.left"
                :x2="scatterModel.width - scatterModel.margin.right"
                :y1="scatterModel.height - scatterModel.margin.bottom"
                :y2="scatterModel.height - scatterModel.margin.bottom"
                stroke="var(--fg-dim)"
              />

              <g
                v-for="tick in scatterModel.yTicks"
                :key="`scatter-y-${tick.index}`"
              >
                <text
                  :x="scatterModel.margin.left - 8"
                  :y="tick.y + 4"
                  text-anchor="end"
                  fill="var(--fg-dim)"
                  class="plot-axis-text"
                >
                  {{ tick.label }}
                </text>
              </g>

              <g
                v-for="tick in scatterModel.xTicks"
                :key="`scatter-x-${tick.index}`"
              >
                <text
                  :x="tick.x"
                  :y="scatterModel.height - 10"
                  text-anchor="middle"
                  fill="var(--fg-dim)"
                  class="plot-axis-text"
                >
                  {{ tick.label }}
                </text>
              </g>

              <g
                v-for="refLine in scatterModel.referenceLines"
                :key="`scatter-ref-${refLine.label}`"
              >
                <line
                  :x1="scatterModel.margin.left"
                  :x2="scatterModel.width - scatterModel.margin.right"
                  :y1="refLine.y"
                  :y2="refLine.y"
                  :stroke="refLine.color"
                  stroke-dasharray="5 5"
                />
                <text
                  :x="scatterModel.width - scatterModel.margin.right + 6"
                  :y="refLine.nameY + 4"
                  fill="var(--fg)"
                  class="plot-ref-text"
                >
                  {{ refLine.label }}
                </text>
              </g>

              <g v-if="scatterCrosshair">
                <line
                  :x1="scatterCrosshair.x"
                  :x2="scatterCrosshair.x"
                  :y1="scatterCrosshair.plotTop"
                  :y2="scatterCrosshair.plotBottom"
                  class="plot-crosshair-line"
                  stroke="url(#plot-cross-v)"
                />
                <line
                  :x1="scatterCrosshair.plotLeft"
                  :x2="scatterCrosshair.plotRight"
                  :y1="scatterCrosshair.y"
                  :y2="scatterCrosshair.y"
                  class="plot-crosshair-line"
                  stroke="url(#plot-cross-h)"
                />
                <circle
                  :cx="scatterCrosshair.x"
                  :cy="scatterCrosshair.y"
                  r="4"
                  class="plot-crosshair-ring"
                />
              </g>

              <g>
                <circle
                  v-for="point in scatterModel.points"
                  :key="`scatter-point-${point.index}`"
                  :cx="point.x"
                  :cy="point.y"
                  :r="point.index === selectedPlotPoint ? 5 : 3"
                  :fill="point.index === selectedPlotPoint ? '#FFFFFF' : (point.fillColor || scatterModel.color)"
                  class="plot-point"
                  :style="{ cursor: point.payload ? 'pointer' : 'default' }"
                  @click="onPlotPointClick(point)"
                >
                  <title>{{ point.label }}</title>
                </circle>
              </g>

              <!-- Tooltip drawn last so it always renders above the scatter dots -->
              <g v-if="scatterCrosshair && scatterCrosshair.tooltip">
                <rect
                  :x="scatterCrosshair.tooltip.x"
                  :y="scatterCrosshair.tooltip.y"
                  :width="scatterCrosshair.tooltip.width"
                  :height="scatterCrosshair.tooltip.height"
                  rx="4"
                  class="plot-crosshair-tip-bg"
                />
                <text
                  :x="scatterCrosshair.tooltip.x + 6"
                  :y="scatterCrosshair.tooltip.y + scatterCrosshair.tooltip.line"
                  class="plot-crosshair-tip-text"
                >
                  {{ scatterCrosshair.tooltip.line1 }}
                </text>
                <text
                  :x="scatterCrosshair.tooltip.x + 6"
                  :y="scatterCrosshair.tooltip.y + 2 * scatterCrosshair.tooltip.line"
                  class="plot-crosshair-tip-sub"
                >
                  {{ scatterCrosshair.tooltip.line2 }}
                </text>
              </g>
            </svg>
          </template>
        </div>

        <div class="plot-card plot-card-histogram">
          <div
            v-if="!plotData || plotData.points.length === 0"
            class="plot-empty"
          >
            No data in selected range
          </div>
          <template v-else-if="histogramModel">
            <div class="plot-histogram-toolbar">
              <label class="plot-scale-label">
                Histogram scale
                <DomSelect
                  v-model="histogramScaleMode"
                  class="plot-scale-select"
                  :options="histogramScaleOptions"
                />
              </label>
              <PlotZoomButtons
                :zoom="histogramZoom"
                name="histogram"
              />
              <span
                class="plot-histogram-caption"
                :title="histogramModel.caption"
              >{{ histogramModel.caption }}</span>
            </div>
            <svg
              ref="histogramSvgEl"
              class="plot-svg"
              :class="{ 'is-zoomed': histogramZoom.view.value, 'is-dragging': histogramZoom.dragging.value }"
              :viewBox="`0 0 ${histogramModel.width} ${histogramModel.height}`"
              v-on="histogramZoom.listeners"
              @mousemove="onHistogramMouseMove"
              @mouseleave="onHistogramMouseLeave"
            >
              <rect
                x="0"
                y="0"
                :width="histogramModel.width"
                :height="histogramModel.height"
                fill="var(--bg)"
              />
              <rect
                v-if="histogramModel.sigmaBand"
                :x="histogramModel.sigmaBand.x"
                :y="histogramModel.margin.top"
                :width="histogramModel.sigmaBand.width"
                :height="histogramModel.height - histogramModel.margin.top - histogramModel.margin.bottom"
                fill="#CE93D8"
                fill-opacity="0.14"
              >
                <title>Average ± one population standard deviation</title>
              </rect>

              <line
                v-for="tick in histogramModel.yTicks"
                :key="`hist-grid-${tick.index}`"
                :x1="histogramModel.margin.left"
                :x2="histogramModel.width - histogramModel.margin.right"
                :y1="tick.y"
                :y2="tick.y"
                stroke="var(--border)"
                stroke-dasharray="3 4"
              />

              <line
                :x1="histogramModel.margin.left"
                :x2="histogramModel.margin.left"
                :y1="histogramModel.margin.top"
                :y2="histogramModel.height - histogramModel.margin.bottom"
                stroke="var(--fg-dim)"
              />
              <line
                :x1="histogramModel.margin.left"
                :x2="histogramModel.width - histogramModel.margin.right"
                :y1="histogramModel.height - histogramModel.margin.bottom"
                :y2="histogramModel.height - histogramModel.margin.bottom"
                stroke="var(--fg-dim)"
              />
              <line
                :x1="histogramModel.width - histogramModel.margin.right"
                :x2="histogramModel.width - histogramModel.margin.right"
                :y1="histogramModel.margin.top"
                :y2="histogramModel.height - histogramModel.margin.bottom"
                stroke="var(--fg-dim)"
                stroke-dasharray="4 3"
              />

              <g
                v-for="tick in histogramModel.yTicks"
                :key="`hist-y-${tick.index}`"
              >
                <text
                  :x="histogramModel.margin.left - 8"
                  :y="tick.y + 4"
                  text-anchor="end"
                  fill="var(--fg-dim)"
                  class="plot-axis-text"
                >
                  {{ tick.label }}
                </text>
              </g>

              <g
                v-for="tick in histogramModel.cdfTicks"
                :key="`hist-cdf-${tick.index}`"
              >
                <text
                  :x="histogramModel.width - histogramModel.margin.right + 6"
                  :y="tick.y + 4"
                  text-anchor="start"
                  fill="var(--fg-dim)"
                  class="plot-axis-text"
                >
                  {{ tick.label }}
                </text>
              </g>

              <rect
                v-for="(bar, barIndex) in histogramModel.bars"
                :key="`hist-bar-${bar.index}-${bar.kind || 'regular'}`"
                :x="bar.x"
                :y="bar.y"
                :width="bar.width"
                :height="bar.height"
                :fill="histogramModel.color"
                :fill-opacity="barIndex === histogramHoverIndex
                  ? 1
                  : (bar.kind === 'overflow' || bar.kind === 'underflow' ? 0.55 : 0.82)"
                :stroke="bar.kind === 'overflow' || bar.kind === 'underflow' ? 'var(--fg-dim)' : 'none'"
                stroke-width="1"
              />

              <polyline
                v-if="histogramModel.cdfPoints.length > 1"
                :points="histogramModel.cdfPoints.map(p => `${p.x},${p.y}`).join(' ')"
                fill="none"
                stroke="#90CAF9"
                stroke-width="1.5"
                stroke-linejoin="round"
              />

              <g
                v-for="refLine in histogramModel.referenceLines"
                :key="`hist-ref-${refLine.label}`"
              >
                <line
                  :x1="refLine.x"
                  :x2="refLine.x"
                  :y1="histogramModel.margin.top"
                  :y2="histogramModel.height - histogramModel.margin.bottom"
                  :stroke="refLine.color"
                  stroke-dasharray="5 5"
                />
                <text
                  :x="refLine.nameX"
                  :y="refLine.nameY"
                  fill="var(--fg)"
                  class="plot-ref-text"
                >
                  {{ refLine.label }}
                </text>
              </g>

              <g
                v-for="tick in histogramModel.xTicks"
                :key="`hist-x-${tick.index}`"
              >
                <text
                  :x="tick.x"
                  :y="histogramModel.height - 10"
                  text-anchor="middle"
                  fill="var(--fg-dim)"
                  class="plot-axis-text"
                >
                  {{ tick.label }}
                </text>
              </g>

              <g v-if="histogramHoverTip">
                <rect
                  :x="histogramHoverTip.x"
                  :y="histogramHoverTip.y"
                  :width="histogramHoverTip.width"
                  :height="histogramHoverTip.height"
                  rx="4"
                  class="plot-crosshair-tip-bg"
                />
                <text
                  :x="histogramHoverTip.x + 6"
                  :y="histogramHoverTip.y + histogramHoverTip.line"
                  class="plot-crosshair-tip-text"
                >
                  {{ histogramHoverTip.line1 }}
                </text>
                <text
                  :x="histogramHoverTip.x + 6"
                  :y="histogramHoverTip.y + 2 * histogramHoverTip.line"
                  class="plot-crosshair-tip-sub"
                >
                  {{ histogramHoverTip.line2 }}
                </text>
              </g>
            </svg>
          </template>
        </div>
      </div>

      <div class="plot-dialog-footer">
        <button
          type="button"
          class="action-btn"
          @click="exportPlotPng"
        >
          Export PNG
        </button>
        <button
          type="button"
          class="action-btn"
          @click="exportPlotSvg"
        >
          Export SVG
        </button>
        <template v-if="pairPlotFocus">
          <button
            type="button"
            class="action-btn"
            title="Open the Migration & Corridor Inspector focused on this core pair"
            @click="openPairHeatmap"
          >
            Open Heatmap
          </button>
          <button
            type="button"
            class="action-btn"
            title="Open the Migration & Corridor Inspector with this pair highlighted"
            @click="openPairChord"
          >
            Open Chord
          </button>
        </template>
        <span class="plot-footer-spacer" />
        <button
          type="button"
          class="action-btn"
          :disabled="!aiFeatureEnabled"
          :title="aiFeatureEnabled
            ? 'Open the AI Assistant and explain this distribution'
            : 'Enable AI Assistant in Settings → AI'"
          @click="queryDistributionWithAi('plot')"
        >
          Query with AI…
        </button>
      </div>
    </div>
  </div>
  </Teleport>
</template>

<script setup>
import { tagAxisBounds, tagTransform, tagInverse } from '../utils/tagAnalysis.js'
import TagFormatControl from './TagFormatControl.vue'
import { vBackdropClose } from '../utils/backdropClose.js'
import { isImeKey } from '../utils/imeKeys.js'
import { ref, computed, watch, onBeforeUnmount, nextTick, provide } from 'vue'
import DomSelect from './DomSelect.vue'
import { toBlob as domToBlob, toSvg as domToSvg } from 'html-to-image'
import { formatTime, isStiTagChannel } from '../renderer/TimelineRenderer.js'
import { formatTimeFixed } from '../utils/timeFormat.js'
import { roundHalfEven, toFixedEven } from '../utils/numericFormat.js'
import { emptyStateMessage, emptyStateParts } from '../utils/emptyState.js'
import { taskDisplayName, parseTaskName, taskMergeKey, isIdleTaskName, taskColor, taskReprGet, taskLabelForMergeKey, coreColor } from '../utils/colors.js'
import {
  getPlacedCursors,
  getStatsRange,
  segOverlapNs,
  segFullyInRange,
  segOverlapsRange,
  scopeSuffix,
  plotScopeBanner,
  traceMapGet,
  traceMapEntries,
} from '../utils/statsRange.js'
import {
  blockingTimeSamples,
  blockingTimePlotPoints,
  schedulingStats,
  maxNs,
  minNs,
  findWcetSegment,
  segOpenAtEnd,
  findBcetSegment,
  findExtremeBlockingSegment,
  findExtremeInterArrivalSegment,
  findPercentileExecSegment,
  findPercentileBlockingSegment,
  findPercentileInterArrivalSegment,
  extremeSegmentNote,
  percentileSampleIndex,
  percentileSegmentNote,
  preemptionChainRows,
  preemptionChainPlotPoints,
  PREEMPTION_CHAIN_MAX_ROWS,
  allTimingSamples,
  resolutionNote,
} from '../utils/statsAnalysis.js'
import { switchReasonRows, schedLoadOverTimeRows } from '../utils/schedulingLoad.js'
import { activationLatencyRows, readyGapRows, activationLatencyPlotPoints, readyGapPlotPoints } from '../utils/timingLatency.js'
import { idleAnalysisRows, idleFragmentPlotPoints, syncLevelRows } from '../utils/idleSyncLevel.js'
import {
  intervalStatsRows,
  intervalPlotPoints,
  intervalColor,
  intervalBoundaryCount,
  intervalBoundaryNote,
} from '../utils/intervalAnalysis.js'
import {
  tagStatsRows,
  tagPlotPoints,
  tagIntervalPlotPoints,
  tagColor,
  tagChannelLabel,
  formatTagValue,
  tagSampleDetailRows,
  tagRepresentationFor,
} from '../utils/tagAnalysis.js'
import { priorityStatsRows, priorityEpisodePlotPoints, priorityEpisodeDetailRows, priorityEpisodeNote, BOOST_BAND_COLOR, INVERSION_BAND_COLOR } from '../utils/priorityAnalysis.js'
import {
  syncObjectStatsRows,
  syncObjectIssueRows,
  syncObjectHoldDetailRows,
  segmentAtCoreTime,
  syncIssueAnnotationNote,
  syncHoldPlotPoints,
  mutexWaitPlotPoints,
  syncExclusionNote,
  syncKindDisplay,
  QUEUE_PAIRING_NOTE,
} from '../utils/syncObjectAnalysis.js'
import { buildTaskLifecycleRows, formatLifecycleSpan } from '../utils/lifecycleAnalysis.js'
import { buildCoreAffinityRows } from '../utils/coreAffinityAnalysis.js'
import { plotPointEndpoints, plotPointSegment } from '../utils/plotPointEndpoints.js'
import {
  PERCENTILE_METHOD_NOTE,
  percentileSampleNote,
  dispatchSourceNote,
  migrationGapBaselineNote,
  priorityHolderNote,
  affinityChangeNote,
  suspendedDurationNote,
  intervalExecNote,
} from '../utils/latencyMetrics.js'
import { formatMigrationGapTime } from '../utils/timeFormat.js'
import { computeDeadlineViolations, deadlineSliceAnnotationNote } from '../utils/deadlineAnalysis.js'
import { intervalInstanceDetailRows } from '../utils/intervalAnalysis.js'
import { EVIDENCE_GLYPH, EVIDENCE_TOOLTIP, resolveTimestampEvidence } from '../utils/evidenceNav.js'
import { migrationRows, buildCorePairRows, summarizeMigrations, buildCoreTimeBreakdown, migrationDwellPlotPoints, migrationRatePlotPoints, migrationGapPlotPoints, pairGapPlotPoints, pairRatePlotPoints, pairPlotKey, pairMigrations, pairBouncePrefer, buildLockBounceNsSet, lockBounceKey } from '../utils/migrationAnalysis.js'
import { dispatchLatencyRows, switchOverheadRows, concurrentCoreActiveRows, dispatchLatencyPlotPoints, switchOverheadPlotPoints, concurrencyLevelPlotPoints, collectDispatchLatencyByMk } from '../utils/schedulerSmpMetrics.js'
import { formatInterruptLatencyNs, formatInterruptLatencyRejected, interruptLatencyRejectedCount, interruptLatencyRows, interruptLatencyPlotPoints, irqLatencyPlotKey, parseIrqLatencyPlotKey } from '../utils/irqLatency.js'
import { coreUtilPctRows } from '../utils/traceCompare.js'
import { renderWorkflowAnalysisHtml, collectTraceAnalysisFindings } from '../utils/workflowAnalysis.js'
import { capStatsTableRows } from '../utils/statsLoad.js'
import {
  STATS_CORES_DEFAULT_VISIBLE_ROWS,
  STATS_DEFAULT_EXPANDED_SECTIONS,
  STATS_LB_GAUGE_H,
  STATS_MAX_VISIBLE_ROWS,
  STATS_TABLE_HEADER_H,
  STATS_TABLE_HSCROLL_H,
  STATS_TABLE_MAX_H,
  STATS_TABLE_MIN_H,
  STATS_TABLE_ROW_H,
  STATS_TABLE_WRAP_BORDER,
  STATS_UTIL_ROW_GAP,
  STATS_UTIL_ROW_H,
} from '../config.js'
import { tickHealthReport, tickHealthSeverity } from '../utils/tickHealth.js'
import { requestStatsCompute } from '../utils/statsWorkerClient.js'
import { computeStatsTables, segIndicesMapFromTrace } from '../parser/statsCompute.js'
import {
  defaultStatsTableSort,
  nextSortState,
  sortStatsRows,
  sortHeaderClass,
  MIGRATION_SORT_ACCESSORS,
  EXEC_SORT_ACCESSORS,
  BLOCK_SORT_ACCESSORS,
  INTER_SORT_ACCESSORS,
  HEALTH_GAP_SORT_ACCESSORS,
  PREEMPTION_SORT_ACCESSORS,
  INTERVAL_SORT_ACCESSORS,
  TAG_SORT_ACCESSORS,
  PRIORITY_SORT_ACCESSORS,
  SYNC_OBJECT_SORT_ACCESSORS,
  SYNC_ISSUE_SORT_ACCESSORS,
  CORE_BREAKDOWN_SORT_ACCESSORS,
  CONCURRENCY_SORT_ACCESSORS,
  SWITCH_REASON_SORT_ACCESSORS,
  SCHED_LOAD_SORT_ACCESSORS,
  ACTIVATION_SORT_ACCESSORS,
  READY_GAP_SORT_ACCESSORS,
  IDLE_SORT_ACCESSORS,
  SYNC_LEVEL_SORT_ACCESSORS,
  SWITCH_OVERHEAD_SORT_ACCESSORS,
  DISPATCH_SORT_ACCESSORS,
  IRQ_LATENCY_SORT_ACCESSORS,
  CORE_PAIR_SORT_ACCESSORS,
  LIFECYCLE_SORT_ACCESSORS,
  AFFINITY_SORT_ACCESSORS,
  DEADLINE_SLICE_SORT_ACCESSORS,
  DEADLINE_CPU_SORT_ACCESSORS,
  ANOMALY_SORT_ACCESSORS,
  CRIT_PATH_SORT_ACCESSORS,
  PATTERN_SORT_ACCESSORS,
  PERIOD_SORT_ACCESSORS,
  RESPONSE_SORT_ACCESSORS,
  JITTER_SORT_ACCESSORS,
  PREEMPT_RANK_SORT_ACCESSORS,
  MUTEX_BLOCK_SORT_ACCESSORS,
  BLOCKER_SORT_ACCESSORS,
  TASK_HEALTH_SORT_ACCESSORS,
  CORE_TIME_BIN_SORT_ACCESSORS,
} from '../utils/statsTableSort.js'
import LoadBalanceGauge from './LoadBalanceGauge.vue'
import StatsSectionHeader from './StatsSectionHeader.vue'
import StatsSectionBlock from './StatsSectionBlock.vue'
import StatsEmptyHint from './StatsEmptyHint.vue'
import PlotZoomButtons from './PlotZoomButtons.vue'
import { normalizeStatsPins, normalizeStatsSectionOrder, moveStatsSection, toggleStatsPin, isDefaultStatsSectionOrder, defaultStatsSectionOrder, mergeSectionCollapsed, STATS_SECTION_CATEGORIES, STATS_SECTION_CATEGORY, STATS_PINNABLE_SECTIONS, findStatsSections } from '../utils/statsPins.js'
import { buildHistogramModel, histogramBarTooltip } from '../utils/histogramModel.js'
import { usePlotSize } from '../composables/usePlotSize.js'
import { usePlotZoom } from '../composables/usePlotZoom.js'
import { buildPlotTimeAxis, spreadNames } from '../utils/plotTimeAxis.js'
import { plotTabsForKind, resolvePlotTabSwitch } from '../utils/plotTabs.js'
import { classifyLoadBalance, loadBalanceGaugeHtml, loadBalanceMetrics } from '../utils/loadBalanceGauge.js'
import { btfHtmlReportDocument, htmlApplyCollapsibleToc, HTML_REPORT_TOC_CSS, HTML_REPORT_TOC_SCRIPT, HTML_REPORT_INTERACTIVE_SCRIPT, REPORT_THEME_CSS } from '../utils/htmlReport.js'
import {
  STATS_HTML_EXTRA_CSS,
  STATS_TOC_GROUPS,
  htmlDiagnosticKpiGrid,
  htmlEvidenceRefsCard,
  htmlGlossary,
  htmlHealthBars,
  htmlHeatLegend,
  htmlInvestigateAnomalies,
  htmlInvestigationSection,
  htmlMatrixHeatmap,
  htmlPercentileBars,
  htmlRankBars,
  htmlReportVerdict,
  htmlResponseP99Chart,
  htmlSchedulingBalanceChart,
  htmlScopeIdentityCard,
  htmlTagOverview,
  htmlTraceHealthCard,
  htmlMetricDefinitionsCard,
  htmlTraceMetadataCard,
  htmlUtilBarRow,
  htmlUtilSection,
  evidenceRefsFromFindings,
  reportText,
  setReportTaskNameReplacer,
} from '../utils/statsHtmlReport.js'
import { reportTextAnonymizer, traceTaskAliasMap } from '../utils/anonymizeExport.js'
import { buildTraceHealthResult, traceHealthStatusLabel } from '../utils/traceHealth.js'
import { buildInvestigationFindings } from '../utils/investigationFindings.js'
import { conclusionEvidenceChains, detectBrokenReferences, topFindingsForStart, traceIdentity } from '../utils/investigationNotebook.js'
import {
  HEALTH_BAND_SECTION,
  analyzeResponseTimes,
  analyzeTaskPeriods,
  collectWorstEvents,
  coreUtilOverTime,
  criticalPathRows,
  detectTimelineAnomalies,
  distributionExplorer,
  distributionMetricSamples,
  harvestCpuSlices,
  harvestUxEvents,
  healthInputsFromEvents,
  KIND_LABEL,
  mutexBlockingTable,
  mutexWaitsInRange,
  PreemptionPairs,
  preemptionMatrix,
  preemptorRanking,
  recurringPatterns,
  topBlockingContributors,
  taskCoreMatrix,
  taskHealthScores,
  unifiedJitter,
  waiterOwnerMatrix,
} from '../utils/uxExplore.js'
import {
  CURSORS_NOT_LIMITING_NOTE,
} from '../utils/analysisContext.js'
import {
  availableSymptomCards,
  recommendSymptomFromFinding,
  symptomCard,
  symptomSectionId,
} from '../utils/statsSymptomLanding.js'

const props = defineProps({
  trace:   { type: Object, default: null },
  cursors: { type: Array, default: () => [] },
  tabs:    { type: Array, default: () => [] },
  statsPaused: { type: Boolean, default: false },
  openPlot: { type: Object, default: null },
  plotTarget: { type: Object, default: null },
  sectionHeights: { type: Object, default: null },
  scopeToCursors: { type: Boolean, default: true },
  analysisSettings: { type: Object, default: () => ({}) },
  tagRepresentations: { type: Object, default: () => ({}) },
  sectionCollapsedState: { type: Object, default: null },
  sectionPins: { type: Array, default: () => [] },
  sectionOrder: { type: Array, default: () => [] },
  activeFilterLabel: { type: String, default: null },
  traceFileName: { type: String, default: '' },
  investigation: { type: Object, default: null },
  onClearFilters: { type: Function, default: null },
})

const emit = defineEmits([
  'highlightTask', 'selectTask', 'coreClick', 'plotPointActivate', 'segmentJump', 'update:openPlot', 'update:sectionHeights',
  'update:scopeToCursors', 'update:sectionCollapsedState', 'update:sectionPins',
  'update:sectionOrder',
  'openPairHeatmap', 'openPairChord', 'openSettings',
  'exploreRange', 'query-ai', 'filterTimeline',
  'clear-scope', 'clear-filter',
  'statsReferenceRequested',
  'tagRepresentationChange',
])



function setTagRepresentation(channel, representation) {
  emit('tagRepresentationChange', channel, representation)
}

function onOpenReference(sectionId) {
  emit('statsReferenceRequested', sectionId)
}

const aiFeatureEnabled = computed(() => props.analysisSettings?.aiEnabled !== false)

function defaultSectionCollapsed(id) {
  return !STATS_DEFAULT_EXPANDED_SECTIONS.includes(id)
}

const coresCollapsed = ref(defaultSectionCollapsed('cores'))
const tasksCollapsed = ref(defaultSectionCollapsed('tasks'))
const healthCollapsed = ref(defaultSectionCollapsed('health'))
const anomaliesCollapsed = ref(defaultSectionCollapsed('anomalies'))
const worstCollapsed = ref(defaultSectionCollapsed('worst'))
const execSliceCollapsed = ref(defaultSectionCollapsed('exec'))
const blockingCollapsed = ref(defaultSectionCollapsed('block'))
const migrationCollapsed = ref(defaultSectionCollapsed('migrations'))
const interArrivalCollapsed = ref(defaultSectionCollapsed('inter'))
const preemptionCollapsed = ref(defaultSectionCollapsed('preemption'))
const priorityCollapsed = ref(defaultSectionCollapsed('priority'))
const syncCollapsed = ref(defaultSectionCollapsed('sync'))
const queueCollapsed = ref(defaultSectionCollapsed('queue'))
const lifecycleCollapsed = ref(defaultSectionCollapsed('lifecycle'))
const deadlineCollapsed = ref(defaultSectionCollapsed('deadline'))
const intervalsCollapsed = ref(defaultSectionCollapsed('intervals'))
const tagsCollapsed = ref(defaultSectionCollapsed('tags'))
const corePairsCollapsed = ref(defaultSectionCollapsed('core_pairs'))
const coreBreakdownCollapsed = ref(defaultSectionCollapsed('core_breakdown'))
const concurrencyCollapsed = ref(defaultSectionCollapsed('concurrency'))
const switchReasonCollapsed = ref(defaultSectionCollapsed('switch_reason'))
const schedLoadCollapsed = ref(defaultSectionCollapsed('sched_load'))
const activationCollapsed = ref(defaultSectionCollapsed('activation'))
const readyGapCollapsed = ref(defaultSectionCollapsed('ready_gap'))
const idleCollapsed = ref(defaultSectionCollapsed('idle'))
const syncLevelCollapsed = ref(defaultSectionCollapsed('sync_level'))
const switchOverheadCollapsed = ref(defaultSectionCollapsed('switch_overhead'))
const dispatchCollapsed = ref(defaultSectionCollapsed('dispatch'))
const irqLatencyCollapsed = ref(defaultSectionCollapsed('irq_latency'))
// Plot kinds that show the avg/σ band and variability strip — same list as
// desktop _StatsPanel._open_plot show_variability.
const PLOT_VARIABILITY_KINDS = new Set([
  'exec', 'block', 'inter', 'response', 'dispatch', 'switch_overhead',
  'irq_latency', 'activation', 'ready_gap', 'idle', 'sync_hold', 'mutex_wait',
  'concurrency',
])
const affinityCollapsed = ref(defaultSectionCollapsed('affinity'))
const periodCollapsed = ref(defaultSectionCollapsed('period'))
const taskCoreCollapsed = ref(defaultSectionCollapsed('task_core'))
const taskCoreSelection = ref(null)
const waitOwnerCollapsed = ref(defaultSectionCollapsed('wait_owner'))
const taskHealthCollapsed = ref(defaultSectionCollapsed('task_health'))
const responseCollapsed = ref(defaultSectionCollapsed('response'))
const critPathCollapsed = ref(defaultSectionCollapsed('crit_path'))
const preemptMatrixCollapsed = ref(defaultSectionCollapsed('preempt_matrix'))
const mutexBlockCollapsed = ref(defaultSectionCollapsed('mutex_block'))
const coreTimeCollapsed = ref(defaultSectionCollapsed('core_time'))
const jitterCollapsed = ref(defaultSectionCollapsed('jitter'))
const distribCollapsed = ref(defaultSectionCollapsed('distrib'))
const patternsCollapsed = ref(defaultSectionCollapsed('patterns'))
const lastAnomaly = ref(null)
const distribKind = ref('exec')
const distribMk = ref('')
const distribScaleMode = ref('auto')
const distribKindOptions = [
  { id: 'exec', label: 'Execution' },
  { id: 'block', label: 'Blocking' },
  { id: 'inter', label: 'Inter-arrival' },
  { id: 'response', label: 'Response' },
  { id: 'dispatch', label: 'Dispatch' },
  { id: 'wakeup', label: 'Wake (stand-in)' },
  { id: 'preempt', label: 'Preemption' },
]
const distribKindSelectOptions = distribKindOptions.map(k => ({ value: k.id, label: k.label }))
const plotScaleOptions = [
  { value: 'auto', label: 'Auto' },
  { value: 'linear', label: 'Linear' },
  { value: 'percentile', label: 'p5–p95' },
  { value: 'log', label: 'Log duration' },
]

function formatMigGapNs(ns) {
  return formatMigrationGapTime(ns, props.trace?.timeScale ?? 'us')
}

const scopeToCursorsModel = computed({
  get: () => props.scopeToCursors,
  set: (v) => emit('update:scopeToCursors', v),
})

const SECTION_COLLAPSE_REFS = {
  cores: coresCollapsed,
  core_breakdown: coreBreakdownCollapsed,
  concurrency: concurrencyCollapsed,
  switch_reason: switchReasonCollapsed,
  sched_load: schedLoadCollapsed,
  activation: activationCollapsed,
  ready_gap: readyGapCollapsed,
  idle: idleCollapsed,
  sync_level: syncLevelCollapsed,
  switch_overhead: switchOverheadCollapsed,
  tasks: tasksCollapsed,
  health: healthCollapsed,
  migrations: migrationCollapsed,
  core_pairs: corePairsCollapsed,
  exec: execSliceCollapsed,
  block: blockingCollapsed,
  dispatch: dispatchCollapsed,
  irq_latency: irqLatencyCollapsed,
  inter: interArrivalCollapsed,
  preemption: preemptionCollapsed,
  priority: priorityCollapsed,
  sync: syncCollapsed,
  queue: queueCollapsed,
  lifecycle: lifecycleCollapsed,
  affinity: affinityCollapsed,
  task_core: taskCoreCollapsed,
  core_time: coreTimeCollapsed,
  deadline: deadlineCollapsed,
  task_health: taskHealthCollapsed,
  anomalies: anomaliesCollapsed,
  worst: worstCollapsed,
  crit_path: critPathCollapsed,
  patterns: patternsCollapsed,
  response: responseCollapsed,
  period: periodCollapsed,
  jitter: jitterCollapsed,
  distrib: distribCollapsed,
  preempt_matrix: preemptMatrixCollapsed,
  wait_owner: waitOwnerCollapsed,
  mutex_block: mutexBlockCollapsed,
  intervals: intervalsCollapsed,
  tags: tagsCollapsed,
}

const STATS_SECTION_FLAGS = Object.values(SECTION_COLLAPSE_REFS)

const pinnedSet = computed(() => new Set(normalizeStatsPins(props.sectionPins)))

function isSectionPinned(id) {
  return pinnedSet.value.has(id)
}

function toggleSectionPin(id) {
  emit('update:sectionPins', toggleStatsPin(props.sectionPins, id))
  const flag = SECTION_COLLAPSE_REFS[id]
  if (flag) flag.value = false
  emitCollapsedState()
}

const orderedSectionIds = computed(() => normalizeStatsSectionOrder(props.sectionOrder))

const sectionOrderIsCustom = computed(
  () => !isDefaultStatsSectionOrder(props.sectionOrder))

function sectionOrderIndex(id) {
  const idx = orderedSectionIds.value.indexOf(id)
  return idx < 0 ? 999 : idx
}

function onSectionReorder(src, dst) {
  emit('update:sectionOrder', moveStatsSection(props.sectionOrder, src, dst))
}

function resetSectionOrder() {
  if (!sectionOrderIsCustom.value) return
  emit('update:sectionOrder', defaultStatsSectionOrder())
}

function toggleSectionCollapse(id) {
  // Pin protects Collapse All only — manual collapse clears the pin.
  const flag = SECTION_COLLAPSE_REFS[id]
  if (!flag) return
  const willCollapse = !flag.value
  if (willCollapse && isSectionPinned(id)) {
    emit('update:sectionPins', toggleStatsPin(props.sectionPins, id))
  }
  flag.value = willCollapse
  emitCollapsedState()
}

function expandAllSections() {
  for (const flag of STATS_SECTION_FLAGS) flag.value = false
  clearScrollTailPin()
  emitCollapsedState()
}

function collapseAllSections() {
  for (const [id, flag] of Object.entries(SECTION_COLLAPSE_REFS)) {
    if (pinnedSet.value.has(id)) continue
    flag.value = true
  }
  clearScrollTailPin()
  emitCollapsedState()
}

const statsBodyRef = ref(null)
const statsTailRef = ref(null)
const savedScrollTop = ref(0)
const skipScrollRestore = ref(false)
let scrollTailPinActive = false

function onStatsBodyScroll() {
  const body = statsBodyRef.value
  if (!body) return
  savedScrollTop.value = body.scrollTop
}

function sleepMs(ms) {
  return new Promise(resolve => setTimeout(resolve, ms))
}

function updateScrollTailHeight(forPin = false) {
  // Desktop lockstep: height 0 at rest; grow only while demo/AI pin-scroll is active.
  const body = statsBodyRef.value
  const tail = statsTailRef.value
  if (!body || !tail) return
  if (forPin) scrollTailPinActive = true
  if (!scrollTailPinActive) {
    tail.style.height = '0px'
    return
  }
  const vh = body.clientHeight
  tail.style.height = `${Math.max(0, vh - 24)}px`
}

function clearScrollTailPin() {
  scrollTailPinActive = false
  const tail = statsTailRef.value
  if (tail) tail.style.height = '0px'
}

function parseDemoSectionIds(raw) {
  if (Array.isArray(raw)) return raw.map(x => String(x).trim()).filter(Boolean)
  return String(raw || '').replace(/;/g, ',').split(',').map(s => s.trim()).filter(Boolean)
}

async function scrollDemoSectionIntoView(scroll, ids, expand) {
  const body = statsBodyRef.value
  if (!body) return
  skipScrollRestore.value = true
  const key = String(scroll || '').trim().toLowerCase()
  if (['top', '0', 'start'].includes(key)) {
    clearScrollTailPin()
    body.scrollTop = 0
    return
  }
  if (!expand || !ids.length) return
  let focus = ids[0]
  if (key && !['section', 'focus', '1', 'true', 'yes', ''].includes(key)) {
    if (SECTION_COLLAPSE_REFS[key] || ids.includes(key)) focus = key
  }
  updateScrollTailHeight(true)
  let elapsed = 0
  for (const mark of [0, 50, 150, 280]) {
    if (mark > elapsed) await sleepMs(mark - elapsed)
    elapsed = mark
    await nextTick()
    const el = body.querySelector(`[data-section-id="${focus}"]`)
    if (!el) continue
    const bodyRect = body.getBoundingClientRect()
    const elRect = el.getBoundingClientRect()
    body.scrollTop += elRect.top - bodyRect.top - 8
  }
}

/** Switch the categories of these sections on again if a pill hides them. */
function showSectionCategories(ids) {
  const next = new Set(statsHiddenCategories.value)
  for (const id of ids) next.delete(STATS_SECTION_CATEGORY[id])
  if (next.size !== statsHiddenCategories.value.size) statsHiddenCategories.value = next
}

/** Open, close and show sections. `remember` keeps the result, as after a click on the headers. */
async function applyDemoSections(payload = {}) {
  const ids = parseDemoSectionIds(payload.id ?? payload.ids ?? payload.section)
  const expand = payload.expand !== false
  const collapseOthers = payload.collapse_others != null
    ? !!payload.collapse_others
    : ids.length > 0
  let scroll = String(payload.scroll || '').trim().toLowerCase()
  if (!scroll && expand && ids.length) scroll = 'section'

  if (expand) showSectionCategories(ids)
  if (collapseOthers) {
    for (const [id, flag] of Object.entries(SECTION_COLLAPSE_REFS)) {
      if (ids.includes(id) || pinnedSet.value.has(id)) continue
      flag.value = true
    }
  }
  for (const id of ids) {
    const flag = SECTION_COLLAPSE_REFS[id]
    if (flag && !pinnedSet.value.has(id)) flag.value = !expand
  }
  if (payload.remember) emitCollapsedState()
  await nextTick()
  // Do not grow the tail here — scrollDemoSectionIntoView pins with forPin=true.
  await scrollDemoSectionIntoView(scroll, ids, expand)
  return { ids, expand, collapse_others: collapseOthers, scroll }
}

const sectionFindInputRef = ref(null)
const sectionFindQuery = ref('')
const sectionFindMatches = computed(() => findStatsSections(sectionFindQuery.value).slice(0, 12))
const sectionFindActive = ref(0)

/** Demo-driven typing (host.typeText): set the query as if the user typed it. */
function setFindQuery(text) {
  sectionFindQuery.value = String(text ?? '')
}
/** Demo-driven focus (host.focusTarget): move real DOM focus to the input. */
function focusFind() {
  sectionFindInputRef.value?.focus?.()
}
/** Demo-driven Enter (host.pressEnter): pick the active/first match. */
function pressFindEnter() {
  onSectionFindEnter()
}

watch(sectionFindMatches, (hits) => {
  sectionFindActive.value = hits.length ? 0 : -1
})

function clearSectionFind() {
  sectionFindQuery.value = ''
  sectionFindActive.value = -1
}

function goToStatsCategory(cat) {
  // Lockstep Desktop scroll_to_category: expand every section in the
  // category (un-hiding it first if a pill filter hid it), pin the first
  // one to the top of the viewport.
  const ids = STATS_PINNABLE_SECTIONS.filter((sid) => STATS_SECTION_CATEGORY[sid] === cat)
  if (!ids.length) return
  applyDemoSections({ id: ids.join(','), expand: true, scroll: ids[0], collapse_others: false, remember: true })
}

function goToStatsSection(sid) {
  // Lockstep Desktop scroll_to_section: expand, settle, pin header to top.
  const id = String(sid || '').trim()
  if (!id) return
  clearSectionFind()
  if (id.startsWith('cat:')) {
    goToStatsCategory(id.slice(4))
    return
  }
  applyDemoSections({ id, expand: true, scroll: id, collapse_others: false, remember: true })
}

function onSectionFindEnter() {
  const hits = sectionFindMatches.value
  if (!hits.length) return
  const idx = Math.max(0, Math.min(sectionFindActive.value, hits.length - 1))
  goToStatsSection(hits[idx].id)
}

function onSectionFindKeydown(e) {
  if (isImeKey(e)) return
  const hits = sectionFindMatches.value
  if (e.key === 'Escape') {
    e.preventDefault()
    clearSectionFind()
    return
  }
  if (e.key === 'Enter') {
    e.preventDefault()
    onSectionFindEnter()
    return
  }
  if (!hits.length) return
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    sectionFindActive.value = (sectionFindActive.value + 1 + hits.length) % hits.length
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    sectionFindActive.value = (sectionFindActive.value - 1 + hits.length) % hits.length
  }
}

/** Resolve actionable empty-state for Statistics sections. */
function resolveStatsEmpty({
  scopedMessage = null,
  fullMessage = null,
  needsSti = false,
  needsMulticore = false,
} = {}) {
  if (props.activeFilterLabel) {
    return emptyStateParts('stats_filtered_empty')
  }
  if (needsSti) {
    const p = emptyStateParts('stats_needs_sti')
    const message = statsRange.value
      ? (scopedMessage || fullMessage)
      : (fullMessage || scopedMessage)
    return {
      ...p,
      message: message || p.message,
    }
  }
  if (needsMulticore && !statsRange.value) {
    return emptyStateParts('stats_needs_multicore')
  }
  if (statsRange.value) {
    const p = emptyStateParts('stats_scoped_empty')
    return {
      ...p,
      message: scopedMessage || p.message,
    }
  }
  return {
    message: fullMessage || '',
    hint: null,
    action: null,
  }
}

function applyCollapsedState(state) {
  const merged = mergeSectionCollapsed(state)
  for (const [id, flag] of Object.entries(SECTION_COLLAPSE_REFS)) {
    flag.value = !!merged[id]
  }
}

function snapshotCollapsedState() {
  const out = {}
  for (const [id, flag] of Object.entries(SECTION_COLLAPSE_REFS)) {
    out[id] = !!flag.value
  }
  return out
}

function emitCollapsedState() {
  emit('update:sectionCollapsedState', snapshotCollapsedState())
}

watch(() => props.sectionCollapsedState, (state) => {
  applyCollapsedState(state)
}, { deep: true, immediate: true })

watch(pinnedSet, (pins) => {
  for (const id of pins) {
    const flag = SECTION_COLLAPSE_REFS[id]
    if (flag) flag.value = false
  }
}, { immediate: true })

const workerExecRows = ref([])
const workerBlockRows = ref([])
const workerInterRows = ref([])
/** Task CPU times in the cursor range: { total, times }. */
const workerTaskCpu = ref(null)
const statsTablesComputing = ref(false)
const preemptionRows = ref([])
const preemptionTruncated = ref(false)
const preemptionComputing = ref(false)
let _statsRefreshTimer = null
let _statsGen = 0
let _preemptionGen = 0

function formatStatsRow(row, scale) {
  return {
    ...row,
    minNs: row.min,
    avgNs: row.avg,
    maxNs: row.max,
    jitterNs: row.jitter,
    stddevNs: row.stddev,
    p50Ns: row.p50,
    p95Ns: row.p95,
    p99Ns: row.p99,
    min: formatTime(row.min, scale),
    avg: formatTime(row.avg, scale),
    max: formatTime(row.max, scale),
    jitter: formatTime(row.jitter, scale),
    stddev: formatTime(row.stddev, scale),
    p50: formatTime(row.p50, scale),
    p95: formatTime(row.p95, scale),
    p99: formatTime(row.p99, scale),
  }
}

function clearStatsTables() {
  workerExecRows.value = []
  workerBlockRows.value = []
  workerInterRows.value = []
  workerTaskCpu.value = null
}

async function refreshStatsTables() {
  const gen = ++_statsGen
  const tr = props.trace
  const r = statsRange.value
  const wantExec = !execSliceCollapsed.value
  const wantBlock = !blockingCollapsed.value
  const wantInter = !interArrivalCollapsed.value
  // For the full trace, Top Tasks has the times at hand.
  const wantCpu = !!r && !tasksCollapsed.value
  if (!tr?.segStore || !(wantExec || wantBlock || wantInter || wantCpu)) {
    clearStatsTables()
    statsTablesComputing.value = false
    return
  }

  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  const totalNs = r ? (r.hi - r.lo) : (tr.timeMax - tr.timeMin)
  const scale = tr.timeScale

  let data = await requestStatsCompute(tr, { lo, hi, wantExec, wantBlock, wantInter })
  // Another trace, range or set of sections has been asked for meanwhile.
  if (gen !== _statsGen) return

  if (!data) {
    const result = computeStatsTables(tr.segStore, {
      tasks: tr.tasks,
      taskRepr: tr.taskRepr,
      segIndicesByMk: segIndicesMapFromTrace(tr),
      lo,
      hi,
      totalNs,
      openAtEndTasks: tr.openAtEndTasks,
      timeMax: tr.timeMax,
    })
    data = {
      exec: wantExec ? result.exec : null,
      block: wantBlock ? result.block : null,
      inter: wantInter ? result.inter : null,
      taskCpuNs: result.taskCpuNs,
    }
  }

  if (data.exec) {
    workerExecRows.value = data.exec.map(row => ({
      ...formatStatsRow(row, scale),
      cpuPct: row.cpuPct,
    }))
  } else if (!wantExec) workerExecRows.value = []

  if (data.block) {
    workerBlockRows.value = data.block.map(row => formatStatsRow(row, scale))
  } else if (!wantBlock) workerBlockRows.value = []

  if (data.inter) {
    workerInterRows.value = data.inter.map(row => formatStatsRow(row, scale))
  } else if (!wantInter) workerInterRows.value = []

  workerTaskCpu.value = r ? { total: totalNs, times: data.taskCpuNs } : null
  statsTablesComputing.value = false
}

function schedulePreemptionRefresh() {
  if (preemptionCollapsed.value || props.statsPaused) {
    preemptionRows.value = []
    preemptionTruncated.value = false
    preemptionComputing.value = false
    return
  }
  const tr = props.trace
  if (!tr) {
    preemptionRows.value = []
    preemptionTruncated.value = false
    preemptionComputing.value = false
    return
  }
  const gen = ++_preemptionGen
  preemptionComputing.value = true
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  setTimeout(() => {
    if (gen !== _preemptionGen) return
    const { rows, truncated } = preemptionChainRows(tr, lo, hi)
    preemptionRows.value = rows
    preemptionTruncated.value = truncated
    preemptionComputing.value = false
  }, 0)
}

function scheduleStatsRefresh() {
  if (props.statsPaused) return
  clearTimeout(_statsRefreshTimer)
  statsTablesComputing.value = true
  _statsRefreshTimer = setTimeout(() => { refreshStatsTables() }, 120)
}

const TABLE_MIN_H = STATS_TABLE_MIN_H
const TABLE_MAX_H = STATS_TABLE_MAX_H

function statsTableViewportHeight(visibleRows = STATS_MAX_VISIBLE_ROWS, reserveHScroll = false) {
  let h = STATS_TABLE_HEADER_H + visibleRows * STATS_TABLE_ROW_H + STATS_TABLE_WRAP_BORDER
  if (reserveHScroll) h += STATS_TABLE_HSCROLL_H
  return h
}

function utilRowsHeight(visibleRows) {
  return visibleRows * STATS_UTIL_ROW_H + Math.max(0, visibleRows - 1) * STATS_UTIL_ROW_GAP + 2
}

function coresUtilViewportHeight(visibleRows, includeGauge) {
  return utilRowsHeight(visibleRows) + (includeGauge ? STATS_LB_GAUGE_H : 0)
}

const STATS_TABLE_DEFAULT_H = statsTableViewportHeight()
const STATS_TABLE_MIG_DEFAULT_H = statsTableViewportHeight(STATS_MAX_VISIBLE_ROWS, true)
const STATS_UTIL_DEFAULT_H = utilRowsHeight(STATS_MAX_VISIBLE_ROWS)
const STATS_CORES_UTIL_DEFAULT_H = coresUtilViewportHeight(
  STATS_CORES_DEFAULT_VISIBLE_ROWS, true)
const STATS_UTIL_MIN_H = utilRowsHeight(1)

const DEFAULT_LOCAL_SECTION_HEIGHTS = {
  tasks: STATS_UTIL_DEFAULT_H,
  migrations: STATS_TABLE_MIG_DEFAULT_H,
  anomalies: STATS_TABLE_DEFAULT_H,
  worst: STATS_TABLE_DEFAULT_H,
  period: STATS_TABLE_DEFAULT_H,
  task_core: STATS_TABLE_DEFAULT_H,
  wait_owner: STATS_TABLE_DEFAULT_H,
  task_health: STATS_TABLE_DEFAULT_H,
  exec: STATS_TABLE_DEFAULT_H,
  block: STATS_TABLE_DEFAULT_H,
  dispatch: STATS_TABLE_DEFAULT_H,
  inter: STATS_TABLE_DEFAULT_H,
  preemption: STATS_TABLE_MIG_DEFAULT_H,
  priority: STATS_TABLE_DEFAULT_H,
  sync: STATS_TABLE_DEFAULT_H,
  sync_issues: STATS_TABLE_MIG_DEFAULT_H,
  queue: STATS_TABLE_DEFAULT_H,
  lifecycle: STATS_TABLE_DEFAULT_H,
  health: STATS_TABLE_DEFAULT_H,
  intervals: STATS_TABLE_DEFAULT_H,
  tags: STATS_TABLE_DEFAULT_H,
  concurrency: STATS_TABLE_DEFAULT_H,
  switch_reason: STATS_TABLE_DEFAULT_H,
  sched_load: STATS_TABLE_DEFAULT_H,
  activation: STATS_TABLE_DEFAULT_H,
  ready_gap: STATS_TABLE_DEFAULT_H,
  idle: STATS_TABLE_DEFAULT_H,
  sync_level: STATS_TABLE_DEFAULT_H,
  switch_overhead: STATS_TABLE_DEFAULT_H,
}
const localSectionHeights = ref({ ...DEFAULT_LOCAL_SECTION_HEIGHTS })
watch(() => props.sectionHeights, (v) => {
  const next = { ...DEFAULT_LOCAL_SECTION_HEIGHTS, ...(v || {}) }
  // Older sessions stored cores height as util-rows only (gauges were outside
  // the scroll). Bump those so the default viewport still shows gauges + 2 cores.
  if (next.cores != null && next.cores < STATS_LB_GAUGE_H) {
    next.cores = STATS_CORES_UTIL_DEFAULT_H
  }
  localSectionHeights.value = next
}, { immediate: true, deep: true })
let _tableResize = null
const openPlotRef = computed({
  get: () => props.openPlot,
  set: (v) => emit('update:openPlot', v),
})
const plotDialogEl = ref(null)
const plotOffset = ref({ x: 0, y: 0 })
const plotDragging = ref(false)
let plotDrag = null

function setPlotOffset(x, y) {
  const dialog = plotDialogEl.value
  const overlay = dialog.parentElement
  const maxX = Math.max(0, (overlay.clientWidth - dialog.offsetWidth) / 2)
  const maxY = Math.max(0, (overlay.clientHeight - dialog.offsetHeight) / 2)
  plotOffset.value = {
    x: Math.min(maxX, Math.max(-maxX, x)),
    y: Math.min(maxY, Math.max(-maxY, y)),
  }
}

function startPlotDrag(event) {
  if (!event.isPrimary || event.button !== 0 || event.target.closest('button, label')) return
  event.currentTarget.setPointerCapture(event.pointerId)
  plotDrag = {
    pointerId: event.pointerId,
    x: event.clientX - plotOffset.value.x,
    y: event.clientY - plotOffset.value.y,
  }
  plotDragging.value = true
}

function movePlotDrag(event) {
  if (plotDrag?.pointerId !== event.pointerId) return
  setPlotOffset(event.clientX - plotDrag.x, event.clientY - plotDrag.y)
}

function endPlotDrag(event) {
  if (event && plotDrag?.pointerId !== event.pointerId) return
  plotDrag = null
  plotDragging.value = false
}

watch(plotDialogEl, (dialog, _, onCleanup) => {
  if (!dialog) {
    endPlotDrag()
    plotOffset.value = { x: 0, y: 0 }
    return
  }
  const observer = new ResizeObserver(() => {
    if (plotDialogEl.value === dialog) setPlotOffset(plotOffset.value.x, plotOffset.value.y)
  })
  observer.observe(dialog.parentElement)
  // Esc closes the plot only with the focus in it; the row gets it back.
  const opener = document.activeElement
  dialog.focus({ preventScroll: true })
  onCleanup(() => {
    observer.disconnect()
    const active = document.activeElement
    if (opener?.isConnected && (!active || active === document.body)) opener.focus({ preventScroll: true })
  })
})

const plotContentRef = ref(null)
const scatterSvgEl = ref(null)
const histogramSvgEl = ref(null)
const distribSvgEl = ref(null)
const scatterSize = usePlotSize(scatterSvgEl, { width: 820, height: 320 })
const histogramSize = usePlotSize(histogramSvgEl, { width: 820, height: 240 })
const distribSize = usePlotSize(distribSvgEl, { width: 820, height: 200 })
const selectedPlotPoint = ref(-1)
const plotHoverPointIndex = ref(-1)
const histogramHoverIndex = ref(-1)
const histogramScaleMode = ref('auto')
const scatterZoom = usePlotZoom(() => scatterModel.value, () => [plotData.value])
const histogramZoom = usePlotZoom(
  () => histogramModel.value,
  () => [plotData.value, histogramScaleMode.value],
)

const tableSort = ref({
  migrations: defaultStatsTableSort(),
  exec: defaultStatsTableSort(),
  block: defaultStatsTableSort(),
  dispatch: defaultStatsTableSort(),
  irq_latency: defaultStatsTableSort(),
  inter: defaultStatsTableSort(),
  health: defaultStatsTableSort(),
  preemption: defaultStatsTableSort(),
  priority: defaultStatsTableSort(),
  sync: defaultStatsTableSort(),
  sync_issues: defaultStatsTableSort(),
  intervals: defaultStatsTableSort(),
  tags: defaultStatsTableSort(),
  core_breakdown: defaultStatsTableSort(),
  concurrency: defaultStatsTableSort(),
  switch_reason: defaultStatsTableSort(),
  sched_load: defaultStatsTableSort(),
  activation: defaultStatsTableSort(),
  ready_gap: defaultStatsTableSort(),
  idle: defaultStatsTableSort(),
  sync_level: defaultStatsTableSort(),
  switch_overhead: defaultStatsTableSort(),
  core_pairs: defaultStatsTableSort(),
  queue: defaultStatsTableSort(),
  lifecycle: defaultStatsTableSort(),
  affinity: defaultStatsTableSort(),
  deadline_slice: defaultStatsTableSort(),
  deadline_cpu: defaultStatsTableSort(),
  anomalies: defaultStatsTableSort(),
  worst: defaultStatsTableSort(),
  crit_path: defaultStatsTableSort(),
  patterns: defaultStatsTableSort(),
  period: defaultStatsTableSort(),
  response: defaultStatsTableSort(),
  jitter: defaultStatsTableSort(),
  preempt_rank: defaultStatsTableSort(),
  preempt_matrix: defaultStatsTableSort(),
  wait_owner: defaultStatsTableSort(),
  mutex_block: defaultStatsTableSort(),
  mutex_blockers: defaultStatsTableSort(),
  task_core: defaultStatsTableSort(),
  core_time: defaultStatsTableSort(),
  task_health: defaultStatsTableSort(),
})

function toggleTableSort(tableId, col) {
  tableSort.value[tableId] = nextSortState(tableSort.value[tableId], col)
}

function thSortClass(tableId, col) {
  return sortHeaderClass(tableSort.value[tableId], col)
}

function clampPct(v) { return Math.max(0, Math.min(100, v)).toFixed(1) }

function tableHeight(id) {
  if (localSectionHeights.value[id] != null) return localSectionHeights.value[id]
  // Auto-size small-row sections to exact content height (all wraps use
  // max-height, so this only matters for the initial/default size).
  if (id === 'core_breakdown') {
    return statsTableViewportHeight(Math.min(Math.max(coreTimeBreakdown.value.length, 1), STATS_MAX_VISIBLE_ROWS))
  }
  if (id === 'concurrency') {
    return statsTableViewportHeight(Math.min(Math.max(concurrentCoreStats.value.length, 1), STATS_MAX_VISIBLE_ROWS))
  }
  if (id === 'switch_overhead') {
    return statsTableViewportHeight(Math.min(Math.max(switchOverheadStats.value.length, 1), STATS_MAX_VISIBLE_ROWS))
  }
  if (id === 'core_pairs') {
    return statsTableViewportHeight(Math.min(Math.max(corePairRows.value.length, 1), STATS_MAX_VISIBLE_ROWS))
  }
  if (id === 'affinity') {
    return statsTableViewportHeight(Math.min(Math.max(coreAffinityRows.value.length, 1), STATS_MAX_VISIBLE_ROWS))
  }
  if (id === 'cores') {
    const rows = Math.min(Math.max(coreStats.value.length, 1), STATS_CORES_DEFAULT_VISIBLE_ROWS)
    return coresUtilViewportHeight(rows, !!loadBalanceScore.value)
  }
  return id === 'migrations' ? STATS_TABLE_MIG_DEFAULT_H : STATS_TABLE_DEFAULT_H
}

function utilScrollStyle(rowCount, id = null) {
  let h
  if (id != null && localSectionHeights.value[id] != null) {
    h = localSectionHeights.value[id]
  } else if (id === 'cores') {
    const vis = Math.min(Math.max(rowCount, 1), STATS_CORES_DEFAULT_VISIBLE_ROWS)
    h = coresUtilViewportHeight(vis, !!loadBalanceScore.value)
  } else {
    const maxRows = STATS_MAX_VISIBLE_ROWS
    const vis = Math.min(Math.max(rowCount, 1), maxRows)
    h = utilRowsHeight(vis)
  }
  return { height: `${h}px`, overflowY: 'auto', overflowX: 'hidden', flexShrink: '0' }
}

// Snap a dragged section height to the nearest whole-row increment so the
// last visible row is never partially clipped (which made it look like the
// row height "changes" while resizing).
function quantizeSectionHeight(id, rawH, rowCount = null) {
  if (id === 'cores' || id === 'tasks') {
    const unit = STATS_UTIL_ROW_H + STATS_UTIL_ROW_GAP
    const gaugeH = (id === 'cores' && loadBalanceScore.value) ? STATS_LB_GAUGE_H : 0
    const bodyH = Math.max(0, rawH - gaugeH)
    let minRows = Math.max(1, Math.ceil((STATS_UTIL_MIN_H + STATS_UTIL_ROW_GAP - 2) / unit))
    // Don't force space for more rows than actually exist (e.g. a 2-core
    // trace should be shrinkable down to 2 rows, not stuck at the 5-row min).
    if (rowCount != null) minRows = Math.min(minRows, Math.max(1, rowCount))
    const maxRows = Math.max(minRows, Math.floor((TABLE_MAX_H - gaugeH + STATS_UTIL_ROW_GAP - 2) / unit))
    const rows = Math.min(maxRows, Math.max(minRows, Math.round((bodyH + STATS_UTIL_ROW_GAP - 2) / unit)))
    return gaugeH + rows * STATS_UTIL_ROW_H + (rows - 1) * STATS_UTIL_ROW_GAP + 2
  }
  const base = STATS_TABLE_HEADER_H + STATS_TABLE_WRAP_BORDER
  const minRows = Math.max(1, Math.ceil((TABLE_MIN_H - base) / STATS_TABLE_ROW_H))
  const maxRows = Math.max(minRows, Math.floor((TABLE_MAX_H - base) / STATS_TABLE_ROW_H))
  const rows = Math.min(maxRows, Math.max(minRows, Math.round((rawH - base) / STATS_TABLE_ROW_H)))
  return base + rows * STATS_TABLE_ROW_H
}

function onTableResizeStart(id, e, rowCount = null) {
  const doc = e.currentTarget.ownerDocument
  _tableResize = { id, startY: e.clientY, startH: tableHeight(id), rowCount, doc }
  doc.body.classList.add('row-resizing')
  doc.addEventListener('mousemove', onTableResizeMove)
  doc.addEventListener('mouseup', onTableResizeEnd)
}

function onTableResizeMove(e) {
  if (!_tableResize) return
  const delta = e.clientY - _tableResize.startY
  localSectionHeights.value[_tableResize.id] = quantizeSectionHeight(_tableResize.id, _tableResize.startH + delta, _tableResize.rowCount)
}

function onTableResizeEnd() {
  const doc = _tableResize?.doc
  _tableResize = null
  doc?.body?.classList.remove('row-resizing')
  doc?.removeEventListener('mousemove', onTableResizeMove)
  doc?.removeEventListener('mouseup', onTableResizeEnd)
  emit('update:sectionHeights', { ...localSectionHeights.value })
}

onBeforeUnmount(() => {
  clearTimeout(_statsRefreshTimer)
  _statsGen++
  _preemptionGen++
  onTableResizeEnd()
})

const placedCursorCount = computed(() => getPlacedCursors(props.cursors).length)

const statsRange = computed(() => getStatsRange(props.cursors, scopeToCursorsModel.value))

const migrationEmpty = computed(() => resolveStatsEmpty({
  scopedMessage: 'No migrated tasks in cursor range',
  fullMessage: 'No tasks ran on multiple cores',
  needsMulticore: true,
}))
const execEmpty = computed(() => resolveStatsEmpty({
  scopedMessage: 'No slices fully inside cursor range',
  fullMessage: 'No user-task slices found',
}))
const readyGapEmpty = computed(() => resolveStatsEmpty({
  scopedMessage: 'No ready-gaps in this scope',
  fullMessage: 'No ready-gaps in this scope',
}))
const syncLevelEmpty = computed(() => resolveStatsEmpty({
  scopedMessage: 'No queue / semaphore events in this scope',
  fullMessage: 'No queue / semaphore events in this scope',
}))
const dispatchEmpty = computed(() => resolveStatsEmpty({
  scopedMessage: 'No dispatch samples in cursor range (needs STI resume Name[id] or task create → first run)',
  fullMessage: 'No dispatch samples — needs STI task resume Name[id] (vTaskResume) or create→first-run pairs',
  needsSti: true,
}))
const irqLatencyEmpty = computed(() => resolveStatsEmpty({
  scopedMessage: 'No interrupt_latency STI samples in cursor range',
  fullMessage: 'No interrupt_latency STI samples in this trace',
  needsSti: true,
}))

const symptomGuideOpen = ref(false)

const showCursorsNotLimitingNote = computed(() =>
  placedCursorCount.value >= 2 && !scopeToCursorsModel.value)

const scopeRangeDetail = computed(() =>
  showCursorsNotLimitingNote.value
    ? `${scopeRangeLabel.value}\n${CURSORS_NOT_LIMITING_NOTE}`
    : scopeRangeLabel.value)

const symptomCards = computed(() => availableSymptomCards({
  hasSti: (props.trace?.stiEvents?.length || 0) > 0,
  singleCore: (props.trace?.coreNames?.length || 0) <= 1,
}))

/** Only read while the guide is open: collecting the findings takes time. */
const recommendedSymptomId = computed(() => {
  const top = topFindingsForStart(analysisFindings.value, 1)[0]
  // An "info" is no problem to look into, such as a load in good balance.
  return top?.severity === 'info' ? null : recommendSymptomFromFinding(top)
})

function openSymptom(card) {
  if (!card || card.disabled) return
  symptomGuideOpen.value = false
  const section = symptomSectionId(card)
  showSectionCategories([section])
  const collapsedRef = {
    cores: coresCollapsed,
    exec: execSliceCollapsed,
    block: blockingCollapsed,
    migrations: migrationCollapsed,
    period: periodCollapsed,
    dispatch: dispatchCollapsed,
    irq_latency: irqLatencyCollapsed,
    mutex_block: mutexBlockCollapsed,
    deadline: deadlineCollapsed,
    anomalies: anomaliesCollapsed,
    response: responseCollapsed,
  }[section]
  if (collapsedRef) {
    collapsedRef.value = false
    emitCollapsedState()
  }
  nextTick(() => {
    const el = statsBodyRef.value?.querySelector(`[data-section-id="${section}"]`)
    el?.scrollIntoView?.({ block: 'start', behavior: 'smooth' })
  })
}

watch(() => props.trace, (tr) => {
  if (tr) {
    symptomGuideOpen.value = false
  }
  taskCoreSelection.value = null
  lastAnomaly.value = null
}, { immediate: true })

const scopeSuffixStr = computed(() => scopeSuffix(statsRange.value))

/** Rebuild key: scope / filter / trace changes wipe content — restore scroll. */
const statsRebuildKey = computed(() => {
  const r = statsRange.value
  const scopeKey = r ? `${r.lo}:${r.hi}:${r.nCursors}` : 'full'
  const tr = props.trace
  const traceKey = tr ? `${tr.timeMin}:${tr.timeMax}:${tr.tasks?.length || 0}` : 'none'
  return `${traceKey}|${scopeKey}|${props.activeFilterLabel || ''}|${props.scopeToCursors ? 1 : 0}`
})

watch(statsRebuildKey, async () => {
  const y = savedScrollTop.value
  await nextTick()
  if (skipScrollRestore.value) {
    skipScrollRestore.value = false
    return
  }
  const body = statsBodyRef.value
  if (body) body.scrollTop = y
})

const scopeChipLabel = computed(() => {
  const r = statsRange.value
  return r ? `C1–C${r.nCursors}` : ''
})
const filterChipLabel = computed(() => props.activeFilterLabel || '')
provide('statsHeaderScopeLabel', scopeChipLabel)
provide('statsHeaderFilterLabel', filterChipLabel)

/* ---- Investigation-category filter (OVERVIEW / TRIAGE / TIMING / …) ---- */
const CATEGORY_META = Object.freeze({
  OVERVIEW: { label: 'Overview', cls: 'cat-overview' },
  TRIAGE: { label: 'Triage', cls: 'cat-triage' },
  TIMING: { label: 'Timing', cls: 'cat-timing' },
  SCHED: { label: 'Scheduling', cls: 'cat-sched' },
  SYNC: { label: 'Sync', cls: 'cat-sync' },
  DETAIL: { label: 'Detail', cls: 'cat-detail' },
})
/** Categories currently hidden by the filter pills (empty = show all). */
const statsHiddenCategories = ref(new Set())
provide('statsHiddenCategories', statsHiddenCategories)

const categoryPills = computed(() => {
  const counts = {}
  for (const cat of Object.values(STATS_SECTION_CATEGORY)) {
    counts[cat] = (counts[cat] || 0) + 1
  }
  return STATS_SECTION_CATEGORIES
    .filter(cat => counts[cat])
    .map(cat => ({
      cat,
      label: CATEGORY_META[cat]?.label || cat,
      cls: CATEGORY_META[cat]?.cls || 'cat-detail',
      count: counts[cat],
      on: !statsHiddenCategories.value.has(cat),
    }))
})
const categoryFilterActive = computed(() => statsHiddenCategories.value.size > 0)

function toggleStatsCategory(cat) {
  const next = new Set(statsHiddenCategories.value)
  if (next.has(cat)) next.delete(cat)
  else next.add(cat)
  statsHiddenCategories.value = next
}
function showAllStatsCategories() {
  statsHiddenCategories.value = new Set()
}

const timeScale = computed(() => props.trace?.timeScale || 'ns')
const uxEvents = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return harvestUxEvents(tr, r?.lo ?? null, r?.hi ?? null)
})
// Like uxEvents, with the slices that CPU time is counted from.
const cpuSlices = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return harvestCpuSlices(tr, r?.lo ?? null, r?.hi ?? null, uxEvents.value)
})
const dispatchSampleMap = computed(() => {
  const tr = props.trace
  if (!tr) return {}
  const r = statsRange.value
  const map = {}
  for (const [mk, data] of collectDispatchLatencyByMk(tr, r?.lo ?? null, r?.hi ?? null)) {
    const samples = (data.samples || []).map(v => Math.trunc(v || 0)).filter(v => v > 0)
    if (samples.length) map[mk] = samples
  }
  return map
})
const mutexWaitRows = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return mutexWaitsInRange(tr, r?.lo ?? null, r?.hi ?? null)
})
const allAnomalyRows = computed(() => detectTimelineAnomalies(
  uxEvents.value, null, mutexWaitRows.value, props.analysisSettings?.taskDeadlines || {},
  props.trace?.timeScale, cpuSlices.value, statsRange.value?.lo ?? null, statsRange.value?.hi ?? null,
))
const anomalyRows = computed(() => allAnomalyRows.value.slice(0, 12))
const sortedAnomalyRows = computed(() =>
  sortStatsRows(anomalyRows.value, tableSort.value.anomalies, ANOMALY_SORT_ACCESSORS))
const worstRows = computed(() => collectWorstEvents(uxEvents.value, 12))
const sortedWorstRows = computed(() =>
  sortStatsRows(worstRows.value, tableSort.value.worst, ANOMALY_SORT_ACCESSORS))
const responseModel = computed(() => analyzeResponseTimes(uxEvents.value))
const responseRows = computed(() => responseModel.value.rows || [])
const sortedResponseRows = computed(() =>
  sortStatsRows(responseRows.value, tableSort.value.response, RESPONSE_SORT_ACCESSORS))
const critPathRows = computed(() => criticalPathRows(uxEvents.value, 8))
const sortedCritPathRows = computed(() =>
  sortStatsRows(critPathRows.value, tableSort.value.crit_path, CRIT_PATH_SORT_ACCESSORS))
const preemptPairs = computed(() => new PreemptionPairs(uxEvents.value))
const preemptRankRows = computed(() => preemptorRanking(preemptPairs.value, 16))
const sortedPreemptRankRows = computed(() =>
  sortStatsRows(preemptRankRows.value, tableSort.value.preempt_rank, PREEMPT_RANK_SORT_ACCESSORS))
const preemptMatrixModel = computed(() => preemptionMatrix(preemptPairs.value, 12))
const sortedPreemptMatrixTasks = computed(() => {
  const tasks = preemptMatrixModel.value.tasks || []
  const cells = preemptMatrixModel.value.cells || {}
  const acc = { victim: t => String(t.task || '').toLowerCase() }
  for (const col of tasks) {
    acc[col.mk] = victim => Number(cells[`${victim.mk}|${col.mk}`]?.ns || 0)
  }
  return sortStatsRows(tasks, tableSort.value.preempt_matrix, acc)
})
const allMutexBlockRows = computed(() => mutexBlockingTable(mutexWaitRows.value, null))
const mutexBlockRows = computed(() => allMutexBlockRows.value.slice(0, 24))
const sortedMutexBlockRows = computed(() =>
  sortStatsRows(mutexBlockRows.value, tableSort.value.mutex_block, MUTEX_BLOCK_SORT_ACCESSORS))
const blockerRows = computed(() => topBlockingContributors(uxEvents.value, mutexWaitRows.value, 12))
const sortedBlockerRows = computed(() =>
  sortStatsRows(blockerRows.value, tableSort.value.mutex_blockers, BLOCKER_SORT_ACCESSORS))
const coreTimeModel = computed(() => {
  const tr = props.trace
  const r = statsRange.value
  return coreUtilOverTime(
    cpuSlices.value,
    tr?.coreNames || tr?.core_names || [],
    r?.lo ?? null,
    r?.hi ?? null,
  )
})
const sortedCoreTimeBins = computed(() => {
  const cores = coreTimeModel.value.cores || []
  const acc = { ...CORE_TIME_BIN_SORT_ACCESSORS }
  for (const core of cores) {
    acc[core] = row => Number(row.cells?.[core]?.pct || 0)
  }
  return sortStatsRows(coreTimeModel.value.bins || [], tableSort.value.core_time, acc)
})
const jitterRows = computed(() => unifiedJitter(uxEvents.value, dispatchSampleMap.value, props.trace?.taskRepr))
const sortedJitterRows = computed(() =>
  sortStatsRows(jitterRows.value, tableSort.value.jitter, JITTER_SORT_ACCESSORS))
watch(jitterRows, (rows) => {
  // A task without samples in the scope stays chosen; one of another trace doesn't.
  if (props.trace?.segByMergeKey?.has(distribMk.value)) return
  distribMk.value = String(rows[0]?.mk || '')
}, { immediate: true })
const distribTaskOptions = computed(() => [
  { value: '', label: '(select)' },
  ...jitterRows.value.map(row => ({ value: row.mk, label: row.task })),
])
const patternRows = computed(() => recurringPatterns(allAnomalyRows.value, 2))
const sortedPatternRows = computed(() =>
  sortStatsRows(patternRows.value, tableSort.value.patterns, PATTERN_SORT_ACCESSORS))

const statsSpanNs = computed(() => {
  const r = statsRange.value
  const tr = props.trace
  if (r) return Math.max(1, r.hi - r.lo)
  if (!tr) return 1
  return Math.max(1, (tr.timeMax ?? tr.time_max ?? 0) - (tr.timeMin ?? tr.time_min ?? 0))
})

const periodRows = computed(() => analyzeTaskPeriods(uxEvents.value, 3))
const sortedPeriodRows = computed(() =>
  sortStatsRows(periodRows.value, tableSort.value.period, PERIOD_SORT_ACCESSORS))

const taskCoreModel = computed(() => {
  const tr = props.trace
  const cores = tr?.coreNames || tr?.core_names || []
  return taskCoreMatrix(cpuSlices.value, cores, statsSpanNs.value)
})
const sortedTaskCoreRows = computed(() => {
  const cores = taskCoreModel.value.cores || []
  const acc = { task: r => String(r.task || '').toLowerCase() }
  for (const core of cores) {
    acc[core] = r => Number(r.cells?.[core]?.pct_span || 0)
  }
  return sortStatsRows(taskCoreModel.value.rows || [], tableSort.value.task_core, acc)
})

const waitOwnerModel = computed(() => waiterOwnerMatrix(mutexWaitRows.value))
const sortedWaitOwnerTasks = computed(() => {
  const tasks = waitOwnerModel.value.tasks || []
  const cells = waitOwnerModel.value.cells || {}
  const acc = { waiter: t => String(t.task || '').toLowerCase() }
  for (const owner of tasks) {
    acc[owner.mk] = waiter => Number(cells[`${waiter.mk}|${owner.mk}`]?.ns || 0)
  }
  return sortStatsRows(tasks, tableSort.value.wait_owner, acc)
})

function healthTone(score) {
  if (score >= 80) return 'ok'
  if (score >= 60) return 'warn'
  return 'fail'
}

function onPeriodCellClick(row, key) {
  if (!row) return
  if (key === 'plot') {
    openTaskPlot(row.mk, 'inter')
    return
  }
  onUxEventClick({ ...(row[key] || row.worst_ev), section: 'period', mk: row.mk, task: row.task })
}

function onResponseCellClick(row, key) {
  if (!row) return
  if (key === 'plot') {
    openTaskPlot(row.mk, 'response')
    return
  }
  const ev = row[key] || row.worst_ev || row
  onUxEventClick({ ...ev, section: 'response', mk: row.mk, task: row.task })
}

function onCritPathCellClick(row, key) {
  if (!row) return
  const ev = (key && row[key]) || row
  onUxEventClick({ ...ev, section: 'crit_path', mk: row.mk, task: row.task })
}

function onJitterCellClick(row, kind) {
  if (!row?.mk) return
  openTaskPlot(row.mk, kind || 'exec')
}

function onTaskCoreCellClick(row, core) {
  if (!row) return
  if (!core) {
    taskCoreSelection.value = { mk: row.mk, task: row.task, core: '' }
    emit('highlightTask', row.mk)
    return
  }
  const cell = row.cells?.[core]
  if (!cell?.ns) return
  taskCoreSelection.value = { mk: row.mk, task: row.task, core }
  onUxEventClick({
    kind: 'exec',
    task: row.task,
    mk: row.mk,
    start: cell.start,
    stop: cell.stop,
    duration: cell.ns,
    jump_ns: cell.jump_ns,
    section: 'task_core',
  })
}

const taskCoreSelectionLabel = computed(() => {
  const s = taskCoreSelection.value
  if (!s?.mk) return 'Select a cell for investigation actions'
  if (s.core) return `Selected: ${s.task || s.mk} @ ${s.core}`
  return `Selected: ${s.task || s.mk}`
})

function onTaskCoreHighlight() {
  const mk = taskCoreSelection.value?.mk
  if (mk) emit('selectTask', mk)
}

function onTaskCoreFilter() {
  const s = taskCoreSelection.value
  if (!s?.mk) return
  const label = s.core ? `${s.task || s.mk} @ ${s.core}` : (s.task || s.mk)
  emit('filterTimeline', { mergeKeys: [s.mk], pairLabel: label })
}

function onTaskCoreShowMigrations() {
  const mk = taskCoreSelection.value?.mk
  if (mk) emit('selectTask', mk)
  applyDemoSections({ id: 'migrations', expand: true, scroll: 'migrations', collapse_others: false, remember: true })
}

function onWaitOwnerCellClick(cell) {
  if (!cell?.ns) return
  onUxEventClick({
    ...cell,
    mk: cell.waiter_mk,
    task: cell.waiter,
    duration: cell.ns,
    section: 'wait_owner',
  })
}

function onPreemptMatrixCellClick(cell) {
  if (!cell?.ns) return
  onUxEventClick({
    ...cell,
    mk: cell.victim_mk || cell.victim,
    task: cell.victim,
    duration: cell.ns,
    section: 'preempt_matrix',
  })
}

function onMutexBlockClick(row) {
  if (!row) return
  const mk = String(row.mk || row.worst?.waiter_mk || '')
  const obj = String(row.object || '')
  if (mk && obj) {
    openMutexWaitPlot(mk, obj)
    return
  }
  const ev = row.worst || row
  onUxEventClick({
    ...ev,
    mk: ev.waiter_mk || row.mk,
    task: ev.waiter || row.task,
    duration: ev.duration || row.max_ns,
    section: 'mutex_block',
  })
}

function onCoreTimeClick(row) {
  if (!row) return
  onUxEventClick({
    ...row,
    task: row.peak_core || 'CPU',
    mk: row.peak_core || '',
    duration: Math.max(1, (row.stop || 0) - (row.start || 0)),
    section: 'core_time',
  })
}

function onTaskHealthClick(row, band) {
  if (!row) return
  if (row.mk) emit(band ? 'selectTask' : 'highlightTask', row.mk)
  const sid = band ? (HEALTH_BAND_SECTION[band] || 'task_health') : 'task_health'
  applyDemoSections({ id: sid, expand: true, scroll: sid, collapse_others: false, remember: true })
}

function uxKindLabel(kind) {
  return KIND_LABEL[kind] || kind
}

function onUxEventClick(ev) {
  if (!ev) return
  const note = `${ev.task || ev.mk} — ${ev.reason || ev.kind || 'episode'}`
  const segs = props.trace?.segByMergeKey?.get(ev.mk) || []
  const jump = ev.jump_ns ?? ev.start
  const seg = segs.find(s => s.start === jump || (s.start <= ev.start && s.end > ev.start))
    || segs[0]
    || null
  emit('plotPointActivate', { ns: jump, note, segment: seg })
  emit('exploreRange', {
    lo: ev.start,
    hi: Math.max(ev.stop || ev.start + 1, ev.start + 1),
    mk: ev.mk,
    section: ev.section || ({ exec: 'exec', block: 'block', inter: 'inter', migration: 'migrations' })[ev.kind],
    note,
    ns: jump,
  })
}

function onAnomalyRowClick(row) {
  lastAnomaly.value = row
  onUxEventClick(row)
}

function onInvestigateAnomaly() {
  if (!aiFeatureEnabled.value) return
  let ev = lastAnomaly.value
  const r = statsRange.value
  // The cursors may have moved away from it.
  if (ev && r && (ev.start > r.hi || (ev.stop ?? ev.start) < r.lo)) ev = null
  ev = ev || anomalyRows.value[0]
  if (!ev) return
  const extra = `Investigate this timeline anomaly: kind=${ev.kind || ''} task=${ev.task || ev.mk || ''} jump:${Math.trunc(ev.jump_ns || ev.start || 0)} duration=${Math.trunc(ev.duration || 0)} why=${ev.reason || ''}.`
  emit('query-ai', { template: 'investigate', extra })
}

const distribSummary = computed(() => {
  const mk = distribMk.value
  if (!mk) return 'Select a task to see n / p50 / p99 / sparkline.'
  const model = distributionExplorer(uxEvents.value, distribKind.value, mk, dispatchSampleMap.value)
  if (!model) return 'No samples for this metric × task in scope.'
  const scale = timeScale.value
  return `n=${model.n || 0}  min=${formatTime(model.min_ns, scale)}  p50=${formatTime(model.p50_ns, scale)}  p99=${formatTime(model.p99_ns, scale)}  max=${formatTime(model.max_ns, scale)}  CV=${((model.cv || 0) * 100).toFixed(1)}%  ${model.spark || ''}`
})

const distribSamples = computed(() => (distribMk.value
  ? distributionMetricSamples(
    uxEvents.value, distribKind.value, distribMk.value, dispatchSampleMap.value)
  : []))

const distribZoom = usePlotZoom(
  () => distribHistogramModel.value,
  () => [distribSamples.value, distribScaleMode.value],
)

const distribHistogramModel = computed(() => {
  if (!distribSamples.value.length) return null
  return buildHistogramModel(distribSamples.value, {
    scaleMode: distribScaleMode.value,
    formatValue: (value, decimals) => formatTime(value, timeScale.value, decimals),
    valueAsTime: true,
    color: '#5B9BD5',
    showVariability: true,
    view: distribZoom.view.value,
    ...distribSize.value,
    // It has no numbers beside it.
    margin: { left: 16, right: 16 },
  })
})

function onOpenDistributionPlot() {
  const mk = distribMk.value
  if (!mk) return
  const model = distributionExplorer(uxEvents.value, distribKind.value, mk, dispatchSampleMap.value) || {}
  const kind = model.plot_kind || distribKind.value
  if (kind === 'preempt') {
    const rec = preemptRankRows.value.find(r => String(r.mk || '') === String(mk))
    const top = (rec?.top || [])[0]
    const label = String(top?.task || top?.mk || '')
    if (!label) return
    openPreemptPlot(mk, label)
    return
  }
  openTaskPlot(mk, kind)
}

function queryDistributionWithAi(source) {
  if (!aiFeatureEnabled.value) return
  const fromPlot = source === 'plot'
  const kind = fromPlot
    ? (openPlotRef.value?.kind || '')
    : distribKind.value
  const mk = fromPlot
    ? (openPlotRef.value?.mk || openPlotRef.value?.pairKey || openPlotRef.value?.core || '')
    : distribMk.value
  if (!fromPlot && !mk) return
  const title = fromPlot
    ? (plotData.value?.title || 'Metrics plot')
    : 'Distribution Explorer'
  const extra = `Explain this statistics distribution: metric=${kind} task=${mk} title=${title}. Use query_raw_metric and search_timeline. Identify the tail, jitter, and the next Statistics page or timeline jump.`
  emit('query-ai', { template: 'investigate', extra })
}

const tickHealth = computed(() => {
  const r = statsRange.value
  return tickHealthReport(props.trace, r?.lo ?? null, r?.hi ?? null)
})

function fmtTime(ns) {
  return formatTime(ns, props.trace.timeScale)
}

const scopeRangeLabel = computed(() => {
  const r = statsRange.value
  if (!r) {
    return placedCursorCount.value < 2
      ? 'Place 2+ cursors to measure a time window'
      : ''
  }
  const scale = props.trace.timeScale
  return `C1–C${r.nCursors}: ${formatTime(r.lo, scale)} … ${formatTime(r.hi, scale)} (${formatTime(r.hi - r.lo, scale)})`
})

const spanStr = computed(() => {
  const tr = props.trace
  const r = statsRange.value
  const ns = r ? (r.hi - r.lo) : (tr.timeMax - tr.timeMin)
  return formatTime(ns, tr.timeScale)
})

const summaryTaskCount = computed(() => {
  const tr = props.trace
  const r = statsRange.value
  if (!r) return tr.tasks.length
  let n = 0
  for (const segs of tr.segByMergeKey.values()) {
    if (segs.some(s => segOverlapsRange(s, r.lo, r.hi))) n++
  }
  return n
})

const summarySegCount = computed(() => {
  const tr = props.trace
  const r = statsRange.value
  if (!r) return tr.segments.length
  let n = 0
  for (const segs of tr.segByMergeKey.values()) {
    for (const s of segs) {
      if (s.end <= r.lo) continue
      if (s.start > r.hi) break
      if (segOverlapsRange(s, r.lo, r.hi)) n++
    }
  }
  return n
})

const summaryStiCount = computed(() => {
  const tr = props.trace
  const r = statsRange.value
  if (!r) {
    return tr.stiEvents.filter(ev => !isStiTagChannel(ev.target)).length
  }
  return tr.stiEvents.filter(
    ev => !isStiTagChannel(ev.target) && ev.time >= r.lo && ev.time <= r.hi,
  ).length
})

const schedulingSummary = computed(() => {
  const tr = props.trace
  if (!tr) return null
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  const { contextSwitches, coreGaps, gapMax } = schedulingStats(tr, lo, hi)
  if (contextSwitches <= 0) return null
  const scale = tr.timeScale
  const hasGaps = coreGaps.length > 0
  const avg = hasGaps
    ? roundHalfEven(coreGaps.reduce((a, b) => a + b, 0) / coreGaps.length)
    : 0
  return {
    contextSwitches,
    hasGaps,
    gapAvg: hasGaps ? formatTime(avg, scale) : '',
    gapMax: hasGaps ? formatTime(gapMax, scale) : '',
  }
})

// ---- Core Utilization (excl. IDLE/TICK) --------------------------------
const coreStats = computed(() => {
  const tr = props.trace
  if (!tr || !tr.coreNames || tr.coreNames.length === 0) return []
  const r = statsRange.value
  const total = r ? (r.hi - r.lo) : (tr.timeMax - tr.timeMin)
  if (total <= 0) return []
  return tr.coreNames.map(core => {
    const segs = traceMapGet(tr.coreSegs, core) || []
    let active = 0
    for (const s of segs) {
      const { name } = parseTaskName(s.task)
      if (name === 'TICK' || isIdleTaskName(name)) continue
      active += r ? segOverlapNs(s, r.lo, r.hi) : (s.end - s.start)
    }
    return { core, pct: 100.0 * active / total }
  })
})

// ---- Load Balance Score (Feature 2) ------------------------------------
const loadBalanceScore = computed(() => {
  const cs = coreStats.value
  const lb = loadBalanceMetrics(cs.map(c => c.pct))
  if (!lb) return null
  const score = lb.score
  const gini = lb.gini
  const stddev = lb.stddev
  const zone = classifyLoadBalance(score, stddev)
  return {
    score,
    gini,
    stddev,
    zone,
    amber: zone === 'amber' || zone === 'red',
    red: zone === 'red',
  }
})

// ---- Analysis Findings (Export HTML) -----------------------------------
// Per-export "anonymize task names" toggle; seeded from the AI "anonymize
// for cloud" setting so a privacy-minded user gets it by default.
const exportAnon = ref(!!(props.analysisSettings && props.analysisSettings.aiRedactTaskNames))

const analysisFindings = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return collectTraceAnalysisFindings(
    tr,
    r?.lo ?? null,
    r?.hi ?? null,
    props.analysisSettings || {},
  )
})

// ---- Top 10 tasks by CPU -----------------------------------------------
const topTasks = computed(() => {
  const tr = props.trace
  if (!tr) return []
  // Until the range's times are there, the full trace's with its own total.
  const { total, times } = (statsRange.value && workerTaskCpu.value)
    || { total: tr.timeMax - tr.timeMin, times: tr.taskCpuNs || [] }
  if (total <= 0) return []
  return times.slice(0, 10).map(([mk, t]) => ({
    mk,
    name: taskDisplayName(taskReprGet(tr, mk) || mk),
    pct: 100.0 * t / total,
  }))
})

const execSliceStats = computed(() => workerExecRows.value)

const blockingStats = computed(() => workerBlockRows.value)

const migrationStats = computed(() => {
  if (migrationCollapsed.value) return []
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  return migrationRows(tr, lo, hi)
})

const migrationSummary = computed(() => {
  const tr = props.trace
  if (!tr) return { hasData: false }
  const r = statsRange.value
  return summarizeMigrations(tr, r?.lo ?? null, r?.hi ?? null)
})

const migrationSummaryText = computed(() => {
  const s = migrationSummary.value || {}
  if (!s.hasData) return ''
  const bits = [
    `Total ${s.total || 0}`,
    `Rate ${s.rateLabel || '—'}`,
    `Median dwell ${s.medianDwell || '—'}`,
  ]
  if (s.topTask) bits.push(`Most migrated ${s.topTask.name} (${s.topTask.count})`)
  if (s.topPair) bits.push(`Hottest ${s.topPair.from}→${s.topPair.to} (${s.topPair.count})`)
  if (s.thrashHint) bits.push(s.thrashHint)
  return bits.join(' · ')
})

function onMigrationSummaryTask() {
  const top = migrationSummary.value?.topTask
  if (!top?.mk) return
  emit('selectTask', top.mk)
  applyDemoSections({ id: 'task_core', expand: true, scroll: 'task_core', collapse_others: false, remember: true })
}

function onMigrationSummaryPair() {
  const pair = migrationSummary.value?.topPair
  if (!pair?.from || !pair?.to) return
  applyDemoSections({ id: 'core_pairs', expand: true, scroll: 'core_pairs', collapse_others: false, remember: true })
  emit('openPairHeatmap', { fromCore: pair.from, toCore: pair.to })
}

const sortedMigrationStats = computed(() =>
  sortStatsRows(migrationStats.value, tableSort.value.migrations, MIGRATION_SORT_ACCESSORS))

const sortedExecSliceStats = computed(() =>
  sortStatsRows(execSliceStats.value, tableSort.value.exec, EXEC_SORT_ACCESSORS))

const sortedBlockingStats = computed(() =>
  sortStatsRows(blockingStats.value, tableSort.value.block, BLOCK_SORT_ACCESSORS))

// Review item B11 — quantisation caveat under the Execution / Blocking tables.
const execResolutionNote = computed(() => {
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  return resolutionNote(props.trace, allTimingSamples(props.trace, 'exec', lo, hi), lo, hi)
})
const blockResolutionNote = computed(() => {
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  return resolutionNote(props.trace, allTimingSamples(props.trace, 'block', lo, hi), lo, hi)
})

const interArrivalStats = computed(() => workerInterRows.value)

const sortedInterArrivalStats = computed(() =>
  sortStatsRows(interArrivalStats.value, tableSort.value.inter, INTER_SORT_ACCESSORS))

const sortedTickHealthGaps = computed(() =>
  sortStatsRows(
    tickHealth.value.largeGaps.slice(0, 8),
    tableSort.value.health,
    HEALTH_GAP_SORT_ACCESSORS,
  ))

const sortedPreemptionStats = computed(() =>
  sortStatsRows(preemptionRows.value, tableSort.value.preemption, PREEMPTION_SORT_ACCESSORS))

const intervalStats = computed(() => {
  if (intervalsCollapsed.value) return []
  const tr = props.trace
  if (!tr?.intervalIds?.length) return []
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  return intervalStatsRows(tr, lo, hi)
})

function _scopedNote(collapsed, fn) {
  if (collapsed.value || !props.trace) return ''
  const r = statsRange.value
  return fn(props.trace, r?.lo ?? null, r?.hi ?? null)
}
const percentileNotes = computed(() => ({
  activation: percentileSampleNote((sortedActivationStats.value || []).map(r => r.count)),
  exec: percentileSampleNote((sortedExecSliceStats.value || []).map(r => r.runs)),
  block: percentileSampleNote((sortedBlockingStats.value || []).map(r => r.gaps)),
  dispatch: percentileSampleNote((sortedDispatchLatencyStats.value || []).map(r => r.activations)),
  inter: percentileSampleNote((sortedInterArrivalStats.value || []).map(r => r.runs)),
  intervals: percentileSampleNote((sortedIntervalStats.value || []).map(r => r.count)),
  tags: percentileSampleNote((sortedTagStats.value || []).map(r => r.count)),
}))
const migrationBaselineNoteText = computed(() => _scopedNote(migrationCollapsed, migrationGapBaselineNote))
const dispatchSourceNoteText = computed(() => _scopedNote(dispatchCollapsed,
  (tr, lo, hi) => dispatchSourceNote(tr, collectDispatchLatencyByMk(tr, lo, hi))))
const priorityHolderNoteText = computed(() => _scopedNote(priorityCollapsed, priorityHolderNote))
const suspendedNoteText = computed(() => _scopedNote(lifecycleCollapsed, suspendedDurationNote))
const affinityChangeNoteText = computed(() => _scopedNote(affinityCollapsed, affinityChangeNote))
const intervalExecNoteText = computed(() => _scopedNote(intervalsCollapsed, intervalExecNote))

const intervalBoundaryNoteText = computed(() => {
  if (intervalsCollapsed.value) return ''
  const r = statsRange.value
  return intervalBoundaryNote(intervalBoundaryCount(props.trace, r?.lo ?? null, r?.hi ?? null))
})

const sortedIntervalStats = computed(() =>
  sortStatsRows(intervalStats.value, tableSort.value.intervals, INTERVAL_SORT_ACCESSORS))

const tagStats = computed(() => {
  if (tagsCollapsed.value) return []
  const tr = props.trace
  if (!tr?.tagChannels?.length) return []
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  return tagStatsRows(tr, lo, hi, props.tagRepresentations)
})

const sortedTagStats = computed(() =>
  sortStatsRows(tagStats.value, tableSort.value.tags, TAG_SORT_ACCESSORS))

const priorityStats = computed(() => {
  if (priorityCollapsed.value) return []
  const tr = props.trace
  if (!tr?.hasPriorityInstrumentation) return []
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  return priorityStatsRows(tr, lo, hi)
})

const sortedPriorityStats = computed(() =>
  sortStatsRows(priorityStats.value, tableSort.value.priority, PRIORITY_SORT_ACCESSORS))

const syncStats = computed(() => {
  const tr = props.trace
  if (!tr?.hasSyncObjectInstrumentation) return []
  const r = statsRange.value
  return syncObjectStatsRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const syncExclusionNoteText = computed(() => syncExclusionNote(syncStats.value))

const syncIssueList = computed(() => {
  const tr = props.trace
  if (!tr?.hasSyncObjectInstrumentation) return []
  const r = statsRange.value
  return syncObjectIssueRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const syncIssueDisplay = computed(() => capStatsTableRows(syncIssueList.value))

const sortedSyncIssueList = computed(() =>
  sortStatsRows(syncIssueDisplay.value.rows, tableSort.value.sync_issues, SYNC_ISSUE_SORT_ACCESSORS))

const sortedSyncStats = computed(() =>
  sortStatsRows(syncStats.value, tableSort.value.sync, SYNC_OBJECT_SORT_ACCESSORS))

const queueStats = computed(() => {
  const tr = props.trace
  if (!tr?.hasSyncObjectInstrumentation) return []
  const r = statsRange.value
  return syncObjectStatsRows(tr, r?.lo ?? null, r?.hi ?? null, { kindFilter: 'queue' })
})

const sortedQueueStats = computed(() =>
  sortStatsRows(queueStats.value, tableSort.value.queue, SYNC_OBJECT_SORT_ACCESSORS))

const lifecycleStats = computed(() => {
  const tr = props.trace
  if (!tr?.stiEvents?.length) return []
  const r = statsRange.value
  return buildTaskLifecycleRows(tr.stiEvents, tr.taskRepr, r?.lo ?? null, r?.hi ?? null, tr.taskCreateTimes, tr.segByMergeKey)
})

const sortedLifecycleStats = computed(() =>
  sortStatsRows(lifecycleStats.value, tableSort.value.lifecycle, LIFECYCLE_SORT_ACCESSORS))

const corePairRows = computed(() => {
  const tr = props.trace
  if (!tr?.migrations?.length) return []
  const r = statsRange.value
  return buildCorePairRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const sortedCorePairRows = computed(() =>
  sortStatsRows(corePairRows.value, tableSort.value.core_pairs, CORE_PAIR_SORT_ACCESSORS))

const corePairSelection = ref(null)
watch(corePairRows, () => { corePairSelection.value = null })
const corePairSelectionLabel = computed(() => {
  const s = corePairSelection.value
  if (!s) return 'Select a core pair for investigation actions'
  const pct = s.count ? (100 * s.bounces / s.count) : 0
  return `${s.fromCore} → ${s.toCore}  ·  count ${s.count}  ·  bounce ${s.bounces} (${toFixedEven(pct, 1)}%)  ·  avg gap ${formatMigGapNs(s.avgGapNs)}`
})

function selectCorePair(row) {
  if (!row) return
  corePairSelection.value = row
  openPairPlot(row.fromCore, row.toCore)
}

function onCorePairShowEvents() {
  const s = corePairSelection.value
  const tr = props.trace
  if (!s || !tr) return
  const r = statsRange.value
  const migs = pairMigrations(tr, s.fromCore, s.toCore, r?.lo ?? null, r?.hi ?? null)
  if (!migs.length) return
  const first = migs[0]
  const mk = first.mergeKey || ''
  const target = resolveTimestampEvidence(first.ns, {
    mk,
    note: `Core-pair ${s.fromCore} → ${s.toCore}`,
    timeMin: tr.timeMin,
    timeMax: tr.timeMax,
  })
  if (!target.ok) return
  emit('segmentJump', target.ns)
  if (mk) emit('selectTask', mk)
}

function onCorePairFilterTimeline() {
  const s = corePairSelection.value
  const tr = props.trace
  if (!s || !tr) return
  const r = statsRange.value
  const migs = pairMigrations(tr, s.fromCore, s.toCore, r?.lo ?? null, r?.hi ?? null)
  const mks = []
  const seen = new Set()
  for (const m of migs) {
    const mk = m.mergeKey || ''
    if (!mk || seen.has(mk)) continue
    seen.add(mk)
    mks.push(mk)
  }
  if (!mks.length) return
  emit('filterTimeline', { mergeKeys: mks, pairLabel: `${s.fromCore} → ${s.toCore}` })
}

function onCorePairOpenStatistics() {
  const s = corePairSelection.value
  if (!s) return
  skipScrollRestore.value = true
  applyDemoSections({ id: 'core_pairs', expand: true, scroll: 'core_pairs', collapse_others: false, remember: true })
  openPairPlot(s.fromCore, s.toCore)
}

const coreTimeBreakdown = computed(() => {
  const tr = props.trace
  if (!tr?.coreNames?.length) return []
  const r = statsRange.value
  return buildCoreTimeBreakdown(tr, r?.lo ?? null, r?.hi ?? null)
})

const sortedCoreTimeBreakdown = computed(() =>
  sortStatsRows(coreTimeBreakdown.value, tableSort.value.core_breakdown, CORE_BREAKDOWN_SORT_ACCESSORS))

const concurrentCoreStats = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return concurrentCoreActiveRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const sortedConcurrentCoreStats = computed(() =>
  sortStatsRows(concurrentCoreStats.value, tableSort.value.concurrency, CONCURRENCY_SORT_ACCESSORS))

// Review item A1 — Switch Reason Breakdown.
const switchReasonStats = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return switchReasonRows(tr, r?.lo ?? null, r?.hi ?? null)
})
const sortedSwitchReasonStats = computed(() =>
  sortStatsRows(switchReasonStats.value, tableSort.value.switch_reason, SWITCH_REASON_SORT_ACCESSORS))

// Review items A2 + A9 — Scheduling Load Over Time.
const schedLoadStats = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return schedLoadOverTimeRows(tr, cpuSlices.value, r?.lo ?? null, r?.hi ?? null)
})
const sortedSchedLoadStats = computed(() =>
  sortStatsRows(schedLoadStats.value, tableSort.value.sched_load, SCHED_LOAD_SORT_ACCESSORS))

// Review item A3 — Fitted Periodic Deviation (vs. a fitted periodic grid).
const activationStats = computed(() => {
  if (activationCollapsed.value) return []
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return activationLatencyRows(tr, uxEvents.value, r?.lo ?? null, r?.hi ?? null)
})
const sortedActivationStats = computed(() =>
  sortStatsRows(activationStats.value, tableSort.value.activation, ACTIVATION_SORT_ACCESSORS))

// Review item A4 — Ready-Gap (Starvation).
const readyGapStats = computed(() => {
  if (readyGapCollapsed.value) return []
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return readyGapRows(tr, r?.lo ?? null, r?.hi ?? null)
})
const sortedReadyGapStats = computed(() =>
  sortStatsRows(readyGapStats.value, tableSort.value.ready_gap, READY_GAP_SORT_ACCESSORS))

// Review item A5 — Idle Analysis (per core + longest all-cores-idle window).
const idleModel = computed(() => {
  if (idleCollapsed.value) return { rows: [], allIdleSpanNs: 0, allIdleStartNs: 0 }
  const tr = props.trace
  if (!tr) return { rows: [], allIdleSpanNs: 0, allIdleStartNs: 0 }
  const r = statsRange.value
  return idleAnalysisRows(tr, r?.lo ?? null, r?.hi ?? null)
})
const sortedIdleStats = computed(() =>
  sortStatsRows(idleModel.value.rows, tableSort.value.idle, IDLE_SORT_ACCESSORS))

// Review item A8 — Queue Backlog / Semaphore Level.
const syncLevelStats = computed(() => {
  if (syncLevelCollapsed.value) return []
  const tr = props.trace
  if (!tr?.hasSyncObjectInstrumentation) return []
  const r = statsRange.value
  return syncLevelRows(tr, r?.lo ?? null, r?.hi ?? null)
})
const sortedSyncLevelStats = computed(() =>
  sortStatsRows(syncLevelStats.value, tableSort.value.sync_level, SYNC_LEVEL_SORT_ACCESSORS))

function syncLevelRowTip(row) {
  if (row?.peakStartNs != null) return 'Click to jump to peak onset'
  if (row?.firstStarveNs != null) return 'Click to jump to first starve'
  return 'No peak or starve sample to jump to'
}

function onSyncLevelRowClick(row) {
  if (!row) return
  let jump
  let note
  if (row.peakStartNs != null) {
    jump = row.peakStartNs
    note = `${row.label} — peak onset`
  } else if (row.firstStarveNs != null) {
    jump = row.firstStarveNs
    note = `${row.label} — first starve`
  } else {
    return
  }
  emit('plotPointActivate', { ns: jump, note, segment: null })
}

function fmtRatePerS(rate) {
  if (rate == null) return '—'
  if (Math.abs(rate) < 0.005) return '0/s'
  return `${rate.toFixed(2)}/s`
}
// Mirror the desktop `_sl_ev` -> `_activate_ux_event`: a scheduling-load row is a
// time bin, so selecting it marks the whole bin range on the timeline (not just a
// cursor drop at its start).
function onSchedLoadRowClick(row) {
  if (!row) return
  const note = `${row.busiestCore || 'CPU'} — episode`
  emit('plotPointActivate', { ns: row.jumpNs, note, segment: null })
  emit('exploreRange', {
    lo: row.start,
    hi: Math.max(row.stop, row.start + 1),
    mk: '',
    section: 'sched_load',
    note,
    ns: row.jumpNs,
  })
}

const switchOverheadStats = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return switchOverheadRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const sortedSwitchOverheadStats = computed(() =>
  sortStatsRows(switchOverheadStats.value, tableSort.value.switch_overhead, SWITCH_OVERHEAD_SORT_ACCESSORS))

const dispatchLatencyStats = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return dispatchLatencyRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const sortedDispatchLatencyStats = computed(() =>
  sortStatsRows(dispatchLatencyStats.value, tableSort.value.dispatch, DISPATCH_SORT_ACCESSORS))

const irqLatencyStats = computed(() => {
  const tr = props.trace
  if (!tr) return []
  const r = statsRange.value
  return interruptLatencyRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const irqLatencyRejectedNote = computed(() => {
  const tr = props.trace
  if (!tr) return ''
  const r = statsRange.value
  return formatInterruptLatencyRejected(
    interruptLatencyRejectedCount(tr, r?.lo ?? null, r?.hi ?? null))
})

const sortedIrqLatencyStats = computed(() =>
  sortStatsRows(irqLatencyStats.value, tableSort.value.irq_latency, IRQ_LATENCY_SORT_ACCESSORS))

const coreAffinityRows = computed(() => {
  const tr = props.trace
  if (!tr?.stiEvents?.length) return []
  const r = statsRange.value
  return buildCoreAffinityRows(tr, r?.lo ?? null, r?.hi ?? null)
})

const sortedAffinityRows = computed(() =>
  sortStatsRows(coreAffinityRows.value, tableSort.value.affinity, AFFINITY_SORT_ACCESSORS))

const deadlineViolations = computed(() => {
  const tr = props.trace
  if (!tr) return { sliceViolations: [], cpuViolations: [] }
  const r = statsRange.value
  return computeDeadlineViolations(
    tr,
    props.analysisSettings || {},
    r?.lo ?? null,
    r?.hi ?? null,
  )
})

const taskHealthRows = computed(() => {
  const dead = [
    ...deadlineViolations.value.sliceViolations.map(v => v.mk),
    ...deadlineViolations.value.cpuViolations.map(v => v.mk),
  ]
  return taskHealthScores(healthInputsFromEvents(uxEvents.value, statsSpanNs.value, dead, cpuSlices.value))
})
const sortedTaskHealthRows = computed(() =>
  sortStatsRows(taskHealthRows.value, tableSort.value.task_health, TASK_HEALTH_SORT_ACCESSORS))

const sortedDeadlineSliceRows = computed(() =>
  // Cap to the top 20 by duration first (desktop populates sv[:20]), then
  // let header clicks reorder that fixed set — not re-pick from the full list.
  sortStatsRows(
    deadlineViolations.value.sliceViolations.slice(0, 20),
    tableSort.value.deadline_slice,
    DEADLINE_SLICE_SORT_ACCESSORS,
  ))

const sortedDeadlineCpuRows = computed(() =>
  sortStatsRows(
    deadlineViolations.value.cpuViolations,
    tableSort.value.deadline_cpu,
    DEADLINE_CPU_SORT_ACCESSORS,
  ))

function deadlineSliceRowTitle(v) {
  const scale = props.trace?.timeScale || 'ns'
  return `Click to annotate '${v.label}' deadline slice at ${formatTimeFixed(v.startNs, scale)}`
}

const hasDeadlineConfig = computed(() => {
  const s = props.analysisSettings || {}
  const budget = Number(s.cpuBudgetPct)
  const deadlines = s.taskDeadlines || {}
  return (Number.isFinite(budget) && budget > 0) || Object.keys(deadlines).length > 0
})

function syncStatusClass(status) {
  if (status === 'error') return 'sync-status-error'
  if (status === 'warning') return 'sync-status-warning'
  return 'sync-status-ok'
}

// <td> for the Mutex/Semaphore & Queue "Bounce %" column (export HTML).
const SYNC_HIGH_BOUNCE_PCT = 25.0
function syncBouncePctCell(row) {
  if (!row.holdCount) return '<td class="empty">—</td>'
  const pct = Number(row.bouncePct || 0)
  const cls = pct >= SYNC_HIGH_BOUNCE_PCT ? 'sev-warning' : ''
  return `<td class="${cls}">${pct.toFixed(1)}%</td>`
}

function syncIssueSeverityClass(severity) {
  if (severity === 'error') return 'sync-status-error'
  if (severity === 'warning') return 'sync-status-warning'
  return ''
}

function onSyncIssueClick(issue) {
  if (issue?.timeNs == null) return
  const tr = props.trace
  const segment = tr ? segmentAtCoreTime(tr.coreSegs, issue.core, issue.timeNs, tr.coreSegStarts) : null
  emit('plotPointActivate', {
    ns: issue.timeNs,
    note: syncIssueAnnotationNote(issue),
    segment,
    syncIssue: true,
  })
}

function onLifecycleRowClick(row) {
  // Matches desktop's _on_lifecycle_row: jump to the task's creation time,
  // then highlight the task (no annotation is added for this camera-only jump).
  if (row.createNs != null) emit('segmentJump', row.createNs)
  emit('selectTask', row.mk)
}

function onDeadlineSliceClick(v) {
  if (!v || v.startNs == null) return
  emit('plotPointActivate', {
    ns: v.startNs,
    note: deadlineSliceAnnotationNote(props.trace, v),
    segment: v.segment || null,
  })
}

function priorityRowTitle(row) {
  return `Jump to first occurrence for ${row.label}`
}

function onPriorityRowClick(row) {
  const episodes = props.trace?.priorityEpisodesByMk?.get(row.mk) || []
  if (!episodes.length) return
  const ep = episodes.reduce((a, b) => (b.startNs < a.startNs ? b : a))
  emit('plotPointActivate', {
    ns: ep.startNs,
    note: priorityEpisodeNote(props.trace, ep),
    priorityRange: { startNs: ep.startNs, stopNs: ep.stopNs, mk: ep.mk },
  })
}

/** Boosts-count cell: secondary action, opens the duration distribution
 *  histogram for this task (web parity: desktop's `_boosts_col`). */
function onPriorityBoostsClick(row) {
  const range = statsRange.value
  const plot = _buildPriorityPlot(props.trace, row.mk, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk: row.mk, kind: 'priority' }
  selectedPlotPoint.value = -1
}

function activateExtremeSegment(mk, kind, seg, findMax) {
  if (!seg) return
  const note = extremeSegmentNote(props.trace, mk, kind, seg, findMax)
  emit('plotPointActivate', { ns: seg.start, note, segment: seg })
}

function jumpToPercentile(mk, kind, p) {
  const tr = props.trace
  if (!tr) return
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  if (kind === 'dispatch') {
    const ranked = dispatchLatencyPlotPoints(tr, mk, lo, hi).sort((a, b) => a.yValue - b.yValue)
    const point = ranked[percentileSampleIndex(ranked.length, p)]
    if (!point) return
    const name = taskDisplayName(taskReprGet(tr, mk) || mk)
    const note = `${name} — p${Math.round(p * 100)} dispatch latency (${formatTime(point.yValue, tr.timeScale)} ready→run)`
    emit('plotPointActivate', { ns: point.payload.start, note, segment: point.payload })
    return
  }
  const segs = tr.segByMergeKey?.get(mk) || []
  let seg = null
  if (kind === 'exec') seg = findPercentileExecSegment(segs, p, lo, hi, props.trace)
  else if (kind === 'block') seg = findPercentileBlockingSegment(segs, p, lo, hi)
  else if (kind === 'inter') seg = findPercentileInterArrivalSegment(segs, p, lo, hi)
  if (!seg) return
  emit('plotPointActivate', { ns: seg.start, note: percentileSegmentNote(tr, mk, kind, seg, p), segment: seg })
}

function jumpToSegment(mk, kind, findMax) {
  const tr = props.trace
  if (!tr) return
  const r = statsRange.value
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  const segs = tr.segByMergeKey?.get(mk) || []
  let seg = null
  if (kind === 'exec') {
    seg = findMax ? findWcetSegment(segs, lo, hi, props.trace) : findBcetSegment(segs, lo, hi, props.trace)
  } else if (kind === 'block') {
    seg = findExtremeBlockingSegment(segs, lo, hi, findMax)
  } else if (kind === 'inter') {
    seg = findExtremeInterArrivalSegment(segs, lo, hi, findMax)
  }
  if (seg) activateExtremeSegment(mk, kind, seg, findMax)
}

function openIrqLatencyPlot(row) {
  if (!row) return
  openPlotRef.value = {
    kind: 'irq_latency',
    mk: irqLatencyPlotKey(row.core, row.irq),
    core: row.core,
    irq: row.irq,
  }
  selectedPlotPoint.value = -1
}

function jumpToDispatchExtreme(row, findMax) {
  const seg = findMax ? row.maxSeg : row.minSeg
  if (!seg || !props.trace) return
  const latNs = findMax ? row.maxNs : row.minNs
  const tag = findMax ? 'max' : 'min'
  const note = `${row.label} — ${tag} dispatch latency (${formatTime(latNs, props.trace.timeScale)} ready→run)`
  emit('plotPointActivate', { ns: seg.start, note, segment: seg })
}

function _summarizeNumericSamples(samples) {
  if (!samples || samples.length === 0) return null
  const values = [...samples].sort((a, b) => a - b)
  const n = values.length
  const avg = values.reduce((sum, value) => sum + value, 0) / n
  return {
    avg,
    stddev: Math.sqrt(
      values.reduce((sum, value) => sum + ((value - avg) ** 2), 0) / n,
    ),
    p50: values[percentileSampleIndex(n, 0.5)],
    p5: values[percentileSampleIndex(n, 0.05)],
    p95: values[percentileSampleIndex(n, 0.95)],
  }
}

function _downloadBlob(filename, blob) {
  if (!blob) return
  const url = URL.createObjectURL(blob)
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  anchor.click()
  URL.revokeObjectURL(url)
}

function _downloadDataUrl(filename, dataUrl) {
  if (!dataUrl) return
  const anchor = document.createElement('a')
  anchor.href = dataUrl
  anchor.download = filename
  anchor.click()
}

function _safeFileName(title) {
  return title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'metrics-plot'
}

function _buildExecPlot(trace, mk, range) {
  let segs = trace?.segByMergeKey?.get(mk) || []
  if (segs.length === 0) return null
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  if (range) {
    segs = segs.filter(s => segFullyInRange(s, range.lo, range.hi))
  }
  const points = segs
    .filter(seg => seg.end > seg.start && !segOpenAtEnd(seg, trace))
    .map((seg, index) => ({
      index,
      xNs: seg.start,
      yValue: seg.end - seg.start,
      payload: seg,
      label: `${taskDisplayName(repr)}: ${formatTime(seg.end - seg.start, trace.timeScale)} at ${formatTime(seg.start, trace.timeScale)}`,
    }))
  return {
    kind: 'exec',
    mk,
    title: `${taskDisplayName(repr)} - Execution Time${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildInterPlot(trace, mk, range) {
  const segs = trace?.segByMergeKey?.get(mk) || []
  if (segs.length < 2) return null
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  const sorted = [...segs].sort((a, b) => a.start - b.start)
  const points = []
  for (let i = 1; i < sorted.length; i++) {
    if (range && (sorted[i].start < range.lo || sorted[i].start > range.hi)) continue
    const delta = sorted[i].start - sorted[i - 1].start
    if (delta <= 0) continue
    points.push({
      index: points.length,
      xNs: sorted[i].start,
      yValue: delta,
      payload: sorted[i],
      label: `${taskDisplayName(repr)}: ${formatTime(delta, trace.timeScale)} from ${formatTime(sorted[i - 1].start, trace.timeScale)}`,
    })
  }
  return {
    kind: 'inter',
    mk,
    title: `${taskDisplayName(repr)} - Inter-Arrival Time${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildBlockPlot(trace, mk, range) {
  const segs = trace?.segByMergeKey?.get(mk) || []
  if (segs.length < 2) return null
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = blockingTimePlotPoints(segs, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${taskDisplayName(repr)}: ${formatTime(pt.yValue, trace.timeScale)} blocked before ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'block',
    mk,
    title: `${taskDisplayName(repr)} - Off-CPU Gap${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildResponsePlot(trace, mk, range) {
  const evs = harvestUxEvents(trace, range?.lo ?? null, range?.hi ?? null)
    .filter(e => e && e.kind === 'exec' && String(e.mk || '') === String(mk))
  const model = analyzeResponseTimes(evs)
  const events = model.events || []
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  const points = events.map((ev, index) => ({
    index,
    xNs: ev.start,
    yValue: ev.duration,
    payload: ev,
    label: `${taskDisplayName(repr)}: ${formatTime(ev.duration, trace.timeScale)} ready→complete at ${formatTime(ev.start, trace.timeScale)}`,
  }))
  return {
    kind: 'response',
    mk,
    title: `${taskDisplayName(repr)} - Response Time (heuristic)${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildMigDwellPlot(trace, mk, range) {
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  const name = taskDisplayName(repr)
  const rawPoints = migrationDwellPlotPoints(trace, mk, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${name}: ${formatTime(pt.yValue, trace.timeScale)} dwell on ${pt.payload.core} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'mig_dwell',
    mk,
    title: `${name} — On-Core Dwell Time${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildMigRatePlot(trace, mk, range) {
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  const name = taskDisplayName(repr)
  const rawPoints = migrationRatePlotPoints(trace, mk, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${name}: ${formatTime(pt.yValue, trace.timeScale)} since previous migration at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'mig_rate',
    mk,
    title: `${name} — Time Between Migrations${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildMigGapPlot(trace, mk, range) {
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const repr = trace.taskRepr.get(mk) || mk
  const suffix = scopeSuffix(range)
  const name = taskDisplayName(repr)
  const rawPoints = migrationGapPlotPoints(trace, mk, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${name}: ${formatTime(pt.yValue, trace.timeScale)} blocked after ${pt.payload.fromCore}→${pt.payload.toCore} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'mig_gap',
    mk,
    title: `${name} — Migration Gap${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _pairHeader(trace, fromCore, toCore, range) {
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const migs = pairMigrations(trace, fromCore, toCore, lo, hi)
  if (!migs.length) return `${fromCore} → ${toCore} · 0 migr`
  const bounceNs = buildLockBounceNsSet(trace)
  const bounces = migs.filter(m => bounceNs.has(lockBounceKey(m))).length
  const bouncePct = 100 * bounces / migs.length
  const avgGap = Math.floor(migs.reduce((s, m) => s + (m.gapNs || 0), 0) / migs.length)
  return (
    `${fromCore} → ${toCore} · ${migs.length} migr · Bounce ${toFixedEven(bouncePct, 1)}% · ` +
    `Avg Gap ${formatMigrationGapTime(avgGap, trace.timeScale)}`
  )
}

function _buildPairGapPlot(trace, fromCore, toCore, range) {
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const suffix = scopeSuffix(range)
  const hdr = _pairHeader(trace, fromCore, toCore, range)
  const rawPoints = pairGapPlotPoints(trace, fromCore, toCore, lo, hi)
  const bounceNs = buildLockBounceNsSet(trace)
  const points = rawPoints.map((pt, index) => {
    const bounce = bounceNs.has(lockBounceKey(pt.payload)) ? ' · bounce' : ''
    return {
      index,
      xNs: pt.xNs,
      yValue: pt.yValue,
      payload: pt.payload,
      fillColor: pt.fillColor,
      label: `${fromCore}→${toCore}: ${formatTime(pt.yValue, trace.timeScale)} blocked after migration at ${formatTime(pt.xNs, trace.timeScale)}${bounce}`,
    }
  })
  return {
    kind: 'pair_gap',
    fromCore,
    toCore,
    pairKey: pairPlotKey(fromCore, toCore),
    title: `${hdr} — Migration Gap${suffix}`,
    color: coreColor(fromCore),
    points,
  }
}

function _buildPairRatePlot(trace, fromCore, toCore, range) {
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const suffix = scopeSuffix(range)
  const hdr = _pairHeader(trace, fromCore, toCore, range)
  const rawPoints = pairRatePlotPoints(trace, fromCore, toCore, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    fillColor: pt.fillColor,
    label: `${fromCore}→${toCore}: ${formatTime(pt.yValue, trace.timeScale)} since previous pair migration at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'pair_rate',
    fromCore,
    toCore,
    pairKey: pairPlotKey(fromCore, toCore),
    title: `${hdr} — Time Between Pair Migrations${suffix}`,
    color: coreColor(fromCore),
    points,
  }
}

function _buildPreemptPlot(trace, victimMk, preemptor, range) {
  const repr = trace?.taskRepr?.get(victimMk) || victimMk
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = preemptionChainPlotPoints(trace, victimMk, preemptor, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${taskDisplayName(repr)} ← ${preemptor}: ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'preempt',
    mk: victimMk,
    preemptor,
    title: `${taskDisplayName(repr)} ← preempted by ${preemptor}${suffix}`,
    color: taskColor(victimMk, repr),
    points,
  }
}

function _buildTickDistPlot(trace, range) {
  const suffix = scopeSuffix(range)
  let times = trace?.tickStiTimes || []
  let counts = trace?.tickStiCounts || []
  if (range) {
    const inScope = (_, i) => trace.tickStiTimes[i] >= range.lo && trace.tickStiTimes[i] <= range.hi
    times = times.filter(inScope)
    counts = counts.filter(inScope)
  }
  const points = []
  for (let i = 1; i < times.length; i++) {
    // The same count again is a caught-up tick, not an interval, as in analyzeTickHealth.
    if (counts[i] != null && counts[i] === counts[i - 1]) continue
    const delta = times[i] - times[i - 1]
    points.push({
      index: points.length,
      xNs: times[i],
      yValue: delta,
      payload: null,
      label: `Tick #${i}: interval ${formatTime(delta, trace.timeScale)} at ${formatTime(times[i], trace.timeScale)}`,
    })
  }
  return {
    kind: 'tick',
    title: `Tick Interval Distribution${suffix}`,
    color: '#64B5F6',
    points,
  }
}

function _buildDispatchPlot(trace, mk, range) {
  const segs = trace?.segByMergeKey?.get(mk) || []
  if (segs.length === 0) return null
  const repr = trace.taskRepr.get(mk) || mk
  const name = taskDisplayName(repr)
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = dispatchLatencyPlotPoints(trace, mk, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${name}: ${formatTime(pt.yValue, trace.timeScale)} dispatch latency at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'dispatch',
    mk,
    title: `${name} — Dispatch Latency${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildIrqLatencyPlot(trace, key, range) {
  const parsed = parseIrqLatencyPlotKey(key)
  if (!parsed || !trace) return null
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = interruptLatencyPlotPoints(trace, parsed.core, parsed.irq, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${parsed.core} IRQ ${parsed.irq}: interrupt latency ${formatTime(pt.yValue, trace.timeScale)} at marker ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'irq_latency',
    mk: key,
    core: parsed.core,
    irq: parsed.irq,
    title: `${parsed.core} IRQ ${parsed.irq} — Interrupt Latency${suffix}`,
    color: coreColor(parsed.core),
    points,
  }
}

function _buildSwitchOverheadPlot(trace, core, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = switchOverheadPlotPoints(trace, core, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: null,
    label: `${core}: switch overhead ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'switch_overhead',
    mk: core,
    core,
    title: `${core} — Kernel Switch Overhead${suffix}`,
    color: coreColor(core),
    points,
  }
}

function _buildConcurrencyPlot(trace, activeCores, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const n = Number(activeCores)
  const rawPoints = concurrencyLevelPlotPoints(trace, n, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: null,
    label: `${n} active cores: dwell ${formatTime(pt.yValue, trace.timeScale)} starting ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'concurrency',
    mk: String(n),
    activeCores: n,
    title: `${n} Active Cores — Interval Duration${suffix}`,
    color: '#64B5F6',
    points,
  }
}

function _buildIntervalPlot(trace, id, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = intervalPlotPoints(trace, id, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `Interval ${id}: ${formatTime(pt.yValue, trace.timeScale)} [${formatTime(pt.payload.startNs, trace.timeScale)} – ${formatTime(pt.payload.stopNs, trace.timeScale)}]`,
  }))
  return {
    kind: 'interval',
    intervalId: id,
    title: `Interval ${id} — Duration${suffix}`,
    color: intervalColor(id),
    points,
  }
}

function _buildTagPlot(trace, channel, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const label = tagChannelLabel(channel, props.tagRepresentations)
  const rawPoints = tagPlotPoints(trace, channel, lo, hi, props.tagRepresentations)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${label}: ${formatTagValue(pt.yValue)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'tag',
    tagChannel: channel,
    title: `${label} — Value${suffix}`,
    color: tagColor(channel),
    points,
  }
}

function _buildTagIntervalPlot(trace, channel, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const label = tagChannelLabel(channel, props.tagRepresentations)
  const rawPoints = tagIntervalPlotPoints(trace, channel, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${label}: ${formatTime(pt.yValue, trace.timeScale)} since previous sample at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'tag_interval',
    tagChannel: channel,
    title: `${label} — Interval${suffix}`,
    color: tagColor(channel),
    points,
  }
}

function _buildPriorityPlot(trace, mk, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const label = taskLabelForMergeKey(trace, mk)
  const basePri = trace.taskBasePriority?.get?.(mk)
  const rawPoints = priorityEpisodePlotPoints(trace, mk, lo, hi)
  const scale = trace.timeScale
  const points = rawPoints.map((pt) => ({
    ...pt,
      fillColor: pt.payload?.inversionSuspect ? INVERSION_BAND_COLOR : BOOST_BAND_COLOR,
      label: `${pt.payload.taskLabel}: pri ${pt.payload.basePri}→${pt.payload.peakPri} — ${formatTime(pt.yValue, scale)} [${formatTime(pt.payload.startNs, scale)} – ${formatTime(pt.payload.stopNs, scale)}]${pt.payload.inherited ? ' · inherit' : ''}${pt.payload.inversionSuspect && !pt.payload.inherited ? ' · L/M/H' : ''}`,
  }))
  const peakPri = points.length
    ? maxNs(points.map(p => p.payload.peakPri))
    : basePri
  return {
    kind: 'priority',
    mk,
    title: `${label} — Priority Boost (base ${basePri}→peak ${peakPri})${suffix}`,
    color: BOOST_BAND_COLOR,
    points,
  }
}

const plotData = computed(() => {
  const open = openPlotRef.value
  if (!open) return null
  const range = statsRange.value
  if (open.kind === 'exec') return _buildExecPlot(props.trace, open.mk, range)
  if (open.kind === 'block') return _buildBlockPlot(props.trace, open.mk, range)
  if (open.kind === 'response') return _buildResponsePlot(props.trace, open.mk, range)
  if (open.kind === 'mig_dwell') return _buildMigDwellPlot(props.trace, open.mk, range)
  if (open.kind === 'mig_rate') return _buildMigRatePlot(props.trace, open.mk, range)
  if (open.kind === 'mig_gap') return _buildMigGapPlot(props.trace, open.mk, range)
  if (open.kind === 'pair_gap') {
    return _buildPairGapPlot(props.trace, open.fromCore, open.toCore, range)
  }
  if (open.kind === 'pair_rate') {
    return _buildPairRatePlot(props.trace, open.fromCore, open.toCore, range)
  }
  if (open.kind === 'preempt') {
    return _buildPreemptPlot(props.trace, open.mk, open.preemptor, range)
  }
  if (open.kind === 'interval') {
    return _buildIntervalPlot(props.trace, open.intervalId, range)
  }
  if (open.kind === 'tag') {
    return _buildTagPlot(props.trace, open.tagChannel, range)
  }
  if (open.kind === 'tag_interval') {
    return _buildTagIntervalPlot(props.trace, open.tagChannel, range)
  }
  if (open.kind === 'priority') {
    return _buildPriorityPlot(props.trace, open.mk, range)
  }
  if (open.kind === 'tick') {
    return _buildTickDistPlot(props.trace, range)
  }
  if (open.kind === 'dispatch') {
    return _buildDispatchPlot(props.trace, open.mk, range)
  }
  if (open.kind === 'switch_overhead') {
    return _buildSwitchOverheadPlot(props.trace, open.core || open.mk, range)
  }
  if (open.kind === 'irq_latency') {
    return _buildIrqLatencyPlot(props.trace, open.mk, range)
  }
  if (open.kind === 'concurrency') {
    return _buildConcurrencyPlot(props.trace, open.activeCores ?? open.mk, range)
  }
  if (open.kind === 'activation') {
    return _buildActivationPlot(props.trace, open.mk, range)
  }
  if (open.kind === 'ready_gap') {
    return _buildReadyGapPlot(props.trace, open.mk, range)
  }
  if (open.kind === 'idle') {
    return _buildIdlePlot(props.trace, open.core || open.mk, range)
  }
  if (open.kind === 'sync_hold') {
    return _buildSyncHoldPlot(props.trace, open.mk, range)
  }
  if (open.kind === 'mutex_wait') {
    return _buildMutexWaitPlot(props.trace, open.mk, open.object, range)
  }
  return _buildInterPlot(props.trace, open.mk, range)
})

const histogramScaleOptions = computed(() => [
  { value: 'auto', label: 'Auto' },
  { value: 'linear', label: 'Linear' },
  { value: 'percentile', label: 'p5–p95' },
  {
    value: 'log',
    label: plotData.value?.kind === 'tag' ? 'Log scale' : 'Log duration',
  },
])

const plotScopeInfo = computed(() => {
  if (!openPlotRef.value) return null
  return plotScopeBanner(statsRange.value, props.trace.timeScale, formatTime)
})

const activePlotTabs = computed(() => plotTabsForKind(openPlotRef.value?.kind))

const pairPlotFocus = computed(() => {
  const open = openPlotRef.value
  if (!open || !open.kind?.startsWith('pair_')) return null
  const fromCore = open.fromCore
  const toCore = open.toCore
  if (!fromCore || !toCore) return null
  const range = statsRange.value
  const bounceOnly = pairBouncePrefer(
    props.trace, fromCore, toCore, range?.lo ?? null, range?.hi ?? null)
  return { fromCore, toCore, bounceOnly }
})

function switchPlotTab(kind) {
  const next = resolvePlotTabSwitch(openPlotRef.value, kind)
  if (!next) return
  openPlotRef.value = next
  selectedPlotPoint.value = -1
}


function _buildActivationPlot(trace, mk, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = activationLatencyPlotPoints(trace, mk, uxEvents.value, lo, hi)
  const repr = trace.taskRepr.get(mk) || mk
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: null,
    label: `${taskDisplayName(repr)}: activation error ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'activation',
    mk,
    title: `${taskDisplayName(repr)} — Fitted Periodic Deviation${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildReadyGapPlot(trace, mk, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = readyGapPlotPoints(trace, mk, lo, hi)
  const repr = trace.taskRepr.get(mk) || mk
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: null,
    label: `${taskDisplayName(repr)}: ready gap ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'ready_gap',
    mk,
    title: `${taskDisplayName(repr)} — Ready-Gap Duration${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function _buildIdlePlot(trace, core, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = idleFragmentPlotPoints(trace, core, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: null,
    label: `${core}: idle ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'idle',
    mk: core,
    core,
    title: `${core} — Idle Fragment Duration${suffix}`,
    color: coreColor(core),
    points,
  }
}

function _buildSyncHoldPlot(trace, objKey, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rawPoints = syncHoldPlotPoints(trace, objKey, lo, hi)
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${objKey}: hold ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'sync_hold',
    mk: objKey,
    title: `${objKey} — Hold Duration${suffix}`,
    color: '#64B5F6',
    points,
  }
}

function _buildMutexWaitPlot(trace, mk, objKey, range) {
  const suffix = scopeSuffix(range)
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const waits = mutexWaitsInRange(trace, lo, hi)
  const rawPoints = mutexWaitPlotPoints(waits, mk, objKey)
  const repr = trace.taskRepr.get(mk) || mk
  const points = rawPoints.map((pt, index) => ({
    index,
    xNs: pt.xNs,
    yValue: pt.yValue,
    payload: pt.payload,
    label: `${taskDisplayName(repr)} ← ${objKey}: wait ${formatTime(pt.yValue, trace.timeScale)} at ${formatTime(pt.xNs, trace.timeScale)}`,
  }))
  return {
    kind: 'mutex_wait',
    mk,
    object: objKey,
    title: `${taskDisplayName(repr)} ← ${objKey} — Mutex Wait Duration${suffix}`,
    color: taskColor(mk, repr),
    points,
  }
}

function openTaskPlot(mk, kind) {
  const range = statsRange.value
  let plot
  if (kind === 'exec') plot = _buildExecPlot(props.trace, mk, range)
  else if (kind === 'block') plot = _buildBlockPlot(props.trace, mk, range)
  else if (kind === 'response') plot = _buildResponsePlot(props.trace, mk, range)
  else if (kind === 'mig_dwell') plot = _buildMigDwellPlot(props.trace, mk, range)
  else if (kind === 'mig_rate') plot = _buildMigRatePlot(props.trace, mk, range)
  else if (kind === 'mig_gap') plot = _buildMigGapPlot(props.trace, mk, range)
  else if (kind === 'dispatch') plot = _buildDispatchPlot(props.trace, mk, range)
  else if (kind === 'activation') plot = _buildActivationPlot(props.trace, mk, range)
  else if (kind === 'ready_gap') plot = _buildReadyGapPlot(props.trace, mk, range)
  else if (kind === 'preempt') {
    const rec = preemptRankRows.value.find(r => String(r.mk || '') === String(mk))
    const top = (rec?.top || [])[0]
    const label = String(top?.task || top?.mk || '')
    if (!label) return
    plot = _buildPreemptPlot(props.trace, mk, label, range)
    if (!plot || plot.points.length === 0) return
    openPlotRef.value = { mk, kind: 'preempt', preemptor: label }
    selectedPlotPoint.value = -1
    return
  } else plot = _buildInterPlot(props.trace, mk, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk, kind }
  selectedPlotPoint.value = -1
}

function openSwitchOverheadPlot(core) {
  const range = statsRange.value
  const plot = _buildSwitchOverheadPlot(props.trace, core, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk: core, core, kind: 'switch_overhead' }
  selectedPlotPoint.value = -1
}

function openIdlePlot(core) {
  const range = statsRange.value
  const plot = _buildIdlePlot(props.trace, core, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk: core, core, kind: 'idle' }
  selectedPlotPoint.value = -1
}

function openSyncHoldPlot(objKey) {
  const range = statsRange.value
  const plot = _buildSyncHoldPlot(props.trace, objKey, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk: objKey, kind: 'sync_hold' }
  selectedPlotPoint.value = -1
}

function openMutexWaitPlot(mk, objKey) {
  const range = statsRange.value
  const plot = _buildMutexWaitPlot(props.trace, mk, objKey, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk, object: objKey, kind: 'mutex_wait' }
  selectedPlotPoint.value = -1
}

function openConcurrencyPlot(activeCores) {
  const range = statsRange.value
  const plot = _buildConcurrencyPlot(props.trace, activeCores, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk: String(activeCores), activeCores, kind: 'concurrency' }
  selectedPlotPoint.value = -1
}

function openPairPlot(fromCore, toCore) {
  const range = statsRange.value
  const plot = _buildPairGapPlot(props.trace, fromCore, toCore, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { kind: 'pair_gap', fromCore, toCore, pairKey: pairPlotKey(fromCore, toCore) }
  selectedPlotPoint.value = -1
}

function openPairHeatmap() {
  const focus = pairPlotFocus.value
  if (!focus) return
  emit('openPairHeatmap', focus)
}

function openPairChord() {
  const focus = pairPlotFocus.value
  if (!focus) return
  emit('openPairChord', focus)
}

function openPreemptPlot(victimMk, preemptor) {
  const range = statsRange.value
  const plot = _buildPreemptPlot(props.trace, victimMk, preemptor, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { mk: victimMk, kind: 'preempt', preemptor }
  selectedPlotPoint.value = -1
}

function openIntervalPlot(id) {
  const range = statsRange.value
  const plot = _buildIntervalPlot(props.trace, id, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { intervalId: id, kind: 'interval' }
  selectedPlotPoint.value = -1
}

function openTagPlot(channel) {
  const range = statsRange.value
  const plot = _buildTagPlot(props.trace, channel, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { tagChannel: channel, kind: 'tag' }
  selectedPlotPoint.value = -1
}

function openTickDistPlot() {
  const range = statsRange.value
  const plot = _buildTickDistPlot(props.trace, range)
  if (!plot || plot.points.length === 0) return
  openPlotRef.value = { kind: 'tick' }
  selectedPlotPoint.value = -1
}

function closePlot() {
  openPlotRef.value = null
  selectedPlotPoint.value = -1
}

function onPlotPointClick(point) {
  selectedPlotPoint.value = point.index
  const ns = annotationNsForPlotPoint(point)
  const note = point.label || ''
  const kind = openPlotRef.value?.kind
  const segment = plotPointSegment(props.trace, kind, point.payload)
  const interval = (kind === 'interval' && point.payload?.startNs != null) ? point.payload : null
  const tagSample = ((kind === 'tag' || kind === 'tag_interval') && point.payload?.timeNs != null) ? point.payload : null
  const priorityRange = (kind === 'priority' && point.payload?.startNs != null)
    ? { startNs: point.payload.startNs, stopNs: point.payload.stopNs, mk: point.payload.mk }
    : null
  if (ns == null && !segment && !interval && !priorityRange && !tagSample) return
  emit('plotPointActivate', {
    ns,
    note,
    segment,
    interval,
    priorityRange,
    endpoints: plotPointEndpoints(kind, point.payload),
    tagSample,
    tagChannel: openPlotRef.value?.tagChannel ?? tagSample?.channel ?? null,
  })
}

function annotationNsForPlotPoint(point) {
  const payload = point.payload
  // Interval plots use stop time on the x-axis — align the annotation with the clicked point.
  if (payload?.startNs != null && payload?.stopNs != null) return point.xNs ?? payload.stopNs
  if (payload?.start != null) return payload.start
  return point.xNs ?? null
}

const scatterModel = computed(() => {
  const plot = plotData.value
  if (!plot || plot.points.length === 0) return null
  const { width, height, charW } = scatterSize.value
  const margin = { left: Math.max(96, 11 * charW + 8), right: Math.max(42, 3 * charW + 12), top: 16, bottom: 34 }
  const xs = plot.points.map(point => point.xNs)
  const ys = plot.points.map(point => point.yValue)
  const time = buildPlotTimeAxis(xs, {
    view: scatterZoom.view.value,
    width,
    margin,
    charW,
    formatTime: (value, decimals) => formatTime(value, props.trace.timeScale, decimals),
  })
  // Durations conventionally start at 0; a free-form value (e.g. a float32
  // tag payload) is auto-ranged to its own min/max so a narrow band far from
  // zero isn't squashed against the baseline.
  const isTagValue = plot.kind === 'tag'
  let yMin = 0
  let yMax
  const preferences = props.tagRepresentations[plot.tagChannel]
  const transform = value => isTagValue ? tagTransform(value, preferences) : value
  const inverse = value => isTagValue ? tagInverse(value, preferences) : value
  if (isTagValue) [yMin, yMax] = tagAxisBounds(ys, preferences)
  else {
    // Floor only an all-zero series; sub-unit samples (e.g. interrupt latency
    // in a us-scale trace) keep their own range.
    const yPeak = maxNs(ys)
    yMax = yPeak > 0 ? yPeak : 1
  }
  const ySpan = transform(yMax) - transform(yMin)
  const plotH = height - margin.top - margin.bottom
  const summary = _summarizeNumericSamples(ys)
  const showVariability = PLOT_VARIABILITY_KINDS.has(plot.kind)
  const yFormat = plot.kind === 'tag'
    ? (v) => formatTagValue(v)
    : (v) => formatTime(v, props.trace.timeScale)

  const scaleY = value => margin.top + plotH - ((transform(value) - transform(yMin)) / ySpan) * plotH

  const sigmaLo = summary
    ? Math.max(yMin, summary.avg - summary.stddev)
    : yMin
  const sigmaHi = summary
    ? Math.min(yMax, summary.avg + summary.stddev)
    : yMin
  const refs = summary ? [
    { label: 'p95', y: scaleY(summary.p95), color: '#FF9800' },
    { label: 'p50', y: scaleY(summary.p50), color: '#4CAF50' },
    { label: 'p5', y: scaleY(summary.p5), color: '#29B6F6' },
    { label: 'avg', y: scaleY(summary.avg), color: '#CE93D8' },
  ] : []
  const names = spreadNames(refs.map(ref => ref.y), charW * 1.6, height - margin.bottom)

  return {
    ...time,
    height,
    color: plot.color,
    yTicks: Array.from({ length: 5 }, (_, index) => {
      const value = inverse(transform(yMin) + ySpan * (1 - index / 4))
      return { index, y: scaleY(value), label: yFormat(value) }
    }),
    sigmaBand: (summary && showVariability) ? {
      y: scaleY(sigmaHi),
      height: Math.max(1, scaleY(sigmaLo) - scaleY(sigmaHi)),
    } : null,
    referenceLines: refs.map((ref, i) => ({ ...ref, nameY: names[i] })),
    points: plot.points.map((point, index) => ({
      ...point,
      index,
      x: time.scaleX(point.xNs),
      y: scaleY(point.yValue),
      fillColor: point.fillColor || plot.color,
    })).filter(point => time.inView(point.xNs)),
  }
})

function _scatterSvgPoint(event) {
  const svg = scatterSvgEl.value
  if (!svg) return null
  const pt = svg.createSVGPoint()
  pt.x = event.clientX
  pt.y = event.clientY
  const ctm = svg.getScreenCTM()
  if (!ctm) return null
  return pt.matrixTransform(ctm.inverse())
}

function _nearestScatterPointIndex(svgX, svgY, model) {
  if (!model?.points?.length) return -1
  const { margin, width, height } = model
  const plotLeft = margin.left
  const plotRight = width - margin.right
  const plotTop = margin.top
  const plotBottom = height - margin.bottom
  if (svgX < plotLeft || svgX > plotRight || svgY < plotTop || svgY > plotBottom) return -1
  let best = -1
  let bestD = Infinity
  for (const pt of model.points) {
    const dx = pt.x - svgX
    const dy = pt.y - svgY
    const d = dx * dx + dy * dy
    if (d < bestD) {
      bestD = d
      best = pt.index
    }
  }
  return best
}

function onScatterMouseMove(event) {
  const model = scatterModel.value
  if (!model) return
  const pt = _scatterSvgPoint(event)
  if (!pt || scatterZoom.dragging.value) return
  plotHoverPointIndex.value = _nearestScatterPointIndex(pt.x, pt.y, model)
}

function onScatterMouseLeave() {
  plotHoverPointIndex.value = -1
}

const scatterCrosshair = computed(() => {
  const model = scatterModel.value
  const plot = plotData.value
  const idx = plotHoverPointIndex.value
  if (!model || idx < 0) return null
  const point = model.points.find(p => p.index === idx)
  if (!point || scatterZoom.dragging.value) return null
  const plotLeft = model.margin.left
  const plotRight = model.width - model.margin.right
  const plotTop = model.margin.top
  const plotBottom = model.height - model.margin.bottom
  const yFmt = plot?.kind === 'tag'
    ? (v) => formatTagValue(v)
    : (v) => formatTime(v, props.trace.timeScale)
  const line1 = yFmt(point.yValue)
  const line2 = `@ ${formatTime(point.xNs, props.trace.timeScale)}`
  const line = Math.round(scatterSize.value.charW * 1.5)
  const tipW = Math.max(line1.length, line2.length) * scatterSize.value.charW * 0.92 + 12
  const tipH = 2 * line + 6
  let tipX = point.x + 10
  let tipY = point.y - tipH / 2
  if (tipX + tipW > model.width - 4) tipX = point.x - tipW - 10
  if (tipY < 4) tipY = 4
  if (tipY + tipH > model.height - 4) tipY = model.height - tipH - 4
  return {
    x: point.x,
    y: point.y,
    plotLeft,
    plotRight,
    plotTop,
    plotBottom,
    tooltip: { x: tipX, y: tipY, width: tipW, height: tipH, line, line1, line2 },
  }
})

const histogramModel = computed(() => {
  const plot = plotData.value
  if (!plot || plot.points.length === 0) return null
  const values = plot.points.map(point => point.yValue)
  const isTagPlot = plot.kind === 'tag'
  const formatValue = isTagPlot
    ? (value) => formatTagValue(value)
    : (value, decimals) => formatTime(value, props.trace.timeScale, decimals)
  return buildHistogramModel(values, {
    view: histogramZoom.view.value,
    ...histogramSize.value,
    scaleMode: histogramScaleMode.value,
    formatValue,
    valueAsTime: !isTagPlot,
    color: plot.color,
    showVariability: PLOT_VARIABILITY_KINDS.has(plot.kind),
  })
})

function _histogramSvgPoint(event) {
  const svg = histogramSvgEl.value
  if (!svg) return null
  const pt = svg.createSVGPoint()
  pt.x = event.clientX
  pt.y = event.clientY
  const ctm = svg.getScreenCTM()
  if (!ctm) return null
  return pt.matrixTransform(ctm.inverse())
}

function _histogramBarAt(svgX, svgY, model) {
  if (!model?.bars?.length) return -1
  const { margin, width, height, bars } = model
  if (svgX < margin.left || svgX > width - margin.right
      || svgY < margin.top || svgY > height - margin.bottom) return -1
  for (let i = 0; i < bars.length; i++) {
    const bar = bars[i]
    if (svgX >= bar.x && svgX <= bar.x + bar.width) return i
  }
  return -1
}

function onHistogramMouseMove(event) {
  const model = histogramModel.value
  if (!model) return
  const pt = _histogramSvgPoint(event)
  if (!pt || histogramZoom.dragging.value) return
  histogramHoverIndex.value = _histogramBarAt(pt.x, pt.y, model)
}

function onHistogramMouseLeave() {
  histogramHoverIndex.value = -1
}

const histogramHoverTip = computed(() => {
  const model = histogramModel.value
  const idx = histogramHoverIndex.value
  if (!model || idx < 0) return null
  const bar = model.bars[idx]
  if (!bar) return null
  const { line1, line2 } = histogramBarTooltip(bar, model.sampleCount, model.formatEdge)
  const line = Math.round(histogramSize.value.charW * 1.5)
  const tipW = Math.max(line1.length, line2.length) * histogramSize.value.charW * 0.92 + 12
  const tipH = 2 * line + 6
  const cx = bar.x + bar.width / 2
  let tipX = cx + 10
  let tipY = bar.y - tipH / 2
  if (tipX + tipW > model.width - 4) tipX = cx - tipW - 10
  if (tipY < 4) tipY = 4
  if (tipY + tipH > model.height - 4) tipY = model.height - tipH - 4
  return { x: tipX, y: tipY, width: tipW, height: tipH, line, line1, line2 }
})

watch(histogramModel, () => {
  histogramHoverIndex.value = -1
})

async function exportPlotPng() {
  if (!plotContentRef.value || !plotData.value) return
  const blob = await domToBlob(plotContentRef.value, {
    cacheBust: true,
    pixelRatio: window.devicePixelRatio || 1,
  })
  _downloadBlob(`${_safeFileName(plotData.value.title)}.png`, blob)
}

async function exportPlotSvg() {
  if (!plotContentRef.value || !plotData.value) return
  const dataUrl = await domToSvg(plotContentRef.value, { cacheBust: true })
  _downloadDataUrl(`${_safeFileName(plotData.value.title)}.svg`, dataUrl)
}

// Drop fixed-decimal padding from a formatted time (`945.000 µs` -> `945 µs`);
// leaves `3.292 ms` and non-time strings alone. Mirrors desktop stats._esc.
const _TIME_PAD_RE = /^(-?\d+)\.(\d+)( (?:ns|us|µs|μs|ms|s))$/
function _trimTimePad(v) {
  const m = String(v ?? '').match(_TIME_PAD_RE)
  if (!m) return String(v ?? '')
  const frac = m[2].replace(/0+$/, '')
  return frac ? `${m[1]}.${frac}${m[3]}` : `${m[1]}${m[3]}`
}

function _htmlCell(v) {
  return _trimTimePad(reportText(v))
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

// Wraps every <section class="report-card ..."> block in <details> so it can be
// collapsed/expanded, and builds a table-of-contents nav linking to each one.
/**
 * Performance Overview: 3 compact panels reusing already-computed data
 * (core utilization rows, concurrent-core-active rows, top-CPU task rows)
 * with no new stats logic — a visual summary only, not a duplicate of the
 * detailed sections below.
 */
function _performanceOverviewHtml(coreRows, ccRows, taskRows, suffix) {
  const coreItems = coreRows.map(r => htmlUtilBarRow(r.core, r.pct, 'core')).join('')
  const corePanel = '<div class="perf-panel"><h3 class="sub">Core utilization</h3>'
    + `<div class="util-list">${coreItems || '<p class="empty">No data</p>'}</div></div>`
  const ccItems = ccRows.map(r => htmlUtilBarRow(`${r.activeCores} core${r.activeCores !== 1 ? 's' : ''}`, r.pctOfSpan, 'core')).join('')
  const parallelPanel = '<div class="perf-panel"><h3 class="sub">Parallel activity</h3>'
    + `<div class="util-list">${ccItems || '<p class="empty">No data</p>'}</div></div>`
  const topTasks = taskRows.slice(0, 5).map(r => [r.name, r.pct, `${Number(r.pct).toFixed(1)}%`])
  const cpuPanel = '<div class="perf-panel"><h3 class="sub">Highest CPU consumers</h3>'
    + `${htmlRankBars(topTasks, { fillKind: 'accent' })}</div>`
  return '<section class="report-card" id="sec-performance-overview">'
    + `<h2>Performance Overview${_htmlCell(suffix)}</h2>`
    + '<div class="perf-overview-grid">'
    + corePanel + parallelPanel + cpuPanel
    + '</div></section>'
}

/**
 * Core Migration Count: KPI summary + Top-12 bar chart + raw table +
 * interpretation note. `rows` is already sorted by count desc (see
 * migrationRows) and reused as the one data source for every visual form.
 */
function _noteP(text) {
  return text ? `<p class="detail-note">${_htmlCell(text)}</p>` : ''
}

function _migrationCountHtml(rows, total, suffix, baselineNote = '') {
  const n = rows.length
  const counts = rows.map(r => Number(r.migrations) || 0)
  let kpis = []
  if (n) {
    const topName = rows[0].name
    const topCount = counts[0]
    const avg = total / n
    const sortedCounts = [...counts].sort((a, b) => a - b)
    const mid = Math.floor(n / 2)
    const median = n % 2 ? sortedCounts[mid] : (sortedCounts[mid - 1] + sortedCounts[mid]) / 2
    const top5Share = total ? 100 * counts.slice(0, 5).reduce((a, b) => a + b, 0) / total : 0
    kpis = [
      { label: 'Total migrations', value: total.toLocaleString('en-US') },
      { label: 'Highest task', value: String(topName), hint: `${topCount.toLocaleString('en-US')} migrations` },
      { label: 'Average / task', value: toFixedEven(avg, 1) },
      { label: 'Median', value: median.toFixed(1) },
      { label: 'Top 5 share', value: `${toFixedEven(top5Share, 0)}%` },
    ]
  }
  const top12 = rows.slice(0, 12).map(r => [String(r.name), Number(r.migrations) || 0, (Number(r.migrations) || 0).toLocaleString('en-US')])
  const note = '<p class="detail-note">A high migration count alone is not '
    + 'necessarily a problem. Check migration rate, dwell time, '
    + 'ping-pong count, and the Core-Pair Migration Summary.</p>'
  const rowsHtml = n
    ? rows.map(r => `<tr><td>${_htmlCell(r.name)}</td><td>${_htmlCell(r.migrations)}</td><td>${_htmlCell(r.migrRate)}</td><td>${_htmlCell(r.avgDwell)}</td><td>${_htmlCell(r.coreCount)}</td><td>${_htmlCell(`${r.primary} (${toFixedEven(r.primaryPct, 0)}%)`)}</td><td>${_htmlCell(r.pingPong)}</td><td>${_htmlCell(r.stiNear)}</td><td>${_htmlCell(r.gapAfter)}</td><td>${_htmlCell(r.gapOther)}</td></tr>`).join('')
    : '<tr><td colspan="10" class="empty">No migrated tasks</td></tr>'
  return '<section class="report-card" id="sec-core-migrations">'
    + `<h2>Core Migration Count${_htmlCell(suffix)}</h2>`
    + htmlDiagnosticKpiGrid(kpis)
    + htmlRankBars(top12, { fillKind: 'accent' })
    + '<table><thead><tr><th>Task</th><th>Migr</th><th>Rate</th><th>Dwell</th><th>Cores</th>'
    + '<th>Primary</th><th>Ping</th><th>STI±</th><th>Gap after</th><th>Gap (all)</th></tr></thead>'
    + `<tbody>${rowsHtml}</tbody>`
    + '</table>'
    + note
    + _noteP(baselineNote)
    + '</section>'
}

/**
 * Core-Pair Migration Summary: KPI summary + Top-8 routes bar chart + heat
 * matrix + raw table, in that reading order. `pairRows` is already sorted
 * by count desc (see buildCorePairRows) and reused as the one data source
 * for every visual form.
 */
function _corePairMigrationSummaryHtml(pairRows, suffix, timeScale) {
  const total = pairRows.reduce((s, r) => s + (Number(r.count) || 0), 0)
  let kpis = []
  if (pairRows.length) {
    const busiest = pairRows[0]
    const srcTotals = {}
    const dstTotals = {}
    for (const r of pairRows) {
      srcTotals[r.fromCore] = (srcTotals[r.fromCore] || 0) + (Number(r.count) || 0)
      dstTotals[r.toCore] = (dstTotals[r.toCore] || 0) + (Number(r.count) || 0)
    }
    const topSrc = Object.entries(srcTotals).sort((a, b) => b[1] - a[1])[0]
    const topDst = Object.entries(dstTotals).sort((a, b) => b[1] - a[1])[0]
    kpis = [
      { label: 'Total migrations', value: total.toLocaleString('en-US') },
      {
        label: 'Busiest route',
        value: `${busiest.fromCore} → ${busiest.toCore}`,
        hint: `${(Number(busiest.count) || 0).toLocaleString('en-US')} transitions`,
      },
      {
        label: 'Most active source',
        value: String(topSrc[0]),
        hint: `${topSrc[1].toLocaleString('en-US')} outgoing migrations`,
      },
      {
        label: 'Most active destination',
        value: String(topDst[0]),
        hint: `${topDst[1].toLocaleString('en-US')} incoming migrations`,
      },
    ]
  }
  const top8 = pairRows.slice(0, 8).map(r => [`${r.fromCore} → ${r.toCore}`, Number(r.count) || 0, (Number(r.count) || 0).toLocaleString('en-US')])
  const pairBody = pairRows.length
    ? pairRows.map(r =>
        `<tr><td>${_htmlCell(r.fromCore)}</td><td>${_htmlCell(r.toCore)}</td>` +
        `<td>${r.count}</td><td>${r.bounces}</td><td>${toFixedEven(r.bouncePct, 1)}%</td>` +
        `<td>${_htmlCell(formatMigrationGapTime(r.avgGapNs, timeScale))}</td></tr>`
      ).join('')
    : '<tr><td colspan="6" class="empty">No migrations in scope</td></tr>'
  const pairCores = []
  for (const row of pairRows) {
    if (!pairCores.includes(row.fromCore)) pairCores.push(row.fromCore)
    if (!pairCores.includes(row.toCore)) pairCores.push(row.toCore)
  }
  const pairIdx = Object.fromEntries(pairCores.map((c, i) => [c, i]))
  const pairCells = pairCores.map(() => pairCores.map(() => 0))
  for (const row of pairRows) {
    if (row.fromCore in pairIdx && row.toCore in pairIdx) {
      pairCells[pairIdx[row.fromCore]][pairIdx[row.toCore]] = Number(row.count) || 0
    }
  }
  const pairHeat = pairCores.length
    ? htmlMatrixHeatmap(pairCores, pairCores, pairCells, {
      title: 'Core migration count',
      subtitle: 'source → destination · darker cells indicate more migrations',
      unit: '',
      diagonalDash: true,
    })
    : ''
  return '<section class="report-card" id="sec-core-pair-migration-summary">'
    + `<h2>Core-Pair Migration Summary${_htmlCell(suffix)}</h2>`
    + htmlDiagnosticKpiGrid(kpis)
    + htmlRankBars(top8, { fillKind: 'accent' })
    + pairHeat
    + '<table><thead><tr><th>From</th><th>To</th><th>Count</th>'
    + '<th>Bounces</th><th>Bounce %</th><th>Avg Gap</th></tr></thead>'
    + `<tbody>${pairBody}</tbody></table></section>`
}

/**
 * Core Utilization Over Time: KPI summary + heat matrix (with a trailing
 * Spread column) + gradient legend + raw table, in that reading order.
 * `grid` is coreUtilOverTime()'s already-computed per-sample bins, reused
 * as the one data source for every visual form.
 */
function _coreUtilizationOverTimeHtml(grid, timeScale, suffix) {
  const cores = grid.cores || []
  const bins = grid.bins || []
  const allVals = []
  const spreads = []
  for (const r of bins) {
    const vals = cores.map(c => Number(r.cells?.[c]?.pct) || 0)
    allVals.push(...vals)
    spreads.push(vals.length ? Math.max(...vals) - Math.min(...vals) : 0)
  }
  let kpis = []
  if (bins.length) {
    const avgUtil = allVals.length ? allVals.reduce((a, b) => a + b, 0) / allVals.length : 0
    const peakUtil = allVals.length ? Math.max(...allVals) : 0
    let maxSpreadIdx = 0
    spreads.forEach((s, i) => { if (s > spreads[maxSpreadIdx]) maxSpreadIdx = i })
    const maxSpread = spreads.length ? spreads[maxSpreadIdx] : 0
    const maxSpreadTs = bins.length ? formatTime(bins[maxSpreadIdx].start, timeScale) : ''
    kpis = [
      { label: 'Average utilization', value: `${avgUtil.toFixed(1)}%` },
      { label: 'Peak utilization', value: `${peakUtil.toFixed(0)}%` },
      { label: 'Max core spread', value: `${maxSpread.toFixed(0)}%`, hint: `At ${maxSpreadTs}` },
      { label: 'Samples', value: String(bins.length), hint: `${cores.length} cores` },
    ]
  }
  const head = '<tr><th>Time</th>' + cores.map(c => `<th>${_htmlCell(c)}</th>`).join('') + '<th>Spread</th></tr>'
  const body = bins.length
    ? bins.map((row, i) =>
        `<tr><td>${_htmlCell(formatTime(row.start, timeScale))}</td>` +
        cores.map(c => {
          const cell = row.cells?.[c]
          return `<td>${cell ? cell.pct.toFixed(1) + '%' : '—'}</td>`
        }).join('') +
        `<td>${spreads[i].toFixed(1)}%</td></tr>`
      ).join('')
    : `<tr><td colspan="${cores.length + 2}" class="empty">No on-CPU slices</td></tr>`
  const heat = htmlMatrixHeatmap(
    bins.map(row => formatTime(row.start, timeScale)),
    cores,
    bins.map(row => cores.map(c => Number(row.cells?.[c]?.pct) || 0)),
    { title: 'Core Utilization Over Time', unit: '%', extraCol: ['Spread', spreads, '%'] },
  )
  return '<section class="report-card" id="sec-core-utilization-over-time">'
    + `<h2>Core Utilization Over Time${_htmlCell(suffix)}</h2>`
    + htmlDiagnosticKpiGrid(kpis)
    + heat
    + htmlHeatLegend()
    + `<table><thead>${head}</thead><tbody>${body}</tbody></table></section>`
}

function _downloadText(filename, text, mime) {
  const blob = new Blob([text], { type: mime })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  URL.revokeObjectURL(url)
}

function _stamp() {
  const d = new Date()
  const pad = n => String(n).padStart(2, '0')
  return `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`
}

function _summarizeSamplesReport(samples, scale) {
  if (!samples || samples.length === 0) return null
  const sorted = [...samples].sort((a, b) => a - b)
  const n = sorted.length
  const p50Idx = Math.min(n - 1, Math.ceil(n * 0.50) - 1)
  const p95Idx = Math.min(n - 1, Math.ceil(n * 0.95) - 1)
  const sum = sorted.reduce((a, b) => a + b, 0)
  const mean = sum / n
  const trimCount = Math.floor(n * 0.05)
  const trimVals = (trimCount * 2) < n ? sorted.slice(trimCount, n - trimCount) : sorted
  const trimSum = trimVals.reduce((a, b) => a + b, 0)
  const jitter = sorted[n - 1] - sorted[0]
  const stddev = Math.sqrt(
    sorted.reduce((acc, value) => acc + ((value - mean) ** 2), 0) / n,
  )
  return {
    min: formatTime(sorted[0], scale),
    avg: formatTime(roundHalfEven(mean), scale),
    trimMean: formatTime(roundHalfEven(trimSum / trimVals.length), scale),
    max: formatTime(sorted[n - 1], scale),
    jitter: formatTime(jitter, scale),
    stddev: formatTime(roundHalfEven(stddev), scale),
    p50: formatTime(sorted[p50Idx], scale),
    p95: formatTime(sorted[p95Idx], scale),
  }
}

function _execSliceRowsForReport(tr, range) {
  if (!tr || !tr.segByMergeKey) return []
  const scale = tr.timeScale
  const total = range ? (range.hi - range.lo) : (tr.timeMax - tr.timeMin)
  const rows = []

  for (const [mk, segs] of tr.segByMergeKey) {
    if (!segs || segs.length === 0) continue
    const repr = tr.taskRepr.get(mk) || mk
    const { name } = parseTaskName(repr)
    if (isIdleTaskName(name) || name === 'TICK') continue

    const samples = []
    let taskTotal = 0
    for (const s of segs) {
      const d = s.end - s.start
      if (d <= 0) continue
      taskTotal += range ? segOverlapNs(s, range.lo, range.hi) : d
      if (range && !segFullyInRange(s, range.lo, range.hi)) continue
      if (segOpenAtEnd(s, tr)) continue
      samples.push(d)
    }
    const summary = _summarizeSamplesReport(samples, scale)
    if (!summary) continue

    rows.push({
      mk,
      name: taskDisplayName(repr),
      runs: samples.length,
      cpuPct: total > 0 ? (100.0 * taskTotal / total) : 0,
      min: summary.min,
      avg: summary.avg,
      trimMean: summary.trimMean,
      max: summary.max,
      jitter: summary.jitter,
      stddev: summary.stddev,
      p50: summary.p50,
      p95: summary.p95,
    })
  }

  return rows.sort((a, b) => b.cpuPct - a.cpuPct || b.runs - a.runs
    || a.name.localeCompare(b.name))
}

function _interArrivalRowsForReport(tr, range) {
  if (!tr || !tr.segByMergeKey) return []
  const scale = tr.timeScale
  const rows = []

  for (const [mk, segs] of tr.segByMergeKey) {
    if (!segs || segs.length < 2) continue
    const repr = tr.taskRepr.get(mk) || mk
    const { name } = parseTaskName(repr)
    if (isIdleTaskName(name) || name === 'TICK') continue

    const starts = [...segs].map(s => s.start).sort((a, b) => a - b)
    const samples = []
    for (let i = 1; i < starts.length; i++) {
      if (range && (starts[i] < range.lo || starts[i] > range.hi)) continue
      const d = starts[i] - starts[i - 1]
      if (d > 0) samples.push(d)
    }
    const summary = _summarizeSamplesReport(samples, scale)
    if (!summary) continue

    const runs = range
      ? segs.filter(s => s.start >= range.lo && s.start <= range.hi).length
      : starts.length

    rows.push({
      mk,
      name: taskDisplayName(repr),
      runs,
      min: summary.min,
      avg: summary.avg,
      trimMean: summary.trimMean,
      max: summary.max,
      jitter: summary.jitter,
      stddev: summary.stddev,
      p50: summary.p50,
      p95: summary.p95,
    })
  }

  return rows.sort((a, b) => b.runs - a.runs || a.name.localeCompare(b.name))
}

function _blockingRowsForReport(tr, range) {
  if (!tr || !tr.segByMergeKey) return []
  const scale = tr.timeScale
  const lo = range?.lo ?? null
  const hi = range?.hi ?? null
  const rows = []

  for (const [mk, segs] of tr.segByMergeKey) {
    if (!segs || segs.length < 2) continue
    const repr = tr.taskRepr.get(mk) || mk
    const { name } = parseTaskName(repr)
    if (isIdleTaskName(name) || name === 'TICK') continue
    const samples = blockingTimeSamples(segs, lo, hi)
    const summary = _summarizeSamplesReport(samples, scale)
    if (!summary) continue
    rows.push({
      mk,
      name: taskDisplayName(repr),
      runs: samples.length,
      min: summary.min,
      avg: summary.avg,
      trimMean: summary.trimMean,
      max: summary.max,
      jitter: summary.jitter,
      stddev: summary.stddev,
      p50: summary.p50,
      p95: summary.p95,
    })
  }

  return rows.sort((a, b) => b.runs - a.runs || a.name.localeCompare(b.name))
}

function _renderHtmlTableReport(title, rows, includeCpu = false, note = '') {
  const head = includeCpu
    ? '<tr><th>Task</th><th>Runs</th><th>CPU%</th><th>Min</th><th>Avg</th><th>TrimMean(5%)</th><th>Max</th><th>Jitter</th><th>σ</th><th>p50</th><th>p95</th></tr>'
    : '<tr><th>Task</th><th>Runs</th><th>Min</th><th>Avg</th><th>TrimMean(5%)</th><th>Max</th><th>Jitter</th><th>σ</th><th>p50</th><th>p95</th></tr>'
  const body = rows.length
    ? rows.map(r => includeCpu
      ? `<tr><td>${_htmlCell(r.name)}</td><td>${_htmlCell(r.runs)}</td><td>${_htmlCell(toFixedEven(r.cpuPct, 1))}%</td><td>${_htmlCell(r.min)}</td><td>${_htmlCell(r.avg)}</td><td>${_htmlCell(r.trimMean)}</td><td>${_htmlCell(r.max)}</td><td>${_htmlCell(r.jitter)}</td><td>${_htmlCell(r.stddev)}</td><td>${_htmlCell(r.p50)}</td><td>${_htmlCell(r.p95)}</td></tr>`
      : `<tr><td>${_htmlCell(r.name)}</td><td>${_htmlCell(r.runs)}</td><td>${_htmlCell(r.min)}</td><td>${_htmlCell(r.avg)}</td><td>${_htmlCell(r.trimMean)}</td><td>${_htmlCell(r.max)}</td><td>${_htmlCell(r.jitter)}</td><td>${_htmlCell(r.stddev)}</td><td>${_htmlCell(r.p50)}</td><td>${_htmlCell(r.p95)}</td></tr>`,
    ).join('')
    : `<tr><td colspan="${includeCpu ? 11 : 10}" class="empty">No data</td></tr>`
  const noteHtml = note ? `<p class="detail-note">${_htmlCell(note)}</p>` : ''
  return `<section class="report-card"><h2>${_htmlCell(title)}</h2><table><thead>${head}</thead><tbody>${body}</tbody></table>${noteHtml}</section>`
}

function _coreUtilRows(tr, range) {
  const rows = coreUtilPctRows(tr, range?.lo ?? null, range?.hi ?? null)
  return rows.map(r => ({ core: r.core, pct: Number(r.pct).toFixed(1) }))
}

function _taskCpuRows(tr, range) {
  if (!tr) return []
  const total = range ? (range.hi - range.lo) : (tr.timeMax - tr.timeMin)
  if (total <= 0) return []
  if (!range && tr.taskCpuNs?.length) {
    return tr.taskCpuNs.slice(0, 10).map(([mk, t]) => ({
      name: taskDisplayName(taskReprGet(tr, mk) || mk),
      pct: (100.0 * t / total).toFixed(1),
    }))
  }
  if (!tr.segByMergeKey) return []
  const accum = new Map()
  for (const [mk, segs] of traceMapEntries(tr.segByMergeKey)) {
    const repr = taskReprGet(tr, mk) || mk
    const { name } = parseTaskName(repr)
    if (isIdleTaskName(name) || name === 'TICK') continue
    let t = 0
    for (const s of segs) {
      t += range ? segOverlapNs(s, range.lo, range.hi) : (s.end - s.start)
    }
    if (t > 0) accum.set(mk, t)
  }
  return [...accum.entries()]
    .sort((a, b) => b[1] - a[1])
    .slice(0, 10)
    .map(([mk, t]) => ({
      name: taskDisplayName(taskReprGet(tr, mk) || mk),
      pct: (100.0 * t / total).toFixed(1),
    }))
}

function _issueSeverityClass(severity) {
  if (severity === 'error') return 'sev-error'
  if (severity === 'warning') return 'sev-warning'
  return ''
}

function _renderSyncObjectReportHtml(tr, lo, hi, suffix) {
  const syncHtmlRows = syncObjectStatsRows(tr, lo, hi)
  const issues = syncObjectIssueRows(tr, lo, hi)
  const holds = syncObjectHoldDetailRows(tr, lo, hi, 150)
  const summaryBody = syncHtmlRows.length
    ? syncHtmlRows.map(row =>
        `<tr><td>${_htmlCell(row.label)}</td><td>${_htmlCell(syncKindDisplay(row))}</td><td>${row.holdCount}</td><td>${row.issueCount}</td>`
        + `<td class="${row.bounceCount > 0 ? 'sev-warning' : ''}">${row.bounceCount ?? 0}</td>`
        + syncBouncePctCell(row)
        + `<td>${_htmlCell(row.avgHold)}</td>`
        + `<td>${_htmlCell(row.p95Hold ?? '—')}</td><td>${_htmlCell(row.p99Hold ?? '—')}</td>`
        + `<td>${row.waiters ?? 0}</td><td>${row.maxNest ?? 0}</td>`
        + `<td class="${syncStatusClass(row.status)}">${_htmlCell(row.statusLabel)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="12" class="empty">No mutex/sem activity in scope</td></tr>'
  const issueBody = issues.length
    ? issues.map(iss =>
        `<tr><td>${_htmlCell(iss.objKey || '—')}</td><td>${_htmlCell(formatTime(iss.timeNs, tr.timeScale))}</td><td>${_htmlCell(iss.detail)}</td><td class="${_issueSeverityClass(iss.severity)}">${_htmlCell(iss.kind)}</td><td>${_htmlCell(iss.taskLabel || '—')}</td><td>${_htmlCell(iss.core || '')}</td></tr>`,
      ).join('')
    : '<tr><td colspan="6" class="empty">No pairing issues in scope</td></tr>'
  const holdBody = holds.length
    ? holds.map(h =>
        `<tr><td>${_htmlCell(h.object)}</td><td>${_htmlCell(h.span)}</td><td>${_htmlCell(h.holder)}</td><td>${_htmlCell(h.start)}</td><td>${_htmlCell(h.stop)}</td><td>${_htmlCell(h.duration)}</td><td>${_htmlCell(h.takeCore)}</td><td>${_htmlCell(h.giveCore)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="8" class="empty">No paired holds in scope</td></tr>'
  const holdNote = holds.length >= 150
    ? '<p class="detail-note">Showing longest 150 hold episodes in scope.</p>'
    : ''
  const syncNote = syncExclusionNote(syncHtmlRows)
  const syncNoteHtml = syncNote ? `<p class="detail-note">${_htmlCell(syncNote)}</p>` : ''
  return `<section class="report-card"><h2>Mutex / Semaphore${_htmlCell(suffix)}</h2>
    <p class="detail-note">Kind shows what each span measures (mutex hold, sem give→take or take→give, queue send→recv). Overlap = distinct tasks that took the object while an earlier take was still open (recursion or a missing give; STI takes do not show waiting). MaxNest = deepest simultaneously-open takes (both over the whole trace).</p>
    <table><thead><tr><th>Object</th><th>Kind</th><th>Holds</th><th>Issues</th><th>Bounces</th><th>Bounce %</th><th>Avg hold</th><th>p95 hold</th><th>p99 hold</th><th>Overlap</th><th>MaxNest</th><th>Status</th></tr></thead>
    <tbody>${summaryBody}</tbody></table>
    <h3 class="sub">Pairing issues</h3>
    <table><thead><tr><th>Object</th><th>Time</th><th>Detail</th><th>Issue</th><th>Task</th><th>Core</th></tr></thead>
    <tbody>${issueBody}</tbody></table>
    <h3 class="sub">Hold episodes (longest first)</h3>
    ${holdNote}${syncNoteHtml}
    <table><thead><tr><th>Object</th><th>Span</th><th>Holder</th><th>Start</th><th>Stop</th><th>Duration</th><th>Take core</th><th>Give core</th></tr></thead>
    <tbody>${holdBody}</tbody></table></section>`
}

function _renderPriorityReportHtml(tr, lo, hi, suffix) {
  const priorityHtmlRows = priorityStatsRows(tr, lo, hi)
  const episodes = priorityEpisodeDetailRows(tr, lo, hi, 200)
  const summaryBody = priorityHtmlRows.length
    ? priorityHtmlRows.map(row =>
        `<tr><td>${_htmlCell(row.label)}</td><td>${row.basePri}</td><td>${row.peakPri}</td><td>${row.episodeCount}</td><td>${_htmlCell(row.total)}</td><td>${_htmlCell(row.invertWorst)}</td><td>${_htmlCell(row.invertTotal)}</td><td>${_htmlCell(row.pattern)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="8" class="empty">No priority boosts in scope</td></tr>'
  const epBody = episodes.length
    ? episodes.map(ep =>
        `<tr><td>${_htmlCell(ep.task)}</td><td>${ep.basePri}→${ep.peakPri}</td><td>${_htmlCell(ep.start)}</td><td>${_htmlCell(ep.stop)}</td><td>${_htmlCell(ep.duration)}</td><td>${_htmlCell(ep.boostToRun)}</td><td>${_htmlCell(ep.onCpu)}</td><td>${_htmlCell(ep.offCpu)}</td><td>${_htmlCell(ep.pattern)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="9" class="empty">No boost episodes in scope</td></tr>'
  const epNote = episodes.length >= 200
    ? '<p class="detail-note">Showing first 200 boost episodes in scope (by start time).</p>'
    : ''
  return `<section class="report-card"><h2>Priority Inheritance${_htmlCell(suffix)}</h2>
    <p class="detail-note">Invert = time a medium-priority task ran while the boosted holder did not.</p>
    <table><thead><tr><th>Task</th><th>Base</th><th>Peak</th><th>Boosts</th><th>Boosted</th><th>Invert (worst)</th><th>Invert (total)</th><th>Pattern</th></tr></thead>
    <tbody>${summaryBody}</tbody></table>${_noteP(priorityHolderNote(tr, lo, hi))}
    <h3 class="sub">Boost episodes</h3>
    ${epNote}
    <p class="detail-note">Boost→run = time from the boost until the task ran (0 if it was already running). On-CPU / Off-CPU split the boosted time.</p>
    <table><thead><tr><th>Task</th><th>pri</th><th>Start</th><th>End</th><th>Duration</th><th>Boost→run</th><th>On-CPU</th><th>Off-CPU</th><th>Pattern</th></tr></thead>
    <tbody>${epBody}</tbody></table></section>`
}

function _renderIntervalReportHtml(tr, lo, hi, suffix) {
  const intervalHtmlRows = intervalStatsRows(tr, lo, hi)
  const instances = intervalInstanceDetailRows(tr, lo, hi, 200)
  const summaryBody = intervalHtmlRows.length
    ? intervalHtmlRows.map(row =>
        `<tr><td>${_htmlCell(row.id)}</td><td>${_htmlCell(row.label)}</td><td>${row.count}</td><td>${_htmlCell(row.min)}</td><td>${_htmlCell(row.avg)}</td><td>${_htmlCell(row.max)}</td><td>${_htmlCell(row.jitter)}</td><td>${_htmlCell(row.sigma)}</td><td>${_htmlCell(row.p50)}</td><td>${_htmlCell(row.p95)}</td><td>${_htmlCell(row.p99)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="11" class="empty">No interval data</td></tr>'
  const instBody = instances.length
    ? instances.map(inst =>
        `<tr><td>${_htmlCell(inst.id)}</td><td>${_htmlCell(inst.taskId || '—')}</td><td>${_htmlCell(inst.start)}</td><td>${_htmlCell(inst.stop)}</td><td>${_htmlCell(inst.duration)}</td><td>${_htmlCell(inst.startCore)}</td><td>${_htmlCell(inst.stopCore)}</td><td>${_htmlCell(inst.execTask)}</td><td>${_htmlCell(inst.onCpu)}</td><td>${_htmlCell(inst.offCpu)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="10" class="empty">No interval instances in scope</td></tr>'
  const instNote = instances.length >= 200
    ? '<p class="detail-note">Showing longest 200 interval instances in scope.</p>'
    : ''
  return `<section class="report-card"><h2>Interval Analysis${_htmlCell(suffix)}</h2>
    <table><thead><tr><th>ID</th><th>Label</th><th>Count</th><th>Min</th><th>Avg</th><th>Max</th><th>Jitter</th><th>&#963;</th><th>p50</th><th>p95</th><th>p99</th></tr></thead>
    <tbody>${summaryBody}</tbody></table>${_noteP(intervalExecNote(tr, lo, hi))}
    <h3 class="sub">Interval instances (longest first)</h3>
    ${instNote}
    <p class="detail-note">Running task = the task on the start core when the interval started; On-CPU / Off-CPU split the interval for that task.</p>
    <table><thead><tr><th>ID</th><th>Task id</th><th>Start</th><th>Stop</th><th>Duration</th><th>Start core</th><th>Stop core</th><th>Running task</th><th>On-CPU</th><th>Off-CPU</th></tr></thead>
    <tbody>${instBody}</tbody></table></section>`
}

function _renderTagReportHtml(tr, lo, hi, suffix) {
  const tagHtmlRows = tagStatsRows(tr, lo, hi, props.tagRepresentations)
  const samples = tagSampleDetailRows(tr, lo, hi, 0, props.tagRepresentations)
  const summaryBody = tagHtmlRows.length
    ? tagHtmlRows.map(row =>
        `<tr><td>${_htmlCell(row.channel)}</td><td>${_htmlCell(row.label)}</td><td><span style="display:inline-block;padding:2px 8px;border:1px solid #94a3b8;border-radius:999px;font-size:12px">${_htmlCell(tagRepresentationFor(row.channel, props.tagRepresentations, tr, lo, hi))}</span></td><td>${row.count}</td><td>${_htmlCell(row.min)}</td><td>${_htmlCell(row.avg)}</td><td>${_htmlCell(row.max)}</td><td>${_htmlCell(row.jitter)}</td><td>${_htmlCell(row.sigma)}</td><td>${_htmlCell(row.p50)}</td><td>${_htmlCell(row.p95)}</td><td>${_htmlCell(row.p99)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="12" class="empty">No tag data</td></tr>'
  return `<section class="report-card"><h2>Tag Analysis${_htmlCell(suffix)}</h2>
    <table><thead><tr><th>Channel</th><th>Label</th><th>Representation</th><th>Count</th><th>Min</th><th>Avg</th><th>Max</th><th>Jitter</th><th>&#963;</th><th>p50</th><th>p95</th><th>p99</th></tr></thead>
    <tbody>${summaryBody}</tbody></table>
    <h3 class="sub">Tag channels over time</h3>
    ${htmlTagOverview(samples, { timeOf: s => s.time })}</section>`
}

function _renderDeadlineReportHtml(suffix) {
  if (!hasDeadlineConfig.value) return ''
  const { sliceViolations, cpuViolations } = deadlineViolations.value
  const svBody = sliceViolations.length
    ? sliceViolations.map(v =>
        `<tr><td>${_htmlCell(v.label)}</td><td>${_htmlCell(v.duration)}</td><td>${_htmlCell(v.limit)}</td>` +
        `<td style="color:#c0392b;font-weight:600">${_htmlCell(v.overBy)}</td></tr>`,
      ).join('')
    : '<tr><td colspan="4" class="empty">No slice violations</td></tr>'
  const cvBody = cpuViolations.length
    ? cpuViolations.map(v =>
        `<tr><td>${_htmlCell(v.label)}</td><td style="color:#c0392b;font-weight:600">${_htmlCell(v.pct)}%</td>` +
        `<td>${_htmlCell(v.budgetPct)}%</td></tr>`,
      ).join('')
    : '<tr><td colspan="3" class="empty">No CPU budget violations</td></tr>'
  return `<section class="report-card"><h2>Deadlines / CPU budget${_htmlCell(suffix)}</h2>
    <h3 class="sub">Slice over deadline</h3>
    <table><thead><tr><th>Task</th><th>Duration</th><th>Limit</th><th>Over by</th></tr></thead>
    <tbody>${svBody}</tbody></table>
    <h3 class="sub">CPU budget exceeded</h3>
    <table><thead><tr><th>Task</th><th>CPU %</th><th>Budget</th></tr></thead>
    <tbody>${cvBody}</tbody></table></section>`
}

/** Statistics report download. Anonymized, every task name in it becomes a
 *  stable Task-N alias (mirrors desktop `report --anonymize`). */
function exportHtml({ returnHtml = false, anonymize = false } = {}) {
  const anon = anonymize || exportAnon.value
  setReportTaskNameReplacer(anon ? reportTextAnonymizer(traceTaskAliasMap(props.trace)) : null)
  let html
  try {
    html = _buildReportHtml()
  } finally {
    setReportTaskNameReplacer(null)
  }
  if (!returnHtml) _downloadText(`statistics-${_stamp()}.html`, html, 'text/html;charset=utf-8')
  return html
}

function _buildReportHtml() {
  const tr = props.trace
  const r = statsRange.value
  const suffix = scopeSuffixStr.value
  const execReportRows = _execSliceRowsForReport(tr, r)
  const interReportRows = _interArrivalRowsForReport(tr, r)
  const blockReportRows = _blockingRowsForReport(tr, r)
  const coreRows = _coreUtilRows(tr, r)
  const taskRows = _taskCpuRows(tr, r)
  const lo = r?.lo ?? null
  const hi = r?.hi ?? null
  const migReportRows = migrationRows(tr, lo, hi)
  const { rows: preemptHtmlRows } = preemptionChainRows(tr, lo, hi)
  const schedKpi = schedulingSummary.value
  const lbGauge = loadBalanceScore.value
    ? loadBalanceGaugeHtml(loadBalanceScore.value, { width: 600 })
    : ''
  const coreHtml = htmlUtilSection(
    `Core Utilization (excl. IDLE/TICK)${suffix}`,
    coreRows.map(r => [r.core, r.pct]),
    'core',
    { leadHtml: lbGauge },
  )
  const taskHtml = htmlUtilSection(
    `Top Tasks by CPU (excl. IDLE/TICK)${suffix}`,
    taskRows.map(r => [r.name, r.pct]),
    'task',
  )
  const tick = tickHealthReport(tr, lo, hi)
  const tickGapBody = tick.largeGaps.length
    ? tick.largeGaps.map(g => `<tr><td>${_htmlCell(formatTime(g.start, tr.timeScale))}</td><td>${_htmlCell(formatTime(g.end, tr.timeScale))}</td><td>${_htmlCell(formatTime(g.duration, tr.timeScale))}</td><td>${g.missedTicks}</td></tr>`).join('')
    : '<tr><td colspan="4" class="empty">No large gaps</td></tr>'
  const tickHealthHtml = tick.tickCount
    ? `<section class="report-card"><h2>Trace Health (TICK)${_htmlCell(suffix)}</h2><table><tbody>
        <tr><th>Status</th><td>${_htmlCell(tick.health.toUpperCase())}</td></tr>
        <tr><th>Mode</th><td>${tick.isTickless ? 'TICKLESS' : 'TICK'}</td></tr>
        <tr><th>Interval CV</th><td>${(tick.tickCv * 100).toFixed(2)}%</td></tr>
        <tr><th>Ticks</th><td>${tick.tickCount.toLocaleString('en-US')}</td></tr>
        <tr><th>Avg period</th><td>${_htmlCell(formatTime(tick.avgPeriod, tr.timeScale))}</td></tr>
        <tr><th>Max gap</th><td>${_htmlCell(formatTime(tick.maxGap, tr.timeScale))}</td></tr>
        <tr><th>Missed ticks (est.)</th><td>${tick.missedTicksEstimate}</td></tr>
      </tbody></table>
      <h2 style="margin-top:12px;font-size:14px;">Large TICK gaps</h2>
      <table><thead><tr><th>Start</th><th>End</th><th>Gap</th><th>Missed</th></tr></thead><tbody>${tickGapBody}</tbody></table></section>`
    : `<section class="report-card"><h2>Trace Health (TICK)${_htmlCell(suffix)}</h2><p class="empty">No STI TICK events</p></section>`
  const migTotal = migReportRows.reduce((s, row) => s + (Number(row.migrations) || 0), 0)
  const migHtml = _migrationCountHtml(migReportRows, migTotal, suffix, migrationGapBaselineNote(tr, lo, hi))

  const findings = analysisFindings.value || []
  const analysisHtml = renderWorkflowAnalysisHtml(findings, suffix)
  const _healthFmt = ns => formatTime(ns, tr.timeScale)
  const traceHealthResult = buildTraceHealthResult(tr, lo, hi, _healthFmt)
  const traceHealthHtml = htmlTraceHealthCard(traceHealthResult, { formatNs: _healthFmt, scopeTitle: suffix })
  const traceHealthKpiKind = { insufficient: 'error', caution: 'warn' }[traceHealthResult.status] || 'ok'

  // Investigation Bookmarks and Evidence Chain — rendered only when supplied.
  let investigationHtml = ''
  const _inv = props.investigation
  if (_inv && (_inv.bookmarks?.length || String(_inv.conclusion || '').trim())) {
    const invSpanNs = (hi ?? tr.timeMax) - (lo ?? tr.timeMin)
    const invFindings = buildInvestigationFindings(findings, { totalSpanNs: invSpanNs })
    const curIdent = traceIdentity(tr, props.traceFileName || '')
    const broken = detectBrokenReferences(_inv, {
      trace: tr,
      knownRuleIds: invFindings.map(f => f.rule_id),
      currentIdentity: curIdent,
    })
    investigationHtml = htmlInvestigationSection(_inv, {
      formatNs: _healthFmt,
      brokenRefs: broken,
      chains: conclusionEvidenceChains(_inv),
      scopeTitle: suffix,
    })
  }
  const warnN = findings.filter(f => f.severity === 'warning').length
  const errN = findings.filter(f => f.severity === 'error').length
  const statusKind = errN ? 'error' : (warnN ? 'warn' : 'ok')
  const statusValue = (errN || warnN)
    ? `${errN} error(s), ${warnN} warning(s)`
    : 'No heuristic warnings'
  const pcts = coreRows.map(row => Number(row.pct) || 0)
  const utilLo = pcts.length ? Math.min(...pcts) : 0
  const utilHi = pcts.length ? Math.max(...pcts) : 0
  const lbKpi = loadBalanceScore.value
  const worstRt = [...(responseRows.value || [])].sort((a, b) => (b.p99_ns || 0) - (a.p99_ns || 0))[0]
  const tickLabel = tick.tickCount ? String(tick.health || 'n/a').toUpperCase() : 'No TICK'
  const tickHealthKind = { error: 'error', warning: 'warn' }[tickHealthSeverity(tick)] || 'ok'
  const dlN = hasDeadlineConfig.value
    ? ((deadlineViolations.value.sliceViolations || []).length
      + (deadlineViolations.value.cpuViolations || []).length)
    : 0
  const syncN = (syncIssueList.value || []).length
  const kpis = [
    { label: 'Overall status', value: statusValue, kind: statusKind },
    {
      label: 'Trace health',
      value: traceHealthStatusLabel(traceHealthResult.status),
      hint: `${traceHealthResult.issueCount} structural issue(s)`,
      kind: traceHealthKpiKind,
    },
    {
      label: 'Load balance',
      value: lbKpi ? `${lbKpi.score.toFixed(0)}%` : '—',
      hint: lbKpi ? (lbKpi.score >= 85 ? 'Balanced' : 'Uneven') : 'Need 2+ cores',
      kind: lbKpi && (lbKpi.score < 70 || lbKpi.stddev > 30) ? 'warn' : 'ok',
    },
    {
      label: 'Core Utilization range',
      value: `${utilLo.toFixed(1)}–${utilHi.toFixed(1)}%`,
      hint: 'Wall-clock span, one-core = 100%',
      kind: 'metric-util',
    },
    {
      label: 'Worst response P99',
      value: worstRt ? formatTime(worstRt.p99_ns, tr.timeScale) : '—',
      hint: worstRt?.task || '',
      kind: 'metric-latency',
    },
    { label: 'Migration activity', value: migTotal.toLocaleString('en-US'), hint: 'Total core hops in scope', kind: 'metric-migration' },
    { label: 'Tick health', value: tickLabel, kind: tickHealthKind },
    { label: 'Synchronization issues', value: syncN.toLocaleString('en-US'), kind: syncN ? 'warn' : 'ok' },
    { label: 'Deadline misses', value: dlN.toLocaleString('en-US'), kind: dlN ? 'error' : 'ok' },
  ]
  const startS = formatTime(lo ?? tr.timeMin, tr.timeScale)
  const endS = formatTime(hi ?? tr.timeMax, tr.timeScale)
  const sampleNote = execReportRows.length && execReportRows.every(row => row.runs < 8)
    ? 'Few execution samples in this scope; percentiles and comparisons may be unreliable.'
    : ''
  const tab = (props.tabs || []).find(t => t.trace === tr)
  const filterParts = []
  if (props.activeFilterLabel) filterParts.push(String(props.activeFilterLabel))
  const scopeHtml = htmlScopeIdentityCard({
    filename: tab?.name || 'trace',
    scopeType: r ? `C1–C${r.nCursors} · ${spanStr.value}` : 'Full Trace',
    start: startS,
    end: endS,
    duration: spanStr.value,
    cores: (tr.coreNames || []).length,
    filters: filterParts.length ? filterParts.join('; ') : 'None',
    timestampMode: 'Trace capture origin (not wall-clock)',
    taskCount: summaryTaskCount.value,
    sampleNote,
  })
  const evidenceRefsHtml = htmlEvidenceRefsCard(evidenceRefsFromFindings(findings, {
    formatNs: ns => formatTime(ns, tr.timeScale),
  }))
  const metaHtml = htmlTraceMetadataCard({
    span: spanStr.value,
    tasks: summaryTaskCount.value,
    segments: summarySegCount.value,
    stiEvents: summaryStiCount.value,
    contextSwitches: schedKpi?.contextSwitches || 0,
    coreGapAvg: schedKpi?.gapAvg || '',
    coreGapMax: schedKpi?.gapMax || '',
    scopeTitle: suffix,
  })
  const glossaryHtml = htmlGlossary({
    rangeNote: r
      ? `<strong>Cursor range:</strong> ${_htmlCell(scopeRangeLabel.value)}. CPU% uses overlapping active time; slice metrics use segments fully inside the range.`
      : '',
  })


  const now = new Date()
  const pad = n => String(n).padStart(2, '0')
  const stamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`
  const statsExtraCss = `${REPORT_THEME_CSS}\n${STATS_HTML_EXTRA_CSS}\n${HTML_REPORT_TOC_CSS}`.trim()

  // One-sentence verdict above the KPI grid, for skimming.
  const vBits = []
  if (tick.tickCount) {
    vBits.push(`TICK health ${tickLabel} (${tick.isTickless ? 'tickless' : 'tick'}, `
      + `CV ${((tick.tickCv || 0) * 100).toFixed(1)}%)`)
  }
  vBits.push(`load balance ${lbKpi ? lbKpi.score.toFixed(0) + '%' : '—'}, `
    + `cores ${utilLo.toFixed(0)}–${utilHi.toFixed(0)}%`)
  if (migTotal) vBits.push(`${migTotal.toLocaleString('en-US')} migrations`)
  if (errN || warnN) {
    vBits.push(errN ? `${errN} error(s), ${warnN} warning(s)` : `${warnN} heuristic warning(s)`)
  } else {
    vBits.push('no heuristic warnings')
  }
  const vTail = (errN || warnN) ? ' — see Analysis Findings.' : ' — no triage flags.'
  const vKind = errN ? 'error' : ((warnN || tickHealthKind === 'warn') ? 'warn' : 'ok')
  const verdictHtml = htmlReportVerdict(vKind, `${_htmlCell(vBits.join(' · '))}${vTail}`)

  const body = `
    ${verdictHtml}
    ${htmlDiagnosticKpiGrid(kpis)}
    <!--TOC-->
    ${_performanceOverviewHtml(coreRows, concurrentCoreActiveRows(tr, lo, hi), taskRows, suffix)}
    ${scopeHtml}
    ${evidenceRefsHtml}
    ${analysisHtml}
    ${traceHealthHtml}
    ${htmlMetricDefinitionsCard()}
    ${investigationHtml}
    ${metaHtml}
    ${coreHtml}
    ${tickHealthHtml}
    ${(() => {
      const bdRows = buildCoreTimeBreakdown(tr, lo, hi)
      const bdBody = bdRows.length
        ? bdRows.map(r => {
            const s = Math.max(r.spanNs, 1)
            return `<tr><td>${_htmlCell(r.core)}</td>` +
              `<td>${(100 * r.activeNs / s).toFixed(1)}%</td>` +
              `<td>${(100 * r.idleNs / s).toFixed(1)}%</td>` +
              `<td>${(100 * r.tickNs / s).toFixed(1)}%</td>` +
              `<td>${(100 * r.gapNs / s).toFixed(1)}%</td></tr>`
          }).join('')
        : '<tr><td colspan="5" class="empty">No core data</td></tr>'
      return `<section class="report-card"><h2>Core Time Breakdown${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Core</th><th>Active %</th><th>Idle %</th>' +
        '<th>Tick %</th><th>Gap %</th></tr></thead>' +
        `<tbody>${bdBody}</tbody></table></section>`
    })()}
    ${(() => {
      const ccRows = concurrentCoreActiveRows(tr, lo, hi)
      const body = ccRows.length
        ? ccRows.map(r =>
            `<tr><td>${r.activeCores}</td><td>${_htmlCell(r.duration)}</td>` +
            `<td>${r.pctOfSpan.toFixed(1)}%</td></tr>`
          ).join('')
        : '<tr><td colspan="3" class="empty">No data</td></tr>'
      return `<section class="report-card"><h2>Concurrent Core Active Distribution${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Active Cores</th><th>Duration</th><th>% of Span</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const srRows = switchReasonRows(tr, lo, hi)
      const body = srRows.length
        ? srRows.map(r =>
            `<tr><td>${_htmlCell(r.name)}</td><td>${r.preempted}</td><td>${r.blocked}</td>` +
            `<td>${r.suspended}</td><td>${r.periodWait}</td><td>${r.unknown}</td><td>${r.total}</td>` +
            `<td>${_htmlCell(fmtRatePerS(r.preemptRate))}</td></tr>`
          ).join('')
        : '<tr><td colspan="8" class="empty">No off-CPU switches in scope</td></tr>'
      return `<section class="report-card"><h2>Switch Reason Breakdown${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Heuristic: Preempted = another task ran on the core; ' +
        'Blocked = STI take/recv; Suspended = STI suspend; Period = only IDLE ran; Other = no signal.</p>' +
        '<table><thead><tr><th>Task</th><th>Preempted</th><th>Blocked</th><th>Suspended</th>' +
        '<th>Period</th><th>Other</th><th>Total</th><th>Preempt/s</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const slRows = schedLoadOverTimeRows(tr, harvestCpuSlices(tr, lo, hi), lo, hi)
      const body = slRows.length
        ? slRows.map(r =>
            `<tr><td>${_htmlCell(formatTime(r.start, tr.timeScale))}</td><td>${r.ctx}</td>` +
            `<td>${roundHalfEven(r.ctxPerS).toLocaleString('en-US')}</td>` +
            `<td>${_htmlCell(r.busiestCore || '—')}</td><td>${toFixedEven(r.sigmaPct, 1)}%</td>` +
            `<td>${r.lbScore == null ? '—' : roundHalfEven(r.lbScore)}</td></tr>`
          ).join('')
        : '<tr><td colspan="6" class="empty">No on-CPU slices in scope</td></tr>'
      const slChart = htmlSchedulingBalanceChart(slRows.map(r => ({
        time: formatTime(r.start, tr.timeScale),
        score: r.lbScore,
        sigma: r.sigmaPct,
      })))
      return `<section class="report-card"><h2>Scheduling Load Over Time${_htmlCell(suffix)}</h2>` +
        slChart +
        '<table><thead><tr><th>Time</th><th>Ctx sw</th><th>Ctx sw/s</th><th>Busiest core</th>' +
        '<th>Util &#963;</th><th>LB score</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const swRows = switchOverheadRows(tr, lo, hi)
      const body = swRows.length
        ? swRows.map(r =>
            `<tr><td>${_htmlCell(r.core)}</td><td>${r.switches}</td>` +
            `<td>${_htmlCell(r.min)}</td><td>${_htmlCell(r.avg)}</td><td>${_htmlCell(r.max)}</td>` +
            `<td>${_htmlCell(r.total)}</td><td>${r.pctOfCore.toFixed(2)}%</td></tr>`
          ).join('')
        : '<tr><td colspan="7" class="empty">No data</td></tr>'
      let swNote = ''
      if (swRows.length) {
        const totSw = swRows.reduce((s, r) => s + r.switches, 0)
        const totNs = swRows.reduce((s, r) => s + r.totalNs, 0)
        const meanPct = swRows.reduce((s, r) => s + r.pctOfCore, 0) / swRows.length
        swNote = `<p class="detail-note">Total: ${totSw.toLocaleString('en-US')} switches · `
          + `${_htmlCell(formatTime(totNs, tr.timeScale))} scheduler overhead across `
          + `${swRows.length} core(s) · ${meanPct.toFixed(2)}% of core time on average.</p>`
      }
      return `<section class="report-card"><h2>Kernel Switch Overhead${_htmlCell(suffix)}</h2>` +
        swNote +
        '<table><thead><tr><th>Core</th><th>Switches</th><th>Min</th><th>Avg</th>' +
        '<th>Max</th><th>Total Overhead</th><th>% of Core</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const { rows, allIdleSpanNs, allIdleStartNs } = idleAnalysisRows(tr, lo, hi)
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.core)}</td>` +
            `<td>${_htmlCell(formatTime(r.totalNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.longestNs, tr.timeScale))}</td>` +
            `<td>${r.fragments}</td>` +
            `<td>${_htmlCell(formatTime(r.p95Ns, tr.timeScale))}</td></tr>`
          ).join('')
        : '<tr><td colspan="5" class="empty">No idle time in scope</td></tr>'
      const note = allIdleSpanNs > 0
        ? `<p class="detail-note">Longest all-cores-idle window: ${_htmlCell(formatTime(allIdleSpanNs, tr.timeScale))} at ${_htmlCell(formatTime(allIdleStartNs, tr.timeScale))}.</p>`
        : ''
      return `<section class="report-card"><h2>Idle Analysis${_htmlCell(suffix)}</h2>` + note +
        '<table><thead><tr><th>Core</th><th>Idle total</th><th>Longest</th>' +
        '<th>Frags</th><th>p95</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${taskHtml}
    ${migHtml}
    ${_corePairMigrationSummaryHtml(buildCorePairRows(tr, lo, hi), suffix, tr.timeScale)}
    ${(() => {
      const affRows = coreAffinityRows.value
      const affBody = affRows.length
        ? affRows.map(r => {
            const violStyle = r.violations !== '—' ? ' style="color:#c0392b;font-weight:600"' : ''
            return `<tr><td>${_htmlCell(r.label)}</td><td>${_htmlCell(r.maskHex)}</td>` +
              `<td>${_htmlCell(r.observedCores)}</td><td${violStyle}>${_htmlCell(r.violations)}</td></tr>`
          }).join('')
        : '<tr><td colspan="4" class="empty">No affinity_set events</td></tr>'
      return `<section class="report-card"><h2>Core Affinity${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Task</th><th>Mask</th><th>Observed Cores</th>' +
        '<th>Violations</th></tr></thead>' +
        `<tbody>${affBody}</tbody></table>${_noteP(affinityChangeNote(tr, lo, hi))}</section>`
    })()}
    ${(() => {
      const matrix = taskCoreModel.value
      const cores = matrix.cores || []
      const head = '<tr><th>Task</th>' + cores.map(c => `<th>${_htmlCell(c)}</th>`).join('') + '</tr>'
      const body = (matrix.rows || []).length
        ? matrix.rows.map(row =>
            `<tr><td>${_htmlCell(row.task)}</td>` +
            cores.map(c => {
              const cell = row.cells?.[c]
              return `<td>${cell?.ns ? cell.pct_span.toFixed(1) + '%' : '—'}</td>`
            }).join('') + '</tr>'
          ).join('')
        : `<tr><td colspan="${cores.length + 1}" class="empty">No on-CPU slices</td></tr>`
      const tcMatrixRows = (matrix.rows || []).slice(0, 24)
      const tcMatrixCells = tcMatrixRows.map(row =>
        cores.map(c => (row.cells?.[c]?.ns ? Number(row.cells[c].pct_span) || 0 : null)))
      const tcNonzero = tcMatrixCells.flat().filter(v => v).sort((a, b) => a - b)
      // A single hot task/core pair would otherwise flatten every other cell
      // to the same faint shade; cap the color scale at the 90th percentile
      // so normal task variation stays distinguishable, and say so under the
      // matrix (values above the cap still show their real number, only the
      // color saturates).
      // Rounded down, so that the hottest cell of a few is left out.
      const tcCap = tcNonzero.length ? tcNonzero[Math.floor(0.90 * (tcNonzero.length - 1))] : 0
      const heat = htmlMatrixHeatmap(
        tcMatrixRows.map(row => row.task || ''),
        cores,
        tcMatrixCells,
        {
          title: 'Task × Core Utilization (% of span)',
          subtitle: tcCap > 0
            ? `Scale emphasizes normal task variation; values above ${tcCap.toFixed(1)}% use the maximum color.`
            : '',
          unit: '%',
          maxValueOverride: tcCap,
        },
      )
      return `<section class="report-card"><h2>Task × Core${_htmlCell(suffix)}</h2>` +
        heat +
        `<table><thead>${head}</thead><tbody>${body}</tbody></table></section>`
    })()}
    ${_coreUtilizationOverTimeHtml(coreTimeModel.value, tr.timeScale, suffix)}
    ${(() => {
      const lcRows = buildTaskLifecycleRows(tr.stiEvents ?? [], tr.taskRepr, lo, hi, tr.taskCreateTimes, tr.segByMergeKey)
      const lcBody = lcRows.length
        ? lcRows.map(r =>
            `<tr><td>${_htmlCell(r.label)}</td>` +
            `<td>${r.createNs != null ? _htmlCell(formatTime(r.createNs, tr.timeScale)) : '—'}</td>` +
            `<td>${r.deleteNs != null ? _htmlCell(formatTime(r.deleteNs, tr.timeScale)) : '—'}</td>` +
            `<td>${r.suspendCount}/${r.resumeCount}</td>` +
            `<td>${r.aliveSpanNs ? _htmlCell(formatLifecycleSpan(r.aliveSpanNs, tr.timeScale)) : '—'}</td>` +
            `<td>${r.eventCount}</td><td>${r.runCount}</td></tr>`
          ).join('')
        : '<tr><td colspan="7" class="empty">No lifecycle events</td></tr>'
      return `<section class="report-card"><h2>Task Lifecycle${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Task</th><th>Created</th><th>Deleted</th>' +
        '<th>Susp/Res</th><th>Alive span</th><th>Events</th><th>Runs</th></tr></thead>' +
        `<tbody>${lcBody}</tbody></table>${_noteP(suspendedDurationNote(tr, lo, hi))}</section>`
    })()}
    ${_renderDeadlineReportHtml(suffix)}
    ${(() => {
      const rows = taskHealthRows.value
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td><td>${r.score}</td>` +
            ['execution', 'blocking', 'period', 'migration', 'deadline', 'cpu']
              .map(k => `<td>${_htmlCell(r.marks[k] || '')}</td>`).join('') +
            '</tr>'
          ).join('')
        : '<tr><td colspan="8" class="empty">No task slices</td></tr>'
      return `<section class="report-card"><h2>Task Health${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Heuristic score from measured statistics, not an AI probability.</p>' +
        htmlHealthBars(rows) +
        '<table><thead><tr><th>Task</th><th>Score</th><th>Exec</th><th>Block</th>' +
        '<th>Period</th><th>Mig</th><th>Deadline</th><th>CPU</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const anBody = anomalyRows.value.length
        ? anomalyRows.value.map(r =>
            `<tr><td>${_htmlCell(formatTime(r.start, tr.timeScale))}</td>` +
            `<td>${_htmlCell(uxKindLabel(r.kind))}</td>` +
            `<td>${_htmlCell(r.task)}</td>` +
            `<td>${_htmlCell(formatTime(r.duration, tr.timeScale))}</td>` +
            `<td>${_htmlCell(r.reason || '')}</td></tr>`
          ).join('')
        : '<tr><td colspan="5" class="empty">No timeline anomalies in this scope</td></tr>'
      const woBody = worstRows.value.length
        ? worstRows.value.map(r =>
            `<tr><td>${_htmlCell(formatTime(r.start, tr.timeScale))}</td>` +
            `<td>${_htmlCell(uxKindLabel(r.kind))}</td>` +
            `<td>${_htmlCell(r.task)}</td>` +
            `<td>${_htmlCell(formatTime(r.duration, tr.timeScale))}</td>` +
            `<td>${_htmlCell(r.reason || uxKindLabel(r.kind))}</td></tr>`
          ).join('')
        : '<tr><td colspan="5" class="empty">No episodes in this scope</td></tr>'
      const patBody = patternRows.value.length
        ? patternRows.value.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td><td>${_htmlCell(uxKindLabel(r.kind))}</td>` +
            `<td>${r.count}</td><td>${_htmlCell(formatTime(r.duration, tr.timeScale))}</td>` +
            `<td>${_htmlCell(r.reason || '')}</td></tr>`
          ).join('')
        : '<tr><td colspan="5" class="empty">No repeating anomaly kinds in this scope</td></tr>'
      const cpBody = critPathRows.value.length
        ? critPathRows.value.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td>` +
            `<td>${_htmlCell(formatTime(r.duration, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.exec_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(Math.max(0, (r.duration || 0) - (r.exec_ns || 0)), tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.preempt_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.wait_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.migration_ns, tr.timeScale))}</td></tr>`
          ).join('')
        : '<tr><td colspan="7" class="empty">Need at least one on-CPU slice</td></tr>'
      return htmlInvestigateAnomalies({
        anomaliesTable: '<table><thead><tr><th>Time</th><th>Kind</th><th>Task</th><th>Duration</th><th>Why</th></tr></thead>'
          + `<tbody>${anBody}</tbody></table>`,
        worstTable: '<table><thead><tr><th>Time</th><th>Kind</th><th>Task</th><th>Duration</th><th>Why</th></tr></thead>'
          + `<tbody>${woBody}</tbody></table>`,
        patternsTable: '<table><thead><tr><th>Task</th><th>Kind</th><th>Count</th><th>Worst</th><th>Why</th></tr></thead>'
          + `<tbody>${patBody}</tbody></table>`,
        critPathTable: '<table><thead><tr><th>Task</th><th>Duration</th><th>Exec</th>'
          + '<th>Off-CPU</th><th>Preempt (overlap)</th><th>Wait (overlap)</th>'
          + '<th>Mig (overlap)</th></tr></thead>'
          + `<tbody>${cpBody}</tbody></table>`,
        critNote: '<p class="detail-note">Duration is the heuristic ready-to-completion window. '
          + 'Exec is own on-CPU time; Off-CPU is Duration − Exec. '
          + 'Preempt, Wait, and Migration overlap (Wait includes preemption gaps) '
          + 'and must not be stacked as a split of Duration.</p>',
        scopeTitle: suffix,
      })
    })()}
    ${_renderHtmlTableReport(`Execution Time Per Slice${suffix}`, execReportRows, true,
      resolutionNote(tr, allTimingSamples(tr, 'exec', lo, hi), lo, hi))}
    ${_renderHtmlTableReport(`Off-CPU Gap${suffix}`, blockReportRows, false,
      resolutionNote(tr, allTimingSamples(tr, 'block', lo, hi), lo, hi))}
    ${(() => {
      const dispRows = dispatchLatencyRows(tr, lo, hi)
      const body = dispRows.length
        ? dispRows.map(r =>
            `<tr><td>${_htmlCell(r.label)}</td><td>${r.activations}</td>` +
            `<td>${_htmlCell(r.min)}</td><td>${_htmlCell(r.avg)}</td><td>${_htmlCell(r.max)}</td>` +
            `<td>${_htmlCell(r.jitter)}</td><td>${_htmlCell(r.stddev)}</td>` +
            `<td>${_htmlCell(r.p50)}</td><td>${_htmlCell(r.p95)}</td><td>${_htmlCell(r.p99)}</td></tr>`
          ).join('')
        : '<tr><td colspan="10" class="empty">No dispatch samples (needs STI resume Name[id] or create→first-run)</td></tr>'
      return `<section class="report-card"><h2>Dispatch / Scheduling Latency${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Ready from STI resume / create; sync wakes not attributed.</p>' +
        '<table><thead><tr><th>Task</th><th>Activations</th><th>Min</th><th>Avg</th>' +
        '<th>Max</th><th>Jitter</th><th>σ</th><th>p50</th><th>p95</th><th>p99</th></tr></thead>' +
        `<tbody>${body}</tbody></table>` +
        `${_noteP(dispatchSourceNote(tr, collectDispatchLatencyByMk(tr, lo, hi)))}</section>`
    })()}
    ${(() => {
      const rows = interruptLatencyRows(tr, lo, hi)
      const rejectedNote = formatInterruptLatencyRejected(
        interruptLatencyRejectedCount(tr, lo, hi))
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.core)}</td><td>${r.irq}</td><td>${r.count}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.minNs))}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.avgNs))}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.p50Ns))}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.p95Ns))}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.p99Ns))}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.maxNs))}</td>` +
            `<td>${_htmlCell(formatInterruptLatencyNs(r.jitterNs))}</td></tr>`
          ).join('')
        : '<tr><td colspan="10" class="empty">No interrupt_latency STI samples</td></tr>'
      return `<section class="report-card"><h2>Interrupt Latency${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Deadline-to-handler latency from STI notes. The marker time is the later trace write, not interrupt entry.</p>' +
        (rejectedNote ? `<p class="detail-note">${_htmlCell(rejectedNote)}</p>` : '') +
        '<table><thead><tr><th>Core</th><th>IRQ</th><th>Count</th><th>Min</th>' +
        '<th>Avg</th><th>p50</th><th>p95</th><th>p99</th><th>Max</th><th>Jitter</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${_renderHtmlTableReport(`Inter-Arrival Time${suffix}`, interReportRows)}
    ${(() => {
      const rows = activationLatencyRows(tr, harvestUxEvents(tr, lo, hi), lo, hi)
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.name)}</td><td>${r.count}</td>` +
            `<td>${_htmlCell(formatTime(r.minNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.avgNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.maxNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.jitterNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.sigmaNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p50Ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p95Ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p99Ns, tr.timeScale))}</td></tr>`
          ).join('')
        : '<tr><td colspan="10" class="empty">Need at least 3 activations per periodic task</td></tr>'
      return `<section class="report-card"><h2>Fitted Periodic Deviation${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Error = distance from a fitted periodic grid ' +
        '(&#966; + k&#183;T, T = p50 inter-arrival), anchored at the first activation in scope.</p>' +
        '<table><thead><tr><th>Task</th><th>Activations</th><th>Min</th><th>Avg</th>' +
        '<th>Max</th><th>Jitter</th><th>&#963;</th><th>p50</th><th>p95</th><th>p99</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const rows = readyGapRows(tr, lo, hi)
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.name)}</td><td>${r.count}</td>` +
            `<td>${_htmlCell(formatTime(r.longestNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.totalNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.avgNs, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p95Ns, tr.timeScale))}</td>` +
            `<td>${roundHalfEven(r.preemptPct)}%</td></tr>`
          ).join('')
        : '<tr><td colspan="7" class="empty">No ready-gaps in scope</td></tr>'
      return `<section class="report-card"><h2>Ready-Gap (Starvation)${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Off-CPU gaps where the task was arguably runnable: ' +
        'preempted, blocked on a lock, or unattributed. Sleep and period-wait excluded. ' +
        '% preempt is the preempted share of the total.</p>' +
        '<table><thead><tr><th>Task</th><th>Gaps</th><th>Longest</th><th>Total</th>' +
        '<th>Avg</th><th>p95</th><th>% preempt</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const rows = periodRows.value
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td><td>${r.n}</td>` +
            `<td>${_htmlCell(formatTime(r.expected_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.min_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.avg_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.max_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p95_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p99_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.rms_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven(r.cv * 100, 1)}%</td><td>${r.missed}</td><td>${r.extra}</td>` +
            `<td>${r.burst || 0}</td><td>${_htmlCell(r.spark || '')}</td></tr>`
          ).join('')
        : '<tr><td colspan="14" class="empty">Need at least 3 inter-arrival gaps per task</td></tr>'
      return `<section class="report-card"><h2>Period / Jitter${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Task</th><th>N</th><th>Expected</th><th>Min</th><th>Avg</th>' +
        '<th>Max</th><th>p95</th><th>p99</th><th>RMS</th><th>CV</th><th>Missed</th>' +
        '<th>Extra</th><th>Burst</th><th>Spark</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const rows = responseRows.value
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td><td>${r.n}</td>` +
            `<td>${_htmlCell(formatTime(r.min_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.avg_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.max_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p50_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p90_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p95_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p99_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.p999_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.cv || 0) * 100, 1)}%</td></tr>`
          ).join('')
        : '<tr><td colspan="12" class="empty">Need at least one on-CPU slice</td></tr>'
      return `<section class="report-card"><h2>Response Time${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Heuristic ready→completion from adjacent slices, not an explicit BTF release/completion pair.</p>' +
        htmlPercentileBars(rows, { title: 'Response P50–P99' }) +
        htmlResponseP99Chart(rows, { formatP99: ns => formatTime(ns, tr.timeScale) }) +
        '<table><thead><tr><th>Task</th><th>N</th><th>Min</th><th>Avg</th><th>Max</th>' +
        '<th>p50</th><th>p90</th><th>p95</th><th>p99</th><th>p99.9</th><th>Jitter</th><th>CV</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const rows = jitterRows.value
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td>` +
            `<td>${_htmlCell(formatTime(r.exec_jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.exec_cv || 0) * 100, 1)}%</td>` +
            `<td>${_htmlCell(formatTime(r.block_jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.block_cv || 0) * 100, 1)}%</td>` +
            `<td>${_htmlCell(formatTime(r.inter_jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.inter_cv || 0) * 100, 1)}%</td>` +
            `<td>${_htmlCell(formatTime(r.response_jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.response_cv || 0) * 100, 1)}%</td>` +
            `<td>${_htmlCell(formatTime(r.dispatch_jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.dispatch_cv || 0) * 100, 1)}%</td>` +
            `<td>${_htmlCell(formatTime(r.wakeup_jitter_ns, tr.timeScale))}</td>` +
            `<td>${toFixedEven((r.wakeup_cv || 0) * 100, 1)}%</td></tr>`
          ).join('')
        : '<tr><td colspan="13" class="empty">No timing samples in this scope</td></tr>'
      return `<section class="report-card"><h2>Unified Jitter${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Task</th><th>Exec</th><th>Exec CV</th><th>Block</th>' +
        '<th>Block CV</th><th>Inter</th><th>Inter CV</th><th>Response</th>' +
        '<th>Resp CV</th><th>Dispatch</th><th>Disp CV</th><th>Wake</th>' +
        '<th>Wake CV</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    <section class="report-card"><h2>Preemption Chain Analysis${_htmlCell(suffix)}</h2>
    <table><thead><tr><th>Victim</th><th>Preemptor</th><th>Count</th><th>Total</th><th>Avg</th><th>Max</th></tr></thead>
    <tbody>${preemptHtmlRows.length
      ? preemptHtmlRows.map(row =>
          `<tr><td>${_htmlCell(row.victim)}</td><td>${_htmlCell(row.preemptor)}</td><td>${row.count}</td><td>${_htmlCell(row.total)}</td><td>${_htmlCell(row.avg)}</td><td>${_htmlCell(row.max)}</td></tr>`
        ).join('')
      : '<tr><td colspan="6" class="empty">No preemption events found</td></tr>'
    }</tbody></table></section>
    ${(() => {
      const rows = preemptRankRows.value
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td><td>${r.count}</td>` +
            `<td>${_htmlCell(formatTime(r.total_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.max_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(r.top_label || '')}</td></tr>`
          ).join('')
        : '<tr><td colspan="5" class="empty">No preemption overlaps in this scope</td></tr>'
      return `<section class="report-card"><h2>Preemption Matrix${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Victim</th><th>Count</th><th>Total</th>' +
        '<th>Max</th><th>Top preemptors</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${tr?.hasPriorityInstrumentation ? _renderPriorityReportHtml(tr, lo, hi, suffix) : ''}
    ${tr?.hasSyncObjectInstrumentation ? _renderSyncObjectReportHtml(tr, lo, hi, suffix) : ''}
    ${(() => {
      const matrix = waitOwnerModel.value
      const tasks = matrix.tasks || []
      if (!tasks.length) {
        return `<section class="report-card"><h2>Waiter × Owner${_htmlCell(suffix)}</h2>` +
          '<p class="empty">No mutex handoffs in this scope</p></section>'
      }
      const head = '<tr><th>Waiter \\ Owner</th>' + tasks.map(t => `<th>${_htmlCell(t.task)}</th>`).join('') + '</tr>'
      const body = tasks.map(w =>
        `<tr><td>${_htmlCell(w.task)}</td>` +
        tasks.map(o => {
          if (w.mk === o.mk) return '<td>—</td>'
          const cell = matrix.cells[`${w.mk}|${o.mk}`]
          return `<td>${cell?.ns ? _htmlCell(formatTime(cell.ns, tr.timeScale)) : '—'}</td>`
        }).join('') + '</tr>'
      ).join('')
      return `<section class="report-card"><h2>Waiter × Owner${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Heuristic mutex handoff matrix, not a kernel wait queue.</p>' +
        `<table><thead>${head}</thead><tbody>${body}</tbody></table></section>`
    })()}
    ${(() => {
      const rows = allMutexBlockRows.value
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.task)}</td><td>${_htmlCell(r.object)}</td>` +
            `<td>${_htmlCell(r.owner)}</td><td>${r.count}</td>` +
            `<td>${_htmlCell(formatTime(r.total_ns, tr.timeScale))}</td>` +
            `<td>${_htmlCell(formatTime(r.max_ns, tr.timeScale))}</td></tr>`
          ).join('')
        : '<tr><td colspan="6" class="empty">No mutex waits in this scope</td></tr>'
      return `<section class="report-card"><h2>Mutex Blocking${_htmlCell(suffix)}</h2>` +
        '<table><thead><tr><th>Task</th><th>Object</th><th>Owner</th>' +
        '<th>Count</th><th>Total</th><th>Max</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })()}
    ${tr?.hasSyncObjectInstrumentation ? (() => {
      const qRows = syncObjectStatsRows(tr, lo, hi, { kindFilter: 'queue' })
      if (!qRows.length) return ''
      const qBody = qRows.map(r =>
        `<tr><td>${_htmlCell(r.label)}</td><td>${_htmlCell(syncKindDisplay(r))}</td>` +
        `<td>${r.holdCount}</td><td>${r.issueCount}</td>` +
        `<td class="${r.bounceCount > 0 ? 'sev-warning' : ''}">${r.bounceCount ?? 0}</td>` +
        syncBouncePctCell(r) +
        `<td>${_htmlCell(r.avgHold)}</td>` +
        `<td>${_htmlCell(r.p95Hold ?? '—')}</td><td>${_htmlCell(r.p99Hold ?? '—')}</td>` +
        `<td>${r.waiters ?? 0}</td><td>${r.maxNest ?? 0}</td>` +
        `<td class="${r.status !== 'ok' ? (r.status === 'error' ? 'sev-error' : 'sev-warning') : ''}">${_htmlCell(r.statusLabel)}</td></tr>`
      ).join('')
      return `<section class="report-card"><h2>Queue${_htmlCell(suffix)}</h2>` +
        `<p class="detail-note">${_htmlCell(QUEUE_PAIRING_NOTE)}</p>` +
        '<table><thead><tr><th>Object</th><th>Kind</th><th>Holds</th>' +
        '<th>Issues</th><th>Bounces</th><th>Bounce %</th><th>Avg hold</th>' +
        '<th>p95 hold</th><th>p99 hold</th><th>Overlap</th><th>MaxNest</th>' +
        '<th>Status</th></tr></thead>' +
        `<tbody>${qBody}</tbody></table></section>`
    })() : ''}
    ${tr?.hasSyncObjectInstrumentation ? (() => {
      const rows = syncLevelRows(tr, lo, hi)
      const body = rows.length
        ? rows.map(r =>
            `<tr><td>${_htmlCell(r.label)}</td><td>${_htmlCell(r.kind)}</td>` +
            `<td>${r.maxLevel}</td>` +
            `<td>${_htmlCell(formatTime(r.timeAtMaxNs, tr.timeScale))}</td>` +
            `<td>${r.endLevel}</td><td>${r.starved}</td></tr>`
          ).join('')
        : '<tr><td colspan="6" class="empty">No queue / semaphore events in scope</td></tr>'
      return `<section class="report-card"><h2>Queue Backlog / Semaphore Level${_htmlCell(suffix)}</h2>` +
        '<p class="detail-note">Level = give/send minus take/recv, floored at 0. ' +
        'Starved = take/recv attempted on an empty object.</p>' +
        '<table><thead><tr><th>Object</th><th>Kind</th><th>Peak</th>' +
        '<th>Time at peak</th><th>End level</th><th>Starved</th></tr></thead>' +
        `<tbody>${body}</tbody></table></section>`
    })() : ''}
    ${_renderIntervalReportHtml(tr, lo, hi, suffix)}
    ${_renderTagReportHtml(tr, lo, hi, suffix)}
    ${glossaryHtml}
    ${HTML_REPORT_TOC_SCRIPT}
    ${HTML_REPORT_INTERACTIVE_SCRIPT}
`

  const html = btfHtmlReportDocument('Statistics Report', body, {
    subtitle: `Generated: ${stamp}`,
    extraCss: statsExtraCss,
    docTitle: 'BTFViewer — Statistics Report',
    reportClass: 'report-wide',
  })

  return htmlApplyCollapsibleToc(html, true, STATS_TOC_GROUPS)
}

// ---- Range statistics (from 2+ cursor positions) -----------------------
// Computed via a debounced watcher so cursor placement never blocks the UI.
const rangeStats = ref(null)
let _rangeTimer = null

function _computeRangeStats(cursors) {
  const placed = cursors.filter(c => c !== null)
  if (placed.length < 2) return null
  const sorted = [...placed].sort((a, b) => a - b)
  const lo = sorted[0]
  const hi = sorted[sorted.length - 1]
  const dt = hi - lo
  if (dt <= 0) return null

  const scale = props.trace.timeScale
  const taskAcc = new Map()
  const durations = []
  let switches = 0

  for (const seg of props.trace.segments) {
    if (seg.end <= lo || seg.start >= hi) continue
    const ov = Math.min(seg.end, hi) - Math.max(seg.start, lo)
    if (ov <= 0) continue
    switches++
    durations.push(seg.end - seg.start)
    const mk = taskMergeKey(seg.task)
    const repr = props.trace.taskRepr.get(mk) || seg.task
    const disp = taskDisplayName(repr)
    taskAcc.set(disp, (taskAcc.get(disp) || 0) + ov)
  }

  let topTask = null, topNs = 0
  for (const [k, v] of taskAcc) {
    if (v > topNs) { topNs = v; topTask = k }
  }

  const result = {
    span:     formatTime(dt, scale),
    switches,
    topTask,
    topPct:   topTask ? (100.0 * topNs / dt).toFixed(1) : null,
  }

  if (durations.length > 0) {
    const minD = minNs(durations)
    const maxD = maxNs(durations)
    const avgD = roundHalfEven(durations.reduce((a, b) => a + b, 0) / durations.length)
    result.dMin = formatTime(minD, scale)
    result.dMax = formatTime(maxD, scale)
    result.dAvg = formatTime(avgD, scale)
  }
  return result
}

watch(() => props.cursors, (cursors) => {
  clearTimeout(_rangeTimer)
  if (!scopeToCursorsModel.value) {
    rangeStats.value = null
    return
  }
  const placed = cursors.filter(c => c !== null)
  if (placed.length < 2) {
    rangeStats.value = null
    return
  }
  // Defer heavy segment scan so cursor placement feels instant
  _rangeTimer = setTimeout(() => {
    rangeStats.value = _computeRangeStats(cursors)
  }, 200)
}, { deep: true })

watch(() => props.trace, () => {
  clearScrollTailPin()
  // Never show one trace's rows under another's name.
  _statsGen++
  clearStatsTables()
  scheduleStatsRefresh()
}, { immediate: true })

watch(
  [statsRange, tasksCollapsed, execSliceCollapsed, blockingCollapsed, interArrivalCollapsed, scopeToCursorsModel, () => props.statsPaused],
  () => {
    if (props.statsPaused) return
    scheduleStatsRefresh()
  },
  { immediate: true },
)

watch(
  [() => props.trace, statsRange, preemptionCollapsed, () => props.statsPaused],
  () => schedulePreemptionRefresh(),
  { immediate: true },
)

watch(plotData, () => {
  selectedPlotPoint.value = -1
  plotHoverPointIndex.value = -1
  histogramScaleMode.value = 'auto'
})

defineExpose({
  applyDemoSections,
  scrollDemoSectionIntoView,
  expandAllSections,
  collapseAllSections,
  openTickDistPlot,
  closePlot,
  setFindQuery,
  focusFind,
  pressFindEnter,
  exportHtml,
})
</script>

<style scoped>
.stats-panel {
  display: flex;
  flex-direction: column;
  padding: 0;
  font-size: var(--type-meta);
  font-family: monospace;
  overflow: hidden;
  flex: 1;
  min-height: 0;
  gap: 0;
}

.stats-scope-row {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  margin: 0;
  padding: var(--sp-2) var(--sp-2h) var(--sp-1h);
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}

.stats-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-2) var(--sp-2h);
}

/* ---- Investigation-category filter pills ---- */
.stats-cat-filter {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1h);
  padding: var(--sp-2) var(--sp-2h);
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}

.stats-cat-pill {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1h);
  border: 1px solid var(--border);
  background: transparent;
  color: var(--fg-dim);
  font-family: var(--font-ui, inherit);
  font-size: var(--type-micro);
  font-weight: 600;
  letter-spacing: 0.02em;
  padding: var(--sp-1) var(--sp-2);
  border-radius: var(--app-r-pill);
  cursor: pointer;
}
.stats-cat-pill:hover { color: var(--fg); }

.stats-cat-count {
  font-family: var(--font-mono, monospace);
  font-variant-numeric: tabular-nums;
  font-size: var(--type-micro);
  opacity: 0.75;
}

.stats-cat-pill.on.cat-overview { background: var(--badge-overview-bg); color: var(--badge-overview-fg); border-color: var(--badge-overview-border); }
.stats-cat-pill.on.cat-triage   { background: var(--badge-triage-bg);   color: var(--badge-triage-fg);   border-color: var(--badge-triage-border); }
.stats-cat-pill.on.cat-timing   { background: var(--badge-timing-bg);   color: var(--badge-timing-fg);   border-color: var(--badge-timing-border); }
.stats-cat-pill.on.cat-sched    { background: var(--badge-sched-bg);    color: var(--badge-sched-fg);    border-color: var(--badge-sched-border); }
.stats-cat-pill.on.cat-sync     { background: var(--badge-sync-bg);     color: var(--badge-sync-fg);     border-color: var(--badge-sync-border); }
.stats-cat-pill.on.cat-detail   { background: var(--badge-detail-bg);   color: var(--badge-detail-fg);   border-color: var(--badge-detail-border); }

.stats-cat-pill:not(.on) {
  opacity: 0.6;
  text-decoration: line-through;
  text-decoration-thickness: 1px;
}

.stats-cat-clear {
  border: 0;
  background: transparent;
  color: var(--accent);
  font-family: var(--font-ui, inherit);
  font-size: var(--type-micro);
  font-weight: 600;
  cursor: pointer;
  padding: var(--sp-1) var(--sp-1);
}
.stats-cat-clear:hover { text-decoration: underline; }

.stats-scroll-tail {
  flex-shrink: 0;
  pointer-events: none;
  height: 0;
}

.stats-sections-stack {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.stats-scope-top {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.stats-scope-actions {
  display: flex;
  gap: var(--sp-0h);
  margin-left: auto;
  flex-shrink: 0;
  align-items: center;
}

.stats-section-find {
  position: relative;
  flex: 1 1 12rem;
  min-width: 10rem;
  max-width: 22rem;
  margin: 0;
}

.stats-section-find-input {
  width: 100%;
  box-sizing: border-box;
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border, #555);
  border-radius: var(--app-r-sm);
  background: var(--panel-bg, transparent);
  color: var(--fg);
  font-size: var(--type-meta);
  line-height: 1.3;
}

.stats-section-find-input:focus {
  outline: none;
  border-color: var(--accent, #5B9BD5);
}

.stats-section-find-menu {
  position: absolute;
  top: calc(100% + 2px);
  left: 0;
  z-index: 40;
  min-width: 100%;
  max-width: 18rem;
  max-height: 14rem;
  overflow: auto;
  margin: 0;
  padding: var(--sp-0h) 0;
  list-style: none;
  background: var(--panel-bg, #1e1e1e);
  border: 1px solid var(--border, #555);
  border-radius: var(--app-r-sm);
  box-shadow: 0 4px 12px rgba(0, 0, 0, 0.25);
}

.stats-section-find-item {
  padding: var(--sp-1) var(--sp-2);
  font-size: var(--type-meta);
  color: var(--fg);
  cursor: pointer;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.stats-section-find-item:hover,
.stats-section-find-item.active {
  background: var(--tb-btn-hover, rgba(255, 255, 255, 0.08));
}

.stats-section-find-item.is-category {
  font-weight: 600;
}

.stats-icon-btn {
  appearance: none;
  border: none;
  background: transparent;
  color: var(--fg-dim);
  padding: var(--sp-0h) var(--sp-1);
  border-radius: var(--app-r-md);
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.stats-icon-btn:hover,
.stats-icon-btn:focus-visible {
  background: var(--tb-btn-hover);
  color: var(--fg);
  outline: none;
}

.stats-icon-btn:disabled {
  opacity: 0.35;
  cursor: default;
  color: var(--fg-dim, #9e9e9e);
}

.stats-icon-btn:disabled:hover,
.stats-icon-btn:disabled:focus-visible {
  background: transparent;
  color: var(--fg-dim, #9e9e9e);
}

.stats-scope-check {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  color: var(--fg);
  font-size: var(--type-meta, 11px);
  cursor: pointer;
  user-select: none;
}

.stats-scope-check input:disabled {
  cursor: not-allowed;
  opacity: 0.45;
}

.stats-scope-label {
  color: var(--fg-dim);
  font-size: var(--type-meta, 11px);
  line-height: 1.35;
  word-break: break-word;
}

.stats-scope-filtered {
  display: inline-block;
  margin-left: var(--sp-1h);
  padding: 0 var(--sp-1h);
  border-radius: var(--app-r-pill);
  border: 1px solid var(--accent);
  color: var(--fg);
  font-size: var(--type-meta, 11px);
  line-height: 1.5;
}

.stats-summary {
  display: flex;
  flex-direction: column;
  gap: 1px;
  color: var(--fg-dim);
  font-size: var(--type-meta, 11px);
  line-height: 1.25;
}

.summary-line {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.stats-sep {
  height: 1px;
  background: var(--border);
  margin: var(--sp-1h) 0;
  flex-shrink: 0;
}

.stats-summary .summary-sep {
  margin: var(--sp-1) 0;
}

.stats-section-title {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  font-size: var(--type-meta, 11px);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--fg-dim);
  margin-bottom: var(--sp-1);
}

.stats-section-title.collapsible {
  cursor: pointer;
  user-select: none;
}

.stats-section-title.collapsible:hover {
  color: var(--fg);
}

.chevron {
  flex-shrink: 0;
  transition: transform 0.15s;
  color: var(--fg-dim);
}

.chevron.collapsed {
  transform: rotate(-90deg);
}

/* Desktop parity: malformed-note warning uses the same amber (#D97706). */
.range-hint.irq-latency-rejected {
  color: #D97706;
  opacity: 1;
}

.range-hint {
  color: var(--fg-dim);
  opacity: 0.6;
  font-size: var(--type-meta, 11px);
  font-style: italic;
  white-space: normal;
  overflow-wrap: anywhere;
  word-break: break-word;
  min-width: 0;
}

.migration-summary-strip,
.task-core-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1h);
  margin: 0 0 var(--sp-1h);
  font-size: var(--type-meta);
  color: var(--fg-dim);
}
.migration-summary-text,
.task-core-sel {
  flex: 1 1 180px;
  min-width: 0;
}
.migration-summary-btn {
  cursor: pointer;
  border: 1px solid var(--border);
  background: transparent;
  color: var(--fg);
  border-radius: var(--app-r-md);
  padding: var(--sp-0h) var(--sp-2);
  font-size: var(--type-meta);
}
.migration-summary-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.deadline-settings-hint {
  color: var(--fg-dim);
  font-size: var(--type-meta, 11px);
  font-style: italic;
  line-height: 1.4;
  margin: 0 0 var(--sp-1);
}

.stats-settings-link {
  display: inline;
  margin: 0;
  padding: 0;
  border: none;
  background: none;
  color: #5B9BD5;
  font: inherit;
  font-style: italic;
  font-size: var(--type-meta, 11px);
  cursor: pointer;
  text-decoration: underline;
  text-underline-offset: 2px;
}
.stats-settings-link:hover {
  color: #88AAFF;
}

.priority-hint {
  margin: 0 0 var(--sp-1h);
  line-height: 1.35;
}

.priority-hint code {
  font-size: var(--type-meta, 11px);
}

.priority-pattern {
  font-size: var(--type-meta, 11px);
  color: var(--fg-dim);
}

.priority-pattern.inversion {
  color: #e74c3c;
  font-weight: 600;
}

.priority-inversion-row .priority-pattern.inversion {
  color: #e74c3c;
}

.sync-status-ok { color: #5FCF6F; }
.sync-status-warning { color: #F39C12; font-weight: 600; }
.sync-status-error { color: #E74C3C; font-weight: 600; }

.health-ok { color: #3cb371; font-weight: 600; }
.health-warn { color: #e0a020; font-weight: 600; }
.health-fail { color: #e07070; font-weight: 600; }
.health-mark { text-align: center; cursor: pointer; }
.stats-table td.sev-error {
  color: #E85D5D;
}
.sync-issue-row td { color: #E8C84A; }
.sync-issues-wrap { margin-top: var(--sp-1h); }
.sync-issues-table td.sync-status-error,
.sync-issues-table td.sync-status-warning { font-weight: 600; }

.health-banner-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1h);
  padding: var(--sp-1) 0 var(--sp-0h);
}
.health-banner-row .health-banner {
  flex: 1 1 auto;
  min-width: 0;
  padding: 0;
}
.health-banner {
  font-size: var(--type-meta);
  padding: var(--sp-1) 0 var(--sp-0h);
  font-weight: 500;
}
.health-banner.health-good { color: #5FCF6F; }
.health-banner.health-warning { color: #E8C84A; }
.health-banner.health-critical { color: #E85D5D; }
.health-banner.health-unknown { color: var(--fg-dim); }

.tick-mode-badge {
  display: inline-block;
  font-size: var(--type-meta, 11px);
  font-weight: 700;
  padding: 1px var(--sp-1);
  border-radius: var(--app-r-xs);
  cursor: help;
  letter-spacing: 0.03em;
}
.tick-mode-tick {
  background: color-mix(in srgb, #64B5F6 18%, transparent);
  color: #64B5F6;
  border: 1px solid color-mix(in srgb, #64B5F6 40%, transparent);
}
.tick-mode-tickless {
  background: color-mix(in srgb, #FFB74D 18%, transparent);
  color: #FFB74D;
  border: 1px solid color-mix(in srgb, #FFB74D 40%, transparent);
}
.tick-dist-hint {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1);
}
.tick-dist-btn {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1h);
  background: var(--tick-dist-bg);
  border: 1px solid var(--tick-dist-border);
  border-radius: var(--app-r-md);
  color: var(--tick-dist-fg);
  cursor: pointer;
  font-size: var(--type-meta);
  font-weight: 600;
  padding: var(--sp-1) var(--sp-2);
  flex-shrink: 0;
}
.tick-dist-icon {
  color: var(--tick-dist-icon);
  flex-shrink: 0;
}
.tick-dist-btn:hover,
.tick-dist-btn:focus-visible {
  background: color-mix(in srgb, var(--tick-dist-icon) 22%, transparent);
  border-color: var(--tick-dist-icon);
  color: var(--tick-dist-fg);
  outline: none;
}
.tick-dist-btn:hover .tick-dist-icon,
.tick-dist-btn:focus-visible .tick-dist-icon {
  color: var(--tick-dist-icon);
}

.stats-util-scroll {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  flex-shrink: 0;
  width: 100%;
  box-sizing: border-box;
}

.core-stat-row,
.task-stat-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  height: 16px;
  min-height: 16px;
  max-height: 16px;
  margin-bottom: 0;
  flex-shrink: 0;
}

.core-name {
  color: var(--fg-dim);
  flex: 0 0 128px;
  width: 128px;
  min-width: 48px;
  max-width: 128px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.task-stat-name {
  color: var(--fg);
  flex: 0 0 128px;
  width: 128px;
  min-width: 48px;
  max-width: 128px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.task-link {
  appearance: none;
  background: transparent;
  border: none;
  cursor: pointer;
  font: inherit;
  padding: 0;
  text-align: left;
}

.task-link:hover,
.task-link:focus-visible {
  color: var(--accent);
  outline: none;
}

.prog-bar {
  flex: 1 1 0;
  height: 8px;
  border-radius: var(--app-r-sm);
  background: var(--border);
  overflow: hidden;
  min-width: 24px;
}

.prog-fill {
  height: 100%;
  background: #5FCF6F;
  border-radius: var(--app-r-sm);
  transition: width 0.2s;
}

.prog-fill.task-fill {
  background: #5B9BD5;
}

.core-pct {
  color: #77BB77;
  min-width: 40px;
  text-align: left;
  flex-shrink: 0;
}

.task-stat-pct {
  color: #6AAADD;
  min-width: 40px;
  text-align: left;
  flex-shrink: 0;
}

.stats-table-block {
  display: flex;
  flex-direction: column;
}

.stats-table-wrap {
  border: 1px solid var(--border);
  border-radius: var(--app-r-md);
  overflow: auto;
}

.stats-section-resizer {
  height: 6px;
  flex-shrink: 0;
  cursor: row-resize;
  position: relative;
  margin-top: var(--sp-0h);
}

.stats-section-resizer::before {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  top: 2px;
  height: 2px;
  background: transparent;
  transition: background 0.12s ease;
}

.stats-section-resizer:hover::before {
  background: color-mix(in srgb, var(--accent) 50%, var(--border));
}

.stats-table-migration {
  min-width: min(520px, 100%);
}
@media (max-width: 760px) {
  .stats-table-migration {
    min-width: 0;
  }
  .stats-table-preemption {
    min-width: 0;
  }
}

.stats-table-preemption {
  min-width: min(380px, 100%);
}

.stats-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--type-meta, 11px);
}

.stats-table th,
.stats-table td {
  padding: var(--sp-1) var(--sp-1h);
  border-bottom: 1px solid var(--border);
  text-align: right;
  white-space: nowrap;
  line-height: 14px;
  box-sizing: border-box;
}

.stats-table th {
  position: sticky;
  top: 0;
  background: var(--panel-bg);
  color: var(--fg-dim);
  font-weight: 600;
  z-index: 1;
}

.stats-table th.sortable {
  cursor: pointer;
  user-select: none;
}

.stats-table th.sortable:hover {
  color: var(--fg);
}

.stats-table th.sort-asc::after,
.stats-table th.sort-desc::after {
  font-size: 8px;
  opacity: 0.85;
}

.stats-table th.sort-asc::after {
  content: ' ▲';
}

.stats-table th.sort-desc::after {
  content: ' ▼';
}

.stats-table th:first-child,
.stats-table td.task-col {
  text-align: left;
}

.stats-table td.task-col {
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stats-table tr:last-child td {
  border-bottom: none;
}

/* Row hover for every stats table (clickable and read-only). */
.stats-table tbody tr:hover td {
  background: color-mix(in srgb, var(--accent-ui, var(--accent)) 10%, var(--surface, var(--tb-btn-hover)));
}

.stats-table-row.clickable,
.stats-table tbody tr.clickable-row {
  cursor: pointer;
}
.stats-table-row.clickable.selected td {
  background: rgba(52, 152, 219, 0.16);
}

.stats-table-row.clickable:focus-visible td,
.stats-table tbody tr.clickable-row:focus-visible td {
  background: var(--tb-btn-hover);
}

.stats-table-row.clickable:focus-visible,
.stats-table tbody tr.clickable-row:focus-visible {
  outline: 2px solid var(--accent, #4A9EFF);
  outline-offset: -2px;
}

.stats-table td.extreme-col,
.stats-table td.wcet-col {
  color: var(--accent);
  cursor: pointer;
  text-decoration: underline;
  text-decoration-style: dotted;
  text-underline-offset: 2px;
}

.stats-table td.extreme-col:hover,
.stats-table td.wcet-col:hover {
  color: var(--fg);
}

.stats-export-row {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-1h) var(--sp-2h) var(--sp-2);
  border-top: 1px solid var(--border);
  flex-shrink: 0;
}

.stats-export-anon {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1h);
  font-size: var(--type-meta);
  color: var(--fg-dim);
  cursor: pointer;
  user-select: none;
}

.stats-export-anon input {
  margin: 0;
  cursor: pointer;
}

.action-btn {
  flex: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-1h);
  padding: var(--sp-1) var(--sp-2);
  background: transparent;
  border: 1px solid var(--border);
  border-radius: var(--app-r-md);
  color: var(--fg-dim);
  font-size: var(--type-meta);
  cursor: pointer;
}

.action-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.stats-tool-row {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: var(--sp-1h);
  padding: var(--sp-1) 0 var(--sp-2);
}

.stats-tool-btn {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-1h);
  padding: var(--sp-1) var(--sp-2);
  background: transparent;
  border: 1px solid var(--border);
  border-radius: var(--app-r-md);
  color: var(--fg);
  font-size: var(--type-meta);
  white-space: nowrap;
  cursor: pointer;
}

.stats-tool-btn:hover:not(:disabled) {
  background: var(--tb-btn-hover);
  color: var(--fg);
}

.stats-tool-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.action-btn .export-icon {
  flex-shrink: 0;
  opacity: 0.9;
}

.action-btn:hover:not(:disabled) {
  background: var(--tb-btn-hover);
  color: var(--fg);
}

.plot-dialog-overlay {
  position: fixed;
  inset: 0;
  z-index: 500;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.52);
  backdrop-filter: blur(2px);
}

.plot-dialog {
  width: min(900px, calc(100vw - 32px));
  height: min(86vh, 760px);
  max-height: min(86vh, 760px);
  display: flex;
  flex-direction: column;
  background: var(--panel-bg);
  border: 1px solid var(--border);
  border-radius: var(--app-r-xl);
  box-shadow: 0 16px 40px rgba(0, 0, 0, 0.45);
  overflow: hidden;
}

.plot-dialog:focus {
  outline: none;
}

.plot-dialog-header,
.plot-dialog-footer {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
}

.plot-dialog-header {
  justify-content: space-between;
  border-bottom: 1px solid var(--border);
  cursor: grab;
  touch-action: none;
  user-select: none;
}

.plot-dialog-header.is-dragging {
  cursor: grabbing;
}

.plot-dialog-title {
  font-size: var(--type-xl);
  font-weight: 700;
  color: var(--fg);
}

.plot-dialog-title:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: 3px;
}

.plot-close-btn {
  border: 1px solid var(--border);
  background: transparent;
  color: var(--fg);
  border-radius: var(--app-r-md);
  padding: var(--sp-1h) var(--sp-2h);
  cursor: pointer;
}

.plot-close-btn:hover {
  background: var(--tb-btn-hover);
}

.plot-tab-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  padding: 0 var(--sp-4) var(--sp-2h);
  border-bottom: 1px solid var(--border);
}

.plot-tab-btn {
  border: 1px solid var(--border);
  border-bottom: 2px solid var(--border);
  background: transparent;
  color: var(--fg);
  border-radius: var(--app-r-md);
  padding: var(--sp-1) var(--sp-3) var(--sp-1);
  font-size: var(--type-body);
  font-weight: 600;
  cursor: pointer;
}

.plot-tab-btn:hover:not(.active) {
  background: var(--tb-btn-hover);
}

.plot-tab-btn.active {
  background: var(--accent, #1976d2);
  border-color: var(--accent, #1976d2);
  border-bottom-color: #0d47a1;
  color: #fff;
}

.plot-scope-banner {
  display: flex;
  align-items: center;
  gap: var(--sp-2h);
  padding: var(--sp-2h) var(--sp-4);
  font-size: var(--type-meta);
  line-height: 1.35;
}

.plot-scope-cursor {
  background: color-mix(in srgb, #ff9800 18%, var(--panel-bg));
  border-bottom: 1px solid color-mix(in srgb, #ff9800 45%, var(--border));
  border-left: 4px solid #ff9800;
}

.plot-scope-full {
  background: color-mix(in srgb, var(--fg-dim) 10%, var(--panel-bg));
  border-bottom: 1px solid var(--border);
  border-left: 4px solid var(--fg-dim);
}

.plot-scope-badge {
  flex-shrink: 0;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  font-size: var(--type-meta, 11px);
  padding: var(--sp-1) var(--sp-2);
  border-radius: var(--app-r-sm);
}

.plot-scope-cursor .plot-scope-badge {
  background: #ff9800;
  color: #1a1200;
}

.plot-scope-full .plot-scope-badge {
  background: var(--border);
  color: var(--fg);
}

.plot-scope-detail {
  color: var(--fg);
}

.plot-scope-full .plot-scope-detail {
  color: var(--fg-dim);
}

.plot-dialog-body {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2h);
  padding: var(--sp-3) var(--sp-4);
  overflow: auto;
}

.plot-card {
  border: 1px solid var(--border);
  border-radius: var(--app-r-lg);
  background: color-mix(in srgb, var(--panel-bg) 70%, var(--bg));
  overflow: hidden;
}

.plot-card-scatter {
  flex: 1 1 42%;
  min-height: 160px;
}

.plot-card-histogram {
  flex: 1 1 38%;
  min-height: 180px;
}

.plot-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 160px;
  padding: var(--sp-5) var(--sp-4);
  color: var(--fg-dim);
  font-size: var(--type-body);
  font-style: italic;
  text-align: center;
}

.plot-card-histogram .plot-empty {
  min-height: 120px;
}

.plot-histogram-toolbar {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  flex-wrap: wrap;
  padding: var(--sp-1h) var(--sp-2) var(--sp-1);
}

.plot-scale-label {
  display: inline-flex;
  flex: 0 0 auto;
  white-space: nowrap;
  align-items: center;
  gap: var(--sp-1h);
  font-size: var(--type-meta);
  color: var(--fg-dim);
}

.plot-scale-select {
  font-size: var(--type-meta);
  font-family: inherit;
  color: var(--fg);
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--app-r-sm);
  padding: var(--sp-0h) var(--sp-1h);
}

/* One line: the chart keeps its place while its caption changes. */
.plot-histogram-caption {
  flex: 1 1 0;
  min-width: 240px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--type-meta, 11px);
  color: var(--fg-dim);
}

.plot-card-scatter {
  --plot-cross: #ffa03c;
}

.plot-svg {
  display: block;
  width: 100%;
  height: auto;
  font-size: var(--type-meta);
  cursor: crosshair;
}

.plot-svg.is-zoomed {
  cursor: grab;
  touch-action: pan-y;
  user-select: none;
}

.plot-card-scatter .plot-svg.is-zoomed {
  cursor: crosshair;
}

.plot-card .plot-svg.is-dragging,
.distrib-hist .plot-svg.is-dragging {
  cursor: grabbing;
}

.plot-crosshair-line {
  stroke-width: 1;
  pointer-events: none;
}

.plot-crosshair-ring {
  fill: none;
  stroke: var(--plot-cross);
  stroke-width: 1.5;
  pointer-events: none;
}

.plot-crosshair-tip-bg {
  /* Semi-transparent so the chart underneath blends through, matching the desktop app's alpha-blended tooltip. */
  fill: var(--panel-bg);
  fill-opacity: 0.9;
  stroke: var(--border);
  stroke-width: 1;
}

.plot-crosshair-tip-text {
  font-size: var(--type-meta);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  fill: var(--fg);
}

.plot-crosshair-tip-sub {
  font-size: var(--type-meta, 11px);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  fill: var(--fg-dim);
}

.plot-point:hover {
  filter: brightness(1.18);
}

.plot-axis-text,
.plot-ref-text {
  font-size: var(--type-meta);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

.plot-dialog-footer {
  justify-content: flex-end;
  border-top: 1px solid var(--border);
}

.plot-footer-spacer {
  flex: 1;
}

.distrib-toolbar {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: var(--sp-1);
  padding: var(--sp-1) 0 var(--sp-2);
}

.distrib-selectors {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: var(--sp-1h);
  min-width: 0;
}

.distrib-selectors label {
  display: flex;
  align-items: center;
  gap: var(--sp-1h);
  font-size: var(--type-body);
  flex: 1 1 0;
  min-width: 0;
}

.distrib-selectors label > :deep(.dom-select) {
  flex: 1 1 auto;
  min-width: 72px;
}

.distrib-actions {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: var(--sp-1h);
}

.distrib-actions .stats-tool-btn {
  flex: 0 0 auto;
  white-space: nowrap;
}

.distrib-hist {
  min-height: 200px;
  margin-top: var(--sp-1);
}

.distrib-hist-svg {
  display: block;
  width: 100%;
}

.spark-col {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  letter-spacing: -0.05em;
  white-space: nowrap;
}

.stats-stale-banner {
  padding: var(--sp-1h) var(--sp-2h);
  font-size: var(--type-meta);
  color: #e6a23c;
  background: rgba(230, 162, 60, 0.12);
  border-bottom: 1px solid rgba(230, 162, 60, 0.35);
}

.stats-guide-btn {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  font-size: var(--type-meta);
  padding: var(--sp-0h) var(--sp-2);
  border-radius: var(--app-r-md);
  border: 1px solid var(--border, #3a4658);
  background: transparent;
  color: var(--text-muted, #9aabb8);
  cursor: pointer;
  white-space: nowrap;
}
.stats-guide-btn.open,
.stats-guide-btn:hover {
  color: var(--accent, #5b9bd5);
  border-color: var(--accent, #2a6fb2);
}
.stats-guide-caret {
  font-size: var(--type-micro);
  opacity: 0.8;
}

.stats-symptom-dropdown {
  padding: var(--sp-2);
  border-bottom: 1px solid var(--border, #3a4658);
  background: var(--panel-alt, rgba(0, 0, 0, 0.08));
}

.stats-symptom-rec {
  margin: 0 0 var(--sp-2);
  font-size: var(--type-meta);
  opacity: 0.9;
}

.stats-symptom-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  gap: var(--sp-2);
}

.stats-symptom-card {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  text-align: left;
  padding: var(--sp-2);
  border-radius: var(--app-r-md);
  border: 1px solid var(--border, #3a4658);
  background: var(--panel, transparent);
  font-size: var(--type-meta);
  cursor: pointer;
  color: inherit;
}
.stats-symptom-card:hover:not(:disabled) {
  border-color: var(--accent, #2a6fb2);
}
.stats-symptom-card:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.stats-symptom-card span {
  opacity: 0.75;
  font-size: var(--type-micro);
}

@media (max-width: 720px) {
  .plot-dialog {
    width: calc(100vw - 16px);
    max-height: calc(100vh - 16px);
  }

  .plot-dialog-header,
  .plot-dialog-footer,
  .plot-dialog-body {
    padding: var(--sp-2h);
  }
}
</style>

<style scoped>
.plot-card-scatter, .plot-card-histogram { display: flex; flex-direction: column; }
.plot-card-scatter .plot-svg, .plot-card-histogram .plot-svg { flex: 1 1 0; min-height: 0; height: 100%; }
.distrib-hist .distrib-hist-svg { flex: 0 0 200px; }
.plot-scale-select.dom-select { padding: 0; border: 0; background: transparent; }
</style>
