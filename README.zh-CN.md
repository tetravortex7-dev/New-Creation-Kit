# New Creation Kit (NCK)

**使用 Rust 构建更快速的 Creation Kit，面向模组作者与 AI 辅助模组开发。**

[English](README.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)

**[Windows Alpha 进度](tasks/ALPHA-ROADMAP.md)：已验收 19/40 个阶段（47.5%）**

`███████████████████░░░░░░░░░░░░░░░░░░░░░`

进度表示已验收的路线图阶段，而非原版 Creation Kit 功能的完整实现比例。

New Creation Kit 是一个独立、开源的 Creation Kit 工作流程重实现项目，首先支持《辐射 4》（Fallout 4）。我们希望模组作者能将更多时间用于创作，而不是等待插件加载、查找记录或反复执行相同的编辑操作。

## 为什么开发 NCK？

- **速度：** 打造响应迅速的编辑器，提高加载效率，并在实测证明有效时使用并行处理。
- **内存效率：** 采用紧凑的数据结构、可预期的资源限制，降低内存消耗。
- **AI 辅助模组开发：** 为未来的图形编辑器和 AI 工具提供有文档的命令/API 层。计划中的 Model Context Protocol（MCP）服务器将让助手通过明确、范围受限的操作检查游戏记录、协助修改、验证结果并自动化重复工作。
- **可靠性：** 保留游戏数据和经过验证的原版行为，支持撤销更改，并验证保存后的插件。
- **可扩展性：** 模块化 Rust 组件，为 Linux 移植铺路，并通过独立游戏配置支持未来的《上古卷轴 V：天际》（Skyrim）和《星空》（Starfield）。

编辑器无需 AI 也能使用。AI 只是访问同一套编辑功能的另一种方式，并非必要条件。

## 当前进度

- 独立 Rust 加载器和实验性命令行工具。
- 插件加载、主文件依赖解析、记录索引、物理版本来源、诊断和内存限制。
- 部分记录检查与比较、受限的事务式编辑（撤销/重做和已验证的 SaveAs/重新打开），以及部分归档文件和字符串表支持。

核心仍在积极开发中。与原版 Creation Kit 的完整功能对等、任意编辑、场景编辑、生产级 GUI 和 MCP **尚未实现**。界面视觉设计尚未确定，Linux 文件访问支持也尚未验证。请查阅[路线图](ROADMAP.md)，了解已验收的具体功能及证据。

## 性能

独立加载器的部分受控 A/B 测试结果：

| 优化 | 平均耗时 | 改善 |
|---|---:|---:|
| [紧凑键值](rust-loader/ck-cli/OPT-01.md) | 20.446 → 16.751 秒 | −18.1% |
| [并行批处理](rust-loader/ck-cli/OPT-03.md) | 14.783 → 13.145 秒 | −11.1% |
| [数据存储内存](rust-loader/ck-cli/OPT-09.md) | 9.034 → 7.122 秒 | −21.2% |

这些是在已记录的测试数据和配置上进行的独立实验，并非相对 Bethesda 原版编辑器或未来 GUI 的累计提速。[完整测试结果](ROADMAP.md#benchmarks-standalone-loader-not-native-creation-kit)。

## 未来方向

1. 完成《辐射 4》核心：数据兼容、可靠编辑、验证和资源处理流程。
2. 通过 MCP 开放核心能力，支持 AI 辅助模组开发。
3. 在同一命令层之上构建快速的 Rust 图形编辑器。
4. 将游戏特有行为拆分为独立配置，然后加入 Skyrim 和 Starfield，并依据[可移植性路线图](PORTABILITY.md)处理 Windows/Linux 差异。

## 参与贡献

欢迎 Rust 开发者、模组作者、测试人员，以及使用 AI 编程工具的贡献者。

请先阅读[任务列表](tasks/TASKS.md) ([tasks/](tasks/), [reports/](reports/))（Ready、In progress、Done 三种状态）和[路线图](ROADMAP.md)。领取空闲任务之前，先检查[问题列表](https://github.com/tetravortex7-dev/New-Creation-Kit/issues)与[拉取请求](https://github.com/tetravortex7-dev/New-Creation-Kit/pulls)。遵循 [AGENTS.md](AGENTS.md)，通过 fork 和 PR 提交。核心功能优先；外部 PR 在核心功能建立后安排审核，合并必须通过独立审查和测试。

遵循[任务认领流程](tasks/TASKS-BACKLOG.md#claim-and-ownership-confirmation)：维护者确认后才能开始工作，不得重复处理已认领的任务。

通过 [rust-loader/](rust-loader/) 下各组件的 Cargo 清单进行构建。参考 [CLI](rust-loader/ck-cli/README.md)、组件契约、[API](API.md)、[错误参考](API_ERRORS.md)和[逆向工程依据](reverse.md)。对合法安装的游戏文件仅进行只读操作，只保存可丢弃的副本，并验证原始文件不变。

## 许可与来源

NCK 独立于 Bethesda，不分发专有编辑器二进制文件、游戏文件或 CKPE 的 C++ 源代码。Rust 加载器从原 CKPE fork 的提交 `7c39fe07e354907b99bfa70cbf1da383e9427387` 导入。[HISTORY-MAP.tsv](HISTORY-MAP.tsv) 记录原始提交的对应关系，保留原有 [LGPL-3.0 许可证](LICENSE)。
