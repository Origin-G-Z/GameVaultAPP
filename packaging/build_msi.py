"""Build an x64 per-user Windows Installer package with Python 3.12 on Windows."""
import hashlib
from pathlib import Path
import shutil
import tempfile
import tomllib
import uuid

import msilib as m
from msilib import schema

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / 'Cargo.toml').read_text('utf-8'))['package']['version']
EXE = ROOT / 'target/static/x86_64-pc-windows-msvc/release/gamevault.exe'
DIST = ROOT / 'dist'
NAME = f'GameVault-{VERSION}-x64.msi'
UPGRADE = '{BAF416FF-5BF2-40CD-9E6E-7C681E8CA8EB}'
PRODUCT = '{' + str(uuid.uuid5(uuid.UUID(UPGRADE), VERSION)).upper() + '}'
COMPONENT = '{F5395B42-B131-4584-A1E2-ED1A6A59ABCD}'


def build(path, cabinet):
    if not m.Win64 or not EXE.is_file():
        raise RuntimeError('Requires 64-bit Python 3.12 and a static x64 release build')
    db = m.init_database(str(path), schema, 'GameVault', PRODUCT, VERSION, 'GameVault')
    summary = db.GetSummaryInformation(8)
    summary.SetProperty(m.PID_PAGECOUNT, 500)
    summary.SetProperty(m.PID_TEMPLATE, 'x64;1033')
    # Long filenames, embedded cabinet, no elevation required.
    summary.SetProperty(m.PID_WORDCOUNT, 10)
    summary.SetProperty(m.PID_APPNAME, 'GameVault')
    summary.Persist()
    del summary

    def rows(table, *data):
        m.add_data(db, table, data)

    rows('Property', ('UpgradeCode', UPGRADE), ('INSTALLLEVEL', '1'),
         ('LIMITUI', '1'), ('ARPNOMODIFY', '1'), ('ARPPRODUCTICON', 'GameVault.ico'),
         ('SecureCustomProperties', 'GV_OLDER;GV_NEWER'))
    # Per-user context. Never enumerate or include the local user data directory.
    rows('Directory', ('TARGETDIR', None, 'SourceDir'),
         ('LocalAppDataFolder', 'TARGETDIR', '.'),
         ('AppPrograms', 'LocalAppDataFolder', 'Programs'),
         ('INSTALLDIR', 'AppPrograms', 'GAMEVA~1|GameVault'),
         ('ProgramMenuFolder', 'TARGETDIR', '.'),
         ('DesktopFolder', 'TARGETDIR', '.'))
    rows('Feature', ('Main', None, 'GameVault', None, 1, 1, 'INSTALLDIR', 0))
    rows('Component', ('Application', COMPONENT, 'INSTALLDIR', 256 | 4, None, 'UserPath'))
    rows('Registry', ('UserPath', 1, r'Software\GameVault', 'InstallPath', '[INSTALLDIR]', 'Application'))
    rows('FeatureComponents', ('Main', 'Application'))
    rows('File', ('GameVault.exe', 'Application', 'GAMEVA~1.EXE|GameVault.exe',
                  EXE.stat().st_size, VERSION + '.0', '1033', 512 | 16384, 1))
    # Store only the icon in the MSI's icon table, not another copy of the EXE.
    icons = list(EXE.parent.glob('build/gamevault-*/out/app.ico'))
    icon = max(icons, key=lambda f: f.stat().st_mtime)
    rows('Icon', ('GameVault.ico', m.Binary(str(icon))))
    for directory in ('DesktopFolder', 'ProgramMenuFolder'):
        rows('Shortcut', ('Launch' + directory, directory, 'GAMEVA~1|GameVault',
              'Application', '[#GameVault.exe]', None, 'GameVault', None, None, None, 1, 'INSTALLDIR'))
    rows('RemoveFile', ('EmptyInstallFolder', 'Application', None, 'INSTALLDIR', 2))
    rows('Upgrade', (UPGRADE, None, VERSION, None, 1, None, 'GV_OLDER'),
         (UPGRADE, VERSION, None, None, 2, None, 'GV_NEWER'))
    rows('LaunchCondition', ('Installed OR VersionNT64', 'GameVault requires 64-bit Windows.'),
         ('Installed OR NOT GV_NEWER', 'A newer GameVault version is already installed.'))
    cost = [('CostInitialize', None, 800), ('FileCost', None, 900), ('CostFinalize', None, 1000)]
    setup = [('FindRelatedProducts', None, 200), ('LaunchConditions', None, 400)] + cost
    rows('InstallUISequence', *setup, ('ExecuteAction', None, 1300))
    rows('InstallExecuteSequence', *setup,
         ('InstallValidate', None, 1400), ('InstallInitialize', None, 1500),
         ('RemoveExistingProducts', 'GV_OLDER', 1501), ('ProcessComponents', None, 1600),
         ('UnpublishFeatures', None, 1800), ('RemoveRegistryValues', None, 2600),
         ('RemoveShortcuts', None, 3200), ('RemoveFiles', None, 3500),
         ('RemoveFolders', None, 3600), ('InstallFiles', None, 4000),
         ('CreateShortcuts', None, 4500), ('WriteRegistryValues', None, 5000),
         ('RegisterUser', None, 6000), ('RegisterProduct', None, 6100),
         ('PublishFeatures', None, 6300), ('PublishProduct', None, 6400),
         ('InstallFinalize', None, 6600))
    rows('AdminUISequence', *cost, ('ExecuteAction', None, 1300))
    rows('AdminExecuteSequence', *cost, ('InstallValidate', None, 1400),
         ('InstallInitialize', None, 1500), ('InstallAdminPackage', None, 3900),
         ('InstallFiles', None, 4000), ('InstallFinalize', None, 6600))
    m.FCICreate(str(cabinet), [(str(EXE), 'GameVault.exe')])
    rows('Media', (1, 1, None, '#gamevault.cab', None, None))
    m.add_stream(db, 'gamevault.cab', str(cabinet))
    db.Commit()
    del db


def check_database(path):
    db = m.OpenDatabase(str(path), m.MSIDBOPEN_READONLY)
    for table, count in [('File', 1), ('Shortcut', 2), ('Component', 1),
                         ('Media', 1), ('CustomAction', 0), ('Registry', 1)]:
        view = db.OpenView(f'SELECT * FROM {table}')
        view.Execute(None)
        values = list(iter(view.Fetch, None))
        if len(values) != count:
            raise ValueError('Unexpected row count for ' + table)
        if table == 'File' and values[0].GetString(1) != 'GameVault.exe':
            raise ValueError('Unexpected application payload')
        view.Close()
    if db.GetSummaryInformation(0).GetProperty(m.PID_TEMPLATE) not in ('x64;1033', b'x64;1033'):
        raise ValueError('Unexpected platform')


if __name__ == '__main__':
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / 'target') as tmp:
        artifact = Path(tmp) / NAME
        build(artifact, Path(tmp) / 'gamevault.cab')
        check_database(artifact)
        shutil.copyfile(artifact, DIST / NAME)
    print(DIST / NAME)
    print('MSI SHA256:', hashlib.sha256((DIST / NAME).read_bytes()).hexdigest())
