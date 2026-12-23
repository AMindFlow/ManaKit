---
summary: 定义需求、维度规格、实现与验收之间的单一事实来源和生命周期。
read_when:
  - 将已确认需求转为可实现、可验证的规格
  - 判断规格何时晋升或被替代
---

# 规格驱动开发

先确认需求来源、授权范围、外部行为与验收条件，再实施变更。问题讨论与方案建议不构成实现授权。

- 需求登记保留稳定编号与原始来源；原始快照保持不可变。
- 在 `docs/specs/spike/` 按维度记录拟改要求、来源、验收与设计决定。未确认建议不得充当业务契约。
- 从公开行为独立定义测试判定依据、样例、失败条件及命令，并关联需求编号。
- 实现只覆盖已授权范围；接口或语义发生变化时先解决规格差异。
- 验收通过且合入后将生效规格晋升到 `docs/specs/official/`；被替代规格归入 `docs/specs/superseded/`。
- CoCo 仅面向编码项目，`specs_authority = "repo"`。规格与路线图分别以 Git 仓库 `docs/specs/` 与 `docs/project/roadmap.md` 为单一权威源。Vault v2 由全局 MOC `10 - 🧠 Global/README.md` 和项目 `README.md` 路由长期知识。
- 长期事实只保留一个权威出处，遵循双速知识同步律（Two-Speed Sync）：偏好、踩坑、规格与规范更改当轮即时落盘（Vault 提案经 `vault.propose` 投递，偏好进入活动库 `00 - 📪 Inbox/proposals/`，踩坑与架构权衡经项目 `inbox/` 指向 `pitfalls/<domain>.md` 或 `adr/`。`LOCAL_ONLY` 使用独立私库的 `10 - 🧠 Global/`、`00 - 📪 Inbox/proposals/`，硬阻断云库写入与同步），交接文档（`handoff.md` / `CURRENT.md`）仅在转手、推送或里程碑切换时延后更新，并在交付报告附带《四类即时知识同步回执》（无新增标 `none`）。

本规范遵循 `MITNC-1.0`；自动化实现和审查仅路由至 Gemini 与 Codex。
