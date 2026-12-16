# Quatrill — Development Roadmap

- 版本：v0.1
- 日期：2026-12-11
- 状态：P3-R06 已验收结案；进入 P3-R07 发布工程（2026-12-17）
- 产品基准：[Feature Specification B v0.1](Feature_Specification_B_v0.1.md)
- 技术基准：[Tech Stack v0.4](Tech_Stack_v0.4.md)
- 目标平台：Linux（Wayland / X11）

## 1. 开发目标与原则

开发一款轻量、现代化、本地优先的 StepMania-like 4K 键盘音游，兼容 Etterna 曲包，保留 Wife3 与 MinaCalc，重点改善低延迟、流畅度与打击感。

- 优先复用成熟实践，不为自研而自研；Etterna 是行为兼容性的主要参考。
- Rust 为主语言；SDL3 负责窗口、渲染及输入；CPAL 专门负责音讯输出；FFmpeg 负责媒体解码。
- egui、rssp、minacalc-rs 等候选集成通过 Phase 1 验证并锁定版本；不把候选依赖当作已经验证的事实。
- 技术 Pilot T01–T04 直接并入正式开发，不另外维护一次性实验工程。
- 每个 Phase 都交付可运行版本；每个 Round 都有具体产物及验收依据。
- 保持 B 方案范围：无线上服务、游戏内曲包下载、专用练习模式、Lua Theme、外部 NoteSkin、Command Mode 或 TUI。
- 优先保障曲包正确性、音讯与输入精度和打击感；不为了缩减功能牺牲这些基础能力。

## 2. 总体路线

| Phase | 定位 | Round | 阶段交付 |
| --- | --- | --- | --- |
| P1 — Foundation | 技术基底、核心引擎与正确性 | R00–R06 | v0.1.0 Engine Prototype：直接启动并玩完真实歌曲 |
| P2 — Playable | 曲库、正式界面、打击感与完整游玩闭环 | R01–R07 | v0.5.0 Playable Alpha：可日常使用 |
| P3 — Polish & Release | Replay、统计、校准、效能与发布 | R01–R07 | v1.0.0 Stable Release：完成 B 方案 |

共 3 个 Phase、21 个 Round。Round 是工程任务单位，不代表等长工期。版本号及数值门槛为规划目标，不是已达成的结果。

```mermaid
flowchart TD
    A[P1 Foundation] --> B[v0.1.0 Engine Prototype]
    B --> C[P2 Playable]
    C --> D[v0.5.0 Playable Alpha]
    D --> E[P3 Polish and Release]
    E --> F[v1.0.0 Stable Release]
```

## 3. P1 — Foundation

**阶段目标：** 建立可信赖的核心引擎，解决 SDL3/egui 集成、CPAL 音讯时钟、SM/SSC 兼容性及 MinaCalc/Wife3 对照四项主要技术问题。暂不追求正式 UI 或完整曲库。

### P1-R00 — Project Foundation

- [ ] 建立 Cargo Workspace：`core`、`content`、`media`、`app`。
- [ ] 确认 Rust toolchain、SDL3、CPAL、FFmpeg、C++ 编译器及必要系统依赖；记录环境与构建方式。
- [ ] 建立 references、测试 fixtures、golden outputs、日志及 benchmark 目录。
- [ ] 准备本地 Etterna 原始码、曲包测试集与参考工具；记录引用版本及许可证。
- [ ] 初始化 Git、Cargo.lock、基本配置及 smoke test；后续各 Round 再锁定实际验证过的依赖。

**交付：** 可编译的 Workspace、环境说明、参考项目清单、最小可运行入口。

**验收：** `cargo build --workspace`、`cargo test --workspace` 可在目标环境执行；本地参考代码不参与正式构建，缺少 references 不影响正常构建。

### P1-R01 — Rendering Foundation（T01）

- [ ] SDL3 窗口、事件循环、输入时间戳及基础渲染。
- [ ] egui-sdl3 共享 Canvas / Renderer：事件转换、焦点、文字输入、剪贴簿、DPI、纹理及单次 present。
- [ ] 四轨动态音符测试画面、基础按键反馈、Debug Panel。
- [ ] 高刷新率、VSync、窗口缩放与 Frame Pacing 测试；非游戏画面按需刷新。
- [ ] 验证 Wayland / X11；若 adapter 不足，修复或抽取其薄层集成代码，不默认更换 SDL3 Renderer。

**交付：** 可同时显示 egui 与动态 NoteField 的技术测试程序。

**验收：** 同一窗口正确渲染 UI 和游戏内容，输入不冲突；目标 144 Hz（具备相应硬件时）稳定渲染，记录帧时间及渲染后端。实际未覆盖的显示环境需注明。

### P1-R02 — Audio Foundation（T02）

- [ ] FFmpeg 音讯解码、PCM 管理与 CPAL 输出。
- [ ] 自研 Mixer：Music Voice、预载 Hit Sound、音量、变速重取样、多音混合与防削波。
- [ ] 建立基于 CPAL playback timestamp 的 Audio Clock，以及 SDL3 时间戳与音讯时钟的映射。
- [ ] 处理开始、倒数、暂停/恢复、停止、设备异常与 underrun；预留 Global / Song / Visual Offset 的基础能力。
- [ ] Audio Callback 不做阻塞 I/O、媒体解码、数据库操作或不必要的分配；采用有界事件传输。
- [ ] 测试 128 / 256 / 512 frames 等缓冲配置，记录稳定性、时钟残差和可用的延迟测量。

**交付：** 能播放歌曲、显示时钟、按键触发音效的音讯测试程序及测量报告。

**验收：** 30 分钟连续播放无明显漂移或 underrun；内部时钟估计残差 P99 初步目标 <2 ms。明确区分内部时钟残差、设备缓冲时间与真实端到端延迟；若无 loopback/外部设备，不宣称已验证物理延迟。

### P1-R03 — Simfile & Timing（T03）

- [ ] 评估 rssp 的 SM/SSC 解析 API 与复用范围，建立 Adapter 和独立 Native Chart。
- [ ] 读取 Metadata、多难度、歌曲资源定位与稳定谱面标识的基础数据。
- [ ] Timing Compiler：Beat / Row / Time、BPM、Offset、Stop、Delay、Warp、Fake、Scroll、Speed、SSC split timing 等。
- [ ] 参考 Etterna 的旧格式语义（含负 BPM/Stop 等边界情况）；编译音符及 Hold/Roll 起止时间、可判定标记和显示数据。
- [ ] 准备至少 500 份真实 4K 谱面及微型合成 fixtures；建立 Etterna 对照输出工具或可复现的等价提取流程。

**交付：** SM/SSC → Native Chart → Compiled Timeline，兼容性报告及测试集。

**验收：** 支持范围内合法 4K 谱面全部成功解析；对照音符时间差目标 <1 ms，并核对音符类型、轨道、数量、长按起止和资源路径。非 4K、损坏或不支持的谱面单独报告，不静默忽略误差。

### P1-R04 — Judgment & Wife3（T04 的评分部分）

- [ ] Tap、Hold、Roll、Mine、Fake、Lift 及密集同轨匹配规则。
- [ ] 精确 Key Down / Key Up 时间戳、Miss、Combo / Max Combo、标准 W1–W5 判定。
- [ ] Rust Wife3 移植：连续误差评分、Miss/Hold Drop/Mine 惩罚、总分与最大可能分数。
- [ ] 独立于渲染 FPS 的事件推进与判定；建立可确定性重放的事件模型。
- [ ] 对照 Etterna 的函数测试向量、判定事件及固定输入序列；测试倍率下的时间窗口。

**交付：** 可 headless 测试的 Quatrill Core、判定日志及 Wife3 对照结果。

**验收：** Wife3 测试向量在约定浮点容差内与参考实现一致；相同谱面、设置与输入时间戳在不同 FPS 下产生一致的判定和分数。单独记录完整评分语义的任何差异。

### P1-R05 — MinaCalc Integration（T04 的难度部分）

- [ ] 复用 minacalc-rs，优先锁定与本地 Etterna 相符的 MinaCalc v527 系列；核实实际版本及绑定 API。
- [ ] 对照 Etterna 的 NoteData 序列化、可判定音符选择、Row bitmask、时间归一化及倍率处理。
- [ ] 计算 Overall 和七项 Skillsets；保留标准倍率表与必要插值逻辑。
- [ ] 定义缓存键：谱面内容、Timing、MinaCalc 版本、序列化版本；每个工作线程独立使用计算器。

**交付：** MinaCalc Adapter、难度结果及与 Etterna 的对照报告。

**验收：** 相同谱面的标准倍率八项难度与参考 Etterna 显示值一致至小数点后两位（初步目标）；如有差异，先核对版本、序列化和浮点误差，不用另造难度算法规避。

### P1-R06 — First Playable Prototype

- [ ] 整合渲染、音讯、谱面、判定、评分及难度计算。
- [ ] 支持指定本地 simfile 启动、倒数、4K 游玩、基础反馈、完整歌曲结束及简单结果显示。
- [ ] 使用熟悉的 Etterna 歌曲完成实机测试；验证低速、高密度及特殊 Timing 谱面。

示例开发入口（规划接口，非已实现命令）：

```bash
cargo run --release -- play /path/to/song/chart.sm
```

**交付：** v0.1.0 Engine Prototype。

**验收：** 能从真实 SM/SSC 谱面完成一次完整游玩，无需正式选歌界面。

### Phase 1 Acceptance Gate

- [ ] Workspace 可构建，SDL3/egui 在 Wayland / X11 上通过测试。
- [ ] CPAL 30 分钟播放、缓冲区与时钟测量有可复现记录。
- [ ] 至少 500 份真实谱面相容性测试及 Etterna Timing 对照完成。
- [ ] MinaCalc、Wife3 和关键判定语义通过对照测试。
- [ ] 不同 FPS 下相同输入结果一致。
- [ ] 实机可以完整玩完一首真实歌曲。
- [ ] 未达到的目标、影响及后续处理已记录；核心正确性缺陷不得当作已验收。

---

## 4. P2 — Playable

**阶段目标：** 完成日常使用的主要功能与完整游玩闭环，将打击感作为重点投入。Phase 2 不新增 B 方案以外的大型产品能力。

### P2-R01 — Pack Library

- [ ] 多个本地 Songs 根目录、Pack/Song/Chart 索引与手动 Refresh。
- [ ] SQLite 缓存、增量扫描、难度缓存、稳定内容标识及解析错误报告。
- [ ] 曲库只读，缓存与成绩等用户数据独立存储；背景任务不阻塞游玩。

**交付：** 可直接使用现有 Etterna 曲包目录的本地曲库。

**验收：** 新增、修改、删除及移动曲包后刷新行为正确；未变化谱面无需重复计算；原曲包内容不被修改。

### P2-R02 — Library UI & Vim Navigation

- [ ] Library 主界面：按曲包/全曲库浏览、歌曲与多难度谱面选择。
- [ ] nucleo Fuzzy Search：歌名、作者、曲包、譜面作者等；MSD 区间筛选及排序。
- [ ] 歌曲预览、Banner/Background、收藏、最近游玩、随机选歌；PB 显示连接后续成绩模块。
- [ ] Normal / Search / Gameplay 三种输入模式；支持 Vim-style 键位、普通键盘与鼠标。
- [ ] 不做 Command Mode、TUI 或曲包下载入口。

**交付：** 正式选歌界面，可直接搜索和启动游戏。

**验收：** 全曲库搜索与筛选可组合；Vim 快捷键不干扰文本输入或游戏键位；收藏及曲库选择持久化，预览播放可正常切换。

### P2-R03 — Gameplay Presentation & Control

- [ ] Arrow / Circle / Block 三套内建音符；节拍/轨道配色与自定义颜色。
- [ ] 居中 NoteField、宽度与背景透明度；Standard / Minimal HUD。
- [ ] 自定义四轨按键、Reverse、C-Mod、X-Mod、Music Rate。
- [ ] 暂停、恢复倒数、快速重试、退出、Autoplay；默认无 Fail，不实现生命值系统。
- [ ] 普通游戏画面的设置接入，不做任意布局、外部皮肤或专用练习模式。

**交付：** 正式 Gameplay 画面和基本游戏控制。

**验收：** 三种样式均可读、长按和地雷可辨识；速度、倍率、暂停与重试正确，不破坏 Audio Clock 和判定。

### P2-R04 — Hit Feedback Implementation

- [ ] 按键即时 Input Feedback 与成功判定 Hit Feedback 分离。
- [ ] Receptor Pulse、Hit Burst（含余光）、Lane Flash、少量粒子、Hold/Roll/Mine 反馈。
- [ ] 三种内建 Hit Sound 候选、独立音量、预载及多音混合；地雷独立音效。
- [ ] 高速重触发、特效生命周期及累积控制；不遮挡后续音符。
- [ ] 建立可切换的 H0–H3 开发对照模式。

**交付：** 完整基础打击反馈系统与体验测试入口。

**验收：** 每次按键立即获得基础视觉反馈，成功击中产生额外反馈；持续高速连打无明显卡顿、爆音或无界特效增长。

### P2-R05 — Feedback Tuning

| 开发模式 | 视觉反馈 | 打击音效 | 动态反馈 |
| --- | --- | --- | --- |
| H0 Baseline | 基础 | 无 | 无 |
| H1 Visual | 强化 | 无 | 无 |
| H2 Audio + Visual | 强化 | 有 | 无 |
| H3 Dynamic | 强化 | 有 | 有 |

- [ ] 使用相同譜面、速度、倍率和判定窗口比较四种模式；涵盖单押、双押、多押、Jack、高密度段落和 Hold。
- [ ] 调校 Chord-aware、Density-aware、Judgment-aware 反馈及音效强度；多押反馈不得等待其他键而延迟首个按键。
- [ ] 依据真实游玩选择默认效果，保留精简设置：视觉强度、内建音效选择/关闭、音效音量、动态反馈开关。

**交付：** 经实机调校的打击感系统、体验记录与最终默认参数。

**验收：** 用户实际游玩确认反馈相较基础版本更符合目标，且没有明显损害谱面可读性、时序精度及稳定性。动态效果若体验更差则调整或关闭，不强制保留全部实验模式。

### P2-R06 — Multimedia

- [ ] 曲包图片及背景 MV；处理支持范围内的 BGCHANGES 与资源定位。
- [ ] FFmpeg 独立影片解码、有界帧队列、SDL3 Texture 上传及基于 Song Clock 的 PTS 同步。
- [ ] 影片静音、保持比例、背景亮度与影片开关。
- [ ] 暂停、恢复、倍率变化及重试正确同步；丢弃过期帧，解码失败回退到图片或纯色。

**交付：** 支持曲包图片及 MV 的完整游玩体验。

**验收：** 实际曲包影片可播放，音画同步稳定；慢速解码或坏文件不阻塞音讯与判定。

### P2-R07 — Results & Basic Settings

- [ ] 保存本地成绩、谱面 ID、倍率、判定统计、偏差数据及引擎版本；Autoplay 不计入正式成绩。
- [ ] 基础结算、PB、最近游玩、返回曲库及重试闭环。
- [ ] TOML 设置持久化：曲库路径、键位、显示、音量、速度、样式、打击反馈等；提供基础 Offset 设置。
- [ ] 保留供 P3 Replay 与统计使用的事件及原始结果记录。

**交付：** v0.5.0 Playable Alpha。

**验收：** 从启动、搜索、预览、游玩、结算到再次选歌完整可用，重启后配置和成绩正确保存。

### Phase 2 Acceptance Gate

- [ ] 直接复用 Etterna Songs，手动增量 Refresh 与缓存正常。
- [ ] Fuzzy Search、MSD 筛选、收藏、预览、Vim Mode 与普通输入正常。
- [ ] 三种 Note Style、C/X-Mod、倍率、Reverse、暂停/重试与 Autoplay 可用。
- [ ] 打击反馈完成实机对照调校；有明确默认设置。
- [ ] 背景图片、MV 与音讯同步，解码异常不影响游戏。
- [ ] 成绩保存、结算与基本设置形成完整闭环。
- [ ] 可连续游玩多首歌曲，无明显稳定性问题。

---
## 5. P3 — Polish & Release

**阶段目标：** 补齐 B 方案、完成长期使用所需的工程品质。不引入新的产品方向。

### P3-R01 — Replay

- [ ] 基于 P1 事件模型及 P2 保存机制，完成 Replay 文件/记录的持久化与读取。
- [ ] 保存谱面身份、倍率、判定参数、Offset、引擎版本及按键按下/释放时间戳。
- [ ] 从成绩页面启动完整回放，支持暂停/继续，以当前外观渲染。
- [ ] 谱面缺失、版本不兼容或 Replay 损坏时明确提示；保留原始成绩。

**交付：** 本地 Replay 系统。

**验收：** 同一引擎版本与设置下，回放得到与原游玩一致的判定及分数；不开发 Replay 管理器、导入导出或变速回放。

### P3-R02 — Local Scores & Statistics

- [ ] 完成 PB、历史成绩浏览、不同倍率分别记录及判定数量统计。
- [ ] 结算展示 Wife3、Grade、Max Combo、MSD、平均时间偏差及 Timing Distribution。
- [ ] 验证成绩和收藏在曲包移动后仍正确关联；不将 Autoplay 或未完成游玩误记为正式 PB。
- [ ] 保留原始判定数据，但不开发 B 方案已排除的复杂历史分析界面。

**交付：** 完整本地成绩与统计界面。

**验收：** 可查询历史、比较同一谱面不同倍率的成绩、观看对应 Replay；显示结果与原始事件数据一致。

### P3-R03 — Latency & Calibration

- [ ] 在已有时钟基础上提供 Global Offset、Song Offset、Visual Offset 的完整设置与持久化。
- [ ] 使用节拍音与重复按键实现校准工具，报告估计偏差及合理的使用说明。
- [ ] 验证偏差符号、倍率处理、暂停/恢复和 Replay 参数一致性；Visual Offset 不改变判定。

**交付：** 可供玩家使用的完整延迟校准工具。

**验收：** 可在实机校准；个别歌曲的 Offset 不修改原曲包；已记录的 Replay 保持原有判定配置。物理延迟是否实测必须明确说明。

### P3-R04 — UI Polish & Settings

- [ ] 整理 Library、Gameplay、Results、Settings 四个主要页面；启动直接进入 Library。
- [ ] 完善 Vim-style 导航、普通键盘、鼠标、搜索焦点及快捷键提示。
- [ ] 补齐窗口/全屏、FPS 上限、VSync、HiDPI、音量、设置重置及易读错误提示。
- [ ] 采用系统默认音讯设备，不增加额外主题或配置编辑平台。

**交付：** 完整、统一且易操作的 UI。

**验收：** 主要流程可完全使用键盘完成；配置读写、重置和异常恢复正常，界面无明显布局或焦点问题。

### P3-R05 — Lightweight Engineering

- [ ] 测量冷启动、RSS/PSS、闲置及游玩 CPU/GPU、Frame Time P50/P95/P99、音讯 underrun。
- [ ] 测量首次扫描、增量 Refresh、1K / 10K / 50K 谱面搜索、Release binary 体积。
- [ ] 审计依赖与 ELF 动态库；可利用 ELFverse、readelf 等工具。
- [ ] 在相同解析度、刷新率、譜面与背景条件下与 Etterna 做可复现比较；避免将不同功能负载误解为纯性能差距。
- [ ] 优先处理明显瓶颈，不为了单一指标无止境优化。

**交付：** Benchmark Report 与优化记录。

**验收：** 提供环境、构建参数、测试方法、原始结果与局限；检视 Tech Stack v0.4 的初始性能目标（如已缓存曲库约 1 秒冷启动、闲置内存低于 100 MiB、无操作时 CPU 接近空闲）。这些是目标，不要求所有指标必然优于 Etterna。

### P3-R06 — Regression & Release Candidate

**状态：已验收结案（ACCEPTED）；保留明确验证边界。** 依据 [Final Acceptance Report](../reports/P3/R06/final-acceptance.md)，测试基线为 `ae622f0c53fba6e4949a6e00b5aa3972b5f3f1d4`。

- [x] 扩大真实曲包覆盖，运行 workspace golden tests：470 个 Rust 测试通过、500 个文件及 1,877 个有效 4K 谱面通过内部回归。
- [x] 完成必要自动化 gate、Quick 性能采集及 X11 / Wayland 渲染、音讯与核心人工游玩验收；长时间稳定性采用历史证据。
- [x] 建立 B 方案 M01–M12 [功能覆盖矩阵](Validation_Coverage.md)，记录已验证范围及尚未逐项人工确认的边界。
- [x] 记录兼容性边界、Rustfmt advisory FAIL 与其他限制；未发现阻断进入 R07 的缺陷。

**交付：** RC 测试基线、回归及最终验收报告。完整独立 Etterna 对照、物理延迟、未单独确认的 UI/异常路径及最终安装包验证不宣称通过。

**验收：** 已覆盖核心路径可进入 R07；保留 Feature Freeze。正式公开发布仍须通过 R07 发布门槛。

### P3-R07 — Linux Packaging & Release

**状态：待实施。**

- [ ] 审查 vendor 测试 fixture/格式化边界（当前 Rustfmt 另有缺失模块错误）；独立提交全工程 Rustfmt，确认 `cargo fmt --all -- --check` 与 workspace tests 通过，不混入功能修改。
- [ ] 审查历史测试脚本及调用方，消除 Smoke 与 Benchmark 的重复入口；保留必要的安装包 smoke test。
- [ ] 完成 Linux Release 构建、安装/卸载说明及系统依赖文档。
- [ ] 提供用户指南：曲库目录、Refresh、键位、Vim Mode、显示、音讯校准及 Replay。
- [ ] 审计第三方依赖、复用代码、字体与音效等资产的许可证，保留相应声明；不随意分发无授权曲包。
- [ ] 发布构建 smoke test、版本标签及变更说明。

**交付：** v1.0.0 Stable Release。

**验收：** 目标 Linux 环境可按文档安装、配置本地曲库并完成游玩；发布包包含必要许可证与已知限制。

### Phase 3 Acceptance Gate

- [ ] B 方案 M01–M12 功能逐项验收。
- [ ] Replay 确定性、历史成绩与统计通过测试。
- [ ] 延迟校准工具可用，所有 Offset 语义一致。
- [ ] 大规模曲包相容性回归及长时间运行测试完成。
- [ ] 冷启动、内存、CPU、Frame Time、音讯稳定性及依赖测量报告完成。
- [ ] Wayland / X11 发布版本测试通过。
- [ ] Linux 安装、建置、使用文档及授权审计完成。

---

## 6. Reference Repository — 成熟实践参考

参考代码可在主仓库工作目录内 clone 或链接，但不自动成为 Cargo Workspace 成员、运行时依赖或发行包内容。不要求完整读完各项目，进入对应 Round 时再阅读相关实现。

| 项目 | 优先级 | 用途 |
| --- | --- | --- |
| [Etterna](https://github.com/etternagame/etterna) | 第一 | 曲包、Timing、判定、Wife3、MinaCalc、Replay；主要行为对照标准 |
| [DeadSync](https://github.com/pnn64/deadsync) | 第一 | 现代 Rust 音游架构、音讯同步、重取样、Timing、渲染 |
| [rssp](https://github.com/pnn64/rssp) | 第一 | SM/SSC Parser、Timing、测试与 Adapter |
| [minacalc-rs](https://github.com/Glubus/minacalc-rs) | 第一 | MinaCalc FFI、序列化及数值对照 |
| [CPAL](https://github.com/RustAudio/cpal) | 第二 | Linux 音讯后端、callback/playback timestamps 及设备处理 |
| [itgmania-reference-harness](https://github.com/pnn64/itgmania-reference-harness) | 第二 | 参考引擎输出、golden fixtures 与回归测试方法 |

官方 API 文档与 SDL3、egui-sdl3 示例作为 R01 的补充资料。具体 URL 与版本沿用前期技术调研，clone 时检查可用性与实际提交版本；不能假定默认分支与项目锁定版本相同。

### 6.1 本地准备命令

在项目根目录运行；已有 Etterna 源码则使用 symlink（替换为实际路径），或者直接 clone，二者择一。

```bash
mkdir -p references
ln -s /path/to/etterna references/etterna
# 或：git clone https://github.com/etternagame/etterna.git references/etterna

git clone https://github.com/pnn64/deadsync.git references/deadsync
git clone https://github.com/pnn64/rssp.git references/rssp
git clone https://github.com/Glubus/minacalc-rs.git references/minacalc-rs
git clone https://github.com/RustAudio/cpal.git references/cpal
git clone https://github.com/pnn64/itgmania-reference-harness.git references/itgmania-reference-harness
```

记录所参考的精确提交，可使用以下命令生成初始清单（仅记录 Git 仓库的 HEAD；若本地有未提交修改，需另外注明）：

```bash
for dir in references/*; do
    if [ -d "$dir" ] && git -C "$dir" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        printf '%s %s\n' "$(basename "$dir")" "$(git -C "$dir" rev-parse HEAD)"
    fi
done > references/versions.lock
```

建议 `.gitignore`：

```gitignore
/references/*
!/references/README.md
!/references/versions.lock
/testdata/local/
/benchmark-output/
/target/
```

不默认使用 Git submodule。引用代码与直接复用代码需要分别记录来源、提交和许可证。真实曲包测试集仅放本地，公开仓库优先使用可合法分发的合成 fixtures。

### 6.2 按 Round 的阅读重点

| Round | 主要参考 | 关注内容 |
| --- | --- | --- |
| P1-R01 | SDL3 / egui-sdl3、DeadSync | Renderer、输入、共享 Canvas、Frame Pacing |
| P1-R02 | CPAL、DeadSync、Etterna | 时钟域、音讯设备时间、Mixer、重取样 |
| P1-R03 | Etterna、rssp、DeadSync | SM/SSC、Timing、音符转换及测试 |
| P1-R04 | Etterna、DeadSync | 音符匹配、Hold/Roll/Mine、Wife3 |
| P1-R05 | Etterna、minacalc-rs | NoteData 序列化、八项难度、倍率 |
| P2-R01 | Etterna | 曲包扫描、缓存及身份管理 |
| P2-R04–R05 | 自研并参考成熟渲染实践 | 实际打击体验，不追求额外玩法 |
| P3-R01 | Etterna | Replay 数据、版本及确定性 |
| P1/P3 测试 | itgmania-reference-harness、rssp | 参考输出与回归测试设计 |

### 6.3 Etterna Reference Harness

目标是让 Etterna 不仅用于阅读源码，还用于生成可比较的标准结果。

- 输入：本地 SM/SSC、参考引擎版本、倍率和必要设置；判定测试额外提供固定输入事件序列。
- 输出：Metadata、音符轨道/类型/时间、Hold/Roll 起止、八项 MSD、Wife3/判定结果。
- 实现方式：在 P1-R03–R05 验证现有 API 或独立测试提取工具；必要时在本地参考副本增加最小导出接口，不把 Etterna 接入正式游戏运行时。
- 测试数据：合成 fixtures 与本地真实曲包分开；保存参考提交、配置、数值容差及已知语义差异。

## 7. 建议仓库结构

```text
project/
├── Cargo.toml
├── Cargo.lock
├── crates/
│   ├── core/       # Native Chart, Timing, Judgment, Scoring, Replay events
│   ├── content/    # Parser adapter, Pack, Library, MinaCalc, Search, DB
│   ├── media/      # CPAL, Audio Clock, Mixer, FFmpeg
│   └── app/        # SDL3, egui, Renderer, Effects, Screens, Vim keymap
├── assets/
├── references/    # 本地 clone/symlink；不进入正式构建
│   ├── README.md
│   └── versions.lock
├── tests/
│   ├── fixtures/
│   └── golden/
├── testdata/local/ # 本地真实曲包，不提交
├── tools/         # Reference harness、benchmark 辅助工具
├── benchmarks/
├── reports/
└── docs/
    ├── Feature_Specification_B_v0.1.md
    ├── Tech_Stack_v0.4.md
    └── Roadmap_v0.1.md
```

`core` 不依赖 SDL3、CPAL、FFmpeg、egui 或 SQLite，以便 headless 测试。媒体和渲染通过明确接口与核心事件交互；不必在 R00 提前建成所有空模块。

## 8. Round 工作与验收协议

每个 Round 固定遵循五个步骤：

1. **Specification**：确定当前范围、预期产物及验收条件。
2. **Reference Review**：阅读相关成熟实现，记录可复用点与必要的设计差异。
3. **Implementation**：实现正式、可复用代码及必要测试。
4. **Verification**：执行测试、对照、benchmark 或实机游玩，保留真实结果。
5. **Acceptance**：记录通过项、未通过项、局限与后续任务，形成独立 Git commit。

建议结果目录（按需，不要求每轮都生成 CSV）：

```text
reports/P1/R02/
├── report.md
├── environment.toml
├── clock_measurements.csv
├── buffer_benchmark.csv
└── logs/
```

最小 Round 报告格式：

```markdown
# P1-RXX — Round Title

## Scope & references
## Implementation
## Test environment & commands
## Results / acceptance
## Known issues & next steps
## Commit
```

基础检查采用 `cargo fmt --all -- --check`、`cargo test --workspace` 及对应 Round 的专项测试；适用时增加 `cargo clippy`、Release 构建与 benchmark。需要系统库或实机设备的测试注明环境，不把未执行的测试写为通过。非核心问题允许记录后延，不为形式上的验收无限优化；阻断正确游玩的问题必须解决或明确收窄验收范围并确认。

## 9. B 方案模块覆盖

| 模块 | P1 Foundation | P2 Playable | P3 Polish |
| --- | --- | --- | --- |
| M01 曲包管理 | R03 基础解析 | R01 完整曲库 | R06 回归 |
| M02 歌曲库 | — | R01–R02、R07 | R02/R04 完善 |
| M03 核心引擎 | R02–R04、R06 | R03 整合 | R06 回归 |
| M04 游戏控制 | R02/R06 基础 | R03 完整 | R06 验收 |
| M05 游戏画面 | R01/R06 Prototype | R03 正式画面 | R04 Polish |
| M06 打击感 | R01/R02/R06 基础 | R04–R05 核心开发 | R05/R06 优化验收 |
| M07 多媒体 | R02 音讯基础 | R06 影片/图片 | R06 回归 |
| M08 评分难度 | R04–R05 | R03/R07 整合 | R02/R06 验收 |
| M09 本地成绩 | R04 事件数据 | R07 保存/结算 | R02 完整统计 |
| M10 Replay | R04 事件模型 | R07 记录与预留 | R01 完整回放 |
| M11 延迟校准 | R02 时钟基础 | R05/R07 实机调校 | R03 完整工具 |
| M12 系统设置 | R00–R02 基础 | R03/R07 主要设置 | R04–R07 完整与发布 |
| Vim Mode | R01 输入基础 | R02 完整导航 | R04 Polish |

## 10. 未决事项与边界

- SDL3/egui 集成、CPAL 后端时间戳实际可靠性、rssp 复用程度及 MinaCalc 序列化一致性均待 P1 验证；不改变 SDL3 + CPAL 的已确认职责分工。
- 500 份譜面、144 Hz、30 分钟、<2 ms 时钟残差、<1 ms Timing 差异、MSD 两位小数等均为已有技术规划的初步验收目标；实测报告记录测试条件、容差与局限。
- Replay 的核心事件模型、Offset 的底层语义提前开发，但完整用户界面延后到 P3，避免重新设计核心。
- 不设置具体日期或工期，不假设项目名称、最终打包格式或未经验证的依赖版本。
- 本 Roadmap 整理自已确认的 B 方案、Tech Stack v0.4 和三阶段开发讨论；细化了 Round 验收、参考工具和输出目录，没有重新加入排除功能。尚未 clone 参考仓库、编译代码或取得实测数据。

**下一步：P1-R00 — Project Foundation。**
