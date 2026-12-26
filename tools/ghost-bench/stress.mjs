// Pass one or more stress-test CSV paths. Each file represents one run.
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';

if (process.argv.length < 3) throw Error('Expected at least one stress CSV');
console.log('run,ghosts,mode,frames,client_med_ms,frame_med_ms,p95_ms,max_ms,over_16_67_ms,over_33_33_ms,quads_med');
for (const path of process.argv.slice(2)) {
  const name = basename(path, '.csv');
  const [header,...lines] = readFileSync(path,'utf8').trim().split(/\r?\n/);
  if (header !== 'ghosts,mode,sample,client_ms,prepared_ms,total_ms,quads,draw_calls') throw Error('Invalid header in '+path);
  const runs = new Map();
  for (const line of lines) {
    const [count, mode,...fields] = line.split(',');
    const [sample,client,prep,total,quads,draws] = fields.map(Number);
    if (!runs.has(count)) runs.set(count, {still:[],redraw:[],move:[],drag:[]});
    const rows = runs.get(count)[mode];
    if (!Array.isArray(rows) || fields.length !== 6 || sample !== rows.length || !(+count > 0 && +count <= 10000) ||
        !fields.every(v => Number.isFinite(+v)) || !(total >= prep && prep >= client && client > 0 && quads > 0) ||
        draws < (mode === 'still' ? 0 : 1)) throw Error('Invalid sample '+line);
    rows.push({client,total,quads});
  }
  if (!runs.size) throw Error('No frames in '+path);
  for (const [count,modes] of runs) {
    const n = modes.move.length;
    if (modes.drag.length !== 120 || !n || modes.still.length !== 4*n || modes.redraw.length !== n) {
      throw Error('Incomplete stress test for '+count+' in '+path);
    }
    for (const [mode,rows] of Object.entries(modes)) {
      const ordered = k => rows.map(r => r[k]).sort((a,b) => a-b);
      const med = a => (a[(a.length-1)>>1] + a[a.length>>1])/2;
      const t = ordered('total');
      const times = [med(ordered('client')),med(t),t[Math.ceil(.95*t.length)-1],t.at(-1)];
      const excess = hz => t.filter(v => v>1000/hz).length;
      console.log([JSON.stringify(name),count,mode,t.length,...times.map(v=>v.toFixed(3)),excess(60),excess(30),med(ordered('quads'))].join(','));
    }
  }
}
