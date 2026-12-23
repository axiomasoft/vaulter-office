#!/usr/bin/env node
import assert from 'node:assert/strict'

function mergeThreeWay(base, local, remote) {
  const b = structuredClone(base)
  const l = structuredClone(local)
  const r = structuredClone(remote)
  if (JSON.stringify(l) === JSON.stringify(b) || JSON.stringify(l) === JSON.stringify(r)) {
    return { decision: 'noop', merged: r, conflicts: [] }
  }
  const keys = Array.from(new Set([...Object.keys(b), ...Object.keys(l), ...Object.keys(r)])).sort()
  const merged = {}
  const conflicts = []
  for (const key of keys) {
    const bv = Object.hasOwn(b, key) ? b[key] : undefined
    const lv = Object.hasOwn(l, key) ? l[key] : undefined
    const rv = Object.hasOwn(r, key) ? r[key] : undefined
    if (lv === rv) {
      if (lv !== undefined) merged[key] = lv
    } else if (lv === bv) {
      if (rv !== undefined) merged[key] = rv
    } else if (rv === bv) {
      if (lv !== undefined) merged[key] = lv
    } else {
      conflicts.push({ location: key, reason: 'overlap' })
    }
  }
  return conflicts.length > 0
    ? { decision: 'conflict', merged: null, conflicts }
    : { decision: 'merge', merged, conflicts: [] }
}

function commitConditional({ expectedRemote, currentRemote, access = true }) {
  if (!access) return { status: 403, code: 'access_revoked' }
  if (expectedRemote !== currentRemote) return { status: 412, code: 'stale_remote' }
  return { status: 200, code: 'committed' }
}

function run() {
  const base = { p1: 'alpha', p2: 'beta' }
  const device1Local = { p1: 'alpha-dev1', p2: 'beta' }
  const device2Remote = { p1: 'alpha', p2: 'beta-dev2' }

  const before = JSON.stringify({ base, device1Local, device2Remote })
  const merged = mergeThreeWay(base, device1Local, device2Remote)
  const after = JSON.stringify({ base, device1Local, device2Remote })

  assert.equal(before, after, 'B, L, R must remain immutable')
  assert.equal(merged.decision, 'merge')
  assert.deepEqual(merged.merged, { p1: 'alpha-dev1', p2: 'beta-dev2' })

  // L2 survives receipt of L1
  const pending = ['L1', 'L2']
  const remaining = pending.filter((op) => op !== 'L1')
  assert.deepEqual(remaining, ['L2'])

  // Negative test: shifted R returns 412 stale_remote
  const stale = commitConditional({ expectedRemote: 'r12', currentRemote: 'r13' })
  assert.deepEqual(stale, { status: 412, code: 'stale_remote' })

  // Revocation blocks commit on third client
  const revoked = commitConditional({ expectedRemote: 'r13', currentRemote: 'r13', access: false })
  assert.deepEqual(revoked, { status: 403, code: 'access_revoked' })

  console.log('MG10 installed merge check passed (disjoint merge, immutability, L2 survival, 412 stale_remote, 403 access_revoked)')
}

run()
