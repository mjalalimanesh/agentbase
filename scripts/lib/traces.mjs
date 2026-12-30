import { readFile } from 'node:fs/promises';
export const example = await readFile(new URL('../../packages/frontend/src/lib/examples/workflow.json',import.meta.url),'utf8');
export function traceClient(request,id) {
  const path = '/api/agentbase/projects/' + id + '/traces/v1';
  const post = (action,body,status = 200) => request(path + '/' + action, {method:'POST',body,status});
  return {
    path,
    list: () => request(path),
    preview: (batch,status) => post('preview',batch,status),
    store: (batch,review,status) => post('import',{batch,review,confirm:true},status),
    read: (project,id,status) => post('query',{project,id},status),
    remove: (project,{id,revision},status = 200) =>
      request(path,{method:'DELETE',body:{project,id,revision,confirm:true},status}),
  };
}
