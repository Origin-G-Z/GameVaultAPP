const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')

function fixture() {
  const fields = {
    '#lensText': { value: '' },
    '#lensResult': { value: '' },
    '#lensStatus': { textContent: '' },
  }
  const calls = []
  const ctx = vm.createContext({
    document: { addEventListener() {} },
    window: {},
    TextEncoder,
    setInterval() {},
    $: (key) => fields[key],
    $$: () => [],
    send: (action, payload) => calls.push({ action, ...payload }),
  })
  const run = (s) => vm.runInContext(s, ctx)
  for (const name of ['journal', 'field', 'annual'])
    run(fs.readFileSync(require.resolve('../ui/' + name + '.js'), 'utf8'))
  return { fields, calls, run, ctx }
}

test('a session spanning New Year is split by local time without invented Steam history', () => {
  const { run } = fixture()
  run("const records=[{start:new Date(2025,11,31,23,45).getTime()/1000,seconds:3600,id:'a'}]")
  assert.equal(run('summarizeYear(records,2025).seconds'), 900)
  const next = run('summarizeYear(records,2026)')
  assert.equal(next.seconds, 2700)
  assert.equal(next.months[0], 2700)
  assert.equal(next.active, 1)
  assert.equal(next.sessions, 1)
  assert.equal(next.bestDay, '2026-01-01')
  assert.equal(run('summarizeYear([],2025).top.length'), 0)
})
test('yearly ranking accounts for leap days and independent device records', () => {
  const { run } = fixture()
  const r = run(
    "summarizeYear([{id:'a',start:new Date(2024,1,28,23,50).getTime()/1000,seconds:1800},{id:'b',remote:'other',start:new Date(2024,2,1,0,15).getTime()/1000,seconds:3600}],2024)",
  )
  assert.equal(r.longest, 3)
  assert.equal(r.top[0][0], 'b')
  assert.equal(r.seconds, 5400)
  assert.equal(r.marathon, 3600)
})
test('local recognition never sends a translation automatically, only the reviewed text is sent', () => {
  const { fields, calls, run, ctx } = fixture()
  ctx.window.translationResult(0, 'ocr', 'Original', '')
  assert.equal(fields['#lensText'].value, 'Original')
  assert.equal(calls.length, 0)
  fields['#lensText'].value = 'Edited text'
  run("lensAction('lensTranslate')")
  assert.deepEqual(calls[0], { action: 'translate', serial: 1, text: 'Edited text', from: 'en', to: 'zh-CN' })
  ctx.window.translationResult(0, 'translate', 'stale', '')
  assert.equal(fields['#lensResult'].value, '')
  ctx.window.translationResult(1, 'translate', '译文', '')
  assert.equal(fields['#lensResult'].value, '译文')
})
test('missing counters produce gaps and not fictitious zero data', () => {
  const { run } = fixture()
  assert.equal(run('graphPath([null,null],100)'), '')
  assert.equal(run('graphPath([5,null,10],100)').match(/M/g).length, 2)
  assert.equal(run('clockText(3735)'), '01:02:15')
})
