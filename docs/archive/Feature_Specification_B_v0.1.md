# Quatrill — Feature Specification B

- 版本：v0.1
- 方案：B（Minimal Edition）
- 状态：产品功能范围已确认，具体实现与技术选型待定
- 日期：2026-12-11

## 1. 产品定位

开发一款轻量、现代化、本地优先的 StepMania-like 4K 键盘音乐游戏，兼容 Etterna 曲包生态，保留成熟的评分与难度计算能力，移除非必要功能与过时依赖，重点改善游戏流畅度、音画同步与打击感。

B 方案不是功能残缺的 Demo，而是可以长期使用的完整单机游戏。

### 1.1 设计原则

- **Local-first**：曲包、配置、成绩及 Replay 均在本地管理，不依赖线上服务。
- **Lightweight**：控制依赖数量、运行开销和维护成本，避免引入非必要的历史架构。
- **Compatibility**：优先保障 Etterna 曲包及 SM/SSC 谱面的兼容性。
- **Low latency**：以低延迟、精确判定、稳定帧时间和音画同步为基础。
- **Hit feedback**：将高质量的视觉与声音打击回馈作为核心体验。
- **Simplicity**：提供合理默认值和有限的配置选项，不开发通用主题、特效或插件平台。
- **Keyboard-first**：游戏与主要界面均可通过键盘操作，同时支持鼠标。

### 1.2 范围约定

以下 M01–M12 为 B 方案的目标功能范围，编号沿用 A 方案以便比较。未列入的 A 方案功能不默认纳入；M13 明确记录主要排除项。

本文件定义产品能力，不代表所有功能必须在首个开发版本同时交付，也不指定语言、框架或具体第三方库。

---

## M01 — 曲包管理（Pack Management）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 01.01 | Etterna 曲包目录兼容 | 支持现有 Pack / Song / Chart 组织方式，可与 Etterna 共用曲库。 |
| 01.02 | SM 谱面解析 | 支持 `.sm` 谱面。 |
| 01.03 | SSC 谱面解析 | 支持 `.ssc` 谱面及谱面级 Timing Data。 |
| 01.04 | 多个 Songs 目录 | 允许配置一个或多个本地曲库路径。 |
| 01.05 | 手动 Refresh | 用户自行放入、修改或删除曲包后，手动刷新曲库。 |
| 01.06 | 增量扫描与缓存 | 复用未变化的解析及难度计算结果。 |
| 01.07 | 谱面解析错误报告 | 损坏或不支持的谱面应有明确诊断，不影响其他歌曲。 |
| 01.08 | 原始曲包唯读 | 不修改曲包内的谱面、音乐或美术资源；缓存及用户数据独立存储。 |
| 01.09 | 稳定谱面识别码 | 移动曲包目录时，成绩、收藏及 Replay 不应仅因路径变化而失联。 |

### 资源支持

- 音讯：MP3、OGG、WAV 等常见格式。
- 图片：PNG、JPEG 等常见格式。
- 影片：曲包所含常见背景影片格式，具体解码范围待技术选型确认。
- Metadata：歌曲名称、Artist、谱面作者、BPM、预览区段等。
- Timing：BPM、Offset、Stop、Delay、Warp 等，以及受支持谱面所需的其他时间与滚动事件。

### 用户操作

1. 在 Settings 配置 Etterna 或其他 Songs 目录。
2. 用户自行下载、解压并放入曲包。
3. 点击 Refresh，完成增量扫描后即可游玩。

不提供游戏内下载、曲包商店、ZIP/SMZIP 自动安装或目录实时监控。

---

## M02 — 歌曲库（Song Library）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 02.01 | 曲包分类浏览 | 按 Pack 浏览。 |
| 02.02 | 全曲库浏览 | 不受单一曲包限制。 |
| 02.03 | Fuzzy Search | 支持部分匹配及一定程度的拼写错误。 |
| 02.04 | 多字段搜索 | 歌曲名、Artist、Pack、谱面作者及可用的转写名称。 |
| 02.05 | MSD 难度区间筛选 | 根据难度寻找合适的谱面。 |
| 02.07 | 排序 | 按名称、难度、个人成绩等排序。 |
| 02.08 | 歌曲预览 | 播放曲包指定的预览片段。 |
| 02.09 | Banner / Background | 展示曲包自带图片。 |
| 02.10 | 多难度谱面切换 | 同一首歌可选择不同 4K 谱面。 |
| 02.11 | Favorites | 收藏歌曲。 |
| 02.13 | Recently Played | 从本地成绩生成最近游玩记录。 |
| 02.14 | Random Song | 从当前筛选结果随机选择歌曲。 |
| 02.15 | Personal Best | 显示对应谱面的个人最佳成绩。 |

**A → B 删减**：BPM/歌曲长度筛选（02.06）、自定义播放清单（02.12）。仍可显示 BPM 与歌曲长度。

---

## M03 — 核心游戏引擎（Rhythm Engine）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 03.01 | 4K | 单人四轨键盘游玩。 |
| 03.02 | Tap | 普通按键音符。 |
| 03.03 | Hold | 长按音符。 |
| 03.04 | Roll | 需重复按键维持的音符。 |
| 03.05 | Mine | 需避免触碰的地雷音符。 |
| 03.06 | Fake | 不参与判定的假音符。 |
| 03.07 | Lift | 通过放开按键进行判定的音符。 |
| 03.08 | Timing System | 正确处理 SM/SSC 所需的 Timing Data。 |
| 03.09 | 精确输入时间戳 | 使用高精度单调时钟记录输入事件。 |
| 03.10 | Audio Clock | 音讯实际播放位置作为主要时间基准。 |
| 03.11 | Frame-independent Judgment | 判定不依赖渲染 FPS。 |
| 03.12 | Input State | 管理按下、释放及持续按键状态。 |

**A → B 不删减。** 这些功能属于游戏正确性和曲包兼容性，而非额外玩法。

引擎设计目标：游戏判定与 UI、渲染、影片解码相互解耦；同一份谱面和带时间戳的输入事件应能用于无界面测试及 Replay。

---

## M04 — 游戏控制（Gameplay Control）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 04.01 | 自定义四轨按键 | 每轨绑定一个可配置按键。 |
| 04.03 | Quick Retry | 立即重新开始当前歌曲。 |
| 04.04 | Pause / Resume | 暂停与继续。 |
| 04.05 | Resume Countdown | 恢复前倒数，提供准备时间。 |
| 04.06 | Quick Exit | 快速退出当前歌曲。 |
| 04.07 | No Fail | 默认且唯一的游玩方式，不因成绩过低提前结束。 |
| 04.08 | Autoplay | 自动演奏，用于观看谱面及测试，不计入正式成绩。 |
| 04.10 | Reverse | 切换向上或向下滚动。 |
| 04.11 | Music Rate | 改变实际音乐播放速度，音高随之变化。 |
| 04.13 | C-Mod | 固定时间滚动速度。 |
| 04.14 | X-Mod | 基于 Beat 的滚动，随 BPM 等适用滚动事件变化。 |

**A → B 删减**：每轨多键绑定（04.02）、Mirror（04.09）、Preserve Pitch（04.12）、M-Mod（04.15）。不提供独立练习模式或特殊 Modifier。

---

## M05 — 游戏画面（Gameplay Rendering）

### 05-A. 音符与 NoteField

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 05.01 | Arrow | 内建经典箭头样式。 |
| 05.02 | Circle | 内建圆形样式。 |
| 05.03 | Block | 内建方块样式。 |
| 05.04 | Custom Colors | 可调整音符配色。 |
| 05.05 | Beat-based Coloring | 根据节拍细分上色。 |
| 05.06 | Lane-based Coloring | 根据轨道上色。 |
| 05.07 | NoteField Width | 调整轨道区域宽度。 |
| 05.10 | NoteField Opacity | 调整轨道背景透明度，不强制遮挡 MV。 |

三种音符样式使用统一的判定、计分与回馈逻辑。NoteField 固定水平居中，判定线使用合理默认位置，并适配滚动方向和窗口大小。

### 05-B. HUD（05.11）

仅提供两种内建布局：

| 元素 | Standard | Minimal |
| --- | --- | --- |
| Judgment | 显示 | 显示 |
| Combo | 显示 | 显示 |
| Progress | 显示 | 显示 |
| Accuracy | 显示 | 隐藏 |
| Early / Late | 显示 | 隐藏 |
| BPM / Rate | 显示 | 隐藏 |
| Song Info / MSD | 显示 | 隐藏 |

不显示 Life Bar，因为 B 方案不包含生命值系统。

**A → B 删减**：NoteField 水平位置（05.08）、判定线高度（05.09）、HUD 逐项开关（简化为两种预设）。不支持外部 NoteSkin、Lua Theme、自由布局及自定义动画脚本。

---

## M06 — 打击感（Hit Feedback）

打击感是 B 方案的核心产品特色。减少配置复杂度，但不降低对回馈质量的投入。

### 06-A. 视觉回馈（Visual Feedback）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 06.01 | Input Feedback | 玩家按下按键时，判定器立即响应，即使没有击中音符。 |
| 06.02 | Receptor Pulse | 判定器短促缩放与回弹。 |
| 06.03 / 06.06 | Hit Burst / Afterglow | 击中瞬间产生光效，余光作为同一动画的衰减阶段。 |
| 06.04 | Lane Flash | 对应轨道短暂亮起。 |
| 06.05 | Particles | 少量粒子提供击中反馈。 |
| 06.07 | Hold Glow | 有效长按期间持续发光。 |
| 06.08 | Roll Feedback | 有效重按时产生反馈。 |
| 06.09 | Mine Impact | 与正常击中明显不同的负面视觉反馈。 |
| 06.11 | Effect Retrigger | 高速连打时可立即重触发效果。 |
| 06.12 | Accumulation Control | 防止密集音符造成特效无限叠加或遮挡。 |

**删减**：Combo Pulse（06.10）；Afterglow 不再是独立特效模块。

### 06-B. 声音回馈（Audio Feedback）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 06.13 | Hit Sound | 实际击中音符时播放低延迟音效。 |
| 06.14 | Built-in Sounds | 保留 Percussive 一种普通内建音效（R04 实机反馈后精简），地雷使用独立音效。 |
| 06.16 | Hit Sound Volume | 独立于音乐的音效音量。 |
| 06.17 | Audio Preloading | 音效预载入内存，不在击中时读取文件。 |
| 06.18 | Mixing & Clipping Control | 控制多音效混音及峰值，避免爆音。 |
| 06.19 | Mine Sound | 地雷独立音效。 |

**删减**：外部 WAV/OGG 打击音效导入（06.15）。

### 06-C. 动态回馈（Dynamic Hit Feedback）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 06.20 / 06.23 | Chord-aware Feedback | 单押、双押、三押、四押具有不同的视觉与声音重量，动态音频回馈合并于此。 |
| 06.21 | Density-aware Feedback | 高密度音符适当缩短或抑制回馈，保证可读性。 |
| 06.22 | Judgment-aware Feedback | 根据判定品质调整回馈。 |

设计约束：

- Input Feedback 与 Hit Feedback 分离，按键响应不能等待多押识别完成。
- 多押整体效果在即时的单键回馈基础上补充，而不是延迟第一键响应。
- 视觉和音频回馈由判定事件触发，但不能反向影响判定与计分。
- 高密度连打时优先保持后续音符可读性，不依赖全屏震动或大量粒子。
- Mine、Miss 等负面反馈应能与正常击中清楚区分。

### 06-D. 玩家设置（06.24–06.28 的精简替代）

只暴露四个主要设置：

| 设置 | 取值 |
| --- | --- |
| Visual Intensity | 0–100%，控制附加视觉特效强度；默认 100%。 |
| Hit Sound | Off / Percussive（默认 Percussive）。 |
| Hit Sound Volume | 0–100%；默认 100%。 |
| Dynamic Hit Feedback | On / Off；默认 On。 |

不提供单独的粒子设置、完整特效预设系统或特效编辑器。动画曲线、粒子数量、回弹幅度及持续时间由开发者调校。

> 具体内建音效、视觉效果组合与动态回馈强度属于待实机验证的设计。目标是提高手感，而不是机械地完成所有特效。

---

## M07 — 背景与影片（Multimedia）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 07.01 | Background Image | 显示曲包自带背景图片。 |
| 07.02 | Background Video / MV | 播放曲包自带影片。 |
| 07.03 | BGCHANGES | 支持譜面指定的背景资源切换。 |
| 07.04 | A/V Synchronization | 影片跟随音乐时钟，正确处理暂停、恢复、重试及 Music Rate。 |
| 07.05 | Background Brightness | 可调整背景亮度。 |
| 07.07 | Video Toggle | 可关闭背景影片。 |
| 07.08 | Aspect Ratio | 默认保持原始影片比例，不提供多种缩放模式。 |
| 07.10 | Fallback | 影片失败退回图片，无图片则使用纯色。 |
| 07.11 | Non-blocking Decoding | 影片解码不得阻塞输入、判定或音频输出。 |

影片音轨静音，以谱面指定的音频为准。

**A → B 删减**：背景模糊（07.06）、多种视频缩放模式、自定义全局背景（07.09）。不支持 Lua 背景动画及任意背景转场脚本。

---

## M08 — 评分与难度（Scoring & Difficulty）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 08.01 | Wife3 | 使用连续型准确率评分。 |
| 08.02 | W1–W5 / Miss | 使用标准离散判定等级。 |
| 08.03 | Combo / Max Combo | 当前连击及最大连击。 |
| 08.04 | Hold / Roll / Mine Scoring | 正确纳入对应音符的计分。 |
| 08.05 | MinaCalc | 使用 Etterna 难度计算体系。 |
| 08.06 | MSD Overall | 显示综合谱面难度。 |
| 08.07 | Skillsets | 保留细分技能难度计算结果，不要求全部显示。 |
| 08.08 | Rate-dependent MSD | 计算对应 Music Rate 的难度。 |
| 08.09 | Grade | 显示最终等级评价。 |

MinaCalc 八个维度：Overall、Stream、Jumpstream、Handstream、Stamina、JackSpeed、Chordjack、Technical。

**A → B 删减**：自定义判定严格度（08.10）、生命值与 Fail 判定（08.11）。所有玩家均可完整游玩歌曲。

Wife3、标准判定、Grade 与 MinaCalc 的具体版本及与 Etterna 的数值一致性需要通过测试确认。

---

## M09 — 本地成绩与统计（Local Scores）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 09.01 | Local Scores | 保存本地完整游玩成绩。 |
| 09.02 | Personal Best | 记录个人最佳成绩。 |
| 09.03 | Play History | 保留历史游玩记录。 |
| 09.04 | Rate-specific Scores | 不同 Music Rate 分别记录和比较。 |
| 09.05 | Judgment Counts | 统计各判定等级及 Miss 数量。 |
| 09.06 | Mean Offset | 显示平均按键偏差。 |
| 09.07 | Timing Distribution | 显示按键时间偏差分布。 |
| 09.12 | Assisted Score Handling | Autoplay 不计入正式成绩。 |

### 结算页内容

- Wife3 Accuracy 与 Grade。
- Max Combo、MSD、Mean Offset。
- Timing Distribution、各判定等级数量。
- Back to Library、Retry、Replay。

底层保存完整判定事件，以便后续分析及 Replay 使用，但当前不开发复杂的分析界面。

**A → B 删减**：各轨道判定分析（09.08）、Miss Timeline（09.09）、历史准确率图表（09.10）、累积游玩时间统计（09.11）。保留历史记录本身。

---

## M10 — Replay 系统

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 10.01 | Input Event Recording | 记录按键按下与释放。 |
| 10.02 | Event Timestamps | 保存精确事件时间戳。 |
| 10.03 | Replay Metadata | 保存谱面识别码、播放倍率、判定及相关时间设置。 |
| 10.04 | Replay Playback | 使用游戏引擎回放原始游玩过程。 |
| 10.05 | Current Appearance | 默认使用当前游戏外观回放。 |
| 10.06 | Pause / Resume | 支持 Replay 暂停与恢复。 |
| 10.09 | Engine Version | 保存判定引擎版本，以处理历史 Replay 兼容性。 |

Replay 采用输入事件记录，而非影片录制。保留原始成绩，避免未来引擎变更后重新计算结果覆盖原成绩。

从结算页或历史成绩进入 Replay，不单独开发 Replay 管理器。

**A → B 删减**：Replay 播放速度调整（10.07）、Replay 导入与导出（10.08）。

---

## M11 — 延迟与校准（Latency & Calibration）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 11.01 | Global Offset | 全局时间偏移校准。 |
| 11.02 | Song Offset | 个别歌曲的时间偏移修正，独立于原始曲包保存。 |
| 11.03 | Visual Offset | 独立调整视觉位置，不影响实际判定。 |
| 11.04 | Calibration Tool | 通过节拍音和按键辅助估计整体偏差。 |
| 11.05 | Low-latency Audio | 低延迟音乐和打击音效输出。 |
| 11.06 | Low-latency Input | 低延迟键盘事件处理。 |
| 11.07 | Frame-independent Judgment | 判定不受渲染 FPS 影响。 |
| 11.08 | Stable Frame Pacing | 稳定帧时间，避免画面抖动和卡顿。 |

**A → B 不删减。** 这是打击感的工程基础，不能用视觉特效弥补不稳定的输入、音讯或画面延迟。

---

## M12 — 系统与设置（System）

| 编号 | 功能 | 说明 |
| --- | --- | --- |
| 12.01 | Windowed | 窗口模式。 |
| 12.02 / 12.03 | Fullscreen | 全屏模式；不将无边框模式作为独立用户选项。 |
| 12.04 | FPS Limit | 可调整帧率上限。 |
| 12.05 | VSync | 垂直同步开关。 |
| 12.06 | High Refresh Rate | 高刷新率显示器支持。 |
| 12.07 | HiDPI / UI Scaling | 高分辨率及界面缩放。 |
| 12.09 | Volume Controls | 游戏音乐与打击音效独立音量；总音量交由系统控制。 |
| 12.10 | Keyboard Navigation | 主要页面支持完整键盘操作。 |
| 12.11 | Mouse Navigation | 支持鼠标操作。 |
| 12.12 | Local Config | 可读的本地配置文件，具体格式待定。 |
| 12.13 | Local Database | 独立存储曲库索引、成绩、收藏、Replay 等信息。 |
| 12.14 | Reset Settings | 恢复默认设置。 |
| 12.15 | Logging | 日志与错误报告。 |

使用操作系统默认音频输出设备。平台选型需重点考虑原生 Linux、Wayland 与 X11，具体支持范围在技术设计阶段确定。

**A → B 删减**：独立无边框模式选项、游戏内音频输出设备选择（12.08）、独立游戏主音量。

---

## M13 — 明确排除的功能（Excluded Features）

| 类别 | 不纳入 B 方案的功能 |
| --- | --- |
| 线上服务 | 账号、排行榜、多人对战、观战、云端同步、反作弊、在线曲包搜索与下载。 |
| 曲包管理 | 曲包商店、自动下载与更新、ZIP/SMZIP 安装器、实时目录监控。 |
| 歌曲库 | 自定义播放清单、BPM/长度筛选。 |
| 游戏模式 | 6K/7K/8K、舞蹈模式、专用练习模式、A–B 循环、区段跳转练习、谱面编辑器。 |
| 游戏控制 | Mirror、Shuffle/Random Modifier、M-Mod、Preserve Pitch、每轨多键绑定、生命值与 Fail、自定义判定严格度。 |
| 外观 | 外部 NoteSkin、Lua Theme、HUD 自由编辑、自定义字体与动画、NoteField 自由定位、全局自定义背景。 |
| 打击感 | 外部音效导入、独立 Combo Pulse、粒子/动画编辑器、任意特效脚本。 |
| 多媒体 | 背景模糊、多种视频缩放选项、Lua 背景动画、特殊转场脚本。 |
| 成绩与 Replay | 复杂历史分析、各轨道统计界面、Miss 时间轴、累计游玩时间统计、Replay 导入导出及回放变速。 |
| 其他 | 成就、经验值、玩家等级、每日任务、插件商店、Gamepad、多用户 Profile。 |

注：随机选歌（M02）与打乱音符轨道的 Random Modifier 不同，前者保留，后者排除。

---

## 2. 应用界面与操作流程

仅设置四个主要页面，不开发独立 Main Menu。启动游戏直接进入 Library。

| 页面 | 主要内容 |
| --- | --- |
| Library | 曲包浏览、Fuzzy Search、MSD 筛选、歌曲预览、收藏、最近游玩、PB、Refresh。 |
| Gameplay | 4K 游玩、三种内建音符样式、背景 MV、HUD 与打击回馈。 |
| Results | 评分、判定统计、时间偏差分布、历史成绩入口、Replay、Retry。 |
| Settings | 曲库目录、按键、显示、音讯、滚动速度、配色、打击效果及延迟校准。 |

```mermaid
flowchart TD
    Start[启动游戏] --> Library[Library]
    Library --> Gameplay[Gameplay]
    Library <--> Settings[Settings]
    Gameplay --> Pause[Pause]
    Pause --> Gameplay
    Gameplay --> Results[Results]
    Gameplay --> Library
    Results --> Library
    Results --> Gameplay
    Results --> Replay[Replay]
    Library --> Replay
    Replay --> Results
```

Replay 是成绩相关的回放状态，不是独立的管理页面。

## 3. 模块组织（概念）

```text
Application
├── Content System           M01–M02
│   ├── Pack / Simfile Parser
│   └── Song Library / Index
├── Rhythm Engine            M03–M04
│   ├── Timing / Input / Judgment
│   └── Gameplay Session
├── Presentation             M05–M07
│   ├── NoteField / HUD
│   ├── Hit Feedback
│   └── Background / Video
├── Performance System       M08–M10
│   ├── Wife3 / MinaCalc
│   ├── Local Scores
│   └── Replay
└── Platform Layer           M11–M12
    ├── Clock / Audio / Input
    ├── Window / Rendering
    └── Config / Storage
```

核心引擎不应依赖具体的 UI 或渲染框架。曲库资源与用户数据分离；多媒体、判定、回馈与持久化之间尽可能解耦。

## 4. 优先验证的工程问题

以下为实现阶段的验证重点，不是已完成的测试结果：

1. SM/SSC 谱面解析、Timing 事件与 Etterna 实际曲包兼容性。
2. Wife3、判定窗口及 MinaCalc 的版本、复用方式、数值一致性与许可证。
3. 音讯播放时钟、输入时间戳、低延迟打击音效及稳定帧时间。
4. 背景影片在正常播放、暂停、重试、变速及 Replay 下的同步与资源占用。
5. Hold / Roll / Mine / Lift / Fake 的正确判定，以及高密度同轨音符和多押情况。
6. Replay 的可重复性、谱面识别码稳定性及历史引擎版本处理。
7. 依赖现代化、Linux 平台兼容性、启动速度、内存占用与运行性能。

### 打击感 Prototype

使用同一首歌、相同谱面、滚动速度、Music Rate 与判定规则，对比以下四种开发测试配置：

| 配置 | 视觉回馈 | 打击音效 | 动态回馈 |
| --- | --- | --- | --- |
| P-A | 基础 | 无 | 无 |
| P-B | 强化 | 无 | 无 |
| P-C | 强化 | 有 | 无 |
| P-D | 强化 | 有 | 有 |

验证目标：在不同难度和密度的谱面上，判断哪些回馈真正改善手感，并检查音符可读性、音效延迟和混音质量。测试配置不是最终面向玩家的四种预设。

## 5. 最终范围总结

B 方案保留 Etterna 曲包兼容、4K 游戏逻辑、Wife3、MinaCalc、本地成绩、Replay、模糊搜索和背景影片；外观仅提供 Arrow / Circle / Block 及有限配色和布局设置；不做线上功能、独立练习模式或通用主题扩展系统。

**核心目标：让现有 Etterna 曲包在一个依赖更现代、运行更轻量、操作更直接、打击感更好的单机游戏中被正常游玩。**

实际资源占用、曲包兼容率及打击感改善程度尚未验证，具体技术栈与实现阶段安排留待后续设计。
