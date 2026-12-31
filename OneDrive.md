# GameVault 的 OneDrive 配置与使用

GameVault 直接调用 Microsoft Graph。电脑无需安装或启动 OneDrive 客户端，也无需指定本地 OneDrive 路径。云同步默认关闭。每位用户用自己的微软账号登录，数据存入该账号的应用文件夹。

## 发布者注册一次即可

1. 用有应用注册权限的账号进入 [Microsoft Entra 管理中心](https://entra.microsoft.com/)，打开「标识 → 应用程序 → 应用注册 → 新注册」。名称可填 GameVault。如果没有可用目录，先确认自己能访问一个允许注册应用的 Entra 租户。参阅[微软应用注册说明](https://learn.microsoft.com/zh-cn/entra/identity-platform/quickstart-register-app)。
2. 支持的账户类型选「任何组织目录中的帐户和个人 Microsoft 帐户」。程序使用公共云的 `common` 终结点。本版本采用[设备代码登录](https://learn.microsoft.com/zh-cn/entra/identity-platform/v2-oauth2-device-code)，无需填写重定向 URI。
3. 打开「身份验证 → 高级设置」，将「允许公共客户端流」设为「是」并保存。可对照[桌面应用配置说明](https://learn.microsoft.com/zh-cn/entra/identity-platform/scenario-desktop-app-registration)。不要创建客户端密码、证书或私钥。
4. 打开「API 权限 → 添加权限 → Microsoft Graph → 委托的权限」。添加 `Files.ReadWrite.AppFolder` 和 `offline_access`。前者限于应用文件夹，后者用于保持登录。新注册的专用应用可移除默认的 `User.Read`，程序不读取用户资料。无需申请整个网盘的权限。微软将[应用文件夹委托权限](https://learn.microsoft.com/en-us/graph/permissions-reference#filesreadwriteappfolder)标为预览，组织策略可能要求管理员同意。
5. 回到「概述」，复制 **应用程序（客户端）ID**。它是 36 个字符，含 4 个连字符。不要填对象 ID、目录 ID、Steam API Key 或密码。

### 分享给其他用户

可以直接把公开的应用 ID 和 EXE 一起提供。也可以在已配置的 Windows Rust 构建环境中设置环境变量，生成预填 ID 的 EXE。将下方占位值换成注册得到的公开 ID。

```powershell
$env:GAMEVAULT_ONEDRIVE_CLIENT_ID = 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'
cargo build --release --locked
```

环境变量在编译时读取。已生成的 EXE 可在设置里直接填写 ID。即使预填了 ID，用户仍需自行登录并明确开启同步。请长期使用同一个注册，换 ID 可能会对应不同的[应用文件夹](https://learn.microsoft.com/zh-cn/graph/onedrive-sharepoint-appfolder)。请勿分发自己的数据目录或凭据文件。

## 在两台电脑间同步

1. 在第一台电脑进入「设置 → 云同步」，填写可信的应用 ID，点击「登录微软账号」。点击「前往微软登录」，在微软官方页面输入本次 GameVault 显示的登录码。核对应用名称、账号和权限后授权。不要输入别人发来的登录码，也不要向他人提供登录码。
2. 登录成功只建立连接。核对同步范围后点击「开启并同步」。已有数据会合并到当前账号。之后在启动时、相关数据变化后和运行期间约每 5 分钟自动同步。退出程序前如需换设备，请点「立即同步」并等待完成。暂停会保留登录状态。
3. 在另一台电脑使用**同一个应用 ID 和微软账号**，完成扫描或添加相应游戏并开启同步。可以核对两台电脑设置中显示的云端标识。Steam 按 AppID 匹配，其他游戏按平台和去掉首尾空格、忽略大小写的名称匹配。重复名称无法唯一匹配时会跳过，请在两端给对应游戏设置相同且唯一的名称。
4. **存档恢复必须手动确认**。先在来源设备的「存档管理」创建备份并同步。在目标电脑为该游戏关联正确的存档目录，点「同步 → 下载为本地备份」。核对来源、日期、游戏及目标目录，退出游戏并等待 Steam 等平台完成存档同步。点「恢复」并再次确认才会写入游戏目录。恢复会先备份现状，覆盖同名文件并保留额外文件。需要回退时选择「恢复前自动备份」。
5. 「断开账号」清理本机的 OneDrive 登录凭据并停止同步，保留已经合并的本地数据和云端文件。断开后在同一游戏库换号并开启同步，会把这份本地游戏库中的收藏、笔记、本机游玩记录和本机创建的备份合并到新账号。多人共用电脑时建议使用不同 Windows 用户。若要清除云端副本，请先断开所有设备，再在 OneDrive 中管理应用文件夹。

## 同步规则与限制

- 收藏和助手笔记按修改时间合并，支持取消收藏、清空笔记和通用笔记。请保持各台设备时间准确。升级前没有修改时间的非空内容使用相同的初始版本，同版本采用确定的内容顺序。被云端新值替换的本机非空笔记可在「设置 → 云同步 → 本机笔记旧稿」中复制。旧稿仅保留在本机，可手动清除。
- 每台设备只写自己的 `gv1-*.json`。游玩会话按设备和记录标识去重，同一局只增加新增秒数。跨设备导入的记录显示「OneDrive · 其他设备」。Steam 累计时长沿用 Steam 账号同步。清空本地记录会在下次同步时更新本机的云端记录，不会远程删除其他设备已有的历史。本机会忽略清空前开始的旧会话。
- 同步已有和新建的手动备份及恢复前自动备份。程序不会直接上传仍在使用的存档目录。备份以 `gvb1-*.bin` 保存，含文件名、相对目录和原始内容。下载后校验 SHA-256 和路径。只恢复来源可信的备份。按 [Graph 单次上传限制](https://learn.microsoft.com/zh-cn/graph/api/driveitem-put-content?view=graph-rest-1.0)，单份含索引不超过 250 MB，最多 20,000 项，索引最多 4 MiB。过大、缺失或无法读取的备份会跳过并在设置中提示，原件保留。
- 不同步 Steam 密钥、程序参数、进程名、绝对安装路径、截图相册、壁纸及设备设置。笔记正文与备份中的文件按原样存放在 OneDrive，未做额外的端到端加密。请检查关联的存档目录中是否包含其他敏感文件。微软刷新凭据通过 Windows DPAPI 保护，单独保存在 `%LOCALAPPDATA%\GameVault\onedrive.bin`，不会写入游戏库 JSON 或发给界面。
- 授权失效或应用目录变化时，先断开并重新登录。若登录失败，核对公共客户端开关、应用 ID、账号类型、Graph 委托权限和组织策略。网络中断后可手动重试。取消任务不会撤回已经完成的传输。请勿手动编辑同步文件，单设备记录文件上限为 16 MiB，所有设备的记录读取上限为 64 MiB。
