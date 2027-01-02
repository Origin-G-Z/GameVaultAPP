const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')
function view(enabled) {
  const notice = { hidden: true, innerHTML: '' }
  const context = vm.createContext({
    window: {},
    mini: false,
    db: { auto_update: enabled },
    $: (query) => (query === '#updateNotice' ? notice : null),
    esc: (s) => String(s).replaceAll('<', '&lt;'),
    date: String,
    ico: () => '',
    btn: (action) => '[' + action + ']',
  })
  vm.runInContext(fs.readFileSync(require.resolve('../ui/panels.js'), 'utf8'), context)
  return { notice, report: context.window.updateReport, run: (s) => vm.runInContext(s, context) }
}
const available = {
  automatic: true,
  current: '0.8.0',
  phase: 'available',
  release: { version: '0.9.0', notes: '<img src=x>', compatible: true, size: 4096 },
}
test('slow transfers show bytes even below 1 percent, allow cancellation and expose resume', () => {
  const ui = view(true)
  const progress = {
    ...available,
    phase: 'downloading',
    release: { ...available.release, size: 13000000 },
    percent: 0,
    received: 2048,
    speed: 410,
    attempt: 1,
    idle: 0,
  }
  ui.report(progress)
  const html = ui.run('updateResult()')
  assert.match(html, /2\.0 KB/)
  assert.match(html, /410 B\/s/)
  assert.match(html, /cancelUpdate/)
  ui.report({ ...progress, idle: 6 })
  assert.match(ui.run('updateResult()'), /6 秒未收到数据/)
  ui.report({ ...progress, idle: 5, attempt: 2 })
  assert.match(ui.run('updateResult()'), /手动重试/)
  ui.report({ ...progress, phase: 'available', resumable: true, error: '断开连接' })
  const paused = ui.run('updateResult()')
  assert.match(paused, /已保留 2\.0 KB/)
  assert.match(paused, /downloadUpdate/)
  assert.doesNotMatch(paused, /restartUpdate/)
  assert.match(ui.notice.innerHTML, /可继续下载/)
})
test('background installation is an independent preference, and ready messages reflect it', () => {
  const ui = view(false)
  assert.doesNotMatch(ui.run('updateOptions()'), /autoInstall/)
  ui.run('db.auto_update=true')
  assert.match(ui.run('updateOptions()'), /autoInstall/)
  ui.run('db.auto_install=true')
  ui.report({ ...available, phase: 'ready' })
  assert.match(ui.run('updateResult()'), /完全退出/)
  assert.equal(ui.notice.hidden, false)
  ui.report({ ...available, phase: 'ready', automatic: false })
  assert.doesNotMatch(ui.run('updateResult()'), /完全退出/)
})
test('only opt-in checks with an available release show a startup prompt', () => {
  const off = view(false)
  off.report(available)
  assert.ok(off.notice.hidden)
  const on = view(true)
  for (const phase of ['checking', 'empty', 'current', 'failed']) {
    on.report({ ...available, phase, release: null })
    assert.ok(on.notice.hidden)
  }
  on.report(available)
  assert.equal(on.notice.hidden, false)
  on.run('dismissUpdate()')
  on.report(available)
  assert.ok(on.notice.hidden)
})
test('manual checks, release text escaping, and installation require separate actions', () => {
  const manual = view(false)
  manual.report({ ...available, automatic: false })
  assert.ok(manual.notice.hidden)
  const html = manual.run('updateResult()')
  assert.ok(!html.includes('<img') && html.includes('downloadUpdate') && !html.includes('restartUpdate'))
  manual.report({ ...available, phase: 'ready', automatic: false })
  assert.ok(manual.run('updateResult()').includes('restartUpdate'))
  manual.report({ ...available, release: { ...available.release, compatible: false } })
  assert.ok(!manual.run('updateResult()').includes('downloadUpdate'))
})
