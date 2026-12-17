# 验证记录

验证日期：2026-12-17。验证对象：仓库 `feat/helper-mvp` 分支的 **0.1.1**。

0.1.0 备份：标签 `v0.1.0`（提交 `4f5b210`）；旧发布 exe 也另存为 `%LOCALAPPDATA%\DaozaiHideHelper\backups\island-hide-helper-v0.1.0-pre-msaa.exe`（SHA-256 `816760D77FF0933F0D6A2AF542F55282CA5F60EB53E84DF8F976001B549D4E92`）。

0.1.1 发布 exe：`dist\island-hide-helper.exe`（含作者信息版本的最终构建），212992 字节，SHA-256 `1A4596BD57C92BCC955538330144087D3DFFF3C7F2B52F6A02557B7580D02C71`。

## 环境与基线

- Windows 11 家庭中文版 10.0.26100（Build 26100）；屏幕逻辑 1707 × 1067，物理 2560 × 1600（150% 缩放）。
- 岛仔 0.6.77；Rust 1.100.1 / cargo 1.100.1 / MSVC + Windows SDK。
- 测试时实际使用的助手快捷键：`Alt+Q`（用户当前 config.ini；仓库默认仍是 `Ctrl+Alt+H`）。
- 测试前设置：`minimal=0`、`pet=0`、`island_lyrics=1`、`island_hotkey_enabled=1`、`island_hotkey=Ctrl+Shift+F11`、`visible_pages=100101111111`、`dock=top`、`island_shape=notch`、`island_size=140`。
- 设置备份：`%LOCALAPPDATA%\DaozaiHideHelper\backups\settings-before-msaa-20261217-214539.txt`（SHA-256 `29D6C128D67D37260DB1C9746AC6B947AC67636BB292DB997435F2197E7A356E`）。全部测试结束后 `settings.txt` 的 SHA-256 与备份完全一致，`state.ini` 不存在，`hotkey=Alt+Q` 未变。

说明：测试中重新启动过岛仔，窗口宽度会随后台数据和封面状态在约 800–947 之间变化；下面的区域尺寸是外部探针用 `GetWindowRgn` / `GetRgnBox` 读到的值，单位为其 DPI 虚拟化坐标。

| 状态 | 实测区域示例 |
|---|---|
| 常规显示（收起） | 885 × 45；有吉祥物 947 × 45；重启后曾为 809 × 45 |
| 呼出展开 | 725 × 271（横坐标随动画/窗口位置变化） |
| 隐藏细线（极简刘海） | 100 × 24 |
| 岛上歌词条（常规高度，歌词覆盖） | 549 × 45（有吉祥物）；437 × 45（无吉祥物） |

辅助工具仍按区域高度分类：高度 ≥ 80 为展开，≤ 30 为极简细线，其余为常规/歌词条。歌词条和常规显示高度相同，这正是 0.1.0 会误报超时的原因。

## 自动测试

`cargo test --locked`：**8 passed，0 failed**。

覆盖：快捷键语法解析、格式化与保留组合拒绝；岛仔设置解析（含 `island_lyrics`、`visible_pages` 第一位）；隐藏恢复时的设置重写；日志 1 MB 轮转保留 2 份；关于文本包含作者、版权、MIT 许可和 GitHub 仓库链接。`cargo fmt --all --check` 通过。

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
- 弹出 `#32770` 对话框，标题「关于岛仔隐藏助手」。读取到的正文包含：`作者：Chao0501`、`版权归 Chao0501 所有（Copyright © 2026 Chao0501，保留所有权利）`、`许可证：MIT License`、`GitHub 仓库：https://github.com/Chao0501/Chaos_personal_repository`。
- 对话框按钮为「是(&Y)」「否(&N)」，默认按钮是「否」。点「否」后对话框关闭，助手继续运行，岛仔状态与设置未变。
- 第二次打开并点「是」：日志 `open project URL: https://github.com/Chao0501/Chaos_personal_repository ok=true`，Edge 打开该仓库页面。打开后因为 `browser_minimal=1` 且浏览器窗口遮住岛，岛仔按它自己的自动避让显示为 100×24；此时 settings 仍为 `minimal=0 pet=0`，不是助手的隐藏状态。
- 单元测试 `about_text_has_author_copyright_and_repo_link` 通过（断言作者、版权、MIT、仓库 URL 和提示语）。

## 未覆盖 / 边界

- 其他岛仔版本；其他停靠边/胶囊/大小/多屏/混合 DPI 的完整组合。
- MSAA 不可用时的真实鼠标回退：本轮所有测试 MSAA 都成功，回退分支未实测；它沿用 0.1.0 已验证的鼠标点击代码。
- 在菜单短暂出现的约 45–60 ms 内同时用鼠标点菜单的异常交互（可能出现选错，再按一次即可）。
- 去掉防误展开等待后，所有指针位置的长期行为矩阵（仅验证了上述「显示前指针在 (800,20)」场景 1.2 s 内未自动展开）。
- 未重新验证物理鼠标点击穿透；0.1.0 的 `WM_NCHITTEST` / `WindowFromPoint` 结果仍作为参考。

## 已知风险

- 依赖岛仔 0.6.77 的托盘菜单结构/命令 ID（2=开机启动、3=吉祥物、5=极简刘海）与内置呼出热键 id（0x4440/0x4441）。不匹配时助手取消操作并提示。
- 菜单仍会短暂打开，前台会短暂变为 DaozaiTray；0.1.1 已不移动或占用鼠标，但仍不是 0 ms 的纯后台调用。
- 移除防误展开观察后，鼠标停在岛上可能重新悬停展开；这是按用户本次要求保留的行为。
- 歌词覆盖时 `ShowWindow(SW_HIDE)` 隐藏主窗口；若岛仔某些更新/状态自行重新显示，助手没有专门持续压制；当前 0.6.77 的测试中没有出现。
- 修改快捷键后保存失败时，新键在本次运行中生效，但会在设置窗口提示。
