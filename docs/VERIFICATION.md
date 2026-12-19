# 验证记录

验证日期：2026-12-17（0.1.1）、2026-12-19（0.1.2、0.1.3、0.1.4、0.1.5）。当前验证对象：仓库 `feat/app-icon` 分支的 **0.1.5**。

> 0.1.4 起项目由「岛仔隐藏助手 / island-hide-helper」更名为「快捷显隐 / quick-island-toggle」；文内旧版本的哈希与提交仍为当时实际值，旧版本文件名仍写作旧名；当前名称为「快捷显隐」。

0.1.5 发布 exe：`dist\quick-island-toggle.exe`，371712 字节，SHA-256 `2E960606763F5D8011472A88AB9CBFAED02164B183B598BA80DA5D1AA9FED1DB`。

0.1.4 发布 exe：`dist\quick-island-toggle.exe`，220160 字节，SHA-256 `E69A0FE9A4D6EFAEE83ABB52C9DEC2E79A0B2418266F7C66DEF8EFFAFF1F3D6C`。

0.1.3 发布 exe（更名前文件名 `island-hide-helper.exe`）：219136 字节，SHA-256 `241E0C2992F9C3FDBF2106F5B25ECAAAD6B678555AE87D546DEB8D4F2099017D`。

0.1.2 发布 exe（更名前文件名 `island-hide-helper.exe`）：219136 字节，SHA-256 `5B7D50216D8C386A60353450A31F93999339FBEF8FA771A95A5E3737C26101A4`。

0.1.1 发布 exe（更名前文件名 `island-hide-helper.exe`）：212992 字节，SHA-256 `1A4596BD57C92BCC955538330144087D3DFFF3C7F2B52F6A02557B7580D02C71`。

0.1.0 备份：标签 `v0.1.0`（提交 `4f5b210`）；旧发布 exe 也另存为 `%LOCALAPPDATA%\quick-island-toggle\backups\quick-island-toggle-v0.1.0-pre-msaa.exe`（SHA-256 `816760D77FF0933F0D6A2AF542F55282CA5F60EB53E84DF8F976001B549D4E92`）。

## 环境与基线

- Windows 11 家庭中文版 10.0.26100（Build 26100）；屏幕逻辑 1707 × 1067，物理 2560 × 1600（150% 缩放）。
- 岛仔 0.6.77；Rust 1.100.1 / cargo 1.100.1 / MSVC + Windows SDK。
- 测试时实际使用的助手快捷键：`Alt+Q`（用户当前 config.ini；仓库默认仍是 `Ctrl+Alt+H`）。
- 测试前设置：`minimal=0`、`pet=0`、`island_lyrics=1`、`island_hotkey_enabled=1`、`island_hotkey=Ctrl+Shift+F11`、`visible_pages=100101111111`、`dock=top`、`island_shape=notch`、`island_size=140`。
- 设置备份：`%LOCALAPPDATA%\quick-island-toggle\backups\settings-before-msaa-20261217-214539.txt`（SHA-256 `29D6C128D67D37260DB1C9746AC6B947AC67636BB292DB997435F2197E7A356E`）。全部测试结束后 `settings.txt` 的 SHA-256 与备份完全一致，`state.ini` 不存在，`hotkey=Alt+Q` 未变。

说明：测试中重新启动过岛仔，窗口宽度会随后台数据和封面状态在约 800–947 之间变化；下面的区域尺寸是外部探针用 `GetWindowRgn` / `GetRgnBox` 读到的值，单位为其 DPI 虚拟化坐标。

| 状态 | 实测区域示例 |
|---|---|
| 常规显示（收起） | 885 × 45；有吉祥物 947 × 45；重启后曾为 809 × 45 |
| 呼出展开 | 725 × 271（横坐标随动画/窗口位置变化） |
| 隐藏细线（极简刘海） | 100 × 24 |
| 岛上歌词条（常规高度，歌词覆盖） | 549 × 45（有吉祥物）；437 × 45（无吉祥物） |

辅助工具仍按区域高度分类：高度 ≥ 80 为展开，≤ 30 为极简细线，其余为常规/歌词条。歌词条和常规显示高度相同，这正是 0.1.0 会误报超时的原因。

## 自动测试

0.1.5：`cargo test --locked`：**28 passed，0 failed**（新增 `embedded_app_icon_resource_supports_all_ico_sizes`，验证嵌入的 7 个 ICO 帧均可由 `LoadImageW` 加载）；`cargo fmt --all --check`、`cargo check --locked --all-targets` 与 `scripts/build.ps1` 通过。

0.1.4：`cargo test --locked`：**27 passed，0 failed**（新增 `migrates_legacy_data_root_once`，覆盖旧数据目录迁移）；`cargo fmt --all --check` 与 `scripts/build.ps1` 通过。

0.1.3：`cargo test --locked`：**26 passed，0 failed**；新增 `about_message_does_not_request_an_icon_sound`，断言关于窗口的 MessageBox 不带图标标志；`cargo fmt --all --check` 与 `scripts/build.ps1` 均通过。

0.1.2：`cargo test --locked`：**25 passed，0 failed**（新增 17 个 `shortcut_capture` 状态机测试 + 原有 8 个）；`cargo fmt --all --check` 通过。新增测试覆盖：Alt→Q 实时显示与锁定、松开不丢、只修饰键/只主键清空、Ctrl→Alt→Shift 顺序、多主键最后按下生效、修饰键补按、重复 keydown、Esc 两段取消语义、失焦保留/丢弃、F12/Alt+F4 拒绝、Space/F1–F11/Ctrl+F4 允许等。

0.1.1 时：`cargo test --locked` 为 8 passed；覆盖快捷键解析、岛仔设置解析、隐藏恢复设置重写、日志轮转、关于文本。

## 0.1.5 的实测结果

- **素材**：`assets/app.ico` 原样复制自用户生成的「快捷显隐.ico」（148907 字节）；Pillow 校验 7 帧为 16/24/32/48/64/128/256（RGBA，边角透明）。另收 `icon-rounded-1024.png`、`icon-transparent-1024.png`、`icon-preview.png`，并生成 `icon-512.png`（282081 字节）与 `social-preview.png`（1280×640，343472 字节）。
- **资源嵌入**：新增 `build.rs`，用 winresource 0.1.34 将 `assets/app.ico` 编为资源 ID 1，并写入版本信息；依赖只用于构建。`ExtractIconExW(exe, -1, …)` 从 0.1.4 时的 **0 组**变为 **1 组**；`VersionInfo` 读到 `FileDescription=快捷显隐`、`ProductName=快捷显隐`、`FileVersion=0.1.5`、`ProductVersion=0.1.5`、`OriginalFilename=quick-island-toggle.exe`、`CompanyName=Chao0501`、`LegalCopyright=Copyright © 2026 Chao0501`。exe 从 220160 字节变为 **371712 字节**。
- **运行**：旧 0.1.4 用 `WM_CLOSE` 正常退出（日志 `=== exit ===`），把 `dist\quick-island-toggle.exe` 替换为 0.1.5 后重启；日志 `=== quick-island-toggle 0.1.5 starting ===`、`app icons loaded from resource: large=48x48, small=24x24`。本机 150% 缩放（144 DPI），与线程 DPI 上下文中的 `GetSystemMetrics` 48/24 一致；加载后已恢复线程 DPI 上下文，没有改动整个进程的 DPI 行为。
- **界面**：打开「快捷显隐 · 设置」后，标题栏左上角显示新图标；打开任务栏隐藏图标溢出面板，左上角显示新的「快捷显隐」24px 图标。用 `GetWindowRect` 和 `Shell_NotifyIconGetRect` 定位后截图确认。
- **热键回归**：关闭设置窗口后日志 `settings: restored global hotkey Alt+Q id=19784`；用 `keybd_event` 实际按两次 Alt+Q：hide 133 ms 到 100×24 / `minimal=true`，show 84 ms 回到 normal / `pet=true`，日志 `cursor_unchanged=true`。起点和终点均为 normal、`pet=true`，设置未变。
- **没有改动**：没有把 About 窗口的 `MB_ICONINFORMATION` 加回来，`about_message_does_not_request_an_icon_sound` 继续通过；没有改动热键、隐藏/恢复或设置逻辑。
- **发布**：GitHub Release `v0.1.5` 为 Latest；附件 `quick-island-toggle.exe`（371712 字节，SHA-256 `2E96…D1DB`）、`quick-island-toggle-v0.1.5-windows-x64.zip` 和 `SHA256SUMS.txt`；zip 内含 LICENSE、README.md、docs/VERIFICATION.md、exe 与 `assets/`。下载后 SHA-256 与 `SHA256SUMS.txt` 一致。

## 0.1.4 的实测结果

本次更名依据用户提供的 `Renly1994/xiaotang-daozai-plugins/docs/official-style.md`「名称」规则：2–6 个中文字、说清功能、不带「岛仔」前缀和「助手」后缀，英文短名用小写英文和连字符。最终采用中文名 **快捷显隐**、英文短名 **quick-island-toggle**（不使用仅限官方插件的 `daozai.` 前缀）。

- **GitHub 仓库**：`Chao0501/Chaos_personal_repository` → `Chao0501/quick-island-toggle`（API 返回 `full_name=Chao0501/quick-island-toggle`，`default_branch=main`）。旧仓库地址与旧 release 地址均返回 **301** 跳转到新地址；本地 `origin` 已改为 `https://github.com/Chao0501/quick-island-toggle.git`。
- **本地目录**：`D:\GitHub tools\Daozai\Chaos_personal_repository` → `D:\GitHub tools\Daozai\quick-island-toggle`。旧目录曾被运行中的 `daozai.exe` 作为 cwd 持有；从 `D:\GitHub tools\Daozai` 重启岛仔（设置哈希仍为 `29D6…356E`）释放后改名成功。
- **统一命名**：tracked 文本全局替换 `island-hide-helper` / `岛仔隐藏助手` / `Chaos_personal_repository` / `DaozaiHideHelper`；Cargo 包与可执行文件为 `quick-island-toggle` 0.1.4；窗口标题 `快捷显隐`、设置标题 `快捷显隐 · 设置`、关于标题 `关于快捷显隐`、关于正文 `快捷显隐 0.1.4`、README 标题 `# 快捷显隐`、仓库链接均指向新仓库。
- **数据目录迁移**：0.1.4 首次启动自动把 `%APPDATA%\DaozaiHideHelper`、`%LOCALAPPDATA%\DaozaiHideHelper` 移到 `quick-island-toggle` 路径。日志记录 `data dir migration: APPDATA: ...DaozaiHideHelper -> ...quick-island-toggle` 与 LOCALAPPDATA 对应行；旧目录已不存在，新目录保留 `config.ini`（`hotkey=Alt+Q`）和原日志/备份。
- **改名后冒烟**：`cargo test --locked` 27 passed；设置窗口实际标题为 `快捷显隐 · 设置`，Alt 录入/Alt+Q 锁定/Esc 关闭仍正常；关于窗口标题 `关于快捷显隐`、正文版本 `快捷显隐 0.1.4`、GitHub 链接为新 URL，点「否」正常关闭；Alt+Q 隐藏（100×24）/显示（839×45）正常。0.1.3 的旧 exe/zip 已另存到 `%LOCALAPPDATA%\quick-island-toggle\backups\quick-island-toggle-v0.1.3-pre-rename*`。
- **0.1.4 发布**：GitHub Release `v0.1.4` 为 Latest；附件 `quick-island-toggle.exe`（220160 字节，SHA-256 `E69A0F…3D6C`）、`quick-island-toggle-v0.1.4-windows-x64.zip`、`SHA256SUMS.txt`（与 GitHub 自动源码包合计 Assets 5）；下载后 SHA-256 与 `SHA256SUMS.txt` 一致。

## 0.1.3 的实测结果

问题来自用户录屏 `屏幕录制 2026-12-19 143625.mp4`（11.99 s）：约 3.4 s 开始出现一段约 1.2 s 的提示音，3.5 s 画面出现「关于快捷显隐」窗口。

- 从录屏抽出的单声道音频包络与 `C:\Windows\Media\Windows Background.wav` 一致（例如 0.1 s RMS 依次约 0.063/0.072/0.070/0.060/0.042…，该 wav 为 0.051/0.072/0.068/0.066/0.046…）；用户注册表 `HKCU\AppEvents\Schemes\Apps\.Default\SystemAsterisk\.Current` 正指向这个 wav。
- 原因：`show_about` 原 flags 为 `MB_YESNO | MB_ICONINFORMATION | MB_DEFBUTTON2`，`MB_ICONINFORMATION` 使 Windows 播放 SystemAsterisk 提示音。该图标自 0.1.1 加入「关于」窗口时就有，不是 0.1.2 快捷键录制引入的。
- 修复：新增 `ABOUT_MESSAGE_FLAGS = MB_YESNO | MB_DEFBUTTON2`，`show_about` 改用它；删除不再使用的 `MB_ICONINFORMATION` 定义；新增 `about_message_does_not_request_an_icon_sound` 单测（断言 MessageBox 图标位 `0xF0` 为 0）。
- 验证：实际通过托盘菜单打开 0.1.3 的关于窗口，标题/正文显示 `快捷显隐 0.1.3`，按钮仍为「是(&Y)」「否(&N)」、默认按钮为「否」，正文和链接未变；截图确认原来的信息图标已经消失；点「否」后窗口关闭、岛仔状态不变。
- 本机没有 Stereo Mix，未用音频回环再录一次静音；由于 About 已不带任何 MessageBox 图标标志，按 Windows 的消息框图标提示音机制不会再播放。其他带 `MB_ICONWARNING` 的提示框未改，仍会响。

## 0.1.2 的实测结果

验证环境同下：Windows 11 26100、岛仔 0.6.77、Rust 1.100.1；当前 config 为 `hotkey=Alt+Q`，基线设置哈希仍为 `29D6…356E`。用真实 `keybd_event` 按住/松开（不是直接调用状态机函数），用跨进程 `WM_GETTEXT` 读取文本框和提示文字。测试结束恢复 `hotkey=Alt+Q`、`settings.txt` SHA-256 与备份一致、`state.ini` 不存在。

### 1. 实时显示与无效组合

| 实际操作 | 文本框 | 提示（换行改为「/」） |
|---|---|---|
| 打开设置窗口 | `Alt+Q` | 请直接按住新组合键… |
| 按住 Alt | `Alt+` | 正在录制…松开所有键后完成 |
| 再按 Q | `Alt+Q` | 组合已锁定，松开所有键后完成 |
| 松 Alt（Q 还按着） | `Alt+Q` | 组合已锁定… |
| 松 Q（全部松开） | `Alt+Q` | 已记录，点「保存」或按 Enter 生效 |
| 只按 Alt 再松开 | `Alt+` → 空 | 还没有形成合法组合… |
| 只按 Q 再松开 | `Q` → 空 | 还没有形成合法组合… |
| Ctrl+Alt 按住 | `Ctrl+Alt+` → `Ctrl+`（松 Alt）→ 空 | 同上 |

- Shift 先按、Ctrl 后按：`Shift+` → `Ctrl+Shift+` → 再按 F9 得到 `Ctrl+Shift+F9`；松键后保持并提示已记录。
- F12：文本框保持 `Alt+Q`，提示「这个键不能用作快捷键…」；Tab/Enter/Esc 保留给窗口自身，不参与录制。
- Alt+F4：按下 Alt 后 F4 显示 `Alt+` 并提示不可用，窗口没有关闭；松开 Alt 后清空，Esc 恢复 `Alt+Q` 后可再按 Esc 关闭。
- 单元测试另外覆盖：`Ctrl+Space`、`Ctrl+F11`、`Ctrl+F4` 可录；有多个主键时最后按下的主键替换候选；重复 keydown 不重复处理。
- 「再按任意键重录」：完成 `Alt+Q` 后直接再按 Ctrl/Alt/J，显示从清空后的 `Ctrl+` → `Ctrl+Alt+` → `Ctrl+Alt+J`，不会把旧组合拼接进去。

### 2. Esc、失焦与 Tab

- 录完（即使和原值相同）先按 Esc：文本框回到 `Alt+Q`，提示「已取消本轮…再按 Esc 可关闭窗口」，窗口仍开着；再按 Esc 才关闭。
- 只按 Alt 松开使文本清空后按 Esc：先恢复 `Alt+Q` 且不关窗口；再按 Esc 关闭。
- 按住 Q 时按 Tab：文本框由 `Q` 恢复为 `Alt+Q`，提示「录制已取消…」；Shift+Tab 回到编辑框后，Alt+Q 可重新完整录制并显示已记录。
- 窗口失焦（把 Chrome/EchoMusic 切到前台）时按住 Alt：文本 `Alt+` 立刻恢复为 `Alt+Q`，提示录制已取消。切回设置窗口后自动把焦点还给编辑框，直接按 Alt+Q 可重新录制，不需要点击。
- 已录完整的 `Alt+Q` 后让窗口失焦：文本框和「已记录」提示都保留；切回后按 Enter 可以保存同一组合并关闭。

### 3. 保存、Enter、点击与冲突

- 打开设置后日志出现 `settings: suspended global hotkey id=19784 while dialog is open`；此时按旧 `Alt+Q` 只改变文本框，岛仔 `State()` 哈希不变，没有隐藏；关闭后日志 `settings: restored global hotkey Alt+Q id=19784`，Alt+Q 的隐藏（100×24）/显示（839×45）恢复可用。
- 录到 `Ctrl+Alt+J` 点保存（经 `WM_COMMAND IDOK`）：窗口关闭，`config.ini` 变为 `hotkey=Ctrl+Alt+J`，日志 `hotkey changed to Ctrl+Alt+J`；新键可隐藏/显示。再从设置录回 `Alt+Q` 保存：配置恢复，Alt+Q 可隐藏/显示。
- Enter：按住 Alt+Q 未松开时按 Enter 不提交，提示「请先松开按键完成录制，再点「保存」或按 Enter」；松开后提示已记录，再按 Enter 才保存关闭并恢复原热键（同值）。
- 真实鼠标点击「保存」：按住 Alt+Q 时点击按钮中心，不保存且提示同上；焦点自动回到编辑框，松开后完成录制；再点一次「保存」才保存关闭。
- 冲突：录到 `Ctrl+Alt+J` 后由探针临时 `RegisterHotKey` 占用该组合，再点保存。弹窗标题「无法注册快捷键」，正文为「快捷键 Ctrl+Alt+J 无法注册（错误 1409），可能已被其他程序占用。原快捷键 Alt+Q 没有被替换；关闭或取消设置窗口后会恢复。」配置仍为 `hotkey=Alt+Q`；关闭弹窗后 Esc 先取消并恢复 `Alt+Q`，再 Esc 关闭并 `restored global hotkey Alt+Q`。
- 空文本保存：弹窗「快捷键格式无效」，提示「请先按住有效的组合键，再点「保存」…」；关闭后 Esc 恢复 `Alt+Q`，再 Esc 关闭，配置未变。
- 打开设置时若旧 `Alt+Q` 被暂时注销，本次测试通过「在设置窗口按 Alt+Q 不改岛仔状态」验证；另通过保存/取消/关闭分别验证了新键注册与旧键恢复。
- 点窗口 X（向设置窗口发 `WM_CLOSE`）：窗口关闭、日志出现 `restored global hotkey Alt+Q id=19784`，旧热键恢复。另用真实屏幕截图确认 `Alt+` / `Alt+Q` 的文本框、提示和按钮布局完整，无裁切。

### 4. 回归与观察

- 0.1.2 重新验证了 main 窗口隐藏/显示、托盘/热键状态与 config 读写的关键路径；0.1.1 的歌词 fallback、MSAA 菜单等底层代码本轮未改，本轮未重跑其整套场景。
- 观察到一个系统级边界：EchoMusic 把 `Ctrl+Shift+K` 注册成了全局热键。设置窗口录制这段组合时，按 K 后前台直接切到 EchoMusic，助手收到失焦并按 5A 清空录制。也就是说，**已被其他程序占用的全局热键可能先被对方抢走**；本轮冲突提示是通过「录完后再临时注册」触发的，此边界见下。

## 0.1.1 的实测结果

### 1. MSAA 菜单触发（核心改动）

- 通过 PowerShell 探针调用 `AccessibleObjectFromWindow(menu, OBJID_CLIENT, IID_IAccessible)` 成功得到菜单的无障碍对象：`child_count=7`；child 3 = `极简刘海`（default action = 执行），child 2 = `吉祥物`。
- 调 `accDoDefaultAction(3)` / `(2)` 后 `minimal`/`pet` 正确翻转；`hr=0x00000000`。
- 实际集成路径：`WM_TRAY_MENU` → 找到 `#32768` → 校验 `[2,3,5]` → MSAA `accDoDefaultAction` → 菜单关闭。日志示例：`menu opened wait_ms=21`、`accDoDefaultAction elapsed_ms=4–9`、`menu toggle end elapsed_ms=43–70`。
- 所有 20+ 次 MSAA 菜单调用：`cursor_unchanged=true`；光标全程保持在同一个坐标。
- 菜单关闭时前台短暂变为 `DaozaiTray`，随后 `restore_ok=true` 恢复 Chrome；`took_ms=1–19`。隐藏/显示完成后前台均为原 Chrome 窗口。
- 之前试过直接 `PostMessage` 鼠标/键盘消息与 UIA 子项枚举：前者无法选中，后者 `descendants=0`；MSAA 是实际可行的不移动鼠标路径。

### 2. 普通状态：隐藏/显示时间

- 旧 0.1.0 日志：成功隐藏约 0–1 s，显示约 1–3 s；显示路径还固定等约 1.2 s 的「防误展开观察」。
- 0.1.1 五次连续 `WM_APP_TOGGLE` 循环（无音乐、`pet=0`）：隐藏到 100×24 的外部轮询耗时 201/210/209/210/210 ms；显示从每轮日志看为 47–71 ms；每次隐藏都回到 100×24，随后显示回 885×45。
- 单次日志示例：`hide ok; elapsed_ms=193`（`minimal line confirmed after 121 ms`）、`show ok; elapsed_ms=50`；另一次 `hide elapsed_ms=207`、`show elapsed_ms=53`。
- 删除观察循环后，显示时不再无条件多等 1.2 s；设置改完后立即返回。日志里 `show ok` 后的立即快照可能还是动画中间值（例如 919×64），等几百毫秒后才稳定到 885×45。
- 一次「显示前指针在岛上」测试：把指针放到 `(800,20)` 后隐藏再按显示，等待 1.2 s 状态仍是 885×45，没有自动展开；显示过程中没有再移动指针。
- 展开态隐藏：先由岛仔「呼出岛仔」展开到 725×271，再按隐藏键，共 439 ms 收成 100×24，随后显示耗时 48 ms。

### 3. 吉祥物一键恢复

- 把 `pet` 临时设为 1（947×45）后按 `Alt+Q`：隐藏到 100×24、`minimal=1 pet=0`。
- 再按 `Alt+Q`：日志 `set_host_flag begin: Mascot false -> true`，只开了一次「吉祥物」菜单；`set_host_flag ok ... minimal=false pet=true`，show 耗时 53 ms（另一次 57 ms）；等待 800 ms 后为 947×45。
- 之后关闭吉祥物并核对设置哈希，回到原始 `pet=0`。

### 4. 岛上歌词覆盖 → 窗口隐藏

- 在 `island_lyrics=1` 且音乐暂停时，窗口为常规显示 885×45。发送系统媒体播放/暂停键让 EchoMusic 开始播放后，状态变为歌词条 549×45（有吉祥物）或 437×45（无吉祥物），仍未出现极简细线。
- 此时按 `Alt+Q`：不再报「等待岛仔收成细线超时」。日志 `hide: state=normal after 367ms ... using window hide fallback` → `ShowWindow(SW_HIDE) visible_after=false`。隐藏总耗时 421 ms（另一次 444 ms），`minimal=1`、`pet=0`，无通知弹窗。
- 窗口可见性为 `False`，没有残留可见的 `DaozaiLayeredDisplay` 窗口；光标、前台不变。
- 再按 `Alt+Q`：`ShowWindow(SW_SHOWNOACTIVATE) visible_after=true` → 恢复吉祥物/极简 → 显示耗时 57 ms（另一次 53 ms）；状态回到 549×45 歌词条、`minimal=0`、`pet=1`。
- 测试结束已再次发送媒体键暂停，恢复原始播放状态和 baseline 设置。

### 5. 恢复 / 持久化

- **正常退出（隐藏中）**：`WM_CLOSE` → 日志 `shutdown while hidden: restoring visible state` → 恢复 885×45、`minimal=0 pet=0`、`state.ini` 清除，助手进程退出。
- **强制结束助手**：隐藏细线后 `Stop-Process -Force`，岛仔保持 100×24，`state.ini` 保留 `hidden=1 saved_pet=0`；重启助手，日志 `found leftover hidden state; restoring visible state`，自动恢复 885×45 与 baseline。
- **歌词窗口隐藏后强制结束助手并重启**：`state.ini` 保留；重启后 `show: host window is hidden; restoring visibility` → `ShowWindow(SW_SHOWNOACTIVATE) visible_after=true` → 清除 `minimal`，回到 437×45 歌词条、`minimal=0`、`state.ini` 清除。
- **隐藏时岛仔退出**：隐藏后 `Stop-Process daozai -Force`；约 1.8 s 后助手日志 `host window disappeared` / `wrote visible defaults to host settings after host exit`，`minimal=0 pet=0`、`state.ini` 清除；重新启动岛仔后窗口直接可见（实测 661×45，稍后 809×45），助手 `host window changed` 后正常接管。
- **关机/注销消息**：隐藏后向助手主窗口发送 `WM_QUERYENDSESSION`，日志显示先 `show` 再 `shutdown`；助手退出后岛仔为 809×45，设置/前台恢复。
- 测试结束重新启动并检查 `settings.txt` SHA-256 与测试前备份完全一致。

### 6. 日志

- `helper.log` 新格式为 `[YYYY-MM-DD HH:MM:SS.mmm]`；记录版本/pid/COM 初始化、每次 toggle 的窗口快照、菜单打开/校验/MSAA、设置变化计时、`cursor_unchanged`、前台恢复耗时、歌词 fallback 与恢复。
- 单测验证超过 1 MB 后当前文件轮转为 `.1`、旧 `.1` 移到 `.2`；实际运行日志已观察到毫秒时间与各阶段数据。
- 日志不记录歌曲名/歌词/任意键盘输入；不联网。

### 7. 关于…：作者、版权与仓库链接

- 实际通过助手托盘菜单（`WM_APP+1` + `WM_RBUTTONUP` 打开 `#32768`，MSAA 选中「关于…」）打开关于对话框。菜单无崩溃；helper 菜单子项为：隐藏岛仔 / 设置快捷键… / 关于… / 打开日志文件夹 / 分隔符 / 退出。
- 弹出 `#32770` 对话框，标题「关于快捷显隐」。读取到的正文包含：`作者：Chao0501`、`版权归 Chao0501 所有（Copyright © 2026 Chao0501，保留所有权利）`、`许可证：MIT License`、`GitHub 仓库：https://github.com/Chao0501/quick-island-toggle`。
- 对话框按钮为「是(&Y)」「否(&N)」，默认按钮是「否」。点「否」后对话框关闭，助手继续运行，岛仔状态与设置未变。
- 第二次打开并点「是」：日志 `open project URL: https://github.com/Chao0501/quick-island-toggle ok=true`，Edge 打开该仓库页面。打开后因为 `browser_minimal=1` 且浏览器窗口遮住岛，岛仔按它自己的自动避让显示为 100×24；此时 settings 仍为 `minimal=0 pet=0`，不是助手的隐藏状态。
- 单元测试 `about_text_has_author_copyright_and_repo_link` 通过（断言作者、版权、MIT、仓库 URL 和提示语）。

## 未覆盖 / 边界

- 其他岛仔版本；其他停靠边/胶囊/大小/多屏/混合 DPI 的完整组合。
- 0.1.5 的图标验证限于本机 150% 缩放；100%/125%/200% 缩放和混合 DPI 没有逐一实测。
- 0.1.5 没有重跑 0.1.4 的歌词、恢复/持久化和设置录制等整套手动场景；只重跑了自动测试、真实 Alt+Q 隐藏/显示、标题栏与托盘截图验证。Explorer 文件图标与「文件属性」只通过 `ExtractIconExW` / `VersionInfo` 资源探测确认，没有另开资源管理器窗口截图。
- MSAA 不可用时的真实鼠标回退：本轮所有测试 MSAA 都成功，回退分支未实测；它沿用 0.1.0 已验证的鼠标点击代码。
- 在菜单短暂出现的约 45–60 ms 内同时用鼠标点菜单的异常交互（可能出现选错，再按一次即可）。
- 去掉防误展开等待后，所有指针位置的长期行为矩阵（仅验证了上述「显示前指针在 (800,20)」场景 1.2 s 内未自动展开）。
- 未重新验证物理鼠标点击穿透；0.1.0 的 `WM_NCHITTEST` / `WindowFromPoint` 结果仍作为参考。

0.1.2 新增 / 仍存在的边界：

- **其他程序的全局热键**：如 EchoMusic 的 `Ctrl+Shift+K`，按下时可能先被对方处理/切走前台；本轮按下 K 后前台从设置窗口变为 EchoMusic，录制按 5A「失焦」取消。没有加低级键盘钩子去拦截其他程序的全局热键，因此这种组合无法录到保存冲突提示；冲突提示是通过录完后由探针临时占用组合来验证的。
- Win、Ctrl+Alt+Del、Alt+Tab 等系统级按键未尝试拦截；录制中 Alt+Tab 切走窗口会按失焦取消处理。
- 未实际打开中文输入法并观察候选窗；文本框已设为只读、并吞掉 `WM_CHAR`，代码路径上不会接受逐字文本。
- 关闭设置窗口时恢复旧热键失败（旧键在窗口打开期间被其他程序抢注）的分支未实测；代码会弹窗提示并写日志。
- 设置窗口从打开到关闭期间旧全局热键一直暂停，不会因为失焦而提前恢复；这是为了保证再次按旧组合时可以录制。
- （0.1.3）About 的静音没有用音频回环直接复录，只通过去掉图标标志与单测断言、窗口截图验证；其他带图标的警告/错误消息框仍会播放系统提示音。

## 已知风险

- 依赖岛仔 0.6.77 的托盘菜单结构/命令 ID（2=开机启动、3=吉祥物、5=极简刘海）与内置呼出热键 id（0x4440/0x4441）。不匹配时助手取消操作并提示。
- 菜单仍会短暂打开，前台会短暂变为 DaozaiTray；0.1.1 已不移动或占用鼠标，但仍不是 0 ms 的纯后台调用。
- 移除防误展开观察后，鼠标停在岛上可能重新悬停展开；这是按用户本次要求保留的行为。
- 歌词覆盖时 `ShowWindow(SW_HIDE)` 隐藏主窗口；若岛仔某些更新/状态自行重新显示，助手没有专门持续压制；当前 0.6.77 的测试中没有出现。
- 修改快捷键后保存失败时，新键在本次运行中生效，但会在设置窗口提示。
- 0.1.2：设置窗口打开期间原全局快捷键暂停；如果该组合已被其他程序注册为全局热键，按键可能先被对方拿走（甚至切走前台），请换一个组合。保存时 `RegisterHotKey` 失败的冲突校验仍然保留。
