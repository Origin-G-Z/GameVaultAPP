const test = require('node:test')
const assert = require('node:assert/strict')
const vm = require('node:vm')
const fs = require('node:fs')

function harness() {
  const drive = { account: '', client: '', enabled: false, files: {}, previous: [] }
  const sent = []
  const input = { value: '', focus() {} }
  const ctx = vm.createContext({
    window: {},
    db: { drive },
    selected: 'local1',
    send: (op, data) => sent.push(JSON.parse(JSON.stringify([op, data]))),
    $: () => input,
    toast: () => {},
    ico: () => '',
    date: String,
    bytesLabel: String,
    esc: (s) => String(s).replaceAll('<', '&lt;'),
    btn: (key) => '[' + key + ']',
  })
  for (const name of ['panels', 'drive'])
    vm.runInContext(fs.readFileSync(require.resolve('../ui/' + name + '.js'), 'utf8'), ctx)
  return { drive, input, sent, run: (s) => vm.runInContext(s, ctx) }
}
test('login requires a public client ID and enablement is separate', () => {
  const { drive, input, sent, run } = harness()
  assert.match(run('drivePane()'), /driveLogin/)
  assert.equal(sent.length, 0)
  input.value = 'incorrect'
  run("driveAction('driveLogin')")
  assert.equal(sent.length, 0)
  input.value = '12345678-aaaa-1111-abcd-0123456789ab'
  run("driveAction('driveLogin')")
  assert.deepEqual(sent, [['drive', { op: 'login', client: input.value }]])
  const html = run("driveStatus={busy:true,code:'EXAMPLE',message:'等待授权'};drivePane()")
  assert.match(html, /EXAMPLE/)
  assert.match(html, /driveCancel/)
  drive.account = 'abc'
  assert.match(run('driveStatus={};drivePane()'), /driveEnable/)
  assert.equal(sent.length, 1)
  run("driveAction('driveEnable')")
  assert.deepEqual(sent.at(-1), ['drive', { op: 'enable' }])
  drive.enabled = true
  drive.previous.push({ label: '<div>', text: '</textarea><img>', at: 0 })
  assert.doesNotMatch(run('drivePane()'), /<img>/)
  run("driveAction('drivePause')")
  assert.deepEqual(sent.at(-1), ['drive', { op: 'pause' }])
})
test('cloud download is bound to a game and never sends a restore command', () => {
  const { drive, sent, run } = harness()
  drive.account = 'abc'
  drive.enabled = true
  drive.files.local1 = [{ name: 'file.bin', size: 20, stamp: 1000 }]
  assert.doesNotMatch(run("let g={id:'local1',backups:[]};driveArchive(g)"), /driveDownload/)
  assert.match(run("g.save='C:/test';driveArchive(g)"), /driveDownload/)
  run("driveAction('driveDownload','file.bin')")
  assert.deepEqual(sent, [['drive', { op: 'download', id: 'local1', name: 'file.bin' }]])
  assert.doesNotMatch(
    run("g.backups.push({source:g.save,cloud_file:'file.bin'});driveArchive(g)"),
    /driveDownload/,
  )
})
