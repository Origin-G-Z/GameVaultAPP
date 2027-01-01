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
