# 文档索引

## 架构与协议

- [架构](architecture/ARCHITECTURE.md) 介绍共享 Rust 核心、Stylo 字体流水线、运行时和平台支持。
- [任务协议](architecture/TASK_PROTOCOL.md) 说明 Protobuf 接口、类型化核心协议和任务事件。

## 开发与构建

- [本地开发](development/LOCAL_DEVELOPMENT.md) 说明环境配置、启动、验证和构建命令。
- [构建、打包与发布](development/BUILD_AND_BUNDLE.md) 说明桌面与 Android 构建、ONNX Runtime 来源、CI 和签名流程。
- [UI 设计规范](development/UI_DESIGN_GUIDELINES.md) 说明界面布局、配色、动效和验收要求。

## 功能说明

- [书籍简排](features/TYPESET.md) 介绍单本编辑、批量设置和排版规则。

## 更新日志

- [更新日志](CHANGELOG.md) 记录未发布改动和最近 10 个已发布版本，文末链接各年度归档。
- 历史版本：[2026 年](archive/changelog/2026.md)、[2025 年](archive/changelog/2025.md)、[2024 年](archive/changelog/2024.md)。

开发、测试、构建、CI、打包与发布使用 Rust/Node 工具链。架构或平台支持发生变化时，应同时更新代码、工作流、README 与上述对应文档。

## 历史归档

- [书籍简排页面菜单层级与视觉升级方案](archive/design/TYPESET_UI_REDESIGN_PLAN.md) 已完成，保留原始设计目标和验收标准。现行要求见 [UI 设计规范](development/UI_DESIGN_GUIDELINES.md)。
- [Android 功能合并验证](archive/validation/ANDROID_MERGE_VALIDATION.md) 记录 2026-09-14 合并时的测试结果。当前模型与打包配置见[构建、打包与发布](development/BUILD_AND_BUNDLE.md)。
