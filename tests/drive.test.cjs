const test = require('node:test')
const assert = require('node:assert/strict')
const vm = require('node:vm')
const fs = require('node:fs')

function harness() {
  const drive = { folder: null, enabled: false, files: {}, previous: [] }
  const sent = []
  const ctx = vm.createContext({
    window: {},
    db: { drive },
    selected: 'local1',
    send: (op, data) => sent.push(JSON.parse(JSON.stringify([op, data]))),
    mini: false,
    modal: '',
    $: () => null,
    toast: () => {},
    ico: () => '',
    date: String,
    bytesLabel: String,
    esc: (s) => String(s).replaceAll('<', '&lt;'),
    btn: (key) => '[' + key + ']',
  })
  for (const name of ['panels', 'drive'])
    vm.runInContext(fs.readFileSync(require.resolve('../ui/' + name + '.js'), 'utf8'), ctx)
  return { drive, sent, run: (s) => vm.runInContext(s, ctx) }
}
test('local OneDrive detection and selection require an explicit enable action', () => {
  const { drive, sent, run } = harness()
  run('window.driveReport({folders:[]})')
  assert.match(run('drivePane()'), /未检测到可用目录/)
  assert.doesNotMatch(run('drivePane()'), /driveEnable|driveLogin|driveId|应用程序/)
  run(
    "window.driveReport({folders:[{id:'p',label:'个人',path:'D:/OneDrive/GameVault'},{id:'b',label:'工作',path:'D:/OneDrive - work/GameVault'}]})",
  )
  const html = run('drivePane()')
  assert.equal(html.match(/driveEnable/g).length, 2)
  assert.match(html, /OneDrive - work/)
  assert.equal(sent.length, 0)
  run("driveAction('driveEnable','p')")
  assert.deepEqual(sent, [['drive', { op: 'enable', folder: 'p' }]])
  drive.folder = { id: 'p', label: '个人', path: 'D:/OneDrive/GameVault' }
  drive.enabled = true
  drive.previous.push({ label: '<div>', text: '</textarea><img>', at: 0 })
  assert.doesNotMatch(run('drivePane()'), /<img>/)
  run("driveAction('drivePause')")
  assert.deepEqual(sent.at(-1), ['drive', { op: 'pause' }])
  run('window.driveReport({folders:[]})')
  assert.doesNotMatch(run('drivePane()'), /driveSync|driveEnable/)
  assert.match(run('drivePane()'), /目录不可用/)
})
test('cloud download is bound to a game and never sends a restore command', () => {
  const { drive, sent, run } = harness()
  drive.folder = { id: 'p' }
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
