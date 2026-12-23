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

export interface IpcInvoker {
  invoke<T>(command: IpcCommand, payload: Record<string, unknown>): Promise<T>;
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
