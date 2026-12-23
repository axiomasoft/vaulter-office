export const ALLOWED_IPC_COMMANDS = [
  "sessionDescribe",
  "openResource",
  "readChunk",
  "closeHandle",
  "checkpointDraft",
  "executeCommand",
  "getOperation",
  "startJob",
  "cancelJob",
  "subscribeEvents",
] as const;

export type IpcCommand = (typeof ALLOWED_IPC_COMMANDS)[number];

export interface SessionContext {
  windowId: string;
  sessionId: string;
  epoch: number;
  profileId: string;
  workspaceId: string;
}

export interface HandleDescriptor {
  token: string;
  displayName: string;
}

export type TabState =
  | "loading"
  | "clean"
  | "dirty"
  | "saving"
  | "conflict"
  | "recovering"
  | "sleeping"
  | "failed";

export interface TabSummary {
  tabId: string;
  resource: string;
  title: string;
  state: TabState;
  pinned: boolean;
  active: boolean;
  inCollab: boolean;
  pendingAck: boolean;
  isolated: boolean;
  crashCount: number;
  lastConfirmedAt: number | null;
}

export interface SearchCoordinate {
  kind: "page" | "block" | "range";
  locator: string;
}

export interface SearchResultItem {
  workspace: string;
  resource: string;
  title: string;
  path: string;
  kind: string;
  revision: number;
  nameOnly: boolean;
  snippet: string | null;
  coordinate: SearchCoordinate | null;
}

export interface IpcInvoker {
  invoke<T>(command: IpcCommand, payload: Record<string, unknown>): Promise<T>;
}

export interface NormalizedHostError {
  code: string;
  status: number;
  retryable: boolean;
  message: string;
}

export function normalizeHostError(error: unknown): NormalizedHostError {
  if (typeof error === "object" && error !== null) {
    const record = error as Record<string, unknown>;
    const status = typeof record.status === "number" ? record.status : 500;
    const code =
      typeof record.code === "string"
        ? record.code
        : typeof record.error_code === "string"
          ? record.error_code
          : status === 401 || status === 403
            ? "access.denied"
            : status === 408 || status === 504
              ? "request.timeout"
              : "host.error";
    const message = typeof record.message === "string" ? record.message : "Host operation failed";
    return {
      code,
      status,
      retryable: status === 408 || status === 429 || status === 503 || status === 504,
      message,
    };
  }
  return { code: "host.error", status: 500, retryable: false, message: String(error) };
}

export function assertSameEpoch(expectedEpoch: number, currentEpoch: number): void {
  if (expectedEpoch !== currentEpoch) {
    throw Object.assign(new Error("Session epoch changed"), {
      status: 409,
      code: "session.epoch_changed",
    });
  }
}

export class DesktopHostClient {
  constructor(private readonly invoker: IpcInvoker) {}

  sessionDescribe(ctx: SessionContext) {
    return this.invoker.invoke("sessionDescribe", { ctx });
  }

  openResource(ctx: SessionContext, displayName: string, rights: string) {
    return this.invoker.invoke<HandleDescriptor>("openResource", { ctx, displayName, rights });
  }

  readChunk(ctx: SessionContext, token: string, offset: number, length: number) {
    return this.invoker.invoke<{ data: Uint8Array; eof: boolean }>("readChunk", {
      ctx,
      token,
      offset,
      length,
    });
  }

  closeHandle(ctx: SessionContext, token: string) {
    return this.invoker.invoke<void>("closeHandle", { ctx, token });
  }

  checkpointDraft(ctx: SessionContext, draftId: string, contentHash: string) {
    return this.invoker.invoke<void>("checkpointDraft", { ctx, draftId, contentHash });
  }

  executeCommand(ctx: SessionContext, commandId: string, args: Record<string, unknown>) {
    return this.invoker.invoke<{ operationId: string }>("executeCommand", {
      ctx,
      commandId,
      args,
    });
  }

  getOperation(ctx: SessionContext, operationId: string) {
    return this.invoker.invoke<{ status: string; committed: boolean }>("getOperation", {
      ctx,
      operationId,
    });
  }

  startJob(ctx: SessionContext, kind: string, payload: Record<string, unknown>) {
    return this.invoker.invoke<{ jobId: string }>("startJob", { ctx, kind, payload });
  }

  cancelJob(ctx: SessionContext, jobId: string) {
    return this.invoker.invoke<void>("cancelJob", { ctx, jobId });
  }

  subscribeEvents(ctx: SessionContext, topic: string) {
    return this.invoker.invoke<{ subscriptionId: string }>("subscribeEvents", { ctx, topic });
  }
}
