# Quatrill — Technical Stack Report

- **版本**：v0.4
- **日期**：2026-12-11
- **产品基准**：Feature Specification B v0.1（Minimal Edition）
- **状态**：主要技术路线已确认；第三方集成、时钟精度及兼容性仍待 Technical Pilot 验证。

## 1. 目标与设计约束

开发一款轻量、现代化、本地优先的 StepMania-like 4K 键盘音游，兼容 Etterna 曲包，保留 Wife3 与 MinaCalc，重点改善打击感、音画同步和运行流畅度。

技术选型服务于 B 方案，而非重新实现 Etterna 的所有能力。

- **Linux First**：优先支持 Wayland / X11；Windows 作为后续移植目标，不作为首版验收要求。
- **Lightweight**：避免大型游戏引擎、浏览器运行时、Lua VM、通用主题和插件系统；实际依赖体积与资源占用需要测量。
- **Local-first**：本地曲包、配置、成绩与 Replay，无账号或网络服务依赖。
- **Low latency**：音讯时钟为主，判定不依赖渲染 FPS；音效与视觉回馈尽可能及时。
- **Reuse over reinvention**：复用成熟的底层库、谱面解析和难度计算器，不以 Pure Rust 为目标。
- **Keyboard-first**：GUI 支持 Vim-style 导航，同时保留普通键盘与鼠标操作。
- **Minimal scope**：不开发 Command Mode、TUI、专用练习模式或外观编辑平台。

## 2. 技术栈总表

状态定义：**确定**表示当前架构决策；**候选**表示优先采用、须经集成测试；**建议**表示实现层面的默认选择。确定技术路线不代表相应库已经成功编译或经过性能验证。

| 模块 | 技术 | 状态 | 用途 |
| --- | --- | --- | --- |
| Language | Rust | 确定 | 主程序、游戏逻辑、媒体调度 |
| Build | Cargo Workspace | 确定 | 模块组织、构建与测试 |
| Window / Input | SDL3 / sdl3-rs | 确定 | 窗口、键盘、鼠标、时间戳、平台事件 |
| Rendering | SDL3 Renderer | 确定 | 2D 图形、纹理、背景、音符、特效 |
| GUI | egui + egui-sdl3 | 候选 | 曲库、设置、结算与暂停界面 |
| Audio Output | CPAL（优先评估 0.18 系列） | 确定 | 专用音讯输出、回呼、播放时间戳 |
| Audio Mixer | Native Rust | 确定 | 音乐、打击音效、倍率、混音 |
| Audio Clock | Native Rust + CPAL timestamps | 确定 | 音讯时间估计与时钟域映射 |
| Media Decoder | FFmpeg / ffmpeg-next | 确定 / 绑定待验证 | 音讯、影片解码及格式转换 |
| Simfile Parser | rssp + Adapter | 候选 | SM/SSC 基础解析及格式兼容 |
| Timing Compiler | Native Rust | 确定 | Beat / Row / Time 及显示位置映射 |
| Internal Chart | Native Rust | 确定 | 独立于第三方 Parser 的内部谱面 |
| Judgment / Replay | Native Rust | 确定 | 判定、状态推进、事件回放 |
| Scoring | Wife3 Rust Port | 确定 | 参考 Etterna 原始码移植 |
| Difficulty | minacalc-rs 527.1 系列 | 候选 | 复用 MinaCalc v527，兼容 MSD |
| Fuzzy Search | nucleo | 建议 | 歌曲、作者、曲包等多字段搜索 |
| Storage | SQLite / rusqlite | 建议 | 曲库索引、难度缓存、成绩与收藏 |
| Configuration | serde + TOML | 建议 | 可读本地设置 |
| Logging | tracing | 建议 | 日志、错误及调试信息 |
| CLI | clap（必要时） | 建议 | 最小启动、曲库扫描及调试入口 |
| Interaction | GUI + Vim Mode | 确定 | 不含 Command Mode、TUI |

具体 crate 版本、feature flags、系统库 ABI 与链接方式由 Pilot 确认后锁定至 Cargo.lock；不将本文的版本候选视为已验证的依赖清单。

## 3. 总体架构

```mermaid
flowchart TD
    UI[Application / egui / Vim Navigation] --> CORE[Quatrill Core]
    UI --> CONTENT[Content Engine]
    UI --> MEDIA[Media Engine]
    UI --> RENDER[Presentation]
    CONTENT --> CORE
    MEDIA --> CORE
    CORE --> RENDER
    MEDIA --> RENDER
    RENDER --> SDL[SDL3: Window / Input / Renderer]
    SDL --> UI
    MEDIA --> CPAL[CPAL: Audio Output]
    MEDIA --> FF[FFmpeg: Decoder]
    CONTENT --> RSSP[rssp Adapter]
    CONTENT --> MINA[MinaCalc FFI]
    CONTENT --> DB[SQLite / nucleo]
```

### 3.1 模块职责与边界

| 模块 | 职责 | 边界 |
| --- | --- | --- |
| Quatrill Core | Chart、Timing、Judgment、Wife3、Session、Replay | 不依赖 SDL3、CPAL、egui、FFmpeg 或 SQLite |
| Content Engine | 曲包扫描、解析适配、缓存、MinaCalc、搜索 | 不负责游戏实时判定与渲染 |
| Media Engine | 音讯输出、混音、时钟、音讯及影片解码 | FFmpeg 只提供解码；CPAL 负责输出 |
| Presentation | NoteField、HUD、打击特效、影片纹理、egui | 不修改判定结果、不提供独立歌曲时钟 |
| Application | 页面状态、Action Dispatcher、Keymap、资源生命周期 | 连接各模块，不在 GUI 中实现核心判定 |

核心游戏引擎应能在没有窗口、GPU、声卡的情况下，用编译好的谱面及带时间戳的事件完成判定、评分与 Replay 测试。

## 4. SDL3 + egui

### 4.1 已确认决策

**SDL3 负责窗口、渲染与输入；CPAL 专门负责音讯。** 不再将 SDL3 Audio 列为并行开发方案。

- SDL3 负责 Wayland / X11 窗口、输入事件、显示模式及 2D 渲染。
- egui 负责 Library、Settings、Results、暂停菜单及文本输入。
- 游戏画面由 SDL3 Renderer 直接绘制，不以 egui Widget 或 Painter 作为高速音符的主渲染路径。
- 单窗口、单渲染生命周期；每帧统一提交与 present，避免多个组件分别清屏或提交。

### 4.2 渲染能力

| SDL3 API | 用途 |
| --- | --- |
| `SDL_RenderGeometry` | 音符几何、粒子与简单特效 |
| `SDL_RenderTexture` | 背景、音符、光晕与 HUD 纹理 |
| `SDL_UpdateTexture` / `SDL_UpdateYUVTexture` | 解码后影片帧上传 |
| `SDL_SetRenderTarget` | 必要时进行离屏合成 |
| `SDL_SetRenderVSync` | 垂直同步及帧节奏控制 |
| `SDL_SetRenderViewport` | 区域布局与裁切 |

初版通过几何、半透明纹理、混合模式和动画曲线实现打击效果，不预先引入 Shader 框架、Vulkan Pipeline 或 wgpu。HUD 文字渲染与中日韩字体覆盖须在 T01 中验证；优先复用现有字体图集能力，必要时再引入最小字体渲染依赖。

### 4.3 egui 集成策略

优先使用 `egui-sdl3` 的事件转换、Canvas Painter、剪贴板及游标功能。重点检查 crate 版本兼容、Canvas 所有权、纹理更新、裁切状态、DPI、IME 及统一 present。

如果第三方 Adapter 无法满足共用 Renderer 的要求，优先维护或抽取一个薄适配层；不因此直接改用大型游戏引擎或另一套完整 GPU 框架。

### 4.4 渲染调度

| 页面 | 策略 |
| --- | --- |
| Library / Settings / Results | 事件驱动，结合 egui repaint 请求、预览及后台更新通知 |
| Gameplay / Replay | 持续渲染，按目标刷新率进行帧节奏控制 |
| Pause | 静态时按需渲染，倒数或动画时按需持续更新 |

渲染应基于当前歌曲时钟直接计算音符位置，不以累计帧位移作为时间来源。掉帧时允许视觉跳过中间帧，但不能影响判定。

## 5. CPAL 音讯引擎与时钟

### 5.1 职责划分

```mermaid
flowchart TD
    FF[FFmpeg Decoder] --> PCM[Music PCM]
    BANK[Preloaded Hit Sounds] --> MIX[Native Rust Mixer]
    PCM --> MIX
    INPUT[Judgment Events] --> Q[Bounded Event Queue]
    Q --> MIX
    MIX --> CPAL[CPAL Output Callback]
    CPAL --> DEV[System Audio Device]
    CPAL --> CLK[Audio Clock Estimator]
    SDL[SDL3 Input Timestamps] --> MAP[Clock-domain Mapping]
    MAP --> CLK
    CLK --> GAME[Judgment / Rendering / Video / Replay]
```

CPAL 的选择依据是其底层音讯 I/O、OutputStreamTimestamp 及 Stream Clock 能力；实际 Linux 后端（PipeWire、PulseAudio、ALSA 等）、缓冲区支持及时间戳质量须通过所选版本和设备测试确定。

### 5.2 三个时间坐标

| 坐标 | 含义 |
| --- | --- |
| System Time | 单调系统时钟；SDL3 输入事件与渲染时刻 |
| Song Time | 估计正在输出的原始歌曲时间；游戏唯一权威播放时间轴 |
| Chart Beat / Row | 谱面节拍和 Row；经 Timing Map 映射到 Song Time |

CPAL 音讯回呼中记录音讯帧与预期播放时刻之间的关系，而不是将已提交到缓冲区的帧数直接视为已经听到的音乐。

示意结构（非最终 API）：

```rust
struct AudioClockAnchor {
    source_frame: u64,
    playback_timestamp: StreamInstant,
    source_sample_rate: u32,
    music_rate: f64,
}
```

在稳定播放区间，歌曲时间可估算为：

```text
song_time(T) = source_frame / source_sample_rate
             + music_rate * (T - playback_timestamp)
```

Music Rate 为 r 时，若判定窗口以实际经过的毫秒定义，则歌曲时间差需要除以 r 才能转换成实际时间误差。具体判定、暂停、恢复及倍率语义应和 Etterna 对照确认。

### 5.3 时钟域映射与校准

- 不假设 SDL3 的 `SDL_GetTicksNS()` 与 CPAL `StreamInstant` 具有相同时间原点。
- 通过成对采样建立跨时钟域映射，检测抖动、漂移与异常值。
- 按键判定使用事件发生时的时间戳，而非下一次渲染时读取的时间。
- 处理倒数、暂停恢复、重新开始、音讯 underrun 及装置断开等时钟不连续事件；旧锚点不得跨 Session 误用。
- Global Offset、Song Offset、Visual Offset 分开管理；视觉校准不得改变评分。
- Playback Timestamp 是后端提供的播放时间估计，不等同于声学输出的真实物理测量；端到端延迟需使用 loopback 或外部设备验证。

### 5.4 Mixer

初版采用一个 Music Voice 加有限数量的 SFX Voices，使用 Float32 混音，支持独立音乐/打击音量、变速重取样、headroom 及防削波。

- 普通长度歌曲可在进入游戏前预解码为 PCM；48 kHz 双声道 Float32 三分钟约 65.9 MiB。
- 超长歌曲采用有界缓存的串流方案，避免无限制内存增长；阈值待测。
- 打击音效预加载到内存，按有效判定触发。
- SFX 与音乐使用同一个输出 Stream，不引入独立播放时钟。
- 变速不保持音高，符合 B 方案。使用质量足够的重取样，具体实现或复用库待测试。
- Audio Callback 不做文件 I/O、视频解码、SQL、日志格式化、阻塞锁等待或动态内存分配；预分配事件队列及 voice pool，定义满队列与错误处理行为。

### 5.5 缓冲区测试

| Buffer（frames） | 48 kHz 单缓冲时长 |
| --- | ---: |
| 64 | 1.33 ms |
| 128 | 2.67 ms |
| 256 | 5.33 ms |
| 512 | 10.67 ms |
| 1024 | 21.33 ms |

以上并非端到端延迟。优先测试 128 / 256 / 512 frames，依据实际 underrun、延迟及 CPU 表现选择默认值，不强迫所有设备使用相同缓冲区大小。

## 6. FFmpeg 多媒体解码

FFmpeg 负责文件解码和格式转换；播放时序、混音与同步由 Media Engine 控制。

- 音讯：兼容曲包常见 MP3、OGG、WAV 等格式，转换为内部 PCM。
- 影片：支持曲包背景影片及 BGCHANGES；参考 Etterna 资源定位规则。
- 影片由独立 Worker 解码，以 PTS 对齐歌曲时间，使用有限大小的帧队列。
- 渲染时选择适合当前歌曲时间的帧；允许跳过过期帧，不能阻塞输入、音讯或判定。
- 背景影片原音轨默认静音；音讯来源由谱面指定。
- 暂停、恢复、Retry 与 Music Rate 必须保持音画同步；失败退回背景图片或纯色。
- 不执行曲包中的 Lua 或任意背景脚本。

`ffmpeg-next` 是当前 Rust binding 候选，具体支持的 FFmpeg 系统库版本、解码格式、资源消耗及发行授权须在构建阶段核对。

## 7. SM / SSC 与曲包处理

### 7.1 复用策略

优先尝试 `rssp`，只复用所需的 Simfile 解析、Metadata 与 Timing 提取能力，不引入无关的 ITG 足部分析、Course 系统或统计图生成等产品功能。若无法通过现有公开 API 提取完整数据，可评估抽取解析子模块或编写自己的 Parser；这不影响 Quatrill Core 接口。

```text
Etterna Songs directory
  -> Pack Scanner
  -> rssp / Parser Adapter
  -> Native Chart + Timing Map
  -> Timing Compiler
  -> Compiled Chart
  -> Gameplay / MinaCalc / Replay
```

### 7.2 Native Chart 与 Timing Compiler

```rust
// 数据结构示意；类型及边界条件将在实现时完善。
struct Chart {
    id: ChartId,
    metadata: ChartMetadata,
    timing: TimingMap,
    notes: Vec<Note>,
}

struct Note {
    row: i32,
    lane: u8,
    kind: NoteKind,
}

enum NoteKind {
    Tap,
    Hold { end_row: i32 },
    Roll { end_row: i32 },
    Mine,
    Lift,
    Fake,
}

struct CompiledNote {
    id: NoteId,
    lane: u8,
    beat_row: i32,
    hit_time_us: i64,
    end_time_us: Option<i64>,
    kind: NoteKind,
    judgable: bool,
}
```

内部保留 Beat Row 与时间信息。Timing Compiler 应覆盖 BPM、Offset、Stop、Delay、Warp、Fake、Scroll、Speed、SSC chart-specific timing，以及 Etterna 对历史负 BPM / 负 Stop 的转换规则。不能把所有 Timing 事件简单等同为 BPM 积分，也不能假定 Beat 与时间之间始终一一对应。

- C-Mod 使用时间坐标，X-Mod 使用适当的 Beat / Scroll 映射。
- 判定直接使用编译完成的目标时间和可判定标记。
- 曲库扫描可先读取 Metadata，并按需或后台解析、编译难度计算所需的音符；进入游戏前必须准备好完整 Compiled Chart。
- 只支持 4K；其他模式明确标记不支持，不应被误当成 4K 谱面。
- 对损坏或不支持的谱面提供诊断，不影响其他曲包。

### 7.3 曲库与缓存

- 多个用户配置的 Songs 路径；只读访问原始曲包。
- 手动 Refresh，增量检测新增、修改及删除文件；无实时目录监听和游戏内下载。
- 使用稳定内容识别码关联谱面、成绩与 Replay，不以文件路径作为唯一身份。
- 缓存和持久成绩分离，缓存重建不能导致历史成绩丢失。
- SQLite 保存曲库索引、难度缓存、收藏、历史与成绩；nucleo 负责搜索匹配。
- 数据库及难度计算任务在后台运行，Gameplay 期间限制或暂停非必要任务。

## 8. MinaCalc 与 Wife3

### 8.1 MinaCalc

此前源码调研识别到 Etterna 使用 MinaCalc v527，候选 `minacalc-rs` 为对应的 527.1 系列。优先复用其 C++ 核心及 Rust FFI，而非重写算法。

MinaCalc 需要按时间排序的 4K 音符 Row 与 Bitmask；同一 Row 的多押合并。前处理必须复现 Etterna 的序列化规则，包括 Tap/Hold Head/Roll Head 的处理、不可判定 Warp/Fake 区间及非参与音符的排除、时间原点和倍率语义。

- 保留 Overall 与七个技能维度（Stream、Jumpstream、Handstream、Stamina、JackSpeed、Chordjack、Technical）。
- 以 Etterna 的标准 MSD Solver Goal 0.93 及标准倍率缓存为参考。
- 0.7x–2.0x 标准倍率与非标准倍率插值/外推规则须对照实际实现；避免重复应用倍率。
- Worker 各自创建并复用 Calculator，避免跨线程共享非 Send/Sync 对象。
- Cache Key 至少包含谱面内容/Timing 标识、MinaCalc 版本、序列化版本和计算配置。

FFI 将引入 C++ Toolchain；此前调研中 minacalc-sys 的构建还涉及 libclang/bindgen 等，实际要求与链接方式待验证。相同算法版本不保证输出相同，必须测试输入序列化及最终难度结果。

### 8.2 Wife3

参考 Etterna 原始码移植为 Rust，实现固定标准判定窗口与 Wife3 连续评分。此前调研记录的参考值为满分 +2、Miss −5.5、Hold Drop −4.5、Mine Hit −7；最终以所选 Etterna 源码及测试向量为准。

测试范围不仅包括 Wife3 函数曲线，还应包含同轨密集音符匹配、多押、Hold/Roll、Mine、Lift、Fake、Miss、Combo、最大可能分数与完整成绩累计。Autoplay 不计入正式成绩，采用 B 方案的 No Fail，不实现生命值系统。

## 9. 打击感与游戏渲染

B 方案以 Arrow / Circle / Block 三种内建几何形状、可调配色、NoteField 宽度与背景透明度为主；固定居中布局、Standard / Minimal HUD。不提供外部 NoteSkin、主题或特效编辑器。

区分 Input Feedback 和 Hit Feedback：按键立即产生 Receptor 反应；有效判定产生额外光效、轨道闪光、粒子、声音及长按效果。Mine 使用独立回馈。

动态打击回馈（多押、密度、判定品质）是需要实际游玩验证的设计候选，不应为了等待其他按键而延迟第一个按键的即时回馈。高速连打需支持重触发与累积控制；特效不能遮挡后续音符。

仅提供有限设置：视觉强度、内建音效选择/关闭、音效音量、动态回馈开关。具体动画时长、粒子数量及混音策略由开发者调校。打击感 Prototype 沿用 Feature Specification B 的对照思路，不预设动态效果必然优于简单效果。

## 10. GUI 与 Vim Mode

仅保留三个主要输入模式：

| Mode | 职责 |
| --- | --- |
| Normal | 歌曲库、设置、结算等页面导航 |
| Search | Fuzzy Search 及文本输入；普通字符交由 egui |
| Gameplay | 独立四轨输入、暂停、重试及退出；停用 Vim 导航 |

其他文本编辑控件同样必须遵守焦点规则，避免 Vim 快捷键吞掉文本输入。Gameplay 使用可配置 SDL Scancode，处理 keydown/keyup、忽略系统重复按键事件，并处理失焦时的按键状态。

| 快捷键（Normal Mode） | 操作 |
| --- | --- |
| `j` / `k` | 上下移动 |
| `h` / `l` | 切换区域 |
| `gg` / `G` | 列表顶端 / 底端 |
| `Ctrl-d` / `Ctrl-u` | 半页移动 |
| `/` | 进入搜索 |
| `Enter` | 确认 / 开始游玩 |
| `f` | 收藏 |
| `r` | 随机选歌 |
| `Tab` | 切换谱面 |
| `+` / `-` | 调整 Music Rate |
| `Esc` | 返回 |
| `?` | 快捷键说明 |

普通方向键与鼠标仍可使用；Vim Mode 可关闭。GUI、普通快捷键及 Vim 快捷键通过同一 Action Dispatcher 触发业务操作。首版不实现 `:` 命令、Vim Script、TUI 或 Ratatui；简单 CLI 仅作为可选开发工具，不是完整交互入口。

## 11. Replay、配置与本地存储

Replay 记录精确按键事件、谱面内容标识、倍率、Offset、判定规则和引擎版本，同时保存原始成绩。回放使用记录时间轴和当前外观，不录制视频；可暂停和恢复，不要求导入/导出、变速回放或专用管理器。

核心判定应尽量确定性：相同编译谱面、时间戳、规则及输入序列得到一致结果。引擎更新或谱面修改时须能识别不兼容 Replay，不静默改写原成绩。

建议遵循 XDG Base Directory（`quatrill` 为正式项目名）：

```text
~/.config/quatrill/config.toml
~/.config/quatrill/keymap.toml
~/.local/share/quatrill/scores.db
~/.local/share/quatrill/replays/
~/.cache/quatrill/library.db
```

TOML 用于可读配置，SQLite 用于结构化持久化。需要设置默认值、重置、迁移和错误诊断；不修改 Etterna 原有设置及用户数据。

## 12. 建议工程目录

采用适度拆分的 Cargo Workspace，不为每个小功能单独创建 crate：

```text
quatrill/
├── Cargo.toml
├── Cargo.lock
├── crates/
│   ├── core/          # Chart / Timing / Judgment / Wife3 / Session / Replay
│   ├── content/       # Parser Adapter / Scanner / Search / MinaCalc / SQLite
│   ├── media/         # CPAL / Audio Clock / Mixer / FFmpeg / Video Queue
│   └── app/           # SDL3 / egui / Renderer / Effects / Actions / Keymap
├── assets/            # 内建字体、图形及打击音效（确认授权）
├── tests/             # Timing / Scoring / Replay / Integration fixtures
└── docs/              # 产品规格、技术报告与测试记录
```

目录及 crate 名称均为初步建议。依赖方向以 core 不依赖平台和 GUI 为基本约束。

## 13. Technical Pilot 与验收

以下为开发前或早期工程验证，不是已取得的实验结果。目的在于验证当前技术路线并解决具体风险，而非重新进行全面选型。

| ID | 验证项目 | 核心任务 | 初步验收目标 |
| --- | --- | --- | --- |
| T01 | SDL3 + egui | 共享窗口/Renderer、输入焦点、字体、DPI、NoteField 与纹理 | Wayland / X11 可用；单次 present；目标 144 Hz 稳定渲染；闲置按需更新 |
| T02 | CPAL Clock + Mixer | Playback Timestamp、跨时钟映射、音乐与 Hit Sound 混音 | 30 分钟连续播放无明显漂移/underrun；内部时钟拟合残差 P99 目标 <2 ms；记录真实测量条件 |
| T03 | Simfile Compatibility | SM/SSC Adapter、Timing Compiler、曲包资源解析 | 初步覆盖至少 500 份真实谱面；支持范围内合法 4K 谱面全部解析；对照音符时间差目标 <1 ms |
| T04 | MinaCalc + Wife3 Parity | 序列化、标准倍率、边界条件及成绩测试向量 | 八项 MSD 与 Etterna 显示精度（两位小数）一致；Wife3 及累计评分数值按约定容差一致 |

测试时应记录 Linux 后端、刷新率、设备、Buffer Size、crate 版本及样本范围。时钟残差不是输入到实际声音的延迟；如无物理 loopback 或外部测量，仅报告内部时钟数据，不宣称已达到端到端低延迟。

### 13.1 性能目标

| 指标 | 初步目标 |
| --- | --- |
| 已缓存曲库冷启动 | 约 1 秒 |
| 闲置内存 | 目标低于 100 MiB |
| 无预览或动画时的闲置 CPU | 接近 0% |
| 游戏刷新率 | 支持 60 / 120 / 144 / 240 Hz，实际稳定性按设备测量 |
| 输入判定 | 不依赖 FPS |
| 搜索 | 即时交互响应 |
| 外部在线服务 | 无 |
| 后台常驻进程 | 无 |

上述指标是工程目标而非承诺。尤其 FFmpeg、字体、曲库规模、PCM 及视频缓存都会影响内存与依赖体积。

## 14. 剩余不确定性与处理策略

| 问题 | 处理策略 |
| --- | --- |
| egui-sdl3 的版本兼容、Canvas 生命周期与 IME | T01；必要时维护薄适配层 |
| CPAL 在不同 Linux 后端的时钟精度、缓冲区及断开恢复 | T02；优先修正 CPAL 集成，不并行开发 SDL3 Audio |
| rssp 是否可提取完整 4K Timing 与音符信息 | T03；按需要抽取解析模块或自研 Parser |
| MinaCalc 前处理与 Etterna 数值一致性 | T04；以固定版本及参考输出对照 |
| Wife3 与完整判定行为 | T04；函数和 Session 级回归测试 |
| 背景影片的格式、PTS、性能 | 集成测试；过期帧丢弃、失败回退 |
| 打击感设计是否真正改善体验 | 实际游玩对照；保留最有效的组合 |
| 发行包大小、系统依赖及授权 | 锁定依赖后审计；检查 SDL3、FFmpeg、MinaCalc、字体和音效等实际授权与分发条件 |

## 15. 排除项

- SDL3 Audio 作为并行音讯实现；不预先加入第二套音讯后端。
- Command Mode、内置命令解释器、TUI、Ratatui。
- Electron / WebView、大型通用游戏引擎、通用 Shader 或主题编辑平台。
- Lua VM、外部 NoteSkin、脚本插件及任意背景脚本执行。
- 在线曲包下载、账号、排行榜、多人游戏、反作弊与云端同步。
- 专用练习模式、A–B Loop、譜面编辑器、Preserve Pitch。

其他产品排除项沿用 Feature Specification B v0.1。

## 16. 参考资料与验证说明

以下为上一轮技术调研中采用的项目或文档入口，供后续实现和版本复核使用。本报告是对已经讨论的 v0.4 决策的整理，并未重新进行在线版本审计或编译测试。

- [SDL3 Wiki](https://wiki.libsdl.org/SDL3/FrontPage) / [Rust SDL3](https://github.com/vhspace/sdl3-rs)
- [egui](https://github.com/emilk/egui) / [egui-sdl3 API](https://docs.rs/egui-sdl3/latest/egui_sdl3/)
- [CPAL](https://github.com/RustAudio/cpal) / [CPAL API](https://docs.rs/cpal/latest/cpal/)
- [FFmpeg](https://ffmpeg.org/) / [ffmpeg-next](https://docs.rs/ffmpeg-next/latest/ffmpeg_next/)
- [rssp](https://github.com/pnn64/rssp)
- [minacalc-rs](https://github.com/Glubus/minacalc-rs) / [crate API](https://docs.rs/minacalc-rs/)
- [nucleo](https://github.com/helix-editor/nucleo)
- [DeadSync](https://github.com/pnn64/deadsync) — 参考其音讯、Timing 与解析集成思路，不直接 Fork。
- [Etterna](https://github.com/etternagame/etterna) — 以用户提供的源码版本为兼容性对照基准，重点关注 `RageSound::GetPositionSeconds()`、`NotesLoaderSM`、`NotesLoaderSSC`、`TimingData`、`SerializeNoteData2()`、`Steps::GetMSD()` 与 `wife3()`。

## 17. 最终决策

**Rust + SDL3 Renderer + egui + CPAL + FFmpeg + rssp Adapter + MinaCalc FFI + SQLite + nucleo**。

SDL3 专注于窗口、输入和渲染；CPAL 专注于音讯输出；Rust 自研核心承担 Audio Clock、Mixer、Timing Compiler、Judgment、Wife3 移植、Replay 和打击回馈。复用谱面解析和难度计算生态，不重新建设 StepMania 的历史架构。

本报告不扩展 B 方案的功能边界，不定义完整开发 Roadmap，也不保证尚未测试的库集成与兼容性。下一步以 T01–T04 的小型工程验证为基础，逐步锁定依赖及接口。
