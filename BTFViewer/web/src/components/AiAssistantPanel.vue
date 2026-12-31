<template>
  <div class="ai-panel">
    <div class="ai-header">
      <span class="ai-title">AI Assistant</span>
      <button
        type="button"
        class="ai-auth-chip"
        :title="'Open Settings → AI to sign in or change the API key'"
        @click="emit('openSettings')"
      >
        {{ authChipLabel }}
      </button>
      <button
        type="button"
        class="ai-auth-chip"
        data-testid="ai-privacy-chip"
        :title="privacyChipTitle"
        @click="emit('openSettings')"
      >
        {{ privacyChipLabel }}
      </button>
      <button
        type="button"
        class="ai-auth-chip"
        data-testid="ai-mode-chip"
        :title="`Context mode: ${contextRowSummary.mode} — change in Settings → AI`"
        @click="emit('openSettings')"
      >
        {{ contextRowSummary.mode }}
      </button>
    </div>
    <div
      class="ai-toolbar"
      role="toolbar"
      aria-label="AI panel actions"
      data-testid="ai-toolbar"
    >
      <button
        type="button"
        class="ai-toolbar-btn"
        data-testid="ai-language-btn"
        :title="`Reply language: ${responseLanguage || 'English'}. Preferred language for assistant replies`"
        @click="langOpen = true"
      >
        Language…
        <span class="ai-toolbar-lang">{{ responseLanguage || 'English' }}</span>
      </button>
      <button
        type="button"
        class="ai-toolbar-btn"
        data-testid="ai-settings-btn"
        title="Configure the AI preset, endpoint, and model"
        @click="emit('openSettings')"
      >
        Settings…
      </button>
      <button
        type="button"
        class="ai-toolbar-btn"
        data-testid="ai-clear-btn"
        title="Clear replies, usage cost, and current investigation issues"
        @click="clear()"
      >
        Clear
      </button>
    </div>

    <div
      v-if="notebookCollab && notebookCollab.header"
      class="ai-nb-collab"
      data-testid="ai-notebook-collab"
    >
      <div class="ai-nb-collab-row">
        <span class="ai-nb-collab-kicker">Collaborating on</span>
        <span class="ai-nb-collab-title">{{ notebookCollab.header.investigation_title }}</span>
        <button
          type="button"
          class="ai-nb-collab-x"
          title="Stop sending Notebook context with new questions"
          aria-label="Stop collaborating"
          @click="emit('clear-notebook-collab')"
        >
          ✕
        </button>
      </div>
      <div class="ai-nb-collab-chips">
        <span class="ai-nb-chip">{{ notebookCollab.header.status_label }}</span>
        <span
          v-if="notebookCollab.header.trace"
          class="ai-nb-chip"
        >{{ notebookCollab.header.trace }}</span>
        <span class="ai-nb-chip">Scope: {{ notebookCollab.header.scope }}</span>
        <span class="ai-nb-chip">
          {{ notebookCollab.header.evidence_count }} evidence<template
            v-if="notebookCollab.header.selected_count"
          > · {{ notebookCollab.header.selected_count }} selected</template>
        </span>
        <span
          v-if="notebookCollab.header.stale_warning"
          class="ai-nb-chip warn"
        >⚠ {{ notebookCollab.header.stale_warning }}</span>
      </div>
      <button
        v-if="notebookCollab.digest"
        type="button"
        class="ai-nb-collab-disclose"
        :aria-expanded="collabContextOpen"
        @click="collabContextOpen = !collabContextOpen"
      >
        {{ collabContextOpen ? '▾' : '▸' }} What the AI receives
      </button>
      <div
        v-if="collabContextOpen && notebookCollab.digest"
        class="ai-nb-collab-digest ai-md"
        v-html="collabDigestHtml"
      />
    </div>

    <div
      v-if="langOpen"
      class="ai-lang-backdrop"
      @click.self="langOpen = false"
    >
      <div
        class="ai-lang-dialog"
        role="dialog"
        aria-label="AI response language"
      >
        <h3>AI response language</h3>
        <p>Preferred language for assistant replies:</p>
        <DomSelect
          v-model="langDraft"
          class="ai-lang-select"
          :options="languages"
        />
        <div class="ai-lang-actions">
          <button
            type="button"
            class="ai-link-btn"
            @click="langOpen = false"
          >
            Cancel
          </button>
          <button
            type="button"
            class="ai-btn primary"
            @click="applyLanguage"
          >
            OK
          </button>
        </div>
      </div>
    </div>

    <div
      v-if="comparePickOpen"
      class="ai-lang-backdrop"
      @click.self="comparePickOpen = false"
    >
      <div
        class="ai-lang-dialog"
        role="dialog"
        aria-label="Choose traces to compare"
      >
        <h3>Trace Compare</h3>
        <p>Choose two open traces to compare:</p>
        <label class="ai-pick-label">Trace A</label>
        <DomSelect
          v-model="comparePickA"
          class="ai-lang-select"
          :options="compareTabOptions"
        />
        <label class="ai-pick-label">Trace B</label>
        <DomSelect
          v-model="comparePickB"
          class="ai-lang-select"
          :options="compareTabOptions"
        />
        <p
          v-if="comparePickSame"
          class="ai-pick-error"
        >
          Choose two different traces.
        </p>
        <div class="ai-lang-actions">
          <button
            type="button"
            class="ai-link-btn"
            @click="comparePickOpen = false"
          >
            Cancel
          </button>
          <button
            type="button"
            class="ai-btn primary"
            :disabled="!comparePickReady"
            @click="confirmComparePick"
          >
            Compare
          </button>
        </div>
      </div>
    </div>

    <div
      v-if="mermaidZoom"
      v-backdrop-close="closeMermaidZoom"
      class="ai-mermaid-overlay"
      role="dialog"
      aria-label="Diagram"
    >
      <div class="ai-mermaid-zoom-dialog">
        <div class="ai-mermaid-zoom-head">
          <span>Scroll to zoom. Click a task/core in the figure or a name below.</span>
          <button
            type="button"
            class="ai-link-btn"
            @click="closeMermaidZoom"
          >
            Close
          </button>
        </div>
        <div
          class="ai-mermaid-zoom-body"
          :style="{ '--mm-scale': mermaidZoom.scale }"
          @click="onMsgClick"
          @wheel.prevent="onMermaidZoomWheel"
          v-html="mermaidZoom.html"
        />
        <p
          v-if="mermaidZoom.links"
          class="ai-mermaid-zoom-links"
          @click="onMsgClick"
          v-html="mermaidZoom.links"
        />
      </div>
    </div>

    <div class="ai-split">
      <div class="ai-split-top">
        <div
          class="ai-guide"
        >
          <!-- The AI guided stages are an internal prompt-orchestration
           detail (`guideStage`), not a user-facing workflow. The stage
           stepper rail is not shown; the Investigation Notebook is the
           only visible persistent-investigation model. -->
          <div
            v-if="guideStage === 'idle' && !messages.length"
            class="ai-start-inv"
          >
            <button
              type="button"
              class="ai-btn primary"
              :disabled="busy || !aiEnabled"
              title="Triage findings, scope the top issue, gather evidence, and verify the cause"
              @click="startInvestigation"
            >
              Start Investigation
            </button>
          </div>
          <div
            v-else-if="issueCardText"
            class="ai-issue-card"
          >
            {{ issueCardText }}
          </div>
          <div
            v-if="guideStage === 'investigate' || guideStage === 'verify'"
            class="ai-verify-hint"
          >
            {{ verifyHint }}
          </div>
          <div
            v-if="estimateBanner"
            class="ai-estimate-banner"
          >
            {{ estimateBannerText }}
          </div>
        </div>
        <div
          ref="logRef"
          class="ai-log"
          @contextmenu.prevent="onLogContextMenu"
        >
          <div
            v-if="!messages.length"
            class="ai-empty"
          >
            <div class="ai-intent-context">
              <div><strong>Trace:</strong> {{ intentContext.trace }}</div>
              <div><strong>Scope:</strong> {{ intentContext.scope }}</div>
              <div><strong>Filters:</strong> {{ intentContext.filters }}</div>
            </div>
            <div class="ai-intent-prompt">
              {{ emptyStateMessage('noAi') }}
            </div>
            <div
              v-for="group in intentTemplateGroups"
              :key="group.label"
              class="ai-intent-group"
            >
              <div class="ai-intent-group-label">
                {{ group.label }}
              </div>
              <div class="ai-intent-chips">
                <button
                  v-for="t in group.templates"
                  :key="t.id"
                  type="button"
                  class="ai-chip"
                  :disabled="busy || !aiEnabled || templateDisabled(t)"
                  :title="templateTitle(t)"
                  @click="onTemplate(t)"
                >
                  {{ t.label }}
                </button>
              </div>
            </div>
            <span
              class="ai-empty-hint"
              title="Replies use the current Analysis Findings for the Statistics scope (limit to C1–Cn by setting timeline cursors). Configure the endpoint in Settings → AI."
            >
              Replies use the current Analysis Findings. Set the endpoint in Settings → AI.
            </span>
          </div>
          <template
            v-for="(m, i) in messages"
            :key="i"
          >
            <div
              v-if="!queryHidden(i)"
              class="ai-msg"
              :class="m.role"
            >
              <div
                v-if="m.role === 'evidence'"
                class="ai-msg evidence ai-ev-panel"
              >
                <div class="ai-ev-panel-head">
                  <div class="ai-msg-role">
                    {{ aiRoleLabel(m.role, responseLanguage) }}
                  </div>
                  <button
                    type="button"
                    class="ai-ev-panel-toggle"
                    :title="evidenceSubfoldsExpanded ? evidenceCollapseAllLabel : evidenceExpandAllLabel"
                    :aria-label="evidenceSubfoldsExpanded ? evidenceCollapseAllLabel : evidenceExpandAllLabel"
                    :aria-expanded="evidenceSubfoldsExpanded"
                    @click="toggleEvidenceSubfolds"
                  >
                    {{ evidenceSubfoldsExpanded ? '⊟' : '⊞' }}
                  </button>
                </div>
                <div
                  class="ai-msg-body markdown ai-ev-panel-body"
                  @click="onMsgClick"
                  v-html="formatMessage(m.role, m.content)"
                />
              </div>
              <template v-else>
                <div class="ai-msg-role">
                  {{ aiRoleLabel(m.role, responseLanguage) }}
                </div>
                <!-- One clean block per query — status line + collapsed
               Tool usage summary, right before the final answer. -->
                <template v-if="queryMeta(i)">
                  <div class="ai-analysis-line">
                    ✨ {{ analysisStatusText(queryMeta(i).elapsedS) }}
                  </div>
                  <div
                    v-if="queryMeta(i).tools.length"
                    class="ai-tool-card ai-tool-usage"
                  >
                    <details class="ai-tool-fold">
                      <summary>{{ toolUsageSummary(queryMeta(i)) }}</summary>
                      <div
                        v-for="g in toolUsageGroups(queryMeta(i))"
                        :key="g.name"
                        class="ai-tool-detail"
                      >
                        <p>
                          {{ g.name }} ×{{ g.count }}<span
                            v-if="g.failed"
                            class="ai-tool-st"
                          > ({{ g.failed }} {{ failedWord }})</span>
                        </p>
                        <p
                          v-if="g.brief"
                          class="ai-tool-usage-brief"
                        >
                          {{ g.brief }}
                        </p>
                      </div>
                    </details>
                    <button
                      v-if="undoableBatchId && queryMeta(i).batchIds.includes(undoableBatchId)"
                      type="button"
                      class="ai-link-btn"
                      @click="undoLastAnswer"
                    >
                      Undo
                    </button>
                  </div>
                </template>
                <div
                  class="ai-msg-body"
                  :class="{ markdown: m.role === 'assistant' }"
                  @click="onMsgClick"
                  v-html="formatMessage(m.role, m.content)"
                />
              </template>
              <button
                v-if="m.role === 'assistant' && m.requestContext"
                type="button"
                class="ai-link-btn ai-view-context"
                @click="showRequestContext(m)"
              >
                {{ REQUEST_CONTEXT_LINK_LABEL }}
              </button>
              <!-- No per-round tool cards in the chat: GUI actions auto-apply and the
             only tool surface is the one "Tool Usage" block on completion
             (queryMeta above). Live progress shows in the status bar. -->
            </div>
          </template>
        </div>

        <div
          v-if="investigationPlan"
          class="ai-plan-status"
          :title="planStatusText"
        >
          {{ planStatusText }}
        </div>

        <div class="ai-templates">
          <button
            v-for="t in visibleTemplates"
            :key="t.id"
            type="button"
            class="ai-tpl-btn"
            :class="{
              gray: templateDisabled(t),
              suggested: t.id === suggestedPrimaryId && !templateDisabled(t),
            }"
            :title="templateTitle(t)"
            :disabled="busy || !aiEnabled || templateDisabled(t)"
            @click="onTemplate(t)"
          >
            {{ t.label }}
          </button>
          <div class="ai-more-wrap">
            <button
              ref="moreBtnEl"
              type="button"
              class="ai-tpl-btn"
              title="Uses Analysis Findings for the current Statistics scope. Configure the endpoint in Settings → AI."
              @click="toggleMore"
            >
              More…
            </button>
          </div>
        </div>
        <p
          v-if="inlinePrerequisite"
          class="ai-tpl-prereq"
        >
          {{ inlinePrerequisite }}
        </p>
        <Teleport :to="panelDocument.body">
          <div
            v-if="moreOpen"
            ref="moreMenuEl"
            class="ai-more-menu ai-more-menu-wide"
            :style="moreMenuStyle"
          >
            <div
              v-for="group in templateMenuGroups"
              :key="group.label"
              class="ai-more-col"
            >
              <div class="ai-more-heading">
                {{ group.label }}
              </div>
              <button
                v-for="t in group.items"
                :key="t.id"
                type="button"
                class="ai-more-item"
                :class="{ gray: templateDisabled(t) }"
                :title="templateTitle(t)"
                :disabled="busy || !aiEnabled || templateDisabled(t)"
                @click="onTemplate(t); moreOpen = false"
              >
                {{ t.label }}
              </button>
            </div>
            <div class="ai-more-col">
              <div class="ai-more-heading">
                Investigations
              </div>
              <button
                v-for="tpl in investigationTemplates"
                :key="tpl.id"
                type="button"
                class="ai-more-item"
                :title="investigationTemplatePrompt(tpl)"
                :disabled="busy || !aiEnabled"
                @click="onInvestigationTemplate(tpl); moreOpen = false"
              >
                {{ tpl.label }}
              </button>
              <button
                type="button"
                class="ai-more-item"
                title="Save the current investigation steps as a reusable template"
                :disabled="busy"
                @click="onSaveInvestigationTemplate(); moreOpen = false"
              >
                Save as template…
              </button>
              <div class="ai-more-heading">
                Knowledge
              </div>
              <button
                type="button"
                class="ai-more-item"
                title="Store this finding as local historical knowledge"
                :disabled="busy"
                @click="onSaveUserKnowledge(); moreOpen = false"
              >
                Save current finding…
              </button>
            </div>
          </div>
        </Teleport>

        <div
          v-if="toolBarFallback"
          class="ai-tool-bar"
        >
          <button
            type="button"
            class="ai-link-btn"
            @click="undoLastAnswer"
          >
            Undo last actions
          </button>
        </div>
      </div>

      <div
        class="ai-split-handle"
        title="Drag to resize the input box"
        @mousedown.prevent="onSplitPointerDown"
      />

      <div
        class="ai-split-bottom"
        :style="{ height: `${splitBottom}px` }"
      >
        <div class="ai-composer">
          <textarea
            v-model="draft"
            class="ai-input"
            rows="3"
            placeholder="Ask about this trace… (Enter to send, Shift+Enter for a new line)"
            :disabled="busy || !aiEnabled"
            @keydown.enter.exact.prevent="onDraftEnter"
          />
          <div class="ai-composer-icons">
            <button
              type="button"
              class="ai-icon-btn primary"
              :title="busy ? 'Stop the current query' : 'Send the question (Enter; Shift+Enter for a new line)'"
              :aria-label="busy ? 'Stop' : 'Send'"
              :disabled="!busy && (!aiEnabled || !draft.trim())"
              @click="onComposerAction"
            >
              <svg
                v-if="busy"
                viewBox="0 0 16 16"
                width="14"
                height="14"
                fill="currentColor"
                aria-hidden="true"
              >
                <path d="M5 5h6v6H5z" />
              </svg>
              <svg
                v-else
                viewBox="0 0 16 16"
                width="14"
                height="14"
                fill="currentColor"
                aria-hidden="true"
              >
                <path
                  fill-rule="evenodd"
                  d="M8 2.5l4.5 5H9.25v6.5h-2.5V7.5H3.5L8 2.5z"
                />
              </svg>
            </button>
          </div>
        </div>
      </div>
    </div>

    <div
      v-if="logMenu.visible"
      ref="logMenuEl"
      class="ai-ctx-menu"
      :style="{ left: `${logMenu.x}px`, top: `${logMenu.y}px` }"
      @mousedown.stop
    >
      <button
        type="button"
        class="ai-ctx-item"
        :disabled="!logMenu.canAskAi || busy || !aiEnabled"
        @click="askSelection"
      >
        {{ askAiSelectionMenuLabel(logMenu.selectedText) }}
      </button>
      <div class="ai-ctx-sep" />
      <button
        type="button"
        class="ai-ctx-item"
        :disabled="!logMenu.hasSelection"
        @click="copySelection"
      >
        Copy
      </button>
      <button
        type="button"
        class="ai-ctx-item"
        :disabled="!messages.length"
        @click="copyConversation"
      >
        Copy conversation
      </button>
      <div class="ai-ctx-sep" />
      <button
        type="button"
        class="ai-ctx-item"
        :disabled="!messages.length"
        @click="saveConversationAs('md')"
      >
        Save As Markdown…
      </button>
      <button
        type="button"
        class="ai-ctx-item"
        :disabled="!messages.length"
        @click="saveConversationAs('txt')"
      >
        Save As Text…
      </button>
      <button
        type="button"
        class="ai-ctx-item"
        :disabled="!messages.length"
        @click="saveConversationAs('html')"
      >
        Save As HTML…
      </button>
      <div class="ai-ctx-sep" />
      <button
        type="button"
        class="ai-ctx-item"
        @click="langOpen = true; logMenu.visible = false"
      >
        Language…
      </button>
      <button
        type="button"
        class="ai-ctx-item"
        @click="clear(); logMenu.visible = false"
      >
        Clear
      </button>
    </div>

    <div class="ai-status-row">
      <div
        class="ai-status"
        :class="{ error: !!error }"
        :title="statusText"
      >
        {{ statusCueText(statusText, error ? 'error' : 'info') }}
      </div>
      <div
        class="ai-usage-bar"
        :title="usageTip"
      >
        {{ usageText }}
      </div>
    </div>
    <div
      v-if="showAuthCta"
      class="ai-auth-cta"
    >
      <button
        v-if="showSignInCta"
        type="button"
        class="ai-link-btn"
        @click="onSignInCta"
      >
        {{ signInLabel }}
      </button>
      <button
        type="button"
        class="ai-link-btn"
        @click="emit('openSettings')"
      >
        Settings…
      </button>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, reactive, ref, watch } from 'vue'
import DomSelect from './DomSelect.vue'
import { fitMenuPosition } from '../utils/domSelect.js'
import { emptyStateMessage } from '../utils/emptyState.js'
import { statusCueText } from '../utils/uiTheme.js'
import {
  AI_COMPARE_TEMPLATE_ID,
  AI_RESPONSE_LANGUAGES,
  AI_SMP_ONLY_TEMPLATE_IDS,
  AI_START_INVESTIGATION_ID,
  AI_TEMPLATE_MENU_GROUPS,
  AI_TEMPLATE_INTENT_GROUPS,
  AI_TEMPLATE_QUESTIONS,
  recordAiTemplateUse,
  visibleAiTemplates,
  suggestPrimaryAiTemplate,
  DEFAULT_AI_PRESET,
  DEFAULT_AI_RESPONSE_LANGUAGE,
  aiAuthStatus,
  aiChatCompletion,
  aiPresetInfo,
  aiPresetSignInLabel,
  aiPresetSignInUrl,
  buildAiSystemPrompt,
  buildAiUserMessage,
  compareSectionPrompt,
  cursorRegionBounds,
  extractJumpTimes,
  isLocalAiHost,
  normalizeAiContext,
  resolveAiSettings,
} from '../utils/aiClient.js'
import {
  AI_TOOL_ANALYZE_TRACES,
  AI_TOOL_COMPARE_PERFORMANCE,
  AI_TOOL_EXPORT_INVESTIGATION,
  AI_TOOL_TRIGGER_COMPARE,
  aiViewerToolsForMode,
  buildAiReportCsv,
  buildAiReportHtml,
  canonicalAssistantToolMessage,
  filterEntriesForAiReport,
  isEmptyAssistantMessageError,
  isExportTool,
  maxToolRounds,
  parseBtfHighlightHref,
  parseBtfJumpHref,
  parseBtfRangeHref,
  parseBtfStatsHref,
  toolResultMessage,
  toolMutatesGui,
  validateToolCall,
  canonicalToolName,
  looksLikeNextstepPseudoTool,
  AI_VIEWER_TOOL_NAMES,
} from '../utils/aiTools.js'
import { isTraceQueryTool } from '../utils/aiToolUsage.js'
import {
  appliedGuiTools,
  formatAnalysisStatus,
  formatToolUsageSummaryLine,
  lastAnswerBatchIds,
  toolUsageFromChatTools,
  planQueryBlocks,
} from '../utils/aiResponseFlow.js'
import {
  INVESTIGATION_MODE_LABELS,
  accumulateCost,
  buildValidationCatalog,
  builtinInvestigationTemplates,
  chatUsageFromResponse,
  anonymizeChatMessages,
  applyCloudPrivacy,
  restoreTaskNames,
  applyExperimentToHypotheses,
  classifyTracePrivacy,
  compareHypotheses,
  dumpUserHistoricalKnowledge,
  dumpUserInvestigationTemplates,
  emptyCostMeter,
  formatContextUsageStatus,
  formatCostMeter,
  clampAiSplitBottom,
  compactChatHistory,
  compactFindingsText,
  focusTitlesFromSummary,
  compactToolResultPayload,
  aiContextLimits,
  aiContextModeLabel,
  investigationContextSummary,
  normalizeAiContextMode,
  formatConfidenceEvolution,
  formatPrivacyChip,
  formatRequestContextText,
  REQUEST_CONTEXT_LINK_LABEL,
  REQUEST_CONTEXT_MISSING_NOTE,
  historicalKnowledgeForFinding,
  savedKnowledgeForResult,
  withoutSavedKnowledge,
  investigationModePlan,
  interpretInvestigationQuery,
  investigationModePrompt,
  interpretedRunPrompt,
  investigationTemplatePrompt,
  shouldConfirmInterpretedQuery,
  newUserHistoricalEntry,
  addUserInvestigationTemplate,
  parseUserHistoricalKnowledge,
  parseUserInvestigationTemplates,
  toggleInterpretedScope,
  setHypothesisStatus,
  updateCaseFromTool,
  addFindingToCase,
  emptyInvestigationCase,
  validateAiResponse,
  VALIDATE_EXPERIMENT_PROMPT,
  GUIDED_STAGE_LABELS,
  ESTIMATE_BANNER,
  VERIFY_HINT,
  investigationGuideStage,
  investigationIssueCard,
  formatInvestigationIssueCard,
  dumpInvestigationSession,
  parseInvestigationSession,
  investigationSessionHasChat,
  computeNextSteps,
  AI_TOOL_ROUND_LIMIT_PROMPT,
  aiLanguageReminder,
  withAiLanguageReminder,
} from '../utils/aiCase.js'
import {
  buildInvestigationPackage,
  completeInvestigationPlan,
  defaultInvestigationPlan,
  EVIDENCE_PANEL_TOOLS,
  extractEvidencePanelPayload,
  formatEvidencePanelMarkdown,
  formatSnsFallbackReply,
  ensureNextstepLines,
  evidencePanelToggleLabel,
  syncEvidenceSubfolds,
  mergeEvidencePanelPayload,
  refreshEvidencePanelScores,
  refreshEvidencePanelNextSteps,
  formatInvestigationPlanStatus,
  evidencePanelLabels,
  elevateGuideStageForTemplate,
  isAgentTemplate,
  markPlanStepsFromTools,
  parseBtfExpHref,
  parseBtfHypHref,
  parseBtfNextHref,
  parseBtfScopeHref,
  linkifyNextCheckLines,
} from '../utils/aiInvestigation.js'
import {
  aiFileStamp,
  aiRoleLabel,
  formatAiConversationHtml,
  formatAiConversationHtmlBody,
  formatAiConversationMarkdown,
  formatAiConversationText,
  formatAiMessageHtml,
  markdownToSafeHtml,
  askAiSelectionCanAsk,
  askAiSelectionMenuLabel,
} from '../utils/aiMarkdown.js'
import {
  loadAiRecentTemplates,
  loadAiSplitBottom,
  loadAiTemplateUsage,
  loadAiUserHistoricalKnowledge,
  loadAiUserInvestigationTemplates,
  saveAiRecentTemplates,
  saveAiSplitBottom,
  saveAiTemplateUsage,
  saveAiUserHistoricalKnowledge,
  saveAiUserInvestigationTemplates,
} from '../utils/settingsStore.js'
import { templateRefEl } from '../utils/templateRefEl.js'
import { wheelZoomFactor } from '../utils/zoomPresets.js'
import { unlessIme } from '../utils/imeKeys.js'
import { vBackdropClose } from '../utils/backdropClose.js'
import { extractNotebookProposal, NB_PROPOSAL_REPLY_TOKENS } from '../utils/investigationAi.js'

const props = defineProps({
  panelDocument: { type: Object, default: null },
  analysisContext: { type: Object, default: null },
  /** §9 — compact Notebook context shown while collaborating; null otherwise. */
  notebookCollab: { type: Object, default: null },
  showClearFilters: { type: Boolean, default: false },
  onClearFilters: { type: Function, default: null },
  aiEnabled: { type: Boolean, default: true },
  aiPreset: { type: String, default: DEFAULT_AI_PRESET },
  /** { [presetId]: { baseUrl, model, apiKey } } */
  aiPresets: { type: Object, default: () => ({}) },
  responseLanguage: { type: String, default: DEFAULT_AI_RESPONSE_LANGUAGE },
  aiContextMode: { type: String, default: 'balanced' },
  aiRedactTaskNames: { type: Boolean, default: false },
  aiTraceSensitive: { type: Boolean, default: false },
  darkMode: { type: Boolean, default: true },
  /** () => Promise|{ findingsText, span, cores, scope } */
  getContext: { type: Function, required: true },
  /** () => { trace, name } of the tab in front, which is where `executeTools` runs */
  getActiveTrace: { type: Function, default: null },
  /** () => the tasks of all open traces, for redaction */
  getTaskNames: { type: Function, default: null },
  /** () => [{ id, name }, ...] loaded BTF tabs */
  getLoadedTabs: { type: Function, default: null },
  /** (idA, idB) => Promise|{ findingsText, span, cores, scope } */
  buildCompareContext: { type: Function, default: null },
  /** (tools) => result[] */
  executeTools: { type: Function, default: null },
  /** (sameAnswer) => before a batch that changes the window; `sameAnswer`: the
   *  last one belonged to the same answer */
  keepUndo: { type: Function, default: null },
  /** () => put the window back as it was before that answer */
  undoTools: { type: Function, default: null },
  /** () => { file, span, cores, scope, findings, cursors, highlight, view_mode, orientation, annotations } */
  getGuiState: { type: Function, default: null },
})

const emit = defineEmits([
  'openSettings', 'jump', 'range', 'highlight', 'open-stats', 'update:responseLanguage', 'statusMessage',
  'sessionChange', 'clear-notebook-collab', 'notebook-proposal',
])

const templates = AI_TEMPLATE_QUESTIONS
const recentTemplateIds = ref(loadAiRecentTemplates())
const templateUsage = ref(loadAiTemplateUsage())
/** Dynamic chip row: ≤3 applicable ids, ranked recent → most used → defaults. */
const visibleTemplates = computed(() =>
  visibleAiTemplates({
    recent: recentTemplateIds.value,
    usage: templateUsage.value,
    isApplicable: id => !templateDisabled(templates.find(t => t.id === id)),
    promoteId: suggestedPrimaryId.value,
  })
    .map(id => templates.find(t => t.id === id))
    .filter(Boolean),
)
const templateMenuGroups = computed(() =>
  AI_TEMPLATE_MENU_GROUPS.map(g => ({
    label: g.label,
    items: g.ids.map(id => templates.find(t => t.id === id)).filter(Boolean),
  })),
)
const intentTemplateGroups = computed(() =>
  AI_TEMPLATE_INTENT_GROUPS.map(g => ({
    label: g.label,
    templates: g.ids.map(id => templates.find(t => t.id === id)).filter(Boolean),
  })),
)
const intentContext = computed(() => {
  let gui = {}
  let ctx = {}
  try {
    if (typeof props.getGuiState === 'function') gui = props.getGuiState() || {}
  } catch { /* ignore */ }
  try {
    if (typeof props.getContext === 'function') ctx = normalizeAiContext(props.getContext() || {})
  } catch { /* ignore */ }
  const filters = Array.isArray(ctx.filters) ? ctx.filters.filter(Boolean) : []
  return {
    trace: String(gui.file || gui.name || '—'),
    scope: String(ctx.scope || gui.scope || 'Full Trace'),
    filters: filters.length ? filters.join(' · ') : 'None',
  }
})
const userInvestigationTemplates = ref(loadAiUserInvestigationTemplates())
const investigationTemplates = computed(() => [
  ...builtinInvestigationTemplates(),
  ...userInvestigationTemplates.value,
])
function investigationModeLabel(mid) {
  return INVESTIGATION_MODE_LABELS[mid] || mid
}
// A language imported from JSON need not be one of the built-in choices.
const languages = computed(() => {
  const cur = String(props.responseLanguage || '').trim()
  if (!cur || AI_RESPONSE_LANGUAGES.includes(cur)) return AI_RESPONSE_LANGUAGES
  return [...AI_RESPONSE_LANGUAGES, cur]
})
const compareTabOptions = computed(() =>
  loadedTabs.value.map(t => ({ value: t.id, label: t.name })))
const draft = ref('')
const messages = ref([])
/** Snapshot of context sent with the active turn (View request context). */
let lastRequestContext = null
const busy = ref(false)
const error = ref('')
const status = ref('')
const logRef = ref(null)
const langOpen = ref(false)
const collabContextOpen = ref(false)
const collabDigestHtml = computed(() => {
  const md = props.notebookCollab?.digest
  if (!md) return ''
  try {
    return markdownToSafeHtml(md, { inlineSvg: false, zoomable: false, dark: props.darkMode })
  } catch {
    return ''
  }
})
const moreOpen = ref(false)
const moreBtnEl = ref(null)
const moreMenuEl = ref(null)
const moreMenuStyle = ref({})
const langDraft = ref(props.responseLanguage || DEFAULT_AI_RESPONSE_LANGUAGE)
const loadedTabs = ref([])
const logMenu = reactive({
  visible: false, x: 0, y: 0, hasSelection: false, canAskAi: false, selectedText: '',
})
const logMenuEl = ref(null)
const comparePickOpen = ref(false)
const comparePickA = ref(null)
const comparePickB = ref(null)
const pendingComparePrompt = ref('')
const mermaidZoom = ref(null)
let abortCtrl = null
let chatMessages = []
/** Task name -> alias, the same for the whole conversation. */
let taskAliases = {}
let toolRound = 0
let lastAnalysisFindings = []
/** The tasks that the last question was about (Compare: of both traces). */
let askedTasks = []
/** All tasks that the conversation can name, also those of traces closed since. */
let chatTasks = new Set()
/** First and last time of the trace that the last question was about, null for
 *  Compare: another tab may be in front when the answer comes. */
let askedTraceRange = { lo: null, hi: null }
/** The trace in front when the question was asked (a WeakRef: the tab may be
 *  closed meanwhile), its name and its context. */
let askedTrace = null
let askedTraceName = ''
let askedContext = {}
/** What `evidencePayload` was then: anything newer is of this question. */
let evidenceAtQuestion = null
/** Tools that name their traces: these run whatever trace is in front. */
const ANY_TRACE_TOOLS = [AI_TOOL_ANALYZE_TRACES, AI_TOOL_COMPARE_PERFORMANCE, AI_TOOL_TRIGGER_COMPARE]
/** Counts the conversations: a request of an earlier one must not write into this one. */
let conversation = 0
let batchSeq = 0
/** The batches "Undo" takes back: those of the last answer that did something
 *  to the window. */
const undoBatches = ref([])
let activeTemplateId = ''
let skipInterpretOnce = false
const investigationPlan = ref(null)
let evidencePayload = null
let interpretedQuery = null
const evidenceRev = ref(0)
const evidenceSubfoldsExpanded = ref(false)

function bumpEvidence() {
  evidenceRev.value += 1
}

const planStatusText = computed(() =>
  formatInvestigationPlanStatus(investigationPlan.value, props.responseLanguage))

const verifyHint = VERIFY_HINT
const estimateBannerText = ESTIMATE_BANNER
const guideStage = computed(() => {
  void evidenceRev.value
  let cursors
  try {
    const gui = typeof props.getGuiState === 'function' ? (props.getGuiState() || {}) : {}
    cursors = (gui.cursors || []).filter(t => t != null && t !== '').length
  } catch {
    cursors = 0
  }
  return investigationGuideStage(evidencePayload, {
    plan: investigationPlan.value,
    hasCursors: cursors >= 2,
    hasTwoTraces: loadedTabs.value.length >= 2,
  })
})
const issueCardText = computed(() => {
  void evidenceRev.value
  if (guideStage.value === 'idle') return ''
  return formatInvestigationIssueCard(investigationIssueCard(evidencePayload))
})
const estimateBanner = computed(() => {
  void evidenceRev.value
  return guideStage.value === 'experiment'
})
function guidedStageLabel(sid) {
  return GUIDED_STAGE_LABELS[sid] || sid
}

async function startInvestigation() {
  const t = templates.find(x => x.id === AI_START_INVESTIGATION_ID)
  if (t) await onTemplate(t)
}

function syncEvidenceLogEntry(data, language = props.responseLanguage) {
  const text = formatEvidencePanelMarkdown(data, language)
  if (!text) return
  messages.value = messages.value.filter(m => m.role !== 'evidence')
  messages.value.push({ role: 'evidence', content: text })
  evidenceSubfoldsExpanded.value = false
  bumpEvidence()
  scrollLog()
  // Markdown already encodes defaults: one-level folds closed,
  // Investigation details open, nested L2 closed. Do not force-collapse.
}

function toggleEvidenceSubfolds() {
  evidenceSubfoldsExpanded.value = !evidenceSubfoldsExpanded.value
  nextTick(() => syncEvidenceSubfolds(logRef.value, evidenceSubfoldsExpanded.value))
}

/** Another trace is in front now than when the question was asked. */
function askedTraceLeft() {
  if (!askedTrace || !props.getActiveTrace) return false
  const trace = askedTrace.deref()
  return !trace || trace !== props.getActiveTrace()?.trace
}

/** The context of the trace that the question is about. */
function questionContext() {
  return askedTraceLeft() ? askedContext : normalizeAiContext(props.getContext?.() || {})
}

/** The unit of the times in the trace that was asked about. */
function traceTimeUnit() {
  try {
    return questionContext().traceTimeUnit || ''
  } catch {
    return ''
  }
}

function updateEvidenceFromToolResult(name, res) {
  const payload = extractEvidencePanelPayload(name, res)
  if (!payload) return
  const unit = traceTimeUnit()
  if (unit) payload.trace_time_unit = unit
  const prev = evidencePayload || {}
  // Keep timed evidence from earlier tools when planner/verdict tools omit
  // jump:TIME (otherwise Evidence Score collapses to 0%).
  const merged = mergeEvidencePanelPayload(prev, payload) || payload
  const prevCase = prev.investigation_case
  if (prevCase) {
    const caseObj = updateCaseFromTool(prevCase, name, res)
    merged.investigation_case = caseObj
    merged.tool_reasons = caseObj.tool_reasons || []
    merged.tool_usage = caseObj.tool_usage || { calls: [] }
    merged.confidence_evolution = formatConfidenceEvolution(caseObj.confidence_history)
  }
  if (prev.validation && !merged.validation) merged.validation = prev.validation
  if (prev.cost && !merged.cost) merged.cost = prev.cost
  if (merged.interpreted) interpretedQuery = merged.interpreted
  else if (prev.interpreted && !merged.interpreted) merged.interpreted = prev.interpreted
  if (merged.experiment) {
    const hyps = merged.hypotheses_managed || merged.hypotheses
      || prev.hypotheses_managed || prev.hypotheses || []
    const updated = applyExperimentToHypotheses(hyps, merged.experiment)
    if (updated.length) {
      merged.hypotheses_managed = updated
      merged.hypotheses = updated
    }
  }
  if (merged.finding && typeof merged.finding === 'object') {
    merged.historical_knowledge = historicalKnowledgeForFinding(merged.finding, {
      current: merged.finding,
      userCatalog: loadAiUserHistoricalKnowledge(),
    })
  }
  const saved = savedKnowledgeForResult(res, prev, loadAiUserHistoricalKnowledge())
  if (saved) merged.historical_knowledge = saved
  refreshEvidencePanelNextSteps(merged, {
    loadedTabCount: loadedTabs.value.length || 1,
    findings: analysisFindingsList(),
  })
  const extra = analysisFindingsList()
  if (extra.length) merged.analysis_findings = extra
  evidencePayload = merged
  syncEvidenceLogEntry(merged)
}

function pinEvidenceLogEntry() {
  if (evidencePayload) syncEvidenceLogEntry(evidencePayload)
}

/** Append an Analysis finding to the Investigation Case. */
function addFindingToInvestigationCase(finding) {
  if (!finding || typeof finding !== 'object') return false
  const prev = evidencePayload || {}
  const prevCase = prev.investigation_case
  const caseObj = addFindingToCase(
    prevCase && typeof prevCase === 'object' ? prevCase : emptyInvestigationCase(),
    finding,
  )
  evidencePayload = {
    ...prev,
    investigation_case: caseObj,
    finding: (prev.finding && typeof prev.finding === 'object') ? prev.finding : { ...finding },
  }
  syncEvidenceLogEntry(evidencePayload)
  emit('sessionChange')
  return true
}

function attachResponseValidation(text) {
  const src = String(text || '').trim()
  if (!src) return
  let ctx
  try {
    ctx = questionContext()
  } catch {
    ctx = {}
  }
  const bounds = cursorRegionBounds(ctx.cursors)
  const catalog = buildValidationCatalog({
    findingsText: String(ctx.findings_text || ctx.findingsText || ''),
    evidence: evidencePayload?.evidence,
    tasks: [...(ctx.tasks || []), ...askedTasks],
    cursorLo: bounds ? bounds.lo : null,
    cursorHi: bounds ? bounds.hi : null,
    traceLo: askedTraceRange.lo,
    traceHi: askedTraceRange.hi,
  })
  const report = validateAiResponse(src, catalog)
  evidencePayload = refreshEvidencePanelScores({
    ...(evidencePayload || {}),
    validation: report,
    claims: report.claims || [],
    cost: formatCostMeter(costMeter.value),
  })
  bumpEvidence()
}

function setInvestigationPlan(plan) {
  investigationPlan.value = plan || null
}

function advanceInvestigationPlan(toolNames) {
  if (!investigationPlan.value) return
  investigationPlan.value = markPlanStepsFromTools(investigationPlan.value, toolNames)
}

function finishInvestigationPlan() {
  if (!investigationPlan.value) return
  investigationPlan.value = completeInvestigationPlan(investigationPlan.value)
}

/**
 * One clean response block per user query:
 *   user → "Analysis completed · N.N s" → collapsed "Tool Usage · X calls / Y
 *   tools" → final answer.
 * Per-round tool cards are never rendered in the chat (GUI actions auto-apply);
 * tool-only turns and interstitial narration are hidden (still reachable via
 * "View request context"). Live progress shows in the status bar.
 * Returns { hidden: Set<index>, meta: Map<index, {elapsedS, tools, batchIds}> }.
 */
const queryPlan = computed(() => planQueryBlocks(messages.value))
function queryHidden(i) { return queryPlan.value.hidden.has(i) }
function queryMeta(i) { return queryPlan.value.meta.get(i) || null }

function analysisStatusText(elapsedS) {
  return formatAnalysisStatus(elapsedS, evidencePanelLabels(props.responseLanguage))
}
function toolUsageSummary(d) {
  return formatToolUsageSummaryLine(d.tools, evidencePanelLabels(props.responseLanguage))
}
function toolUsageGroups(d) { return toolUsageFromChatTools(d.tools).groups }
const failedWord = computed(
  () => evidencePanelLabels(props.responseLanguage).failed_word || 'failed',
)

const undoableBatchId = computed(() => (
  appliedGuiTools(messages.value, undoBatches.value).length ? undoBatches.value[0] : ''
))

function undoLastAnswer() {
  if (typeof props.undoTools === 'function') props.undoTools()
  for (const t of appliedGuiTools(messages.value, undoBatches.value)) t.status = 'undone'
  undoBatches.value = []
  status.value = 'Reverted last AI GUI actions.'
}

/** The trace of the last actions was closed: nothing to undo. */
function dropUndo() { undoBatches.value = [] }

watch(() => props.responseLanguage, (v) => {
  const lang = v || DEFAULT_AI_RESPONSE_LANGUAGE
  langDraft.value = lang
  if (evidencePayload) syncEvidenceLogEntry(evidencePayload, lang)
})

watch(langOpen, (open) => {
  if (open) langDraft.value = props.responseLanguage || DEFAULT_AI_RESPONSE_LANGUAGE
})

function refreshLoadedTabs() {
  if (!props.getLoadedTabs) {
    loadedTabs.value = []
    return
  }
  try {
    const tabs = props.getLoadedTabs() || []
    loadedTabs.value = Array.isArray(tabs) ? tabs.filter(t => t && t.id != null) : []
  } catch {
    loadedTabs.value = []
  }
}

refreshLoadedTabs()

// Cores in the currently active trace — used to gray out SMP-only templates
// (Migration thrash, Core balance) for a single-core trace. `0` means
// unknown/no trace loaded, treated as "don't disable".
const currentCores = ref(0)

function refreshCoreAvailability() {
  if (typeof props.getContext !== 'function') {
    currentCores.value = 0
    return
  }
  try {
    const ctx = props.getContext()
    if (ctx && typeof ctx.then === 'function') return
    const n = Number(ctx?.cores)
    currentCores.value = Number.isFinite(n) ? n : 0
  } catch {
    currentCores.value = 0
  }
}

refreshCoreAvailability()

const smpEnabled = computed(() => currentCores.value === 0 || currentCores.value >= 2)

const compareEnabled = computed(() => loadedTabs.value.length >= 2)

const comparePickSame = computed(
  () => comparePickA.value != null && comparePickA.value === comparePickB.value,
)

const comparePickReady = computed(
  () => comparePickA.value != null
    && comparePickB.value != null
    && !comparePickSame.value,
)

const pendingBatchId = computed(() => {
  for (let i = messages.value.length - 1; i >= 0; i -= 1) {
    const m = messages.value[i]
    if (m?.tools?.some(t => (t.status || 'pending') === 'pending')) return m.batchId || ''
  }
  return ''
})

const toolBarFallback = computed(() => {
  // "Undo" is in the answer's Tool Usage card; an answer that was stopped has
  // no card, so it is offered here.
  const undo = undoableBatchId.value
  return !!undo && !busy.value
    && ![...queryPlan.value.meta.values()].some(m => m.batchIds.includes(undo))
})

function templateDisabled(t) {
  if (!t) return true
  if (t.id === AI_COMPARE_TEMPLATE_ID && !compareEnabled.value) return true
  if (AI_SMP_ONLY_TEMPLATE_IDS.has(t.id) && !smpEnabled.value) return true
  return false
}

function placeMoreMenu() {
  const btn = templateRefEl(moreBtnEl.value)
  const view = panelDocument.value.defaultView
  if (!btn || !view) return
  const r = btn.getBoundingClientRect()
  const { innerWidth, innerHeight } = view
  const gap = 4
  const spaceAbove = r.top
  const spaceBelow = innerHeight - r.bottom
  const maxH = Math.max(160, Math.min(560, (spaceAbove >= spaceBelow ? spaceAbove : spaceBelow) - 12))
  const right = Math.max(8, innerWidth - r.right)
  if (spaceAbove >= spaceBelow) {
    moreMenuStyle.value = {
      position: 'fixed',
      right: `${right}px`,
      bottom: `${innerHeight - r.top + gap}px`,
      maxHeight: `${maxH}px`,
    }
  } else {
    moreMenuStyle.value = {
      position: 'fixed',
      right: `${right}px`,
      top: `${r.bottom + gap}px`,
      maxHeight: `${maxH}px`,
    }
  }
}

function closeMore() {
  moreOpen.value = false
}

function toggleMore() {
  moreOpen.value = !moreOpen.value
  if (moreOpen.value) nextTick(placeMoreMenu)
}

function templateTitle(t) {
  return templatePrerequisite(t) || t.prompt
}

function templatePrerequisite(t) {
  if (AI_SMP_ONLY_TEMPLATE_IDS.has(t.id) && !smpEnabled.value) {
    return 'This trace has a single core — not applicable.'
  }
  return ''
}

const inlinePrerequisite = computed(() => {
  const msgs = []
  const seen = new Set()
  for (const t of AI_TEMPLATE_QUESTIONS) {
    const msg = templatePrerequisite(t)
    if (msg && !seen.has(msg)) {
      seen.add(msg)
      msgs.push(msg)
    }
  }
  return msgs.join(' · ')
})

const suggestedPrimaryId = computed(() => {
  let ctx = {}
  let gui = {}
  try {
    if (typeof props.getContext === 'function') ctx = normalizeAiContext(props.getContext() || {})
  } catch { /* ignore */ }
  try {
    if (typeof props.getGuiState === 'function') gui = props.getGuiState() || {}
  } catch { /* ignore */ }
  const findingId = String(
    evidencePayload?.finding?.id
    || ctx.selectedFinding
    || ctx.findings?.[0]?.id
    || '',
  ).trim()
  return suggestPrimaryAiTemplate({
    findingId,
    cursorCount: Array.isArray(ctx.cursors) ? ctx.cursors.length : 0,
    selectedTask: String(gui.selected_task || ctx.selection || ctx.selected_task || '').trim(),
    openTraceCount: loadedTabs.value.length || 1,
    guideStage: guideStage.value || ctx.workflowStage || '',
  })
})

const contextRowSummary = computed(() => {
  let ctx = {}
  let gui = {}
  try {
    if (typeof props.getContext === 'function') ctx = normalizeAiContext(props.getContext() || {})
  } catch { /* ignore */ }
  try {
    if (typeof props.getGuiState === 'function') gui = props.getGuiState() || {}
  } catch { /* ignore */ }
  const findings = Array.isArray(ctx.findings) ? ctx.findings.length : 0
  const focus = String(
    gui.selected_task || ctx.selection || ctx.selected_task || pinnedFocusTask(ctx) || '',
  ).trim()
  return {
    stage: guidedStageLabel(guideStage.value) || 'Ready',
    mode: aiContextModeLabel(props.aiContextMode),
    language: String(props.responseLanguage || 'English'),
    findings,
    focus,
    privacy: privacyChipLabel.value || 'Local',
    endpoint: authChipLabel.value,
    trace: intentContext.value.trace,
    scope: intentContext.value.scope,
    filters: intentContext.value.filters,
    usage: usageText.value,
  }
})


const evidenceExpandAllLabel = computed(() => (
  evidencePanelToggleLabel(false, props.responseLanguage)
))
const evidenceCollapseAllLabel = computed(() => (
  evidencePanelToggleLabel(true, props.responseLanguage)
))

function pinnedFocusTask(ctx) {
  const f = Array.isArray(ctx?.findings) ? ctx.findings[0] : null
  return f && f.task ? String(f.task) : ''
}

function applyLanguage() {
  const lang = String(langDraft.value || DEFAULT_AI_RESPONSE_LANGUAGE).trim()
    || DEFAULT_AI_RESPONSE_LANGUAGE
  emit('update:responseLanguage', lang)
  if (evidencePayload) syncEvidenceLogEntry(evidencePayload, lang)
  status.value = `Reply language: ${lang}`
  error.value = ''
  langOpen.value = false
}

const costMeter = ref(emptyCostMeter())
let costStarted = 0
/** The meter's model time when the current question was sent. */
let costAtQuestion = 0
const splitBottom = ref(loadAiSplitBottom())
let splitDrag = null

const statusText = computed(() => {
  return !props.aiEnabled
    ? 'AI is disabled in Settings → AI.'
    : (error.value || status.value)
})
const usageText = computed(() => formatContextUsageStatus(
  costMeter.value, props.aiContextMode))
const usageTip = computed(() => formatCostMeter(costMeter.value))

function showRequestContext(m) {
  const ctx = m?.requestContext
  if (!ctx || typeof ctx !== 'object') {
    status.value = REQUEST_CONTEXT_MISSING_NOTE
    return
  }
  window.alert(formatRequestContextText(ctx))
}

function onSplitPointerMove(ev) {
  if (!splitDrag) return
  splitBottom.value = clampAiSplitBottom(splitDrag.startH - (ev.clientY - splitDrag.startY))
}

function endSplitDrag() {
  if (!splitDrag) return
  splitDrag.view.removeEventListener('mousemove', onSplitPointerMove)
  splitDrag.view.removeEventListener('mouseup', endSplitDrag)
  splitDrag = null
  saveAiSplitBottom(splitBottom.value)
}

function onSplitPointerDown(ev) {
  const view = ev.currentTarget.ownerDocument.defaultView
  splitDrag = { startY: ev.clientY, startH: splitBottom.value, view }
  view.addEventListener('mousemove', onSplitPointerMove)
  view.addEventListener('mouseup', endSplitDrag)
}

function setErrorStatus(msg) {
  const short = String(msg || '').split('\n')[0].slice(0, 200)
  error.value = short
  if (short) emit('statusMessage', { text: `AI: ${short}`, error: true })
}

const activeAi = computed(() => resolveAiSettings({
  aiPreset: props.aiPreset,
  aiPresets: props.aiPresets,
}))
const authState = computed(() => aiAuthStatus({
  authMode: activeAi.value.authMode,
  apiKey: activeAi.value.apiKey,
  baseUrl: activeAi.value.baseUrl,
  presetId: activeAi.value.preset,
  apiKeyEnv: activeAi.value.apiKeyEnv,
}))
const authChipLabel = computed(() => (
  `${aiPresetInfo(activeAi.value.preset).label} · ${authState.value.label}`
))
const privacyState = computed(() => classifyTracePrivacy({
  endpointIsLocal: isLocalAiHost(activeAi.value.baseUrl),
  redactTaskNames: !!props.aiRedactTaskNames,
  sensitive: !!props.aiTraceSensitive,
}))
const privacyChipLabel = computed(() => formatPrivacyChip(privacyState.value))
const privacyChipTitle = computed(() => String(privacyState.value.note || ''))
const signInLabel = computed(() => aiPresetSignInLabel(activeAi.value.preset))
const signInUrl = computed(() => (
  aiPresetSignInUrl(activeAi.value.preset, activeAi.value.baseUrl)
))
const authForced = ref(false)
const showAuthCta = computed(() => authState.value.needsAuth || authForced.value)
const showSignInCta = computed(() => (
  authState.value.mode === 'browser' || Boolean(signInUrl.value)
))

function noteAuthError(msg) {
  const low = String(msg || '').toLowerCase()
  if (low.includes('http 401') || low.includes('http 403') || low.includes('api key required')) {
    authForced.value = true
  }
}

function onSignInCta() {
  const url = signInUrl.value
  if (url) {
    window.open(url, '_blank', 'noopener,noreferrer')
    status.value = `Opened ${url}. Paste the key or token in Settings → AI.`
    error.value = ''
  } else {
    status.value = 'This preset has no sign-in page. Paste a token in Settings → AI.'
  }
  emit('openSettings')
}

function formatMessage(role, text) {
  try {
    return formatAiMessageHtml(role, text, { dark: props.darkMode !== false })
  } catch {
    return `<p>${String(text || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\n/g, '<br>')}</p>`
  }
}

function closeMermaidZoom() {
  mermaidZoom.value = null
}

function openMermaidZoom(fromEl) {
  const root = fromEl?.closest?.('.ai-mermaid') || fromEl
  const svgWrap = root.querySelector?.('.ai-mermaid-svg')
  const img = root.querySelector?.('.ai-mermaid-img')
  const links = root.querySelector?.('.ai-mermaid-links')
  let html = ''
  if (svgWrap) html = svgWrap.outerHTML
  else if (img) html = `<img src="${img.getAttribute('src') || ''}" alt="mermaid diagram">`
  if (!html) return
  mermaidZoom.value = { html, links: links ? links.innerHTML : '', scale: 1 }
}

function onMermaidZoomWheel(ev) {
  const cur = mermaidZoom.value
  if (!cur) return
  const scale = Math.max(0.5, Math.min(6, (Number(cur.scale) || 1) * wheelZoomFactor(ev)))
  mermaidZoom.value = { ...cur, scale }
}

function eventElement(ev) {
  const t = ev?.target
  if (t && t.nodeType === 1) return t
  return t?.parentElement || null
}

function onMsgClick(ev) {
  const from = eventElement(ev)
  if (!from?.closest) return
  const hypA = from.closest('a[href^="btfhyp:"]')
  if (hypA) {
    ev.preventDefault()
    const parsed = parseBtfHypHref(hypA.getAttribute('href') || '')
    if (parsed.action) onHypothesisAction(parsed.action, parsed.hypId)
    return
  }
  const scopeA = from.closest('a[href^="btfscope:"]')
  if (scopeA) {
    ev.preventDefault()
    const parsed = parseBtfScopeHref(scopeA.getAttribute('href') || '')
    if (parsed.action) onScopeAction(parsed.action, parsed.key)
    return
  }
  const expA = from.closest('a[href^="btfexp:"]')
  if (expA) {
    ev.preventDefault()
    const parsed = parseBtfExpHref(expA.getAttribute('href') || '')
    if (parsed.action) onExperimentAction(parsed.action, parsed.key)
    return
  }
  const nextA = from.closest('a[href^="btfnext:"]')
  if (nextA) {
    ev.preventDefault()
    const parsed = parseBtfNextHref(nextA.getAttribute('href') || '')
    if (parsed.action === 'run') {
      const idx = Number.parseInt(parsed.key, 10)
      runGeneratedNextStep(Number.isFinite(idx) ? idx : 0)
    } else if (parsed.action === 'text') {
      const idx = Number.parseInt(parsed.key, 10)
      runProseNextStep(Number.isFinite(idx) ? idx : 0)
    }
    return
  }
  const statsA = from.closest('a[href^="btfstats:"]')
  if (statsA) {
    ev.preventDefault()
    const sid = parseBtfStatsHref(statsA.getAttribute('href') || '')
    if (sid) emit('open-stats', sid)
    return
  }
  const a = from.closest('a[data-jump], a[href^="btfjump:"], a[href^="btfrange:"], a[href^="btfhyp:"], a[href^="btfscope:"], a[href^="btfexp:"], a[href^="btfnext:"], a[href^="btftool:"], a[href^="btfstats:"], a[data-highlight], a[href^="btfhighlight:"]')
  if (a && !a.classList.contains('ai-mermaid-zoom')) {
    ev.preventDefault()
    const href = a.getAttribute('href') || ''
    const jumpFirst = parseBtfJumpHref(href, a.getAttribute('data-jump'))
    if (Number.isFinite(jumpFirst)) {
      emit('jump', jumpFirst)
      return
    }
    const hl = parseBtfHighlightHref(href, a.getAttribute('data-highlight'))
    if (hl) {
      emit('highlight', hl)
      return
    }
    const range = parseBtfRangeHref(href)
    if (range) {
      emit('range', range)
      return
    }
    const sid = parseBtfStatsHref(href)
    if (sid) {
      emit('open-stats', sid)
      return
    }
    const v = parseBtfJumpHref(href, a.getAttribute('data-jump'))
    if (Number.isFinite(v)) emit('jump', v)
    return
  }
  if (from.closest('.ai-mermaid-zoom-dialog')) return
  const zoomHit = from.closest('.ai-mermaid-zoom, .ai-mermaid-svg, .ai-mermaid-img')
  if (!zoomHit) return
  ev.preventDefault()
  openMermaidZoom(zoomHit)
}

function logSelectedText() {
  return String(panelDocument.value.getSelection?.() || '').replace(/\u2029/g, '\n').trim()
}

function onLogContextMenu(ev) {
  const selected = logSelectedText()
  logMenu.hasSelection = !!selected
  logMenu.canAskAi = askAiSelectionCanAsk(selected)
  logMenu.selectedText = selected
  logMenu.x = ev.clientX
  logMenu.y = ev.clientY
  logMenu.visible = true
  nextTick(() => {
    const view = panelDocument.value.defaultView
    if (!logMenuEl.value || !view) return
    const { width, height } = logMenuEl.value.getBoundingClientRect()
    Object.assign(logMenu, fitMenuPosition(ev.clientX, ev.clientY, {
      width, height, viewportWidth: view.innerWidth, viewportHeight: view.innerHeight,
    }))
  })
}

function closeLogMenu() {
  logMenu.visible = false
}

async function askSelection() {
  const text = String(logMenu.selectedText || '').trim()
  closeLogMenu()
  if (!askAiSelectionCanAsk(text)) return
  await ask(text)
}

function copySelection() {
  const text = String(logMenu.selectedText || logSelectedText() || '')
  closeLogMenu()
  if (text) writeClipboard(text)
}

function copyConversation() {
  closeLogMenu()
  if (!messages.value.length) return
  writeClipboard(formatAiConversationMarkdown(messages.value, new Date(), props.responseLanguage))
}

async function writeClipboard(text) {
  try {
    const clipboard = panelDocument.value.defaultView?.navigator.clipboard
    if (!clipboard) throw new Error('Clipboard unavailable')
    await clipboard.writeText(text)
    status.value = 'Copied to clipboard.'
  } catch {
    status.value = 'Clipboard is not available in this browser.'
  }
}

function triggerBrowserDownload(data, name, mime) {
  const url = URL.createObjectURL(new Blob([data], { type: mime }))
  const link = document.createElement('a')
  link.href = url
  link.download = name
  link.rel = 'noopener'
  document.body.appendChild(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 4000)
}

function saveConversationAs(format) {
  closeLogMenu()
  if (!messages.value.length) return
  const entries = filterEntriesForAiReport(messages.value)
  let data
  let mime
  const lang = props.responseLanguage
  if (format === 'txt') {
    data = formatAiConversationText(entries, new Date(), lang)
    mime = 'text/plain;charset=utf-8'
  } else if (format === 'html') {
    data = formatAiConversationHtml(entries, new Date(), lang)
    mime = 'text/html;charset=utf-8'
  } else {
    data = formatAiConversationMarkdown(entries, new Date(), lang)
    mime = 'text/markdown;charset=utf-8'
  }
  const name = `ai-conversation-${aiFileStamp()}.${format}`
  triggerBrowserDownload(data, name, mime)
  status.value = `Saved conversation to ${name}`
}

function collectConversationToolsRun() {
  const out = []
  for (const m of messages.value) {
    for (const t of (m.tools || [])) {
      if (t && t.status === 'applied' && t.name) out.push(String(t.name))
    }
  }
  return out
}

function collectConversationEvidenceTimes() {
  const out = []
  for (const m of messages.value) {
    if (m.role === 'assistant') out.push(...extractJumpTimes(String(m.content || '')))
  }
  return out
}

function exportInvestigationFile(args, meta) {
  const findingId = String(args.finding_id || '').trim()
  let conclusion = String(args.conclusion || '').trim()
  let toolsRun = Array.isArray(args.tools_run) ? args.tools_run.filter(Boolean).map(String) : []
  let evidenceTimes = Array.isArray(args.evidence_times)
    ? args.evidence_times.filter(t => typeof t === 'number')
    : []
  if (!toolsRun.length) toolsRun = collectConversationToolsRun()
  if (!evidenceTimes.length) evidenceTimes = collectConversationEvidenceTimes()
  if (!conclusion) {
    for (let i = messages.value.length - 1; i >= 0; i -= 1) {
      const m = messages.value[i]
      if (m.role === 'assistant' && String(m.content || '').trim()) {
        conclusion = String(m.content).trim().slice(0, 2000)
        break
      }
    }
  }
  const finding = findingId ? { id: findingId, title: findingId } : null
  const pkg = buildInvestigationPackage({
    traceName: meta.file || '',
    scope: meta.scope || '',
    finding,
    plan: investigationPlan.value,
    toolsRun,
    conclusion,
    evidenceTimes,
    timestamp: new Date().toISOString(),
  })
  const data = JSON.stringify(pkg, null, 2)
  const fname = `ai-investigation-${aiFileStamp()}.json`
  triggerBrowserDownload(data, fname, 'application/json;charset=utf-8')
  status.value = `Saved investigation to ${fname}`
  return { ok: true, message: `Saved investigation package to ${fname}`, path: fname }
}

function exportAiReport(toolName, args = {}) {
  try {
    return exportAiReportInner(toolName, args || {})
  } catch (err) {
    return { ok: false, message: err?.message || String(err) }
  }
}

function exportAiReportInner(toolName, args = {}) {
  // Still download while a follow-up turn may be scheduled; completeness
  // in the HTML uses analysisComplete below (matches desktop).
  const midFlight = !!busy.value
  let fmt = String(args.format || 'html').trim().toLowerCase()
  if (fmt !== 'csv' && fmt !== 'json') fmt = 'html'
  let gui = {}
  if (typeof props.getGuiState === 'function') {
    try { gui = { ...(props.getGuiState() || {}) } } catch (err) {
      return { ok: false, message: `GUI state error: ${err?.message || err}` }
    }
  }
  let findings = String(gui.findings || '')
  delete gui.findings
  if (!findings && typeof props.getContext === 'function') {
    try {
      const ctx = props.getContext()
      if (ctx && typeof ctx.then !== 'function') {
        findings = String(ctx.findingsText || ctx.findings_text || '')
      }
    } catch { /* ignore */ }
  }
  const meta = {
    file: gui.file || '',
    span: gui.span || '',
    cores: gui.cores || '',
    scope: gui.scope || '',
  }
  delete gui.file
  delete gui.span
  delete gui.cores
  delete gui.scope
  const annotations = Array.isArray(gui.annotations) ? gui.annotations : []
  if (toolName === AI_TOOL_EXPORT_INVESTIGATION || fmt === 'json') {
    return exportInvestigationFile(args, meta)
  }
  const stamp = aiFileStamp()
  const reportEntries = filterEntriesForAiReport(messages.value)
  const hasAssistant = reportEntries.some(m => m && m.role === 'assistant')
  const analysisComplete = hasAssistant && !midFlight
  const mode = String(args.mode || args.report_mode || 'summary')
  let data
  let name
  let mime
  if (fmt === 'csv') {
    data = buildAiReportCsv({
      meta,
      gui,
      findings,
      annotations,
      conversation: formatAiConversationText(reportEntries),
    })
    name = `ai-report-${stamp}.csv`
    mime = 'text/csv;charset=utf-8'
  } else {
    data = buildAiReportHtml({
      meta,
      gui,
      findings,
      annotations,
      conversationHtml: formatAiConversationHtmlBody(reportEntries),
      evidencePayload,
      analysisComplete,
      reportMode: mode,
    })
    name = `ai-report-${stamp}.html`
    mime = 'text/html;charset=utf-8'
  }
  triggerBrowserDownload(data, name, mime)
  status.value = `Saved report to ${name}`
  return { ok: true, message: `Saved ${fmt} report to ${name}`, path: name }
}

async function scrollLog() {
  await nextTick()
  const el = logRef.value
  if (el) el.scrollTop = el.scrollHeight
}

/** Drop all that belongs to the conversation, also a running request. */
function forgetConversation() {
  if (busy.value) stop()
  conversation += 1
  messages.value = []
  dropUndo()
  chatMessages = []
  taskAliases = {}
  toolRound = 0
  lastAnalysisFindings = []
  askedTasks = []
  chatTasks = new Set()
  askedTrace = null
  askedTraceName = ''
  askedContext = {}
  evidenceAtQuestion = null
  failedNotebook = { query: '', context: '' }
  error.value = ''
  mermaidZoom.value = null
  interpretedQuery = null
  evidencePayload = null
  investigationPlan.value = null
  costMeter.value = emptyCostMeter()
  costAtQuestion = 0
  status.value = ''
}

function clear() {
  forgetConversation()
  bumpEvidence()
  emit('sessionChange')
}

/**
 * Re-sync the in-memory template MRU/usage and split position after Reset
 * to Defaults has cleared their localStorage keys (clearAiPersistentState()
 * in settingsStore.js). Kept separate from clear() — that's also the
 * in-panel "New chat" button's handler and must not lose personalization.
 */
function resetPersonalizationState() {
  recentTemplateIds.value = loadAiRecentTemplates()
  templateUsage.value = loadAiTemplateUsage()
  splitBottom.value = loadAiSplitBottom()
}

/** The session to save. `anonymize` leaves out what came from saved knowledge. */
function investigationSnapshot({ anonymize = false } = {}) {
  let payload = evidencePayload
  let chat = messages.value
  if (anonymize) {
    payload = withoutSavedKnowledge(payload)
    if (payload !== evidencePayload) {
      const content = formatEvidencePanelMarkdown(payload, props.responseLanguage)
      chat = chat.map(m => (m.role === 'evidence' ? { ...m, content } : m))
    }
  }
  // With the keys of the file, which all three apps read.
  return JSON.parse(dumpInvestigationSession({
    payload,
    plan: investigationPlan.value,
    messages: chat,
  }))
}

/** The [Run] and [Open Statistics] links that the app adds to a next step. */
const STEP_LINK_RE = /[ \t]*\[[^\]\n]*\]\(btf(?:next|stats):[^)\n]*\)/g

// `replace: false` (app-boot restore of the user's own last session) won't
// clobber a chat already in the panel. `replace: true` (explicit .btfw/demo
// open) always shows the incoming case, since the user just asked to open
// that file.
function restoreInvestigation(raw, { replace = false } = {}) {
  const parsed = parseInvestigationSession(raw)
  const msgs = parsed.messages || []
  if (!investigationSessionHasChat(msgs)) {
    bumpEvidence()
    return
  }
  if (replace) forgetConversation()
  if (parsed.payload) evidencePayload = parsed.payload
  if (parsed.plan) investigationPlan.value = parsed.plan
  if (msgs.length && (replace || !messages.value.length)) {
    // Dict shape matches what a live turn produces (AiAssistantPanel.vue's own
    // `.tools`/`turnComplete`/`analysisElapsedS` pushes), so planQueryBlocks()
    // can rebuild the Tool Usage fold for a restored turn, not just a live one.
    // A bare placeholder — no text and no tools — never becomes a chat entry
    // (mirrors `_apply_investigation_session`'s filter in ai_assistant.py):
    // without this, an intermediate tool-round turn whose `tools` metadata
    // planQueryBlocks doesn't recognize would render as an empty bubble.
    dropUndo()
    messages.value = msgs
      .filter(m => m.role && (String(m.content || '').trim() || m.tools?.length))
      .map(m => {
        const out = { role: m.role, content: m.content }
        if (m.tools?.length) out.tools = m.tools
        if (m.turnComplete) {
          out.turnComplete = true
          out.analysisElapsedS = m.analysisElapsedS || 0
        }
        return out
      })
    if (replace) {
      // The next question goes on with the chat on screen.
      chatMessages = messages.value
        .filter(m => ['user', 'assistant'].includes(m.role) && String(m.content || '').trim())
        .map(m => ({ role: m.role, content: String(m.content).replace(STEP_LINK_RE, '') }))
    }
  }
  bumpEvidence()
}

function stop() {
  if (!busy.value || !abortCtrl) return
  status.value = 'Stopping…'
  error.value = ''
  abortCtrl.abort()
}

function onComposerAction() {
  if (busy.value) stop()
  else send()
}

function recordTurnUsage(turn, calls) {
  const usage = chatUsageFromResponse({ usage: turn?.usage || {} })
  const names = (calls || []).map(c => String(c?.name || ''))
  const elapsed = costStarted ? Math.max(0, (Date.now() - costStarted) / 1000) : 0
  costMeter.value = accumulateCost(costMeter.value, {
    promptTokens: usage.prompt_tokens,
    completionTokens: usage.completion_tokens,
    toolCalls: names.length,
    traceQueries: names.filter(n => isTraceQueryTool(n)).length,
    modelTimeS: elapsed,
  })
}

async function onInvestigationMode(mode) {
  const plan = investigationModePlan(mode)
  const label = investigationModeLabel(plan.mode)
  const prompt = investigationModePrompt(plan.mode)
  const steps = (plan.tools || []).map(s => ({
    id: String(s), label: String(s), status: 'pending',
  }))
  activeTemplateId = plan.template || plan.mode
  if (steps.length) setInvestigationPlan({ goal: label, steps })
  else setInvestigationPlan(null)
  skipInterpretOnce = true
  draft.value = prompt
  await send()
}

function onSaveInvestigationTemplate() {
  let steps = []
  if (investigationPlan.value?.steps) {
    // The plan of an agent template has phases ("narrow", "validate").
    steps = investigationPlan.value.steps.map(s => String(s.id || s))
      .filter(s => AI_VIEWER_TOOL_NAMES.includes(s))
  }
  if (!steps.length) {
    // What ran. The case also lists tools that were only suggested.
    steps = [...new Set(messages.value.flatMap(m => m.tools || [])
      .filter(t => t.status === 'applied' && t.name)
      .map(t => String(t.name)))]
  }
  if (!steps.length && evidencePayload?.investigation_case?.tools_executed) {
    steps = [...evidencePayload.investigation_case.tools_executed]
  }
  const name = window.prompt('Template name', 'My Investigation')
  if (name == null) return
  const items = addUserInvestigationTemplate(parseUserInvestigationTemplates(
    dumpUserInvestigationTemplates(userInvestigationTemplates.value),
  ), name, steps)
  saveAiUserInvestigationTemplates(items)
  userInvestigationTemplates.value = items
  status.value = `Saved template “${items.at(-1).label}”.`
}

function runGeneratedNextStep(index) {
  const steps = Array.isArray(evidencePayload?.next_steps) ? evidencePayload.next_steps : []
  let prompt = ''
  if (index >= 0 && index < steps.length && steps[index] && typeof steps[index] === 'object') {
    prompt = String(steps[index].prompt || '').trim()
  }
  if (!prompt && index === 0) {
    const falsify = evidencePayload?.falsify && typeof evidencePayload.falsify === 'object'
      ? evidencePayload.falsify
      : {}
    prompt = String(falsify.next_check || evidencePayload?.recommended_action || '').trim()
  }
  if (!prompt) return
  skipInterpretOnce = true
  draft.value = prompt
  send()
}

function runProseNextStep(index) {
  const rows = Array.isArray(evidencePayload?.prose_nextsteps)
    ? evidencePayload.prose_nextsteps : []
  const prompt = String(rows[index] || '').trim()
  if (!prompt) return
  skipInterpretOnce = true
  draft.value = prompt
  send()
}

function onHypothesisAction(action, hypId) {
  const act = String(action || '').trim().toLowerCase()
  const hid = String(hypId || '').trim()
  const payload = { ...(evidencePayload || {}) }
  const hyps = [...(payload.hypotheses_managed || payload.hypotheses || [])]
  if (['supported', 'rejected', 'need_evidence', 'possible'].includes(act)) {
    const updated = setHypothesisStatus(hyps, hid, act)
    payload.hypotheses_managed = updated
    payload.hypotheses = updated
    if (payload.investigation_case) {
      payload.investigation_case = { ...payload.investigation_case, hypotheses: updated }
    }
    evidencePayload = payload
    syncEvidenceLogEntry(payload)
    return
  }
  if (act === 'compare') {
    const ranked = compareHypotheses(hyps)
    const leader = ranked.leader || {}
    payload.hypotheses_managed = ranked.ranked || hyps
    payload.conclusion = leader.hypothesis ? `Leader: ${leader.hypothesis}` : 'Compare hypotheses'
    evidencePayload = payload
    syncEvidenceLogEntry(payload)
    return
  }
  if (act === 'test') {
    let name = hid
    for (const h of hyps) {
      if (h && String(h.id || '') === hid) {
        name = String(h.hypothesis || hid)
        break
      }
    }
    const prompt = (
      `Test hypothesis ${JSON.stringify(name)} (id=${hid}). `
      + 'Call investigate then correlate_events, find_critical_path, '
      + 'build_task_dependency_graph, analyze_temporal_causality, '
      + 'rank_root_causes, and challenge_conclusion. '
      + `Then manage_hypotheses(hypothesis_id=${hid}, `
      + 'status=supported|rejected|need_evidence). '
      + 'Finish with a verdict, jump:TIME evidence, and one next check.'
    )
    activeTemplateId = 'investigate'
    skipInterpretOnce = true
    draft.value = prompt
    send()
  }
}

function onScopeAction(action, key) {
  const act = String(action || '').trim().toLowerCase()
  let interpreted = {
    ...(interpretedQuery || evidencePayload?.interpreted || {}),
  }
  if (act === 'toggle') {
    interpreted = toggleInterpretedScope(interpreted, key)
    interpretedQuery = interpreted
    const payload = { ...(evidencePayload || {}), interpreted }
    const scopes = [...(interpreted.scope || [])].map(s => String(s)).filter(Boolean)
    const mode = String(interpreted.mode || interpreted.kind || '')
    payload.subtitle = mode && scopes.length
      ? `${mode}: ${scopes.join(', ')}`
      : (scopes.join(', ') || mode)
    evidencePayload = payload
    syncEvidenceLogEntry(payload)
    return
  }
  if (act === 'edit') {
    const q = String(interpreted.interpreted_question || '').trim()
    const next = window.prompt('Interpreted question:', q)
    if (next != null && String(next).trim()) {
      interpreted.interpreted_question = String(next).trim()
      interpretedQuery = interpreted
      const payload = { ...(evidencePayload || {}), interpreted }
      payload.conclusion = interpreted.interpreted_question
      evidencePayload = payload
      syncEvidenceLogEntry(payload)
    }
    return
  }
  if (act === 'run') {
    activeTemplateId = 'investigate'
    skipInterpretOnce = true
    draft.value = interpretedRunPrompt(interpreted)
    send()
  }
}

function onExperimentAction(action) {
  if (String(action || '').trim().toLowerCase() !== 'save') return
  onSaveUserKnowledge()
}

function onSaveUserKnowledge() {
  const payload = { ...(evidencePayload || {}) }
  let finding = payload.finding && typeof payload.finding === 'object' ? payload.finding : {}
  if (!finding.title) {
    const items = payload.investigation_case?.suspected_findings || []
    if (items[0] && typeof items[0] === 'object') finding = items[0]
  }
  const hk = payload.historical_knowledge && typeof payload.historical_knowledge === 'object'
    ? payload.historical_knowledge
    : {}
  const extras = {
    issue: String(payload.conclusion || finding.title || ''),
    fix: String(hk.known_fix || ''),
    build: String(hk.last_occurrence || ''),
    task: String(finding.task || hk.task || ''),
    metrics: { ...(hk.current || hk.typical || {}) },
  }
  for (const key of ['migrations', 'migration_rate', 'blocking', 'wcet']) {
    if (finding[key] != null) extras[key] = finding[key]
  }
  const entry = newUserHistoricalEntry(finding, extras)
  const name = window.prompt('Issue label:', entry.issue || 'Saved finding')
  if (name == null) return
  entry.issue = String(name || entry.issue).trim() || entry.issue
  let items = parseUserHistoricalKnowledge(dumpUserHistoricalKnowledge(
    loadAiUserHistoricalKnowledge(),
  ))
  items = items.filter(it => !(it.task === entry.task && it.issue === entry.issue))
  items.push(entry)
  saveAiUserHistoricalKnowledge(items)
  status.value = `Saved knowledge “${entry.issue}”.`
}

async function onInvestigationTemplate(tpl) {
  const prompt = investigationTemplatePrompt(tpl)
  const steps = (tpl.steps || []).map(s => ({
    id: String(s), label: String(s), status: 'pending',
  }))
  activeTemplateId = tpl.id || ''
  if (steps.length) {
    setInvestigationPlan({ goal: String(tpl.label || 'Investigation'), steps })
  } else {
    setInvestigationPlan(null)
  }
  skipInterpretOnce = true
  draft.value = prompt
  await send()
}

/**
 * MRU + usage for one explicit template launch. Start Investigation, free-form
 * prompts, and automatic planner actions never reach here.
 */
function recordTemplateUse(templateId) {
  const next = recordAiTemplateUse(
    templateId, recentTemplateIds.value, templateUsage.value)
  recentTemplateIds.value = next.recent
  templateUsage.value = next.usage
  saveAiRecentTemplates(next.recent)
  saveAiTemplateUsage(next.usage)
}

async function onTemplate(t) {
  activeTemplateId = t.id || ''
  recordTemplateUse(t.id)
  if (isAgentTemplate(t.id)) {
    setInvestigationPlan(defaultInvestigationPlan(String(t.prompt || '').slice(0, 80)))
  } else {
    setInvestigationPlan(null)
  }
  if (t.id === AI_COMPARE_TEMPLATE_ID) {
    await runCompareTemplate(t.prompt)
    return
  }
  skipInterpretOnce = true
  draft.value = t.prompt
  await send()
}

async function runCompareTemplate(prompt) {
  refreshLoadedTabs()
  const tabs = loadedTabs.value
  if (tabs.length < 2) {
    status.value = 'Open at least two BTF tabs to compare.'
    return
  }
  if (tabs.length === 2) {
    try {
      const ctx = normalizeAiContext(await buildCompareCtx(tabs[0].id, tabs[1].id))
      if (!(ctx.findingsText || '').trim()) {
        status.value = 'Could not build Trace Compare tables.'
        return
      }
      skipInterpretOnce = true
      await send(prompt, ctx)
    } catch (err) {
      status.value = err?.message || String(err)
      error.value = status.value
    }
    return
  }
  pendingComparePrompt.value = prompt
  comparePickA.value = tabs[0].id
  comparePickB.value = tabs[1].id
  comparePickOpen.value = true
}

async function confirmComparePick() {
  const idA = comparePickA.value
  const idB = comparePickB.value
  if (idA == null || idB == null || idA === idB) return
  comparePickOpen.value = false
  const prompt = pendingComparePrompt.value
  pendingComparePrompt.value = ''
  try {
    const ctx = normalizeAiContext(await buildCompareCtx(idA, idB))
    if (!(ctx.findingsText || '').trim()) {
      status.value = 'Could not build Trace Compare tables.'
      return
    }
    skipInterpretOnce = true
    await send(prompt, ctx)
  } catch (err) {
    status.value = err?.message || String(err)
    error.value = status.value
  }
}

async function buildCompareCtx(idA, idB, section = '') {
  if (!props.buildCompareContext) {
    throw new Error('Trace Compare is not available.')
  }
  return Promise.resolve(props.buildCompareContext(idA, idB, section))
}

async function ask(prompt) {
  skipInterpretOnce = true
  draft.value = prompt
  await send()
}

// §9 — ask with a Notebook context that is sent to the model but NOT shown as
// part of the visible user bubble (a person reads the tidy digest in the
// collaboration banner instead of a wall of context).
let pendingNotebookContext = ''
/** The question that failed and its Notebook context, which goes along again
 *  when the same question is sent again. */
let failedNotebook = { query: '', context: '' }
/** What the current question was answered with; empty while it is not, e.g. when it was stopped. */
let finalReply = ''
/** @returns the reply to this prompt, or '' if there was none (stopped, blocked) */
async function askNotebook(prompt, contextText = '') {
  pendingNotebookContext = String(contextText || '')
  skipInterpretOnce = true
  draft.value = String(prompt || '')
  finalReply = ''
  await send()
  return finalReply
}

async function askTemplate(templateId, promptOverride = '') {
  const t = templates.find(x => x.id === templateId)
  const prompt = promptOverride || t?.prompt || ''
  if (!prompt) return
  activeTemplateId = templateId || ''
  recordTemplateUse(templateId)
  if (isAgentTemplate(templateId)) {
    setInvestigationPlan(defaultInvestigationPlan(String(prompt).slice(0, 80)))
  } else {
    setInvestigationPlan(null)
  }
  skipInterpretOnce = true
  draft.value = prompt
  await send()
}

async function askCompare(idA, idB, sectionLabel = '') {
  const base = templates.find(t => t.id === AI_COMPARE_TEMPLATE_ID)?.prompt
  if (!base) return
  if (idA == null || idB == null || idA === idB) {
    status.value = 'Choose two different traces.'
    return
  }
  const sec = String(sectionLabel || '').trim()
  const prompt = compareSectionPrompt(base, sec)
  try {
    const ctx = normalizeAiContext(await buildCompareCtx(idA, idB, sec))
    if (!(ctx.findingsText || '').trim()) {
      status.value = 'Could not build Trace Compare tables.'
      return
    }
    skipInterpretOnce = true
    await send(prompt, ctx)
  } catch (err) {
    status.value = err?.message || String(err)
    error.value = status.value
  }
}

async function askValidateExperiment(idA, idB) {
  if (idA == null || idB == null || idA === idB) {
    status.value = 'Choose two different traces.'
    return
  }
  try {
    const ctx = normalizeAiContext(await buildCompareCtx(idA, idB))
    if (!(ctx.findingsText || '').trim()) {
      status.value = 'Could not build Trace Compare tables.'
      return
    }
    skipInterpretOnce = true
    await send(VALIDATE_EXPERIMENT_PROMPT, ctx)
  } catch (err) {
    status.value = err?.message || String(err)
    error.value = status.value
  }
}

function redactsTaskNames(active) {
  return !!props.aiRedactTaskNames && !isLocalAiHost(active.baseUrl)
}

/** What leaves the computer: history and tool results are redacted like the question. */
function outgoingMessages(list, active) {
  // Also without redaction: it may be switched on later in the chat.
  for (const n of [...askedTasks, ...(props.getTaskNames?.() || [])]) chatTasks.add(n)
  if (!redactsTaskNames(active)) return list
  const res = anonymizeChatMessages(list, [...chatTasks], taskAliases)
  taskAliases = res.mapping
  return res.messages
}

async function runCompletion(active, finalRound = false) {
  let messages = chatMessages
  const lang = props.responseLanguage
  if (finalRound) {
    // Last allowed round: drop tools so the model must answer in text
    // now, instead of silently hitting the round cap next.
    messages = [...chatMessages, {
      role: 'user',
      content: withAiLanguageReminder(AI_TOOL_ROUND_LIMIT_PROMPT, lang),
    }]
  } else {
    const rem = aiLanguageReminder(lang)
    if (rem) {
      messages = [...chatMessages, { role: 'user', content: rem }]
    }
  }
  costStarted = Date.now()
  return aiChatCompletion({
    messages: outgoingMessages(messages, active),
    tools: finalRound ? [] : aiViewerToolsForMode(
      props.aiContextMode,
      elevateGuideStageForTemplate(guideStage.value, activeTemplateId),
    ),
    baseUrl: active.baseUrl,
    model: active.model,
    apiKey: active.apiKey,
    apiKeyEnv: active.apiKeyEnv,
    preset: active.preset,
    authMode: active.authMode,
    tlsVerify: active.tlsVerify,
    responseLanguage: props.responseLanguage,
    signal: abortCtrl?.signal,
    maxTokens: notebookCollabReplyTokens(aiContextLimits(props.aiContextMode).max_tokens),
  })
}

/** During a Notebook collaboration the reply must fit a full
 *  btf-viewer-nb-proposal JSON — override both the Compact 500-token cap and an
 *  unset (server-default) budget with an explicit proposal-sized floor. Outside
 *  a collaboration the context-mode cap is used unchanged. */
function notebookCollabReplyTokens(modeCap) {
  if (!props.notebookCollab) return modeCap
  const cap = Number(modeCap) || 0
  return Math.max(cap, NB_PROPOSAL_REPLY_TOKENS)
}

function analysisFindingsList() {
  if (Array.isArray(lastAnalysisFindings) && lastAnalysisFindings.length) {
    return lastAnalysisFindings.filter(f => f && typeof f === 'object')
  }
  return []
}

function finalizeAssistantText(text) {
  const findings = analysisFindingsList()
  const hasCase = !!(evidencePayload && typeof evidencePayload === 'object'
    && Object.keys(evidencePayload).length)
  const src = String(text || '')
  const hasTags = /nextstep:/i.test(src)
  if (!hasCase && !findings.length && !hasTags) return text
  const payload = { ...(evidencePayload || {}) }
  if (findings.length) payload.analysis_findings = findings
  if (hasCase || findings.length) {
    const recomputed = computeNextSteps(payload, {
      loadedTabCount: loadedTabs.value.length || 1,
      findings,
    })
    payload.next_steps = recomputed.steps || []
    payload.stop_reason = recomputed.stop_reason
    evidencePayload = payload
    if (hasCase || (payload.next_steps && payload.next_steps.length)) {
      syncEvidenceLogEntry(payload)
    }
  }
  // One list for the whole conversation: a link holds the index in it, and
  // those in earlier answers must keep their step.
  const prose = [...(payload.prose_nextsteps || [])]
  const tagged = ensureNextstepLines(text, payload.next_steps)
  const shown = linkifyNextCheckLines(tagged, payload.next_steps, findings, prose)
  if (prose.length) {
    payload.prose_nextsteps = prose
    evidencePayload = payload
  }
  return shown
}

function maybeLinkifyAssistantText(text) {
  const src = String(text || '')
  if (!src.trim()) return src
  if (!/nextstep:/i.test(src)) return src
  return finalizeAssistantText(src)
}

function doneStatusForText(text) {
  const jumps = extractJumpTimes(text)
  if (jumps.length) {
    const m = /jump:([0-9]+(?:\.[0-9]+)?)/.exec(text || '')
    const label = m ? m[1] : String(jumps[0])
    status.value = `Done. Click jump:${label} to annotate the timeline and jump there.`
  } else {
    status.value = 'Done.'
  }
}

function hasProseAssistantReply() {
  return messages.value.some(
    m => m && m.role === 'assistant' && String(m.content || '').trim(),
  )
}

/** Mark the active query done and stamp its end-to-end analysis time
 *  from the one authoritative timer — what the cost meter's model time grew
 *  by since the question. Rendering flips to the compact block. */
function stampQueryComplete() {
  const grown = Number(costMeter.value?.model_time_s || 0) - costAtQuestion
  const elapsed = Math.round(Math.max(0, grown) * 1000) / 1000
  for (let k = messages.value.length - 1; k >= 0; k -= 1) {
    if (messages.value[k].role === 'user') {
      messages.value[k].analysisElapsedS = elapsed
      messages.value[k].turnComplete = true
      break
    }
  }
}

function completeFinalAssistantReply(text) {
  // After tools, the model often returns an empty follow-up. Always synthesize
  // a wrap-up from Evidence so the log is never tools + Evidence only.
  const source = String(text || '').trim() || snsFallbackReply()
  if (source) {
    let content
    try {
      content = finalizeAssistantText(source)
    } catch {
      content = source
    }
    finalReply = content
    messages.value.push({
      role: 'assistant',
      content,
      requestContext: lastRequestContext,
    })
  }
  finishInvestigationPlan()
  attachResponseValidation(source)
  pinEvidenceLogEntry()
  doneStatusForText(source)
  maybeEmitNotebookProposal(source)
  stampQueryComplete()
}

/** §10 — if the model answered a Notebook collaboration with a structured
 *  proposal (`schema: "btf-viewer-nb-proposal/1"`), hand it to App for the
 *  review dialog. Tolerant of the model wrapping it in a markdown list /
 *  fence / prose (see extractNotebookProposal). Nothing is applied here. */
function maybeEmitNotebookProposal(text) {
  if (!props.notebookCollab) return
  const obj = extractNotebookProposal(text)
  if (obj) emit('notebook-proposal', obj)
}

/** Evidence of the current question, not of an earlier one. */
function hasNewEvidence() {
  return !!evidencePayload && evidencePayload !== evidenceAtQuestion
}

function snsFallbackReply() {
  return formatSnsFallbackReply(hasNewEvidence() ? evidencePayload : null, props.responseLanguage)
}

function ingestTurn(turn) {
  let text = String(turn.content || '').trim()
  const calls = Array.isArray(turn.tool_calls) ? turn.tool_calls : []
  recordTurnUsage(turn, calls)
  if (calls.length) {
    chatMessages.push(canonicalAssistantToolMessage(text, calls))
  } else if (text) {
    chatMessages.push({ role: 'assistant', content: text })
  }
  // The model writes aliases for redacted tasks; only it knows them.
  text = restoreTaskNames(text, taskAliases, askedTasks)

  // §10 — during an agentic Notebook collab (e.g. gather_evidence) the model
  // may emit the structured proposal in a turn that ALSO carries tool calls,
  // or before the tool-round cap force-ends the loop with an empty final
  // reply. Scan every turn's text, not just completeFinalAssistantReply's.
  if (text) maybeEmitNotebookProposal(text)

  const toolsNorm = calls
    .filter((c) => {
      const raw = String(c?.name || '')
      const n = canonicalToolName(raw)
      // "nextstep:{action}" prose mis-sent as a tool call — drop it silently.
      return !(!AI_VIEWER_TOOL_NAMES.includes(n) && looksLikeNextstepPseudoTool(raw))
    })
    .map((c, i) => {
      const name = canonicalToolName(String(c.name || ''))
      // The model knows a redacted task by its alias only.
      const args = restoreTaskNames(
        c.arguments && typeof c.arguments === 'object' ? c.arguments : {}, taskAliases, askedTasks)
      const checked = validateToolCall(name, args)
      return {
        id: String(c.id || `call_${i}`),
        name,
        arguments: checked.args || args,
        error: checked.error || '',
        status: 'pending',
      }
    })
  if (toolsNorm.length) {
    advanceInvestigationPlan(toolsNorm.map(t => t.name))
    batchSeq += 1
    const batchId = `b${batchSeq}`
    messages.value.push({
      role: 'assistant',
      content: text ? maybeLinkifyAssistantText(text) : text,
      tools: toolsNorm,
      batchId,
      requestContext: lastRequestContext,
    })
    // GUI actions from the model always auto-apply (no per-batch confirm).
    return { batchId, text, auto: true }
  }
  if (text) {
    completeFinalAssistantReply(text)
    return null
  }
  completeFinalAssistantReply('')
  return null
}

function findBatch(batchId) {
  return messages.value.find(m => m.batchId === batchId)
}

function commitBatch(batchId, skipped) {
  const msg = findBatch(batchId)
  if (!msg?.tools?.length) return []
  let results = []
  if (skipped) {
    msg.tools.forEach((t) => { t.status = 'skipped' })
    results = msg.tools.map(() => ({ ok: false, message: 'User declined to apply this GUI action.' }))
    status.value = 'Skipped GUI actions.'
  } else {
    try {
      if (askedTraceLeft()) {
        // The tools would read, and mark, the trace in front.
        for (const t of msg.tools) {
          if (!t.error && !ANY_TRACE_TOOLS.includes(t.name)) {
            t.error = `Not run: the question is about the trace “${askedTraceName}”, but the user has `
              + 'switched to another one. Ask the user to go back to that trace and to ask again.'
          }
        }
      }
      const hostTools = msg.tools.filter(t => !isExportTool(t.name))
      if (hostTools.some(t => !t.error && toolMutatesGui(t.name))) {
        const answer = lastAnswerBatchIds(messages.value)
        const same = undoBatches.value.some(id => answer.includes(id))
        undoBatches.value = [...(same ? undoBatches.value : []), batchId]
        props.keepUndo?.(same)
      }
      const hostResults = hostTools.length && typeof props.executeTools === 'function'
        ? (props.executeTools(hostTools) || [])
        : []
      let hi = 0
      results = msg.tools.map((t) => {
        if (isExportTool(t.name)) {
          return t.error
            ? { ok: false, message: t.error } : exportAiReport(t.name, t.arguments || {})
        }
        const res = hostResults[hi] || { ok: false, message: 'missing tool result' }
        hi += 1
        return res
      })
    } catch (err) {
      results = msg.tools.map(() => ({ ok: false, message: err?.message || String(err) }))
    }
    msg.tools.forEach((t, i) => {
      const res = results[i] || {}
      t.status = res.ok === false ? 'failed' : 'applied'
      t.result = String(res.message || '')
    })
  }
  msg.tools.forEach((t, i) => {
    chatMessages.push(toolResultMessage({
      toolCallId: t.id,
      name: t.name,
      content: compactToolResultPayload(results[i] || { ok: false, message: '' }, props.aiContextMode),
    }))
    const toolName = String(t.name || '')
    if (EVIDENCE_PANEL_TOOLS.includes(toolName)) {
      updateEvidenceFromToolResult(toolName, results[i] || {})
    }
  })
  return results
}

async function continueAfterTools() {
  const cap = maxToolRounds(activeTemplateId || '')
  if (toolRound >= cap) {
    completeFinalAssistantReply('')
    status.value = 'Done (tool round limit).'
    return
  }
  if (toolRound < cap) toolRound += 1
  const finalRound = toolRound >= cap
  const active = resolveAiSettings({ aiPreset: props.aiPreset, aiPresets: props.aiPresets })
  busy.value = true
  status.value = `Waiting for ${aiPresetInfo(active.preset).label} (${active.model})…`
  abortCtrl = new AbortController()
  const asked = conversation
  try {
    const turn = await runCompletion(active, finalRound)
    if (asked !== conversation) return
    authForced.value = false
    const pending = ingestTurn(turn)
    if (pending && pending.auto) {
      // Match desktop: clear busy before export/download, then continue.
      busy.value = false
      commitBatch(pending.batchId, false)
      await continueAfterTools()
    } else if (pending) {
      status.value = 'Review GUI actions, then Apply or Skip.'
    }
  } catch (err) {
    if (asked !== conversation) return
    if (err?.name === 'AbortError') {
      status.value = 'Stopped.'
      error.value = ''
      // Still surface Evidence wrap-up when the user stops mid follow-up.
      if (hasNewEvidence() && !hasProseAssistantReply() && !pendingBatchId.value) {
        completeFinalAssistantReply('')
      }
    } else {
      const errMsg = err?.message || String(err)
      const fresh = hasNewEvidence()
      if (fresh) completeFinalAssistantReply('')
      if (!(fresh && isEmptyAssistantMessageError(errMsg))) {
        const content = `(Error) ${errMsg}`
        if (!fresh) finalReply = content
        messages.value.push({ role: 'assistant', content })
        stampQueryComplete()
        setErrorStatus(errMsg)
        noteAuthError(errMsg)
      }
    }
  } finally {
    busy.value = false
    abortCtrl = null
    // Belt-and-suspenders: tools + Evidence with no prose and nothing to Apply.
    if (
      asked === conversation
      && hasNewEvidence()
      && !hasProseAssistantReply()
      && !pendingBatchId.value
    ) {
      completeFinalAssistantReply('')
    }
    await scrollLog()
  }
}

const onDraftEnter = unlessIme(() => send())

async function send(overrideQuery = null, overrideCtx = null) {
  const query = (overrideQuery != null ? String(overrideQuery) : draft.value).trim()
  if (!query || busy.value || !props.aiEnabled) return
  const skip = skipInterpretOnce
  skipInterpretOnce = false
  const hasConversation = messages.value.some(m => m && m.role === 'assistant')
  if (shouldConfirmInterpretedQuery(query, {
    alreadyInterpreted: skip,
    hasConversation,
  })) {
    messages.value.push({ role: 'user', content: query })
    draft.value = ''
    try {
      const raw = overrideCtx != null
        ? overrideCtx
        : await Promise.resolve(props.getContext())
      const ctx = normalizeAiContext(raw)
      const cursors = ctx.cursors || []
      let lo = null
      let hi = null
      if (cursors.length >= 2) {
        lo = Math.min(...cursors.map(Number))
        hi = Math.max(...cursors.map(Number))
      }
      const data = interpretInvestigationQuery(query, {
        findings: ctx.findings || [],
        cursorLo: lo,
        cursorHi: hi,
      })
      updateEvidenceFromToolResult('interpret_query', { ok: true, ...data })
      // Same as clicking Run investigation — free-form Ask must not stall
      // on the scope card with no model reply.
      activeTemplateId = 'investigate'
      skipInterpretOnce = true
      await send(interpretedRunPrompt(interpretedQuery || data), ctx)
    } catch (err) {
      status.value = err?.message || String(err)
    }
    await scrollLog()
    return
  }
  let nbContext = pendingNotebookContext
  pendingNotebookContext = ''
  if (!nbContext && props.notebookCollab && query === failedNotebook.query) {
    nbContext = failedNotebook.context // Send again after an error
  }
  messages.value.push({ role: 'user', content: query })
  draft.value = ''
  busy.value = true
  error.value = ''
  toolRound = 0
  lastAnalysisFindings = []
  evidenceAtQuestion = evidencePayload
  costAtQuestion = Number(costMeter.value?.model_time_s || 0)
  const asked = conversation
  const active = resolveAiSettings({ aiPreset: props.aiPreset, aiPresets: props.aiPresets })
  status.value = `Waiting for ${aiPresetInfo(active.preset).label} (${active.model})…`
  await scrollLog()

  abortCtrl = new AbortController()
  try {
    const front = props.getActiveTrace?.()
    const raw = overrideCtx != null
      ? overrideCtx
      : await Promise.resolve(props.getContext())
    const ctx = normalizeAiContext(raw)
    // §9 — the Notebook context is folded into the sent message only (never the
    // bubble). Fold it in *before* cloud privacy so its task names, notes and
    // annotations are redacted too (desktop redacts the whole query).
    const NB_SEP = '\n\n---\nInvestigation context (this is exactly what is shared):\n\n'
    const fullQuery = nbContext ? `${query}${NB_SEP}${nbContext}` : query
    const privacy = applyCloudPrivacy(ctx.findingsText || '', fullQuery, {
      taskNames: ctx.tasks,
      endpointIsLocal: isLocalAiHost(active.baseUrl),
      redactTaskNames: redactsTaskNames(active),
      sensitive: !!props.aiTraceSensitive,
      mapping: taskAliases,
    })
    if (privacy.blocked) {
      status.value = privacy.note || 'Cloud AI disabled.'
      messages.value.pop()
      return
    }
    askedTrace = front?.trace ? new WeakRef(front.trace) : null
    askedTraceName = front?.name || ''
    askedContext = { ...ctx }
    ctx.findingsText = privacy.findings_text || ctx.findingsText || ''
    taskAliases = privacy.mapping
    askedTasks = ctx.tasks
    askedTraceRange = { lo: ctx.timeMin, hi: ctx.timeMax }
    failedNotebook = { query: '', context: '' }
    const sentQuery = privacy.query || fullQuery
    const sepAt = nbContext ? sentQuery.indexOf(NB_SEP) : -1
    const sendQuery = sepAt >= 0 ? sentQuery.slice(0, sepAt) : (nbContext ? query : sentQuery)
    const shownQuery = restoreTaskNames(sendQuery, taskAliases, askedTasks)
    if (shownQuery !== query) {
      const last = messages.value[messages.value.length - 1]
      if (last && last.role === 'user') last.content = shownQuery
    }
    if (overrideCtx == null) refreshLoadedTabs()
    lastAnalysisFindings = Array.isArray(ctx.findings)
      ? ctx.findings.filter(f => f && typeof f === 'object')
      : []
    const mode = normalizeAiContextMode(props.aiContextMode)
    const invSummary = investigationContextSummary(evidencePayload)
    lastRequestContext = {
      mode: aiContextModeLabel(mode),
      language: String(props.responseLanguage || 'English'),
      scope: String(ctx.scope || 'Full Trace'),
      filters: Array.isArray(ctx.filters) ? ctx.filters.filter(Boolean) : [],
      findingCount: Array.isArray(ctx.findings) ? ctx.findings.length : 0,
      traceTimeUnit: String(ctx.traceTimeUnit || ''),
      privacy: privacyChipLabel.value,
      endpoint: authChipLabel.value,
      template: activeTemplateId || '',
      summary: invSummary || '',
    }
    const prior = chatMessages
    chatMessages = compactChatHistory([
      { role: 'system', content: buildAiSystemPrompt(props.responseLanguage, mode) },
      ...prior.filter(m => String(m.role || '') !== 'system'),
      {
        role: 'user',
        content: buildAiUserMessage(sentQuery, {
          findingsText: compactFindingsText(
            ctx.findingsText || '', mode, ctx.findings || null, {
              excludeTitles: focusTitlesFromSummary(invSummary),
            }),
          metrics: ctx.metrics || null,
          span: ctx.span || '',
          cores: ctx.cores ?? '',
          scope: ctx.scope || '',
          cursors: ctx.cursors || [],
          traceTimeUnit: ctx.traceTimeUnit || '',
          contextMode: mode,
          replyLanguage: props.responseLanguage || '',
        }),
      },
    ], mode, invSummary)
    const turn = await runCompletion(active)
    if (asked !== conversation) return
    authForced.value = false
    const pending = ingestTurn(turn)
    if (pending && pending.auto) {
      // Match desktop: clear busy before export/download, then continue.
      busy.value = false
      commitBatch(pending.batchId, false)
      await continueAfterTools()
    } else if (pending) {
      status.value = 'Review GUI actions, then Apply or Skip.'
    }
  } catch (err) {
    if (asked !== conversation) return
    if (err?.name === 'AbortError') {
      status.value = 'Stopped.'
      error.value = ''
    } else {
      const msg = err?.message || String(err)
      const fresh = hasNewEvidence()
      if (fresh) completeFinalAssistantReply('')
      if (!(fresh && isEmptyAssistantMessageError(msg))) {
        const content = `(Error) ${msg}`
        if (!fresh) finalReply = content
        messages.value.push({ role: 'assistant', content })
        stampQueryComplete()
        draft.value = query
        failedNotebook = { query, context: nbContext }
        setErrorStatus(`${msg} — prompt restored; Send to retry.`)
        noteAuthError(msg)
      }
    }
  } finally {
    busy.value = false
    abortCtrl = null
    refreshLoadedTabs()
    await scrollLog()
  }
}

watch(() => props.aiEnabled, (on) => {
  if (!on) status.value = ''
})

function onDocMouseDown(ev) {
  closeLogMenu()
  if (!moreOpen.value) return
  const t = ev.target
  if (templateRefEl(moreBtnEl.value)?.contains(t)) return
  if (templateRefEl(moreMenuEl.value)?.contains(t)) return
  closeMore()
}

function onDocKeyDown(ev) {
  if (ev.key !== 'Escape') return
  if (mermaidZoom.value) {
    closeMermaidZoom()
    ev.preventDefault()
    return
  }
  if (moreOpen.value) {
    closeMore()
    ev.preventDefault()
    return
  }
  closeLogMenu()
}

const panelDocument = computed(() => props.panelDocument || document)
watch(panelDocument, (doc, previous, onCleanup) => {
  const view = doc.defaultView
  doc.addEventListener('mousedown', onDocMouseDown)
  doc.addEventListener('keydown', onDocKeyDown)
  view?.addEventListener('resize', placeMoreMenu)
  onCleanup(() => {
    closeMore()
    closeLogMenu()
    endSplitDrag()
    doc.removeEventListener('mousedown', onDocMouseDown)
    doc.removeEventListener('keydown', onDocKeyDown)
    view?.removeEventListener('resize', placeMoreMenu)
  })
}, { immediate: true })

watch(messages, () => emit('sessionChange'), { deep: true })
watch(investigationPlan, () => emit('sessionChange'))


defineExpose({
  refreshLoadedTabs,
  refreshCoreAvailability,
  ask,
  askNotebook,
  askTemplate,
  askCompare,
  askValidateExperiment,
  onInvestigationMode,
  clear,
  dropUndo,
  resetPersonalizationState,
  saveConversationAs,
  scrollLog,
  investigationSnapshot,
  restoreInvestigation,
  addFindingToInvestigationCase,
  getEvidencePayload: () => evidencePayload,
  // Read-only bridge for the Notebook's per-step AssistancePanel (Idle/
  // Preparing/Ready/Failed/Canceled) — there is exactly one shared AI
  // request in flight app-wide (this component's own busy/error/status),
  // not a per-step concurrent-request system.
  requestStatus: () => ({ busy: busy.value, error: error.value, status: status.value }),
  cancelRequest: () => stop(),
  lastAssistantText: () => {
    for (let i = messages.value.length - 1; i >= 0; i -= 1) {
      const m = messages.value[i]
      if (m && m.role === 'assistant') return String(m.content || '')
    }
    return ''
  },
})
</script>

<style scoped>
.ai-panel {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  height: 100%;
  min-height: 0;
  padding: var(--sp-1h);
  box-sizing: border-box;
  font-size: var(--ui-font-size);
}
.ai-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
  flex-shrink: 0;
}
.ai-title { font-weight: 600; font-size: 1.08em; }
.ai-auth-chip {
  margin-left: var(--sp-1);
  background: transparent;
  color: var(--muted, #8b98a8);
  border: 1px solid var(--border, #3a4658);
  border-radius: var(--app-r-lg);
  padding: 1px var(--sp-2);
  font: inherit;
  font-size: 0.92em;
  white-space: nowrap;
  cursor: pointer;
}
.ai-auth-chip:hover {
  color: var(--fg, #dbe2ea);
  border-color: var(--accent, #5b9bd5);
}
.ai-auth-cta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.ai-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1h);
  flex-shrink: 0;
}
.ai-toolbar-btn {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1h);
  max-width: 100%;
  min-height: 24px;
  padding: var(--sp-0h) var(--sp-2);
  border: 1px solid var(--border, #3a4658);
  border-radius: var(--app-r-md);
  background: transparent;
  color: var(--fg, #dbe2ea);
  font: inherit;
  font-size: 0.92em;
  cursor: pointer;
}
.ai-toolbar-btn:hover {
  border-color: var(--accent, #5b9bd5);
  color: var(--text, #e8eef7);
}
.ai-toolbar-lang {
  color: var(--muted, #8b98a8);
  font-weight: 500;
  max-width: 14em;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ai-nb-collab {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2h) var(--sp-3);
  margin: 0 0 var(--sp-1h);
  border: 1px solid var(--app-border-soft, var(--border));
  border-left: 3px solid var(--accent);
  border-radius: var(--app-r-lg);
  background: color-mix(in srgb, var(--accent) 7%, var(--panel-bg));
}
.ai-nb-collab-row {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  min-width: 0;
}
.ai-nb-collab-kicker {
  font-size: var(--type-micro);
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--fg-dim);
  flex-shrink: 0;
}
.ai-nb-collab-title {
  font-size: var(--type-body);
  font-weight: 650;
  color: var(--fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  flex: 1;
  min-width: 0;
}
.ai-nb-collab-x {
  background: none;
  border: none;
  color: var(--fg-dim);
  cursor: pointer;
  font-size: var(--type-body);
  padding: 0 var(--sp-0h);
  flex-shrink: 0;
}
.ai-nb-collab-x:hover { color: var(--fg); }
.ai-nb-collab-chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-1h);
}
.ai-nb-chip {
  font-size: var(--type-micro);
  line-height: 1.6;
  padding: 0 var(--sp-2);
  border-radius: var(--app-r-pill);
  border: 1px solid var(--app-border-soft, var(--border));
  background: var(--panel-bg);
  color: var(--fg-dim);
  max-width: 100%;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.ai-nb-chip.warn {
  color: var(--semantic-warning, #e67e22);
  border-color: color-mix(in srgb, var(--semantic-warning, #e67e22) 45%, var(--border));
  font-weight: 600;
}
.ai-nb-collab-disclose {
  align-self: flex-start;
  background: none;
  border: none;
  padding: 0;
  color: var(--accent);
  font-size: var(--type-meta);
  font-weight: 600;
  cursor: pointer;
}
.ai-nb-collab-digest {
  font-size: var(--type-meta);
  line-height: 1.55;
  color: var(--fg);
  max-height: 220px;
  overflow-y: auto;
  padding: var(--sp-2) var(--sp-2h);
  border-radius: var(--app-r-lg);
  background: var(--panel-bg);
  border: 1px solid var(--app-border-soft, var(--border));
}
.ai-nb-collab-digest :where(p, ul) { margin: 0 0 var(--sp-1h); }
.ai-nb-collab-digest ul { padding-left: var(--sp-4h); }
.ai-nb-collab-digest li { margin: 1px 0; }
.ai-lang-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.35);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 80;
}
.ai-lang-dialog {
  background: var(--panel-bg, #1e1e1e);
  color: var(--fg, #ddd);
  border: 1px solid var(--border, #444);
  border-radius: var(--app-r-lg);
  padding: var(--sp-4);
  min-width: 280px;
  max-width: 90vw;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
}
.ai-lang-dialog h3 {
  margin: 0 0 var(--sp-2);
  font-size: var(--type-xl);
}
.ai-lang-dialog p {
  margin: 0 0 var(--sp-2h);
  font-size: var(--type-body);
  color: var(--muted, #999);
}
.ai-pick-label {
  display: block;
  font-size: var(--type-meta);
  margin: 0 0 var(--sp-1);
  color: var(--muted, #999);
}
.ai-pick-error {
  margin: var(--sp-2) 0 0;
  font-size: var(--type-body);
  color: #c0392b;
}
.ai-lang-select {
  width: 100%;
  box-sizing: border-box;
  margin-bottom: var(--sp-3);
  padding: var(--sp-1h) var(--sp-2);
  border-radius: var(--app-r-sm);
  border: 1px solid var(--border, #555);
  background: var(--input-bg, #2a2a2a);
  color: inherit;
}
.ai-lang-actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--sp-2);
  align-items: center;
}
.ai-link-btn {
  background: transparent;
  border: none;
  color: var(--accent, #2a6fb2);
  cursor: pointer;
  font: inherit;
  font-size: inherit;
  padding: var(--sp-0h) var(--sp-1h);
}
.ai-link-btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}
.ai-empty-hint {
  display: block;
  margin-top: var(--sp-2);
  font-size: 0.92em;
  color: var(--muted, #8a96a8);
  line-height: 1.35;
}
.ai-empty-hint code {
  font-size: 0.9em;
  background: rgba(127, 127, 127, 0.15);
  padding: 0 var(--sp-1);
  border-radius: var(--app-r-xs);
}
.ai-section-label {
  font-weight: 600;
  font-size: inherit;
}
/* One dynamic chip row: wraps to at most two lines at narrow width. */
.ai-templates {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1);
  flex-shrink: 0;
}
.ai-tpl-btn {
  max-width: 100%;
  min-width: 0;
  min-height: 28px; /* Desktop `_AI_CHIP_MIN_HEIGHT` */
  padding: var(--sp-1) var(--sp-2);
  line-height: 1.3;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  text-align: left;
  box-sizing: border-box;
}
.ai-more-wrap {
  position: relative;
  flex-shrink: 0;
}
.ai-more-menu {
  z-index: 10100;
  min-width: 168px;
  overflow-y: auto;
  padding: var(--sp-1);
  background: var(--panel, #1a2230);
  border: 1px solid var(--border, #3a4658);
  border-radius: var(--app-r-md);
  box-shadow: 0 8px 28px rgba(0, 0, 0, 0.6);
  display: flex;
  flex-direction: column;
}
.ai-more-menu-wide {
  display: grid;
  grid-template-columns: repeat(2, minmax(168px, 1fr));
  min-width: min(360px, calc(100vw - 16px));
  max-width: min(520px, calc(100vw - 16px));
  gap: 0 var(--sp-2);
}
.ai-more-col {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.ai-more-heading {
  font-size: var(--type-meta);
  font-weight: 600;
  color: var(--muted, #8a96a8);
  padding: var(--sp-1h) var(--sp-2h) var(--sp-0h);
}
.ai-more-item {
  appearance: none;
  background: none;
  border: none;
  border-radius: var(--app-r-sm);
  color: inherit;
  cursor: pointer;
  font: inherit;
  font-size: inherit;
  text-align: left;
  padding: var(--sp-1h) var(--sp-2h);
}
.ai-more-item:hover:not(:disabled) {
  background: rgba(91, 155, 213, 0.18);
}
.ai-more-item:disabled,
.ai-more-item.gray {
  color: var(--muted, #8a96a8);
  opacity: 1;
  cursor: not-allowed;
}
.ai-plan-status {
  flex-shrink: 0;
  font-size: 0.85em;
  color: var(--muted, #8a96a8);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  padding: 1px 0;
  line-height: 1.3;
}
.ai-guide {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1h);
  padding: 0 0 var(--sp-1h);
}
/* Segmented progress rail: a filled tick above each stage label,
   done / current / upcoming states. */
.ai-guide-stepper {
  display: flex;
  align-items: flex-start;
  gap: 0;
  color: var(--muted, #8a96a8);
}
.ai-guide-step {
  flex: 1;
  min-width: 0;
  background: transparent;
  border: none;
  padding: var(--sp-1) var(--sp-0h) 0;
  cursor: pointer;
  font: inherit;
  font-size: var(--type-micro);
  letter-spacing: 0.01em;
  text-align: center;
  color: var(--muted, #8a96a8);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ai-guide-tick {
  display: block;
  height: 3px;
  border-radius: var(--app-r-xs);
  margin-bottom: var(--sp-1h);
  background: var(--border, #3a4658);
}
.ai-guide-step.done { color: #2e7d57; }
.ai-guide-step.done .ai-guide-tick { background: #2e7d57; }
.ai-guide-step.now {
  color: var(--fg, #1E1E1E);
  font-weight: 600;
}
.ai-guide-step.now .ai-guide-tick { background: var(--accent, #5b9bd5); }
.ai-verify-hint {
  font-size: var(--type-meta);
  color: var(--muted, #8a96a8);
}
.ai-start-inv {
  font-size: var(--type-body);
  color: var(--muted, #8a96a8);
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--sp-1h);
}
.ai-issue-card {
  font-size: var(--type-body);
  padding: var(--sp-1) var(--sp-1h);
  border: 1px solid var(--border, #3a4658);
  border-radius: var(--app-r-md);
  white-space: pre-line;
  color: var(--fg, #dbe2ea);
}
.ai-estimate-banner {
  font-size: var(--type-meta);
  color: #e6d48a;
  background: #2a2418;
  border: 1px solid #c9a227;
  border-radius: var(--app-r-sm);
  padding: var(--sp-1) var(--sp-2);
}
.ai-tpl-btn, .ai-btn {
  font: inherit;
  font-size: inherit;
  padding: var(--sp-1h) var(--sp-2);
  border-radius: var(--app-r-md);
  border: 1px solid var(--border, #3a4658);
  background: var(--panel-btn-bg, #243044);
  color: var(--text, #e8eef7);
  cursor: pointer;
  text-align: left;
}
.ai-tpl-btn:disabled, .ai-btn:disabled {
  color: var(--muted, #8a96a8);
  background: var(--panel-inset, #1a2230);
  border-color: var(--border, #3a4658);
  opacity: 1;
  cursor: not-allowed;
}
.ai-tpl-btn.gray:disabled {
  color: var(--muted, #8a96a8);
}
.ai-tpl-btn.suggested:not(:disabled) {
  outline: 1px solid var(--accent, #2a6fb2);
  outline-offset: 1px;
}
.ai-tpl-prereq {
  margin: var(--sp-0h) 0 0;
  font-size: var(--type-meta);
  color: #b08900;
  line-height: 1.35;
}
.ai-view-context {
  margin-top: var(--sp-1);
  font-size: var(--type-meta);
}
.ai-tpl-btn:hover:not(:disabled), .ai-btn:hover:not(:disabled) {
  border-color: var(--accent, #2a6fb2);
}
.ai-btn.primary {
  background: var(--accent, #2a6fb2);
  border-color: var(--accent, #2a6fb2);
  color: #fff;
  font-weight: 600;
}
.ai-btn.primary:disabled {
  background: #555555;
  border-color: #555555;
  color: #bbbbbb;
}
.ai-log {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid var(--border, #3a4658);
  border-radius: var(--app-r-lg);
  padding: var(--sp-2);
  background: var(--panel-inset, #1a2230);
  font-size: inherit;
  line-height: 1.4;
}
.ai-split {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.ai-split-top {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.ai-split-handle {
  height: 6px;
  flex: 0 0 6px;
  margin-top: var(--sp-0h);
  cursor: row-resize;
  position: relative;
  background: transparent;
}
.ai-split-handle::before {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  top: 2px;
  height: 2px;
  background: transparent;
  transition: background 0.12s ease;
}
.ai-split-handle:hover::before {
  background: color-mix(in srgb, var(--accent) 50%, var(--border));
}
.ai-split-bottom {
  flex: 0 0 auto;
  min-height: 64px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.ai-ctx-menu {
  position: fixed;
  z-index: 10100;
  min-width: 168px;
  max-height: calc(100vh - 16px);
  overflow-y: auto;
  padding: var(--sp-1);
  background: var(--panel, #1a2230);
  border: 1px solid var(--border, #3a4658);
  border-radius: var(--app-r-md);
  box-shadow: 0 8px 28px rgba(0, 0, 0, 0.6);
  display: flex;
  flex-direction: column;
}
.ai-ctx-item {
  appearance: none;
  background: none;
  border: none;
  border-radius: var(--app-r-sm);
  color: inherit;
  cursor: pointer;
  font: inherit;
  font-size: inherit;
  padding: var(--sp-1h) var(--sp-2h);
  text-align: left;
  white-space: nowrap;
}
.ai-ctx-item:hover:not(:disabled) { background: rgba(91, 155, 213, 0.22); }
.ai-ctx-item:disabled { color: var(--muted, #8a96a8); cursor: default; }
.ai-ctx-sep {
  border-top: 1px solid var(--border, #3a4658);
  margin: var(--sp-1) var(--sp-0h);
}
.ai-empty { color: var(--muted, #8a96a8); }
.ai-intent-context {
  margin-bottom: var(--sp-2);
  font-size: var(--type-meta);
  line-height: 1.45;
  color: var(--muted, #8a96a8);
}
.ai-intent-prompt {
  margin: var(--sp-1) 0 var(--sp-2);
  font-size: var(--type-body);
  font-weight: 600;
  color: var(--fg, #dbe2ea);
}
.ai-intent-group { margin-bottom: var(--sp-2); }
.ai-intent-group-label {
  font-size: var(--type-meta);
  color: var(--muted, #8a96a8);
  margin-bottom: var(--sp-1);
}
.ai-intent-chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.ai-chip {
  cursor: pointer;
  border: 1px solid var(--border, #3a4658);
  background: transparent;
  color: var(--fg, #dbe2ea);
  border-radius: var(--app-r-sm);
  padding: var(--sp-1) var(--sp-2);
  font-size: var(--type-meta);
}
.ai-chip:hover:not(:disabled) {
  border-color: var(--accent, #2a6fb2);
}
.ai-chip:disabled { opacity: 0.45; cursor: default; }
.ai-msg {
  margin: 0 0 var(--sp-3);
  display: flex;
  flex-direction: column;
}
/* "Your prompt" hugs the right; "AI Assistant" stays left. */
.ai-msg.user { align-items: flex-end; }
.ai-msg.user .ai-msg-body { max-width: 88%; }
.ai-msg.ai-msg-flash {
  outline: 2px solid var(--accent, #5b9bd5);
  border-radius: var(--app-r-md);
  background: color-mix(in srgb, var(--accent, #5b9bd5) 18%, transparent);
}
.ai-msg + .ai-msg {
  padding-top: var(--sp-3);
  border-top: 1px solid #2b3442;
}
.ai-msg-role {
  font-weight: 700;
  font-size: var(--type-meta);
  margin-bottom: var(--sp-1);
}
.ai-msg.user .ai-msg-role { color: #6ea8e0; }
.ai-msg.assistant .ai-msg-role { color: #6fbf9a; }
.ai-msg.evidence .ai-msg-role { color: #8a96a8; }
.ai-ev-panel {
  margin: 0;
}
.ai-ev-panel-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  margin-bottom: var(--sp-1);
}
.ai-ev-panel-head .ai-msg-role {
  margin-bottom: 0;
  font-size: var(--type-body);
  font-weight: 700;
  letter-spacing: 0.01em;
}
.ai-ev-panel-toggle {
  flex: 0 0 auto;
  border: 1px solid #3a4658;
  border-radius: var(--app-r-sm);
  background: #1a2230;
  color: #8a96a8;
  font-size: var(--type-lg);
  font-weight: 700;
  line-height: 1;
  min-width: 26px;
  padding: var(--sp-1) var(--sp-2);
  cursor: pointer;
  white-space: nowrap;
}
.ai-ev-panel-toggle:hover {
  color: #c5d0dc;
  border-color: #5b9bd5;
}
.ai-ev-panel .ai-msg-body {
  margin-top: 0;
}
.ai-msg-body {
  border-radius: 0 var(--app-r-lg) var(--app-r-lg) 0;
  padding: var(--sp-2) var(--sp-2h);
  border: 1px solid #3a4658;
  border-left-width: 3px;
  user-select: text;
}
.ai-msg.user .ai-msg-body {
  color: var(--ai-user-fg, #e8eef7);
  background: var(--ai-user-bg, #1e3348);
  border-left-color: #5b9bd5;
}
.ai-msg.assistant .ai-msg-body {
  color: var(--ai-asst-fg, #d5e4f7);
  background: var(--ai-asst-bg, #1a2620);
  border-left-color: #3d9a72;
}
.ai-msg.evidence .ai-msg-body {
  color: var(--ai-ev-fg, #c5d0dc);
  background: var(--ai-ev-bg, #1f2430);
  border-left-color: #8a96a8;
}
.ai-msg-body.markdown :deep(h1),
.ai-msg-body.markdown :deep(h2),
.ai-msg-body.markdown :deep(h3),
.ai-msg-body.markdown :deep(h4) {
  margin: var(--sp-2) 0 var(--sp-1);
  font-size: var(--type-lg);
  font-weight: 600;
  line-height: 1.3;
}
.ai-msg-body.markdown :deep(h1) { font-size: var(--type-xl); }
.ai-msg-body.markdown :deep(h2) { font-size: var(--type-xl); }
.ai-msg-body.markdown :deep(p) { margin: var(--sp-1) 0; }
.ai-msg-body.markdown :deep(ul),
.ai-msg-body.markdown :deep(ol) {
  margin: var(--sp-1) 0 var(--sp-1) 1.2em;
  padding: 0;
}
.ai-msg-body.markdown :deep(li) { margin: var(--sp-0h) 0; }
.ai-msg-body.markdown :deep(pre) {
  margin: var(--sp-1h) 0;
  padding: var(--sp-2);
  border-radius: var(--app-r-md);
  border: 1px solid var(--border, #3a4658);
  background: var(--ai-md-td-bg, rgba(0, 0, 0, 0.25));
  overflow-x: auto;
  white-space: pre-wrap;
  font-size: var(--type-meta);
}
.ai-msg-body.markdown :deep(code) {
  font-family: ui-monospace, Menlo, Consolas, monospace;
  font-size: var(--type-meta);
}
.ai-msg-body.markdown :deep(p code),
.ai-msg-body.markdown :deep(li code) {
  background: rgba(127, 127, 127, 0.18);
  padding: 1px var(--sp-1);
  border-radius: var(--app-r-xs);
}
.ai-msg-body.markdown :deep(blockquote) {
  margin: var(--sp-1h) 0;
  padding: var(--sp-1) var(--sp-2h);
  border-left: 3px solid var(--accent, #5b9bd5);
  color: var(--muted, #a8b4c4);
}
.ai-msg-body.markdown :deep(hr) {
  border: none;
  border-top: 1px solid var(--border, #3a4658);
  margin: var(--sp-2) 0;
}
.ai-msg-body.markdown :deep(table.ai-md-table) {
  width: 100%;
  border-collapse: collapse;
  margin: var(--sp-2) 0;
  font-size: var(--type-body);
  overflow-x: auto;
}
.ai-msg-body.markdown :deep(table.ai-md-table th),
.ai-msg-body.markdown :deep(table.ai-md-table td) {
  border: 1px solid var(--border, #3a4658);
  padding: var(--sp-1) var(--sp-2);
  vertical-align: top;
}
.ai-msg-body.markdown :deep(table.ai-md-table th) {
  background: var(--ai-md-th-bg, #243044);
  color: var(--ai-md-th-fg, #e8eef6);
  font-weight: 600;
}
.ai-msg-body.markdown :deep(table.ai-md-table td) {
  background: var(--ai-md-td-bg, #1a2230);
  color: var(--ai-md-td-fg, #dbe2ea);
}
.ai-msg-body :deep(.ai-jump),
.ai-msg-body.markdown :deep(a) {
  color: var(--accent, #5b9bd5);
  text-decoration: underline;
  cursor: pointer;
}
.ai-ev-panel-body.markdown :deep(p > strong:only-child) {
  font-size: var(--type-lg);
  font-weight: 600;
  color: #dce4ee;
}
.ai-msg-body.markdown :deep(details.ai-ev-fold) {
  border-radius: var(--app-r-md);
  padding: var(--sp-0h) var(--sp-2) var(--sp-1);
  border: 1px solid var(--border, #3a4658);
}
.ai-msg-body.markdown :deep(details.ai-ev-fold-l1),
.ai-msg-body.markdown :deep(details.ai-ev-fold:not(.ai-ev-fold-l2)) {
  margin: var(--sp-2) 0 var(--sp-1);
}
.ai-msg-body.markdown :deep(details.ai-ev-fold-l1 > summary),
.ai-msg-body.markdown :deep(details.ai-ev-fold:not(.ai-ev-fold-l2) > summary) {
  cursor: pointer;
  font-weight: 600;
  font-size: var(--type-body);
  color: #c5d0dc;
  padding: var(--sp-1h) 0;
  list-style: none;
}
.ai-msg-body.markdown :deep(details.ai-ev-fold-l2) {
  margin: var(--sp-1) 0 var(--sp-1) var(--sp-2h);
  border-color: #2f3848;
  border-radius: var(--app-r-sm);
  padding: 1px var(--sp-1h) var(--sp-1);
  background: rgba(0, 0, 0, 0.06);
}
.ai-msg-body.markdown :deep(details.ai-ev-fold-l2 > summary) {
  cursor: pointer;
  font-weight: 600;
  font-size: var(--type-meta);
  color: #a8b4c4;
  padding: var(--sp-1) 0;
  list-style: none;
}
.ai-msg-body.markdown :deep(details.ai-ev-fold > summary::-webkit-details-marker) {
  display: none;
}
.ai-msg-body.markdown :deep(details.ai-ev-fold > summary::before) {
  content: '▸ ';
  display: inline-block;
}
.ai-msg-body.markdown :deep(details.ai-ev-fold[open] > summary::before) {
  content: '▾ ';
}
.ai-msg-body.markdown :deep(.ai-ev-fold-body) {
  padding: var(--sp-0h) 0 var(--sp-1h);
  font-size: var(--type-body);
  line-height: 1.45;
}
.ai-msg-body.markdown :deep(.ai-ev-fold-body details.ai-ev-fold-l2 .ai-ev-fold-body) {
  font-size: var(--type-meta);
}
.ai-tool-card {
  margin-top: var(--sp-2);
  padding: var(--sp-2) var(--sp-2h);
  border-left: 3px solid #c9a227;
  background: var(--ai-tool-bg, #2a2418);
  color: var(--ai-tool-fg, #e6d48a);
  border-radius: 0 var(--app-r-md) var(--app-r-md) 0;
  font-size: var(--type-body);
}
.ai-tool-fold {
  margin: 0;
}
.ai-tool-fold > summary {
  cursor: pointer;
  font-weight: 600;
  list-style: none;
}
.ai-tool-fold > summary::-webkit-details-marker { display: none; }
.ai-tool-fold > summary::before {
  content: '▸ ';
  color: #8b98a8;
}
.ai-tool-fold[open] > summary::before { content: '▾ '; }
.ai-tool-card p { margin: var(--sp-0h) 0; }
.ai-tool-detail { margin: var(--sp-1) 0 var(--sp-1) 1.1em; }
.ai-tool-detail:first-of-type { margin-top: var(--sp-1h); }
.ai-tool-params {
  color: #8b98a8;
  font-size: var(--type-meta);
  font-family: var(--font-mono, ui-monospace, monospace);
  word-break: break-word;
  margin-left: 1.4em !important;
}
.ai-tool-st { color: #8b98a8; }
.ai-tool-done {
  color: #8b98a8;
  opacity: 0.85;
}
.ai-analysis-line {
  margin: var(--sp-1) 0 var(--sp-1h);
  font-size: var(--type-body);
  color: var(--muted-fg, #8b98a8);
  font-weight: 600;
}
.ai-tool-card.ai-tool-usage {
  padding: var(--sp-1h) var(--sp-2h);
}
.ai-tool-usage .ai-tool-detail { margin: var(--sp-1) 0 var(--sp-1) 1.1em; }
.ai-tool-usage-brief {
  margin: 1px 0 var(--sp-1) 0 !important;
  color: #8b98a8;
  font-size: var(--type-meta);
}
.ai-tool-fail {
  margin: var(--sp-0h) 0 var(--sp-1h) 1.2em;
  color: #8b98a8;
  font-size: var(--type-meta);
}
.ai-tool-actions {
  display: flex;
  gap: var(--sp-2);
  margin-top: var(--sp-1h);
}
.ai-tool-bar {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1h);
  align-items: center;
  flex-shrink: 0;
}
.ai-msg-body :deep(.ai-mermaid) {
  margin: var(--sp-2) 0;
  overflow-x: auto;
}
.ai-msg-body :deep(.ai-mermaid-zoom) {
  cursor: zoom-in;
  display: inline-block;
  text-decoration: none;
}
.ai-msg-body :deep(.ai-mermaid-svg svg),
.ai-msg-body :deep(.ai-mermaid-img) {
  max-width: 100%;
  height: auto;
  border-radius: var(--app-r-sm);
}
.ai-msg-body :deep(.ai-mermaid-links) {
  margin: var(--sp-1) 0 0;
  font-size: var(--type-meta);
}
.ai-mermaid-overlay {
  position: fixed;
  inset: 0;
  z-index: 80;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--sp-5);
  background: rgba(0, 0, 0, 0.65);
}
.ai-mermaid-zoom-dialog {
  max-width: min(1100px, 96vw);
  max-height: 92vh;
  overflow: auto;
  background: var(--panel-bg, #F7F9FC);
  border: 1px solid var(--border, #DDDDDD);
  border-radius: var(--app-r-lg);
  padding: var(--sp-3) var(--sp-4);
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.45);
}
.ai-mermaid-zoom-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  margin-bottom: var(--sp-2);
  color: var(--fg-dim, #666666);
  font-size: var(--type-body);
}
.ai-mermaid-zoom-body :deep(svg),
.ai-mermaid-zoom-body :deep(img) {
  display: block;
  max-width: none;
  width: min(1000px, 90vw);
  height: auto;
  transform: scale(var(--mm-scale, 1));
  transform-origin: top left;
  border-radius: var(--app-r-sm);
}
.ai-mermaid-zoom-links {
  margin: var(--sp-2h) 0 0;
  font-size: var(--type-body);
}
.ai-mermaid-zoom-links :deep(a) {
  color: var(--accent, #0066CC);
}
.ai-composer {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
}
.ai-input {
  width: 100%;
  height: 100%;
  box-sizing: border-box;
  resize: none;
  min-height: 64px;
  flex-shrink: 0;
  font-size: inherit;
  font-family: inherit;
  border-radius: var(--app-r-sm);
  border: 1px solid var(--border, #3a4658);
  background: var(--panel-inset, #1a2230);
  color: var(--text, #e8eef7);
  padding: var(--sp-1h) 44px var(--sp-1h) var(--sp-2);
}
.ai-composer-icons {
  position: absolute;
  right: 6px;
  bottom: 6px;
  display: flex;
  align-items: center;
  gap: var(--sp-1);
}
.ai-icon-btn {
  width: 28px;
  height: 28px;
  padding: 0;
  border: none;
  border-radius: var(--app-r-xl);
  background: transparent;
  color: var(--muted, #c5cdd8);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}
.ai-icon-btn:hover:not(:disabled) {
  background: var(--tb-btn-hover, #2a3544);
  color: var(--text, #e8eef7);
}
.ai-icon-btn.primary {
  background: #2a6fb2;
  color: #fff;
}
.ai-icon-btn.primary:hover:not(:disabled) {
  background: #1a5a9a;
}
.ai-icon-btn:disabled {
  cursor: default;
  opacity: 0.4;
}
.ai-icon-btn.primary:disabled {
  background: #555555;
  color: #bbbbbb;
  opacity: 1;
}
.ai-actions {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.ai-spacer { flex: 1; }
/* Status (left) + token/cost usage (right) share one line. */
.ai-status-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--sp-2);
  flex-shrink: 0;
  min-height: 1.2em;
  padding-top: var(--sp-0h);
  border-top: 1px solid var(--border, #3a4658);
}
.ai-status {
  flex: 1;
  min-width: 0;
  font-size: 0.92em;
  color: var(--muted, #8a96a8);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.ai-status.error { color: var(--destructive, #e07070); }
.ai-usage-bar {
  flex-shrink: 0;
  font-size: 0.85em;
  color: var(--muted, #8a96a8);
  white-space: nowrap;
}
</style>
