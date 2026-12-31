# 文档索引

## 当前文档

- [架构](ARCHITECTURE.md) 介绍共享 Rust 核心、Stylo 字体流水线、运行时和平台支持。
- [本地开发](LOCAL_DEVELOPMENT.md) 说明环境配置、启动、验证和构建命令。
- [构建、打包与发布](BUILD_AND_BUNDLE.md) 说明桌面与 Android 构建、ONNX Runtime 来源、CI 和签名流程。
- [任务协议](TASK_PROTOCOL.md) 说明 Protobuf 接口、类型化核心协议和任务事件。
- [书籍简排](TYPESET.md) 介绍单本编辑、批量设置和排版规则。
- [UI 设计规范](UI_DESIGN_GUIDELINES.md) 说明界面布局、配色、动效和验收要求。
- [更新日志](CHANGELOG.md) 记录未发布改动和最近 10 个已发布版本，文末链接各年度归档。

开发、测试、构建、CI、打包与发布使用 Rust/Node 工具链。架构或平台支持发生变化时，应同时更新代码、工作流、README 与上述对应文档。

## 历史归档

- 应用历史更新日志：[2026 年](archive/changelog/2026.md)、[2025 年](archive/changelog/2025.md)、[2024 年](archive/changelog/2024.md)。
- [书籍简排页面菜单层级与视觉升级方案](archive/TYPESET_UI_REDESIGN_PLAN.md) 已完成，保留原始设计目标和验收标准。现行要求见 [UI 设计规范](UI_DESIGN_GUIDELINES.md)。
- [Android 功能合并验证](archive/ANDROID_MERGE_VALIDATION.md) 记录 2026-09-14 合并时的测试结果。当前模型与打包配置见[构建、打包与发布](BUILD_AND_BUNDLE.md)。
