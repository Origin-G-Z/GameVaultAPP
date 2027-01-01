const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')

function harness(extra = {}) {
  const ctx = vm.createContext({
    window: {},
    document: { addEventListener() {} },
    setInterval() {},
    db: { sessions: [] },
    game: () => null,
    all: () => [],
    dur: String,
    ...extra,
  })
  const run = (s) => vm.runInContext(s, ctx)
  run(fs.readFileSync(require.resolve('../ui/journal.js'), 'utf8'))
  return { ctx, run }
}

test('local midnight splits a play session across leap day and respects date and game filters', () => {
  const { run } = harness()
  run(
    "const start=new Date(2024,1,28,23,45).getTime()/1000; const plays=[{start,id:'a',seconds:3600},{start,id:'b',seconds:1200}]",
  )
  const days = run('dailyTotals(plays,new Date(2024,1,28),new Date(2024,2,1))')
  assert.equal(days.get('2024-02-28').seconds, 1800)
  assert.equal(days.get('2024-02-29').seconds, 3000)
  assert.equal(days.get('2024-02-29').byGame.get('b'), 300)
  const only = run("dailyTotals(plays,new Date(2024,1,29),new Date(2024,2,1),'a')")
  assert.equal(only.size, 1)
  assert.equal(only.get('2024-02-29').seconds, 2700)
})
test('heatmap shows a rolling year by default and 366 days for 2024, with one keyboard target', () => {
  const { run } = harness()
  const empty = run('calendarBody()')
  assert.equal(empty.match(/class="heatCell /g).length, 365)
  assert.equal(empty.match(/tabindex="0"/g).length, 1)
  assert.match(empty, /当天没有游玩记录/)
  const full = run(
    "db.sessions=[{id:'a',start:new Date(2024,0,1,23).getTime()/1000,seconds:7200}]; heatYear=2024; calendarBody()",
  )
  assert.equal(full.match(/class="heatCell /g).length, 366)
  assert.equal(full.match(/class="heatCell level3/g).length, 2)
  assert.match(full, /最长连续 <b>2/)
})
test('theme boundaries and saturated artwork tints handle neutral pixels', () => {
  const { run } = harness()
  assert.equal(run('clockPalette(6)[0]'), 'day')
  assert.equal(run('clockPalette(17)[0]'), 'dusk')
  assert.equal(run('clockPalette(20)[0]'), 'night')
  assert.equal(run('artColor([112,112,112,255,0,255,0,0])'), '')
  assert.equal(run('artColor([255,0,0,255,0,200,0,255,0,240,0,255])'), 'hsl(120 90% 76%)')
})
test('metadata previews ignore stale lookups and never overwrite user text', () => {
  const fields = {
    '#info-developer': { value: '手填', maxLength: 180 },
    '#info-genres': { value: '', maxLength: 180 },
  }
  const { ctx, run } = harness({ modal: 'catalog', $: (s) => fields[s] || { value: '', maxLength: 180 } })
  run('lookupSerial=3')
  ctx.window.catalogResult(1, { genres: '旧结果' }, '')
  assert.equal(fields['#info-genres'].value, '')
  ctx.window.catalogResult(3, { developer: '覆盖', genres: '策略' }, '')
  assert.equal(fields['#info-developer'].value, '手填')
  assert.equal(fields['#info-genres'].value, '策略')
  assert.equal(run("tagsOf({tags:'策略、双人,策略',genres:'冒险，策略'}).join('/')"), '冒险/策略/双人')
})
