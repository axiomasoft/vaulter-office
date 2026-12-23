import { createMemoryHost } from '@vaulter/host';
import type { Node } from '@vaulter/vue';

const workspaceId = 'local';
const resourceId = 'note';
export const local = createMemoryHost({
  workspaceId, locale: 'ru', online: false,
  documents: [{
    workspaceId, resourceId, revision: '1', etag: '"note-1"',
    abilities: ['read', 'write'], content: [''],
  }],
});

export const note: Node = {
  id: resourceId, drive_id: workspaceId, parent_id: null, kind: 'document',
  name: 'Заметка', mime: null, extension: null, size_bytes: 0, sequence: 1,
  etag: '"note-1"', inherits_access: false, properties: {},
  created_at: new Date().toISOString(), created_by: null,
  updated_at: new Date().toISOString(), updated_by: null,
  content_modified_at: null, content_modified_by: null, trashed_at: null, trashed_by: null,
  sync_key: null, trash_root: false, presentation: null, viewer: { starred: false },
  scan_status: 'not_required', file: null, document: null,
  abilities: {
    view: true, download: true, edit: true, comment: false, create: false, move: false,
    copy: false, trash: false, restore: false, share: false, manage: false, delete: false,
  },
};

// Keep the component's conditional update protocol, with no network fallback.
export const localTransport: typeof fetch = async (url, init) => {
  if (!String(url).endsWith('/documents/note/content')) return Response.json({}, { status: 404 });
  if (init?.method === 'PUT') {
    const receipt = await local.host.commands.execute({
      v: 1, workspaceId, resourceId, operationId: crypto.randomUUID(), epoch: 1,
      baseRevision: new Headers(init.headers).get('If-Match'),
      kind: 'document.replaceSnapshot', payload: JSON.parse(String(init.body)),
    });
    if (receipt.status !== 'committed') {
      return Response.json({ message: receipt.status }, { status: receipt.status === 'conflict' ? 412 : 422 });
    }
  } else if (init?.method !== 'GET') {
    return Response.json({}, { status: 405 });
  }
  const head = await local.host.resources.open({ workspaceId, resourceId });
  return Response.json({ data: {
    content: head.content, etag: head.etag, type: 'richtext', schema_version: 1,
    state_version: 1 + local.writeAttempts(), revision_id: head.revision, collab_epoch: 0,
  } });
};
