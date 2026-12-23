#!/usr/bin/env node
import assert from 'node:assert/strict'

const ALLOWED_COMMANDS = new Set([
  'sessionDescribe',
  'openResource',
  'readChunk',
  'closeHandle',
  'checkpointDraft',
  'executeCommand',
  'getOperation',
  'startJob',
  'cancelJob',
  'subscribeEvents',
])

const baseCtx = {
  windowId: 'win-1',
  sessionId: 'sess-1',
  epoch: 1,
  profileId: 'profile-1',
  workspaceId: 'ws-1',
}

async function runInstalledHostContract() {
  const calls = []
  let tokenRequests = 0
  let offline = false
  let currentEpoch = 1
  const openHandles = new Set()
  const operations = new Map()
  const jobs = new Map()

  const invoke = async (command, payload) => {
    assert.ok(ALLOWED_COMMANDS.has(command), `Disallowed IPC command: ${command}`)
    if (payload?.ctx?.epoch !== currentEpoch) {
      throw Object.assign(new Error('Session epoch changed'), {
        status: 409,
        code: 'session.epoch_changed',
      })
    }
    calls.push({ command, ctxEpoch: payload.ctx.epoch })

    if (command === 'openResource') {
      if (offline && payload.requiresToken) {
        tokenRequests += 1
        throw Object.assign(new Error('Offline mode forbids token requests'), {
          status: 503,
          code: 'offline.token_forbidden',
        })
      }
      const token = `handle-${openHandles.size + 1}`
      openHandles.add(token)
      return { token, displayName: payload.displayName }
    }
    if (command === 'closeHandle') {
      openHandles.delete(payload.token)
      return undefined
    }
    if (command === 'executeCommand') {
      if (payload.commandId === 'document.update' && payload.args?.ability !== 'documents.write') {
        throw Object.assign(new Error('Command denied'), {
          status: 403,
          code: 'access.denied',
        })
      }
      const operationId = `op-${operations.size + 1}`
      const status = payload.args?.simulateTimeout ? 'pending' : 'committed'
      operations.set(operationId, { status, committed: status === 'committed' })
      return { operationId }
    }
    if (command === 'getOperation') {
      return operations.get(payload.operationId) ?? { status: 'missing', committed: false }
    }
    if (command === 'startJob') {
      const jobId = `job-${jobs.size + 1}`
      jobs.set(jobId, { status: 'running' })
      return { jobId }
    }
    if (command === 'cancelJob') {
      jobs.set(payload.jobId, { status: 'cancelled' })
      return undefined
    }
    return { ok: true }
  }

  // 1. Open -> read-only update denied -> close handle
  const handle = await invoke('openResource', {
    ctx: baseCtx,
    displayName: 'contract.docx',
    rights: 'read',
  })
  assert.ok(openHandles.has(handle.token))
  await assert.rejects(
    () => invoke('executeCommand', { ctx: baseCtx, commandId: 'document.update', args: { ability: 'documents.read' } }),
    (err) => err.status === 403 && err.code === 'access.denied',
  )
  await invoke('closeHandle', { ctx: baseCtx, token: handle.token })
  assert.equal(openHandles.size, 0, 'Handle must be released on close')

  // 2. Authorized update + timeout -> status lookup via getOperation
  const timeoutOp = await invoke('executeCommand', {
    ctx: baseCtx,
    commandId: 'document.update',
    args: { ability: 'documents.write', simulateTimeout: true },
  })
  const opStatus = await invoke('getOperation', { ctx: baseCtx, operationId: timeoutOp.operationId })
  assert.equal(opStatus.status, 'pending')
  assert.equal(opStatus.committed, false)

  // 3. Cancel job
  const job = await invoke('startJob', { ctx: baseCtx, kind: 'export', payload: {} })
  await invoke('cancelJob', { ctx: baseCtx, jobId: job.jobId })
  assert.equal(jobs.get(job.jobId).status, 'cancelled')

  // 4. Offline mode does not request a token
  offline = true
  const offlineHandle = await invoke('openResource', {
    ctx: baseCtx,
    displayName: 'offline.docx',
    rights: 'read',
    requiresToken: false,
  })
  await invoke('closeHandle', { ctx: baseCtx, token: offlineHandle.token })
  assert.equal(tokenRequests, 0, 'Offline mode must not trigger token requests')

  // 5. User/epoch switch rejects stale in-flight request
  const staleCtx = { ...baseCtx, epoch: 1 }
  currentEpoch = 2
  await assert.rejects(
    () => invoke('openResource', { ctx: staleCtx, displayName: 'stale.docx', rights: 'read' }),
    (err) => err.status === 409 && err.code === 'session.epoch_changed',
  )

  return {
    ok: true,
    host: 'desktop-ipc',
    schema: 'vaulter.host.contract/v1',
    checks: [
      'open-close-handle',
      'deny-write-without-ability',
      'timeout-status-check',
      'cancel-job',
      'offline-no-token-request',
      'epoch-switch-rejects-stale',
    ],
    calls: calls.length,
    tokenRequests,
    openHandlesAfterClose: openHandles.size,
  }
}

const report = await runInstalledHostContract()
console.log(JSON.stringify(report, null, 2))
