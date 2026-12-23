export const TAB_STATES = [
  'loading',
  'clean',
  'dirty',
  'saving',
  'conflict',
  'recovering',
  'sleeping',
  'failed',
] as const;

export type TabState = (typeof TAB_STATES)[number];

export const ISOLATION_CRASH_THRESHOLD = 2;

export interface ViewSnapshot {
  generation: number;
  revisionId: number;
  scrollX: number;
  scrollY: number;
  zoom: number;
  focusTarget: string | null;
  selection: string | null;
}

export interface OpenMarker {
  tabId: string;
  resource: string;
  crashCount: number;
  isolated: boolean;
  safeFrameReady: boolean;
  checkpointReady: boolean;
  phase: string;
  lastErrorCode: string | null;
}

export interface TabEntry {
  tabId: string;
  resource: string;
  title: string;
  state: TabState;
  pinned: boolean;
  active: boolean;
  inCollab: boolean;
  pendingAck: boolean;
  favorite: boolean;
  view: ViewSnapshot;
  lastConfirmedAt: number | null;
  crashCount: number;
  isolated: boolean;
}

export function selectHibernationCandidates(tabs: TabEntry[], maxCount = Infinity): string[] {
  const candidates = tabs
    .filter(
      (t) =>
        !t.active &&
        !t.pinned &&
        !t.inCollab &&
        !t.pendingAck &&
        t.state === 'clean',
    )
    .map((t) => t.tabId)
    .sort();
  return candidates.slice(0, maxCount);
}

export function canCloseSilently(tab: TabEntry): boolean {
  return tab.state !== 'dirty' && tab.state !== 'saving' && tab.state !== 'conflict';
}

export function canEmitEditorCommand(tab: TabEntry): boolean {
  return tab.state !== 'sleeping' && tab.state !== 'loading' && tab.state !== 'failed';
}

export function resolveLaunchTargets(explicitFiles: string[], restoredTabs: TabEntry[]): string[] {
  if (explicitFiles.length > 0) {
    return explicitFiles;
  }
  return restoredTabs.filter((t) => !t.isolated).map((t) => t.resource);
}

export function createTabManager() {
  const tabs = new Map<string, TabEntry>();
  const markers = new Map<string, OpenMarker>();
  const drafts = new Map<string, string>();
  const emittedCommands: Array<{ tabId: string; command: string }> = [];

  function openTab(tabId: string, resource: string, title: string, revisionId = 1): TabEntry {
    const prev = markers.get(tabId);
    const crashCount = prev?.crashCount ?? 0;
    const isolated = crashCount >= ISOLATION_CRASH_THRESHOLD;

    markers.set(tabId, {
      tabId,
      resource,
      crashCount,
      isolated,
      safeFrameReady: false,
      checkpointReady: false,
      phase: isolated ? 'isolated' : 'opening',
      lastErrorCode: prev?.lastErrorCode ?? null,
    });

    const entry: TabEntry = {
      tabId,
      resource,
      title,
      state: isolated ? 'failed' : 'loading',
      pinned: false,
      active: false,
      inCollab: false,
      pendingAck: false,
      favorite: false,
      view: {
        generation: 0,
        revisionId,
        scrollX: 0,
        scrollY: 0,
        zoom: 1,
        focusTarget: null,
        selection: null,
      },
      lastConfirmedAt: null,
      crashCount,
      isolated,
    };
    tabs.set(tabId, entry);
    return entry;
  }

  function markReady(tabId: string, safeFrame: boolean, checkpoint: boolean): boolean {
    const marker = markers.get(tabId);
    if (!marker) return false;
    if (safeFrame) marker.safeFrameReady = true;
    if (checkpoint) marker.checkpointReady = true;
    if (marker.safeFrameReady && marker.checkpointReady) {
      markers.delete(tabId);
      const tab = tabs.get(tabId);
      if (tab && !tab.isolated) {
        tab.state = 'clean';
        tab.lastConfirmedAt = Date.now();
      }
      return true;
    }
    return false;
  }

  function recordCrash(tabId: string, phase: string, errorCode: string): boolean {
    const tab = tabs.get(tabId);
    const existing = markers.get(tabId);
    const marker: OpenMarker = existing ?? {
      tabId,
      resource: tab?.resource ?? '',
      crashCount: tab?.crashCount ?? 0,
      isolated: tab?.isolated ?? false,
      safeFrameReady: false,
      checkpointReady: false,
      phase,
      lastErrorCode: null,
    };
    marker.crashCount += 1;
    marker.phase = phase;
    marker.lastErrorCode = errorCode;
    marker.isolated = marker.crashCount >= ISOLATION_CRASH_THRESHOLD;
    markers.set(tabId, marker);

    if (tab) {
      tab.crashCount = marker.crashCount;
      tab.isolated = marker.isolated;
      if (marker.isolated) {
        tab.state = 'failed';
      }
    }
    return marker.isolated;
  }

  function saveDraft(tabId: string, payload: string): void {
    const tab = tabs.get(tabId);
    if (!tab) return;
    drafts.set(tabId, payload);
    tab.state = 'dirty';
  }

  function hibernateTab(tabId: string): boolean {
    const tab = tabs.get(tabId);
    if (!tab) return false;
    const eligible = selectHibernationCandidates([tab], 1);
    if (eligible.length === 0) return false;
    tab.view.generation += 1;
    tab.state = 'sleeping';
    return true;
  }

  function wakeTab(tabId: string, currentRevisionId: number, accessGranted: boolean): string {
    const tab = tabs.get(tabId);
    if (!tab) return 'not_found';
    if (!accessGranted) {
      tab.state = 'failed';
      return 'access_denied';
    }
    if (tab.view.revisionId !== currentRevisionId) {
      tab.state = 'conflict';
      return 'conflict';
    }
    tab.state = 'clean';
    return 'restored';
  }

  function emitCommand(tabId: string, command: string): boolean {
    const tab = tabs.get(tabId);
    if (!tab || !canEmitEditorCommand(tab)) return false;
    emittedCommands.push({ tabId, command });
    return true;
  }

  return {
    tabs,
    markers,
    drafts,
    emittedCommands,
    openTab,
    markReady,
    recordCrash,
    saveDraft,
    hibernateTab,
    wakeTab,
    emitCommand,
  };
}
